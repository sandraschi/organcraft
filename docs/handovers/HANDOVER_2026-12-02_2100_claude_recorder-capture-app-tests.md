# Handover 2026-12-02 21:00 (claude): recorder, human capture session, app tests

## Done

- `organcraft-core/src/recorder.rs`: cpal input to 32-bit float WAV through a lock-free ring and
  a writer thread (`hound`). Reports frames, peak, dropped samples. F32, I16, I32, U16 inputs.
- Catalog now 25 commands: `capture.inputs`, `capture.record_start` (refuses to overwrite, one
  take at a time), `capture.record_status`, `capture.record_stop` (warns on silence, clipping,
  drops).
- CLI `capture --out take.wav --first N --last N [--hold-ms --tail-ms --takes --lead-in-ms
  --device --tier]`: human tier. Writes `take.steps.json`. Other tiers exit 2.
- App: first tests (4, headless `egui_kittest`). Found and fixed: drawknobs and both sliders had
  no accessible name.
- Docs: README matrix, HELP, `docs/CAPTURE.md` rewritten, `docs/DEVELOPMENT.md`, CHANGELOG;
  mcd `projects/organcraft/STATUS.md` (new) and a pointer in the PRD.

## Verified

- 53 tests, clippy `-D warnings`, fmt, `just ci`.
- On Goliath: `capture.inputs` listed two inputs; `capture` with two keys recorded 3.07 s
  (147343 frames, 48 kHz stereo, peak 0.0056, 0 dropped) from the webcam microphone, wrote the
  steps file, refused to overwrite (exit 1), `--tier robot-arm` exit 2. The test recording was
  deleted.

## Not verified

- A real organ, a real audio interface, more than two channels, long takes (hours), I16/I32/U16
  input paths (only F32 was exercised on this machine).
- Recorder commands over the live control port.
- The window by eye after the accessibility changes.

## Next

1. Cut a take into per-pipe files from the steps file (onset search near each prompt, pitch
   check with `estimate_f0_autocorr`), then loop search and release marking.
2. Capture prompts in the app window.
3. Installer and v0.1.0; PNG goldens.
