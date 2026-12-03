# OrganCraft

[ALPHA] A pure-Rust pipe organ workbench on the Storytold craft-app harness
(see storytold/artcraft): host GrandOrgue-format sample sets, make new sample sets from recordings
of real organs, and model instruments that were never sampled. It subsumes `grandorgue-mcp`.

> **Not for piracy.** OrganCraft plays and produces sample sets the user has the right to use. No
> decrypting or converting of protected commercial sets, no downloads from unauthorised sources.
> Recording a real organ happens only with the written consent of its owner.

## Install

Windows x64, from [Releases](https://github.com/sandraschi/organcraft/releases/latest):
`organcraft-0.1.0-setup.exe` (per-user installer, no admin rights), or the plain
`organcraft.exe` (window) and `organcraft-mcp.exe` (CLI and MCP server), or `organcraft-v0.1.0.mcpb`
for Claude Desktop. `SHA256SUMS.txt` lists the checksums. Sample sets are not included: get one
from Find Organs (F7), for example Lars Palo's free Piteå or Burea sets.

From source: `.\start.ps1` (window), `just ci`, `just release-dry`.

## Screenshots

Taken on Goliath with Lars Palo's free sets (Bureå Gravkapell and Piteå Extended), 2026-12-03.

**Console**: drawknobs per division, the manual, and the pedal drawn as a radiating pedalboard;
keys light while BWV 565 plays.

![Console with keyboard and pedalboard](docs/screenshots/console.png)

**Score (F9)**: the playing piece as sheet music on right hand, left hand and pedal staves; the
amber cursor follows the music and marks the notes sounding.

![Score page with the cursor in BWV 565](docs/screenshots/score.png)

**Organ (F10)**: photographs, facts, stop list and history, all read from the sample set.

![Organ page for Piteå Extended](docs/screenshots/organ.jpg)

*Organ photograph from the Piteå School of Music sample set by Lars Palo, Graham Goode and
Panos Ghekas, CC BY-SA 2.5 Sweden; this screenshot is under the same licence.*

**Music** (library with Play and Score on every piece) and **Demo** (famous pieces, each with a
registration):

![Music library](docs/screenshots/music.png)

![Demo programme](docs/screenshots/demo.png)

Spec: `mcp-central-docs/projects/organcraft/PRD.md`. Origin: Sandra's planning doc of 2026-12-02;
the crates and their first types and tests are seeded from it.

## Feature matrix

Measured on 2026-12-03: `cargo test --workspace` = 108 tests, all passing; MCP stdio probe sees 56 tools. Played end to end on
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
| Command catalog: 56 dotted commands with JSON parameters and a read-only flag, one session | organcraft-core | Implemented |
| CLI: `commands [--json]`, `describe <id>`, `run --cmd id={json}` | organcraft-mcp | Implemented |
| MCP stdio server (`mcp`): one tool per command, in-process engine | organcraft-mcp | Implemented (headless plane) |
| Live plane: app `--control PORT`; `mcp --connect PORT` and `run --connect PORT` drive the open window | organcraft-core, -app, -mcp | Implemented (127.0.0.1 only, off unless asked for; port 14134 registered) |
| App actions through the command catalog | organcraft-app | Implemented (volume slider excepted) |
| App `--smoke` (no window, no audio): catalog, menus to catalog commands, help tabs, icon | organcraft-app | Implemented (draws nothing) |
| Window tests (`egui_kittest`, headless): all eight menus, every page and Settings section draws, Help menu items, shortcuts, command palette, console clicks, every control has an accessible name | organcraft-app | Implemented (19 tests) |
| Contrast check: every text and background pair of every skin at WCAG AA (4.5:1), light slider rails at 3:1 | organcraft-app | Implemented (test) |
| Installer (per-user NSIS), start scripts, release script, MCP bundle | scripts, installer | Implemented (vendored craft template) |
| PNG parity goldens | - | Planned |
| Console window: ivory drawknobs per division, keyboards and a radiating pedalboard (wooden naturals, raised sharps at the far end, centred under the manuals) whose keys light when played (mouse, MIDI, couplers), swell, coupler and tremulant controls, level meter, MIDI inputs with activity lights, Ctrl+wheel zoom | organcraft-app | Implemented |
| Library page: organ cards with search, Load, the GrandOrgue organ and package folders plus folders added in Settings; last organ reopened at start | organcraft-app | Implemented |
| Organs load on a worker thread with a progress bar; the window stays responsive | organcraft-app | Implemented |
| Divisions wrap into rows to fit the window; long stop names shrink to fit the knob | organcraft-app | Implemented |
| Skins: Baroque Console (default), Dark, Light, or follow the system; painted sun and moon switch; serif face; all settings saved in `%LOCALAPPDATA%\organcraft\ui.json` | organcraft-app | Implemented (not yet on the shared craft skin system) |
| Photographic console from a sample set's own images | organcraft-app | Planned |
| Craft shell: 8-menu bar (File, Edit, View, Registration, Play, Capture, Window, Help) with switch on hover, hideable tab bar (Ctrl+B), status bar (bottom, top, off), command palette (Ctrl+K), keyboard shortcut sheet (F1), Help Center built from `HELP.md` (7 tabs), Licenses & Notices (all 576 crates), About | organcraft-app | Implemented |
| Settings page (Ctrl+,): Appearance, Audio, MIDI, Library folders, Agents and MCP (open the control port, copy client commands), Reset | organcraft-app | Implemented |
| Edit > Undo and Redo of stop changes | organcraft-app | Planned (shown disabled) |
| MIDI files: tempo map, voices, ranges (`midly`) | organcraft-core | Implemented |
| Arranger: stop families from names (German, French, English, Dutch, Swedish, Italian), manual roles, 6 registration presets, voices to manuals and pedal, octave folding | organcraft-core | Implemented (reads names; odd names can fool it, `registration.preview` shows the result) |
| MIDI player on its own thread: per-key counting, pause, live tempo, stop releases only its own keys | organcraft-core | Implemented (about 1 ms timing) |
| MIDI library (`%LOCALAPPDATA%\organcraft\midi`): import, edit, delete, search; Mutopia downloads incl. zipped sets | organcraft-core, -app | Implemented (grandorgue-mcp Bach depot imported: 207 files) |
| Mutopia organ catalogue: 185 pieces, all Public Domain or Creative Commons, bundled and refreshable | organcraft-core | Implemented |
| Demo programme: 14 pieces from Bach to Gigout and Widor, each with a registration | organcraft-core, -app | Implemented (BWV 565 heard on Piteå Extended) |
| Find Organs: 29 sample-set entries from the GrandOrgue wiki, free / demo / paid ODF, maker pages only | organcraft-core, -app | Implemented |
| Chat sidebar (Ctrl+J): streaming, tools from the catalog, read-only tools run, others need Allow once, 6 rounds, transcripts | organcraft-core, -app | Implemented (tried with Ollama gemma4:12b) |
| LLM providers: Ollama, LM Studio, OpenAI, DeepSeek, OpenRouter, Anthropic, Gemini; tool calling and streaming in each family's format; keys in Windows Credential Manager | organcraft-core | Implemented (only Ollama tried live; the others are tested against recorded JSON) |
| Chat voices: assistant, Johann Sebastian (Baroque German), Saint-Sulpice maître, teacher, organ builder, theatre organist; prompts menu | organcraft-core, -app | Implemented |
| Read aloud (Gemini 3.8 Flash TTS) with a voice and delivery style per persona; Johann Sebastian in a deep male voice; through SpeechCraft, speech-mcp as fallback (voice only) | organcraft-core, -app | Implemented, heard live (needs SpeechCraft or speech-mcp running with a Google key) |
| Bundled skills (9) as MCP resources, `organcraft_skill_read`, CLI `skills`, Help > Bundled Skills | organcraft-core, -mcp, -app | Implemented |
| CLI `ask` (streams, asks before changing tools, `--persona`) | organcraft-mcp | Implemented |
| Score page (F9): MIDI read onto right hand, left hand and pedal staves, engraved by `acorde` (crates.io), drawn with `resvg` line by line; cursor follows the player and lights the sounding notes, page follows; Play, Pause, Stop, Speed, Size | organcraft-core, -app | Implemented (notation is a reading of a performance; about 60 % of bars line up note for note, the rest move evenly through the bar) |
| CLI/MCP `sheet.export`: a library entry or MIDI file to SVG | organcraft-core | Implemented |
| Organ page (F10): the set's photographs (info page first), facts from `[Organ]`, stop list with pitch and family, history from the set's info page; CLI/MCP `organ.info` | organcraft-core, -app | Implemented (seen on Piteå Extended; sets without an info page show facts and stops only) |
| Hammond tonewheel voice, theatre organ second touch and traps | - | Planned |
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
cargo run -p organcraft-app -- --page demo
cargo run -p organcraft-mcp -- run --cmd "organ.load={\"path\":\"C:\\path\\Set.orgue::Organ.organ\"}" --cmd "demo.play={\"id\":\"bach-toccata-565\"}" --hold-seconds 600
cargo run -p organcraft-mcp -- ask "Which Bach is in my library?" --persona bach
cargo run -p organcraft-mcp -- skills list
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

Licensed under either of the Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE)) or
the MIT licence ([LICENSE-MIT](LICENSE-MIT)), at your option. Unless you explicitly state
otherwise, any contribution intentionally submitted for inclusion in OrganCraft, as defined in the
Apache-2.0 licence, is dual licensed as above, without any additional terms or conditions.
See [CONTRIBUTING.md](CONTRIBUTING.md), [CONTRIBUTORS.md](CONTRIBUTORS.md),
[SECURITY.md](SECURITY.md), [NOTICE](NOTICE), [ATTRIBUTION.md](ATTRIBUTION.md) (assets) and
[docs/THIRD_PARTY.md](docs/THIRD_PARTY.md) (all crates and their licences).

WavPack decoding uses the `wavicle` crate (MPL-2.0). No GrandOrgue code is used (GrandOrgue is GPL-2.0-or-later); the ODF reader
is written against real sample sets and the published format description.
