# Handover 2026-12-02 20:20 (claude): live plane, assessment fixes

Input: `reports/assess-2026-12-02.md` (Muse Spark, 73/100 at 6e0eeb3).

## Done

- Live plane. `organcraft-core/src/control.rs`: `listen(port, wake)` (127.0.0.1, thread per
  client, requests handed to the session owner over a channel) and `ControlClient`.
  App: `--control PORT`, drains the queue each frame, status line shows the open port.
  CLI: `mcp --connect PORT`, `run --connect PORT`. Port 14134 added to mcd `WEBAPP_PORTS.md`
  (that file had someone else's uncommitted changes; mcd was not committed by me).
- App owns a `Session`; stops, couplers, tremulants, enclosures, keys, panic and loading go
  through `Session::execute`. Exception: the volume slider.
- `key.play` over the control port is held by the frame loop, not by sleeping.
- App argument parsing rewritten: `[organ] [--all-stops] [--control PORT] [--smoke]`; unknown
  options exit 2 (before, any non-dashed argument was taken as the organ path).
- Assessment: R1 deny mirror in all seven crates, R2 `justfile` with `just ci`, R9 version owner
  in AGENTS.md and `docs/DEVELOPMENT.md`, R12 measured table, `--smoke` (half of R7), `reports/`
  ignored, README test count and matrix row fixed.

## Verified

- 48 tests, clippy `-D warnings`, fmt, `just ci` exit 0 (includes smoke and the stdio probe).
- Live run on Goliath: app started with `--control 14134` (Burea auto-loaded), then
  `organcraft-mcp mcp --connect 14134` over real stdio: all stops off, stop 0 on, `key_play`
  reported 1 voice and peak 0.026, `organ_console` showed exactly that one stop on, bad index
  returned isError. `run --connect` with no app: exit 1 with the start hint.

## Not verified

- Nobody looked at the window during the live run. That the drawknob moved and the key lit is
  inferred from the app reading the same session state it draws from, not seen.
- Clicking in the window after the refactor was not exercised by hand or by test (app has 0 tests).
- `--control` with the port already taken (should show the red status line).

## Open from the assessment

- R7 parity goldens (`egui_kittest`, docs/parity). `--smoke` opens no window.
- R8 installer and a first versioned release.
- Craft floor: start scripts, eight menus, help centre, chat, skills.

## Next

1. `egui_kittest` goldens of the console (also gives the app its first tests).
2. Recorder (cpal input) so `capture.plan` runs with the human tier.
3. Installer and v0.1.0.
