//! Standard MIDI files read into timed note events, one voice per (track, channel), with the
//! tempo map applied. Velocity is ignored: an organ key is on or off.

use crate::CoreError;
use midly::{MetaMessage, MidiMessage, Smf, Timing, TrackEventKind};
use serde::Serialize;

/// One line of music in the file: the notes of one channel on one track.
#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Voice {
    pub track: usize,
    pub channel: u8,
    /// Track name from the file, if it has one.
    pub name: String,
    pub notes: usize,
    pub lowest: u8,
    pub highest: u8,
    pub mean: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NoteEvent {
    pub at_us: u64,
    /// Index into `Piece::voices`.
    pub voice: usize,
    pub key: u8,
    pub on: bool,
}

#[derive(Debug, Clone)]
pub struct Piece {
    pub voices: Vec<Voice>,
    /// Sorted by time; at equal times releases come before presses, so a repeated note is
    /// released and struck again instead of being swallowed.
    pub events: Vec<NoteEvent>,
    pub duration_us: u64,
}

impl Piece {
    pub fn seconds(&self) -> f64 {
        self.duration_us as f64 / 1_000_000.0
    }
}

fn bad(e: impl std::fmt::Display) -> CoreError {
    CoreError::Unsupported(format!("MIDI file: {e}"))
}

/// Parse a standard MIDI file (format 0, 1 or 2).
pub fn parse(bytes: &[u8]) -> Result<Piece, CoreError> {
    let smf = Smf::parse(bytes).map_err(bad)?;
    let per_tick_scale: Option<u64> = match smf.header.timing {
        Timing::Metrical(tpq) => {
            if tpq.as_int() == 0 {
                return Err(bad("zero ticks per quarter note"));
            }
            None
        }
        Timing::Timecode(fps, sub) => {
            // Ticks are a fixed fraction of a second.
            let ticks_per_second = (fps.as_f32() * f32::from(sub)).round() as u64;
            if ticks_per_second == 0 {
                return Err(bad("zero ticks per second"));
            }
            Some(1_000_000 / ticks_per_second.max(1))
        }
    };
    let tpq = match smf.header.timing {
        Timing::Metrical(t) => u64::from(t.as_int()),
        Timing::Timecode(..) => 1,
    };

    // Tempo map from every track: (tick, microseconds per quarter note).
    let mut tempos: Vec<(u64, u64)> = Vec::new();
    for track in &smf.tracks {
        let mut tick = 0u64;
        for ev in track {
            tick += u64::from(ev.delta.as_int());
            if let TrackEventKind::Meta(MetaMessage::Tempo(t)) = ev.kind {
                tempos.push((tick, u64::from(t.as_int())));
            }
        }
    }
    tempos.sort_by_key(|t| t.0);
    if tempos.first().is_none_or(|t| t.0 != 0) {
        tempos.insert(0, (0, 500_000));
    }
    // Precompute the time at each tempo change.
    let mut segments: Vec<(u64, u64, u64)> = Vec::with_capacity(tempos.len()); // (tick, us, us/qn)
    let mut us = 0u64;
    for (i, (tick, upq)) in tempos.iter().enumerate() {
        if i > 0 {
            let (ptick, _, pupq) = segments[i - 1];
            us += (tick - ptick) * pupq / tpq.max(1);
        }
        segments.push((*tick, us, *upq));
    }
    let to_us = |tick: u64| -> u64 {
        if let Some(per_tick) = per_tick_scale {
            return tick * per_tick;
        }
        let i = segments.partition_point(|s| s.0 <= tick).saturating_sub(1);
        let (stick, sus, upq) = segments[i];
        sus + (tick - stick) * upq / tpq.max(1)
    };

    let mut voices: Vec<Voice> = Vec::new();
    let mut index: std::collections::HashMap<(usize, u8), usize> = std::collections::HashMap::new();
    let mut events = Vec::new();
    let mut sums: Vec<u64> = Vec::new();
    // Keys that are down, by voice and key: how often, how many of these presses were at the
    // time of the last one, and that time.
    let mut down: std::collections::BTreeMap<(usize, u8), (u32, u32, u64)> = Default::default();
    let mut end_us = 0u64;
    for (ti, track) in smf.tracks.iter().enumerate() {
        let mut tick = 0u64;
        let mut name = String::new();
        for ev in track {
            tick += u64::from(ev.delta.as_int());
            match ev.kind {
                TrackEventKind::Meta(MetaMessage::TrackName(n)) => {
                    name = String::from_utf8_lossy(n).trim().to_owned();
                }
                TrackEventKind::Midi { channel, message } => {
                    let (key, on) = match message {
                        MidiMessage::NoteOn { key, vel } => (key.as_int(), vel.as_int() > 0),
                        MidiMessage::NoteOff { key, .. } => (key.as_int(), false),
                        _ => continue,
                    };
                    let ch = channel.as_int();
                    let v = *index.entry((ti, ch)).or_insert_with(|| {
                        voices.push(Voice {
                            track: ti,
                            channel: ch,
                            name: name.clone(),
                            notes: 0,
                            lowest: 127,
                            highest: 0,
                            mean: 0.0,
                        });
                        sums.push(0);
                        voices.len() - 1
                    });
                    if on {
                        let voice = &mut voices[v];
                        voice.notes += 1;
                        voice.lowest = voice.lowest.min(key);
                        voice.highest = voice.highest.max(key);
                        sums[v] += u64::from(key);
                    }
                    let mut at_us = to_us(tick);
                    let (count, fresh, since) = down.entry((v, key)).or_insert((0, 0, at_us));
                    if *since != at_us {
                        *fresh = 0;
                    }
                    if on {
                        (*count, *fresh, *since) = (*count + 1, *fresh + 1, at_us);
                    } else {
                        // A note without length: its release must not sort before its press.
                        if *count > 0 && *count == *fresh {
                            at_us += 1;
                            *fresh -= 1;
                        }
                        *count = count.saturating_sub(1);
                    }
                    events.push(NoteEvent {
                        at_us,
                        voice: v,
                        key,
                        on,
                    });
                }
                _ => {}
            }
        }
        end_us = end_us.max(to_us(tick));
    }
    // A note that is never released ends with the piece.
    for ((voice, key), (count, _, since)) in down {
        events.extend((0..count).map(|_| NoteEvent {
            at_us: end_us.max(since + 1),
            voice,
            key,
            on: false,
        }));
    }
    for (v, sum) in voices.iter_mut().zip(&sums) {
        if v.notes > 0 {
            v.mean = *sum as f32 / v.notes as f32;
        }
    }
    // Voices that never sound (only note-offs) are dropped from consideration but kept in place.
    events.sort_by_key(|e| (e.at_us, e.on, e.voice, e.key));
    let duration_us = events.last().map_or(0, |e| e.at_us);
    if voices.iter().all(|v| v.notes == 0) {
        return Err(bad("no notes in the file"));
    }
    Ok(Piece {
        voices,
        events,
        duration_us,
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use midly::num::{u15, u24, u28, u4, u7};
    use midly::{Format, Header, TrackEvent};

    fn on(delta: u32, ch: u8, key: u8) -> TrackEvent<'static> {
        TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(ch),
                message: MidiMessage::NoteOn {
                    key: u7::new(key),
                    vel: u7::new(90),
                },
            },
        }
    }

    fn off(delta: u32, ch: u8, key: u8) -> TrackEvent<'static> {
        TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Midi {
                channel: u4::new(ch),
                message: MidiMessage::NoteOff {
                    key: u7::new(key),
                    vel: u7::new(0),
                },
            },
        }
    }

    fn meta(delta: u32, m: MetaMessage<'static>) -> TrackEvent<'static> {
        TrackEvent {
            delta: u28::new(delta),
            kind: TrackEventKind::Meta(m),
        }
    }

    /// A three-staff organ piece: right hand, left hand, pedal, one bar at 120 then 60 bpm.
    pub(crate) fn organ_trio() -> Vec<u8> {
        let mut smf = Smf::new(Header::new(
            Format::Parallel,
            Timing::Metrical(u15::new(480)),
        ));
        smf.tracks.push(vec![
            meta(0, MetaMessage::Tempo(u24::new(500_000))),
            meta(960, MetaMessage::Tempo(u24::new(1_000_000))),
            meta(0, MetaMessage::EndOfTrack),
        ]);
        smf.tracks.push(vec![
            meta(0, MetaMessage::TrackName(b"Manual I")),
            on(0, 0, 72),
            off(480, 0, 72),
            on(0, 0, 76),
            off(960, 0, 76),
            meta(0, MetaMessage::EndOfTrack),
        ]);
        smf.tracks.push(vec![
            meta(0, MetaMessage::TrackName(b"Manual II")),
            on(0, 1, 60),
            off(1440, 1, 60),
            meta(0, MetaMessage::EndOfTrack),
        ]);
        smf.tracks.push(vec![
            meta(0, MetaMessage::TrackName(b"Pedal")),
            on(0, 2, 36),
            off(1440, 2, 36),
            meta(0, MetaMessage::EndOfTrack),
        ]);
        let mut out = Vec::new();
        smf.write_std(&mut out).unwrap();
        out
    }

    #[test]
    fn voices_times_and_tempo_changes_are_read() {
        let p = parse(&organ_trio()).unwrap();
        assert_eq!(p.voices.len(), 3);
        assert_eq!(p.voices[2].name, "Pedal");
        assert_eq!((p.voices[0].lowest, p.voices[0].highest), (72, 76));
        // Tick 480 at 120 bpm is 0.5 s; tick 1440 is 2 beats at 120 (1 s) then 1 beat at 60 (1 s).
        let e76 = p.events.iter().find(|e| e.key == 76 && e.on).unwrap();
        assert_eq!(e76.at_us, 500_000);
        assert_eq!(p.duration_us, 2_000_000);
        // At 0.5 s the release of 72 comes before the press of 76.
        let i_off = p.events.iter().position(|e| e.key == 72 && !e.on).unwrap();
        let i_on = p.events.iter().position(|e| e.key == 76 && e.on).unwrap();
        assert!(i_off < i_on);
    }

    #[test]
    fn every_key_that_goes_down_comes_up_again() {
        let mut smf = Smf::new(Header::new(
            Format::SingleTrack,
            Timing::Metrical(u15::new(96)),
        ));
        smf.tracks.push(vec![
            on(0, 0, 60), // never released
            on(0, 0, 64),
            off(0, 0, 64), // no length
            on(96, 0, 67),
            on(0, 0, 67), // twice, still no length
            off(0, 0, 67),
            off(0, 0, 67),
            meta(96, MetaMessage::EndOfTrack),
        ]);
        let mut out = Vec::new();
        smf.write_std(&mut out).unwrap();
        let p = parse(&out).unwrap();
        for key in [60, 64, 67] {
            let mut held = 0;
            for e in p.events.iter().filter(|e| e.key == key) {
                held += if e.on { 1 } else { -1 };
                assert!(held >= 0, "{key} is released before it is pressed");
            }
            assert_eq!(held, 0, "{key}");
        }
        assert_eq!(p.duration_us, 1_000_000, "the open note lasts to the end");
    }

    #[test]
    fn garbage_and_empty_files_are_errors() {
        assert!(parse(b"not midi").is_err());
        let mut smf = Smf::new(Header::new(
            Format::SingleTrack,
            Timing::Metrical(u15::new(96)),
        ));
        smf.tracks.push(vec![meta(0, MetaMessage::EndOfTrack)]);
        let mut out = Vec::new();
        smf.write_std(&mut out).unwrap();
        assert!(parse(&out).is_err());
    }
}
