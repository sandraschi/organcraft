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

## Loading a Sample Set and Controlling Parameters

When no sample set is configured, `OrganCraft.clap` plays its zero-config 9-drawbar tonewheel +
windchest + rotary speaker engine immediately.

To load a GrandOrgue `.organ` file or `.orgue` package (`set.orgue::Organ.organ`):

1. Set the environment variable `ORGANCRAFT_ORGAN` before starting your DAW, or
2. Save a DAW project / session whose plug-in JSON state contains `organ_path` and `active_stops`.

### 1. Host Parameters (15 Automatable CLAP Parameters)

`OrganCraft.clap` has no embedded GUI window yet (`CLAP_EXT_GUI` is Planned), so DAWs display
generic sliders for its 15 CLAP parameters:

- **Console:** `Master Volume` (0.0..1.5), `Swell Expression` (0.0..1.0, amplitude + wooden-shutter
  low-pass filter), `Tremulant` (off/on), `Tremulant Rate Hz` (2..9), `Tremulant Depth` (0..0.5).
- **Tonewheel:** `Rotary Fast` (slow/fast), `Drawbar 16'` through `Drawbar 1'` (0..8).

In **REAPER**: open the FX window for OrganCraft to see all 15 sliders, write Track Automation
Envelopes, bind any slider to hardware via `Param > FX parameter list > Learn`, or automate from
ReaScript (`reaper.TrackFX_SetParam`) / REAPER OSC.

In **SoundCraft 0.21**: SoundCraft's CLI parameter commands cover built-in instruments only; for
third-party CLAP plug-ins, set parameters in the session's stored plug-in JSON state.

### 2. Live MIDI Control

- **Channels 1-3:** Manuals 1-3 in order.
- **Channel 4:** Pedalboard.
- **CC 11 / CC 7:** Swell Expression (0..127 -> 0.0..1.0).
- **CC 1 (Mod Wheel):** Rotary Fast/Slow (`>= 64` = Fast) for the tonewheel engine.
- **CC 120 / CC 123:** All Sound Off / All Notes Off.
- **MIDI Program Change (`0xC0`):**
  - `0`: General Cancel (clear all stops).
  - `1..64`: Recall saved General `program - 1` from `%LOCALAPPDATA%\organcraft\combinations\`.
    If slots `1..6` are empty, they fall back to the 6 built-in registration presets
    (1 = Foundations, 2 = Plenum, 3 = Quiet, 4 = Solo, 5 = Tutti, 6 = PedalSolo).
  - `126`: Stepper Previous cue.
  - `127`: Stepper Next cue.

### 3. External Control from Outside the DAW (Opt-in Control Port)

To drive a live `OrganCraft.clap` instance inside REAPER or SoundCraft from `organcraft-mcp`,
the CLI, or an AI agent, set `ORGANCRAFT_CLAP_CONTROL` to a localhost TCP port before launching
the DAW:

```powershell
$env:ORGANCRAFT_CLAP_CONTROL = "14135"
```

When set, `OrganCraft.clap` binds `127.0.0.1:14135` (localhost only; completely off unless set)
and speaks the same JSON-line protocol as the standalone app:

```powershell
organcraft-mcp run --connect 14135 --cmd organ.console='{}'
organcraft-mcp run --connect 14135 --cmd stop.set='{"index":0,"on":true}'
organcraft-mcp run --connect 14135 --cmd combo.recall='{"slot":1}'
organcraft-mcp run --connect 14135 --cmd enclosure.set='{"position":0.35}'
```

Supported commands on the CLAP control port: `craft.health`, `organ.console`, `stop.set`,
`stop.set_all`, `enclosure.set`, `tremulant.set`, `engine.gain`, `engine.panic`,
`combo.general_cancel`, `combo.recall`, `combo.stepper_next`, `combo.stepper_prev`.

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
