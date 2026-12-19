# MCP Tower

A Rust TUI (`ratatui`) and headless CLI for managing MCP servers and reusable server groups across:

1. **Local OpenCode**: `<dir>/opencode.json` (`mcp` key)
2. **Global OpenCode**: `~/.config/opencode/opencode.json` (`mcp` key)
3. **Global Antigravity**: `~/.gemini/antigravity/mcp_config.json` (`mcpServers` key, symlink-safe atomic writes)

## Configuration Files

- **Catalog**: `~/.config/mcp_tower/config.yml`
- **Groups**: `~/.config/mcp_tower/groups.yml`

Toggling a server off removes its entry completely from the target JSON file while preserving all other keys (e.g. `$schema`, `model`, `providers`, `plugins`). Toggling it back on re-adds it from `config.yml`, translated into the target app's schema.

### Example `config.yml`

```yaml
servers:
  blender:
    type: local
    command: uvx
    args:
      - mcp-for-blender
  godot:
    type: local
    command: npx
    args:
      - -y
      - "@coding-solo/godot-mcp"
    env:
      DEBUG: "true"
  docs:
    type: remote
    url: https://example.com/mcp
    headers:
      Authorization: "Bearer ..."
```

### Example `groups.yml`

```yaml
groups:
  gamedev:
    description: Blender and Godot MCP servers
    servers:
      - blender
      - godot
```

## Build & Install

```bash
cargo build --release
```

Binary is written to `target/release/mcp-tower`.

## TUI Usage

```bash
mcp-tower [--dir <PATH>] [--tab <local|opencode|antigravity|groups>]
```

### Keybindings

| Key | Action |
| --- | --- |
| `1`-`4` / `Tab` / `Shift+Tab` | Switch tabs |
| `j` / `k` or `↑` / `↓` | Navigate list |
| `Space` / `Enter` | Toggle selected server or group in target scope |
| `a` | Add server (or group on tab 4) |
| `e` | Edit selected server or group |
| `d` | Delete selected server or group from YAML (with confirmation) |
| `x` | Remove selected server entry from the active JSON file |
| `i` | Import untracked servers discovered in existing target configs |
| `g` | Quick-toggle a group on the active scope tab |
| `s` / `←` / `→` | Cycle target scope on the Groups tab |
| `/` | Filter list |
| `r` | Reload configs from disk |
| `?` | Show help overlay |
| `q` / `Esc` | Quit (or close modal / clear filter) |

## CLI Usage

```bash
mcp-tower list [--scope <local|opencode|antigravity>] [--json]
mcp-tower enable <name> --scope <local|opencode|antigravity>
mcp-tower disable <name> --scope <local|opencode|antigravity>
mcp-tower group list
mcp-tower group toggle <group> --scope <local|opencode|antigravity>
mcp-tower import
```

## Environment Overrides

- `MCP_TOWER_CONFIG_DIR`: overrides `~/.config/mcp_tower`
- `OPENCODE_CONFIG_DIR`: overrides `~/.config/opencode`
- `ANTIGRAVITY_MCP_CONFIG`: overrides `~/.gemini/antigravity/mcp_config.json`
