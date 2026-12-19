use crate::config::{write_bytes_atomic, CatalogFile, GroupConfig, Paths, Scope, ServerConfig};
use anyhow::{bail, Context, Result};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

const OPENCODE_SCHEMA_URL: &str = "https://opencode.ai/config.json";

fn section_key(scope: Scope) -> &'static str {
    match scope {
        Scope::LocalOpencode | Scope::GlobalOpencode => "mcp",
        Scope::GlobalAntigravity => "mcpServers",
    }
}

/// Read a JSON file as a top-level object map. Returns an empty map if missing.
pub fn read_json_map(path: &Path) -> Result<Map<String, Value>> {
    if !path.exists() {
        return Ok(Map::new());
    }
    let content = fs::read_to_string(path)
        .with_context(|| format!("Failed to read JSON file {}", path.display()))?;
    if content.trim().is_empty() {
        return Ok(Map::new());
    }
    let value: Value = serde_json::from_str(&content)
        .with_context(|| format!("Failed to parse JSON file {}", path.display()))?;
    match value {
        Value::Object(map) => Ok(map),
        _ => bail!(
            "Expected top-level JSON object in {}, got {}",
            path.display(),
            value_kind(&value)
        ),
    }
}

fn value_kind(v: &Value) -> &'static str {
    match v {
        Value::Null => "null",
        Value::Bool(_) => "boolean",
        Value::Number(_) => "number",
        Value::String(_) => "string",
        Value::Array(_) => "array",
        Value::Object(_) => "object",
    }
}

/// Write a top-level JSON object atomically (preserving symlinks and key order).
pub fn write_json_atomic(path: &Path, root: &Map<String, Value>) -> Result<()> {
    let mut json = serde_json::to_string_pretty(&Value::Object(root.clone()))
        .context("Failed to serialize JSON")?;
    json.push('\n');
    write_bytes_atomic(path, json.as_bytes())
}

/// Translate canonical `ServerConfig` into an OpenCode `mcp.<name>` JSON entry.
pub fn to_opencode_entry(cfg: &ServerConfig) -> Value {
    let mut obj = Map::new();
    match cfg {
        ServerConfig::Local { command, args, env } => {
            obj.insert("type".into(), Value::String("local".into()));
            let mut cmd_vec = Vec::with_capacity(1 + args.len());
            cmd_vec.push(Value::String(command.clone()));
            for arg in args {
                cmd_vec.push(Value::String(arg.clone()));
            }
            obj.insert("command".into(), Value::Array(cmd_vec));
            if !env.is_empty() {
                let env_map: Map<String, Value> = env
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                    .collect();
                obj.insert("environment".into(), Value::Object(env_map));
            }
            obj.insert("enabled".into(), Value::Bool(true));
        }
        ServerConfig::Remote { url, headers } => {
            obj.insert("type".into(), Value::String("remote".into()));
            obj.insert("url".into(), Value::String(url.clone()));
            if !headers.is_empty() {
                let hdr_map: Map<String, Value> = headers
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                    .collect();
                obj.insert("headers".into(), Value::Object(hdr_map));
            }
            obj.insert("enabled".into(), Value::Bool(true));
        }
    }
    Value::Object(obj)
}

/// Translate an OpenCode `mcp.<name>` JSON entry into canonical `ServerConfig`.
pub fn from_opencode_entry(value: &Value) -> Option<ServerConfig> {
    let obj = value.as_object()?;
    let entry_type = obj.get("type").and_then(Value::as_str);

    if entry_type == Some("remote") || (entry_type.is_none() && obj.contains_key("url")) {
        let url = obj.get("url").and_then(Value::as_str)?.to_string();
        let headers = parse_string_map(obj.get("headers"));
        return Some(ServerConfig::Remote { url, headers });
    }

    if let Some(cmd_val) = obj.get("command") {
        let (command, args) = match cmd_val {
            Value::Array(arr) => {
                let items: Vec<String> = arr
                    .iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect();
                if items.is_empty() {
                    return None;
                }
                (items[0].clone(), items[1..].to_vec())
            }
            Value::String(s) => {
                let args = obj
                    .get("args")
                    .and_then(Value::as_array)
                    .map(|arr| {
                        arr.iter()
                            .filter_map(|v| v.as_str().map(String::from))
                            .collect()
                    })
                    .unwrap_or_default();
                (s.clone(), args)
            }
            _ => return None,
        };
        let env = parse_string_map(obj.get("environment").or_else(|| obj.get("env")));
        return Some(ServerConfig::Local { command, args, env });
    }

    None
}

/// Translate canonical `ServerConfig` into an Antigravity `mcpServers.<name>` JSON entry.
pub fn to_antigravity_entry(cfg: &ServerConfig) -> Value {
    let mut obj = Map::new();
    match cfg {
        ServerConfig::Local { command, args, env } => {
            if !args.is_empty() {
                obj.insert(
                    "args".into(),
                    Value::Array(args.iter().map(|a| Value::String(a.clone())).collect()),
                );
            }
            obj.insert("command".into(), Value::String(command.clone()));
            if !env.is_empty() {
                let env_map: Map<String, Value> = env
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                    .collect();
                obj.insert("env".into(), Value::Object(env_map));
            }
        }
        ServerConfig::Remote { url, headers } => {
            obj.insert("serverUrl".into(), Value::String(url.clone()));
            if !headers.is_empty() {
                let hdr_map: Map<String, Value> = headers
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::String(v.clone())))
                    .collect();
                obj.insert("headers".into(), Value::Object(hdr_map));
            }
        }
    }
    Value::Object(obj)
}

/// Translate an Antigravity `mcpServers.<name>` JSON entry into canonical `ServerConfig`.
pub fn from_antigravity_entry(value: &Value) -> Option<ServerConfig> {
    let obj = value.as_object()?;

    if let Some(url) = obj
        .get("serverUrl")
        .or_else(|| obj.get("url"))
        .and_then(Value::as_str)
    {
        let headers = parse_string_map(obj.get("headers"));
        return Some(ServerConfig::Remote {
            url: url.to_string(),
            headers,
        });
    }

    let command = obj.get("command").and_then(Value::as_str)?.to_string();
    let args = obj
        .get("args")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default();
    let env = parse_string_map(obj.get("env").or_else(|| obj.get("environment")));
    Some(ServerConfig::Local { command, args, env })
}

fn to_scope_entry(scope: Scope, cfg: &ServerConfig) -> Value {
    match scope {
        Scope::LocalOpencode | Scope::GlobalOpencode => to_opencode_entry(cfg),
        Scope::GlobalAntigravity => to_antigravity_entry(cfg),
    }
}

fn from_scope_entry(scope: Scope, value: &Value) -> Option<ServerConfig> {
    match scope {
        Scope::LocalOpencode | Scope::GlobalOpencode => from_opencode_entry(value),
        Scope::GlobalAntigravity => from_antigravity_entry(value),
    }
}

fn parse_string_map(value: Option<&Value>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(Value::Object(map)) = value {
        for (k, v) in map {
            let s = match v {
                Value::String(s) => s.clone(),
                other => other.to_string(),
            };
            out.insert(k.clone(), s);
        }
    }
    out
}

/// Returns `true` when an OpenCode config nests servers under `mcp.servers.<name>`
/// instead of directly under `mcp.<name>`.
fn is_nested_opencode_mcp(scope: Scope, root: &Map<String, Value>) -> bool {
    if !matches!(scope, Scope::LocalOpencode | Scope::GlobalOpencode) {
        return false;
    }
    let Some(mcp) = root.get("mcp").and_then(Value::as_object) else {
        return false;
    };
    let Some(servers) = mcp.get("servers").and_then(Value::as_object) else {
        return false;
    };
    // Guard against a real server legitimately named "servers"
    from_opencode_entry(&Value::Object(servers.clone())).is_none()
}

/// Borrow the server-entry map (read-only) for the detected layout.
fn servers_map(scope: Scope, root: &Map<String, Value>) -> Option<&Map<String, Value>> {
    let section = root.get(section_key(scope))?.as_object()?;
    if is_nested_opencode_mcp(scope, root) {
        section.get("servers")?.as_object()
    } else {
        Some(section)
    }
}

/// Borrow (without creating) the server-entry map mutably for the detected layout.
fn servers_map_mut(scope: Scope, root: &mut Map<String, Value>) -> Option<&mut Map<String, Value>> {
    let nested = is_nested_opencode_mcp(scope, root);
    let section = root.get_mut(section_key(scope))?.as_object_mut()?;
    if nested {
        section.get_mut("servers")?.as_object_mut()
    } else {
        Some(section)
    }
}

/// Borrow or create the server-entry map mutably, preserving an existing nested
/// `mcp.servers` layout when present.
fn ensure_servers_map_mut<'a>(
    scope: Scope,
    root: &'a mut Map<String, Value>,
    path: &Path,
) -> Result<&'a mut Map<String, Value>> {
    let nested = is_nested_opencode_mcp(scope, root);
    let key = section_key(scope);
    let entry = root
        .entry(key.to_string())
        .or_insert_with(|| Value::Object(Map::new()));
    let section = entry.as_object_mut().with_context(|| {
        format!(
            "Expected \"{}\" to be a JSON object in {}",
            key,
            path.display()
        )
    })?;
    if nested {
        section
            .get_mut("servers")
            .and_then(Value::as_object_mut)
            .with_context(|| {
                format!(
                    "Expected \"mcp.servers\" to be a JSON object in {}",
                    path.display()
                )
            })
    } else {
        Ok(section)
    }
}

/// Return the set of server names currently present in the target scope's JSON file.
pub fn enabled_server_names(scope: Scope, paths: &Paths) -> Result<BTreeSet<String>> {
    let root = read_json_map(scope.target_path(paths))?;
    let mut names = BTreeSet::new();
    if let Some(section) = servers_map(scope, &root) {
        for name in section.keys() {
            names.insert(name.clone());
        }
    }
    Ok(names)
}

/// Return parsed server configs currently present in the target scope's JSON file.
pub fn read_scope_servers(scope: Scope, paths: &Paths) -> Result<BTreeMap<String, ServerConfig>> {
    let root = read_json_map(scope.target_path(paths))?;
    let mut servers = BTreeMap::new();
    if let Some(section) = servers_map(scope, &root) {
        for (name, val) in section {
            if let Some(cfg) = from_scope_entry(scope, val) {
                servers.insert(name.clone(), cfg);
            }
        }
    }
    Ok(servers)
}

/// Enable (insert or update) a server entry in `scope`.
pub fn enable_server(scope: Scope, paths: &Paths, name: &str, cfg: &ServerConfig) -> Result<()> {
    let path = scope.target_path(paths);
    let mut root = read_json_map(path)?;
    if matches!(scope, Scope::LocalOpencode | Scope::GlobalOpencode) && root.is_empty() {
        root.insert("$schema".into(), Value::String(OPENCODE_SCHEMA_URL.into()));
    }

    let section = ensure_servers_map_mut(scope, &mut root, path)?;
    section.insert(name.to_string(), to_scope_entry(scope, cfg));
    write_json_atomic(path, &root)
}

/// Disable (completely remove) a server entry from `scope`.
/// Returns `true` if the server existed and was removed.
pub fn disable_server(scope: Scope, paths: &Paths, name: &str) -> Result<bool> {
    let path = scope.target_path(paths);
    if !path.exists() {
        return Ok(false);
    }
    let mut root = read_json_map(path)?;
    let Some(section) = servers_map_mut(scope, &mut root) else {
        return Ok(false);
    };
    let removed = section.shift_remove(name).is_some();
    if removed {
        write_json_atomic(path, &root)?;
    }
    Ok(removed)
}

/// Toggle a server in `scope`. Returns the new enabled state (`true` = enabled, `false` = disabled).
pub fn toggle_server(scope: Scope, paths: &Paths, name: &str, cfg: &ServerConfig) -> Result<bool> {
    let enabled = enabled_server_names(scope, paths)?;
    if enabled.contains(name) {
        disable_server(scope, paths, name)?;
        Ok(false)
    } else {
        enable_server(scope, paths, name, cfg)?;
        Ok(true)
    }
}

/// If `name` is currently enabled in any scope, update its entry to match `cfg`.
/// Returns the scopes that were updated.
pub fn sync_server_if_enabled(paths: &Paths, name: &str, cfg: &ServerConfig) -> Result<Vec<Scope>> {
    let mut updated = Vec::new();
    for scope in Scope::ALL {
        let enabled = enabled_server_names(scope, paths)?;
        if enabled.contains(name) {
            enable_server(scope, paths, name, cfg)?;
            updated.push(scope);
        }
    }
    Ok(updated)
}

/// Discover servers present in any target JSON file that are not yet in `catalog`.
pub fn discover_untracked(
    catalog: &CatalogFile,
    paths: &Paths,
) -> Result<BTreeMap<String, (ServerConfig, Vec<Scope>)>> {
    let mut found: BTreeMap<String, (ServerConfig, Vec<Scope>)> = BTreeMap::new();
    for scope in Scope::ALL {
        let servers = read_scope_servers(scope, paths)?;
        for (name, cfg) in servers {
            if catalog.servers.contains_key(&name) {
                continue;
            }
            found
                .entry(name)
                .and_modify(|(_, scopes)| {
                    if !scopes.contains(&scope) {
                        scopes.push(scope);
                    }
                })
                .or_insert_with(|| (cfg, vec![scope]));
        }
    }
    Ok(found)
}

/// Outcome of an additive group toggle.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GroupToggleOutcome {
    /// `true` if the action enabled members, `false` if it disabled all members.
    pub enabled: bool,
    /// Names of catalog servers that were added or removed.
    pub changed: Vec<String>,
    /// Names listed in the group that do not exist in the catalog.
    pub missing_from_catalog: Vec<String>,
}

/// Additively toggle a group in `scope`:
/// - If all valid group members are already enabled (and non-empty), disable all of them.
/// - Otherwise, enable all missing valid members.
pub fn toggle_group(
    scope: Scope,
    paths: &Paths,
    catalog: &CatalogFile,
    group: &GroupConfig,
) -> Result<GroupToggleOutcome> {
    let mut valid_members = Vec::new();
    let mut missing_from_catalog = Vec::new();
    let mut seen = BTreeSet::new();

    for name in &group.servers {
        if !seen.insert(name.as_str()) {
            continue;
        }
        if catalog.servers.contains_key(name) {
            valid_members.push(name.clone());
        } else {
            missing_from_catalog.push(name.clone());
        }
    }

    if valid_members.is_empty() {
        return Ok(GroupToggleOutcome {
            enabled: false,
            changed: Vec::new(),
            missing_from_catalog,
        });
    }

    let path = scope.target_path(paths);
    let mut root = read_json_map(path)?;
    let currently_enabled: BTreeSet<String> = servers_map(scope, &root)
        .map(|s| s.keys().cloned().collect())
        .unwrap_or_default();

    let all_enabled = valid_members.iter().all(|m| currently_enabled.contains(m));

    if all_enabled {
        let mut changed = Vec::new();
        if let Some(section) = servers_map_mut(scope, &mut root) {
            for name in &valid_members {
                if section.shift_remove(name).is_some() {
                    changed.push(name.clone());
                }
            }
        }
        if !changed.is_empty() {
            write_json_atomic(path, &root)?;
        }
        Ok(GroupToggleOutcome {
            enabled: false,
            changed,
            missing_from_catalog,
        })
    } else {
        if matches!(scope, Scope::LocalOpencode | Scope::GlobalOpencode) && root.is_empty() {
            root.insert("$schema".into(), Value::String(OPENCODE_SCHEMA_URL.into()));
        }
        let section = ensure_servers_map_mut(scope, &mut root, path)?;

        let mut changed = Vec::new();
        for name in &valid_members {
            if !currently_enabled.contains(name) {
                let cfg = &catalog.servers[name];
                section.insert(name.clone(), to_scope_entry(scope, cfg));
                changed.push(name.clone());
            }
        }
        if !changed.is_empty() {
            write_json_atomic(path, &root)?;
        }
        Ok(GroupToggleOutcome {
            enabled: true,
            changed,
            missing_from_catalog,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use tempfile::TempDir;

    fn test_paths(tmp: &TempDir) -> Paths {
        Paths {
            tower_config_path: tmp.path().join("mcp_tower/config.yml"),
            tower_groups_path: tmp.path().join("mcp_tower/groups.yml"),
            local_opencode_path: tmp.path().join("project/opencode.json"),
            global_opencode_path: tmp.path().join("opencode/opencode.json"),
            global_antigravity_path: tmp.path().join("antigravity/mcp_config.json"),
        }
    }

    fn sample_local() -> ServerConfig {
        let mut env = BTreeMap::new();
        env.insert("DEBUG".into(), "true".into());
        ServerConfig::Local {
            command: "npx".into(),
            args: vec!["-y".into(), "@coding-solo/godot-mcp".into()],
            env,
        }
    }

    fn sample_remote() -> ServerConfig {
        let mut headers = BTreeMap::new();
        headers.insert("Authorization".into(), "Bearer abc".into());
        ServerConfig::Remote {
            url: "https://example.com/mcp".into(),
            headers,
        }
    }

    #[test]
    fn opencode_translation_round_trip() {
        let local = sample_local();
        let entry = to_opencode_entry(&local);
        assert_eq!(entry["type"], "local");
        assert_eq!(entry["command"][0], "npx");
        assert_eq!(entry["command"][1], "-y");
        assert_eq!(entry["environment"]["DEBUG"], "true");
        assert_eq!(entry["enabled"], true);
        assert_eq!(from_opencode_entry(&entry).unwrap(), local);

        let remote = sample_remote();
        let rentry = to_opencode_entry(&remote);
        assert_eq!(rentry["type"], "remote");
        assert_eq!(rentry["url"], "https://example.com/mcp");
        assert_eq!(rentry["headers"]["Authorization"], "Bearer abc");
        assert_eq!(from_opencode_entry(&rentry).unwrap(), remote);
    }

    #[test]
    fn antigravity_translation_round_trip() {
        let local = sample_local();
        let entry = to_antigravity_entry(&local);
        assert_eq!(entry["command"], "npx");
        assert_eq!(entry["args"][0], "-y");
        assert_eq!(entry["env"]["DEBUG"], "true");
        assert_eq!(from_antigravity_entry(&entry).unwrap(), local);

        let remote = sample_remote();
        let rentry = to_antigravity_entry(&remote);
        assert_eq!(rentry["serverUrl"], "https://example.com/mcp");
        assert_eq!(rentry["headers"]["Authorization"], "Bearer abc");
        assert_eq!(from_antigravity_entry(&rentry).unwrap(), remote);
    }

    #[test]
    fn toggle_preserves_unknown_top_level_keys_and_removes_completely() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        fs::create_dir_all(paths.global_opencode_path.parent().unwrap()).unwrap();
        fs::write(
            &paths.global_opencode_path,
            r#"{
  "$schema": "https://opencode.ai/config.json",
  "model": "local-qwen/Qwen4",
  "providers": { "local-qwen": { "name": "Local Qwen" } },
  "plugins": ["octo-run-opencode@latest"]
}
"#,
        )
        .unwrap();

        let local = sample_local();
        let now_on = toggle_server(Scope::GlobalOpencode, &paths, "godot", &local).unwrap();
        assert!(now_on);
        let root = read_json_map(&paths.global_opencode_path).unwrap();
        assert_eq!(root["model"], "local-qwen/Qwen4");
        assert!(root["providers"].is_object());
        assert!(root["plugins"].is_array());
        assert!(root["mcp"]["godot"].is_object());

        let now_off = toggle_server(Scope::GlobalOpencode, &paths, "godot", &local).unwrap();
        assert!(!now_off);
        let root = read_json_map(&paths.global_opencode_path).unwrap();
        assert_eq!(root["model"], "local-qwen/Qwen4");
        assert!(root["mcp"].as_object().unwrap().get("godot").is_none());
    }

    #[test]
    fn local_opencode_creates_file_with_schema() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        let local = sample_local();
        enable_server(Scope::LocalOpencode, &paths, "godot", &local).unwrap();
        let root = read_json_map(&paths.local_opencode_path).unwrap();
        assert_eq!(root["$schema"], OPENCODE_SCHEMA_URL);
        assert!(root["mcp"]["godot"].is_object());
    }

    #[test]
    fn symlink_is_preserved_on_antigravity_write() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        let real_target = tmp.path().join("real_config/mcp_config.json");
        fs::create_dir_all(real_target.parent().unwrap()).unwrap();
        fs::write(&real_target, r#"{"mcpServers":{}}"#).unwrap();

        fs::create_dir_all(paths.global_antigravity_path.parent().unwrap()).unwrap();
        symlink(&real_target, &paths.global_antigravity_path).unwrap();

        enable_server(Scope::GlobalAntigravity, &paths, "godot", &sample_local()).unwrap();

        let meta = fs::symlink_metadata(&paths.global_antigravity_path).unwrap();
        assert!(
            meta.file_type().is_symlink(),
            "symlink must remain a symlink"
        );
        let real_content = read_json_map(&real_target).unwrap();
        assert!(real_content["mcpServers"]["godot"].is_object());
    }

    #[test]
    fn group_additive_toggle_lifecycle() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        let mut catalog = CatalogFile::default();
        catalog.servers.insert("a".into(), sample_local());
        catalog.servers.insert("b".into(), sample_remote());
        catalog.servers.insert("unrelated".into(), sample_local());

        enable_server(Scope::LocalOpencode, &paths, "unrelated", &sample_local()).unwrap();

        let group = GroupConfig {
            description: "pair".into(),
            servers: vec!["a".into(), "b".into(), "ghost".into()],
        };

        // 0 -> all (enables a & b)
        let o1 = toggle_group(Scope::LocalOpencode, &paths, &catalog, &group).unwrap();
        assert!(o1.enabled);
        assert_eq!(o1.changed, vec!["a", "b"]);
        assert_eq!(o1.missing_from_catalog, vec!["ghost"]);

        // Disable one so group is partial
        disable_server(Scope::LocalOpencode, &paths, "b").unwrap();

        // partial -> all (enables only b)
        let o2 = toggle_group(Scope::LocalOpencode, &paths, &catalog, &group).unwrap();
        assert!(o2.enabled);
        assert_eq!(o2.changed, vec!["b"]);

        // all -> 0 (disables a & b, keeps unrelated)
        let o3 = toggle_group(Scope::LocalOpencode, &paths, &catalog, &group).unwrap();
        assert!(!o3.enabled);
        assert_eq!(o3.changed, vec!["a", "b"]);
        let remaining = enabled_server_names(Scope::LocalOpencode, &paths).unwrap();
        assert!(remaining.contains("unrelated"));
        assert!(!remaining.contains("a"));
        assert!(!remaining.contains("b"));
    }

    #[test]
    fn discover_untracked_finds_missing_servers_across_scopes() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        let mut catalog = CatalogFile::default();
        catalog.servers.insert("tracked".into(), sample_local());

        enable_server(Scope::GlobalAntigravity, &paths, "tracked", &sample_local()).unwrap();
        enable_server(Scope::GlobalAntigravity, &paths, "blender", &sample_local()).unwrap();
        enable_server(Scope::GlobalOpencode, &paths, "blender", &sample_local()).unwrap();
        enable_server(Scope::LocalOpencode, &paths, "docs", &sample_remote()).unwrap();

        let untracked = discover_untracked(&catalog, &paths).unwrap();
        assert!(!untracked.contains_key("tracked"));
        assert_eq!(
            untracked["blender"].1,
            vec![Scope::GlobalOpencode, Scope::GlobalAntigravity]
        );
        assert_eq!(untracked["docs"].1, vec![Scope::LocalOpencode]);
    }

    #[test]
    fn nested_opencode_mcp_servers_read_discover_and_toggle_in_place() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        fs::create_dir_all(paths.local_opencode_path.parent().unwrap()).unwrap();
        fs::write(
            &paths.local_opencode_path,
            r#"{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "astronomer": {
        "type": "local",
        "command": ["npx", "-y", "astronomer-mcp"],
        "environment": { "ASTRONOMER_API_URL": "http://localhost:3004/api/v1" }
      },
      "wikidata": {
        "type": "local",
        "command": ["npx", "-y", "@itsleonid/wikidata-mcp@1.0.0"],
        "environment": { "WIKIDATA_SPARQL_URL": "http://localhost:7001/sparql" }
      }
    }
  }
}
"#,
        )
        .unwrap();

        let catalog = CatalogFile::default();
        let names = enabled_server_names(Scope::LocalOpencode, &paths).unwrap();
        assert!(names.contains("astronomer"));
        assert!(names.contains("wikidata"));
        assert!(!names.contains("servers"));

        let untracked = discover_untracked(&catalog, &paths).unwrap();
        assert_eq!(untracked.len(), 2);
        assert!(untracked.contains_key("astronomer"));
        assert!(untracked.contains_key("wikidata"));
        assert!(!untracked.contains_key("servers"));

        // Enable a new server and verify it lands inside mcp.servers
        enable_server(Scope::LocalOpencode, &paths, "docs", &sample_remote()).unwrap();
        let root = read_json_map(&paths.local_opencode_path).unwrap();
        assert!(root["mcp"].get("docs").is_none());
        assert!(root["mcp"]["servers"]["docs"].is_object());

        // Disable astronomer and verify sibling servers remain in mcp.servers
        assert!(disable_server(Scope::LocalOpencode, &paths, "astronomer").unwrap());
        let root = read_json_map(&paths.local_opencode_path).unwrap();
        assert!(root["mcp"]["servers"].get("astronomer").is_none());
        assert!(root["mcp"]["servers"].get("wikidata").is_some());
        assert!(root["mcp"]["servers"].get("docs").is_some());
    }

    #[test]
    fn flat_opencode_server_named_servers_not_misclassified() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        fs::create_dir_all(paths.local_opencode_path.parent().unwrap()).unwrap();
        fs::write(
            &paths.local_opencode_path,
            r#"{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "type": "local",
      "command": ["npx", "foo"]
    }
  }
}
"#,
        )
        .unwrap();

        let names = enabled_server_names(Scope::LocalOpencode, &paths).unwrap();
        assert_eq!(names.len(), 1);
        assert!(names.contains("servers"));
        let servers = read_scope_servers(Scope::LocalOpencode, &paths).unwrap();
        assert!(servers.contains_key("servers"));
    }

    #[test]
    fn nested_opencode_group_toggle_preserves_layout() {
        let tmp = TempDir::new().unwrap();
        let paths = test_paths(&tmp);
        fs::create_dir_all(paths.local_opencode_path.parent().unwrap()).unwrap();
        fs::write(
            &paths.local_opencode_path,
            r#"{
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "a": { "type": "local", "command": ["npx", "a"] }
    }
  }
}
"#,
        )
        .unwrap();

        let mut catalog = CatalogFile::default();
        catalog.servers.insert("a".into(), sample_local());
        catalog.servers.insert("b".into(), sample_remote());

        let group = GroupConfig {
            description: "pair".into(),
            servers: vec!["a".into(), "b".into()],
        };

        // Partial -> enable missing b under mcp.servers
        let o1 = toggle_group(Scope::LocalOpencode, &paths, &catalog, &group).unwrap();
        assert!(o1.enabled);
        assert_eq!(o1.changed, vec!["b"]);
        let root = read_json_map(&paths.local_opencode_path).unwrap();
        assert!(root["mcp"].get("b").is_none());
        assert!(root["mcp"]["servers"].get("a").is_some());
        assert!(root["mcp"]["servers"].get("b").is_some());

        // All enabled -> disable a & b under mcp.servers
        let o2 = toggle_group(Scope::LocalOpencode, &paths, &catalog, &group).unwrap();
        assert!(!o2.enabled);
        assert_eq!(o2.changed, vec!["a", "b"]);
        let root = read_json_map(&paths.local_opencode_path).unwrap();
        assert!(root["mcp"]["servers"].as_object().unwrap().is_empty());
    }
}
