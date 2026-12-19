use serde_json::Value;
use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;
use std::process::Command;
use tempfile::TempDir;

fn bin_path() -> &'static str {
    env!("CARGO_BIN_EXE_mcp-tower")
}

fn run_cli(tmp: &TempDir, project_dir: &Path, args: &[&str]) -> std::process::Output {
    let tower_dir = tmp.path().join("mcp_tower");
    let opencode_dir = tmp.path().join("opencode");
    let agy_cfg = tmp.path().join("antigravity/mcp_config.json");

    Command::new(bin_path())
        .args(["--dir"])
        .arg(project_dir)
        .args(args)
        .env("MCP_TOWER_CONFIG_DIR", &tower_dir)
        .env("OPENCODE_CONFIG_DIR", &opencode_dir)
        .env("ANTIGRAVITY_MCP_CONFIG", &agy_cfg)
        .output()
        .expect("failed to execute mcp-tower")
}

#[test]
fn cli_import_list_enable_disable_and_group_toggle() {
    let tmp = TempDir::new().unwrap();
    let project_dir = tmp.path().join("project");
    fs::create_dir_all(&project_dir).unwrap();

    // Seed global OpenCode with unrelated fields to ensure preservation
    let opencode_dir = tmp.path().join("opencode");
    fs::create_dir_all(&opencode_dir).unwrap();
    fs::write(
        opencode_dir.join("opencode.json"),
        r#"{
  "$schema": "https://opencode.ai/config.json",
  "model": "test-model",
  "plugins": ["some-plugin"]
}
"#,
    )
    .unwrap();

    // Seed symlinked Antigravity config with two untracked servers
    let real_agy = tmp.path().join("real_gemini/mcp_config.json");
    fs::create_dir_all(real_agy.parent().unwrap()).unwrap();
    fs::write(
        &real_agy,
        r#"{
  "mcpServers": {
    "blender": { "command": "uvx", "args": ["mcp-for-blender"] },
    "godot": { "command": "npx", "args": ["-y", "@coding-solo/godot-mcp"], "env": { "DEBUG": "true" } }
  }
}
"#,
    )
    .unwrap();
    let agy_link = tmp.path().join("antigravity/mcp_config.json");
    fs::create_dir_all(agy_link.parent().unwrap()).unwrap();
    symlink(&real_agy, &agy_link).unwrap();

    // 1. List before import (must NOT create config.yml)
    let out = run_cli(&tmp, &project_dir, &["list", "--json"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(json["servers"].as_array().unwrap().len(), 0);
    assert_eq!(json["untracked"].as_array().unwrap().len(), 2);
    assert!(!tmp.path().join("mcp_tower/config.yml").exists());

    // 2. Import untracked servers into config.yml
    let out = run_cli(&tmp, &project_dir, &["import"]);
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(tmp.path().join("mcp_tower/config.yml").exists());

    // 3. Enable blender in local OpenCode
    let out = run_cli(
        &tmp,
        &project_dir,
        &["enable", "blender", "--scope", "local"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let local_oc: Value =
        serde_json::from_str(&fs::read_to_string(project_dir.join("opencode.json")).unwrap())
            .unwrap();
    assert_eq!(local_oc["$schema"], "https://opencode.ai/config.json");
    assert_eq!(local_oc["mcp"]["blender"]["type"], "local");
    assert_eq!(local_oc["mcp"]["blender"]["command"][0], "uvx");

    // 4. Enable godot in global OpenCode and confirm unrelated keys preserved
    let out = run_cli(
        &tmp,
        &project_dir,
        &["enable", "godot", "--scope", "opencode"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let global_oc: Value =
        serde_json::from_str(&fs::read_to_string(opencode_dir.join("opencode.json")).unwrap())
            .unwrap();
    assert_eq!(global_oc["model"], "test-model");
    assert_eq!(global_oc["plugins"][0], "some-plugin");
    assert_eq!(global_oc["mcp"]["godot"]["environment"]["DEBUG"], "true");

    // 5. Disable godot in Antigravity and verify symlink is still intact
    let out = run_cli(
        &tmp,
        &project_dir,
        &["disable", "godot", "--scope", "antigravity"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(fs::symlink_metadata(&agy_link)
        .unwrap()
        .file_type()
        .is_symlink());
    let real_agy_json: Value =
        serde_json::from_str(&fs::read_to_string(&real_agy).unwrap()).unwrap();
    assert!(real_agy_json["mcpServers"].get("godot").is_none());
    assert!(real_agy_json["mcpServers"].get("blender").is_some());

    // 6. Write groups.yml and test additive `group toggle`
    fs::write(
        tmp.path().join("mcp_tower/groups.yml"),
        r#"groups:
  gamedev:
    description: Game dev MCPs
    servers:
      - blender
      - godot
"#,
    )
    .unwrap();

    // Currently only blender is enabled in local -> group toggle enables godot
    let out = run_cli(
        &tmp,
        &project_dir,
        &["group", "toggle", "gamedev", "--scope", "local"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let local_oc: Value =
        serde_json::from_str(&fs::read_to_string(project_dir.join("opencode.json")).unwrap())
            .unwrap();
    assert!(local_oc["mcp"].get("blender").is_some());
    assert!(local_oc["mcp"].get("godot").is_some());

    // Now both enabled -> group toggle disables both
    let out = run_cli(
        &tmp,
        &project_dir,
        &["group", "toggle", "gamedev", "--scope", "local"],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let local_oc: Value =
        serde_json::from_str(&fs::read_to_string(project_dir.join("opencode.json")).unwrap())
            .unwrap();
    assert!(local_oc["mcp"].get("blender").is_none());
    assert!(local_oc["mcp"].get("godot").is_none());
}
