# Handover 2026-12-02 21:25 (claude): organ packages, WavPack, rank-based stops

Ask: "get a more impressive organ". A 1 GB package was already on Goliath
(`GrandOrgue\packages\PiteaMHS20250727.orgue`, Lars Palo, CC BY-SA 2.5). Nothing was downloaded.

## Done

- `organcraft-core/src/source.rs`: `.orgue` packages (zip), `package.orgue::Organ.organ` specs,
  `package_organs`, WavPack to WAV with the stored RIFF header and trailer put back.
- `engine.rs`: `decode_sample` (WAV or WavPack), 32-bit integer WAV, two-phase load (read
  sequentially, decode on all cores), separate release files appended to the sustain file.
- `organcraft-odf`: rank-based stops (first rank), `Gain` in dB at organ, stop, rank and pipe,
  `PitchTuning` and `PitchCorrection` at section and pipe level, organ `AmplitudeLevel`.
- Catalog 26 (`package.organs`). App library lists packages; last organ may be a package member.
- `%LOCALAPPDATA%\organcraft\ui.json` on Goliath now opens Pitea Extended.

## Verified (Goliath, release build)

- Pitea basic: 35 stops, 1903 pipes, 0 problems, 2.2 s (25 s before parallel decoding).
- Pitea Extended: 61 stops, 3254 pipes, 0 problems, 4.9 GB, 8.4 s by CLI, 4.9 s in the app.
  Test note with all stops: 15 voices, peak 0.22, 0 voices after release.
- Burea still loads (295 pipes) and sounds.
- App screenshot: library shows six organs, Extended console draws (Recit, Positif, Grand Orgue,
  Pedale).
- 57 tests, clippy `-D warnings`, fmt, `just ci`.

## Behaviour changes to know

- Old-style sets now get per-pipe `PitchTuning` and the organ-wide `AmplitudeLevel`. Burea and
  Pitea basic may sound slightly different from earlier today. Not compared by ear.
- `sample_megabytes` in the load report is now decoded memory, not file size.

## Not verified, not built

- Sound by ear, on any of this. Whether dB gains and levels match GrandOrgue (no A/B yet).
- Multi-rank stops (4 extra ranks in Extended are silent), switches, release choice by key
  press time, alternative attacks, tremulant samples.
- Packages with deflate-compressed entries (Pitea is stored), WavPack beyond stereo, hybrid.
- `PiteaMHS_MultipleReleases.organ` and the Positiv organ were listed, not loaded.
- The app window appears only after the last organ has loaded (several seconds for Extended).

## Next

1. Multi-rank stops (mixtures) so every rank sounds.
2. Load on a worker thread with progress in the window.
3. A/B against GrandOrgue for level and tuning.
