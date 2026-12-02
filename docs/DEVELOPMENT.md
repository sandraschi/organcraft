# Developing OrganCraft

## Gates

`just ci` runs, in order: `cargo fmt --all --check`, `cargo clippy --workspace --all-targets
--all-features -- -D warnings`, `cargo test --workspace`, the app's `--smoke`, and the fleet's
real stdio probe of the MCP server. GitHub CI runs fmt, clippy and tests only.

## Version

The release number lives in one place: `[workspace.package] version` in the root `Cargo.toml`.
Every crate inherits it. `craft.health`, the MCP `serverInfo` and `--version` read it at compile
time. Nothing else may carry a version number. No release has been cut; there is no installer.

## Layers

- `organcraft-odf`, `-dsp`, `-capture`, `-ai`: domain crates, no I/O devices.
- `organcraft-core`: engine (audio, MIDI), command catalog and session (`bus.rs`), control
  channel (`control.rs`). No clap, no egui.
- `organcraft-mcp`: CLI and MCP stdio server.
- `organcraft-app`: the egui window.

## One catalog, two planes

Every action is a command in `bus::catalog()`. Adding a feature means adding a catalog entry and
its arm in `Session::execute`; the CLI, the MCP tool list and the control port pick it up with
no further code. A test fails if a catalog entry has no handler.

- Headless: `organcraft-mcp run ...` or `organcraft-mcp mcp` own a private session and engine.
- Live: `organcraft --control 14134` opens the window with a control port on 127.0.0.1.
  `organcraft-mcp mcp --connect 14134` or `run --connect 14134 ...` then run commands in that
  window's session. No app on the port is exit code 1 with a message, not a retry.

The control wire format is one JSON line per request, `{"command": "stop.set", "params":
{"index": 0, "on": true}}`, and one per reply, `{"ok": true, "result": ...}` or `{"ok": false,
"error": "..."}`.

In the window, `key.play` from the control port is held by the frame loop instead of sleeping,
so the console keeps drawing while the note sounds.

## Not here yet

Parity goldens (`egui_kittest`), installer, start scripts, the shared craft shell (menus, help
centre, chat), skills.
