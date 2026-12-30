# Gaps

What OrganCraft does not do yet, or does only in part, and which tier of the PRD
(`mcp-central-docs/projects/organcraft/PRD.md`, section 9) takes it on. Source of truth for the
status of each feature: [FEATURES.md](FEATURES.md). Updated 2026-12-13.

## Tier 3 - beta readiness (open items)

| Gap | Note |
|---|---|
| macOS untested | Built since 0.4.0 (tar.gz and unsigned dmg); nobody has started it on a Mac yet. |
| Audio settings are not kept | Polyphony cap, wind, loudspeaker routing and the MIDI output port are back at their defaults after a restart. Voicing, left-out stops, combinations and MIDI input routes are kept. |
| Photo console, newer format | `[PanelNNN]` sections (Pitea and other newer sets) are not read; those sets show the drawn console. |
| Voicing in the plug-in | `OrganCraft.clap` does not use the voicing saved for an organ. |
| craft-libs and craft-i18n | Own settings, keymap and strings today; the largest open Tier 3 item. |

## Tier 4 - the plug-in

| Gap | Note |
|---|---|
| Loading a big set from a project blocks the host | Done 2026-12-13: decoded on the plug-in's own thread; offline renders wait for it; one decode across a host's second activate. |
| Allocation on the audio thread for Program Change and registrations | Done 2026-12-13: nothing allocates there (counting-allocator test). |
| Editor reads the console under the notes' lock | Done 2026-12-14: the console counts changes of what a view shows (lock-free); the editor keeps its copy and takes the lock only when the count moves, not ten times a second. The load error comes from the loader, so the editor never touches the engine's lock that `process` needs. |
| Tutti headroom | Narrowed 2026-12-24. Pitea Extended, every stop and coupler, 936 voices, 64-frame blocks: on one core 5 s took 4.0 to 6.3 s with other builds running on Goliath, slower than real time. Now the voices are mixed in up to four parts on worker threads (`voicepool.rs`), and a held pipe takes a shorter inner loop (bit-identical, tested). Measured back to back under the same load: 4.02 s on one core, 2.80 s with the pool (4.70 against 3.11 in an earlier pair). Not measured on a quiet machine or a laptop; the workers run at normal priority, so a busy computer slows them first (the audio thread then mixes their parts itself, never worse than one core). Open: worker thread priority, a measurement on a 4-core laptop, and the plug-in using the host's CLAP thread pool. |
| No switch panel in the editor | Done 2026-12-14: the editor shows the set's switches that are not a stop's drawknob (`Console::panel_switches`), as tablets, and the project saves them (`active_switches`; older projects keep the set's defaults). |
| Editor on macOS and Linux; Bitwig | Windows only so far; tested in REAPER and SoundCraft, each with a suite and an end-to-end run (BWV 565 on Pitea, played live and bounced). |
| A live session is silent while a project's set decodes | About 30 s for Pitea. A progress note in the editor exists ("Loading ..."); the host shows nothing. |
| One REAPER check out of limit | Settled 2026-12-13: the rotary cabinet's angle; the check compares the mono sum now (0.11 dB apart). |

## Against GrandOrgue and Hauptwerk (2026-12-14)

What the two established organ programs offer that OrganCraft does not, from their public
documentation and feature lists, not their code (clean room). Where OrganCraft already matches
or goes beyond them: [target-app-parity.md](target-app-parity.md). Hauptwerk is a trademark of
Milan Digital Audio LLC; OrganCraft is not affiliated with either project.

| Gap | GrandOrgue | Hauptwerk | OrganCraft today |
|---|---|---|---|
| Audio routing to several outputs (ranks or divisions to their own speakers), surround | Audio groups: ranks assigned to outputs | Advanced edition: mixer buses, up to 1024 channels, surround/3D | Implemented (2026-12-30): per-windchest-group multi-output routing up to 4 stereo pairs (8 channels: Ch 1-2, 3-4, 5-6, 7-8) via `audio.routing`, `audio.route_set`, and Settings > Audio; folds down cleanly to Ch 1-2 on stereo devices (unit-tested, not yet tried on multi-channel hardware) |
| Per-rank and per-pipe voicing (level, tuning, brightness, panning) | Organ settings per rank and pipe (amplitude, tuning, delay) | Advanced edition: per-pipe volume, brightness, tuning, expression, tremulant, wind, panning, EQ | Live per-stop voicing (`voicing.list`/`set`/`reset` + Organ page Voicing section, saved per organ under `voicing/<organ>.json`: gain -24..+12 dB, tuning -100..+100 cents, stereo pan -1..+1, high-shelf brightness EQ -12..+12 dB above 1.5 kHz), plus organ-wide tuning/temperament and set rank levels |
| Loading only some ranks to save memory; memory compression | Ranks or audio groups can be left out | Per-rank memory options, lossless compression | Selective stop/rank loading (`ranks.list`, `ranks.set`, Organ page Selective rank loading section, persisted under `rank_load/<organ>.json`: excluded stops skip WAV decoding and consume zero RAM while keeping stop indices and combinations stable); loaded pipes remain 16-bit stereo in memory |
| Polyphony limit you set | Through latency and buffer settings | Polyphony management | Configurable cap (`engine.polyphony`, 16 to 2048 voices, zero-alloc voice stealing) |
| MIDI output (drive lights, other instruments) | MIDI send events | MIDI output | Implemented (2026-12-28): `midi.outputs`, `midi.output_set`, MIDI page Output picker; emits Program Change / CC feedback on stop, coupler, tremulant, switch, enclosure, and General Cancel changes (unit-tested, not yet tried on physical console hardware) |
| The set's own console panels and images | Panels from the organ definition | The set's console screens, several monitors | Implemented (2026-12-28): optional `"Photo console"` view next to the drawn Console when an ODF declares `[ImageNNN]` or control `ImageOn`/`ImageOff`/`BitmapNNN` art |
| Combinations stored in the organ definition | Read from the ODF | The set's combination system | Generals and divisionals read from ODF into OrganCraft's bank (both standalone app and CLAP plug-in), with UI pistons for generals (including >10) and divisionals, and General Cancel clearing console switches |
| Recorded (wave) tremulants | Wave tremulants | Yes | Implemented (2026-12-28): `TremulantType=Wave`, `IsTremulant` on pipes/attacks/releases, live crossfade under held keys; `Synth` tremulants use OrganCraft's LFO |
| Wind model | Basic | Detailed wind supply model | Implemented (2026-12-30): 2nd-order damped bellows + regulator model per windchest group (`engine.wind` 0.0-1.0, Settings > Audio Steady/Classic/Baroque presets) with load-dependent sag, bounce, and subtle pitch droop; bit-identical bypass at 0% |
| ASIO, JACK | JACK on Linux; WDM/KS and WASAPI on Windows | ASIO | The system's default shared device (cpal) |
| Packaged for Linux and macOS | AppImage, Debian packages, macOS builds | Windows and macOS installers | Windows tested; macOS and Linux binaries from 0.4.0, packaging in progress (beta checklist) |

## Command line and MCP (audit 2026-12-13)

Every one of the bus commands (104 at the audit, 111 after the fixes) is a CLI command (`organcraft-mcp run`, `commands`), an MCP
tool and a live-control command, because all three list the bus catalog. The audit looked for
what the window can do that the catalog cannot, and for wrong MCP annotations.

| Gap | Note |
|---|---|
| Installed organs could not be listed | Fixed 2026-12-13: `organs.installed` (the Library page's scan, moved into `organcraft-core`). Before, an assistant saw only the starter organs. |
| MCP annotations | Fixed 2026-12-13: `openWorldHint` and `destructiveHint` come from the catalog (`CommandSpec::open_world`, `destructive`), also in `commands --json`. Before, `llm.models`, `llm.test`, `speech.say` and `voice.start` (text to a cloud model or voice) were not marked open-world, and only `midi.delete` was marked destructive; now also `sampleset.remove`, `midi.map_clear`, `combo.store`, `capture.build_odf`, `capture.package`. |
| Window navigation and a screenshot of the live window | Fixed 2026-12-13: `ui.state`, `ui.page`, `ui.screenshot` (egui photographs its own next frame; an existing file is never overwritten). They need the open window (`organcraft --control PORT`); a headless session says so. `scripts/screenshots.py` uses them for the README screenshots. The DAW tests still photograph the plug-in's editor inside the host with PrintWindow: that window belongs to the host. |
| All couplers off, all tremulants off | Fixed 2026-12-13: `coupler.set_all`, `tremulant.set_all` (with undo, like `stop.set_all`). |
| Skin and zoom | Fixed 2026-12-13: `ui.skin`, `ui.zoom`. |
| The CLAP plug-in's control port | Narrowed 2026-12-14: 21 commands now. Added `switch.set` (and panel switches in `organ.console`), `coupler.set_all`, `tremulant.set_all`, `tonewheel.drawbar`, `tonewheel.rotary`, `combo.store` and `organs.installed`. Still not there: tuning and temperaments, recording, playing files, loading another organ over the port. `combo.store` is not covered by a unit test (it writes to the user's combination folder). |

## Tier 5 - the Hauptwerk gap

| Gap | Status in FEATURES |
|---|---|
| Recorded wave tremulants | Done 2026-12-28: ODF parses `TremulantType=Wave` vs `Synth` and `IsTremulant` (`-1`/`0`/`1`) on pipes, alternative attacks, and releases; `organcraft-core` loads untremmed and tremmed variants, skips the synthesised LFO for `Wave` tremulants, and crossfades held notes allocation-free when a wave tremulant is toggled. Tested with synthetic WAV/ODF tests, not yet on a real commercial/free wave-tremulant sample set by ear. |
| Combinations defined in the ODF | Done 2026-12-28 (except `StoreInGeneral`/`StoreInDivisional` per-element ODF flags). An organ without a bank file gets one filled from the definition's generals and divisionals in both the standalone app and the CLAP plug-in; `combo.load_odf` (Registration menu, after a question and a backup) restores them; `combo.odf_list` lists them; the Console piston rail shows populated generals above 10 and per-manual divisional pistons; General Cancel clears free console switches. Tested with synthetic definitions, headless console, and `egui_kittest`. |
| Photographic console from the set's images | Done 2026-12-28: `organcraft-odf` parses `[Organ]` panel dimensions/grid, `[ImageNNN]` background layers, and positioned or grid-placed stops, couplers, tremulants, switches (`ImageOn`/`ImageOff`), and stepped enclosures (`Bitmap001..NNN`); `organcraft-app` offers a `"Photo console"` / `"Drawn console"` toggle whenever the loaded ODF declares panel art, keeping the piston rail and playable keyboards below. |
| MIDI output (console feedback to hardware) | Done 2026-12-28: `organcraft-core` (`midi_out.rs`) lists and opens a `midir` output port (`midi.outputs`, `midi.output_set`, MIDI page Output section) and sends CC/Note feedback on stop, coupler, tremulant, switch, enclosure, and General Cancel changes (zero overhead when no output is connected). Unit-tested for message encoding and bus catalog; not yet verified on physical console hardware. |
| One expression pedal per swell box | Done 2026-12-14: the MIDI page has a Learn button for every swell box of the loaded organ, named as in the set (the engine had per-box bindings already; the page offered only two fixed buttons). |
| MIDI learn monitor, per-input channel mapping, hot-plugged inputs | Built 2026-12-24: monitor on the MIDI page and `midi.monitor`; per-input routes (`midi.inputs`, `midi.route`); the window polls the input list every 2 s and releases all keys when an input goes. Not verified on hardware: no real device was played, plugged in or unplugged, and the monitor and routes were never seen with a real input (tests feed messages to the console). Limits: two inputs of the same name share routes; the poll is only in the window (headless sessions use `midi.rescan`); the plug-in has no per-input routing (the host delivers its MIDI); macOS and Linux hot-plug untried. |
| Undo and Redo of stop changes | Done 2026-12-14: Edit > Undo Stop Change (Ctrl+Z) and Redo Stop Change (Ctrl+Y, also Ctrl+Shift+Z) run `combo.undo` / `combo.redo`, enabled only when there is something to undo or redo. While a text field has the keyboard (chat, search), Ctrl+Z edits the text instead. |
| PNG parity goldens | Done 2026-12-28 (core views). `egui_kittest` wgpu snapshots (default threshold 0.6, `pixels_per_point = 1.0`, compared on Windows) cover Console (`demo()`), empty Console (tonewheel), MIDI ports/routing/bindings (each dark and light), and the CLAP editor (tonewheel and organ views), plus WCAG AA (>= 4.5:1) contrast tests for every skin. Not covered by goldens yet: Library, Music, Demo, Score, Organ, SampleSet, Settings, Welcome, and Help pages; GitHub Actions `windows-latest` WARP rendering to be confirmed on next push. |
| Windchest pressure model | Done 2026-12-30: 2nd-order damped bellows + regulator spring-mass model per windchest group in `organcraft-dsp` (`Sampler::set_wind_depth`), wired via `engine.wind` and Settings > Audio (`Steady 0%`, `Classic 50%`, `Baroque 100%`). Unit-tested; not yet tuned by ear on a real Baroque sample set. |
| An optional algorithmic room next to the church reverb and impulse responses | Idea from the closed PR #1 |

## Tier 6 - other instruments and surfaces

| Gap | Status in FEATURES |
|---|---|
| Theatre organ second touch and traps | Planned |
| Tonewheel demo programme and vibrato | Done 2026-12-26: scanner vibrato and chorus (`V1`-`V3`, `C1`-`C3`) in `organcraft-dsp`, `tonewheel.vibrato` + Console combo box + CLAP parameter `0x2008` (`Vibrato`, 17 parameters total) and editor tablets, and the 4-preset Tonewheel demo programme on the Demo page (`ballad`, `full`, `jazz`, `gospel`, `tonewheel.demo`). Tested by unit tests, counting-allocator test and clap-validator, not by ear. |
| Orchestrion | Partial (data only) |
| Tablet/web panel | Planned |

## Recording track (needs hardware)

| Gap | Status |
|---|---|
| Plunger hat and key clicker | Designed (drawings, printed parts, firmware), not built; protocol tested in memory |
| Robot arm over MCP | Planned (returns `not_implemented`) |
| Multi-perspective microphone alignment | Planned |
| Recording a real organ | Never run on a real organ yet |
