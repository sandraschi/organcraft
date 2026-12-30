# Features

What OrganCraft does today, what it does in part, and what is planned. Status words mean what
they say: **Implemented** works and is tested; **Partial** works with the limits named;
**Planned** does not exist yet. Nothing here is a stub dressed up as a feature.

Measured on 2026-12-30: `cargo xtask ci` passes (all 7 steps), 319 tests, 130 commands.

Measured on 2026-12-13: `cargo xtask ci` passes all 7 steps, 203 tests, the MCP stdio server lists one tool per command (104 at the audit, 111 with the `ui.*`, `coupler.set_all` and `tremulant.set_all` commands added the same night).

Measured on 2026-12-03: `cargo test --workspace` = 121 tests, all passing; MCP stdio probe sees
64 tools. Played end to end on Goliath with two sets by Lars Palo: Burea Gravkapell (11 stops,
295 pipes) and Piteå School of Music, including its 61-stop Extended organ (3254 pipes, then 4.9 GB
in memory, loaded in 8.4 s): MIDI notes arriving on a system MIDI port sound the manual
(channel 1) and the pedal (channel 4), and the Windows audio meter for the process shows the same
level the engine reports.

## Contents

1. [Sample sets and organ definitions](#1-sample-sets-and-organ-definitions)
2. [Sound engine](#2-sound-engine)
3. [MIDI input](#3-midi-input)
4. [Console and window](#4-console-and-window)
5. [Music: library, player, demos](#5-music-library-player-demos)
6. [Score and organ pages](#6-score-and-organ-pages)
7. [Assistant: chat, voices, skills](#7-assistant-chat-voices-skills)
8. [Recording a real organ](#8-recording-a-real-organ)
9. [CLI, MCP and agents](#9-cli-mcp-and-agents)
10. [Quality and packaging](#10-quality-and-packaging)
11. [Planned instruments and surfaces](#11-planned-instruments-and-surfaces)
12. [Measured](#12-measured)

## 1. Sample sets and organ definitions

| Area | Crate | Status |
|---|---|---|
| WAV chunk walker, `smpl` loop and `cue ` reader | organcraft-odf | Implemented |
| `smpl`/`cue ` writer that keeps the RIFF size valid | organcraft-odf | Implemented |
| ODF reader: manuals, stops, tremulants, enclosures, pipe counts | organcraft-odf | Implemented |
| ODF reader: pipes inside stops, divided stops, `REF` borrowing, per-pipe gain | organcraft-odf | Implemented |
| ODF reader: windchest routing, enclosures, tremulant parameters, couplers | organcraft-odf | Implemented |
| ODF reader, new style: stops that borrow pipes from one or more `Rank` sections, gain in decibels, pitch tuning per rank and pipe, organ-wide level | organcraft-odf | Implemented (all ranks of multi-rank stops sound) |
| ODF reader: `[SwitchNNN]` logic (`Function=And/Or/Not/Xor/Nand/Nor`, `switch.set`) and alternative attacks (`PipeNNNAttackCount` round-robin) | organcraft-odf, -dsp, -core | Implemented |
| ODF reader: generals and divisionals of the definition (recall sets what they list; `combo.odf_list`, `combo.load_odf`; no buttons for divisionals yet) | organcraft-odf, -core, -app | Implemented |
| ODF reader: recorded wave tremulants (`TremulantType=Wave`, `IsTremulant` on pipes, attacks, and releases) | organcraft-odf, -core | Implemented |
| ODF writer (`write_odf_text`, `capture.build_odf`) and `.orgue` packager (`capture.package`) | organcraft-odf, -core | Implemented (round-trip tested into `load_organ` and `Sampler`) |
| Organ packages (`.orgue`): several organs per package, `package.orgue::Organ.organ` | organcraft-core | Implemented |
| WavPack-compressed samples (via the `wavicle` crate), decoded on all cores | organcraft-core | Implemented (mono and stereo, lossless) |
| Temperaments built from their definitions (6), live concert pitch (`A4`) and transposition (`organ.tuning`) | organcraft-odf, -dsp, -core | Implemented |
| Presets: Hollabrunn (published stop list, unverified), Holywell orchestrion | organcraft-core | Partial (data only) |

## 2. Sound engine

| Area | Crate | Status |
|---|---|---|
| Sampled pipe voices: `i16` stereo PCM, 4-point Catmull-Rom cubic interpolation, multi-loop sustain, multi-release crossfade, zero-alloc audio-thread drop return, 2048 voices, transparent soft-knee limiter | organcraft-dsp | Implemented |
| Engine: load pipes to RAM as `i16` stereo (16/24-bit PCM, 32-bit float/int), audio out, all MIDI inputs opened and counted | organcraft-core | Implemented |
| Separate release sample files by key hold duration (`MaxKeyPressTime`) | organcraft-odf, -dsp, -core | Implemented |
| Enclosure (swell) per windchest: amplitude + wooden-shutter low-pass darkening, by slider or MIDI controller 11 or 7 | organcraft-dsp, -core | Implemented |
| Built-in stereo church acoustic reverb (Dry / Chapel / Parish / Cathedral presets + wet slider, zero-alloc Schroeder-Moorer DSP, `organ.reverb`) | organcraft-dsp, -core, -app | Implemented |
| Partitioned FFT stereo convolution reverb for real church `.wav` impulse responses (512-frame blocks, up to 5.46 s IR, zero-alloc audio thread, `organ.ir_load` / `organ.ir_clear`) | organcraft-dsp, -core, -app | Implemented |
| Couplers (keys also play the destination manual, with key shift and `UnisonOff`) | organcraft-core | Implemented |
| Tremulant | organcraft-odf, -dsp, -core | Implemented (recorded `TremulantType=Wave` samples with `IsTremulant` attack/release selection and live crossfade under held keys, plus synthesised level-and-pitch LFO for `TremulantType=Synth`) |
| Windchest pressure model: damped bellows and regulator per windchest group, sag by load, slight pitch droop (`engine.wind`, Settings > Audio) | organcraft-dsp, -core, -app | Partial (tested, not tuned by ear; the setting is not kept after closing) |
| Per-stop voicing: loudness, tuning, position, brightness (`voicing.*`, Organ page), saved per organ, also in WAV files | organcraft-dsp, -core, -app | Implemented (the CLAP plug-in does not use it) |
| Polyphony cap (`engine.polyphony`, 16 to 2048 voices) | organcraft-dsp, -core, -app | Implemented (not kept after closing) |
| Loading only some stops (`ranks.list`, `ranks.set`, Organ page), saved per organ; the CLAP plug-in follows | organcraft-core, -app, -clap | Implemented |
| Several loudspeaker pairs, one per windchest group (`audio.routing`, `audio.route_set`, up to 8 channels) | organcraft-dsp, -core, -app | Partial (tested in software, not on a device with more than two channels; not kept after closing) |
| Tonewheel generator with 9 drawbars, authentic 12-gear-ratio mechanical pitches (91 wheels, octave foldback), single-trigger 2nd/3rd harmonic percussion, key-click, scanner vibrato and chorus (`V1`-`V3`, `C1`-`C3`), warm tube overdrive, and 4-preset Tonewheel demo programme (`ballad`, `full`, `jazz`, `gospel`) (`tonewheel.*` + the Console's tonewheel bar + Demo page); on at start while no organ is loaded, so the first key press sounds; with no organ the Console shows the tonewheel bar and a clickable 49-key keyboard (`tonewheel.key`) | organcraft-dsp, -core, -app, -clap | Implemented |
| Rotary speaker (Leslie style) for the tonewheel voice: 800 Hz crossover to a treble horn and a bass drum, each with its own Doppler delay line (horn +/-0.55 ms, about the 17 cm radius of a real horn: about +/-4 cents at slow, +/-40 cents at fast) and amplitude modulation 90 degrees from the Doppler, left and right microphones on opposite sides; slow 0.8/0.7 Hz and fast 6.8/5.8 Hz with mechanical inertia (horn about 0.65 s, drum about 2 s). No stop (brake) position, a gentle 6 dB/oct crossover, no cabinet reflections or microphone distance, and the drum gets its own Doppler (a real one is a rotating baffle over a fixed woofer) | organcraft-dsp | Implemented |
| Starter organs: two free sets by Lars Palo (CC BY-SA 2.5) installed with one click from Setup or an empty Library (`organs.starters`, `organs.install_starter`): one `.orgue` download from the maker's server into `GrandOrgue\packages`, progress and cancel, then loaded | organcraft-core, -app | Implemented (download tested 2026-12-13: 643 MB, loads and plays) |
| Dual-rotor rotating speaker cabinet (800 Hz horn/drum crossover, independent mechanical inertia, amplitude + stereo Doppler pitch-shift delay lines) | organcraft-dsp, -core, -app, -clap | Implemented |
| Audio device choice and fixed buffer size (`audio.devices`, `audio.configure` + Settings > Audio UI) | organcraft-core, -app | Implemented |
| CLAP 1.2.2 DAW instrument plug-in (`organcraft_clap.dll`, installed as `OrganCraft.clap`, id `dev.sandraschi.organcraft`): stereo output, CLAP + MIDI note input (ch 1-3 manuals, ch 4 pedal, mapped like the app; CC 7/11 swell, CC 1 rotary, Program Change 0/1-64/126/127 for GC/Generals/presets/Stepper), the app's own engine (couplers, switch logic, tremulants, stop changes under held keys), 17 automatable params incl. Registration and Vibrato, JSON state with stops, couplers and tremulants, opt-in localhost control port (`ORGANCRAFT_CLAP_CONTROL`), zero-config tonewheel or a GrandOrgue set (folder or package) from the editor, `ORGANCRAFT_ORGAN` or the saved state, decoded on the plug-in's own thread (the host stays responsive; offline renders wait for it via `clap.render`), Foundations registration on every keyboard by default; editor window on Windows (drawknob jambs, couplers, registrations, swell, drawbars, Ctrl+wheel zoom) | organcraft-clap | Implemented, tested 2026-12-13 by rendering in REAPER 7.86 (73 checks, incl. editor screenshots), SoundCraft 0.21 (45 checks) and clap-validator 0.4.1 (34 passed, 0 failed) on Windows, see [DAW_TESTS.md](DAW_TESTS.md) and [CLAP_AND_VST3.md](CLAP_AND_VST3.md); editor on macOS and Linux Planned |

## 3. MIDI input

| Area | Crate | Status |
|---|---|---|
| Zero-config MIDI: channels 1 to 3 = keyboards, 4 = pedal | organcraft-core | Implemented |
| Expression pedal: controller 11 or 7 on any channel moves every swell box together; each box can have its own pedal (MIDI page: Learn per box, named as in the set) | organcraft-core, -app | Implemented |
| MIDI page: inputs with activity lights, the channel plan and a message monitor (`midi.monitor`, last 256 messages kept) | organcraft-core, -app | Implemented |
| Per-input channel routing to a manual, the plan or nowhere (`midi.inputs`, `midi.route`, saved by input name in `midi_inputs.json`) | organcraft-core, -app | Implemented |
| Inputs plugged in or out while the window is open (polled every 2 s) | organcraft-core, -app | Implemented; not yet tried with a real device |
| Hardware guide: keyboards, waterfall manuals, 30 and 32 note pedalboards, DIY build ([docs/HARDWARE.md](HARDWARE.md)) | docs | Written |
| MIDI learn and per-box expression CC (`midi.learn`, `midi.map_list`, `midi.map_clear`, persisted to `midi_map.json`) | organcraft-core | Implemented |
| MIDI hot-plug rescan (`midi.rescan`) | organcraft-core | Implemented |
| MIDI output console feedback (`midi.outputs`, `midi.output_set`, MIDI page): the state of stops, couplers, tremulants, switches and swell boxes, whatever changed them | organcraft-core, -app | Partial (tested in software, not on a real console; the port is not kept after closing) |
| Combinations (generals, divisionals, stepper, General Cancel, 16-stage progressive Crescendo pedal, per-organ JSON persistence) and registration Undo/Redo (`combo.*`, console thumb-piston rail + Crescendo slider) | organcraft-core, -app | Implemented |

## 4. Console and window

| Area | Crate | Status |
|---|---|---|
| Console window: ivory drawknobs per division, keyboards and a radiating pedalboard (wooden naturals, raised sharps at the far end, centred under the manuals) whose keys light when played (mouse, MIDI, couplers), swell, coupler and tremulant controls, level meter, MIDI inputs with activity lights, Ctrl+wheel zoom | organcraft-app | Implemented |
| Library page: organ cards with search, Load, the GrandOrgue organ and package folders plus folders added in Settings; last organ reopened at start | organcraft-app | Implemented |
| Organs load on a worker thread with a progress bar; the window stays responsive | organcraft-app | Implemented |
| Divisions wrap into rows to fit the window; long stop names shrink to fit the knob | organcraft-app | Implemented |
| Skins: Baroque Console (default), Dark, Light, or follow the system; painted sun and moon switch; serif face; all settings saved in `%LOCALAPPDATA%\organcraft\ui.json` | organcraft-app | Implemented (not yet on the shared craft skin system) |
| Craft shell: 8-menu bar (File, Edit, View, Registration, Play, Capture, Window, Help) with switch on hover, hideable tab bar (Ctrl+B), status bar (bottom, top, off), command palette (Ctrl+K), keyboard shortcut sheet (F1), Help Center built from `HELP.md` (7 tabs), Licenses & Notices (all 585 crates), About | organcraft-app | Implemented |
| Welcome screen: what the app is, three cards (console, organs, hear a piece), three checks (sound, MIDI, organs); shown at start until switched off; Help > Welcome Screen, `--welcome` | organcraft-app | Implemented |
| Setup in five steps (organs, sound check with a test note, MIDI inputs, assistant and voices, tour); Skip at any step; Help > Setup opens it | organcraft-app | Implemented |
| Settings page (Ctrl+,): Appearance, Audio, MIDI, Library folders, Agents and MCP (open the control port, copy client commands), Reset | organcraft-app | Implemented |
| App actions through the command catalog | organcraft-app | Implemented (volume slider excepted) |
| Edit > Undo and Redo of stop changes (Ctrl+Z, Ctrl+Y) | organcraft-app | Implemented |
| Photographic console from a sample set's own images (`[ImageNNN]`, `ImageOn`/`ImageOff`, enclosure `BitmapNNN`, optional `"Photo console"` view) | organcraft-odf, -core, -app | Partial (looked at with Burea Gravkapell; the newer `[PanelNNN]` format is not read) |

## 5. Music: library, player, demos

| Area | Crate | Status |
|---|---|---|
| A piece to a 24-bit WAV file, faster than real time: Save as WAV on the Music page, `play.render` | organcraft-core, -app | Implemented |
| Pieces without a pipe organ, on the built-in tonewheel voice | organcraft-core, -app | Implemented |
| MIDI files: tempo map, voices, ranges (`midly`) | organcraft-core | Implemented |
| Arranger: stop families from names (German, French, English, Dutch, Swedish, Italian), manual roles, 6 registration presets, voices to manuals and pedal, octave folding | organcraft-core | Implemented (reads names; odd names can fool it, `registration.preview` shows the result) |
| MIDI player on its own thread: per-key counting, pause, live tempo, stop releases only its own keys | organcraft-core | Implemented (about 1 ms timing) |
| MIDI library (`%LOCALAPPDATA%\organcraft\midi`): import, edit, delete, search; Mutopia downloads incl. zipped sets | organcraft-core, -app | Implemented (grandorgue-mcp Bach depot imported: 207 files) |
| Mutopia organ catalogue: 185 pieces, all Public Domain or Creative Commons, bundled and refreshable | organcraft-core | Implemented |
| Demo programme: 14 pieces from Bach to Gigout and Widor, each with a registration | organcraft-core, -app | Implemented (BWV 565 heard on Piteå Extended) |
| Find Organs: 29 sample-set entries from the GrandOrgue wiki, free / demo / paid ODF, maker pages only | organcraft-core, -app | Implemented |

## 6. Score and organ pages

| Area | Crate | Status |
|---|---|---|
| Score page (F9): MIDI read onto right hand, left hand and pedal staves, engraved by `acorde` (crates.io), drawn with `resvg` line by line; cursor follows the player and lights the sounding notes, page follows; Play, Pause, Stop, Speed, Size | organcraft-core, -app | Implemented (notation is a reading of a performance; about 60 % of bars line up note for note, the rest move evenly through the bar) |
| CLI/MCP `sheet.export`: a library entry or MIDI file to SVG | organcraft-core | Implemented |
| Organ page (F10): the set's photographs (info page first), facts from `[Organ]`, stop list with pitch and family, history from the set's info page; CLI/MCP `organ.info` | organcraft-core, -app | Implemented (seen on Piteå Extended; sets without an info page show facts and stops only) |

## 7. Assistant: chat, voices, skills

| Area | Crate | Status |
|---|---|---|
| Chat sidebar (Ctrl+J): streaming, tools from the catalog, read-only tools run, others need Allow once, 6 rounds, transcripts | organcraft-core, -app | Implemented (tried with Ollama gemma4:12b) |
| LLM providers: Ollama, LM Studio, OpenAI, DeepSeek, OpenRouter, Anthropic, Gemini; tool calling and streaming in each family's format; keys in Windows Credential Manager | organcraft-core | Implemented (only Ollama tried live; the others are tested against recorded JSON) |
| Chat voices: assistant, Johann Sebastian (Baroque German), Saint-Sulpice maître, teacher, organ builder, theatre organist; prompts menu | organcraft-core, -app | Implemented |
| Read aloud (Gemini 3.8 Flash TTS) with a voice and delivery style per persona; Johann Sebastian in a deep male voice; through SpeechCraft, speech-mcp as fallback (voice only) | organcraft-core, -app | Implemented, heard live (needs SpeechCraft or speech-mcp running with a Google key) |
| Bundled skills (10) as MCP resources, `organcraft_skill_read`, CLI `skills`, Help > Bundled Skills | organcraft-core, -mcp, -app | Implemented |
| CLI `ask` (streams, asks before changing tools, `--persona`) | organcraft-mcp | Implemented |

## 8. Recording a real organ

| Area | Crate | Status |
|---|---|---|
| Recorder: any audio input to 32-bit float WAV, drops and clipping reported | organcraft-core | Implemented (tried with a webcam microphone) |
| Capture plan (timed press, hold, release, room tail per key) | organcraft-capture | Implemented |
| Keybed calibration by waypoint interpolation | organcraft-capture | Implemented |
| Human actuator (prompt list) | organcraft-capture | Implemented |
| Capture session, human tier: `capture --out take.wav --first 36 --last 96` prompts each key while recording, writes `take.steps.json` | organcraft-mcp | Implemented (never tried on a real organ) |
| Plunger hat actuator (DIY keyboard hat, line protocol `P<n>`, `R<n>`, `A`) | organcraft-capture | Partial (protocol tested in memory; not yet connected to a serial port) |
| Key clicker: carriage with two scotch-yoke plungers, drawings, printed parts, RP2040 firmware speaking the plunger protocol ([hardware/clicker](../hardware/clicker/README.md)) | hardware | Designed (firmware compiles and its logic is tested; nothing built yet) |
| Robot arm actuator over MCP (Nori A3, saschirob) | organcraft-capture | Planned (returns `not_implemented`) |
| Sample set ledger: blocks (rank over a note range) through Planned, Recorded, Needs retake, Edited, Reviewed, In the ODF; takes with verdicts and reasons; one workflow rule; the next visit's capture plans; `sampleset.*` commands; `capture --ledger --block` logs the take | organcraft-capture, -core, -mcp | Implemented (tested on temporary files; not yet used on a real sampling project) |
| Sample Set page (F11): the ledger as a board (the craft suite's kanban board, vendored in `crates/craft-kanban`), drag to move, refused moves say why, takes accepted or marked for a retake, blocks planned, next visit listed | organcraft-app | Implemented (drawn and driven in tests; not yet looked at on screen) |
| RMS slicing of a recording into notes | organcraft-ai | Implemented |
| Pitch estimate by autocorrelation | organcraft-ai | Implemented |
| Cutting a multi-note take into per-pipe WAVs (`capture.slice_take`) | organcraft-ai, -core | Implemented (multi-perspective mic alignment Planned) |
| Loop point search, release marker detection, pitch correction, WAV `smpl`/`cue ` stamping (`capture.analyze_pipe`) | organcraft-ai, -core | Implemented |

## 9. CLI, MCP and agents

Details and examples: [CLI and MCP](CLI_AND_MCP.md).

| Area | Crate | Status |
|---|---|---|
| Command catalog: 130 dotted commands with JSON parameters and a read-only flag, one session | organcraft-core | Implemented |
| Stateless verbs (`dispatch`: inspect, odf, load report, temperament, presets) | organcraft-core | Implemented (the session catalog is the full bus) |
| CLI: `inspect`, `odf`, `load`, `temperament`, `presets` | organcraft-mcp | Implemented |
| CLI: `play <organ>` (all stops drawn, plays from MIDI, `--test-note`, `--seconds`) | organcraft-mcp | Implemented |
| CLI: `commands [--json]`, `describe <id>`, `run --cmd id={json}` | organcraft-mcp | Implemented |
| MCP stdio server (`mcp`): one tool per command, in-process engine | organcraft-mcp | Implemented (headless plane) |
| Live plane: app `--control PORT`; `mcp --connect PORT` and `run --connect PORT` drive the open window | organcraft-core, -app, -mcp | Implemented (127.0.0.1 only, off unless asked for; port 14134 registered) |

## 10. Quality and packaging

| Area | Crate | Status |
|---|---|---|
| App `--smoke` (no window, no audio): catalog, menus to catalog commands, help tabs, icon | organcraft-app | Implemented (draws nothing) |
| Window tests (`egui_kittest`, headless): all eight menus, every page and Settings section draws, Help menu items, shortcuts, command palette, console clicks, every control has an accessible name | organcraft-app | Implemented (19 tests) |
| Contrast check: every text and background pair of every skin at WCAG AA (4.5:1), light slider rails at 3:1 | organcraft-app | Implemented (test) |
| Installer (per-user NSIS), start scripts, release script, MCP bundle | scripts, installer | Implemented (vendored craft template) |
| PNG parity goldens | - | Planned |

## 11. Planned instruments and surfaces

| Area | Crate | Status |
|---|---|---|
| Theatre organ second touch and traps | - | Planned |
| Tablet/web panel | - | Planned |

## 12. Measured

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
samples, then stereo 32-bit float; a set takes several times its size on disk. Since then samples
are held as 16-bit: Piteå Extended took 3.8 GB on 2026-12-26, and loading took 61 to 77 s with every
core busy with other work (27 s on 2026-12-13). The 0.1.0 release
binaries are larger (`organcraft.exe` 22.8 MB, `organcraft-mcp.exe` 6.4 MB) since the score,
assistant and speech features arrived.
