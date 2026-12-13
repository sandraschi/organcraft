---
created: 2026-12-03T01:50+01:00
agent: claude (Opus 5.5, Claude Code session 018dTunmqR6Bwdcf6BfsPP8i)
status: done, CI pending, second-agent review running
tags: [organcraft, organ-page, organ-info, screenshots, readme]
pinned_head: 4ef5598
pinned_dirty: false
---

# Handover: Organ page and README screenshots (2026-12-03, 01:33 to 01:50)

Sandra: "proceed. also screenshots for the readme". Proceed meant the queued organ page (photo,
stop table, history).

## What exists now

- core `organ_info.rs`: `read(spec)` gives `[Organ]` facts (ChurchName, ChurchAddress,
  OrganBuilder, OrganBuildDate, RecordingDetails, OrganComments), the info page (InfoFilename,
  else an `*info*` HTML) as paragraphs, and pictures; `picture(spec, name)` gives bytes. 2 tests.
- `OrganSource::definition_text`, `files_with(extensions)`; `Package` keeps its file list.
- bus `organ.info` (read-only, 56 commands): info plus the stop list (division, family, feet,
  drawn) when that organ is loaded.
- app `organ_page.rs`: Organ page F10, pictures decoded with `image` 0.25 (jpeg, png) on a worker,
  scaled to 1600 px; thumbnails; facts grid; stops by division; history. `feet()` test.
- chat_dock: context meter drawn by hand (egui ProgressBar drew a blob over "0k of 16k").
- README Screenshots section: docs/screenshots/console.png (Burea, BWV 565 playing, pedalboard),
  score.png (Pitea, cursor at 0:42), organ.jpg (Pitea photo, CC BY-SA 2.5 credited, screenshot
  under the same licence), music.png, demo.png. Taken with `d:\dev\repos\temp\op_appshot.ps1`
  (sets ui.json zoom, launches with --page and --control 14199, plays via the control port,
  PrintWindow, restores ui.json).

## Verified

- 108 tests, clippy clean, MCP probe 56 tools. Organ page seen on Pitea Extended: photo, 7
  pictures, facts, 61 stops, 12 history paragraphs.

## Open

- Mutations without a pitch in the name (Nazard, Tierce, Quinte) show no feet; could be inferred.
- Pedal key labels on the pedalboard sit slightly off the key at the bench end.
- Release 0.1.0 does not contain the organ page; next release would.
- Second-agent review of this block started; findings not in this handover.
