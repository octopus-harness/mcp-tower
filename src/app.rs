use crate::config::{CatalogFile, GroupConfig, GroupsFile, Paths, Scope, ServerConfig};
use crate::targets;
use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tab {
    LocalOpencode,
    GlobalOpencode,
    GlobalAntigravity,
    Groups,
}

impl Tab {
    pub const ALL: [Tab; 4] = [
        Tab::LocalOpencode,
        Tab::GlobalOpencode,
        Tab::GlobalAntigravity,
        Tab::Groups,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Tab::LocalOpencode => "1 Local OpenCode",
            Tab::GlobalOpencode => "2 Global OpenCode",
            Tab::GlobalAntigravity => "3 Global Antigravity",
            Tab::Groups => "4 Groups",
        }
    }

    pub fn scope(self) -> Option<Scope> {
        match self {
            Tab::LocalOpencode => Some(Scope::LocalOpencode),
            Tab::GlobalOpencode => Some(Scope::GlobalOpencode),
            Tab::GlobalAntigravity => Some(Scope::GlobalAntigravity),
            Tab::Groups => None,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Tab::LocalOpencode => Tab::GlobalOpencode,
            Tab::GlobalOpencode => Tab::GlobalAntigravity,
            Tab::GlobalAntigravity => Tab::Groups,
            Tab::Groups => Tab::LocalOpencode,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Tab::LocalOpencode => Tab::Groups,
            Tab::GlobalOpencode => Tab::LocalOpencode,
            Tab::GlobalAntigravity => Tab::GlobalOpencode,
            Tab::Groups => Tab::GlobalAntigravity,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusKind {
    Info,
    Success,
    Error,
}

#[derive(Debug, Clone)]
pub struct StatusMessage {
    pub kind: StatusKind,
    pub text: String,
}

/// An item rendered in a scope tab's server list.
#[derive(Debug, Clone)]
pub struct ServerRow {
    pub name: String,
    pub config: Option<ServerConfig>,
    pub enabled_in_scope: bool,
    pub untracked: bool,
}

#[derive(Debug, Clone)]
pub struct ServerFormState {
    pub is_edit: bool,
    pub field_idx: usize,
    pub name: String,
    pub is_local: bool,
    pub command: String,
    pub args: String,
    pub env: String,
    pub url: String,
    pub headers: String,
    pub error: Option<String>,
}

impl ServerFormState {
    pub fn new_add() -> Self {
        Self {
            is_edit: false,
            field_idx: 0,
            name: String::new(),
            is_local: true,
            command: String::new(),
            args: String::new(),
            env: String::new(),
            url: String::new(),
            headers: String::new(),
            error: None,
        }
    }

    pub fn new_edit(name: &str, cfg: &ServerConfig) -> Self {
        match cfg {
            ServerConfig::Local { command, args, env } => Self {
                is_edit: true,
                field_idx: 2, // Start at Command when editing
                name: name.to_string(),
                is_local: true,
                command: command.clone(),
                args: join_args(args),
                env: format_kv(env),
                url: String::new(),
                headers: String::new(),
                error: None,
            },
            ServerConfig::Remote { url, headers } => Self {
                is_edit: true,
                field_idx: 2, // Start at URL when editing
                name: name.to_string(),
                is_local: false,
                command: String::new(),
                args: String::new(),
                env: String::new(),
                url: url.clone(),
                headers: format_kv(headers),
                error: None,
            },
        }
    }

    /// Field indices:
    /// 0: Name, 1: Type,
    /// Local:  2: Command, 3: Args, 4: Env
    /// Remote: 2: URL, 3: Headers
    pub fn field_count(&self) -> usize {
        if self.is_local {
            5
        } else {
            4
        }
    }

    pub fn active_text_mut(&mut self) -> Option<&mut String> {
        match (self.field_idx, self.is_local) {
            (0, _) if !self.is_edit => Some(&mut self.name),
            (2, true) => Some(&mut self.command),
            (3, true) => Some(&mut self.args),
            (4, true) => Some(&mut self.env),
            (2, false) => Some(&mut self.url),
            (3, false) => Some(&mut self.headers),
            _ => None,
        }
    }

    pub fn build(&self) -> Result<(String, ServerConfig), String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("Server name is required.".into());
        }
        if self.is_local {
            let command = self.command.trim().to_string();
            if command.is_empty() {
                return Err("Command is required for local servers.".into());
            }
            let args = parse_args(&self.args)?;
            let env = parse_kv(&self.env)?;
            Ok((name, ServerConfig::Local { command, args, env }))
        } else {
            let url = self.url.trim().to_string();
            if url.is_empty() {
                return Err("URL is required for remote servers.".into());
            }
            let headers = parse_kv(&self.headers)?;
            Ok((name, ServerConfig::Remote { url, headers }))
        }
    }
}

#[derive(Debug, Clone)]
pub struct GroupFormState {
    pub is_edit: bool,
    /// 0: Name, 1: Description, 2: Servers checklist
    pub field_idx: usize,
    pub name: String,
    pub description: String,
    pub candidates: Vec<(String, bool)>,
    pub server_cursor: usize,
    pub error: Option<String>,
}

impl GroupFormState {
    pub fn new_add(catalog: &CatalogFile) -> Self {
        let candidates = catalog.servers.keys().map(|k| (k.clone(), false)).collect();
        Self {
            is_edit: false,
            field_idx: 0,
            name: String::new(),
            description: String::new(),
            candidates,
            server_cursor: 0,
            error: None,
        }
    }

    pub fn new_edit(name: &str, group: &GroupConfig, catalog: &CatalogFile) -> Self {
        let selected: BTreeSet<&str> = group.servers.iter().map(String::as_str).collect();
        let mut all_names: BTreeSet<String> = catalog.servers.keys().cloned().collect();
        for s in &group.servers {
            all_names.insert(s.clone());
        }
        let candidates = all_names
            .into_iter()
            .map(|k| {
                let is_sel = selected.contains(k.as_str());
                (k, is_sel)
            })
            .collect();
        Self {
            is_edit: true,
            field_idx: 1,
            name: name.to_string(),
            description: group.description.clone(),
            candidates,
            server_cursor: 0,
            error: None,
        }
    }

    pub fn build(&self) -> Result<(String, GroupConfig), String> {
        let name = self.name.trim().to_string();
        if name.is_empty() {
            return Err("Group name is required.".into());
        }
        let servers: Vec<String> = self
            .candidates
            .iter()
            .filter(|(_, checked)| *checked)
            .map(|(n, _)| n.clone())
            .collect();
        Ok((
            name,
            GroupConfig {
                description: self.description.trim().to_string(),
                servers,
            },
        ))
    }
}

#[derive(Debug, Clone)]
pub struct ImportModalState {
    pub items: Vec<(String, ServerConfig, Vec<Scope>, bool)>,
    pub cursor: usize,
}

#[derive(Debug, Clone)]
pub enum Modal {
    None,
    ServerForm(ServerFormState),
    ConfirmDeleteServer(String),
    ImportServers(ImportModalState),
    GroupForm(GroupFormState),
    ConfirmDeleteGroup(String),
    QuickGroupApply { scope: Scope, cursor: usize },
    Help,
}

pub struct App {
    pub paths: Paths,
    pub tab: Tab,
    pub should_quit: bool,

    pub catalog: CatalogFile,
    pub groups: GroupsFile,
    pub enabled: BTreeMap<Scope, BTreeSet<String>>,
    pub scope_configs: BTreeMap<Scope, BTreeMap<String, ServerConfig>>,
    pub untracked: BTreeMap<String, (ServerConfig, Vec<Scope>)>,

    pub server_cursor: usize,
    pub group_cursor: usize,
    pub group_target_scope: Scope,

    pub filter: String,
    pub filter_mode: bool,

    pub modal: Modal,
    pub status: Option<StatusMessage>,
}

impl App {
    pub fn new(paths: Paths, initial_tab: Tab) -> anyhow::Result<Self> {
        let mut app = Self {
            paths,
            tab: initial_tab,
            should_quit: false,
            catalog: CatalogFile::default(),
            groups: GroupsFile::default(),
            enabled: BTreeMap::new(),
            scope_configs: BTreeMap::new(),
            untracked: BTreeMap::new(),
            server_cursor: 0,
            group_cursor: 0,
            group_target_scope: Scope::LocalOpencode,
            filter: String::new(),
            filter_mode: false,
            modal: Modal::None,
            status: None,
        };
        app.reload();
        Ok(app)
    }

    pub fn reload(&mut self) {
        let mut errors = Vec::new();

        match CatalogFile::load(&self.paths.tower_config_path) {
            Ok(c) => self.catalog = c,
            Err(e) => errors.push(format!("{e}")),
        }

        match GroupsFile::load(&self.paths.tower_groups_path) {
            Ok(g) => self.groups = g,
            Err(e) => errors.push(format!("{e}")),
        }

        self.enabled.clear();
        self.scope_configs.clear();
        for scope in Scope::ALL {
            match targets::enabled_server_names(scope, &self.paths) {
                Ok(set) => {
                    self.enabled.insert(scope, set);
                }
                Err(e) => {
                    self.enabled.insert(scope, BTreeSet::new());
                    errors.push(format!("{}: {e}", scope.display_name()));
                }
            }
            match targets::read_scope_servers(scope, &self.paths) {
                Ok(map) => {
                    self.scope_configs.insert(scope, map);
                }
                Err(_) => {
                    self.scope_configs.insert(scope, BTreeMap::new());
                }
            }
        }

        self.recompute_untracked();
        self.clamp_cursors();

        if !errors.is_empty() {
            self.set_status(StatusKind::Error, errors.join(" | "));
        }
    }

    fn recompute_untracked(&mut self) {
        let mut found: BTreeMap<String, (ServerConfig, Vec<Scope>)> = BTreeMap::new();
        for scope in Scope::ALL {
            if let Some(map) = self.scope_configs.get(&scope) {
                for (name, cfg) in map {
                    if self.catalog.servers.contains_key(name) {
                        continue;
                    }
                    found
                        .entry(name.clone())
                        .and_modify(|(_, scopes)| {
                            if !scopes.contains(&scope) {
                                scopes.push(scope);
                            }
                        })
                        .or_insert_with(|| (cfg.clone(), vec![scope]));
                }
            }
        }
        self.untracked = found;
    }

    pub fn set_status(&mut self, kind: StatusKind, text: impl Into<String>) {
        self.status = Some(StatusMessage {
            kind,
            text: text.into(),
        });
    }

    pub fn server_rows(&self, scope: Scope) -> Vec<ServerRow> {
        let enabled_set = self.enabled.get(&scope);
        let scope_map = self.scope_configs.get(&scope);
        let filter_lower = self.filter.to_lowercase();

        let mut rows = Vec::new();
        for (name, cfg) in &self.catalog.servers {
            if !filter_lower.is_empty() && !name.to_lowercase().contains(&filter_lower) {
                continue;
            }
            rows.push(ServerRow {
                name: name.clone(),
                config: Some(cfg.clone()),
                enabled_in_scope: enabled_set.is_some_and(|s| s.contains(name)),
                untracked: false,
            });
        }

        if let Some(set) = enabled_set {
            for name in set {
                if self.catalog.servers.contains_key(name) {
                    continue;
                }
                if !filter_lower.is_empty() && !name.to_lowercase().contains(&filter_lower) {
                    continue;
                }
                let cfg = scope_map.and_then(|m| m.get(name)).cloned();
                rows.push(ServerRow {
                    name: name.clone(),
                    config: cfg,
                    enabled_in_scope: true,
                    untracked: true,
                });
            }
        }

        rows
    }

    pub fn selected_server_row(&self) -> Option<ServerRow> {
        let scope = self.tab.scope()?;
        let rows = self.server_rows(scope);
        rows.get(self.server_cursor).cloned()
    }

    pub fn group_names(&self) -> Vec<String> {
        let filter_lower = self.filter.to_lowercase();
        self.groups
            .groups
            .keys()
            .filter(|n| filter_lower.is_empty() || n.to_lowercase().contains(&filter_lower))
            .cloned()
            .collect()
    }

    pub fn selected_group_name(&self) -> Option<String> {
        self.group_names().get(self.group_cursor).cloned()
    }

    pub fn groups_containing(&self, server_name: &str) -> Vec<String> {
        self.groups
            .groups
            .iter()
            .filter(|(_, g)| g.servers.iter().any(|s| s == server_name))
            .map(|(n, _)| n.clone())
            .collect()
    }

    pub fn clamp_cursors(&mut self) {
        if let Some(scope) = self.tab.scope() {
            let len = self.server_rows(scope).len();
            if len == 0 {
                self.server_cursor = 0;
            } else if self.server_cursor >= len {
                self.server_cursor = len - 1;
            }
        }
        let glen = self.group_names().len();
        if glen == 0 {
            self.group_cursor = 0;
        } else if self.group_cursor >= glen {
            self.group_cursor = glen - 1;
        }
    }

    pub fn handle_key(&mut self, key: KeyEvent) {
        // Ctrl+C quits from anywhere
        if key.modifiers.contains(KeyModifiers::CONTROL) && key.code == KeyCode::Char('c') {
            self.should_quit = true;
            return;
        }

        if !matches!(self.modal, Modal::None) {
            self.handle_modal_key(key);
            return;
        }

        if self.filter_mode {
            self.handle_filter_key(key);
            return;
        }

        match key.code {
            KeyCode::Char('q') => self.should_quit = true,
            KeyCode::Esc => {
                if !self.filter.is_empty() {
                    self.filter.clear();
                    self.clamp_cursors();
                    self.set_status(StatusKind::Info, "Cleared filter.");
                } else {
                    self.should_quit = true;
                }
            }
            KeyCode::Char('1') => self.switch_tab(Tab::LocalOpencode),
            KeyCode::Char('2') => self.switch_tab(Tab::GlobalOpencode),
            KeyCode::Char('3') => self.switch_tab(Tab::GlobalAntigravity),
            KeyCode::Char('4') => self.switch_tab(Tab::Groups),
            KeyCode::Tab => self.switch_tab(self.tab.next()),
            KeyCode::BackTab => self.switch_tab(self.tab.prev()),
            KeyCode::Char('r') => {
                self.reload();
                if self
                    .status
                    .as_ref()
                    .is_none_or(|s| s.kind != StatusKind::Error)
                {
                    self.set_status(StatusKind::Info, "Reloaded configs from disk.");
                }
            }
            KeyCode::Char('?') => self.modal = Modal::Help,
            KeyCode::Char('/') => {
                self.filter_mode = true;
                self.set_status(
                    StatusKind::Info,
                    "Filter mode: type to narrow list, Enter to apply, Esc to clear.",
                );
            }
            KeyCode::Char('i') => self.open_import_modal(),
            _ => {
                if let Some(scope) = self.tab.scope() {
                    self.handle_scope_key(key, scope);
                } else {
                    self.handle_groups_key(key);
                }
            }
        }
    }

    fn switch_tab(&mut self, tab: Tab) {
        self.tab = tab;
        self.clamp_cursors();
    }

    fn handle_filter_key(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.filter.clear();
                self.filter_mode = false;
                self.clamp_cursors();
            }
            KeyCode::Enter => {
                self.filter_mode = false;
                self.clamp_cursors();
            }
            KeyCode::Backspace => {
                self.filter.pop();
                self.clamp_cursors();
            }
            KeyCode::Char(c) => {
                self.filter.push(c);
                self.server_cursor = 0;
                self.group_cursor = 0;
            }
            _ => {}
        }
    }

    fn handle_scope_key(&mut self, key: KeyEvent, scope: Scope) {
        let len = self.server_rows(scope).len();
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                if len > 0 {
                    self.server_cursor = (self.server_cursor + 1) % len;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if len > 0 {
                    self.server_cursor = (self.server_cursor + len - 1) % len;
                }
            }
            KeyCode::Char(' ') | KeyCode::Enter => self.toggle_selected_server(scope),
            KeyCode::Char('x') => self.remove_selected_from_scope(scope),
            KeyCode::Char('a') => self.modal = Modal::ServerForm(ServerFormState::new_add()),
            KeyCode::Char('e') => {
                if let Some(row) = self.selected_server_row() {
                    if row.untracked {
                        self.set_status(
                            StatusKind::Info,
                            "Press 'i' to import this untracked server before editing.",
                        );
                    } else if let Some(cfg) = &row.config {
                        self.modal = Modal::ServerForm(ServerFormState::new_edit(&row.name, cfg));
                    }
                }
            }
            KeyCode::Char('d') => {
                if let Some(row) = self.selected_server_row() {
                    if row.untracked {
                        self.set_status(
                            StatusKind::Info,
                            "Server is not in catalog. Press 'x' to remove it from this file.",
                        );
                    } else {
                        self.modal = Modal::ConfirmDeleteServer(row.name);
                    }
                }
            }
            KeyCode::Char('g') => {
                if self.groups.groups.is_empty() {
                    self.set_status(
                        StatusKind::Info,
                        "No groups defined yet. Switch to tab 4 (Groups) and press 'a'.",
                    );
                } else {
                    self.modal = Modal::QuickGroupApply { scope, cursor: 0 };
                }
            }
            _ => {}
        }
    }

    fn handle_groups_key(&mut self, key: KeyEvent) {
        let len = self.group_names().len();
        match key.code {
            KeyCode::Down | KeyCode::Char('j') => {
                if len > 0 {
                    self.group_cursor = (self.group_cursor + 1) % len;
                }
            }
            KeyCode::Up | KeyCode::Char('k') => {
                if len > 0 {
                    self.group_cursor = (self.group_cursor + len - 1) % len;
                }
            }
            KeyCode::Char('s') | KeyCode::Right | KeyCode::Char('l') => {
                self.group_target_scope = self.group_target_scope.next();
            }
            KeyCode::Left | KeyCode::Char('h') => {
                self.group_target_scope = self.group_target_scope.prev();
            }
            KeyCode::Char(' ') | KeyCode::Enter => {
                if let Some(name) = self.selected_group_name() {
                    self.apply_group_toggle(&name, self.group_target_scope);
                }
            }
            KeyCode::Char('a') => {
                self.modal = Modal::GroupForm(GroupFormState::new_add(&self.catalog));
            }
            KeyCode::Char('e') => {
                if let Some(name) = self.selected_group_name() {
                    if let Some(group) = self.groups.groups.get(&name) {
                        self.modal =
                            Modal::GroupForm(GroupFormState::new_edit(&name, group, &self.catalog));
                    }
                }
            }
            KeyCode::Char('d') => {
                if let Some(name) = self.selected_group_name() {
                    self.modal = Modal::ConfirmDeleteGroup(name);
                }
            }
            _ => {}
        }
    }

    fn toggle_selected_server(&mut self, scope: Scope) {
        let Some(row) = self.selected_server_row() else {
            return;
        };
        if row.untracked {
            self.set_status(
                StatusKind::Info,
                format!(
                    "\"{}\" is untracked. Press 'i' to import into config.yml first, or 'x' to remove.",
                    row.name
                ),
            );
            return;
        }
        let Some(cfg) = row.config else {
            return;
        };
        match targets::toggle_server(scope, &self.paths, &row.name, &cfg) {
            Ok(now_enabled) => {
                self.reload();
                let verb = if now_enabled { "Enabled" } else { "Disabled" };
                self.set_status(
                    StatusKind::Success,
                    format!("{verb} \"{}\" in {}.", row.name, scope.display_name()),
                );
            }
            Err(e) => self.set_status(StatusKind::Error, format!("Toggle failed: {e}")),
        }
    }

    fn remove_selected_from_scope(&mut self, scope: Scope) {
        let Some(row) = self.selected_server_row() else {
            return;
        };
        if !row.enabled_in_scope {
            self.set_status(
                StatusKind::Info,
                format!(
                    "\"{}\" is not present in {}.",
                    row.name,
                    scope.display_name()
                ),
            );
            return;
        }
        match targets::disable_server(scope, &self.paths, &row.name) {
            Ok(true) => {
                self.reload();
                self.set_status(
                    StatusKind::Success,
                    format!("Removed \"{}\" from {}.", row.name, scope.display_name()),
                );
            }
            Ok(false) => {}
            Err(e) => self.set_status(StatusKind::Error, format!("Remove failed: {e}")),
        }
    }

    fn apply_group_toggle(&mut self, group_name: &str, scope: Scope) {
        let Some(group) = self.groups.groups.get(group_name).cloned() else {
            return;
        };
        match targets::toggle_group(scope, &self.paths, &self.catalog, &group) {
            Ok(outcome) => {
                self.reload();
                if outcome.changed.is_empty() {
                    self.set_status(
                        StatusKind::Info,
                        format!(
                            "Group \"{group_name}\" made no changes in {}.",
                            scope.display_name()
                        ),
                    );
                } else {
                    let verb = if outcome.enabled {
                        "Enabled"
                    } else {
                        "Disabled"
                    };
                    let mut msg = format!(
                        "{verb} group \"{group_name}\" in {}: {}",
                        scope.display_name(),
                        outcome.changed.join(", ")
                    );
                    if !outcome.missing_from_catalog.is_empty() {
                        msg.push_str(&format!(
                            " (missing: {})",
                            outcome.missing_from_catalog.join(", ")
                        ));
                    }
                    self.set_status(StatusKind::Success, msg);
                }
            }
            Err(e) => self.set_status(StatusKind::Error, format!("Group toggle failed: {e}")),
        }
    }

    fn open_import_modal(&mut self) {
        self.reload();
        if self.untracked.is_empty() {
            self.set_status(
                StatusKind::Info,
                "No untracked servers found in target configs.",
            );
            return;
        }
        let items = self
            .untracked
            .iter()
            .map(|(name, (cfg, scopes))| (name.clone(), cfg.clone(), scopes.clone(), true))
            .collect();
        self.modal = Modal::ImportServers(ImportModalState { items, cursor: 0 });
    }

    fn handle_modal_key(&mut self, key: KeyEvent) {
        let modal = std::mem::replace(&mut self.modal, Modal::None);
        match modal {
            Modal::None => {}
            Modal::Help => {
                if !matches!(
                    key.code,
                    KeyCode::Esc | KeyCode::Enter | KeyCode::Char('q') | KeyCode::Char('?')
                ) {
                    self.modal = Modal::Help;
                }
            }
            Modal::ConfirmDeleteServer(name) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    self.catalog.servers.remove(&name);
                    match self.catalog.save(&self.paths.tower_config_path) {
                        Ok(()) => {
                            self.reload();
                            self.set_status(
                                StatusKind::Success,
                                format!("Deleted \"{name}\" from config.yml."),
                            );
                        }
                        Err(e) => {
                            self.reload();
                            self.set_status(StatusKind::Error, format!("Save failed: {e}"));
                        }
                    }
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.set_status(StatusKind::Info, "Delete cancelled.");
                }
                _ => self.modal = Modal::ConfirmDeleteServer(name),
            },
            Modal::ConfirmDeleteGroup(name) => match key.code {
                KeyCode::Char('y') | KeyCode::Char('Y') | KeyCode::Enter => {
                    self.groups.groups.remove(&name);
                    match self.groups.save(&self.paths.tower_groups_path) {
                        Ok(()) => {
                            self.reload();
                            self.set_status(
                                StatusKind::Success,
                                format!("Deleted group \"{name}\" from groups.yml."),
                            );
                        }
                        Err(e) => {
                            self.reload();
                            self.set_status(StatusKind::Error, format!("Save failed: {e}"));
                        }
                    }
                }
                KeyCode::Char('n') | KeyCode::Char('N') | KeyCode::Esc => {
                    self.set_status(StatusKind::Info, "Delete cancelled.");
                }
                _ => self.modal = Modal::ConfirmDeleteGroup(name),
            },
            Modal::ImportServers(mut state) => match key.code {
                KeyCode::Esc => {}
                KeyCode::Down | KeyCode::Char('j') => {
                    if !state.items.is_empty() {
                        state.cursor = (state.cursor + 1) % state.items.len();
                    }
                    self.modal = Modal::ImportServers(state);
                }
                KeyCode::Up | KeyCode::Char('k') => {
                    if !state.items.is_empty() {
                        state.cursor = (state.cursor + state.items.len() - 1) % state.items.len();
                    }
                    self.modal = Modal::ImportServers(state);
                }
                KeyCode::Char(' ') => {
                    if let Some(item) = state.items.get_mut(state.cursor) {
                        item.3 = !item.3;
                    }
                    self.modal = Modal::ImportServers(state);
                }
                KeyCode::Enter => {
                    let mut imported = Vec::new();
                    for (name, cfg, _, checked) in state.items {
                        if checked {
                            self.catalog.servers.insert(name.clone(), cfg);
                            imported.push(name);
                        }
                    }
                    if imported.is_empty() {
                        self.set_status(StatusKind::Info, "No servers selected for import.");
                    } else {
                        match self.catalog.save(&self.paths.tower_config_path) {
                            Ok(()) => {
                                self.reload();
                                self.set_status(
                                    StatusKind::Success,
                                    format!(
                                        "Imported {} server(s): {}",
                                        imported.len(),
                                        imported.join(", ")
                                    ),
                                );
                            }
                            Err(e) => {
                                self.reload();
                                self.set_status(StatusKind::Error, format!("Import failed: {e}"));
                            }
                        }
                    }
                }
                _ => self.modal = Modal::ImportServers(state),
            },
            Modal::QuickGroupApply { scope, mut cursor } => {
                let names: Vec<String> = self.groups.groups.keys().cloned().collect();
                match key.code {
                    KeyCode::Esc | KeyCode::Char('g') => {}
                    KeyCode::Down | KeyCode::Char('j') => {
                        if !names.is_empty() {
                            cursor = (cursor + 1) % names.len();
                        }
                        self.modal = Modal::QuickGroupApply { scope, cursor };
                    }
                    KeyCode::Up | KeyCode::Char('k') => {
                        if !names.is_empty() {
                            cursor = (cursor + names.len() - 1) % names.len();
                        }
                        self.modal = Modal::QuickGroupApply { scope, cursor };
                    }
                    KeyCode::Enter | KeyCode::Char(' ') => {
                        if let Some(group_name) = names.get(cursor) {
                            self.apply_group_toggle(group_name, scope);
                        }
                    }
                    _ => self.modal = Modal::QuickGroupApply { scope, cursor },
                }
            }
            Modal::ServerForm(form) => self.handle_server_form_key(key, form),
            Modal::GroupForm(form) => self.handle_group_form_key(key, form),
        }
    }

    fn handle_server_form_key(&mut self, key: KeyEvent, mut form: ServerFormState) {
        let count = form.field_count();
        match key.code {
            KeyCode::Esc => {}
            KeyCode::Tab | KeyCode::Down => {
                form.field_idx = (form.field_idx + 1) % count;
                if form.is_edit && form.field_idx == 0 {
                    form.field_idx = 1;
                }
                self.modal = Modal::ServerForm(form);
            }
            KeyCode::BackTab | KeyCode::Up => {
                form.field_idx = (form.field_idx + count - 1) % count;
                if form.is_edit && form.field_idx == 0 {
                    form.field_idx = count - 1;
                }
                self.modal = Modal::ServerForm(form);
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char(' ') if form.field_idx == 1 => {
                form.is_local = !form.is_local;
                if form.field_idx >= form.field_count() {
                    form.field_idx = form.field_count() - 1;
                }
                self.modal = Modal::ServerForm(form);
            }
            KeyCode::Enter => match form.build() {
                Ok((name, cfg)) => {
                    self.catalog.servers.insert(name.clone(), cfg.clone());
                    if let Err(e) = self.catalog.save(&self.paths.tower_config_path) {
                        form.error = Some(format!("Failed to save config.yml: {e}"));
                        self.modal = Modal::ServerForm(form);
                        return;
                    }
                    let updated_scopes = if form.is_edit {
                        targets::sync_server_if_enabled(&self.paths, &name, &cfg)
                            .unwrap_or_default()
                    } else {
                        Vec::new()
                    };
                    self.reload();
                    if updated_scopes.is_empty() {
                        let verb = if form.is_edit { "Updated" } else { "Added" };
                        self.set_status(
                            StatusKind::Success,
                            format!("{verb} \"{name}\" in config.yml."),
                        );
                    } else {
                        let scope_list: Vec<&str> =
                            updated_scopes.iter().map(|s| s.short_name()).collect();
                        self.set_status(
                            StatusKind::Success,
                            format!(
                                "Updated \"{name}\" and synced to: {}.",
                                scope_list.join(", ")
                            ),
                        );
                    }
                }
                Err(msg) => {
                    form.error = Some(msg);
                    self.modal = Modal::ServerForm(form);
                }
            },
            KeyCode::Backspace => {
                if let Some(buf) = form.active_text_mut() {
                    buf.pop();
                }
                self.modal = Modal::ServerForm(form);
            }
            KeyCode::Char(c) => {
                if let Some(buf) = form.active_text_mut() {
                    buf.push(c);
                }
                self.modal = Modal::ServerForm(form);
            }
            _ => self.modal = Modal::ServerForm(form),
        }
    }

    fn handle_group_form_key(&mut self, key: KeyEvent, mut form: GroupFormState) {
        match key.code {
            KeyCode::Esc => {}
            KeyCode::Tab => {
                form.field_idx = (form.field_idx + 1) % 3;
                if form.is_edit && form.field_idx == 0 {
                    form.field_idx = 1;
                }
                self.modal = Modal::GroupForm(form);
            }
            KeyCode::BackTab => {
                form.field_idx = (form.field_idx + 2) % 3;
                if form.is_edit && form.field_idx == 0 {
                    form.field_idx = 2;
                }
                self.modal = Modal::GroupForm(form);
            }
            KeyCode::Down | KeyCode::Char('j') if form.field_idx == 2 => {
                if !form.candidates.is_empty() {
                    form.server_cursor = (form.server_cursor + 1) % form.candidates.len();
                }
                self.modal = Modal::GroupForm(form);
            }
            KeyCode::Up | KeyCode::Char('k') if form.field_idx == 2 => {
                if !form.candidates.is_empty() {
                    form.server_cursor =
                        (form.server_cursor + form.candidates.len() - 1) % form.candidates.len();
                }
                self.modal = Modal::GroupForm(form);
            }
            KeyCode::Char(' ') if form.field_idx == 2 => {
                if let Some(item) = form.candidates.get_mut(form.server_cursor) {
                    item.1 = !item.1;
                }
                self.modal = Modal::GroupForm(form);
            }
            KeyCode::Enter => match form.build() {
                Ok((name, cfg)) => {
                    self.groups.groups.insert(name.clone(), cfg);
                    if let Err(e) = self.groups.save(&self.paths.tower_groups_path) {
                        form.error = Some(format!("Failed to save groups.yml: {e}"));
                        self.modal = Modal::GroupForm(form);
                        return;
                    }
                    self.reload();
                    let verb = if form.is_edit { "Updated" } else { "Added" };
                    self.set_status(
                        StatusKind::Success,
                        format!("{verb} group \"{name}\" in groups.yml."),
                    );
                }
                Err(msg) => {
                    form.error = Some(msg);
                    self.modal = Modal::GroupForm(form);
                }
            },
            KeyCode::Backspace => {
                match form.field_idx {
                    0 if !form.is_edit => {
                        form.name.pop();
                    }
                    1 => {
                        form.description.pop();
                    }
                    _ => {}
                }
                self.modal = Modal::GroupForm(form);
            }
            KeyCode::Char(c) => {
                match form.field_idx {
                    0 if !form.is_edit => form.name.push(c),
                    1 => form.description.push(c),
                    _ => {}
                }
                self.modal = Modal::GroupForm(form);
            }
            _ => self.modal = Modal::GroupForm(form),
        }
    }
}

fn parse_args(raw: &str) -> Result<Vec<String>, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(Vec::new());
    }
    shlex::split(trimmed).ok_or_else(|| "Unmatched quote in args.".into())
}

fn join_args(args: &[String]) -> String {
    args.iter()
        .map(|a| {
            if a.contains(' ') || a.contains('\t') || a.contains('"') || a.contains('\'') {
                shlex::try_quote(a)
                    .map(|c| c.into_owned())
                    .unwrap_or_else(|_| a.clone())
            } else {
                a.clone()
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// Parse `KEY=VALUE` pairs separated by commas or semicolons (or spaces when unambiguous).
fn parse_kv(raw: &str) -> Result<BTreeMap<String, String>, String> {
    let mut map = BTreeMap::new();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(map);
    }

    let separator = if trimmed.contains(';') { ';' } else { ',' };

    for part in trimmed.split(separator) {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let Some((k, v)) = p.split_once('=') else {
            return Err(format!(
                "Invalid entry \"{p}\": expected KEY=VALUE separated by commas."
            ));
        };
        let key = k.trim();
        if key.is_empty() {
            return Err(format!("Empty key in \"{p}\"."));
        }
        map.insert(key.to_string(), v.trim().to_string());
    }
    Ok(map)
}

fn format_kv(map: &BTreeMap<String, String>) -> String {
    map.iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join(", ")
}
