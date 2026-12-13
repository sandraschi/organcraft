---
created: 2026-12-02 18:25
agent: claude
status: open
tags: [organcraft, app, skins, console]
pinned_head: see git log (commit 'Console window')
pinned_dirty: false
---
# Console window redesign

Sandra 18:13: 'make it beautiful, lets surpass hauptwerk'. Continues the 18:10 handover.

## Done (checked by screenshot on Goliath)

- crates/organcraft-app/src/main.rs rewritten: drawknobs (pushed and drawn states), keyboards and pedalboard with keys lit from Engine::keys_down (mouse, MIDI, couplers), aids column, title band, level meter, MIDI activity lights.
- Library panel: scans the GrandOrgue and OrganCraft organ folders, click to load; found Burea Original and Burea Extended (16 stops, not yet loaded or played by me).
- Skins Baroque Console, Dark, Light; Georgia from the system when present; ui.json in LOCALAPPDATA keeps skin, volume, last organ.
- UI actions are collected per frame and applied after drawing; the engine is only read through a per-frame snapshot.
- Tests unchanged at 37 (the app crate has none yet).

## Not checked

- Dark and Light skins were not looked at (contrast rule in Light needs a screenshot).
- Loading blocks the window for a few seconds; no progress display.

## Next

1. Photographic console from the set's own images (Image, Disp and Position keys are in the definition).
2. Move skins, menu bar, Help, chat and Settings onto the shared craft shell (craft-biz-ui); egui_kittest snapshot tests for the console.
3. Load on a worker thread with progress; start.ps1.
4. MCP stdio server; stops by MIDI and MIDI learn.
