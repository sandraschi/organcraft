# Developing OrganCraft

## Gates

`cargo xtask ci` is the quality gate: `fmt --check`, `clippy -D warnings`, the tests, every
asset attributed in `ATTRIBUTION.md`, the crate layering, a wasm32 check of the crates that say
`[package.metadata.craft] wasm = true` (the domain crates and `craft-kanban`; `organcraft-core`
says false, it is the native engine), and `cargo deny`. GitHub CI runs it as the `gate` job,
besides `cargo test` on Windows, Linux and macOS. `just ci` runs fmt, clippy, the tests, the
app's `--smoke` and the fleet's real stdio probe of the MCP server.

DAW tests (they start REAPER or SoundCraft and play through the speakers) are in
`scripts/daw-tests/`, described in [DAW_TESTS.md](DAW_TESTS.md); README screenshots come from
`scripts/screenshots.py`.

## Version

The release number lives in one place: `[workspace.package] version` in the root `Cargo.toml`.
Every crate inherits it. `craft.health`, the MCP `serverInfo` and `--version` read it at compile
time. Nothing else may carry a version number. Releases are built by `scripts\release.ps1`
(`just release-dry`, `just release`), vendored from the craft template: plain exes, a per-user
NSIS installer, the `.mcpb` bundle, a launcher zip as an extra and SHA256SUMS; release notes come
from `CHANGELOG_LATEST.md`. First release: 0.1.0, 2026-12-03.

## Layers

- `organcraft-odf`, `-dsp`, `-capture`, `-ai`: domain crates, no I/O devices.
- `organcraft-core`: engine (audio, MIDI), recorder (`recorder.rs`, audio input to WAV via
  `hound`), command catalog and session (`bus.rs`), control channel (`control.rs`). No clap,
  no egui.
- `organcraft-mcp`: CLI and MCP stdio server.
- `organcraft-app`: the egui window.
- `organcraft-clap`: the CLAP plug-in (the one crate with `unsafe`, in its C ABI layer).
- `craft-kanban`: the vendored kanban board.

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

## The window (organcraft-app)

| File | What |
|---|---|
| `main.rs` | App state, saved settings (`ui.json`, every field defaulted so old files load), background loading, control port, the action runner, page layout, `--smoke`, start options |
| `actions.rs` | One table of every action: menu, label, shortcut, the catalog command it runs through. Menus, palette, shortcut sheet and shortcut handling are all generated from it |
| `shell.rs` | Menu bar (with `switch_on_hover`), top bar, tab bar, status bar, loading line, dialogs |
| `pages.rs` | Library, MIDI and Settings pages |
| `help.rs` | Help Center (renders `HELP.md`, one tab per `##` section), Licenses & Notices (renders `docs/THIRD_PARTY.md`), About |
| `console.rs` | Drawknobs, aids, keyboards; divisions packed into rows by width |
| `skins.rs` | Skin colours, egui visuals per skin, WCAG contrast check |
| `library.rs` | Finding organs in folders and packages |
| `build.rs` | Commit and build date for About |

Start options: `organcraft [organ] [--all-stops] [--control PORT] [--page console|library|midi|settings|help] [--smoke]`.

To add an action: add a row to `ACTIONS` (and, if it changes the organ, a catalog command in
`organcraft-core/src/bus.rs`), then its arm in `OrganCraftApp::run`. Tests fail if an action
names a command the catalog does not have, or if two actions share a shortcut.

Help content lives only in `HELP.md`. Third-party notices are regenerated with `just notices`
after a dependency change; the app embeds the file at build time.

## App tests

`organcraft-app` tests draw the console headlessly with `egui_kittest` from a made-up snapshot,
find controls by their accessible names and click them. The harness fails any control without
a name, so hand-painted widgets must call `widget_info` (see `drawknob`) and sliders must be
`labelled_by` their caption.

PNG parity goldens live under `crates/organcraft-app/tests/snapshots/` (Console with demo organ,
empty Console with tonewheel, and MIDI ports/routing/bindings, each in dark and light skins) and
`crates/organcraft-clap/tests/snapshots/` (CLAP editor tonewheel and organ views). They render
via `egui_kittest` (`wgpu`, `pixels_per_point = 1.0`) and compare pixels on Windows only
(`#[cfg(windows)]`; non-Windows runs still lay out and draw the views). Every skin also has a
WCAG AA contrast test (`skins::tests::every_skin_meets_wcag_aa_for_every_text_it_draws`, >= 4.5:1).

To accept intentional UI changes and regenerate the goldens on Windows:

```powershell
$env:UPDATE_SNAPSHOTS = "1"; cargo test -p organcraft-app png_goldens; cargo test -p organcraft-clap editor_png_goldens
```

Every golden change in a pull request must be visually inspected before accepting it, never
blindly overwritten.

The CLI verb `capture` is a script over catalog commands (`capture.plan`,
`capture.record_start`, `capture.record_stop`), not a command of its own, because it runs for
minutes and prompts a person.

## Music, assistant and speech (organcraft-core)

- `midifile` (midly) reads a file into voices and timed events; `arrange` classifies stops by
  name, finds manual roles, builds the six registration presets and maps voices to manuals;
  `player` plays a schedule on its own thread through a `KeySink` (the engine's `KeyHandle`).
- `midilib` keeps the library under `%LOCALAPPDATA%\organcraft\midi` with `index.json`.
  `Session::with_library_dir` points tests and `--smoke` at a temp folder; never let a test
  touch the real library.
- `catalogue` bundles `assets/mutopia_organ.json` (rebuilt with
  `cargo run -p organcraft-core --example mutopia_snapshot -- <pages dir> <out.json>`),
  `assets/organs.json` (from the GrandOrgue wiki) and `assets/demos.json`. A test checks that
  every demo points at a real Mutopia id and a real preset.
- `llm` holds providers, request building and response and stream parsing as pure functions,
  tested against recorded JSON for every family; `send` and `send_stream` do the HTTP with
  `ureq`. `ORGANCRAFT_LLM_DEBUG=1` echoes raw stream lines. Streaming departs from the fleet's
  Ollama `stream:false` rule on purpose (Sandra asked for proper streaming, 2026-12-02).
- `chat` turns the catalog into tools, builds the system prompt (workflow skill, persona voice,
  current state) and holds the consent rule; the app runs its steps across frames, the CLI
  `ask` in one go.
- `speech` calls SpeechCraft first (`speechcraft-mcp --serve`, 127.0.0.1:14132,
  `POST /api/v1/speak` with `{text, voice, style}`), then speech-mcp (`/api/v1/tts`, voice only);
  `stop` asks both. `voice_for(persona)` gives a Gemini voice and a delivery style; Johann
  Sebastian is Algenib with a deep bass style (median pitch measured at 96 Hz). It never holds a
  Google key. The bus test skips `llm.*` and `speech.*` because they reach local servers.
- `sheet` turns a MIDI file into an organ score: staves by voice (pedal found by name or as the
  lowest line, a lone manual voice split at middle C), notes snapped to a 16th grid (32nd when
  one onset in twenty needs it), detached playing read as written (a note sounding a third of
  the way to the next one is held to it). It writes the tidied notes as a 3-track MIDI file,
  lets `acorde` (crates.io, MIT/Apache) import and engrave it, merges the tracks into one braced
  organ part, picks the lines itself from `notation_density_units` (so it knows which bar is on
  which line), then maps acorde's note boxes back to onsets bar by bar: drawn columns matched one
  for one where the counts agree, spread evenly where they do not. `Engraving::cursor(tick)`
  glides between columns. The app (`score.rs`) rasterises the SVG with `resvg`, one line per
  texture, only lines near the view; paper stays cream in every skin.
- `organ_info` reads what a set says about its organ: `[Organ]` keys, the info page
  (`InfoFilename`, else an `*info*` HTML) turned into paragraphs by a small tag scanner (style,
  script, title and tables skipped; `<head>` is often never closed, so it is not skipped), and
  pictures: those the page shows (20 KB and up, full size before thumbnails), then other JPEGs of
  50 KB and up, at most 12. `OrganSource::files_with` lists files in a package or up to three
  folder levels. The app decodes pictures with `image` (JPEG, PNG) on a worker, scaled to 1600 px.
- `skills` embeds `skills/*/SKILL.md`; a test enforces the fleet limits (12 KB each, 40 KB in
  all, description at most 200 characters, LF, no em dash).

## Not here yet

See the Planned rows of [FEATURES.md](FEATURES.md) and the tiers in [gaps.md](gaps.md): among
them PNG parity goldens, combinations read from the ODF, recorded wave tremulants, a
photographic console, theatre organ extras.

The user-facing documentation is split into pages under `docs/` (about, getting started,
features, screenshots, CLI and MCP, architecture, other organ apps, the organist page,
glossary); the README is the index. Keep the feature tables in `docs/FEATURES.md`.
