# CLAP and VST3: DAW Plug-ins in OrganCraft

OrganCraft ships a native **CLAP 1.2.2** instrument plug-in (`OrganCraft.clap`, id
`dev.sandraschi.organcraft`). This page explains how to install and control it in DAWs such as
REAPER, SoundCraft, and Bitwig, and compares CLAP against VST3 so you know why OrganCraft chose
CLAP first and where VST3 still matters.

## Installing OrganCraft.clap (Windows)

Copy the built DLL to the standard per-user CLAP folder (no admin rights required):

```powershell
cargo build --release -p organcraft-clap
Copy-Item target\release\organcraft_clap.dll "$env:LOCALAPPDATA\Programs\Common\CLAP\OrganCraft.clap"
```

System-wide alternative: `C:\Program Files\Common Files\CLAP\OrganCraft.clap`.
REAPER, SoundCraft, Bitwig, Studio One, and FL Studio scan both folders automatically.

## What the plug-in plays

`OrganCraft.clap` runs the app's own organ engine: the same stops, couplers, tremulants,
enclosures, switch logic and windchest model as the OrganCraft window, so a stop or coupler
drawn while keys are held speaks at once, and a coupler takes the stops of the manual it
couples. The editor has no panel for an organ's other switches (blower, divisional
"Introduction" switches): they stay as the set defines them. With
no sample set loaded it plays the built-in 9-drawbar tonewheel voice and rotary cabinet, so it
sounds in any DAW straight away.

A GrandOrgue `.organ` file or `.orgue` package (`set.orgue::Organ.organ`) is loaded by:

1. **Open organ...** in the plug-in's editor (Windows), or
2. the environment variable `ORGANCRAFT_ORGAN`, set before the DAW starts, or
3. a saved DAW project: its plug-in state holds `organ_path` and the drawn stops, couplers and
   tremulants, and restores exactly those.

A set loaded without a saved registration starts on the Foundations registration (8' and 4'
flues), plus one unison stop on any keyboard that would otherwise be silent, so every MIDI
channel plays.

## The editor (Windows)

![The editor with Pitea Extended](images/clap-editor-pitea.png)

Open the plug-in's window in the host (REAPER: the FX window; Bitwig: the plug-in's editor
button). It shows the organ as a console, in the app's Baroque Console colours:

- **Stop jambs:** one panel per division, top manual first and pedal last, each labelled with the
  MIDI channel that plays it. Click a drawknob to draw it (ivory, pulled out) or push it in.
- **Couplers and tremulants** as tablets below the jambs.
- **Registration:** the six built-in registrations and **General Cancel**. A registration chosen
  here is sent to the host as the *Registration* parameter, so the choice of registration
  records as automation (single drawknob, coupler and General Cancel clicks do not; they set the
  parameter back to Manual). The host re-sending the same step does not redraw it.
- **Master, Swell, Tremulant** and the tonewheel tremolo's rate and depth; with no sample set,
  the nine **drawbars** (drag or click), **Vibrato / Chorus** (`Off`, `V1`-`V3`, `C1`-`C3`) and the rotary speed.
- **Ctrl + mouse wheel** zooms the whole editor; the zoom is kept while the plug-in is open.

macOS and Linux hosts get no editor yet (it is built on Windows only); they use the parameters,
Program Change and the control port below.

## Host parameters (17, automatable)

- **Console:** `Master Volume` (0.0..1.5), `Swell Expression` (0.0..1.0: the organ's enclosures,
  or the whole organ when it has none; the tonewheel volume), `Tremulant` (off/on: every
  tremulant of the organ, and the tonewheel tremolo), `Tremulant Rate Hz` (2..9) and
  `Tremulant Depth` (0..0.5) for the tonewheel tremolo (an organ's own tremulants keep the rate
  and depth of its definition), `Registration` (0 = Manual, leaves the stops alone; 1 Plenum,
  2 Grand Choeur, 3 Festive, 4 Foundations, 5 Soft, 6 Solo Reed).
- **Tonewheel:** `Rotary Fast` (slow/fast), `Vibrato` (stepped 0..6: `Off`, `V1`, `V2`, `V3`, `C1`, `C2`, `C3`; param id `0x2008`), `Drawbar 16'` through `Drawbar 1'` (0..8).

Single stops and couplers have no parameters of their own (an organ has dozens and they differ
from set to set); the editor, Registration, Program Change and the control port reach them.

In **REAPER**: automate any parameter with envelopes, learn it to hardware
(`Param > FX parameter list > Learn`), or set it from ReaScript (`reaper.TrackFX_SetParam`).

In **SoundCraft 0.21**: its CLI parameter commands cover built-in instruments only; set
OrganCraft's parameters in the session's stored plug-in state.

## Live MIDI control

- **Channels 1-3:** the keyboards in order (first, second, third non-pedal manual).
- **Channel 4:** the pedalboard.
- **CC 11 / CC 7:** Swell Expression (0..127 -> 0.0..1.0).
- **CC 1 (mod wheel):** rotary fast/slow (`>= 64` = fast) for the tonewheel voice.
- **CC 120 / CC 123:** all sound off / all notes off.
- **Program Change:**
  - `0`: General Cancel (stops, couplers and tremulants in).
  - `1..64`: recall saved General `program - 1` from `%LOCALAPPDATA%\organcraft\combinations\`.
    Empty slots `1..6` fall back to the built-in registrations in the order of the
    Registration parameter (1 = Plenum ... 6 = Solo Reed).
  - `126` / `127`: stepper previous / next.

## External control from outside the DAW (opt-in control port)

To drive a live `OrganCraft.clap` inside REAPER or SoundCraft from `organcraft-mcp`, the CLI or
an AI agent, set `ORGANCRAFT_CLAP_CONTROL` to a localhost TCP port before starting the DAW:

```powershell
$env:ORGANCRAFT_CLAP_CONTROL = "14135"
```

The plug-in then listens on `127.0.0.1:14135` (localhost only; off unless set) and speaks the
same JSON-line protocol as the standalone app:

```powershell
organcraft-mcp run --connect 14135 --cmd organ.console='{}'
organcraft-mcp run --connect 14135 --cmd stop.set='{"index":0,"on":true}'
organcraft-mcp run --connect 14135 --cmd coupler.set='{"index":0,"on":true}'
organcraft-mcp run --connect 14135 --cmd registration.set='{"step":4}'
organcraft-mcp run --connect 14135 --cmd enclosure.set='{"position":0.35}'
```

Commands: `craft.health`, `organ.console` (stops, couplers, tremulants, panel switches,
voices), `organs.installed`, `stop.set`, `stop.set_all`, `coupler.set`, `coupler.set_all`,
`tremulant.set` (with `index` one tremulant, without it the Tremulant parameter),
`tremulant.set_all`, `switch.set` (`index` as `organ.console` lists it), `registration.set`,
`enclosure.set`, `tonewheel.drawbar` (`index` 0 to 8, `position` 0 to 8), `tonewheel.rotary`
(`fast`), `tonewheel.vibrato` (`mode`: `off`, `v1`-`v3`, `c1`-`c3`), `engine.gain`, `engine.panic`, `combo.general_cancel`, `combo.recall`, `combo.store`
(`slot`: stores the present registration as General slot + 1, in the same bank file the
standalone app uses), `combo.stepper_next`, `combo.stepper_prev`. The drawbar and rotary
commands move the plug-in's parameters, so the host sees and records the change.

## Known limits

- A set decodes on the plug-in's own thread (Piteå, 3,399 pipes: about 30 s); the host stays
  responsive. A project's set is silent until it is ready, so in a live session the transport
  runs silent for that time. A set picked in the editor replaces the playing organ when ready.
  An offline render waits for the set (`clap.render`) and shows no progress meanwhile.
- While another thread holds the engine (saving state, the control port, an organ being
  installed), a block is silent and its notes and parameter changes are applied one block late.
- Key presses, Program Change and the Registration parameter allocate nothing on the audio
  thread (a counting-allocator test checks the last two). The editor rereads the console only
  when a stop, coupler, tremulant or switch changed (a lock-free change count); the voice count
  and the parameters are read without a lock.
- A stop whose only sound path is a `Function=And` switch draws with the switch named like it
  (or its only private switch). Two stops sharing one knob switch, or a stop with two private
  switches and neither named like it, keep the old behaviour: drawing them may not be enough.
- The editor fills the window the host gives it (needed for DPI-unaware hosts such as REAPER);
  a host that embeds it in a larger window would show it larger.

## Tested

Validator, SoundCraft and REAPER runs, and what they found: [DAW_TESTS.md](DAW_TESTS.md).
Not yet: Bitwig, macOS and Linux hosts, and clicking the editor with a mouse inside a host.

---

## CLAP vs VST3: Comparison, Pros and Cons

**Short answer:** Yes, CLAP is newer (1.0 released in June 2022 by u-he and Bitwig) and
technically cleaner than VST3 (introduced by Steinberg in 2008). For an open-source Rust
project, CLAP is a dramatically better native target; VST3's main advantage is broader legacy
DAW adoption.

| Dimension | CLAP (1.2.2) | VST3 (Steinberg SDK) |
|---|---|---|
| **Origin & Age** | 2022, open consortium (u-he, Bitwig, many indie devs) | 2008, controlled by Steinberg (Yamaha) |
| **Licence** | **MIT** (fully permissive, no signing agreement, compatible with MIT/Apache-2.0 Rust crates) | **Proprietary** (requires signed Steinberg licence) or **GPLv3** (incompatible with MIT/Apache-2.0) |
| **ABI & Language Fit** | Plain **C** structs (`clap-sys`), tiny header-only spec, effortless FFI from Rust | COM-like **C++** vtables (IUnknown, QueryInterface), heavy boilerplate in Rust |
| **Threading Model** | Explicit thread-pool extension (`thread-pool`), clear main-thread vs audio-thread contract, lock-free friendly | Historically ambiguous threading rules across hosts; no standard host thread-pool |
| **Polyphonic Modulation & MIDI** | First-class per-voice (polyphonic) non-destructive modulation, native MIDI 1.0 + MIDI 2.0 + note expressions | Split parameter/controller model; MIDI CC handling famously awkward (historically forced through hidden parameters) |
| **Parameter Automation** | Clean sample-accurate event list; separate modulation vs automation | Sample-accurate automation supported, but host adoption varies; no native non-destructive poly-mod |
| **Extensions & Evolution** | Modular `get_extension("clap.foo")` discovery; easy to add optional features without breaking ABI | Rigid COM interface versioning |
| **DAW Support** | REAPER, Bitwig, Studio One, FL Studio, SoundCraft, Ardour, Qtractor, MultitrackStudio, Carla (plus `clap-wrapper` to export VST3/AU) | Universal on Windows/Linux/macOS: Cubase, Nuendo, Ableton Live, REAPER, Studio One, FL Studio, Bitwig, Dorico (Logic uses AU, Pro Tools uses AAX) |

### Pros of CLAP
1. **MIT licence with zero legal friction:** Matches OrganCraft's `MIT OR Apache-2.0` dual licence
   with no proprietary SDK agreement and no GPLv3 viral obligation.
2. **Clean C ABI and Rust ergonomics:** `clap-sys` compiles in under a second with zero C++
   toolchain required.
3. **First-class MIDI and organ channel routing:** Raw MIDI events (`CLAP_EVENT_MIDI`) and note
   events coexist cleanly, so 4-channel organ consoles, Program Change pistons, and expression CCs
   work without VST3's `IMidiMapping` hacks.
4. **Modern polyphonic architecture:** Built from day one for per-voice modulation, MIDI 2.0,
   and multi-core host thread pools.
5. **Single source -> VST3/AU via `clap-wrapper`:** The open-source `free-audio/clap-wrapper`
   project can wrap a native CLAP plug-in as VST3 or AU if Cubase, Ableton Live, or Logic users
   need it later, without maintaining a second C++ SDK codebase.

### Cons of CLAP (and Where VST3 Still Wins)
1. **Major commercial DAW holdouts:** Ableton Live, Cubase/Nuendo, Logic Pro (AU), and Pro Tools
   (AAX) do not load native `.clap` binaries directly yet.
2. **Younger ecosystem:** Fewer third-party host quirk workarounds documented than VST3's 18-year
   history.
3. **Host differences:** Some newer CLAP hosts (like SoundCraft 0.21) still have host-side limits
   (e.g. single MIDI channel or state-only third-party parameter editing) that mature VST3 hosts
   solved years ago.

### OrganCraft's Strategy
Keep **CLAP 1.2.2** as OrganCraft's native, zero-C++ plug-in format. If Cubase or Ableton Live
support is needed later, ship a wrapped VST3 build via `clap-wrapper` rather than rewriting the
plug-in against Steinberg's C++ SDK.
