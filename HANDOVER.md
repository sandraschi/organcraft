# Handover - organcraft

- **Date:** 2026-12-13
- **Branch:** `main` (clean, synced with origin, CI green)
- **Last completed work:** `445073c` (2026-12-13) - `fix(clap,core): review findings: no lost host events, one decode, no allocation per key`
- **Agent:** Claude (Claude Opus 5.5), Claude app session driving Goliath through the device bridge.

## What happened since the 2026-12-08 handover

`OrganCraft.clap` now runs the app's own engine and has an editor that was tested in a host.

- `c7d23b3` core: a stop wired through `Function=And` switches draws with its private knob
  switch (Pitea was silent on the new engine).
- `ead6825` clap: editor fonts (egui `default_fonts`), the editor fills the host's frame
  (REAPER at 150 % cut off its right side and footer), labelled sliders, engine tests.
- `0151be8` REAPER tests for the Registration parameter, Program Change 0 and the editor
  (opened and photographed), docs and screenshots in `docs/images`.
- `445073c` fixes from a second-agent review: host events of a busy block are kept, not lost;
  a project's set is decoded once on `activate`; a project without a set unloads the organ;
  Open organ decodes off the engine lock; key presses allocate nothing; Registration applies
  only on change and goes back to Manual on hand changes.

Results with the final build: REAPER 73 of 73, SoundCraft 45 of 45, clap-validator 34 passed
0 failed 10 skipped, `cargo test -p organcraft-clap` 14 of 14, workspace clippy clean.
Record: `docs/DAW_TESTS.md`. Plug-in docs: `docs/CLAP_AND_VST3.md`.

## Open

See "Known limits" in `docs/CLAP_AND_VST3.md`:

- Loading a big set on `activate` or from a project blocks the host's main thread (Pitea about
  30 s; Windows once closed REAPER as not responding). Load on a worker thread like the app.
- Full tutti on Pitea (931 voices) renders 5 s in 4.1 s on one core: little headroom.
- Program Change and the Registration parameter still allocate on the audio thread; the editor
  reads the console every frame under the short lock notes take.
- Stops sharing one knob switch are not drawn by the knob-switch rule; the editor has no panel
  for an organ's other switches.
- No editor on macOS and Linux; Bitwig untested; the editor was clicked only headless
  (egui_kittest), not with a mouse in a host.

## Previous handover (2026-12-08, AGY)

- **Last completed work then:** `cc594af` (2026-12-07) - `release: bump version to 0.3.0, fix MCP stdin BOM, update changelog and notices`
- **Prior recent commits:**
  - `85a5a04` - native egui-baseview CLAP GUI editor
  - `e8857ea` - shared engine helpers for CLAP editor
  - `b7a0ef9` - DesignCraft A5 PDF + EPUB 3 Owner's Manual and vendored builder
- **Status:** AGY 5-day hiatus handover; ready for Claude Max / Grok Build pickup.
