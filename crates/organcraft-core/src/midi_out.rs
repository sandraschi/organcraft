//! MIDI output feedback for physical organ consoles (illuminated drawknobs, stop-action
//! magnets, piston LEDs, and swell-shoe indicators).
//!
//! Uses `midir::MidiOutput` to enumerate and connect to an OS MIDI output port. All encoding
//! helpers are pure functions tested without physical hardware.

use crate::midi_ready::{midi_answers, NO_ANSWER};
use crate::CoreError;
use std::collections::BTreeMap;

/// Where the messages go: the open port (or a test's list). False when a message was not taken.
type Sink = Box<dyn FnMut(&[u8]) -> bool + Send>;

/// Enumerate available OS MIDI output port names.
pub fn list_outputs() -> Vec<String> {
    if !midi_answers() {
        return Vec::new();
    }
    let Ok(out) = midir::MidiOutput::new("organcraft-out-scan") else {
        return Vec::new();
    };
    out.ports()
        .iter()
        .filter_map(|p| out.port_name(p).ok())
        .collect()
}

/// Encode stop state feedback: Note On (`0x90 | ch`, `index`, `127` if on else `0`).
pub fn encode_stop(channel: u8, index: usize, on: bool) -> Option<[u8; 3]> {
    if index >= 128 {
        return None;
    }
    Some([
        0x90 | (channel & 0x0F),
        index as u8,
        if on { 127 } else { 0 },
    ])
}

/// Encode coupler state feedback: CC `20 + index` (`0..32`).
pub fn encode_coupler(channel: u8, index: usize, on: bool) -> Option<[u8; 3]> {
    if index >= 32 {
        return None;
    }
    Some([
        0xB0 | (channel & 0x0F),
        20 + index as u8,
        if on { 127 } else { 0 },
    ])
}

/// Encode tremulant state feedback: CC `52 + index` (`0..16`).
pub fn encode_tremulant(channel: u8, index: usize, on: bool) -> Option<[u8; 3]> {
    if index >= 16 {
        return None;
    }
    Some([
        0xB0 | (channel & 0x0F),
        52 + index as u8,
        if on { 127 } else { 0 },
    ])
}

/// Encode console switch state feedback: CC `68 + index` (`0..32`).
pub fn encode_switch(channel: u8, index: usize, on: bool) -> Option<[u8; 3]> {
    if index >= 32 {
        return None;
    }
    Some([
        0xB0 | (channel & 0x0F),
        68 + index as u8,
        if on { 127 } else { 0 },
    ])
}

/// Encode enclosure (swell) position feedback: CC `11` for box 0, CC `12 + index - 1` for boxes
/// `1..9`, value `0..=127`.
pub fn encode_enclosure(channel: u8, index: usize, value: f32) -> Option<[u8; 3]> {
    if index >= 9 {
        return None;
    }
    let cc = if index == 0 { 11 } else { 11 + index as u8 };
    let val = (value.clamp(0.0, 1.0) * 127.0).round() as u8;
    Some([0xB0 | (channel & 0x0F), cc, val])
}

/// Encode General Cancel feedback: Program Change `0` (`0xC0 | ch`, `0`).
pub fn encode_general_cancel(channel: u8) -> [u8; 2] {
    [0xC0 | (channel & 0x0F), 0]
}

/// Active MIDI output connection and what the console's lamps show.
#[derive(Default)]
pub struct MidiOutFeedback {
    port_name: Option<String>,
    /// 0-based MIDI channel (`0..16`).
    channel: u8,
    conn: Option<Sink>,
    sent_count: u64,
    /// Last value sent per control (status byte and number), so only changes are sent.
    shown: BTreeMap<[u8; 2], u8>,
    /// Counts connects and disconnects: a thread that feeds an earlier connection stops.
    session: u64,
}

impl MidiOutFeedback {
    /// Currently selected output port name, if connected.
    pub fn port_name(&self) -> Option<&str> {
        self.port_name.as_deref()
    }

    /// 0-based MIDI feedback channel (`0..16`).
    pub const fn channel(&self) -> u8 {
        self.channel
    }

    /// Total MIDI messages sent since the engine started.
    pub const fn sent_count(&self) -> u64 {
        self.sent_count
    }

    /// True if an OS MIDI output connection is currently open.
    pub fn is_connected(&self) -> bool {
        self.conn.is_some()
    }

    /// Connect to an OS MIDI output port by exact or substring name on `channel` (`0..16`).
    pub fn connect(&mut self, port_name: &str, channel: u8) -> Result<String, CoreError> {
        if !midi_answers() {
            return Err(CoreError::Unsupported(NO_ANSWER.to_owned()));
        }
        let out = midir::MidiOutput::new("organcraft-out")
            .map_err(|e| CoreError::Audio(format!("could not open MIDI output: {e}")))?;
        let ports = out.ports();
        let needle = port_name.trim();
        let mut exact = None;
        let mut partial = None;
        for p in &ports {
            let Ok(name) = out.port_name(p) else {
                continue;
            };
            if name.eq_ignore_ascii_case(needle) {
                exact = Some((p.clone(), name));
                break;
            }
            if partial.is_none()
                && name
                    .to_ascii_lowercase()
                    .contains(&needle.to_ascii_lowercase())
            {
                partial = Some((p.clone(), name));
            }
        }
        let Some((port, resolved_name)) = exact.or(partial) else {
            return Err(CoreError::BadParams(format!(
                "no MIDI output port matching '{needle}'"
            )));
        };
        let mut conn = out.connect(&port, "organcraft-feedback").map_err(|e| {
            CoreError::Audio(format!("could not connect to '{resolved_name}': {e}"))
        })?;
        self.open(
            &resolved_name,
            channel,
            Box::new(move |bytes| conn.send(bytes).is_ok()),
        );
        Ok(resolved_name)
    }

    /// Send to `sink` from now on, starting with nothing shown.
    pub(crate) fn open(&mut self, name: &str, channel: u8, sink: Sink) {
        self.disconnect();
        self.conn = Some(sink);
        self.port_name = Some(name.to_owned());
        self.channel = channel & 0x0F;
    }

    /// Changes with every connect and disconnect.
    pub(crate) const fn session(&self) -> u64 {
        self.session
    }

    /// Bring the lamps to `state`: sends what differs from what they show, and turns off lamps
    /// that `state` no longer has (another organ was loaded).
    pub(crate) fn show(&mut self, state: &[[u8; 3]]) {
        let new: BTreeMap<[u8; 2], u8> = state.iter().map(|m| ([m[0], m[1]], m[2])).collect();
        let gone: Vec<[u8; 2]> = self
            .shown
            .iter()
            .filter(|(k, v)| **v > 0 && !new.contains_key(*k))
            .map(|(k, _)| *k)
            .collect();
        for k in gone {
            if self.send(&[k[0], k[1], 0]) {
                self.shown.insert(k, 0);
            }
        }
        for (k, v) in new {
            if self.shown.get(&k) != Some(&v) && self.send(&[k[0], k[1], v]) {
                self.shown.insert(k, v);
            }
        }
    }

    /// Disconnect any active MIDI output port.
    pub fn disconnect(&mut self) {
        self.conn = None;
        self.port_name = None;
        self.shown.clear();
        self.session += 1;
    }

    /// Send raw MIDI bytes to the connected output port. False when disconnected or refused.
    pub fn send(&mut self, bytes: &[u8]) -> bool {
        let sent = self.conn.as_mut().is_some_and(|sink| sink(bytes));
        self.sent_count += u64::from(sent);
        sent
    }

    /// Set feedback channel (`0..16`) without reconnecting.
    pub fn set_channel(&mut self, channel: u8) {
        self.channel = channel & 0x0F;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_console_controls_as_standard_midi_feedback() {
        assert_eq!(encode_stop(0, 5, true), Some([0x90, 5, 127]));
        assert_eq!(encode_stop(2, 5, false), Some([0x92, 5, 0]));
        assert_eq!(encode_stop(0, 128, true), None);

        assert_eq!(encode_coupler(1, 0, true), Some([0xB1, 20, 127]));
        assert_eq!(encode_tremulant(0, 1, true), Some([0xB0, 53, 127]));
        assert_eq!(encode_switch(0, 2, false), Some([0xB0, 70, 0]));

        assert_eq!(encode_enclosure(0, 0, 1.0), Some([0xB0, 11, 127]));
        assert_eq!(encode_enclosure(0, 0, 0.0), Some([0xB0, 11, 0]));
        assert_eq!(encode_enclosure(3, 1, 0.5), Some([0xB3, 12, 64]));

        assert_eq!(encode_general_cancel(4), [0xC4, 0]);
    }
}
