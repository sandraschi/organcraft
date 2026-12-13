---
created: 2026-12-04T01:37+01:00
agent: antigravity
status: done
tags: [organcraft, dsp, odf, combinations, clap, capture, reverb, docs]
pinned_head: 6065d84
pinned_dirty: false
---

# Handover: Tracks A, B, C, CLAP control, and Church Reverb (2026-12-04)

## What landed

1. **Track A (Audio/DSP & ODF Fidelity, `7a4283a`)**:
   - `organcraft-odf`: multi-rank stops (`RankSlice`, `resolve_pipes_for_note`) and multi-release (`ReleaseDef` with `MaxKeyPressTime`).
   - `organcraft-dsp`: `i16` stereo `SampleBuf` (halves RAM vs `f32`), 4-point Catmull-Rom cubic interpolation, multi-loop, multi-release by key hold duration, wooden-shutter swell LPF, live temperament/pitch/transpose, tremulant pitch modulation, transparent `soft_limit`, zero-alloc audio-thread drop return (`process_retiring`).
   - `organcraft-core`: 2048 voices, 8192-slot command + trash-return rings, `UnisonOff` couplers, `organ.tuning` command.
2. **Track B (Combinations, Stepper, Undo/Redo, MIDI Rescan, `c3c6343`)**:
   - `organcraft-core/src/combinations.rs`: per-organ JSON-persisted Generals (`G1..G10`), Divisionals, Stepper, General Cancel, 64-step UndoStack.
   - 9 bus commands: `combo.list`, `combo.store`, `combo.recall`, `combo.stepper_next`, `combo.stepper_prev`, `combo.general_cancel`, `combo.undo`, `combo.redo`, `midi.rescan`.
3. **CLAP Control, Console Pistons, CLAP vs VST3 Docs (`58e01de`)**:
   - `OrganCraft.clap` rebuilt in release and installed to `%LOCALAPPDATA%\Programs\Common\CLAP\OrganCraft.clap`; verified in `clap-validator` (34/34) and SoundCraft 0.21 (45/45).
   - Added MIDI Program Change (`0` = GC, `1..64` = Generals / `1..6` fallback presets, `126`/`127` = Stepper Prev/Next) and opt-in localhost control port (`ORGANCRAFT_CLAP_CONTROL=14135`).
   - Added console thumb-piston rail (`Set`, `GC`, `G1..G10`, `Prev`/`Next`/`+Cue`, `Undo`/`Redo`).
   - Added `docs/CLAP_AND_VST3.md` and updated `HELP.md` and `README.md`.
4. **Track C (Sample-Set Creation Pipeline, `6065d84`)**:
   - `organcraft-ai`: `find_release_frame`, `find_loops`, `analyze_pipe`.
   - `organcraft-odf/src/writer.rs`: `write_odf_text` (round-trip tested).
   - `organcraft-core/src/builder.rs`: `analyze_pipe_wav` (optional `smpl`/`cue ` stamping), `write_odf_file`, `package_orgue`, plus `capture.analyze_pipe`, `capture.build_odf`, `capture.package`. End-to-end tested into `load_organ` and `Sampler`.
5. **Next Tier (Church Reverb + Take Slicer + Docs/MCD Sync)**:
   - `organcraft-dsp/src/reverb.rs`: zero-alloc stereo Schroeder-Moorer `ChurchReverb` (`Dry`, `Chapel`, `Parish`, `Cathedral` presets) wired into `Engine`, `organ.reverb` command, and console `Church reverb` slider.
   - `capture.slice_take`: slices multi-note take WAVs into per-pipe WAVs with optional marker stamping.
   - Updated `HELP.md`, `docs/CAPTURE.md`, `docs/FEATURES.md`, and `mcp-central-docs/projects/organcraft/STATUS.md`.

## Verified

- `cargo test --workspace`: 172 passed, 0 failed, 1 ignored.
- `cargo clippy --workspace --all-targets -- -D warnings`: 0 warnings, 0 errors.

## Open / Next

- Audio device picker, buffer size / WASAPI Exclusive or ASIO low-latency output.
- MIDI learn + per-box expression CC + MIDI Out console LED feedback.
- Embedded `CLAP_EXT_GUI` window (or `clap-wrapper` VST3 build if Cubase/Ableton needed).
- Refactor >800-line modules (`llm.rs`, `bus.rs`, `engine.rs`, `main.rs`) into submodules.
