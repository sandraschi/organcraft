# Changelog

## [Unreleased]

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
