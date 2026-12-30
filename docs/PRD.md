# OrganCraft - Product Requirements Document

> **DISCLAIMER - READ FIRST.** This project is **not** for piracy. It contains no and will accept
> no features, advice or examples for: obtaining copyrighted works from unauthorised sources
> (piracy sites, torrent or Usenet indexers, trackers, shadow libraries, release-group or "scene"
> sources), automating such downloads, breaking or removing DRM or other copy protection, or
> scraping metadata from grey or unauthorised sources. Pull requests, issues or agent output that
> add any of this are rejected.

> For OrganCraft additionally: it plays sample sets the user is licensed to use. No decrypting,
> unpacking or converting of protected commercial sample sets, no bundled or linked downloads of
> sets whose licence does not allow redistribution, and no MIDI or score files from unauthorised
> sources. Every sample set keeps its own licence text visible in the library. Recording a real
> organ happens only with the written consent of its owner.

**Status:** Beta (`v0.6.0` released; `0.6.0+` on `main`), updated 2026-12-28.

---

## Part 1: For Humans

### What OrganCraft is

OrganCraft is a pure-Rust virtual pipe organ workbench: load recorded pipe organs in the open
GrandOrgue format (`.organ` and `.orgue`), pull stops, play from any MIDI keyboard with zero
configuration, view live organ sheet music on three staves, render pieces to 24-bit WAV, run as a
CLAP 1.2.2 instrument inside a DAW, and drive the entire console from a CLI or MCP server on one
shared command bus.

### Who it is for

- **Organists and students** who want an instant-play virtual pipe organ without configuring
  virtual MIDI cables, external bridges, or per-organ channel maps.
- **DAW producers and composers** who want a native CLAP pipe-organ and tonewheel instrument with
  zero-allocation audio rendering and automatable parameters.
- **Organ builders and hobbyists** who want open tools to sample real instruments (with owner
  consent) and pair software with DIY MIDI pedalboard hardware.
- **AI-assisted workflows** where an assistant or MCP client can inspect stop lists, suggest
  registrations, explain repertoire, or play demonstrations within explicit folder limits.

### Core user promises

1. **Plays at once**: before any pipe organ is installed, the built-in 9-drawbar tonewheel organ
   (with percussion, scanner vibrato/chorus, tube drive, and rotary speaker) plays immediately,
   and Setup installs free starter pipe organs with one click.
2. **Zero-config MIDI**: every OS MIDI input opens at start; channel 1 plays manual I, 2 manual
   II, 3 manual III, 4 pedal, with a live MIDI monitor, per-input channel routing, hot-plug
   detection, and per-swell-box MIDI learn.
3. **Honest status**: every reported state (organ name, pipes loaded, RAM used, active voices,
   audio device health) comes directly from the running engine.
4. **Clean room**: reads the open GrandOrgue file format using real sample sets and published
   format specifications; contains no GPL code.

---

## Part 2: Engineering and Acceptance Spec

### Workspace architecture

| Crate | Role | Status (2026-12-28) |
|---|---|---|
| `organcraft-odf` | GrandOrgue `.organ` parser, RIFF/WAV `smpl`/`cue` reader/writer, temperaments, ODF combinations, wave/synth tremulants | Implemented |
| `organcraft-dsp` | Polyphonic pipe sampler (Catmull-Rom interpolation, loops, multi-release, swell LPF, synth tremulant), partitioned FFT IR convolver, church reverb, tonewheel + scanner vibrato/chorus + dual-rotor cabinet | Implemented |
| `organcraft-capture` | Sample-set capture planning, take slicing, ledger management, `.orgue` packaging | Implemented (real-organ campaign pending hardware) |
| `organcraft-ai` | Pipe pitch, loop-point, and release analysis | Implemented |
| `organcraft-core` | Real-time audio engine (cpal), multi-core tutti voice pool, MIDI input/monitor/routing, MIDI file player/arranger, offline WAV renderer, 130-command bus, skills, chat/voice | Implemented |
| `organcraft-mcp` | CLI (`organcraft-mcp run`) and sandboxed MCP stdio server (`--automation-read-root` / `--automation-write-root`) | Implemented |
| `organcraft-clap` | CLAP 1.2.2 DAW instrument plug-in (17 automatable parameters, Windows egui editor, background sample-set loader, opt-in control port) | Implemented (Windows tested; macOS/Linux editor planned) |
| `organcraft-app` | Native egui desktop application (Console, Library, Music, Demo, Score, Organ, MIDI, Sample Set, Settings, Help, Welcome, Talk with Bach) | Implemented (Windows tested; Linux/macOS desktop untested) |

### Quality gates

- `cargo xtask ci` must pass all 7 steps (`fmt`, `clippy -D warnings`, `test`, `assets`,
  `layers`, `wasm`, `deny`).
- `#![forbid(unsafe_code)]` on all crates except `organcraft-clap`'s C ABI boundary (every
  `unsafe` block carries a `SAFETY:` comment).
- Audio thread (`Renderer`, `Sampler`, `TonewheelEngine`, CLAP `process`) performs zero heap
  allocations and never blocks on UI locks (verified by counting-allocator tests).
- PNG parity goldens (`egui_kittest`, `wgpu`, `pixels_per_point = 1.0`) guard Console, empty
  Console, MIDI routing/bindings, and CLAP editor visuals on Windows; WCAG AA (`>= 4.5:1`)
  contrast tests guard every skin.

See [TIERED_PLAN.md](TIERED_PLAN.md), [FEATURES.md](FEATURES.md), and [gaps.md](gaps.md) for
item-by-item tracking.
