# S3 Tonewheel vibrato and demo programme

Gap row in `docs/gaps.md`: "Tonewheel demo programme and vibrato | Planned (the tonewheel voice
itself is Implemented)". The Music page text in `crates/organcraft-app/src/music.rs` (around
line 732) also says "A tonewheel demo programme and vibrato are planned"; change it when done.

## What exists

- `crates/organcraft-dsp/src/lib.rs`:
  - `TonewheelEngine` (91 gear-ratio sine generators, nine drawbars, percussion, key click,
    `drive`). `TonewheelEngine::process_sample(&mut self) -> f32` produces mono samples
    (around line 233).
  - The rotary speaker is the struct whose `process_sample(input, sample_rate) -> (f32, f32)`
    is around line 345. It already has Doppler.
- `crates/organcraft-core/src/engine.rs`:
  - `TonewheelState` (line 88), mirrored to the renderer via `Msg::Tw*` messages (`TwKey`,
    `TwRotary`, ...; see how `tonewheel.drive` travels from `bus.rs` to the renderer and copy
    that path exactly).
  - Catalog commands `tonewheel.mode`, `.drawbar`, `.rotary`, `.percussion`, `.drive`,
    `.key` in `bus.rs`.
- App: `console::tuning_and_tonewheel_bar` in `crates/organcraft-app/src/console.rs`
  (around line 711) and the actions in `main.rs` around line 1165.
- CLAP:
  - `crates/organcraft-clap/src/params.rs`: ids `0x2001..0x2007`, drawbars from `0x2010`.
    `0x2008` is free.
  - The editor's drawbar section is in `editor.rs` around line 536.
  - Saved state is in `params.rs` `PluginState`.
- Demo page: `demo_page` in `crates/organcraft-app/src/music.rs` (line 660).
- Melodies: `crates/organcraft-core/src/melodies.rs` (`all()`, `get(id)`,
  `to_midi_bytes`). These are public domain or our own; use only these.

## Vibrato and chorus

A real tonewheel organ's scanner vibrato is a tapped delay line (an LC ladder) read by a
rotating capacitive scanner. That gives a frequency-modulated signal at about 6.9 Hz.
Settings V1, V2, V3 sweep increasing depths; C1, C2, C3 mix the vibrato signal with the dry
signal, which gives a chorus. Before choosing numbers, look up published measurements or
analyses (service manuals, DSP papers or well-documented open-source emulations; setBfree
is GPL, so read its documentation for the numbers but **do not copy its code**). Write the
values you chose, and where they came from, into the doc comment.

1. dsp: add `pub enum Vibrato { Off, V1, V2, V3, C1, C2, C3 }` and
   `TonewheelEngine::set_vibrato(Vibrato)`. Implement it inside `process_sample`, after the
   drawbar mix and **before** `drive` (the real signal path: vibrato, then preamp). Use a
   fixed-size fractional delay line (an array sized for the maximum delay at 192 kHz; no
   `Vec` growth, no allocation) with linear or allpass interpolation. The LFO is a triangle or
   sine at the scanner rate. Switching modes must not click: ramp depth and mix over about
   10 ms.
2. core: add `TonewheelState.vibrato`, a `Msg::TwVibrato`, and catalog command
   `tonewheel.vibrato` with param `mode` (one of `off v1 v2 v3 c1 c2 c3`, case-insensitive).
   Include it in whatever returns the tonewheel state, so `organ.console` / status show it.
3. app: a small combo box "Vibrato" in the tonewheel bar, next to percussion.
4. CLAP: a stepped parameter `PARAM_VIBRATO = 0x2008` (0 to 6), automatable, saved in
   `PluginState` with `#[serde(default)]` so older projects load as Off. Add it to the editor
   next to the drawbars, and to the control port (`tonewheel.vibrato` in
   `ClapOrganEngine::execute_control`, the same way `tonewheel.rotary` is there). Make sure
   clap-validator still passes: `python scripts\daw-tests\validate.py` (it runs
   `clap-validator validate` against the built plug-in; read the script for how). Report its
   summary line.

## Demo programme

A "Tonewheel" section on the Demo page with four or five buttons. Each one sets a classic
registration and plays a melody from `melodies.rs` on the tonewheel voice:

- 888000000 with C3 and the rotary slow (ballad)
- 888888888 with the rotary fast (full)
- 008000000 with percussion 3rd fast (jazz)
- 800000008 with V3 (gospel)

Pick the melodies from `melodies::all()` that fit. Each button runs catalog commands only
(`tonewheel.mode`, `.drawbar`, `.vibrato`, `.rotary`, `.percussion`, then the existing
command that plays a melody; find it in `bus.rs`). That way the same demo also works from the
CLI. Add catalog command `tonewheel.demo` with param `preset` (the names above), so an agent
can start it in one call. If no organ is loaded, it works; if an organ is loaded, it switches
the tonewheel voice on as the toggle does today, and says so in its result.

## Tests

- dsp: Off is sample-for-sample identical to the engine before your change. Render 1 s with
  the vibrato code bypassed and compare with Off; or keep a copy of a few hundred samples from
  before your change as a constant.
- dsp: one drawbar on one key (a pure sine). With V3, the instantaneous frequency (from
  zero-crossing intervals) swings by the depth you chose, at the scanner rate, within 10 %.
  With V1 the swing is smaller than with V3.
- dsp: C3 differs from V3. The chorus has amplitude beating that V3 lacks; measure the
  envelope's variance.
- dsp: switching modes mid-note produces no step larger than a threshold you justify (no
  click).
- No allocation: the clap crate has a counting-allocator test. Make sure a vibrato parameter
  change through `process` allocates nothing. Extend that test.
- core: `tonewheel.vibrato` round-trips through the bus; `tonewheel.demo` with an unknown
  preset is an error.
- clap: an old saved state without the field loads with vibrato Off.

## Done means

- The tests pass, `cargo xtask ci` is green and clap-validator passes.
- `gaps.md` row rewritten; Music page text updated.
- FEATURES, HELP (tonewheel), CLAP_AND_VST3 (the new parameter: the parameter table and the
  count "16 parameters" wherever it appears), CLI_AND_MCP and CHANGELOG are updated.
- You did not listen to it. Say so; the lead agent will play it to the user.
