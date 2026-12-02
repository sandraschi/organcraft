---
created: 2026-12-02 17:30
agent: claude
status: open
tags: [organcraft, scaffold, phase0]
pinned_head: initial commit
pinned_dirty: false
---
# Day-one scaffold

Sandra approved the name and said go on 2026-12-02 17:07. She also corrected my first reading of
her planning doc: its code snippets are the scaffold seed (crate layout, public types, first
tests), not throwaway examples. This repo is seeded from them.

## Done (verified)

- Workspace with seven crates: `-odf`, `-dsp`, `-capture`, `-ai` (the doc's four modules),
  `-core` (bus), `-mcp` (CLI), `-app` (egui).
- `cargo test --workspace`: 25 tests pass (odf 12, dsp 4, capture 2, ai 3, core 4).
- CLI run against the real Burea Gravkapell set: `odf` lists its 2 divisions, 11 stops, 295
  pipes; `inspect` shows fmt/smpl/cue/data with one loop and one cue point.
- The egui window opens the Burea `.organ` and draws its console (checked by screenshot).

## Changed relative to the doc's snippets, and why

- WAV reader walks chunks instead of byte-searching; writer patches the RIFF size, derives the
  sample period from the rate and encodes the pitch fraction as a fraction of a semitone.
- Temperaments are computed from fifths and ratios; the typed tables had wrong entries.
- Tonewheel: wheel 0 is one octave below the lowest key, with fold-back at both ends.
- Robot actuator returns `not_implemented` instead of printing and returning Ok.
- Pitch estimate is lag-bounded and returns None for silence.
- Hollabrunn preset uses the published disposition (32 of the stated 33 stops; unverified).
- Dependency pins follow the sibling crafts (egui 0.37 uses `App::ui` and `egui::Panel`).

## Next

1. `organcraft-odf`: read pipes (`PipeNNN` keys inside `Stop` sections in this old-style ODF),
   couplers, windchest groups, per-pipe gain and pitch correction. See
   `mcp-central-docs/projects/organcraft/research/PHASE0_FINDINGS.md`.
2. Sampled voice engine in `organcraft-dsp` plus audio out (cpal) and MIDI in (midir):
   attack and loop up to the loop end, release from the cue point on key-up.
3. Move `organcraft-app` onto the shared craft shell (`craft-biz`, `craft-biz-ui`) for skins,
   menu bar, Help Center, chat dock and Settings, as DevCraft does.
4. MCP stdio server in `organcraft-mcp`.
5. Not run: the fleet kernel stamp (`New-RustArtcraftRepo.ps1`), installer, `start.ps1`.
