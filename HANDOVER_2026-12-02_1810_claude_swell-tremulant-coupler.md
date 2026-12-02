---
created: 2026-12-02 18:10
agent: claude
status: open
tags: [organcraft, engine, enclosure, tremulant, coupler]
pinned_head: see git log (commit "Enclosure, tremulant, coupler")
pinned_dirty: false
---
# Swell, tremulant, coupler

Continues `HANDOVER_2026-12-02_1750_claude_it-plays.md`; its "Not verified" list still stands.

## Done (measured on Goliath, Burea Gravkapell)

- Reader: windchest groups (which enclosure and tremulant act on which pipes), enclosure
  minimum level, tremulant Period and AmpModDepth, couplers with destination and key shift.
- Sampler: per-windchest gain (smoothed) and a synthesised tremulant, 16 groups.
- Engine: coupler key counting (a key sounds while any source holds it), enclosure by slider
  or MIDI controller 11 or 7, tremulant on and off. App has the controls; CLI `play` has
  `--couplers`, `--tremulants`, `--enclosure`, `--test-pedal`.
- `cargo test --workspace`: 37 passing (was 35).
- Coupler: pedal note 40 sounds 1 voice with Man/Ped off and 5 with it on.
- Enclosure: manual note 50 peaks at 0.149 open and 0.030 closed, ratio 0.20, the
  definition's AmpMinimumLevel of 20.
- Tremulant: covered by a unit test (level swings 0.4 to 0.5 at depth 0.2). On the real organ
  the CLI numbers are not conclusive because the Voix Celeste already beats; needs ears.

## Next

1. MCP stdio server over a live engine session.
2. Stops, couplers and tremulants by MIDI; MIDI learn; hot-plug; audio device and buffer choice.
3. App onto the shared craft shell; organ library; `start.ps1`.
4. Tremulant: pitch modulation, StartRate and StopRate, recorded tremulant samples where a set
   has them. Enclosure: add the tone change, not only level.
5. A second, larger organ and a new-style definition with `Rank` sections.
