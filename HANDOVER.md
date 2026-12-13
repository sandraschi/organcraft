# Handover - organcraft

- **Date:** 2026-12-13
- **Branch:** `main` (synced with origin; CI green up to `0bfd288`)
- **Last completed work:** `22495d2` (2026-12-13) - `test(daw),fix(clap): REAPER end-to-end test; one decode across a rate change` (docs after it)
- **Agent:** Claude (Claude Opus 5.5), Claude app session driving Goliath through the device bridge.

## Later on 2026-12-13 (Tiers 3 and 4 started)

- `35f345c`, `9395329` Tier 3: with no organ, the Console plays the tonewheel voice (bar and a
  clickable 49-key keyboard, `tonewheel.key`); light-skin screenshots; `docs/gaps.md` (tiers
  against what is built) and `docs/target-app-parity.md`.
- `a2afcfd`, `0bfd288` Tier 4: the plug-in decodes sets on its own thread (`loader.rs`),
  installs them on the main thread, implements `clap.render` (offline renders wait), cancels
  superseded decodes and joins loader threads in `clap_entry.deinit` (clap-validator crashed
  without it). Program Change and the Registration parameter allocate nothing on the audio
  thread (counting-allocator test). Second-agent review findings fixed.
- `e59903d` the REAPER driver clicks "Still Evaluating" on REAPER's evaluation reminder (asked
  for by Sandra; names checked with a read-only probe, the click not yet exercised).
- `22495d2` REAPER end to end (`e2e.py`, `reaper_e2e.lua`): BWV 565 on Pitea with Plenum,
  played live and rendered, 8 of 8. Found and fixed: a second activate at another rate made the
  decode start over and the tonewheel voice play meanwhile.

Results: clap-validator 34/0/10, SoundCraft 45 of 45, REAPER end to end 8 of 8, REAPER suite
72 of 73 (`ra7`, see below), workspace tests and clippy clean.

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

- `ra7` in the REAPER suite: a reopened tonewheel project renders 1.3 dB quieter than the
  original (limit 1.0 dB; 0.7 to 0.9 earlier the same day). Likely the rotary cabinet's angle
  (its level modulation); not proven. Plan in `docs/DAW_TESTS.md`.
- A live session is silent while a project's set decodes (Pitea about 30 s); the e2e script
  should open the editor meanwhile so "Loading ..." is visible.
- The REAPER evaluation-reminder click has not run in a test yet (the reminder did not show).
- Next agreed with Sandra: make the REAPER runs reliable, then a SoundCraft end-to-end test.
- Tier 4 rest: editor snapshot instead of the lock, tutti headroom, switch panel, Bitwig,
  editor on macOS and Linux. Tier 3 rest: craft-libs and i18n, release 0.4.0.
- Stops sharing one knob switch, and two private switches with neither named like the stop,
  keep the old rule.

## Previous handover (2026-12-08, AGY)

- **Last completed work then:** `cc594af` (2026-12-07) - `release: bump version to 0.3.0, fix MCP stdin BOM, update changelog and notices`
- **Prior recent commits:**
  - `85a5a04` - native egui-baseview CLAP GUI editor
  - `e8857ea` - shared engine helpers for CLAP editor
  - `b7a0ef9` - DesignCraft A5 PDF + EPUB 3 Owner's Manual and vendored builder
- **Status:** AGY 5-day hiatus handover; ready for Claude Max / Grok Build pickup.
