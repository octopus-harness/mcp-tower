use anyhow::{Context, Result};
use clap::ValueEnum;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use tempfile::NamedTempFile;

/// Filesystem paths used by MCP Tower.
///
/// Injectable so tests can run completely isolated in a temporary directory.
#[derive(Debug, Clone)]
pub struct Paths {
    pub tower_config_path: PathBuf,
    pub tower_groups_path: PathBuf,
    pub local_opencode_path: PathBuf,
    pub global_opencode_path: PathBuf,
    pub global_antigravity_path: PathBuf,
}

impl Paths {
    /// Resolve paths from the user's home directory and optional env overrides:
    /// - `MCP_TOWER_CONFIG_DIR` (defaults to `$XDG_CONFIG_HOME/mcp_tower` or `~/.config/mcp_tower`)
    /// - `OPENCODE_CONFIG_DIR` (defaults to `$XDG_CONFIG_HOME/opencode` or `~/.config/opencode`)
    /// - `ANTIGRAVITY_MCP_CONFIG` (defaults to `~/.gemini/antigravity/mcp_config.json`)
    pub fn resolve(local_dir: &Path) -> Result<Self> {
        let home = dirs::home_dir().context("Could not determine home directory")?;
        let xdg_config = std::env::var_os("XDG_CONFIG_HOME")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"));

        let tower_dir = std::env::var_os("MCP_TOWER_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| xdg_config.join("mcp_tower"));

        let opencode_dir = std::env::var_os("OPENCODE_CONFIG_DIR")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| xdg_config.join("opencode"));

        let antigravity_path = std::env::var_os("ANTIGRAVITY_MCP_CONFIG")
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                home.join(".gemini")
                    .join("antigravity")
                    .join("mcp_config.json")
            });

        Ok(Self {
            tower_config_path: tower_dir.join("config.yml"),
            tower_groups_path: tower_dir.join("groups.yml"),
            local_opencode_path: local_dir.join("opencode.json"),
            global_opencode_path: opencode_dir.join("opencode.json"),
            global_antigravity_path: antigravity_path,
        })
    }

    pub fn local_dir(&self) -> &Path {
        self.local_opencode_path
            .parent()
            .unwrap_or_else(|| Path::new("."))
    }
}

/// Target configuration scope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, ValueEnum, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    #[value(name = "local")]
    LocalOpencode,
    #[value(name = "opencode")]
    GlobalOpencode,
    #[value(name = "antigravity")]
    GlobalAntigravity,
}

impl Scope {
    pub const ALL: [Scope; 3] = [
        Scope::LocalOpencode,
        Scope::GlobalOpencode,
        Scope::GlobalAntigravity,
    ];

    pub fn short_name(self) -> &'static str {
        match self {
            Scope::LocalOpencode => "local",
            Scope::GlobalOpencode => "opencode",
            Scope::GlobalAntigravity => "antigravity",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Scope::LocalOpencode => "Local OpenCode",
            Scope::GlobalOpencode => "Global OpenCode",
            Scope::GlobalAntigravity => "Global Antigravity",
        }
    }

    pub fn target_path(self, paths: &Paths) -> &Path {
        match self {
            Scope::LocalOpencode => &paths.local_opencode_path,
            Scope::GlobalOpencode => &paths.global_opencode_path,
            Scope::GlobalAntigravity => &paths.global_antigravity_path,
        }
    }

    pub fn next(self) -> Self {
        match self {
            Scope::LocalOpencode => Scope::GlobalOpencode,
            Scope::GlobalOpencode => Scope::GlobalAntigravity,
            Scope::GlobalAntigravity => Scope::LocalOpencode,
        }
    }

    pub fn prev(self) -> Self {
        match self {
            Scope::LocalOpencode => Scope::GlobalAntigravity,
            Scope::GlobalOpencode => Scope::LocalOpencode,
            Scope::GlobalAntigravity => Scope::GlobalOpencode,
        }
    }
}

impl std::fmt::Display for Scope {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.short_name())
    }
}

/// Canonical representation of an MCP server in `~/.config/mcp_tower/config.yml`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum ServerConfig {
    Local {
        command: String,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        args: Vec<String>,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        env: BTreeMap<String, String>,
    },
    Remote {
        url: String,
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        headers: BTreeMap<String, String>,
    },
}

impl ServerConfig {
    pub fn type_label(&self) -> &'static str {
        match self {
            ServerConfig::Local { .. } => "stdio",
            ServerConfig::Remote { .. } => "remote",
        }
    }
}

/// Canonical catalog file: `~/.config/mcp_tower/config.yml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogFile {
    #[serde(default)]
    pub servers: BTreeMap<String, ServerConfig>,
}

impl CatalogFile {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read catalog file {}", path.display()))?;
        if content.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_yaml_ng::from_str(&content)
            .with_context(|| format!("Failed to parse catalog YAML {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut yaml =
            serde_yaml_ng::to_string(self).context("Failed to serialize catalog YAML")?;
        if !yaml.ends_with('\n') {
            yaml.push('\n');
        }
        write_bytes_atomic(path, yaml.as_bytes())
    }
}

/// A named group of MCP server names in `~/.config/mcp_tower/groups.yml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupConfig {
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    #[serde(default)]
    pub servers: Vec<String>,
}

/// Groups file: `~/.config/mcp_tower/groups.yml`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct GroupsFile {
    #[serde(default)]
    pub groups: BTreeMap<String, GroupConfig>,
}

impl GroupsFile {
    pub fn load(path: &Path) -> Result<Self> {
        if !path.exists() {
            return Ok(Self::default());
        }
        let content = fs::read_to_string(path)
            .with_context(|| format!("Failed to read groups file {}", path.display()))?;
        if content.trim().is_empty() {
            return Ok(Self::default());
        }
        serde_yaml_ng::from_str(&content)
            .with_context(|| format!("Failed to parse groups YAML {}", path.display()))
    }

    pub fn save(&self, path: &Path) -> Result<()> {
        let mut yaml = serde_yaml_ng::to_string(self).context("Failed to serialize groups YAML")?;
        if !yaml.ends_with('\n') {
            yaml.push('\n');
        }
        write_bytes_atomic(path, yaml.as_bytes())
    }
}

/// Resolve the real destination path for writing so symlinks are preserved.
pub fn resolve_write_path(path: &Path) -> Result<PathBuf> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() => match fs::canonicalize(path) {
            Ok(real) => Ok(real),
            Err(_) => {
                // Dangling symlink: resolve link target relative to parent dir
                let target = fs::read_link(path)
                    .with_context(|| format!("Failed to read symlink {}", path.display()))?;
                if target.is_absolute() {
                    Ok(target)
                } else {
                    let parent = path.parent().unwrap_or_else(|| Path::new("."));
                    Ok(parent.join(target))
                }
            }
        },
        _ => Ok(path.to_path_buf()),
    }
}

/// Atomically write bytes to `path` while preserving symlinks and existing file permissions.
pub fn write_bytes_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let resolved = resolve_write_path(path)?;
    let parent = resolved
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent)
        .with_context(|| format!("Failed to create directory {}", parent.display()))?;

    let existing_perms = fs::metadata(&resolved).ok().map(|m| m.permissions());

    let mut tmp = NamedTempFile::new_in(parent)
        .with_context(|| format!("Failed to create temp file in {}", parent.display()))?;
    tmp.write_all(bytes)
        .with_context(|| format!("Failed to write temp file for {}", resolved.display()))?;
    tmp.flush()
        .with_context(|| format!("Failed to flush temp file for {}", resolved.display()))?;

    if let Some(perms) = existing_perms {
        let _ = fs::set_permissions(tmp.path(), perms);
    }

    tmp.persist(&resolved)
        .map_err(|e| e.error)
        .with_context(|| format!("Failed to atomically replace {}", resolved.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn catalog_yaml_round_trip() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("mcp_tower/config.yml");

        let mut env = BTreeMap::new();
        env.insert("DEBUG".into(), "true".into());
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".into(), "Bearer tok".into());

        let mut catalog = CatalogFile::default();
        catalog.servers.insert(
            "godot".into(),
            ServerConfig::Local {
                command: "npx".into(),
                args: vec!["-y".into(), "@coding-solo/godot-mcp".into()],
                env,
            },
        );
        catalog.servers.insert(
            "docs".into(),
            ServerConfig::Remote {
                url: "https://example.com/mcp".into(),
                headers,
            },
        );

        catalog.save(&path).unwrap();
        let loaded = CatalogFile::load(&path).unwrap();
        assert_eq!(catalog, loaded);
    }

    #[test]
    fn groups_yaml_round_trip() {
        let tmp = TempDir::new().unwrap();
        let path = tmp.path().join("mcp_tower/groups.yml");

        let mut groups = GroupsFile::default();
        groups.groups.insert(
            "gamedev".into(),
            GroupConfig {
                description: "Blender and Godot".into(),
                servers: vec!["blender".into(), "godot".into()],
            },
        );

        groups.save(&path).unwrap();
        let loaded = GroupsFile::load(&path).unwrap();
        assert_eq!(groups, loaded);
    }

    #[test]
    fn load_missing_files_returns_empty_defaults() {
        let tmp = TempDir::new().unwrap();
        let cat = CatalogFile::load(&tmp.path().join("nonexistent.yml")).unwrap();
        assert!(cat.servers.is_empty());
        let grp = GroupsFile::load(&tmp.path().join("nonexistent_groups.yml")).unwrap();
        assert!(grp.groups.is_empty());
    }
}
