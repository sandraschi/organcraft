# OrganCraft

[ALPHA, day-one scaffold] A pure-Rust pipe organ workbench on the Storytold craft-app harness
(see storytold/artcraft): host GrandOrgue-format sample sets, make new sample sets from recordings
of real organs, and model instruments that were never sampled. It subsumes `grandorgue-mcp`.

> **Not for piracy.** OrganCraft plays and produces sample sets the user has the right to use. No
> decrypting or converting of protected commercial sets, no downloads from unauthorised sources.
> Recording a real organ happens only with the written consent of its owner.

Spec: `mcp-central-docs/projects/organcraft/PRD.md`. Origin: Sandra's planning doc of 2026-12-02;
the crates and their first types and tests are seeded from it.

## Feature matrix

Measured on 2026-12-02: `cargo test --workspace` = 25 tests, all passing.

| Area | Crate | Status |
|---|---|---|
| WAV chunk walker, `smpl` loop and `cue ` reader | organcraft-odf | Implemented |
| `smpl`/`cue ` writer that keeps the RIFF size valid | organcraft-odf | Implemented |
| Temperaments built from their definitions (6) | organcraft-odf | Implemented |
| ODF reader: manuals, stops, tremulants, enclosures, pipe counts | organcraft-odf | Implemented |
| ODF reader: pipes, couplers, windchest groups, switches, ranks | organcraft-odf | Planned |
| ODF writer | organcraft-odf | Planned |
| `.orgue` archive organs | organcraft-odf | Planned |
| Windchest pressure model (first order) | organcraft-dsp | Partial |
| Tonewheel generator with drawbars (equal-tempered wheels) | organcraft-dsp | Partial |
| Rotary cabinet (amplitude only, no Doppler) | organcraft-dsp | Partial |
| Sampled pipe voice engine (attack, loop, release) | organcraft-dsp | Planned |
| Audio output, MIDI input | - | Planned |
| Keybed calibration by waypoint interpolation | organcraft-capture | Implemented |
| Human actuator (prompt list) | organcraft-capture | Implemented |
| Robot actuator over MCP | organcraft-capture | Planned (returns `not_implemented`) |
| RMS slicing of a recording into notes | organcraft-ai | Implemented |
| Pitch estimate by autocorrelation | organcraft-ai | Implemented |
| Loop point search, release marking | organcraft-ai | Planned |
| Command bus (`dispatch`) | organcraft-core | Partial (inspect, odf, temperament, presets) |
| Presets: Hollabrunn (published stop list, unverified), Holywell orchestrion | organcraft-core | Partial (data only) |
| CLI: `inspect`, `odf`, `temperament`, `presets` | organcraft-mcp | Implemented |
| CLI: `load`; MCP stdio server | organcraft-mcp | Planned (exit code 2, `not_implemented`) |
| egui window: open a `.organ` file, draw its real console, Ctrl+wheel zoom | organcraft-app | Implemented |
| Craft shell (skins, menu bar, Help Center, chat dock, Settings) | organcraft-app | Planned |
| Tablet/web panel | - | Planned |

## Try it

```
cargo run -p organcraft-mcp -- odf "C:\path\to\organ.organ"
cargo run -p organcraft-mcp -- inspect "C:\path\to\pipe.wav"
cargo run -p organcraft-mcp -- temperament werckmeister --a4 415
cargo run -p organcraft-app -- "C:\path\to\organ.organ"
```

Nothing makes sound yet. The window says so.

## Licence

MIT OR Apache-2.0. No GrandOrgue code is used (GrandOrgue is GPL-2.0-or-later); the ODF reader
is written against real sample sets and the published format description.
