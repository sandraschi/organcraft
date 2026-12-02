# OrganCraft

[ALPHA] A pure-Rust pipe organ workbench on the Storytold craft-app harness
(see storytold/artcraft): host GrandOrgue-format sample sets, make new sample sets from recordings
of real organs, and model instruments that were never sampled. It subsumes `grandorgue-mcp`.

> **Not for piracy.** OrganCraft plays and produces sample sets the user has the right to use. No
> decrypting or converting of protected commercial sets, no downloads from unauthorised sources.
> Recording a real organ happens only with the written consent of its owner.

Spec: `mcp-central-docs/projects/organcraft/PRD.md`. Origin: Sandra's planning doc of 2026-12-02;
the crates and their first types and tests are seeded from it.

## Feature matrix

Measured on 2026-12-02: `cargo test --workspace` = 72 tests, all passing; `just ci` green. Played end to end on
Goliath with two sets by Lars Palo: Burea Gravkapell (11 stops, 295 pipes) and Piteå School of
Music, including its 61-stop Extended organ (3254 pipes, 4.9 GB in memory, loads in 8.4 s):
MIDI notes arriving on a system MIDI port sound the manual (channel 1) and the pedal (channel 4),
and the Windows audio meter for the process shows the same level the engine reports.

| Area | Crate | Status |
|---|---|---|
| WAV chunk walker, `smpl` loop and `cue ` reader | organcraft-odf | Implemented |
| `smpl`/`cue ` writer that keeps the RIFF size valid | organcraft-odf | Implemented |
| Temperaments built from their definitions (6) | organcraft-odf | Implemented |
| ODF reader: manuals, stops, tremulants, enclosures, pipe counts | organcraft-odf | Implemented |
| ODF reader: pipes inside stops, divided stops, `REF` borrowing, per-pipe gain | organcraft-odf | Implemented |
| ODF reader: windchest routing, enclosures, tremulant parameters, couplers | organcraft-odf | Implemented |
| ODF reader, new style: stops that borrow pipes from `Rank` sections, gain in decibels, pitch tuning per rank and pipe, organ-wide level | organcraft-odf | Partial (only the first rank of a multi-rank stop sounds) |
| Separate release sample files | organcraft-core | Partial (the long-press release is used for every note length) |
| ODF reader: switch logic, combinations, alternative attacks | organcraft-odf | Planned (stops are drawn directly) |
| ODF writer | organcraft-odf | Planned |
| Organ packages (`.orgue`): several organs per package, `package.orgue::Organ.organ` | organcraft-core | Implemented |
| WavPack-compressed samples (via the `wavicle` crate), decoded on all cores | organcraft-core | Implemented (mono and stereo, lossless) |
| Windchest pressure model (first order) | organcraft-dsp | Partial |
| Tonewheel generator with drawbars (equal-tempered wheels) | organcraft-dsp | Partial |
| Rotary cabinet (amplitude only, no Doppler) | organcraft-dsp | Partial |
| Sampled pipe voices: attack, loop, crossfade into the recorded release, voice stealing | organcraft-dsp | Implemented |
| Engine: load pipes to RAM (16/24-bit PCM, 32-bit float), audio out, all MIDI inputs opened and counted | organcraft-core | Implemented |
| Zero-config MIDI: channels 1 to 3 = keyboards, 4 = pedal | organcraft-core | Implemented |
| Enclosure (swell) per windchest, by slider or MIDI controller 11 or 7 | organcraft-core | Implemented (closed swell measured at the definition's 20% on Burea) |
| Couplers (keys also play the destination manual, with key shift) | organcraft-core | Implemented (`unison off` ignored) |
| Tremulant | organcraft-core | Partial (synthesised level modulation from Period and AmpModDepth; no pitch, not the recorded tremulant) |
| Audio device choice, buffer size, measured latency | organcraft-core | Planned (default device only) |
| MIDI learn, hot-plug, stop control by MIDI | organcraft-core | Planned |
| Keybed calibration by waypoint interpolation | organcraft-capture | Implemented |
| Human actuator (prompt list) | organcraft-capture | Implemented |
| Capture plan (timed press, hold, release, room tail per key) | organcraft-capture | Implemented |
| Plunger hat actuator (DIY keyboard hat, line protocol `P<n>`, `R<n>`, `A`) | organcraft-capture | Partial (protocol tested in memory; no firmware, never run on hardware) |
| Robot arm actuator over MCP (Nori A3, saschirob) | organcraft-capture | Planned (returns `not_implemented`) |
| Recorder: any audio input to 32-bit float WAV, drops and clipping reported | organcraft-core | Implemented (tried with a webcam microphone) |
| Capture session, human tier: `capture --out take.wav --first 36 --last 96` prompts each key while recording, writes `take.steps.json` | organcraft-mcp | Implemented (never tried on a real organ) |
| Cutting a take into per-pipe files, several microphone perspectives at once | - | Planned |
| RMS slicing of a recording into notes | organcraft-ai | Implemented |
| Pitch estimate by autocorrelation | organcraft-ai | Implemented |
| Loop point search, release marking | organcraft-ai | Planned |
| Stateless verbs (`dispatch`: inspect, odf, load report, temperament, presets) | organcraft-core | Implemented (the session catalog below is the full bus) |
| Presets: Hollabrunn (published stop list, unverified), Holywell orchestrion | organcraft-core | Partial (data only) |
| CLI: `inspect`, `odf`, `load`, `temperament`, `presets` | organcraft-mcp | Implemented |
| CLI: `play <organ>` (all stops drawn, plays from MIDI, `--test-note`, `--seconds`) | organcraft-mcp | Implemented |
| Command catalog: 26 dotted commands with JSON parameters, one session | organcraft-core | Implemented |
| CLI: `commands [--json]`, `describe <id>`, `run --cmd id={json}` | organcraft-mcp | Implemented |
| MCP stdio server (`mcp`): one tool per command, in-process engine | organcraft-mcp | Implemented (headless plane) |
| Live plane: app `--control PORT`; `mcp --connect PORT` and `run --connect PORT` drive the open window | organcraft-core, -app, -mcp | Implemented (127.0.0.1 only, off unless asked for; port 14134 registered) |
| App actions through the command catalog | organcraft-app | Implemented (volume slider excepted) |
| App `--smoke` (no window, no audio): catalog, menus to catalog commands, help tabs, icon | organcraft-app | Implemented (draws nothing) |
| Window tests (`egui_kittest`, headless): all eight menus, every page and Settings section draws, Help menu items, shortcuts, command palette, console clicks, every control has an accessible name | organcraft-app | Implemented (19 tests) |
| Contrast check: every text and background pair of every skin at WCAG AA (4.5:1), light slider rails at 3:1 | organcraft-app | Implemented (test) |
| PNG parity goldens, installer, start scripts | - | Planned |
| Console window: ivory drawknobs per division, keyboards and pedalboard whose keys light when played (mouse, MIDI, couplers), swell, coupler and tremulant controls, level meter, MIDI inputs with activity lights, Ctrl+wheel zoom | organcraft-app | Implemented |
| Library page: organ cards with search, Load, the GrandOrgue organ and package folders plus folders added in Settings; last organ reopened at start | organcraft-app | Implemented |
| Organs load on a worker thread with a progress bar; the window stays responsive | organcraft-app | Implemented |
| Divisions wrap into rows to fit the window; long stop names shrink to fit the knob | organcraft-app | Implemented |
| Skins: Baroque Console (default), Dark, Light, or follow the system; painted sun and moon switch; serif face; all settings saved in `%LOCALAPPDATA%\organcraft\ui.json` | organcraft-app | Implemented (not yet on the shared craft skin system) |
| Photographic console from a sample set's own images | organcraft-app | Planned |
| Craft shell: 8-menu bar (File, Edit, View, Registration, Play, Capture, Window, Help) with switch on hover, hideable tab bar (Ctrl+B), status bar (bottom, top, off), command palette (Ctrl+K), keyboard shortcut sheet (F1), Help Center built from `HELP.md` (7 tabs), Licenses & Notices (all 500 crates), About | organcraft-app | Implemented |
| Settings page (Ctrl+,): Appearance, Audio, MIDI, Library folders, Agents and MCP (open the control port, copy client commands), Reset | organcraft-app | Implemented |
| Edit > Undo and Redo of stop changes | organcraft-app | Planned (shown disabled) |
| Chat dock and language model settings | organcraft-app | Planned (Settings says so; nothing uses a model yet) |
| MIDI page: inputs with activity lights and the channel plan | organcraft-app | Implemented (monitor and MIDI learn planned) |
| Tablet/web panel | - | Planned |

## Try it

```
cargo run -p organcraft-mcp -- odf "C:\path\to\organ.organ"
cargo run -p organcraft-mcp -- inspect "C:\path\to\pipe.wav"
cargo run -p organcraft-mcp -- temperament werckmeister --a4 415
cargo run -p organcraft-mcp -- play "C:\path\to\organ.organ"
cargo run -p organcraft-mcp -- commands
cargo run -p organcraft-mcp -- describe key.play
cargo run -p organcraft-mcp -- mcp
cargo run -p organcraft-app -- --control 14134
cargo run -p organcraft-mcp -- mcp --connect 14134
cargo run -p organcraft-app -- "C:\path\to\organ.organ" --all-stops
cargo run -p organcraft-app -- --page library
```

Plug in a MIDI keyboard sending on channel 1 and play. No configuration, no virtual MIDI ports.

## Measured

Goliath (Windows 11), release build, 2026-12-02. One machine, a handful of runs, not a benchmark.

| What | Value |
|---|---|
| `organcraft-mcp.exe` (CLI and MCP server) | 1.48 MB |
| `organcraft.exe` (window) | 14.86 MB |
| `organcraft-mcp --version`, 7 runs | 14 to 36 ms, median 16 ms |
| `organcraft --smoke`, 5 runs | 81 to 107 ms |
| Burea Gravkapell, 11 stops, 295 pipes, 320 MB in memory, plain WAV | 0.5 s |
| Piteå School of Music, 35 stops, 1903 pipes, 2.5 GB in memory, WavPack in a package | 2.2 s |
| Piteå Extended, 61 stops, 3254 pipes, 4.9 GB in memory, WavPack in a package | 8.4 s |

Load times are with the files already in the OS cache, on 24 cores. Memory is the decoded
samples (stereo 32-bit float); a set takes several times its size on disk.

## Licence

Sample sets are not part of OrganCraft and keep their own licences. The Burea and Piteå sets
are by Lars Palo and collaborators, under Creative Commons Attribution-ShareAlike 2.5.

MIT OR Apache-2.0. WavPack decoding uses the `wavicle` crate (MPL-2.0). No GrandOrgue code is used (GrandOrgue is GPL-2.0-or-later); the ODF reader
is written against real sample sets and the published format description.
