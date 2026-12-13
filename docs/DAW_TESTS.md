# OrganCraft.clap in DAWs: test record

First run on 2026-12-03, second run on 2026-12-13 (after the plug-in moved onto the app's
engine and got its editor), on Goliath (Windows 11, x64, display at 150 %) with the release
build of `organcraft-clap`,
installed as `%LOCALAPPDATA%\Programs\Common\CLAP\OrganCraft.clap`. Every test renders audio
without a person at the keyboard and measures the file; nothing was judged by ear. The scripts
are in [`scripts/daw-tests`](../scripts/daw-tests).

| Host | Version | How it was driven | Result |
|---|---|---|---|
| clap-validator | 0.4.1 (built from free-audio/clap-validator) | `validate.py`: the full validator, once with the tonewheel sound and once with a set loaded | 34 passed, 0 failed, 0 warnings, 10 skipped, both times (the validator does not exercise editors) |
| SoundCraft | 0.21.0 | `sc_tests.py`: `soundcraft-cli script` builds a session (instrument track, MIDI clip, notes, plug-in state), bounces it to WAV | 45 of 45 checks passed |
| REAPER | 7.86 (evaluation licence) | `rp_tests.py` starts REAPER with `reaper_tests.lua`, which builds each project through the ReaScript API, renders it and saves the `.rpp`; the last case of a run opens the editor, which the driver photographs | 73 of 73 checks passed in one run with the final build (an earlier Piteå run had to be repeated, see below) |
| `cargo test -p organcraft-clap` | - | Rust tests on the plug-in engine, with a synthetic two-manual organ written by the test, and Piteå for the tutti test | 14 of 14 passed |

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
| Registration parameter set by the host (Plenum against the default Foundations) | - | yes, Piteå louder by more than 2 dB |
| Program Change 0 (General Cancel) silences the organ | - | yes, Piteå below -80 dBFS |
| Editor opens embedded (CLAP gui, win32) and paints | - | yes, tonewheel and Piteå; screenshots below |

![The editor with Piteå Extended](images/clap-editor-pitea.png)

![The editor with no sample set: the drawbars](images/clap-editor-tonewheel.png)

Rust tests (no host): couplers and stop changes reach keys already held; a stop wired through
`Function=And` switches draws with its knob switch; the same note schedule rendered in one block
and in random blocks of 1 to 300 frames differs by less than 1e-4 (tonewheel and organ); the
Registration parameter draws a preset and Program Change 0 clears it; the project state keeps
stops and couplers and restores exactly them. Tutti on Piteå (every stop and coupler, 48 keys on
four channels): 931 voices, no message lost between console and renderer, 5 s of audio rendered
in 4.1 s in 64-frame blocks on one core. That is real time with little to spare: a full tutti
with every coupler can crack on a loaded machine. "No message lost" is about the queue from the
console to the renderer; host events of a block in which the engine was busy are kept and
applied one block late (a Rust test checks that a note from such a block still plays).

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

Second run (2026-12-13):

5. **Piteå was silent on the new engine.** Its stops sound only through `Function=And` switches
   (a shared "Introduction" switch and one switch per stop, which GrandOrgue shows as the
   drawknob), and drawing the stop left its own switch off. The old plug-in engine ignored
   switches and so never showed this; the app's engine had the same gap. Now a stop with a
   private switch named like it (or a single private switch) draws by turning that switch on, in
   the app, the plug-in and registrations. Stops that share one knob switch are not covered.
6. **The editor showed boxes instead of text.** egui-baseview starts without fonts; the editor
   now installs egui's fonts (with Georgia in front, as in the app).
7. **The editor overflowed its frame at 150 % display scale.** REAPER sizes the frame in
   unscaled pixels while the editor is DPI aware, so the right side and the footer were cut off.
   The editor now fills the frame the host made.

## OrganCraft limits seen

- **Loading a big set blocked the host** (fixed the same day). The plug-in loaded its set on
  `activate`, on the host's main thread: Piteå (3,399 pipes) takes about 30 s, and in one of the
  three REAPER runs on 2026-12-13 Windows closed REAPER as "not responding" in that time. Since
  then a set decodes on the plug-in's own thread: the host stays responsive, a project's set is
  silent until it is ready (not the tonewheel voice), a set picked in the editor replaces the old
  one when ready, and an offline render (`clap.render`) waits for it. The REAPER suite passes
  with that, including the Registration parameter set before the set is decoded.
- **A full tutti with every coupler is close to the limit of one core** (Piteå, 931 voices,
  5 s of audio in 4.1 s).

## Host limits seen (not OrganCraft's)

- SoundCraft 0.21 sends CLAP notes on channel 0 only, so a pedal part needs its own instance or
  another host until it passes channels through.
- SoundCraft's plug-in parameter commands cover its built-in instruments only; OrganCraft's
  parameters are set there through the stored state.
- REAPER keeps running the plug-in before a render, so the rotary cabinet is at another angle
  in two renders of the same project: not sample-identical. The level differs too (see the
  rotary note below).

## Not tested yet

- Playing live from a MIDI keyboard, and the audio device at small buffer sizes; all tests
  here render offline.
- Bitwig, and hosts on macOS or Linux (the plug-in is built and tested on Windows only).
- Couplers from the host project (the Registration parameter, Program Change, the editor and
  the control port reach them; a coupler has no parameter of its own). Tested in Rust only.
- Clicking in the editor inside a host: the screenshots show it opens and paints; its drawknobs,
  coupler tablets, registration and General Cancel buttons were clicked headless in Rust
  (egui_kittest), not by mouse in REAPER.
- The editor on macOS and Linux: there is none yet; those hosts use the parameters.

## End to end in REAPER (2026-12-13)

`e2e.py` with `reaper_e2e.lua` does what a user does:
- starts REAPER (clicking "Still Evaluating" if the reminder shows);
- puts OrganCraft on a track with the Piteå set;
- adds the first 30 s of Bach's Toccata and Fugue in D minor (BWV 565, the Mutopia MIDI the app downloads) as a MIDI item, with the right hand on manual I, the left hand on manual II and the pedal on channel 4;
- draws Plenum with the Registration parameter;
- plays live through the audio device until the organ has sounded for 8 s;
- renders the 30 s to WAV;
- checks the WAV.

The REAPER side is a ReaScript. The driver follows the plug-in through its control port and REAPER's open windows.

Result, 8 of 8 checks:
- Piteå installed 31 s after REAPER started.
- Live playback was silent until then and sounded at once afterwards.
- The render of 30 s took 2 s.
- 48 kHz, peak -5.9 dBFS, sound in every 5 s window from the first note.
- Plenum drawn.
- REAPER quit by itself.

Two faults were found and fixed on the way:
- **A rate change during a decode.** A host that activates twice (at a default rate, then at the project's) brought back the tonewheel voice while Piteå decoded. It also let the decode finish at the old rate and start again: about 80 s before the first sound, and an offline render sat in "Rendering to file..." for all of it. The plug-in now stays silent and decodes once, at the new rate.
- **A save prompt at quit.** The script saved a copy, which left the project "unsaved", so REAPER asked to save when quitting. The script now reopens its saved file before quitting.

Known: in a live session the transport runs silent until the set is ready (about 30 s for Piteå). An offline render waits for the set and shows no progress meanwhile.

## The rotary cabinet and ra7 (open, 2026-12-13)

`ra7` renders a reopened copy of the tonewheel project `ra4` and checks that it is as loud
(limit 1.0 dB over 1.2 to 2.8 s). Measured today: -0.89, -0.72 and -0.91 dB in the first three
runs, then -1.31 and -1.35 dB in the last two (after the activate change for one decode
across a rate change). That case loads no set, so the loader should not touch it.

The likely cause is the rotary cabinet, not proven yet. Its horn and drum modulate the level by
+/-25 % and +/-20 % with their angle (besides the Doppler pitch shift), the slow speeds are
0.8 and 0.7 Hz, and the 1.6 s window covers about one turn. Two renders that start at
different rotor angles then differ in level, and REAPER runs the plug-in for a while before
each render. To settle it: measure over whole turns or with the rotary cabinet at a known
angle at the start of a render, and compare with the rotary bypassed. The limit stays at
1.0 dB until the cause is known.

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
uv run --with numpy --with soundfile --with pillow python rp_tests.py
uv run --with numpy --with soundfile --with mido python e2e.py   # plays through the speakers
$env:ORGANCRAFT_TEST_ORGAN = "$env:ORGANCRAFT_TEST_PITEA"   # optional: the tutti test
cargo test --release -p organcraft-clap
```

Without a licence REAPER shows its evaluation reminder at start (an "About REAPER" window; its "Still Evaluating" button is enabled after about ten seconds). `rp_tests.py` clicks that one button in REAPER's own window when it is enabled and logs that it did, at the request of this machine's owner; it touches no other button. REAPER opens its window for a few minutes while it builds and renders the projects; the driver
photographs the editor at the end of each run and then closes REAPER. Output goes to `%TEMP%\organcraft-daw-tests` (or `ORGANCRAFT_DAW_OUT`).
