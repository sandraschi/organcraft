# Changelog

## 0.6.0 - not released yet

- Welcome screen: three ways to begin, and whether sound, MIDI and organs were found. It opens at start until you clear its checkbox. The step-by-step setup is now Help > Setup.
- Save as WAV on every piece of the Music page.
- Without a pipe organ, pieces play on the built-in tonewheel organ (`midi.play`, `demo.play`, `melody.play` and the Music and Demo pages). Before, they refused.
- The voice panel is in English; Johann Sebastian still speaks German.
- The skill on theatre organs is now called `organcraft-theatre-and-tonewheel`, and no longer says that the tonewheel organ is missing.
- New command `play.render`: a library piece, a MIDI file or a built-in melody becomes a 24-bit WAV file, faster than real time and without a sound card. It uses the loaded organ as it is set, an organ file you name, or the built-in tonewheel voice. The loudest moment is 1 dB below full scale. An existing file is refused.
- The built-in tonewheel voice is about 10 dB louder; one key was hard to hear next to an organ stop. The CLAP plug-in changes with it.
- `midi.import` reports an error when nothing was added. It used to report success for a file that is not MIDI.
- `organcraft-mcp run` keeps the results of the commands before one that fails, and reads all parameters before the first command runs. The exit code still says that it failed.
- Agents get folders. `organcraft-mcp mcp` starts only with `--automation-read-root DIR` and `--automation-write-root DIR`, and refuses files outside them, also in a window it drives with `--connect`. **Change your MCP client's arguments**; the Claude Desktop bundle asks for the two folders. Limits: docs/CLI_AND_MCP.md.
- Security: a web page open in a browser on the same computer could send a command to an open control port. The port now closes the connection at the first line that is not JSON.
- Fixed: with the built-in tonewheel organ on, all sound could stop for good after a few minutes, and `play.render` could end the MCP server. The rotating speaker read one place past its buffer. If the sound engine ever fails or the sound device goes away, the status bar, the welcome screen, `craft.status` and `craft.health` now say so (`sound_problem`).
- Fixed: a damaged or malicious `.orgue` file could end the program by claiming an enormous size.
- Fixed: a note without a length, or one a MIDI file never releases, no longer hangs. A saved WAV fades out over its last 20 ms instead of stopping in the middle of a wave.
- `sheet.export` writes only to names that end in `.svg`. `capture.package` leaves out the package it is writing and refuses folders with links in them. `combo.store` reports when saving failed. `sheet.export`, `capture.slice_take` and `capture.analyze_pipe` are marked as able to overwrite.
- The control port refuses requests over 16 MB and more than 64 connections at once, and closes a connection whose request for folder limits it refuses.
- Agents cannot use a file that is a hard link, because its other name may lie outside their folders.
- If the system stops asking for sound without an error, `sound_problem` says so after five seconds.
- `capture.slice_take` does not write through a link that has the name of a pipe file.

## 0.5.0 - 2026-12-25

- 2026-12-24 Combinations from the organ definition. An organ without a saved bank gets the definition's generals and divisionals; an existing bank file is never touched by loading. A recall sets only what such a combination lists; placeholders that turn nothing on take no piston. Registration > Restore the Organ's Own Combinations asks, backs the file up and replaces generals and divisionals. New commands `combo.odf_list`, `combo.load_odf`; 116 commands. Stored registrations now include console switches; older bank files leave the switches alone as before. Moving a switch no longer allocates memory (a Program Change can do it on the audio thread). Tested with test definitions and a headless console, not by ear.

- 2026-12-24 A full tutti renders on several cores. Pitea Extended with every stop and coupler (936 voices) was slower than real time on one core while Goliath was busy (5 s of audio in 4.0 to 6.3 s). The renderer now keeps the voices in up to four parts (half the cores, at least one), each a `Sampler`; above 128 voices sounding, worker threads started with the engine mix parts, and the audio thread mixes any part no worker has claimed, so it is never slower than one core. It never waits on a lock and allocates nothing (the plug-in's counting-allocator test passes). Parts are added in a fixed order, so the sound does not depend on which thread mixed what; against one part it differs only by rounding (test: 300 voices, one part and four, within 1e-5 of the peak). A held pipe with its swell box open takes a shorter inner loop, and the interpolation reads its four neighbours with one bounds check; both give bit-identical samples (tests). Measured under the same load, back to back: 4.02 s on one core, 2.80 s with the pool. `ORGANCRAFT_VOICE_PARTS=1` turns the workers off.

- 2026-12-24 MIDI inputs. The MIDI page has a monitor (the last 32 messages with what each does; Pause, Clear) and per-input channel routing (a channel of one input to a manual, to the plan, or ignored; saved by input name in `midi_inputs.json`). The window looks for inputs plugged in or out every 2 s, names them in the status bar, and releases all keys when one goes. New commands `midi.monitor`, `midi.inputs`, `midi.route`; 114 commands. Tests feed messages to a headless console; nothing was tried with a real MIDI device or a hot plug.

## 0.4.0 - 2026-12-14

Changes since v0.3.0 (commit subjects, newest first):

- hardware(pedalboard): build manifest in six assemblies for MakerCraft
- ´╗┐docs: HELP and CHANGELOG for Edit menu Undo/Redo
- app: Edit menu Undo/Redo of stop changes; specs for delegated gaps
- clap: control port grows from 14 to 21 commands
- feat(core,clap): switch panel in the plug-in editor, saved with the project
- perf(core,clap): the plug-in editor rereads the console only on change
- feat(app): a Learn button per swell box; screenshots skip the Welcome
- docs: beta checklist state, new packages in README and Getting started, drafts
- build(release): Linux tar.gz and AppImage, macOS tar.gz and dmg, one SHA256SUMS, flat zip
- docs,fix(app): PRIVACY.md, non-affiliation line, gaps against GrandOrgue and Hauptwerk
- docs: bring the user and developer docs up to date
- feat(core,app): ui.* window commands, coupler/tremulant set_all, screenshot script
- feat(core,mcp): organs.installed; MCP hints from the catalog; CLI/MCP gap audit
- build: cargo xtask ci green, and in GitHub CI
- build: cargo xtask alias, so a fresh clone can run the quality gate
- feat(app),docs: numeric entry for the level sliders; NOTICE clean room; beta checklist
- test(daw),fix(clap): SoundCraft end to end; editor says Loading while silent; ra7 on the mono sum
- test(daw),fix(clap): REAPER end-to-end test; one decode across a rate change
- test(daw): REAPER driver clicks Still Evaluating on the evaluation reminder
- fix(clap,core): no allocation drawing registrations; loader review fixes
- docs: plug-in loader in CHANGELOG, FEATURES and DAW_TESTS
- feat(clap,core): decode sample sets on a loader thread
- docs: light-skin screenshots, gap map, target-app parity
- feat(app,core): play the tonewheel voice from the empty Console
- docs: kanban vendored, beta checklist and notices
- build: vendor the kanban board, drop the craft-biz git dependency
- chore: names users see, unsafe exception, AGENTS.md, current feature docs
- feat(core,app): first start makes sound; one-click starter organs
- fix(clap,core): review findings: no lost host events, one decode, no allocation per key
- test(daw): Registration, Program Change and editor checks in REAPER; docs
- fix(clap): editor fonts, fit to the host frame, accessible sliders; engine tests
- fix(core): draw switch-wired stops with their own switch

## [Unreleased]

- 2026-12-14 The DIY pedalboard gets a build manifest (`hardware/pedalboard/pack.toml`, `build.toml`, `assemblies/*.toml`): six assemblies (frame, keys, pivot, sensing, controller, firmware) with every part's quantity, process and source file, for MakerCraft's `build show`. Status `design`. Checked with MakerCraft: all eleven STL sources, both DXFs and the firmware crate are found, and the printed parts add up to the 184 of the cut list. Data only; no code change.

- 2026-12-14 Edit > Undo Stop Change (Ctrl+Z) and Redo Stop Change (Ctrl+Y, also Ctrl+Shift+Z). The registration history existed (`combo.undo`, `combo.redo`, the piston rail) but the Edit menu showed both as disabled "planned" items. They are enabled only when there is something to undo or redo; while a text field has the keyboard, Ctrl+Z edits the text instead. Specs for four delegated gaps are in `docs/specs/` (MIDI inputs, ODF combinations, tonewheel vibrato, PNG goldens).

- 2026-12-14 The plug-in's control port grows from 14 to 21 commands: `switch.set`, `coupler.set_all`, `tremulant.set_all`, `tonewheel.drawbar`, `tonewheel.rotary` (both move the host-visible parameters), `combo.store` and `organs.installed`; `organ.console` lists the panel switches. Test: drawbars and rotary without a set, then all couplers on, all tremulants off, a panel switch off, and out-of-range indexes refused. `combo.store` has no unit test because it writes to the user's combination folder.

- 2026-12-14 Switch panel in the plug-in editor: the set's switches that are not a stop's drawknob (shared "Introduction" style switches, effects) appear as tablets under the tremulants. They are saved with the project (`active_switches`); projects saved earlier keep the set's default switches. New `Console::panel_switches()` in the core. Test: the knob switch is left out, the shared switch is listed, and turning it off survives a save and reload.

- 2026-12-14 The plug-in editor stops taking the console's lock every frame. `Console::changes()` counts changes of stops, couplers, tremulants, switches and organs (an atomic, bumped in the engine); the editor keeps its view and rebuilds it only when the count moves. Before, it took the lock the audio thread needs for every note ten times a second. It also no longer `try_lock`s the engine every frame for the load error (a collision there was a silent block in `process`); the loader keeps that error. Test: keys do not count as a change, stop/coupler/tremulant changes do. clap-validator 34/0/10; REAPER end to end 10 of 10 (the editor still paints "Loading the organ" and then the stops, with the voice count running).

- 2026-12-14 One expression pedal per swell box. The MIDI page offers a Learn button for every swell box of the loaded organ, named as in the set (Piteå: Récit and Positif). Before, it had two fixed buttons, Swell 1 and Swell 2, although the engine bound any number of boxes. Bindings read in words ("CC 11 on any channel moves swell box Récit Exp."). `scripts/screenshots.py` marks the Welcome as seen unless `--welcome`.

- 2026-12-14 Documentation brought up to date with the code. README, HELP (the Help Center), GETTING_STARTED, CLI_AND_MCP, ARCHITECTURE, DEVELOPMENT and SCREENSHOTS still described the state of 2026-12-03 to 2026-12-07. Now they cover the first start with the tonewheel organ and the starter organs; 111 commands with their open-world and destructive flags; the `ui.*` window commands; `organs.installed`; the plug-in's background loading and 16 parameters; nine crates with `organcraft-clap` as the one with `unsafe`; `cargo xtask ci` as the gate GitHub CI runs; and versionless release file names. Planned Extensions in HELP is rebuilt from FEATURES.md: it listed as planned the sheet music, the organ page, the tonewheel voice, switches, MIDI learn, audio device choice and the installer, all of which exist. A troubleshooting row about multi-rank stops is gone (all ranks play).

- 2026-12-13 Window commands, closing the gaps the CLI/MCP audit found.
  - `ui.state`, `ui.page`, `ui.skin`, `ui.zoom` and `ui.screenshot` work on the open window's control port (`organcraft --control PORT`; `organcraft-mcp run --connect PORT` or `mcp --connect PORT`). The screenshot is egui's own capture of the next frame; it never overwrites a file. A headless session answers that these need the window.
  - `coupler.set_all` and `tremulant.set_all` (with undo), the window's "Couplers off" and "Tremulants off" as commands.
  - `scripts/screenshots.py` takes the README screenshots through these commands, with private settings.
  - Checked live: page, skin, zoom and a 1920 x 1080 screenshot; a second screenshot to the same file is refused. 111 commands.

- 2026-12-13 Quality gate and CLI/MCP audit.
  - `cargo xtask ci` runs in a fresh clone (the `cargo xtask` alias was never committed) and passes all 7 steps. It is now a CI job (`gate`). The wasm step checks the domain crates (`odf`, `dsp`, `ai`, `capture`, `craft-kanban`) chosen by `[package.metadata.craft] wasm`; `organcraft-core` declares itself native, and it had not built for wasm32 since ureq arrived. serde_json 1.0.157 fixes two advisories.
  - New command `organs.installed`: the organs on this machine, from the Library page's scan, now in `organcraft-core::library`.
  - MCP `openWorldHint` and `destructiveHint` come from the catalog and are corrected; see `docs/gaps.md`. 104 commands.

- 2026-12-13 SoundCraft end to end (`scripts/daw-tests/sc_e2e.py`): SoundCraft started with its control channel and a private config folder, OrganCraft on an instrument track, BWV 565's opening as a 208-note clip, Plenum through the plug-in state, live playback, a 30 s bounce checked (9 of 9). The REAPER end-to-end run opens the plug-in's editor and photographs it; while a project's set loads the editor now says "Loading the organ (silent until it is ready)" instead of "Tonewheel voice". The control port's `craft.health` reports the voice count. REAPER check `ra7` settled: the rotary cabinet's angle changes the stereo level between renders; it compares the mono sum now.

- 2026-12-13 REAPER end to end (`scripts/daw-tests/e2e.py` with the ReaScript `reaper_e2e.lua`): REAPER started (the evaluation reminder's "Still Evaluating" is clicked if it shows, as the machine's owner asked), OrganCraft with Pitea on a track, the first 30 s of BWV 565 as a MIDI item, Plenum, live playback until the organ has sounded 8 s, a 30 s render checked (8 of 8). It found a fault, fixed in the plug-in: a host's second activate at another rate during a decode brought back the tonewheel voice and made the decode start over (about 80 s to the first sound; the offline render sat in its dialog all that time). Now one decode at the new rate, silent until ready: Pitea sounds after 31 s and the render takes 2 s. The script no longer leaves a save prompt at quit. Docs: the rotary cabinet (Doppler horn and drum) described in FEATURES; the open REAPER check `ra7` (-1.31 and -1.35 dB against a 1.0 dB limit) and the rotary-angle hypothesis in DAW_TESTS; CLAP known limits and the gap map brought up to date.

- 2026-12-13 Tier 4, second part. Program Change and the Registration parameter no longer allocate on the audio thread: the six built-in registrations are worked out when a set is installed, saved generals and stepper entries are applied borrowed instead of cloned, and `Console::apply_registration` decides its flags in room reserved at install (new `Console::coupler_count`). A test with a counting allocator proves zero allocations over ten Program Changes and five Registration steps. Review fixes to the loader (second agent, read-only): an offline render waits for a decoding set without holding the engine lock (the host's main thread could freeze behind it) and then waits for the engine instead of rendering a silent block into the bounce; a re-activate or a second identical state load no longer restarts a decode already running for the same set and rate; a project request never supersedes a set the user picked in the editor; nothing starts after the instance is destroyed. Known and accepted: if the loading thread cannot be started, the error shows only at the next install attempt; an editor pick still in flight when a project without a set is loaded installs afterwards.

- 2026-12-13 Tier 4, first part: the CLAP plug-in decodes sample sets on its own thread. Before, a project's set (or `ORGANCRAFT_ORGAN`) was decoded in `activate` and a set picked in the editor in the editor's event handler, both on the host's main thread: about 30 s for Piteå, long enough for Windows to call REAPER "not responding". Now `activate`, state load and the editor hand the set to a loader thread; the host's window and the audio thread go on. A project's set is silent until ready; a set picked in the editor replaces the playing one when ready, and the editor shows "Loading ...". The plug-in installs the set on the host's main thread (`request_callback`, `on_main_thread`). It implements `clap.render`: in an offline render `process` waits for the set, so a bounce never starts silent. A newer request cancels an older decode (`LoadProgress::cancel`, new in `organcraft-core`), destroying the instance cancels its decode, and `clap_entry.deinit` joins every loader thread, so no thread runs in the library when the host unloads it (clap-validator crashed with an access violation in three tests until that join was added). The Registration parameter set while the set decodes is drawn when it arrives.

- 2026-12-13 Console with no organ: instead of only "No organ is loaded", it shows the tonewheel bar (tuning, room, drawbars, rotary, percussion) and a clickable 49-key keyboard, so a beta tester without a MIDI keyboard hears something in the first minute. New command `tonewheel.key {note, on}` (no organ needed). Light-skin screenshots in the README (`docs/screenshots/console-light.png`, `first-start-light.png`); the two CLAP editor screenshots now have their ATTRIBUTION rows. New `docs/gaps.md` (Tiers 3 to 6 against what is built) and `docs/target-app-parity.md`.

- 2026-12-13 No git dependency left: the kanban board of the Sample Set page (with the theme tokens and widgets it uses) is vendored from craft-biz-ui into `crates/craft-kanban` (same author, MIT OR Apache-2.0, unchanged except one test that needed the rest of the kit). A fresh clone builds from crates.io and this repository alone.

- 2026-12-13 Tier 3 (Storytold beta readiness), first part. First start makes sound: with no organ to load, the built-in tonewheel voice is switched on (and off again when an organ loads), and the Welcome and an empty Library offer two free starter organs by Lars Palo (CC BY-SA 2.5) with one Install button each: one `.orgue` download from the maker's server into `GrandOrgue\packages` with progress and cancel, then loaded (`organs.starters`, `organs.install_starter`; only the listed sets can be fetched). Tested: the 643 MB Burea choir organ downloads in about 40 s, loads and plays. Switch-wired stops: a stop's knob switch is the switch named like it even when a stopknob-noise stop shares it (the Burea choir organ played one voice per key with all stops drawn; now all of them). Naming: the tonewheel and rotary features are called that in the UI and command descriptions, decisions in `docs/feature-names.md`. `AGENTS.md`: one `## This repository`, rule 9 names `organcraft-clap` as the unsafe exception (its editor, engine and params modules forbid unsafe), rule 10 on names. FEATURES and the beta checklist brought up to date.

- 2026-12-13 `OrganCraft.clap` on the app's engine, with its editor checked in a host. The plug-in
  no longer has its own copy of a sampler: `organcraft-core` splits the engine into a `Console`
  (stops, couplers, switches, tremulants, keys, swell) and a `Renderer` (sound), and the plug-in
  runs both, so couplers work, a stop or coupler drawn under held keys speaks at once, and an
  organ's switches and tremulants behave as in the window. New automatable `Registration`
  parameter (the six built-in registrations), control-port commands `coupler.set` and
  `registration.set`, project state with couplers and tremulants. The editor (Windows, embedded
  win32) shows stop jambs with drawknobs per division, couplers, tremulants, registrations,
  General Cancel, Master, Swell and Tremulant, or the drawbars with no set; Ctrl + mouse wheel
  zooms. macOS and Linux hosts get no editor yet. Fixed on the way, all found by tests: Piteå
  was silent because its stops sound only through their own `Function=And` switch, which drawing
  the stop never turned on (also in the app: a stop now draws with the private switch named like
  it, or its only private switch; stops sharing a knob switch are not covered);
  the editor showed boxes for every letter (egui 0.37 bundles fonts only with `default_fonts`);
  the editor overflowed its frame at 150 % in a DPI-unaware host (REAPER) and lost its right
  side and footer (it now fills the frame the host made); sliders had no accessible names.
  Tests: block-size invariance (random 1 to 300 frame blocks against one block), couplers and
  switches on a synthetic organ, an egui_kittest click test of the editor, a Piteå tutti test
  (931 voices, no lost message, real time with little to spare on one core); REAPER 73 of 73
  with new Registration, Program Change 0 and editor screenshot checks, SoundCraft 45 of 45,
  clap-validator 34/0/10. Record and screenshots in `docs/DAW_TESTS.md`.

## [0.3.0] - 2026-12-07

Impulse-response convolution reverb, progressive Crescendo pedal, ODF `[SwitchNNN]` + round-robin attacks, `OrganCraft.clap` native egui editor window + NSIS bundling, expanded *Gespraech mit Bach* with biography skill and 10 playable Brandenburg/Bach melodies, voice-panel hardening, and DesignCraft Owner's Manual (100 commands, 0 clippy warnings).

- 2026-12-07 CLAP 1.2.2 GUI editor (`egui-baseview`, `rtrb` lock-free messaging, `editor.rs` / `gui.rs`), `organcraft-mcp` UTF-8 BOM stripping on stdin (Windows PowerShell 5.1 stdio compatibility), DesignCraft A5 PDF + EPUB 3 Owner's Manual, and *Gespraech mit Bach* voice-panel heartbeat, focus, and live-region fixes.
- 2026-12-04 *Gespraech mit Bach* repertoire & biography: added bundled `organcraft-bach-life-and-works` skill (Eisenach, Ohrdruf, Lueneburg, Arnstadt/Luebeck, Muehlhausen, Weimar, Coethen, Leipzig, family, Silbermann/Trost organ inspections, Potsdam 1747, Brandenburg Concertos 1-6) and offline Format 1 SMF melody synthesizer (`melody.list`, `melody.play`) with 10 themes (`brandenburg_2`..`5`, `air_bwv1068`, `jesu_joy`, `wachet_auf`, `wtc_c_major`, `bach_motif`, `toccata_565`) wired into `TALK_TOOLS` / `PLAY_EXTRA_TOOLS` and Bach's spoken prompt. Hygiene: added `[lints] workspace = true` to `xtask/Cargo.toml` and replaced hardcoded Goliath `BACH_DEPOT` path with `ORGANCRAFT_BACH_DEPOT` / sibling lookup.
- 2026-12-04 ODF `[SwitchNNN]` logic (`switch.set`), round-robin alternative pipe attacks (`PipeNNNAttackCount`), and `OrganCraft.clap` bundled in `scripts/release.ps1` and `installer/craft-installer.nsi` (auto-installed into `%LOCALAPPDATA%\Programs\Common\CLAP\`).
- 2026-12-04 Partitioned FFT stereo Impulse Response convolution reverb (`organcraft-dsp::convolver` via `rustfft`, `organ.ir_load` / `organ.ir_clear`) and progressive Crescendo pedal (`combo.crescendo` + Console slider).

## [0.2.0] - 2026-12-04

Major audio/DSP fidelity, combinations, DAW CLAP plug-in, B3 tonewheel + Doppler Leslie, Church Reverb, and end-to-end sample-set creation release (94 commands, 174 tests).

- 2026-12-04 Standalone B3 tonewheel + Doppler Leslie (`tonewheel.*`), B3 single-trigger 2nd/3rd harmonic percussion, key-click, and warm tube overdrive; denormal-safe 800 Hz crossover in `DualRotorCabinet` (`clap-validator` 34/34 pass). Console Tuning, Room (reverb presets), and B3 bar; Settings > Audio output device/buffer picker (`audio.devices`, `audio.configure`); Settings > MIDI Rescan + MIDI Learn + per-box expression CC (`midi.learn`, `midi.map_list`, `midi.map_clear`).
- 2026-12-04 Zero-alloc stereo Schroeder-Moorer `ChurchReverb` (`Dry`, `Chapel`, `Parish`, `Cathedral` presets, `organ.reverb`, Console slider) and `capture.slice_take` multi-note take slicer.
- 2026-12-04 Track C sample-set creation pipeline: `organcraft-ai` deterministic release detector + pitch-guided loop finder (`find_release_frame`, `find_loops`, `analyze_pipe`), `organcraft-odf` `.organ` ODF writer (`write_odf_text`), and `organcraft-core` builder (`capture.analyze_pipe` with `smpl`/`cue ` WAV stamping, `capture.build_odf`, `capture.package` `.orgue` packager), end-to-end tested into `load_organ` and `Sampler`.
- 2026-12-04 Track B combinations & CLAP control: per-organ JSON-persisted Generals (`G1..G10`), Divisionals, Stepper, General Cancel, 64-step Undo/Redo (`combo.*`), MIDI hot-plug rescan (`midi.rescan`), Console thumb-piston rail UI, `OrganCraft.clap` MIDI Program Change + opt-in localhost control port (`ORGANCRAFT_CLAP_CONTROL`), and `docs/CLAP_AND_VST3.md`.
- 2026-12-04 Track A audio/ODF fidelity: `i16` stereo PCM (halves RAM vs `f32`), 4-point Catmull-Rom cubic interpolation, zero-alloc audio-thread drop return, multi-rank stops, multi-release by key hold duration (`MaxKeyPressTime`), multi-loop sustain, wooden-shutter swell LPF, live temperament/concert-pitch/transpose (`organ.tuning`), `UnisonOff` couplers, 2048 voices, transparent soft-knee limiter.

- 2026-12-04 Talk to Johann Sebastian in the chat dock: a voice panel above the chat with Mit Johann Sebastian sprechen (greyed out with a hint while SpeechCraft does not answer), Gespräch / Am Spieltisch and Lautsprecher / Kopfhörer switches, a state line read out by screen readers, the live transcript, the elapsed time, hold to talk (F12 or the button, loudspeaker mode only; F9 stays the Score page) and Beenden. All SpeechCraft calls run on worker threads (events polled every 150 ms), so the window never waits. The control port opens on a free 127.0.0.1 port for the conversation if it was closed and closes again at the end (`control::listen_closable`). The mic gate follows the player; finished lines go to the transcript file as provider `voice`, model `gemini-4-live`. A session started or ended over the control port is followed. New window actions Talk to Johann Sebastian, End Voice Conversation, Hold to Talk. Core: `Session::voice`, `voice_mut`, `set_voice`, `live_client`.
- 2026-12-04 Live conversation commands: `voice.status`, `voice.start`, `voice.stop` and `voice.mode` drive SpeechCraft's live session with Johann Sebastian (Gespraech or Am Spieltisch, speaker or headphones); `speech.say` is refused while a conversation runs; `VoiceSession::sync_gate` tells SpeechCraft when the organ sounds, only on a change and without blocking. A 409 from SpeechCraft without an owner now shows the server's own error text. The chat assistant is not given `voice.start`, `voice.stop` or `voice.mode` (`voice.status` stays). `voice.start` takes its state text from the caller (the window) or falls back to the loaded organ and the player.
- 2026-12-03 Key clicker STLs: the generator now snaps vertices to a 0.1 micron grid, welds them and drops degenerate faces before export, then re-reads every written STL and fails on any open, non-manifold or degenerate edge. `crank_disc.stl` (4 sliver triangles) and `module_plate.stl` (an unwelded seam) were closed only by trimesh's tolerant check; MakerCraft's `project-inspect` now reports all 11 parts watertight. The run command needs `--with scipy` (trimesh's body count).
- 2026-12-03 CLAP plug-in tested in REAPER 7.86 (63 checks), SoundCraft 0.21 (45 checks) and clap-validator 0.4.1 (34 passed, 0 failed), all offline renders measured by scripts in `scripts/daw-tests`; record in `docs/DAW_TESTS.md`. Fixed from the tests: a set inside a `.orgue` package never loaded from the saved state or `ORGANCRAFT_ORGAN` (now `source::exists`); the default stops are the Foundations registration plus one unison stop on every otherwise silent keyboard (was the first three stops of the list, silent at C4 on Piteå); sampled sets play at the app's level instead of about 10 dB hotter. Source-level clippy denies on the plug-in crate.
- 2026-12-03 CLAP 1.2.2 instrument plug-in `organcraft-clap` (added by agy): stereo, CLAP and MIDI notes, 15 parameters, state save/load, built-in tonewheel sound or a GrandOrgue set from `ORGANCRAFT_ORGAN`. Fixed: MIDI channels now find manuals and pedal by the organ definition's pedal flag, as the app does (`engine::manual_for_channel`, shared), instead of assuming the pedal is manual 0. Not yet loaded in a DAW or checked with clap-validator.
- 2026-12-03 Sample set ledger and board: a JSON ledger of blocks (a rank over a note range) through Planned, Recorded, Needs retake, Edited, Reviewed and In the ODF, with takes, verdicts and retake reasons and one workflow rule (`organcraft-capture` `ledger`); eight `sampleset.*` commands (create, show, add, remove, take, judge, move, todo: the next visit's capture plans, retakes first); `capture --ledger --block` logs the take; Sample Set page (F11) showing the ledger as the craft-biz-ui kanban board, moves and refusals through the same rule and commands. 64 commands.
- 2026-12-03 Key clicker redesign after review: the beam now spans cheek centre to cheek centre with height screws outboard, the plungers hold a key over centre on a mechanical stop (the v1 dead-centre hold slipped back), cranks home on an index a quarter turn after the top, homing never moves the carriage while a crank may be down, the parser range-checks every position, the Pico runs from the 12 V supply so it can release a key when USB drops, and the drawings show the over-centre states. 11 printed parts (end_motor and end_idler replace beam_end, motor_mount and idler_mount). Still designed, not built.
- 2026-12-03 Key clicker for sampling real organs in `hardware/clicker/`: a beam resting on the key cheeks (felt, a lip outside each cheek, nothing fastened to the console), a belt-driven carriage with two scotch-yoke plungers (naturals and sharps) that hold a key with the driver switched off; parametric generator for three A3 sheets, BOM, key positions and 12 printed parts; RP2040 firmware over USB serial speaking the capture plunger protocol (`P<n>`, `R<n>`, `A`) plus homing and teaching, with a host-tested logic library. Designed, not yet built.

- 2026-12-03 DIY MIDI pedalboard in `hardware/pedalboard/`: parametric generator (`cad/pedalboard.py`) for A3 construction drawings, cut list, DXF templates and 11 printed parts (STL); electronics write-up with DRV5023AJ Hall switches, 74HC165 chain and a Raspberry Pi Pico; Rust (Embassy) USB MIDI firmware that compiles for the RP2040 (channel 4 keys, CC 11 swell with calibration, toe studs on channel 16); Vienna workshops with woodworking machines. Designed and checked in software, not yet built.

- 2026-12-03 Hardware page (`docs/HARDWARE.md`) and a Help section: keyboards from two old synths to dual-manual waterfall organs, 30 and 32 note pedalboards ready-made or built in a maker space, swell pedals, what OrganCraft does with MIDI today and what is planned. Storytold beta request and readiness checklist (`docs/STORYTOLD_BETA_TODO.md`).

- 2026-12-03 First-run welcome: five short steps (welcome, your organs with Load and the free Piteå and Bureå sets, sound check with a test note and the MIDI inputs, the assistant and its voices, a tour of the pages and keys). Shown once; Skip at any step; again from Help > Welcome and Setup. README split into a hub and pages under `docs/` (about, getting started, features by area, CLI and MCP, architecture, other organ apps, so you want to be an organist, glossary).

- 2026-12-03 Organ page (F10): photographs from the sample set (those on its info page first, thumbnails to switch), the `[Organ]` facts (builder, year, place, recording, licence), the stop list by division with pitch and family, and the history from the set's info page as plain paragraphs. New read-only command `organ.info` (56 commands). The chat's context meter no longer draws a round blob over its text. README screenshots (console with pedalboard, score with cursor, organ, music, demo). 108 tests.

## [0.1.0] - 2026-12-03

First release. Windows x64: the window `organcraft.exe`, the CLI and MCP server `organcraft-mcp.exe`, a per-user installer, an MCP bundle (`.mcpb`) and SHA256SUMS.

- 2026-12-03 Release scaffold vendored from the craft template (start scripts, release script, NSIS installer, xtask, NOTICE, ATTRIBUTION). Score fixes from the second-agent review: a score opened by hand is no longer replaced by the piece playing; a failed engraving is not retried every frame; tie continuations no longer count as onsets (BWV 565: 97 of 143 bars line up, trio 3: 84 of 161).
- 2026-12-03 Score and pedalboard. New Score page (F9): a MIDI file read onto right hand, left hand and pedal staves (pedal found like the arranger finds it, notes snapped to the grid, detached playing read as written), engraved by `acorde` 3 from crates.io and drawn with `resvg`, one line at a time. A cursor follows the player and lights the notes sounding; the page scrolls along. Play, Pause, Stop, Speed and Size on the page; Score button on library cards; the piece playing shows by itself. New command `sheet.export` (SVG). The pedal is now drawn as a pedalboard (radiating, wooden naturals, raised sharps at the far end, centred under the manuals) instead of a third keyboard. Window shots for review: `ORGANCRAFT_SHOT_DIR=... cargo test -p organcraft-app shots -- --ignored` (set `WGPU_BACKEND=vulkan` on Goliath). 105 tests.

- 2026-12-03 Voices. Read aloud and `speech.say` go to SpeechCraft first (voice plus delivery style), speech-mcp as fallback; `speech.say` takes a `persona`; `speech.stop` stops both. Johann Sebastian now speaks with a deep male voice (Algenib, bass style; the earlier Gacrux was a female voice). Every persona has a voice Google lists as male except the plain assistant (Kore). New setting `speechcraft_server`.

- 2026-12-02 Music, demos, assistant. MIDI files are read with their tempo map and arranged onto the loaded organ (pedal line found, voices to manuals, octave folding) with six registration presets; a player thread with pause, live tempo and clean stop. MIDI library with import, edit, delete and Mutopia downloads (185 free organ pieces bundled); the grandorgue-mcp Bach collection imported (207 files, licence unknown, personal use). Demo programme of 14 famous pieces. Find Organs catalogue of 29 sample-set entries (maker pages only). Pages Music (F5), Demo (F6), Find Organs (F7), LLM & AI (F8); player bar. Chat sidebar (Ctrl+J) with streaming, catalog tools (read-only run at once, others need Allow once), six voices including Johann Sebastian in Baroque German, prompts menu, read aloud through speech-mcp (Gemini 3.8 Flash TTS). LLM providers Ollama, LM Studio, OpenAI, DeepSeek, OpenRouter, Anthropic, Gemini with tool calling and streaming in each family's own format; keys in Windows Credential Manager. Nine bundled skills as MCP resources and CLI `skills`; CLI `ask`. Catalog 54 commands with a read-only flag; MCP tools carry readOnlyHint, destructiveHint, openWorldHint. 100 tests. Heard: BWV 565 on Piteå Extended; Bach's voice through Gemini.

- 2026-12-02 Window brought up to the craft UI standards. 8-menu bar (File, Edit, View, Registration, Play, Capture, Window, Help) with switch on hover; one action table drives menus, command palette (Ctrl+K), shortcut sheet (F1) and shortcuts. Pages: Console, Library (cards, search), MIDI, Settings (Appearance, Audio, MIDI, Library folders, Agents and MCP, AI and Chat as Planned, Reset), Help Center built from `HELP.md` (7 tabs, rewritten). Licenses & Notices from `docs/THIRD_PARTY.md` (500 crates, `just notices`), About with commit and build date. Painted sun and moon switch, follow-system theme, hairline borders, larger type, status bar bottom/top/off, hideable tab bar. Organs load on a worker thread with progress. Console divisions wrap into rows; long stop names shrink to fit. Fixed: Dark skin retired-knob label was 3.3:1 (now 6.9:1), light slider rails were nearly invisible, selected tab text had low contrast. `--page` start option. 72 tests (19 for the window).

- 2026-12-02 Bigger organs. Organ packages (`.orgue`) with several organs each, `package.organs` command (catalog 26), packages in the app library. WavPack samples via `wavicle`. New-style definitions: rank-based stops, decibel gains, per-pipe tuning, organ-wide level, separate release files. Decoding on all cores (Piteå basic 25 s to 2.2 s). Piteå Extended plays: 61 stops, 3254 pipes. Changed: per-pipe `PitchTuning` and the organ's `AmplitudeLevel` are now applied to old-style sets too; the load report's megabytes now mean memory used, not file size. 57 tests.

- 2026-12-02 Recorder (any audio input to 32-bit float WAV) with `capture.inputs`, `capture.record_start`, `capture.record_status`, `capture.record_stop`; catalog is now 25 commands. `organcraft-mcp capture`: the human tier of a capture session, prompting each key while recording and writing a timing file. First app tests (headless `egui_kittest`); drawknobs and both sliders now have accessible names. 53 tests.

- 2026-12-02 Live plane: `organcraft --control PORT` opens a control port on 127.0.0.1; `organcraft-mcp mcp --connect PORT` and `run --connect PORT` drive the open window. The window's own buttons and keys now go through the same command catalog. App `--smoke`. `justfile` with `just ci`. Source-level clippy denies in every crate. Measured sizes and start times in the README. 48 tests. From the 2026-12-02 assessment, still open: parity goldens, installer.

- 2026-12-02 Command catalog per the craft command bus standard: 21 dotted commands with JSON parameters. CLI `commands`, `describe`, `run --cmd id={json}`; MCP stdio server with one tool per command and an in-process engine (passes the fleet stdio probe). Capture: actuator tiers (human, plunger hat, robot arm), capture plan, plunger hat line protocol. `Cargo.lock` is now committed. 45 tests. Not built: live attach to the app window, microphone recording, hat firmware, robot transport.

- 2026-12-02 App icon (`assets/icon.svg`, rendered to `assets/icon.png`, used as the window icon). Workspace is rustfmt and clippy clean. 37 tests.

- 2026-12-02 Console window redesign: drawknobs, real keyboards and pedalboard with lit keys, organ library panel, three skins (Baroque Console default), settings remembered.

- 2026-12-02 Swell enclosure per windchest (slider, MIDI controller 11 or 7), couplers, synthesised tremulant. 37 tests.

- 2026-12-02 It plays: pipe reader (divided stops, REF borrowing), sampled voice engine with recorded releases, audio output, all MIDI inputs with a zero-config channel plan, CLI load and play, app with stops, keys and meters. 35 tests. Enclosures, tremulants and couplers are not applied yet.

- 2026-12-02 Day-one scaffold seeded from the planning doc: seven crates, 25 tests. WAV smpl/cue reader and writer, temperaments from definitions, ODF console reader, windchest/tonewheel/rotary models, capture calibration, RMS slicing and pitch estimate, CLI (inspect, odf, temperament, presets), egui window that draws a real organ console. No sound yet.
