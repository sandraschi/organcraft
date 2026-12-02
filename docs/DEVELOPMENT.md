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
- `organcraft-core`: engine (audio, MIDI), recorder (`recorder.rs`, audio input to WAV via
  `hound`), command catalog and session (`bus.rs`), control channel (`control.rs`). No clap,
  no egui.
- `organcraft-mcp`: CLI and MCP stdio server.
- `organcraft-app`: the egui window.

## Where organ files come from

`organcraft-core/src/source.rs` opens a `.organ` file in a folder, or a `.orgue` package (a zip,
read with the `zip` crate). An organ inside a package is written `package.orgue::Organ.organ`;
a bare package path means the first organ in its `organindex.ini`. Samples that start with
`wvpk` are WavPack: `wavicle` (pure Rust, MPL-2.0, no dependencies) decodes them, and the
original WAV header and trailer stored in the stream are put back so loop and cue points
survive. `load_organ` reads files one after another and decodes on all cores.

New-style definitions: a stop with `NumberOfRanks` takes its pipes from `[RankNNN]`. Levels
multiply down the chain (organ, stop or rank, pipe), `Gain` values are decibels, tunings are
cents and add up. A pipe without a release marker in its own file gets its last
`PipeNNNReleaseMMM` file appended as the release. Not done: further ranks of a stop, switches,
picking a release by how long the key was held.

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

## App tests

`organcraft-app` tests draw the console headlessly with `egui_kittest` from a made-up snapshot,
find controls by their accessible names and click them. The harness fails any control without
a name, so hand-painted widgets must call `widget_info` (see `drawknob`) and sliders must be
`labelled_by` their caption. These are behaviour tests; no PNG is compared.

The CLI verb `capture` is a script over catalog commands (`capture.plan`,
`capture.record_start`, `capture.record_stop`), not a command of its own, because it runs for
minutes and prompts a person.

## Not here yet

PNG parity goldens, installer, start scripts, the shared craft shell (menus, help
centre, chat), skills.
