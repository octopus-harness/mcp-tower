# MCP Tower

**One catalog for all your MCP servers. Toggle individual servers or whole toolsets across OpenCode and Antigravity from a fast Rust TUI or scriptable CLI.**

[![Rust](https://img.shields.io/badge/Rust-2021-orange?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![TUI](https://img.shields.io/badge/TUI-ratatui-blue)](https://ratatui.rs/)
[![Interface](https://img.shields.io/badge/Interface-TUI%20%2B%20CLI-2ea44f)](#quick-start)
[![License: MIT](https://img.shields.io/badge/License-MIT-yellow.svg)](LICENSE)

Managing Model Context Protocol (MCP) servers across multiple AI coding tools usually means hand-editing slightly different JSON files in multiple locations—and keeping credentials, args, and toolsets in sync. **MCP Tower** gives you a single YAML source of truth (`config.yml` + `groups.yml`), translates entries into each target app's native schema, and updates configs cleanly without touching the rest of your file.

## At a Glance

| Capability | Details |
| --- | --- |
| **Supported targets** | Local OpenCode (`<dir>/opencode.json`), Global OpenCode (`~/.config/opencode/opencode.json`), Global Antigravity (`~/.gemini/antigravity/mcp_config.json`) |
| **Reusable groups** | Bundle servers into named profiles (e.g. `gamedev`) and toggle an entire stack in one keypress or command |
| **Dual interface** | Interactive `ratatui` terminal UI and headless `clap` CLI with `--json` output for scripting |
| **Safe config edits** | Preserves key order, unrelated keys (`$schema`, `model`, `providers`, `plugins`), flat or nested `mcp.servers` layout, and symlinks via atomic writes |
| **Discovery & import** | Pull existing untracked MCP servers from target JSON configs straight into your central catalog |

## Installation on macOS (Apple Silicon / arm64)

### Quick install one-liner

Downloads the prebuilt `v1.0.0` release binary into `~/.local/bin`:

```bash
mkdir -p ~/.local/bin && \
curl -fsSL https://github.com/octopus-harness/mcp-tower/releases/download/v1.0.0/mcp-tower -o ~/.local/bin/mcp-tower && \
chmod +x ~/.local/bin/mcp-tower
```

Make sure `~/.local/bin` is in your `$PATH` (add to `~/.zshrc` or `~/.config/fish/config.fish`):

```bash
export PATH="$HOME/.local/bin:$PATH"
```

### macOS Gatekeeper note

The release binary is not notarized, so on first run macOS may kill it with
`terminated by signal SIGKILL (Forced quit)`. Diagnose with
`xattr -l ~/.local/bin/mcp-tower`, then apply the fix sequence:

```bash
xattr -d com.apple.provenance ~/.local/bin/mcp-tower   # macOS 15+: provenance replaces quarantine
codesign -s - --force ~/.local/bin/mcp-tower           # ad-hoc re-sign; often the step that fixes it
xattr -d com.apple.quarantine ~/.local/bin/mcp-tower   # pre-Sequoia macOS only
```

> On macOS 15 (Sequoia) the blocking attribute is `com.apple.provenance` and
> `com.apple.quarantine` is usually absent — `xattr -d com.apple.quarantine`
> alone fails with `No such xattr`. Run the full sequence above.

### Build & Install

Requires a Rust toolchain (`cargo`).

```bash
# Install `mcp-tower` onto your PATH from source
cargo install --path .
# or, once published on crates.io:
cargo install mcp-tower

# Or build a standalone release binary (target/release/mcp-tower)
cargo build --release
```

## Quick Start

### Launch the TUI

```bash
mcp-tower
```

Use `--dir` to point at a specific project's `opencode.json`, or `--tab` to open directly on a scope:

```bash
mcp-tower --dir ~/src/my-project --tab groups
```

### Common CLI Workflows

```bash
# Inspect configured servers and their active status
mcp-tower list
mcp-tower list --scope local --json

# Toggle a single server
mcp-tower enable blender --scope antigravity
mcp-tower disable blender --scope antigravity

# Manage reusable server groups
mcp-tower group list
mcp-tower group toggle gamedev --scope opencode

# Import untracked servers already present in target JSON files
mcp-tower import
```

## How It Works & Engineering Highlights

MCP Tower separates your **desired catalog** (YAML) from each tool's **runtime config** (JSON):

- **Automatic schema translation** — Define each local (`command` / `args` / `env`) or remote (`url` / `headers`) server once in `~/.config/mcp_tower/config.yml`; toggling it on writes the target app's expected format (`mcp` for OpenCode, `mcpServers` for Antigravity).
- **Layout-preserving OpenCode support** — Detects and updates both flat `mcp` and nested `mcp.servers` OpenCode config layouts in place.
- **Non-destructive, key-order-preserving writes** — Uses `serde_json` with `preserve_order` so disabling a server removes only its entry while leaving `$schema`, `model`, `providers`, `plugins`, and existing key order intact.
- **Symlink-safe atomic writes** — Writes target JSON files atomically without breaking symlinked dotfiles (such as `~/.gemini/antigravity/mcp_config.json`).
- **Terminal-safe TUI** — Installs a panic hook in `src/main.rs` to restore raw mode and leave the alternate screen cleanly on unexpected errors.
- **Tested end-to-end** — Includes unit tests in `src/targets.rs` (covering symlink preservation and nested `mcp.servers` handling) and CLI integration tests in `tests/cli_integration.rs`.

### Module Layout

| Path | Responsibility |
| --- | --- |
| `src/main.rs` | Entrypoint, argument routing, terminal lifecycle, and panic hook |
| `src/cli.rs` | `clap` CLI definitions and headless subcommand execution (`--json` support) |
| `src/config.rs` | Path resolution, env overrides, and YAML catalog/group loading & saving |
| `src/targets.rs` | Target JSON read/write, schema translation, symlink-safe atomic writes, and import discovery |
| `src/app.rs` | TUI application state, filtering, modals, and server/group mutation workflows |
| `src/ui.rs` | `ratatui` rendering for tabbed views, modals, status bar, and help overlay |
| `tests/cli_integration.rs` | End-to-end CLI integration tests |

## Configuration Reference

- **Catalog**: `~/.config/mcp_tower/config.yml`
- **Groups**: `~/.config/mcp_tower/groups.yml`

Toggling a server off removes its entry completely from the target JSON file while preserving all other keys. Toggling it back on re-adds it from `config.yml`, translated into the target app's schema.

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

## TUI Reference

```bash
mcp-tower [--dir <PATH>] [--tab <local|opencode|antigravity|groups>]
```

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

## CLI Reference

```bash
mcp-tower list [--scope <local|opencode|antigravity>] [--json]
mcp-tower enable <name> --scope <local|opencode|antigravity>
mcp-tower disable <name> --scope <local|opencode|antigravity>
mcp-tower group list
mcp-tower group toggle <group> --scope <local|opencode|antigravity>
mcp-tower import
```

## Environment Overrides

| Variable | Overrides |
| --- | --- |
| `MCP_TOWER_CONFIG_DIR` | `~/.config/mcp_tower` |
| `OPENCODE_CONFIG_DIR` | `~/.config/opencode` |
| `ANTIGRAVITY_MCP_CONFIG` | `~/.gemini/antigravity/mcp_config.json` |

## Testing

```bash
cargo test
```

## License

This project is licensed under the [MIT License](LICENSE).
