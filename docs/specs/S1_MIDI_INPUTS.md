# S1 MIDI monitor, per-input routing, hot-plugged inputs

Gap row in `docs/gaps.md`: "MIDI learn monitor, per-input channel mapping, hot-plugged inputs |
Planned". Three parts; do them in this order and keep each one testable on its own.

## What exists

- `crates/organcraft-core/src/engine.rs`:
  - `Engine::open_midi` opens every input `midir` lists. Each port's callback runs on midir's
    thread, bumps a message counter and calls `lock(&control).midi(bytes)`.
  - `Engine::rescan_midi` reopens all ports and returns `Vec<MidiPortStatus>` (name, open,
    error, messages).
  - `Control::midi(&mut self, bytes)` decodes notes and CCs. Notes go to
    `manual_for_channel(def, channel)`, the zero-config plan: channels 1 to 3 play the
    keyboards in order, channel 4 the pedal. CCs go to learned bindings (`midi_map.rs`) or to
    expression on CC 7/11. CC 1 switches the tonewheel rotary.
- `crates/organcraft-core/src/midi_map.rs`: `MidiMap` with `default_path()` (the config folder),
  `bind`, `targets_for_cc`, `save`, `load`.
- `crates/organcraft-app/src/pages.rs` around line 235: the MIDI page, with the "MIDI Learn and CC
  bindings" section and the port list.
- Catalog: `midi.learn`, `midi.map_list`, `midi.map_clear` and a rescan command in `bus.rs`
  (search for `rescan_midi`).

The callback does not know which port a message came from today. Every port shares one channel
plan.

## Part A: monitor

1. In core, add `MidiLog`: a bounded ring of the last 256 events. Each event has `seq: u64`
   (monotonic), `port: usize` (index into the port list), `t_ms: u64` (ms since the engine
   started) and `bytes: [u8; 3]` plus `len: u8`. Store it in an
   `Arc<Mutex<MidiLog>>` held by `Engine`, not by `Control`. Push to it in the port callback,
   before taking the control lock, so the log never waits on the audio side. This is midir's
   thread, not the audio thread, so a mutex is fine there.
2. Add a pure function `describe(bytes) -> MidiEventKind` that decodes: Note On (velocity 0 is
   Note Off), Note Off, Control Change, Program Change, Pitch Bend, Channel Pressure, Poly
   Pressure, Other. Give it the channel 1 to 16 as musicians count.
3. Catalog command `midi.monitor` (READ_ONLY): params `since` (optional u64 seq). It returns
   the events with `seq > since`, each with its port name, channel, kind, data and seq, plus
   `last_seq`. Clients poll it with the last seq they saw.
4. App, MIDI page: a "Monitor" section with the last 32 events, newest at the top, columns
   Port, Channel, Event, Data and a plain-words reading ("Note On C4 velocity 90 on manual
   Hauptwerk", "CC 11 = 64, bound to swell box Récit Exp."). Include Pause and Clear buttons;
   Clear only resets the app's view, not the core log. Poll at most 10 times a second, and only
   while the MIDI page is visible.
5. Tests:
   - `describe` on each kind, including Note On velocity 0.
   - The ring keeps 256 and drops the oldest.
   - `since` filtering.

## Part B: per-input routing

1. Model, in core: `enum Route { Plan, Manual(usize), Ignore }` and `InputRoutes`, a map from
   port name to `[Route; 16]` (one per MIDI channel). A port not in the map uses `Plan` on all
   channels, which is exactly today's behaviour. Save it as `midi_inputs.json` next to
   `MidiMap::default_path()`, keyed by port name. Load it at engine start. `Manual(i)` is
   stored as the manual's name, not its index, so a different organ does not misroute. A name
   the loaded organ does not have falls back to `Plan`, and the monitor's reading says so.
2. Callback path: `Control::midi` gets a port index (`Control::midi_from(port, bytes)`). Keep
   `midi(bytes)` as a wrapper with port `usize::MAX` meaning "no port" (used by the CLAP and
   tests). `Control` holds `routes: Vec<[RouteResolved; 16]>` indexed by port, rebuilt (a) when
   ports are opened or rescanned and (b) when an organ loads or a route changes.
   `RouteResolved` holds a manual index, so the callback does no string work and no
   allocation. CCs are not routed; learned bindings keep working as today. `Ignore` drops
   notes and CCs from that channel.
3. Catalog commands:
   - `midi.inputs` (READ_ONLY): each port with its 16 routes in words.
   - `midi.route`: params `port` (name), `channel` (1 to 16 or "all"), `to` ("plan", "ignore"
     or a manual name). It saves the file.
4. App, MIDI page: under each port, a compact row "Channel 1 to 16 -> [Plan v]" with a combo box
   per channel that is not Plan, and an "Add channel route" button. Keep it small; most users
   never touch it.
5. Tests:
   - A headless console with the synthetic two-manual organ (see the helpers in `engine.rs`
     tests):
     - Port 0 channel 1 routed to manual 2 makes a Note On sound a key on manual 2. Assert on
       the console's key state or voice count, as the existing MIDI tests do.
     - Ignore drops the note.
     - An unknown manual name falls back to the plan.
   - The JSON round-trips through a temp folder. Give the path as a parameter; do not write
     into the user's config folder.

## Part C: hot-plug

midir has no plug notification on Windows. Poll instead.

1. Core: `Engine::poll_midi_ports(&mut self) -> bool` lists port names through a probe
   `MidiInput`, compares them with the open set using a pure
   `fn ports_changed(open: &[String], listed: &[String]) -> bool` (order-insensitive), and
   calls `rescan_midi` when they differ. If a port disappeared, release every key it was
   holding. The simplest correct way is `engine.panic` semantics for keys only, keeping stops.
   Write down which way you chose.
2. App: call it every 2 s from `update`, not from the audio callback. Show a short status line
   "MIDI input connected: X" or "disconnected: X" for 5 s.
3. Tests: `ports_changed` cases (same set in another order is false, added or removed is
   true). Hot-plugging a real device cannot be unit-tested; say so in your report and in
   `gaps.md`.

## Done means

- The three parts are in and their tests pass.
- `cargo xtask ci` is green.
- The `gaps.md` row is rewritten to say what is done and what was not verified on hardware.
- FEATURES, HELP (MIDI section), CLI_AND_MCP (new commands; update the counts everywhere they
  appear: search for the current count with Select-String) and CHANGELOG are updated.
