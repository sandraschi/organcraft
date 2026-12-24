//! MIDI inputs: the monitor log, per-input channel routing and the hot-plug comparison.
//! Routes are persisted to `%LOCALAPPDATA%\organcraft\midi_inputs.json`, keyed by port name,
//! next to the CC bindings of [`crate::midi_map`].

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// How many messages the monitor keeps.
pub const LOG_CAPACITY: usize = 256;

/// One message a MIDI input delivered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MidiEvent {
    /// Counts from 1 and never repeats while the engine runs.
    pub seq: u64,
    /// Index into the port list at the time the message came in.
    pub port: usize,
    /// Name of that port, kept because a rescan can renumber the list.
    pub port_name: Arc<str>,
    /// Milliseconds since the engine started.
    pub t_ms: u64,
    bytes: [u8; 3],
    len: u8,
}

impl MidiEvent {
    /// The message bytes (at most three).
    pub fn bytes(&self) -> &[u8] {
        &self.bytes[..usize::from(self.len)]
    }
}

/// A bounded ring of the last [`LOG_CAPACITY`] messages. Pushing does not allocate.
#[derive(Debug)]
pub struct MidiLog {
    ring: VecDeque<MidiEvent>,
    last_seq: u64,
}

impl Default for MidiLog {
    fn default() -> Self {
        Self {
            ring: VecDeque::with_capacity(LOG_CAPACITY),
            last_seq: 0,
        }
    }
}

impl MidiLog {
    /// Add one message, dropping the oldest when full. Longer messages are cut to three bytes.
    pub fn push(&mut self, port: usize, port_name: &Arc<str>, t_ms: u64, message: &[u8]) {
        let len = message.len().min(3);
        let mut bytes = [0u8; 3];
        bytes[..len].copy_from_slice(&message[..len]);
        if self.ring.len() >= LOG_CAPACITY {
            self.ring.pop_front();
        }
        self.last_seq += 1;
        self.ring.push_back(MidiEvent {
            seq: self.last_seq,
            port,
            port_name: Arc::clone(port_name),
            t_ms,
            bytes,
            len: len as u8,
        });
    }

    /// The kept messages with `seq` greater than `seq`, oldest first.
    pub fn since(&self, seq: u64) -> Vec<MidiEvent> {
        self.ring.iter().filter(|e| e.seq > seq).cloned().collect()
    }

    /// The `seq` of the newest message, 0 when none has come in.
    pub fn last_seq(&self) -> u64 {
        self.last_seq
    }
}

/// What a MIDI message is. Channels count from 1 to 16, as musicians count them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MidiEventKind {
    /// A key went down.
    NoteOn { channel: u8, note: u8, velocity: u8 },
    /// A key came up (also a Note On with velocity 0).
    NoteOff { channel: u8, note: u8, velocity: u8 },
    /// A controller moved.
    ControlChange {
        channel: u8,
        controller: u8,
        value: u8,
    },
    /// Program (registration) change.
    ProgramChange { channel: u8, program: u8 },
    /// Pitch wheel, -8192 to 8191.
    PitchBend { channel: u8, value: i16 },
    /// Aftertouch for the whole channel.
    ChannelPressure { channel: u8, pressure: u8 },
    /// Aftertouch for one key.
    PolyPressure { channel: u8, note: u8, pressure: u8 },
    /// System messages and anything incomplete.
    Other,
}

impl MidiEventKind {
    /// Channel 1 to 16, `None` for [`MidiEventKind::Other`].
    pub fn channel(&self) -> Option<u8> {
        match *self {
            Self::NoteOn { channel, .. }
            | Self::NoteOff { channel, .. }
            | Self::ControlChange { channel, .. }
            | Self::ProgramChange { channel, .. }
            | Self::PitchBend { channel, .. }
            | Self::ChannelPressure { channel, .. }
            | Self::PolyPressure { channel, .. } => Some(channel),
            Self::Other => None,
        }
    }

    /// Identifier used in `midi.monitor` results.
    pub fn id(&self) -> &'static str {
        match self {
            Self::NoteOn { .. } => "note_on",
            Self::NoteOff { .. } => "note_off",
            Self::ControlChange { .. } => "control_change",
            Self::ProgramChange { .. } => "program_change",
            Self::PitchBend { .. } => "pitch_bend",
            Self::ChannelPressure { .. } => "channel_pressure",
            Self::PolyPressure { .. } => "poly_pressure",
            Self::Other => "other",
        }
    }

    /// Name shown in the monitor.
    pub fn label(&self) -> &'static str {
        match self {
            Self::NoteOn { .. } => "Note On",
            Self::NoteOff { .. } => "Note Off",
            Self::ControlChange { .. } => "Control Change",
            Self::ProgramChange { .. } => "Program Change",
            Self::PitchBend { .. } => "Pitch Bend",
            Self::ChannelPressure { .. } => "Channel Pressure",
            Self::PolyPressure { .. } => "Poly Pressure",
            Self::Other => "Other",
        }
    }
}

/// Decode one raw MIDI message.
pub fn describe(bytes: &[u8]) -> MidiEventKind {
    use MidiEventKind as K;
    let Some((&status, data)) = bytes.split_first() else {
        return K::Other;
    };
    let channel = (status & 0x0F) + 1;
    match (status & 0xF0, data) {
        (0x90, &[note, velocity, ..]) if velocity > 0 => K::NoteOn {
            channel,
            note,
            velocity,
        },
        (0x80 | 0x90, &[note, velocity, ..]) => K::NoteOff {
            channel,
            note,
            velocity,
        },
        (0xA0, &[note, pressure, ..]) => K::PolyPressure {
            channel,
            note,
            pressure,
        },
        (0xB0, &[controller, value, ..]) => K::ControlChange {
            channel,
            controller,
            value,
        },
        (0xC0, &[program, ..]) => K::ProgramChange { channel, program },
        (0xD0, &[pressure, ..]) => K::ChannelPressure { channel, pressure },
        (0xE0, &[low, high, ..]) => K::PitchBend {
            channel,
            value: ((i16::from(high & 0x7F) << 7) | i16::from(low & 0x7F)) - 8192,
        },
        _ => K::Other,
    }
}

/// Scientific pitch name, middle C (MIDI 60) being C4.
pub fn note_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(note % 12)],
        i16::from(note / 12) - 1
    )
}

/// Where the notes of one channel of one input go.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Route {
    /// The zero-config plan (channels 1 to 3 the keyboards, 4 the pedal).
    #[default]
    Plan,
    /// The manual of this name, whatever its index on the loaded organ.
    Manual(String),
    /// Notes and controllers of this channel are dropped.
    Ignore,
}

impl Route {
    /// "plan", "ignore" or a manual name, as `midi.route` takes it.
    pub fn parse(text: &str) -> Self {
        let text = text.trim();
        if text.eq_ignore_ascii_case("plan") {
            Self::Plan
        } else if text.eq_ignore_ascii_case("ignore") {
            Self::Ignore
        } else {
            Self::Manual(text.to_owned())
        }
    }
}

/// A [`Route`] with the manual already looked up, so the MIDI callback compares no strings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum RouteResolved {
    #[default]
    Plan,
    Manual(usize),
    Ignore,
}

/// Saved routes: sixteen per port name. A port that is not listed follows the plan.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputRoutes {
    /// Port name to the route of each channel (index 0 is channel 1).
    pub ports: BTreeMap<String, [Route; 16]>,
}

impl InputRoutes {
    /// `midi_inputs.json` next to the CC bindings.
    pub fn default_path() -> PathBuf {
        crate::midi_map::MidiMap::default_path().with_file_name("midi_inputs.json")
    }

    /// Load from `path`, returning no routes if missing or unreadable.
    pub fn load_or_default(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default()
    }

    /// Save as pretty JSON, creating parent folders as needed.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// The sixteen routes of a port.
    pub fn of(&self, port: &str) -> [Route; 16] {
        self.ports.get(port).cloned().unwrap_or_default()
    }

    /// Set one channel (0-based), or all sixteen with `None`. A port whose channels all follow
    /// the plan is removed.
    pub fn set(&mut self, port: &str, channel: Option<u8>, route: Route) {
        let mut routes = self.of(port);
        match channel {
            Some(c) => routes[usize::from(c & 0x0F)] = route,
            None => routes.fill(route),
        }
        if routes.iter().all(|r| *r == Route::Plan) {
            self.ports.remove(port);
        } else {
            self.ports.insert(port.to_owned(), routes);
        }
    }

    /// The routes of a port against the manuals of the loaded organ. A manual name the organ
    /// does not have follows the plan.
    pub(crate) fn resolve(&self, port: &str, manuals: &[&str]) -> [RouteResolved; 16] {
        let mut out = [RouteResolved::Plan; 16];
        let Some(routes) = self.ports.get(port) else {
            return out;
        };
        for (slot, route) in out.iter_mut().zip(routes) {
            *slot = match route {
                Route::Plan => RouteResolved::Plan,
                Route::Ignore => RouteResolved::Ignore,
                Route::Manual(name) => manuals
                    .iter()
                    .position(|m| m.eq_ignore_ascii_case(name))
                    .map_or(RouteResolved::Plan, RouteResolved::Manual),
            };
        }
        out
    }
}

/// True when the system lists other inputs than the ones that are open, in any order. Two
/// devices of the same name count twice.
pub fn ports_changed(open: &[String], listed: &[String]) -> bool {
    let (added, removed) = port_changes(open, listed);
    !added.is_empty() || !removed.is_empty()
}

/// The names that appeared and the names that went away between two port lists.
pub fn port_changes(old: &[String], new: &[String]) -> (Vec<String>, Vec<String>) {
    let mut removed = old.to_vec();
    let mut added = Vec::new();
    for name in new {
        match removed.iter().position(|r| r == name) {
            Some(i) => {
                removed.remove(i);
            }
            None => added.push(name.clone()),
        }
    }
    (added, removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn describe_names_every_kind_and_counts_channels_from_one() {
        use MidiEventKind as K;
        assert_eq!(
            describe(&[0x90, 60, 90]),
            K::NoteOn {
                channel: 1,
                note: 60,
                velocity: 90
            }
        );
        // Velocity 0 is a release.
        assert_eq!(
            describe(&[0x91, 60, 0]),
            K::NoteOff {
                channel: 2,
                note: 60,
                velocity: 0
            }
        );
        assert_eq!(describe(&[0x8F, 60, 64]).id(), "note_off");
        assert_eq!(describe(&[0x8F, 60, 64]).channel(), Some(16));
        assert_eq!(describe(&[0xB0, 11, 64]).id(), "control_change");
        assert_eq!(describe(&[0xC3, 5]).id(), "program_change");
        assert_eq!(
            describe(&[0xE0, 0, 64]),
            K::PitchBend {
                channel: 1,
                value: 0
            }
        );
        assert_eq!(describe(&[0xD0, 10]).id(), "channel_pressure");
        assert_eq!(describe(&[0xA0, 60, 10]).id(), "poly_pressure");
        assert_eq!(describe(&[0xF8]), K::Other);
        assert_eq!(describe(&[0x90, 60]), K::Other);
        assert_eq!(describe(&[]), K::Other);
        assert_eq!(note_name(60), "C4");
    }

    #[test]
    fn the_log_keeps_the_newest_256_and_filters_by_seq() {
        let mut log = MidiLog::default();
        let name: Arc<str> = "Keys".into();
        for i in 0..300u64 {
            log.push(0, &name, i, &[0x90, 60, 1]);
        }
        let all = log.since(0);
        assert_eq!(all.len(), LOG_CAPACITY);
        assert_eq!(all[0].seq, 45, "the 44 oldest are gone");
        assert_eq!(log.last_seq(), 300);
        let newer: Vec<u64> = log.since(297).iter().map(|e| e.seq).collect();
        assert_eq!(newer, [298, 299, 300]);
        assert!(log.since(300).is_empty());
        // A long message is cut, a short one keeps its length.
        log.push(1, &name, 0, &[0xF0, 1, 2, 3, 0xF7]);
        log.push(1, &name, 0, &[0xC0, 4]);
        let last = log.since(300);
        assert_eq!(last[0].bytes(), [0xF0, 1, 2]);
        assert_eq!(last[1].bytes(), [0xC0, 4]);
    }

    #[test]
    fn routes_round_trip_through_a_file() {
        let dir = std::env::temp_dir().join(format!("organcraft-routes-{}", std::process::id()));
        let path = dir.join("midi_inputs.json");
        let mut routes = InputRoutes::default();
        routes.set("Keys", Some(0), Route::Manual("Swell".into()));
        routes.set("Keys", Some(9), Route::Ignore);
        routes.set("Pedals", None, Route::Ignore);
        routes.save(&path).unwrap();
        let loaded = InputRoutes::load_or_default(&path);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(loaded, routes);
        routes.set("Pedals", None, Route::Plan);
        assert!(!routes.ports.contains_key("Pedals"));
    }

    #[test]
    fn a_changed_port_set_is_noticed_in_any_order() {
        let v = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert!(!ports_changed(&v(&["A", "B"]), &v(&["B", "A"])));
        assert!(ports_changed(&v(&["A"]), &v(&["A", "B"])));
        assert!(ports_changed(&v(&["A", "B"]), &v(&["B"])));
        assert!(ports_changed(&v(&["A", "A"]), &v(&["A"])));
        assert_eq!(
            port_changes(&v(&["A", "B"]), &v(&["B", "C"])),
            (v(&["C"]), v(&["A"]))
        );
    }
}
