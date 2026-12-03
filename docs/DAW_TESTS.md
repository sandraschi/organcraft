# OrganCraft.clap in DAWs: test record

Run on 2026-12-03 on Goliath (Windows 11, x64) with the release build of `organcraft-clap`,
installed as `%LOCALAPPDATA%\Programs\Common\CLAP\OrganCraft.clap`. Every test renders audio
without a person at the keyboard and measures the file; nothing was judged by ear. The scripts
are in [`scripts/daw-tests`](../scripts/daw-tests).

| Host | Version | How it was driven | Result |
|---|---|---|---|
| clap-validator | 0.4.1 (built from free-audio/clap-validator) | `validate.py`: the full validator, once with the tonewheel sound and once with a set loaded | 34 passed, 0 failed, 0 warnings, 10 skipped, both times |
| SoundCraft | 0.21.0 | `sc_tests.py`: `soundcraft-cli script` builds a session (instrument track, MIDI clip, notes, plug-in state), bounces it to WAV | 45 of 45 checks passed |
| REAPER | 7.86 (evaluation licence) | `rp_tests.py` starts REAPER with `reaper_tests.lua`, which builds each project through the ReaScript API, renders it and saves the `.rpp`; REAPER quits at the end | 63 of 63 checks passed |

The sets used are the two free sets by Lars Palo: Bureå Gravkapell (one manual and pedal,
plain folder) and Piteå Extended (three manuals and pedal, inside a `.orgue` package).

## What was checked

Every render: no NaN or infinite samples, no sample at or above full scale.

| Area | SoundCraft | REAPER |
|---|---|---|
| Found by the host's plug-in scan | yes (`engine.clap_plugins`) | yes (`CLAPi: OrganCraft (Sandra Schipal)`, 18 parameters as REAPER counts them) |
| Built-in tonewheel: silence before the note, sound during it, silence after it, A4 at 440 Hz, stereo from the rotary | yes | yes, at 44.1, 48 and 96 kHz |
| Master Volume from the plug-in state, level change matches (0.2 against 0.85: -12.6 dB) | yes (state stored in the session) | yes (parameter set by the host) |
| Automation envelope on Master Volume, step mid-note | not offered by SoundCraft for plug-in parameters of instruments | yes, -12.7 dB at the step |
| CC 11 expression | - | yes, tonewheel and set |
| All drawbars in: silence | yes | - |
| Ten-note chord; thirty fast repeated notes end in silence; two instances on two tracks | yes | - |
| Saved session or project reopened: plug-in state restored | yes, the reopened bounce is sample-identical | yes, REAPER reads Master Volume 0.2 back and the render is as loud |
| GrandOrgue set from `ORGANCRAFT_ORGAN`: C4 at 261.6 Hz, release tail after note-off, then silence | yes (Bureå) | yes (Bureå) at 44.1, 48 and 96 kHz |
| Set from the saved state, with saved stops | yes (Bureå, Gedackt bass half) | - |
| Set inside a package (`set.orgue::Organ.organ`) | yes (Piteå) | yes (Piteå) |
| MIDI channel plan: channel 1 manual, channel 4 pedal (Subbas 16' at C2 sounds 32.7 Hz), channel 2 silent on a one-manual organ | not testable: SoundCraft sends every note on channel 0 | yes (Bureå) |
| Every channel of a three-manual organ sounds | - | yes (Piteå, channels 1 to 4) |

## What the tests found, and what was changed

1. **A set inside a package never loaded from the saved state or from `ORGANCRAFT_ORGAN`.**
   Both checked the path with `Path::exists`, and `set.orgue::Organ.organ` is not a file name, so
   the plug-in fell back to the tonewheel sound without saying so. Now
   `organcraft_core::source::exists` decides, as in the app.
2. **The first three stops of the list were drawn by default.** On Bureå that is the pedal
   Subbas and the two halves of the Salicional; on Piteå it was three stops that do not sound at
   C4. Now the default is the app's Foundations registration (8' and 4' flues on the main and
   second keyboard, 16' and 8' flues in the pedal), plus one unison stop on every keyboard that
   would otherwise stay silent, so every MIDI channel plays.
3. **Sets played about 10 dB louder than in the app** and a Foundations chord on Bureå reached
   full scale. Sampled sets now play at the app's level (a fixed 0.3 under the Master Volume);
   the loudest test, a seven-note chord with pedal, peaks at -3.5 dBFS.
4. Earlier the same day: MIDI channels found the pedal by assuming it is the first manual of
   the definition; they now use the definition's pedal flag, as the app does.

## Host limits seen (not OrganCraft's)

- SoundCraft 0.21 sends CLAP notes on channel 0 only, so a pedal part needs its own instance or
  another host until it passes channels through.
- SoundCraft's plug-in parameter commands cover its built-in instruments only; OrganCraft's
  parameters are set there through the stored state.
- REAPER keeps running the plug-in before a render, so the rotary cabinet is at another angle
  in two renders of the same project: not sample-identical, same level.

## Not tested yet

- Playing live from a MIDI keyboard, and the audio device at small buffer sizes; all tests
  here render offline.
- Bitwig, and hosts on macOS or Linux (the plug-in is built and tested on Windows only).
- Hundreds of voices at once with a large set; the biggest chord on a set here is eight notes.
- Couplers and stop changes from the host: the plug-in has neither yet.

## Running the tests again

Needs Python with `uv`, SoundCraft and REAPER installed in their default folders (or
`SOUNDCRAFT_CLI` and `REAPER_EXE` set), the two sets (or `ORGANCRAFT_TEST_BUREA` and
`ORGANCRAFT_TEST_PITEA`), and `cargo install --git https://github.com/free-audio/clap-validator clap-validator`.

```powershell
cargo build --release -p organcraft-clap
Copy-Item target\release\organcraft_clap.dll "$env:LOCALAPPDATA\Programs\Common\CLAP\OrganCraft.clap"
cd scripts\daw-tests
python validate.py
uv run --with numpy --with soundfile python sc_tests.py
uv run --with numpy --with soundfile python rp_tests.py
```

REAPER opens its window for about a minute while it builds and renders the projects, and quits
by itself. Output goes to `%TEMP%\organcraft-daw-tests` (or `ORGANCRAFT_DAW_OUT`).
