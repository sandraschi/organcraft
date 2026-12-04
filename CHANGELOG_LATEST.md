## OrganCraft 0.2.0 (2026-12-04)

Major audio engine, console ergonomics, CLAP DAW plug-in, B3 tonewheel + Doppler Leslie, Church
Reverb, and end-to-end sample-set creation release. 94 commands, 174 tests, 0 clippy warnings.

**Highlights**

- **Audio & ODF fidelity**: `i16` stereo PCM (halves RAM usage, ~2.3 GB on Pitea Extended),
  4-point Catmull-Rom cubic interpolation, zero-alloc audio-thread drop return, multi-rank stops,
  multi-release by key hold duration (`MaxKeyPressTime`), multi-loop sustain, wooden-shutter
  swell low-pass darkening, `UnisonOff` couplers, 2048 voices, transparent soft-knee limiter.
- **Live tuning & acoustics**: Live temperament switching (Equal, Werckmeister III, Vallotti,
  Meantone, Pythagorean, Just), concert pitch (`A=415/440/465 Hz`), transpose (`organ.tuning`),
  and built-in zero-alloc stereo `ChurchReverb` (`Dry`, `Chapel`, `Parish`, `Cathedral`).
- **Combinations & console ergonomics**: Thumb-piston rail (`Set`, `GC`, `G1..G10`, `Prev`/`Next`/
  `+Cue`, `Undo`/`Redo`) persisted per organ, audio device & buffer-size selector, MIDI hot-plug
  rescan, and MIDI Learn with per-box expression CC.
- **B3 Tonewheel + Doppler Leslie**: Authentic 12-gear-ratio 91-wheel generator, 9 drawbars,
  single-trigger 2nd/3rd harmonic percussion, key-click, warm tube overdrive, and 800 Hz 2-way
  crossover stereo Doppler rotating speaker cabinet (in both standalone app and `OrganCraft.clap`).
- **CLAP 1.2.2 DAW plug-in (`OrganCraft.clap`)**: Verified in `clap-validator` (34/34),
  SoundCraft 0.21 (45/45), and REAPER 7.86 (63/63); MIDI Program Change combinations/presets,
  opt-in localhost control port (`ORGANCRAFT_CLAP_CONTROL`), and full CLAP vs VST3 guide.
- **Sample-set creation pipeline**: `capture.slice_take`, `capture.analyze_pipe` (pitch
  correction, release cue, click-free sustain loops, `smpl`/`cue ` stamping), `capture.build_odf`,
  and `capture.package` (`.orgue` archive with `organindex.ini`).
