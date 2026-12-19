use crate::config::{CatalogFile, GroupsFile, Paths, Scope};
use crate::targets;
use anyhow::{bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "mcp-tower",
    version,
    about = "TUI and CLI for managing MCP servers across OpenCode and Antigravity"
)]
pub struct Cli {
    /// Directory containing project-local opencode.json
    #[arg(long, short = 'd', default_value = ".")]
    pub dir: PathBuf,

    /// Initial tab when launching the TUI
    #[arg(long, short = 't', value_enum, default_value_t = TabArg::Local)]
    pub tab: TabArg,

    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum TabArg {
    Local,
    Opencode,
    Antigravity,
    Groups,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// List catalog servers, untracked servers, and groups
    List {
        /// Restrict status display to a single scope
        #[arg(long, short = 's', value_enum)]
        scope: Option<Scope>,

        /// Output as JSON
        #[arg(long)]
        json: bool,
    },

    /// Enable a catalog server in the given scope
    Enable {
        /// Server name from ~/.config/mcp_tower/config.yml
        name: String,

        /// Target scope
        #[arg(long, short = 's', value_enum)]
        scope: Scope,
    },

    /// Disable (remove) a server from the given scope
    Disable {
        /// Server name
        name: String,

        /// Target scope
        #[arg(long, short = 's', value_enum)]
        scope: Scope,
    },

    /// Manage or toggle MCP server groups
    Group {
        #[command(subcommand)]
        action: GroupCommand,
    },

    /// Import untracked servers discovered in existing target configs into config.yml
    Import,
}

#[derive(Debug, Subcommand)]
pub enum GroupCommand {
    /// List defined groups
    List,

    /// Additively toggle a group in the given scope
    Toggle {
        /// Group name from ~/.config/mcp_tower/groups.yml
        name: String,

        /// Target scope
        #[arg(long, short = 's', value_enum)]
        scope: Scope,
    },
}

#[derive(Serialize)]
struct ListJsonOutput {
    servers: Vec<ServerListJson>,
    untracked: Vec<UntrackedJson>,
    groups: Vec<GroupListJson>,
}

#[derive(Serialize)]
struct ServerListJson {
    name: String,
    #[serde(rename = "type")]
    server_type: String,
    enabled: Vec<Scope>,
}

#[derive(Serialize)]
struct UntrackedJson {
    name: String,
    #[serde(rename = "type")]
    server_type: String,
    scopes: Vec<Scope>,
}

#[derive(Serialize)]
struct GroupListJson {
    name: String,
    description: String,
    servers: Vec<String>,
}

pub fn run_command(cmd: Command, paths: &Paths) -> Result<()> {
    match cmd {
        Command::List { scope, json } => cmd_list(paths, scope, json),
        Command::Enable { name, scope } => cmd_enable(paths, &name, scope),
        Command::Disable { name, scope } => cmd_disable(paths, &name, scope),
        Command::Group { action } => match action {
            GroupCommand::List => cmd_group_list(paths),
            GroupCommand::Toggle { name, scope } => cmd_group_toggle(paths, &name, scope),
        },
        Command::Import => cmd_import(paths),
    }
}

fn cmd_list(paths: &Paths, filter_scope: Option<Scope>, as_json: bool) -> Result<()> {
    let catalog = CatalogFile::load(&paths.tower_config_path)?;
    let groups = GroupsFile::load(&paths.tower_groups_path)?;
    let untracked = targets::discover_untracked(&catalog, paths)?;

    let scopes: Vec<Scope> = match filter_scope {
        Some(s) => vec![s],
        None => Scope::ALL.to_vec(),
    };

    let mut enabled_by_scope: Vec<(Scope, BTreeSet<String>)> = Vec::with_capacity(scopes.len());
    for s in &scopes {
        enabled_by_scope.push((*s, targets::enabled_server_names(*s, paths)?));
    }

    if as_json {
        let servers = catalog
            .servers
            .iter()
            .map(|(name, cfg)| {
                let enabled: Vec<Scope> = enabled_by_scope
                    .iter()
                    .filter(|(_, set)| set.contains(name))
                    .map(|(s, _)| *s)
                    .collect();
                ServerListJson {
                    name: name.clone(),
                    server_type: cfg.type_label().to_string(),
                    enabled,
                }
            })
            .collect();

        let untracked_json = untracked
            .iter()
            .filter_map(|(name, (cfg, found_scopes))| {
                let filtered: Vec<Scope> = found_scopes
                    .iter()
                    .copied()
                    .filter(|s| scopes.contains(s))
                    .collect();
                if filtered.is_empty() {
                    return None;
                }
                Some(UntrackedJson {
                    name: name.clone(),
                    server_type: cfg.type_label().to_string(),
                    scopes: filtered,
                })
            })
            .collect();

        let groups_json = groups
            .groups
            .iter()
            .map(|(name, g)| GroupListJson {
                name: name.clone(),
                description: g.description.clone(),
                servers: g.servers.clone(),
            })
            .collect();

        let payload = ListJsonOutput {
            servers,
            untracked: untracked_json,
            groups: groups_json,
        };
        println!("{}", serde_json::to_string_pretty(&payload)?);
        return Ok(());
    }

    println!("Catalog: {}", paths.tower_config_path.display());
    if catalog.servers.is_empty() {
        println!("  (no catalog servers configured)");
    } else {
        for (name, cfg) in &catalog.servers {
            let flags: Vec<String> = enabled_by_scope
                .iter()
                .map(|(s, set)| {
                    let mark = if set.contains(name) { "x" } else { " " };
                    format!("[{mark}] {}", s.short_name())
                })
                .collect();
            println!(
                "  {:<24} {:<6}  {}",
                name,
                cfg.type_label(),
                flags.join("  ")
            );
        }
    }

    let visible_untracked: Vec<_> = untracked
        .iter()
        .filter_map(|(name, (cfg, found_scopes))| {
            let filtered: Vec<&'static str> = found_scopes
                .iter()
                .filter(|s| scopes.contains(s))
                .map(|s| s.short_name())
                .collect();
            if filtered.is_empty() {
                None
            } else {
                Some((name, cfg, filtered))
            }
        })
        .collect();

    if !visible_untracked.is_empty() {
        println!("\nUntracked (found in target configs, missing from catalog):");
        for (name, cfg, where_found) in visible_untracked {
            println!(
                "  {:<24} {:<6}  ({})",
                name,
                cfg.type_label(),
                where_found.join(", ")
            );
        }
    }

    if !groups.groups.is_empty() {
        println!("\nGroups: {}", paths.tower_groups_path.display());
        for (name, g) in &groups.groups {
            let desc = if g.description.is_empty() {
                String::new()
            } else {
                format!(" — {}", g.description)
            };
            println!("  {name} [{}]{desc}", g.servers.join(", "));
        }
    }

    Ok(())
}

fn cmd_enable(paths: &Paths, name: &str, scope: Scope) -> Result<()> {
    let catalog = CatalogFile::load(&paths.tower_config_path)?;
    let Some(cfg) = catalog.servers.get(name) else {
        bail!(
            "Server \"{name}\" not found in {}. Add it first or run `mcp-tower import`.",
            paths.tower_config_path.display()
        );
    };
    targets::enable_server(scope, paths, name, cfg)?;
    println!(
        "Enabled \"{name}\" in {} ({})",
        scope.display_name(),
        scope.target_path(paths).display()
    );
    Ok(())
}

fn cmd_disable(paths: &Paths, name: &str, scope: Scope) -> Result<()> {
    let removed = targets::disable_server(scope, paths, name)?;
    if removed {
        println!(
            "Disabled \"{name}\" in {} ({})",
            scope.display_name(),
            scope.target_path(paths).display()
        );
    } else {
        println!("\"{name}\" was not enabled in {}", scope.display_name());
    }
    Ok(())
}

fn cmd_group_list(paths: &Paths) -> Result<()> {
    let groups = GroupsFile::load(&paths.tower_groups_path)?;
    if groups.groups.is_empty() {
        println!("No groups defined in {}", paths.tower_groups_path.display());
        return Ok(());
    }
    for (name, g) in &groups.groups {
        let desc = if g.description.is_empty() {
            String::new()
        } else {
            format!(" — {}", g.description)
        };
        println!("{name} [{}]{desc}", g.servers.join(", "));
    }
    Ok(())
}

fn cmd_group_toggle(paths: &Paths, name: &str, scope: Scope) -> Result<()> {
    let catalog = CatalogFile::load(&paths.tower_config_path)?;
    let groups = GroupsFile::load(&paths.tower_groups_path)?;
    let Some(group) = groups.groups.get(name) else {
        bail!(
            "Group \"{name}\" not found in {}",
            paths.tower_groups_path.display()
        );
    };

    let outcome = targets::toggle_group(scope, paths, &catalog, group)?;
    if outcome.changed.is_empty() {
        println!(
            "No changes made for group \"{name}\" in {}",
            scope.display_name()
        );
    } else {
        let verb = if outcome.enabled {
            "Enabled"
        } else {
            "Disabled"
        };
        println!(
            "{verb} group \"{name}\" in {}: {}",
            scope.display_name(),
            outcome.changed.join(", ")
        );
    }
    if !outcome.missing_from_catalog.is_empty() {
        eprintln!(
            "Warning: group \"{name}\" references servers missing from catalog: {}",
            outcome.missing_from_catalog.join(", ")
        );
    }
    Ok(())
}

fn cmd_import(paths: &Paths) -> Result<()> {
    let mut catalog = CatalogFile::load(&paths.tower_config_path)?;
    let untracked = targets::discover_untracked(&catalog, paths)?;
    if untracked.is_empty() {
        println!("No untracked servers found.");
        return Ok(());
    }

    let mut imported = Vec::new();
    for (name, (cfg, _)) in untracked {
        catalog.servers.insert(name.clone(), cfg);
        imported.push(name);
    }
    catalog.save(&paths.tower_config_path)?;
    println!(
        "Imported {} server(s) into {}: {}",
        imported.len(),
        paths.tower_config_path.display(),
        imported.join(", ")
    );
    Ok(())
}
