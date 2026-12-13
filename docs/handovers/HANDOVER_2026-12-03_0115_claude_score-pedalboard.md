---
created: 2026-12-03T01:15+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunmqR6Bwdcf6BfsPP8i)
status: done, CI pending, second-agent review running
tags: [organcraft, sheet-music, acorde, resvg, cursor, pedalboard, egui]
pinned_head: 6da53a2
pinned_dirty: false
---

# Handover: Score page and pedalboard (2026-12-03, 00:45 to 01:15)

Sandra asked: update docs, commit and push all, proceed with sheet music, and render the pedal as
a pedalboard, not as another manual.

## Crate search first

crates.io has no egui notation widget. Found and evaluated: `acorde` 3.0.0 (MIT/Apache, MIDI
import with voices, layout, SVG renderer with note bounds), `cecilia-engrave` 0.51 (display
list, but one track per staff system, Guitar Pro model), `verovioxide` (C++ Verovio bindings,
heavy), `staff`, `musicxml`. Chose acorde: multi-staff parts, braces, auto beams, metadata with
per-note boxes. Scratch evaluation in `d:\dev\repos\temp\sheet_eval` (not in the repo).

## What exists now

- core `sheet.rs`: `Sheet::from_midi` (staves, grid, legato fill, bars), `to_midi`, `engrave`
  (own line breaks from `notation_density_units`, box-to-onset matching), `Engraving::cursor`.
  3 tests (trio on three staves with written values, lone voice split at middle C, engrave plus
  cursor monotonic plus round trip).
- bus: `sheet.export` (55 commands); `Session::now_playing()` with a start counter.
- app `score.rs`: Score page F9, resvg tiles per line, amber cursor and note highlight (4.0:1 on
  cream), Follow the music, Play/Pause/Stop/Speed/Size; Score button on library cards.
- app `console.rs`: `pedalboard()` with `PedalGeometry` (radiating 7 %, naturals 40 % of the
  pitch, sharps in the gaps at the far end), centred under the widest manual; 1 test.
- tests.rs: ignored `shots` test renders the console to PNG (`ORGANCRAFT_SHOT_DIR`,
  `WGPU_BACKEND=vulkan`; DX12 gives Device Lost on Goliath).

## Verified

- 105 tests, clippy -D warnings clean, MCP probe 55 tools.
- Live: Piteå Extended, BWV 565 played via control port 14199, Score page followed it with the
  cursor in bar 6 at 0:21 (screenshot checked). Pedalboard checked in Baroque and Light skins.
- `sheet.export`: BWV 565 143 bars, 96 matched; trio3a 161 bars, 71 matched (before the legato
  threshold was raised to a third).

## Open

- Notation from MIDI: ornaments as 32nds, some odd spellings; MusicXML/LilyPond sources would
  give real scores (Mutopia has .ly).
- Bars whose drawn onsets do not match fall back to an even spread; better matching by pitch is
  possible (NoteSemanticMetadata carries pitches).
- Score opened from "now playing" has no library id, so its Play button is disabled.
- Second-agent review was started; its findings are not in this handover.
- Queued: organ page (task 15).
