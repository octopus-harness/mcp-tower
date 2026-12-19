use crate::app::{App, GroupFormState, ImportModalState, Modal, ServerFormState, StatusKind, Tab};
use crate::config::{Scope, ServerConfig};
use ratatui::{
    layout::{Constraint, Direction, Layout, Rect},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Block, Borders, Clear, List, ListItem, ListState, Paragraph, Tabs, Wrap},
    Frame,
};

pub fn render(frame: &mut Frame, app: &App) {
    let area = frame.area();
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3), // Header / Tabs
            Constraint::Min(8),    // Body
            Constraint::Length(2), // Footer + status
        ])
        .split(area);

    render_header(frame, app, chunks[0]);

    if let Some(scope) = app.tab.scope() {
        render_scope_tab(frame, app, scope, chunks[1]);
    } else {
        render_groups_tab(frame, app, chunks[1]);
    }

    render_footer(frame, app, chunks[2]);
    render_modal(frame, app, area);
}

fn render_header(frame: &mut Frame, app: &App, area: Rect) {
    let block = Block::default()
        .borders(Borders::ALL)
        .title(Line::from(vec![
            Span::styled(
                " MCP Tower ",
                Style::default()
                    .fg(Color::Cyan)
                    .add_modifier(Modifier::BOLD),
            ),
            Span::styled(
                format!(" {} ", app.paths.local_dir().display()),
                Style::default().fg(Color::DarkGray),
            ),
        ]));
    let inner = block.inner(area);
    frame.render_widget(block, area);

    let untracked_count = app.untracked.len();
    let top_chunks = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Min(40),
            Constraint::Length(if untracked_count > 0 { 32 } else { 0 }),
        ])
        .split(inner);

    let titles: Vec<Line> = Tab::ALL.iter().map(|t| Line::from(t.title())).collect();
    let selected = Tab::ALL.iter().position(|t| *t == app.tab).unwrap_or(0);
    let tabs = Tabs::new(titles)
        .select(selected)
        .highlight_style(
            Style::default()
                .fg(Color::Black)
                .bg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )
        .divider(Span::styled(" | ", Style::default().fg(Color::DarkGray)));
    frame.render_widget(tabs, top_chunks[0]);

    if untracked_count > 0 {
        let badge = Paragraph::new(Line::from(vec![Span::styled(
            format!("! {untracked_count} untracked (i to import)"),
            Style::default()
                .fg(Color::Yellow)
                .add_modifier(Modifier::BOLD),
        )]));
        frame.render_widget(badge, top_chunks[1]);
    }
}

fn render_scope_tab(frame: &mut Frame, app: &App, scope: Scope, area: Rect) {
    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(54), Constraint::Percentage(46)])
        .split(area);

    let rows = app.server_rows(scope);
    let filter_suffix = if app.filter_mode {
        format!(" [filter: {}_]", app.filter)
    } else if !app.filter.is_empty() {
        format!(" [filter: {}]", app.filter)
    } else {
        String::new()
    };

    let list_title = format!(" {} ({}){filter_suffix} ", scope.display_name(), rows.len());
    let list_block = Block::default().borders(Borders::ALL).title(list_title);

    if rows.is_empty() {
        let msg = if app.catalog.servers.is_empty() && app.untracked.is_empty() {
            "No MCP servers configured yet.\n\nPress 'a' to add a server to config.yml."
        } else if !app.untracked.is_empty() && app.catalog.servers.is_empty() {
            "Catalog is empty, but existing servers were found!\n\nPress 'i' to import them into config.yml, or 'a' to add a new one."
        } else {
            "No servers match the current filter."
        };
        let empty = Paragraph::new(msg)
            .style(Style::default().fg(Color::DarkGray))
            .block(list_block)
            .wrap(Wrap { trim: true });
        frame.render_widget(empty, panes[0]);
    } else {
        let items: Vec<ListItem> = rows
            .iter()
            .map(|row| {
                let (check, check_style) = if row.enabled_in_scope {
                    (
                        "[x] ",
                        Style::default()
                            .fg(Color::Green)
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    ("[ ] ", Style::default().fg(Color::DarkGray))
                };

                let type_badge = row
                    .config
                    .as_ref()
                    .map(|c| format!(" [{}]", c.type_label()))
                    .unwrap_or_default();

                let mut spans = vec![
                    Span::styled(check, check_style),
                    Span::raw(&row.name),
                    Span::styled(type_badge, Style::default().fg(Color::Blue)),
                ];
                if row.untracked {
                    spans.push(Span::styled(
                        " [untracked]",
                        Style::default().fg(Color::Yellow),
                    ));
                } else {
                    let gs = app.groups_containing(&row.name);
                    if !gs.is_empty() {
                        spans.push(Span::styled(
                            format!(" ({})", gs.join(",")),
                            Style::default().fg(Color::Magenta),
                        ));
                    }
                }
                ListItem::new(Line::from(spans))
            })
            .collect();

        let list = List::new(items)
            .block(list_block)
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(40, 52, 70))
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▸ ");
        let mut state = ListState::default();
        state.select(Some(app.server_cursor));
        frame.render_stateful_widget(list, panes[0], &mut state);
    }

    render_server_details(frame, app, scope, panes[1]);
}

fn render_server_details(frame: &mut Frame, app: &App, active_scope: Scope, area: Rect) {
    let block = Block::default().borders(Borders::ALL).title(" Details ");
    let Some(row) = app.selected_server_row() else {
        let p = Paragraph::new(format!(
            "Target file:\n{}\n\nCatalog:\n{}",
            active_scope.target_path(&app.paths).display(),
            app.paths.tower_config_path.display()
        ))
        .style(Style::default().fg(Color::DarkGray))
        .block(block)
        .wrap(Wrap { trim: false });
        frame.render_widget(p, area);
        return;
    };

    let mut lines = Vec::new();
    lines.push(Line::from(vec![
        Span::styled("Name: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            &row.name,
            Style::default()
                .fg(Color::White)
                .add_modifier(Modifier::BOLD),
        ),
    ]));

    if row.untracked {
        lines.push(Line::from(Span::styled(
            "⚠ Untracked (not in config.yml — press 'i' to import)",
            Style::default().fg(Color::Yellow),
        )));
    }

    lines.push(Line::from(""));
    lines.push(Line::from(Span::styled(
        "Scope status:",
        Style::default()
            .fg(Color::Cyan)
            .add_modifier(Modifier::BOLD),
    )));
    for s in Scope::ALL {
        let on = app
            .enabled
            .get(&s)
            .is_some_and(|set| set.contains(&row.name));
        let mark = if on { "[x]" } else { "[ ]" };
        let color = if on { Color::Green } else { Color::DarkGray };
        let active_marker = if s == active_scope { " ◀" } else { "" };
        lines.push(Line::from(vec![
            Span::styled(format!("  {mark} "), Style::default().fg(color)),
            Span::raw(s.display_name()),
            Span::styled(active_marker, Style::default().fg(Color::Cyan)),
        ]));
    }

    lines.push(Line::from(""));
    if let Some(cfg) = &row.config {
        match cfg {
            ServerConfig::Local { command, args, env } => {
                lines.push(Line::from(vec![
                    Span::styled("Type: ", Style::default().fg(Color::DarkGray)),
                    Span::styled("local (stdio)", Style::default().fg(Color::Blue)),
                ]));
                lines.push(Line::from(vec![
                    Span::styled("Command: ", Style::default().fg(Color::DarkGray)),
                    Span::raw(command),
                ]));
                if !args.is_empty() {
                    lines.push(Line::from(vec![
                        Span::styled("Args: ", Style::default().fg(Color::DarkGray)),
                        Span::raw(args.join(" ")),
                    ]));
                }
                if !env.is_empty() {
                    lines.push(Line::from(Span::styled(
                        "Env:",
                        Style::default().fg(Color::DarkGray),
                    )));
                    for (k, v) in env {
                        lines.push(Line::from(format!("  {k}={v}")));
                    }
                }
            }
            ServerConfig::Remote { url, headers } => {
                lines.push(Line::from(vec![
                    Span::styled("Type: ", Style::default().fg(Color::DarkGray)),
                    Span::styled("remote (HTTP/SSE)", Style::default().fg(Color::Blue)),
                ]));
                lines.push(Line::from(vec![
                    Span::styled("URL: ", Style::default().fg(Color::DarkGray)),
                    Span::raw(url),
                ]));
                if !headers.is_empty() {
                    lines.push(Line::from(Span::styled(
                        "Headers:",
                        Style::default().fg(Color::DarkGray),
                    )));
                    for (k, v) in headers {
                        lines.push(Line::from(format!("  {k}={v}")));
                    }
                }
            }
        }
    }

    lines.push(Line::from(""));
    lines.push(Line::from(vec![
        Span::styled("Target: ", Style::default().fg(Color::DarkGray)),
        Span::styled(
            active_scope.target_path(&app.paths).display().to_string(),
            Style::default().fg(Color::DarkGray),
        ),
    ]));

    let p = Paragraph::new(lines)
        .block(block)
        .wrap(Wrap { trim: false });
    frame.render_widget(p, area);
}

fn render_groups_tab(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(3), Constraint::Min(5)])
        .split(area);

    // Target scope selector
    let mut scope_spans = vec![Span::styled(
        "Target Scope (press 's' or ←/→):  ",
        Style::default().fg(Color::DarkGray),
    )];
    for s in Scope::ALL {
        if s == app.group_target_scope {
            scope_spans.push(Span::styled(
                format!(" {} ", s.display_name()),
                Style::default()
                    .fg(Color::Black)
                    .bg(Color::Green)
                    .add_modifier(Modifier::BOLD),
            ));
        } else {
            scope_spans.push(Span::styled(
                format!(" {} ", s.display_name()),
                Style::default().fg(Color::Gray),
            ));
        }
        scope_spans.push(Span::raw("  "));
    }
    let scope_bar = Paragraph::new(Line::from(scope_spans)).block(
        Block::default()
            .borders(Borders::ALL)
            .title(" Apply Groups To "),
    );
    frame.render_widget(scope_bar, chunks[0]);

    let panes = Layout::default()
        .direction(Direction::Horizontal)
        .constraints([Constraint::Percentage(50), Constraint::Percentage(50)])
        .split(chunks[1]);

    let group_names = app.group_names();
    let enabled_set = app.enabled.get(&app.group_target_scope);
    let list_block = Block::default()
        .borders(Borders::ALL)
        .title(format!(" Groups ({}) ", group_names.len()));

    if group_names.is_empty() {
        let p = Paragraph::new("No groups defined yet.\n\nPress 'a' to create a group.")
            .style(Style::default().fg(Color::DarkGray))
            .block(list_block)
            .wrap(Wrap { trim: true });
        frame.render_widget(p, panes[0]);
    } else {
        let items: Vec<ListItem> = group_names
            .iter()
            .map(|name| {
                let g = &app.groups.groups[name];
                let valid: Vec<&String> = g
                    .servers
                    .iter()
                    .filter(|s| app.catalog.servers.contains_key(*s))
                    .collect();
                let total = valid.len();
                let on = valid
                    .iter()
                    .filter(|s| enabled_set.is_some_and(|set| set.contains(**s)))
                    .count();

                let (mark, style) = if total > 0 && on == total {
                    (
                        "[x] ",
                        Style::default()
                            .fg(Color::Green)
                            .add_modifier(Modifier::BOLD),
                    )
                } else if on > 0 {
                    (
                        "[-] ",
                        Style::default()
                            .fg(Color::Yellow)
                            .add_modifier(Modifier::BOLD),
                    )
                } else {
                    ("[ ] ", Style::default().fg(Color::DarkGray))
                };

                ListItem::new(Line::from(vec![
                    Span::styled(mark, style),
                    Span::raw(name),
                    Span::styled(
                        format!(" ({on}/{total})"),
                        Style::default().fg(Color::DarkGray),
                    ),
                ]))
            })
            .collect();

        let list = List::new(items)
            .block(list_block)
            .highlight_style(
                Style::default()
                    .bg(Color::Rgb(40, 52, 70))
                    .add_modifier(Modifier::BOLD),
            )
            .highlight_symbol("▸ ");
        let mut state = ListState::default();
        state.select(Some(app.group_cursor));
        frame.render_stateful_widget(list, panes[0], &mut state);
    }

    // Group details
    let detail_block = Block::default()
        .borders(Borders::ALL)
        .title(" Group Details ");
    if let Some(name) = app.selected_group_name() {
        let g = &app.groups.groups[&name];
        let mut lines = Vec::new();
        lines.push(Line::from(vec![
            Span::styled("Group: ", Style::default().fg(Color::DarkGray)),
            Span::styled(&name, Style::default().add_modifier(Modifier::BOLD)),
        ]));
        if !g.description.is_empty() {
            lines.push(Line::from(vec![
                Span::styled("Description: ", Style::default().fg(Color::DarkGray)),
                Span::raw(&g.description),
            ]));
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("Members (in {}):", app.group_target_scope.display_name()),
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD),
        )));
        if g.servers.is_empty() {
            lines.push(Line::from(Span::styled(
                "  (no servers in group)",
                Style::default().fg(Color::DarkGray),
            )));
        } else {
            for s in &g.servers {
                let in_cat = app.catalog.servers.contains_key(s);
                let is_on = enabled_set.is_some_and(|set| set.contains(s));
                if !in_cat {
                    lines.push(Line::from(vec![
                        Span::styled("  [?] ", Style::default().fg(Color::Red)),
                        Span::raw(s),
                        Span::styled(" (missing from catalog)", Style::default().fg(Color::Red)),
                    ]));
                } else {
                    let (mark, color) = if is_on {
                        ("[x]", Color::Green)
                    } else {
                        ("[ ]", Color::DarkGray)
                    };
                    lines.push(Line::from(vec![
                        Span::styled(format!("  {mark} "), Style::default().fg(color)),
                        Span::raw(s),
                    ]));
                }
            }
        }
        lines.push(Line::from(""));
        lines.push(Line::from(Span::styled(
            format!("File: {}", app.paths.tower_groups_path.display()),
            Style::default().fg(Color::DarkGray),
        )));
        frame.render_widget(
            Paragraph::new(lines)
                .block(detail_block)
                .wrap(Wrap { trim: false }),
            panes[1],
        );
    } else {
        frame.render_widget(
            Paragraph::new(format!("File: {}", app.paths.tower_groups_path.display()))
                .style(Style::default().fg(Color::DarkGray))
                .block(detail_block),
            panes[1],
        );
    }
}

fn render_footer(frame: &mut Frame, app: &App, area: Rect) {
    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([Constraint::Length(1), Constraint::Length(1)])
        .split(area);

    let status_line = if let Some(status) = &app.status {
        let color = match status.kind {
            StatusKind::Info => Color::Cyan,
            StatusKind::Success => Color::Green,
            StatusKind::Error => Color::Red,
        };
        Line::from(Span::styled(&status.text, Style::default().fg(color)))
    } else {
        Line::from("")
    };
    frame.render_widget(Paragraph::new(status_line), chunks[0]);

    let hints = if app.tab == Tab::Groups {
        "Space/Enter: toggle group | s: switch scope | a: add | e: edit | d: delete | /: filter | r: reload | ?: help | q: quit"
    } else {
        "Space/Enter: toggle | a: add | e: edit | d: delete | x: remove | i: import | g: groups | /: filter | ?: help | q: quit"
    };
    frame.render_widget(
        Paragraph::new(Line::from(Span::styled(
            hints,
            Style::default().fg(Color::DarkGray),
        ))),
        chunks[1],
    );
}

fn render_modal(frame: &mut Frame, app: &App, area: Rect) {
    match &app.modal {
        Modal::None => {}
        Modal::Help => render_help_modal(frame, area),
        Modal::ConfirmDeleteServer(name) => render_confirm_modal(
            frame,
            area,
            "Delete Server",
            &format!(
                "Delete \"{name}\" from config.yml?\n\n(Target JSON files are not modified; use 'x' to remove from a scope.)\n\n[y/Enter] Yes   [n/Esc] Cancel"
            ),
        ),
        Modal::ConfirmDeleteGroup(name) => render_confirm_modal(
            frame,
            area,
            "Delete Group",
            &format!("Delete group \"{name}\" from groups.yml?\n\n[y/Enter] Yes   [n/Esc] Cancel"),
        ),
        Modal::ImportServers(state) => render_import_modal(frame, area, state),
        Modal::QuickGroupApply { scope, cursor } => {
            render_quick_group_modal(frame, app, area, *scope, *cursor)
        }
        Modal::ServerForm(form) => render_server_form_modal(frame, area, form),
        Modal::GroupForm(form) => render_group_form_modal(frame, area, form),
    }
}

fn centered_rect(percent_x: u16, height: u16, area: Rect) -> Rect {
    let vert = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Min(0),
            Constraint::Length(height.min(area.height.saturating_sub(2))),
            Constraint::Min(0),
        ])
        .split(area);

    Layout::default()
        .direction(Direction::Horizontal)
        .constraints([
            Constraint::Percentage((100 - percent_x) / 2),
            Constraint::Percentage(percent_x),
            Constraint::Percentage((100 - percent_x) / 2),
        ])
        .split(vert[1])[1]
}

fn render_confirm_modal(frame: &mut Frame, area: Rect, title: &str, body: &str) {
    let popup = centered_rect(56, 9, area);
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Yellow))
        .title(format!(" {title} "));
    let p = Paragraph::new(body).block(block).wrap(Wrap { trim: false });
    frame.render_widget(p, popup);
}

fn render_help_modal(frame: &mut Frame, area: Rect) {
    let popup = centered_rect(64, 19, area);
    frame.render_widget(Clear, popup);
    let lines = vec![
        Line::from("1-4 / Tab / Shift+Tab   Switch tabs"),
        Line::from("j/k or ↑/↓              Move selection"),
        Line::from("Space / Enter           Toggle selected server or group"),
        Line::from("a                       Add new server (or group on tab 4)"),
        Line::from("e                       Edit selected server or group"),
        Line::from("d                       Delete selected server/group from YAML"),
        Line::from("x                       Remove selected server from active JSON"),
        Line::from("i                       Import untracked servers into config.yml"),
        Line::from("g                       Quick-toggle a group on active tab"),
        Line::from("s / ← / →               Cycle target scope on Groups tab"),
        Line::from("/                       Filter list"),
        Line::from("r                       Reload configs from disk"),
        Line::from("q / Esc                 Quit (or close modal / clear filter)"),
        Line::from(""),
        Line::from(Span::styled(
            "Press Esc or Enter to close.",
            Style::default().fg(Color::DarkGray),
        )),
    ];
    let p = Paragraph::new(lines).block(
        Block::default()
            .borders(Borders::ALL)
            .border_style(Style::default().fg(Color::Cyan))
            .title(" Keybindings "),
    );
    frame.render_widget(p, popup);
}

fn render_import_modal(frame: &mut Frame, area: Rect, state: &ImportModalState) {
    let popup = centered_rect(70, (state.items.len() as u16 + 7).clamp(9, 20), area);
    frame.render_widget(Clear, popup);
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Yellow))
        .title(" Import Untracked Servers (Space: toggle, Enter: import, Esc: cancel) ");

    let items: Vec<ListItem> = state
        .items
        .iter()
        .map(|(name, cfg, scopes, checked)| {
            let mark = if *checked { "[x] " } else { "[ ] " };
            let scope_names: Vec<&str> = scopes.iter().map(|s| s.short_name()).collect();
            ListItem::new(Line::from(vec![
                Span::styled(
                    mark,
                    Style::default().fg(if *checked {
                        Color::Green
                    } else {
                        Color::DarkGray
                    }),
                ),
                Span::raw(name),
                Span::styled(
                    format!(" [{}]  from: {}", cfg.type_label(), scope_names.join(", ")),
                    Style::default().fg(Color::DarkGray),
                ),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(block)
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(40, 52, 70))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");
    let mut ls = ListState::default();
    ls.select(Some(state.cursor));
    frame.render_stateful_widget(list, popup, &mut ls);
}

fn render_quick_group_modal(frame: &mut Frame, app: &App, area: Rect, scope: Scope, cursor: usize) {
    let names: Vec<String> = app.groups.groups.keys().cloned().collect();
    let popup = centered_rect(60, (names.len() as u16 + 6).clamp(8, 18), area);
    frame.render_widget(Clear, popup);
    let enabled_set = app.enabled.get(&scope);

    let items: Vec<ListItem> = names
        .iter()
        .map(|name| {
            let g = &app.groups.groups[name];
            let valid: Vec<&String> = g
                .servers
                .iter()
                .filter(|s| app.catalog.servers.contains_key(*s))
                .collect();
            let on = valid
                .iter()
                .filter(|s| enabled_set.is_some_and(|set| set.contains(**s)))
                .count();
            ListItem::new(Line::from(vec![
                Span::raw(name),
                Span::styled(
                    format!("  ({on}/{})", valid.len()),
                    Style::default().fg(Color::DarkGray),
                ),
            ]))
        })
        .collect();

    let list = List::new(items)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Magenta))
                .title(format!(" Toggle Group in {} ", scope.display_name())),
        )
        .highlight_style(
            Style::default()
                .bg(Color::Rgb(40, 52, 70))
                .add_modifier(Modifier::BOLD),
        )
        .highlight_symbol("▸ ");
    let mut ls = ListState::default();
    ls.select(Some(cursor));
    frame.render_stateful_widget(list, popup, &mut ls);
}

fn render_server_form_modal(frame: &mut Frame, area: Rect, form: &ServerFormState) {
    let popup = centered_rect(72, 16, area);
    frame.render_widget(Clear, popup);
    let title = if form.is_edit {
        " Edit MCP Server "
    } else {
        " Add MCP Server "
    };

    let field_line = |idx: usize, label: &str, value: &str, hint: &str| {
        let active = form.field_idx == idx;
        let label_style = if active {
            Style::default()
                .fg(Color::Cyan)
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default().fg(Color::DarkGray)
        };
        let cursor = if active && idx != 1 && !(idx == 0 && form.is_edit) {
            "_"
        } else {
            ""
        };
        Line::from(vec![
            Span::styled(format!("{label:<10}: "), label_style),
            Span::styled(
                format!("{value}{cursor}"),
                Style::default().fg(if active { Color::White } else { Color::Gray }),
            ),
            Span::styled(hint.to_string(), Style::default().fg(Color::DarkGray)),
        ])
    };

    let type_str = if form.is_local {
        "[Local (stdio)]  Remote (http)"
    } else {
        " Local (stdio)  [Remote (http)]"
    };

    let mut lines = vec![
        field_line(
            0,
            "Name",
            &form.name,
            if form.is_edit { "  (locked)" } else { "" },
        ),
        field_line(1, "Type", type_str, "  (Space/←/→)"),
        Line::from(""),
    ];

    if form.is_local {
        lines.push(field_line(2, "Command", &form.command, ""));
        lines.push(field_line(3, "Args", &form.args, "  (space-separated)"));
        lines.push(field_line(4, "Env", &form.env, "  (KEY=VAL, ...)"));
    } else {
        lines.push(field_line(2, "URL", &form.url, ""));
        lines.push(field_line(3, "Headers", &form.headers, "  (Key=Val, ...)"));
    }

    lines.push(Line::from(""));
    if let Some(err) = &form.error {
        lines.push(Line::from(Span::styled(
            format!("Error: {err}"),
            Style::default().fg(Color::Red),
        )));
    }
    lines.push(Line::from(Span::styled(
        "Tab/↑/↓: field  |  Enter: save  |  Esc: cancel",
        Style::default().fg(Color::DarkGray),
    )));

    let p = Paragraph::new(lines)
        .block(
            Block::default()
                .borders(Borders::ALL)
                .border_style(Style::default().fg(Color::Cyan))
                .title(title),
        )
        .wrap(Wrap { trim: false });
    frame.render_widget(p, popup);
}

fn render_group_form_modal(frame: &mut Frame, area: Rect, form: &GroupFormState) {
    let list_h = (form.candidates.len() as u16).clamp(4, 10);
    let popup = centered_rect(68, list_h + 10, area);
    frame.render_widget(Clear, popup);

    let title = if form.is_edit {
        " Edit Group "
    } else {
        " Add Group "
    };
    let block = Block::default()
        .borders(Borders::ALL)
        .border_style(Style::default().fg(Color::Cyan))
        .title(title);
    let inner = block.inner(popup);
    frame.render_widget(block, popup);

    let chunks = Layout::default()
        .direction(Direction::Vertical)
        .constraints([
            Constraint::Length(3),
            Constraint::Min(3),
            Constraint::Length(2),
        ])
        .split(inner);

    let name_cursor = if form.field_idx == 0 && !form.is_edit {
        "_"
    } else {
        ""
    };
    let desc_cursor = if form.field_idx == 1 { "_" } else { "" };
    let header_lines = vec![
        Line::from(vec![
            Span::styled(
                "Name       : ",
                Style::default().fg(if form.field_idx == 0 {
                    Color::Cyan
                } else {
                    Color::DarkGray
                }),
            ),
            Span::raw(format!("{}{}", form.name, name_cursor)),
        ]),
        Line::from(vec![
            Span::styled(
                "Description: ",
                Style::default().fg(if form.field_idx == 1 {
                    Color::Cyan
                } else {
                    Color::DarkGray
                }),
            ),
            Span::raw(format!("{}{}", form.description, desc_cursor)),
        ]),
        Line::from(Span::styled(
            "Members (Tab to focus, Space to toggle):",
            Style::default().fg(if form.field_idx == 2 {
                Color::Cyan
            } else {
                Color::DarkGray
            }),
        )),
    ];
    frame.render_widget(Paragraph::new(header_lines), chunks[0]);

    let items: Vec<ListItem> = form
        .candidates
        .iter()
        .map(|(n, checked)| {
            let mark = if *checked { "[x] " } else { "[ ] " };
            ListItem::new(Line::from(vec![
                Span::styled(
                    mark,
                    Style::default().fg(if *checked {
                        Color::Green
                    } else {
                        Color::DarkGray
                    }),
                ),
                Span::raw(n),
            ]))
        })
        .collect();
    let list = List::new(items)
        .highlight_style(if form.field_idx == 2 {
            Style::default()
                .bg(Color::Rgb(40, 52, 70))
                .add_modifier(Modifier::BOLD)
        } else {
            Style::default()
        })
        .highlight_symbol(if form.field_idx == 2 { "▸ " } else { "  " });
    let mut ls = ListState::default();
    if !form.candidates.is_empty() {
        ls.select(Some(form.server_cursor));
    }
    frame.render_stateful_widget(list, chunks[1], &mut ls);

    let mut foot_lines = Vec::new();
    if let Some(err) = &form.error {
        foot_lines.push(Line::from(Span::styled(
            format!("Error: {err}"),
            Style::default().fg(Color::Red),
        )));
    } else {
        foot_lines.push(Line::from(""));
    }
    foot_lines.push(Line::from(Span::styled(
        "Tab: field  |  Space: toggle member  |  Enter: save  |  Esc: cancel",
        Style::default().fg(Color::DarkGray),
    )));
    frame.render_widget(Paragraph::new(foot_lines), chunks[2]);
}
