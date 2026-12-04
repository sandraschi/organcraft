//! Built-in playable Bach themes and motifs synthesized as Standard MIDI Files.
//!
//! Designed for instant offline demonstration (and for *Gespraech mit Bach* in
//! *Am Spieltisch* mode): each entry produces a valid Format 1 MIDI byte buffer
//! with a manual voice and a pedal bass voice so [`crate::arrange`] maps it onto
//! any loaded organ and [`crate::player::Player`] handles playback, tempo, and
//! immediate stopping.

use serde::Serialize;

/// Metadata for one built-in playable melody excerpt.
#[derive(Debug, Clone, Serialize)]
pub struct MelodyInfo {
    /// Stable identifier passed to `melody.play`.
    pub id: &'static str,
    /// Human-readable title.
    pub title: &'static str,
    /// Bach-Werke-Verzeichnis catalogue number.
    pub bwv: &'static str,
    /// Short musical and historical description.
    pub description: &'static str,
    /// Default playback tempo in quarter-notes per minute.
    pub default_bpm: u16,
    /// Suggested registration preset id (`plenum`, `festive`, `foundations`, `soft`, `solo_reed`, `grand_choeur`).
    pub suggested_preset: &'static str,
}

/// One note event in quarter-note beats (units of 1/12th of a quarter note = 40 ticks at 480 TPQN).
///
/// Using 12 subdivisions per quarter note represents straight 16ths (3), 8ths (6),
/// dotted 8ths (9), quarters (12), halves (24), and triplet 8ths (4) with exact integer ticks.
#[derive(Debug, Clone, Copy)]
struct NoteEvent {
    /// Start time in 1/12th-beat units.
    start: u32,
    /// Duration in 1/12th-beat units.
    dur: u32,
    /// MIDI note number (60 = C4).
    pitch: u8,
}

const TICKS_PER_QUARTER: u16 = 480;
const TICKS_PER_UNIT: u32 = 40; // 480 / 12

const CATALOG: &[MelodyInfo] = &[
    MelodyInfo {
        id: "brandenburg_3",
        title: "Brandenburg Concerto No. 3 in G major (I. Allegro)",
        bwv: "BWV 1048",
        description: "The driving three-note opening string motif from Coethen (1721), arranged for organ plenum.",
        default_bpm: 108,
        suggested_preset: "plenum",
    },
    MelodyInfo {
        id: "brandenburg_2",
        title: "Brandenburg Concerto No. 2 in F major (I. Allegro)",
        bwv: "BWV 1047",
        description: "Bright, joyful opening theme originally for clarino trumpet, oboe, recorder, and solo violin.",
        default_bpm: 104,
        suggested_preset: "festive",
    },
    MelodyInfo {
        id: "brandenburg_4",
        title: "Brandenburg Concerto No. 4 in G major (I. Allegro)",
        bwv: "BWV 1049",
        description: "Sparkling triple-time opening motif for two recorders and solo violin.",
        default_bpm: 116,
        suggested_preset: "foundations",
    },
    MelodyInfo {
        id: "brandenburg_5",
        title: "Brandenburg Concerto No. 5 in D major (I. Allegro)",
        bwv: "BWV 1050",
        description: "Energetic concertante opening from the concerto famous for its solo harpsichord cadenza.",
        default_bpm: 112,
        suggested_preset: "plenum",
    },
    MelodyInfo {
        id: "air_bwv1068",
        title: "Air from Orchestral Suite No. 3 in D major",
        bwv: "BWV 1068",
        description: "Soaring sustained melody over the iconic walking octave bass.",
        default_bpm: 56,
        suggested_preset: "soft",
    },
    MelodyInfo {
        id: "jesu_joy",
        title: "Jesu, Joy of Man's Desiring (Cantata 147)",
        bwv: "BWV 147",
        description: "Flowing pastoral triplet arabesque in G major from Herz und Mund und Tat und Leben.",
        default_bpm: 84,
        suggested_preset: "foundations",
    },
    MelodyInfo {
        id: "wachet_auf",
        title: "Wachet auf, ruft uns die Stimme (Schuebler Chorale)",
        bwv: "BWV 645",
        description: "Joyous syncopated ritornello in E-flat major over a striding pedal bass.",
        default_bpm: 84,
        suggested_preset: "solo_reed",
    },
    MelodyInfo {
        id: "wtc_c_major",
        title: "Prelude No. 1 in C major (Well-Tempered Clavier I)",
        bwv: "BWV 846",
        description: "Opening crystalline arpeggiated harmonies from Coethen (1722).",
        default_bpm: 76,
        suggested_preset: "soft",
    },
    MelodyInfo {
        id: "bach_motif",
        title: "The B-A-C-H Cipher (Art of Fugue)",
        bwv: "BWV 1080",
        description: "Bach's musical signature Bb-A-C-B natural stated clearly and answered in counterpoint.",
        default_bpm: 64,
        suggested_preset: "plenum",
    },
    MelodyInfo {
        id: "toccata_565",
        title: "Toccata in D minor (Opening)",
        bwv: "BWV 565",
        description: "The unmistakable dramatic mordent, cascading descent, and thunderous D-minor pedal.",
        default_bpm: 76,
        suggested_preset: "grand_choeur",
    },
];

/// Every built-in playable melody excerpt.
pub fn all() -> &'static [MelodyInfo] {
    CATALOG
}

/// Look up one melody's metadata by id.
pub fn get(id: &str) -> Option<&'static MelodyInfo> {
    CATALOG.iter().find(|m| m.id == id)
}

/// Synthesize a valid Standard MIDI File (Format 1) for the named melody.
///
/// Returns `None` if `id` is unknown. `bpm_override` clamps to `30..=240`.
pub fn to_midi_bytes(id: &str, bpm_override: Option<u16>) -> Option<Vec<u8>> {
    let info = get(id)?;
    let bpm = bpm_override.unwrap_or(info.default_bpm).clamp(30, 240);
    let (manual, pedal) = score(id)?;
    Some(encode_smf(bpm, &manual, &pedal))
}

/// Helper to build a sequential monophonic line from `(pitch_or_0_for_rest, duration_in_12ths)`.
fn seq(items: &[(u8, u32)]) -> Vec<NoteEvent> {
    let mut out = Vec::with_capacity(items.len());
    let mut t = 0u32;
    for &(pitch, dur) in items {
        if pitch > 0 && dur > 0 {
            let sounding = dur.saturating_sub(1).max(1);
            out.push(NoteEvent {
                start: t,
                dur: sounding,
                pitch,
            });
        }
        t += dur;
    }
    out
}

/// Helper to build sustained chords from `(start, dur, &[pitches])`.
fn chords(items: &[(u32, u32, &[u8])]) -> Vec<NoteEvent> {
    let mut out = Vec::new();
    for &(start, dur, pitches) in items {
        let sounding = dur.saturating_sub(1).max(1);
        for &pitch in pitches {
            out.push(NoteEvent {
                start,
                dur: sounding,
                pitch,
            });
        }
    }
    out
}

fn score(id: &str) -> Option<(Vec<NoteEvent>, Vec<NoteEvent>)> {
    match id {
        // Brandenburg Concerto No. 3 in G major, BWV 1048 (opening Allegro)
        "brandenburg_3" => {
            // 16th = 3, 8th = 6, quarter = 12
            let manual = seq(&[
                // Pickup: G4-F#4-G4
                (67, 3),
                (66, 3),
                (67, 6),
                // Bar 1: D4 B4-A4-B4 | G4-F#4-G4 D4 G4-F#4-G4 B4-A4-B4
                (62, 6),
                (71, 3),
                (69, 3),
                (71, 6),
                (67, 3),
                (66, 3),
                (67, 6),
                (62, 6),
                (67, 3),
                (66, 3),
                (67, 6),
                (71, 3),
                (69, 3),
                // Bar 2: B4 G4-F#4-G4 D5-C5-D5 | B4-A4-B4 G4 B4-A4-B4 D5-C5-D5
                (71, 6),
                (67, 3),
                (66, 3),
                (67, 6),
                (74, 3),
                (72, 3),
                (74, 6),
                (71, 3),
                (69, 3),
                (71, 6),
                (67, 6),
                (71, 3),
                (69, 3),
                // Bar 3: E5-D5-C5-B4 A4-G4-F#4-G4 | A4-B4-C5-A4 B4-G4-A4-F#4
                (76, 3),
                (74, 3),
                (72, 3),
                (71, 3),
                (69, 3),
                (67, 3),
                (66, 3),
                (67, 3),
                (69, 3),
                (71, 3),
                (72, 3),
                (69, 3),
                (71, 3),
                (67, 3),
                (69, 3),
                (66, 3),
                // Cadence to G major
                (67, 6),
                (71, 6),
                (74, 6),
                (79, 18),
            ]);
            let pedal = seq(&[
                (0, 12),
                (43, 12),
                (43, 12),
                (43, 12),
                (43, 12),
                (43, 12),
                (47, 12),
                (50, 12),
                (43, 12),
                (48, 12),
                (45, 12),
                (50, 12),
                (50, 12),
                (43, 12),
                (50, 6),
                (43, 18),
            ]);
            Some((manual, pedal))
        }

        // Brandenburg Concerto No. 2 in F major, BWV 1047 (opening Allegro)
        "brandenburg_2" => {
            let manual = seq(&[
                // Pickup C5
                (72, 6),
                // Bar 1: F5 A4 C5 F5 | A5 G5 F5 E5 F5 C5
                (77, 6),
                (69, 6),
                (72, 6),
                (77, 6),
                (81, 3),
                (79, 3),
                (77, 3),
                (76, 3),
                (77, 6),
                (72, 6),
                // Bar 2: D5 Bb4 D5 F5 | E5 D5 C5 Bb4 A4 C5
                (74, 6),
                (70, 6),
                (74, 6),
                (77, 6),
                (76, 3),
                (74, 3),
                (72, 3),
                (70, 3),
                (69, 6),
                (72, 6),
                // Bar 3: F5 E5 F5 G5 A5 F5 | G5 F5 E5 D5 C5 E5
                (77, 6),
                (76, 3),
                (77, 3),
                (79, 6),
                (81, 3),
                (77, 3),
                (79, 3),
                (77, 3),
                (76, 3),
                (74, 3),
                (72, 6),
                (76, 6),
                // Cadence F5
                (77, 6),
                (72, 6),
                (69, 6),
                (77, 18),
            ]);
            let pedal = seq(&[
                (0, 6),
                (41, 12),
                (45, 12),
                (48, 12),
                (41, 12),
                (46, 12),
                (46, 12),
                (48, 12),
                (41, 12),
                (41, 12),
                (45, 12),
                (48, 12),
                (48, 12),
                (41, 12),
                (48, 6),
                (41, 18),
            ]);
            Some((manual, pedal))
        }

        // Brandenburg Concerto No. 4 in G major, BWV 1049 (opening Allegro in 3/8)
        "brandenburg_4" => {
            let manual = seq(&[
                // Sparkling arpeggiated 3/8 bars (6 units = eighth)
                (71, 6),
                (67, 6),
                (74, 6),
                (71, 6),
                (79, 6),
                (74, 6),
                (72, 6),
                (69, 6),
                (66, 6),
                (69, 6),
                (74, 6),
                (72, 6),
                (71, 6),
                (67, 6),
                (74, 6),
                (71, 6),
                (79, 6),
                (74, 6),
                (76, 6),
                (74, 6),
                (72, 6),
                (71, 6),
                (69, 6),
                (67, 6),
                (69, 6),
                (71, 6),
                (72, 6),
                (74, 6),
                (66, 6),
                (69, 6),
                (67, 18),
            ]);
            let pedal = seq(&[
                (43, 18),
                (43, 18),
                (50, 18),
                (50, 18),
                (43, 18),
                (47, 18),
                (48, 18),
                (43, 18),
                (45, 18),
                (50, 18),
                (43, 18),
            ]);
            Some((manual, pedal))
        }

        // Brandenburg Concerto No. 5 in D major, BWV 1050 (opening Allegro)
        "brandenburg_5" => {
            let manual = seq(&[
                // Driving D major triad motor
                (74, 6),
                (78, 3),
                (81, 3),
                (74, 6),
                (78, 3),
                (81, 3),
                (79, 6),
                (83, 3),
                (86, 3),
                (79, 6),
                (83, 3),
                (86, 3),
                (76, 6),
                (79, 3),
                (83, 3),
                (76, 6),
                (79, 3),
                (83, 3),
                (81, 3),
                (79, 3),
                (78, 3),
                (76, 3),
                (74, 6),
                (78, 6),
                (79, 3),
                (78, 3),
                (76, 3),
                (74, 3),
                (73, 6),
                (76, 6),
                (74, 6),
                (78, 6),
                (81, 6),
                (74, 18),
            ]);
            let pedal = seq(&[
                (38, 12),
                (42, 12),
                (43, 12),
                (47, 12),
                (40, 12),
                (43, 12),
                (45, 12),
                (50, 12),
                (43, 12),
                (45, 12),
                (38, 12),
                (45, 6),
                (38, 18),
            ]);
            Some((manual, pedal))
        }

        // Air from Orchestral Suite No. 3 in D major, BWV 1068
        "air_bwv1068" => {
            let manual = seq(&[
                // Bar 1: long F#5 (whole note = 48)
                (78, 48),
                // Bar 2: F#5 -> G5-F#5-E5-D5-C#5-B4
                (78, 6),
                (79, 3),
                (78, 3),
                (76, 6),
                (74, 6),
                (73, 12),
                (71, 12),
                // Bar 3: B4 -> G5 (dotted quarter), F#5-E5-D5-C#5
                (79, 18),
                (78, 6),
                (76, 12),
                (74, 6),
                (73, 6),
                // Bar 4: D5 -> E5 -> F#5 -> E5 -> D5
                (74, 12),
                (76, 12),
                (78, 12),
                (76, 12),
                (74, 24),
            ]);
            let pedal = seq(&[
                // Iconic walking octave bass: D3-D2 C#3-C#2 B2-B1 A2-A1 ...
                (50, 6),
                (38, 6),
                (49, 6),
                (37, 6),
                (47, 6),
                (35, 6),
                (45, 6),
                (33, 6),
                (43, 6),
                (31, 6),
                (42, 6),
                (30, 6),
                (40, 6),
                (28, 6),
                (45, 6),
                (33, 6),
                (43, 6),
                (31, 6),
                (45, 6),
                (33, 6),
                (47, 6),
                (35, 6),
                (45, 6),
                (33, 6),
                (50, 6),
                (38, 6),
                (43, 6),
                (31, 6),
                (45, 6),
                (33, 6),
                (45, 6),
                (33, 6),
                (38, 24),
            ]);
            Some((manual, pedal))
        }

        // Jesu, Joy of Man's Desiring, BWV 147 (triplet 8ths = 4 units each)
        "jesu_joy" => {
            let manual = seq(&[
                // Bar 1: G4-A4-B4 | D5-C5-C5 | E5-D5-D5
                (67, 4),
                (69, 4),
                (71, 4),
                (74, 4),
                (72, 4),
                (72, 4),
                (76, 4),
                (74, 4),
                (74, 4),
                // Bar 2: G5-F#5-G5 | D5-B4-G4 | A4-B4-C5
                (79, 4),
                (78, 4),
                (79, 4),
                (74, 4),
                (71, 4),
                (67, 4),
                (69, 4),
                (71, 4),
                (72, 4),
                // Bar 3: D5-E5-D5 | C5-B4-A4 | B4-G4-F#4
                (74, 4),
                (76, 4),
                (74, 4),
                (72, 4),
                (71, 4),
                (69, 4),
                (71, 4),
                (67, 4),
                (66, 4),
                // Bar 4: G4-B4-D5 | G5-D5-B4 | G4 (dotted half)
                (67, 4),
                (71, 4),
                (74, 4),
                (79, 4),
                (74, 4),
                (71, 4),
                (67, 16),
            ]);
            let pedal = seq(&[
                (43, 12),
                (48, 12),
                (50, 12),
                (43, 12),
                (47, 12),
                (48, 12),
                (50, 12),
                (45, 12),
                (43, 12),
                (43, 12),
                (50, 12),
                (43, 16),
            ]);
            Some((manual, pedal))
        }

        // Wachet auf, ruft uns die Stimme, BWV 645 (Eb major)
        "wachet_auf" => {
            let manual = seq(&[
                // Pickup Eb5-G5-Bb5
                (75, 6),
                (79, 6),
                (82, 6),
                // Syncopated ritornello
                (82, 12),
                (82, 6),
                (84, 3),
                (82, 3),
                (80, 6),
                (79, 6),
                (77, 6),
                (79, 3),
                (80, 3),
                (79, 6),
                (77, 6),
                (75, 6),
                (77, 6),
                (79, 6),
                (80, 6),
                (82, 12),
                (79, 6),
                (75, 6),
                (77, 6),
                (79, 6),
                (77, 6),
                (75, 18),
            ]);
            let pedal = seq(&[
                (0, 18),
                (39, 12),
                (43, 12),
                (46, 12),
                (44, 12),
                (43, 12),
                (41, 12),
                (39, 12),
                (44, 12),
                (46, 12),
                (39, 12),
                (46, 12),
                (39, 18),
            ]);
            Some((manual, pedal))
        }

        // Prelude No. 1 in C major, BWV 846 (WTC I)
        "wtc_c_major" => {
            let mut manual = Vec::new();
            // 4 iconic opening bars, each pattern repeated twice in 16ths (3 units)
            let bars: &[([u8; 5], u8)] = &[
                ([60, 64, 67, 72, 76], 48), // C major
                ([60, 62, 69, 74, 77], 48), // Dm7/C
                ([59, 62, 67, 74, 77], 47), // G7/B
                ([60, 64, 67, 72, 76], 48), // C major
            ];
            let mut pedal = Vec::new();
            let mut t = 0u32;
            for &(n, bass) in bars {
                pedal.push(NoteEvent {
                    start: t,
                    dur: 46,
                    pitch: bass,
                });
                for rep in 0..2u32 {
                    let base = t + rep * 24;
                    let pat = [n[0], n[1], n[2], n[3], n[4], n[2], n[3], n[4]];
                    for (i, &p) in pat.iter().enumerate() {
                        manual.push(NoteEvent {
                            start: base + (i as u32) * 3,
                            dur: 3,
                            pitch: p,
                        });
                    }
                }
                t += 48;
            }
            // Final C major chord
            manual.extend(chords(&[(t, 24, &[60, 64, 67, 72])]));
            pedal.push(NoteEvent {
                start: t,
                dur: 24,
                pitch: 48,
            });
            Some((manual, pedal))
        }

        // The B-A-C-H Cipher (Art of Fugue, BWV 1080)
        "bach_motif" => {
            // Solo statement: Bb4 (70) - A4 (69) - C5 (72) - B4 (71), then harmonized four-part cadence
            let mut manual = seq(&[(70, 24), (69, 24), (72, 24), (71, 24)]);
            manual.extend(chords(&[
                (96, 18, &[62, 67, 70]),      // Gm
                (114, 18, &[61, 67, 69]),     // A7
                (132, 18, &[60, 66, 72]),     // D7/C
                (150, 18, &[62, 67, 71]),     // G
                (168, 12, &[64, 67, 73]),     // A7
                (180, 36, &[62, 66, 69, 74]), // D major Picardy cadence
            ]));
            let pedal = seq(&[
                (0, 96),
                (43, 18),
                (45, 18),
                (48, 18),
                (47, 18),
                (45, 12),
                (38, 36),
            ]);
            Some((manual, pedal))
        }

        // Toccata in D minor, BWV 565 (Opening)
        "toccata_565" => {
            let mut manual = seq(&[
                // Mordent A5-G5-A5 (hold), then G5-F5-E5-D5-C#5-D5
                (81, 3),
                (79, 3),
                (81, 24),
                (79, 3),
                (77, 3),
                (76, 3),
                (74, 3),
                (73, 6),
                (74, 24),
                // Octave lower answer: A4-G4-A4 (hold), then G4-F4-E4-D4-C#4-D4
                (69, 3),
                (67, 3),
                (69, 24),
                (67, 3),
                (65, 3),
                (64, 3),
                (62, 3),
                (61, 6),
                (62, 24),
            ]);
            // Dramatic diminished-7th arpeggio resolving to D minor chord (starts at 144)
            manual.extend(chords(&[
                (144, 36, &[61]),
                (150, 30, &[64]),
                (156, 24, &[67]),
                (162, 18, &[70]),
                (168, 12, &[73]),
                (180, 36, &[62, 65, 69, 74]),
            ]));
            let pedal = seq(&[(0, 144), (38, 36), (38, 36)]);
            Some((manual, pedal))
        }

        _ => None,
    }
}

fn push_vlq(out: &mut Vec<u8>, mut v: u32) {
    let mut buf = [0u8; 5];
    let mut n = 0usize;
    buf[n] = (v & 0x7F) as u8;
    n += 1;
    v >>= 7;
    while v > 0 {
        buf[n] = ((v & 0x7F) as u8) | 0x80;
        n += 1;
        v >>= 7;
    }
    for i in (0..n).rev() {
        out.push(buf[i]);
    }
}

fn wrap_track(body: &[u8]) -> Vec<u8> {
    let mut trk = Vec::with_capacity(8 + body.len());
    trk.extend_from_slice(b"MTrk");
    trk.extend_from_slice(&(body.len() as u32).to_be_bytes());
    trk.extend_from_slice(body);
    trk
}

fn encode_note_track(name: &str, channel: u8, notes: &[NoteEvent]) -> Vec<u8> {
    let mut body = Vec::new();
    // Meta: Track Name (0xFF 0x03)
    body.push(0x00);
    body.push(0xFF);
    body.push(0x03);
    push_vlq(&mut body, name.len() as u32);
    body.extend_from_slice(name.as_bytes());

    // Flatten into (tick, is_on, pitch) so note-offs precede note-ons at the same tick.
    let mut raw: Vec<(u32, bool, u8)> = Vec::with_capacity(notes.len() * 2);
    for n in notes {
        let on_tick = n.start.saturating_mul(TICKS_PER_UNIT);
        let off_tick = n.start.saturating_add(n.dur).saturating_mul(TICKS_PER_UNIT);
        raw.push((on_tick, true, n.pitch));
        raw.push((off_tick, false, n.pitch));
    }
    raw.sort_by_key(|&(tick, is_on, pitch)| (tick, is_on, pitch));

    let ch = channel & 0x0F;
    let mut prev_tick = 0u32;
    for (tick, is_on, pitch) in raw {
        let delta = tick.saturating_sub(prev_tick);
        prev_tick = tick;
        push_vlq(&mut body, delta);
        let status = if is_on { 0x90 | ch } else { 0x80 | ch };
        let vel = if is_on { 96 } else { 0 };
        body.push(status);
        body.push(pitch & 0x7F);
        body.push(vel);
    }

    // End of Track
    body.extend_from_slice(&[0x00, 0xFF, 0x2F, 0x00]);
    wrap_track(&body)
}

fn encode_smf(bpm: u16, manual: &[NoteEvent], pedal: &[NoteEvent]) -> Vec<u8> {
    let us_per_quarter = 60_000_000u32 / u32::from(bpm.max(1));
    let mut tempo_body = Vec::new();
    tempo_body.extend_from_slice(&[
        0x00,
        0xFF,
        0x51,
        0x03,
        ((us_per_quarter >> 16) & 0xFF) as u8,
        ((us_per_quarter >> 8) & 0xFF) as u8,
        (us_per_quarter & 0xFF) as u8,
        0x00,
        0xFF,
        0x2F,
        0x00,
    ]);
    let t0 = wrap_track(&tempo_body);
    let t1 = encode_note_track("Manual", 0, manual);
    let t2 = encode_note_track("Pedal", 3, pedal);

    let mut out = Vec::with_capacity(14 + t0.len() + t1.len() + t2.len());
    out.extend_from_slice(b"MThd");
    out.extend_from_slice(&6u32.to_be_bytes());
    out.extend_from_slice(&1u16.to_be_bytes()); // Format 1
    out.extend_from_slice(&3u16.to_be_bytes()); // 3 tracks
    out.extend_from_slice(&TICKS_PER_QUARTER.to_be_bytes());
    out.extend_from_slice(&t0);
    out.extend_from_slice(&t1);
    out.extend_from_slice(&t2);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::midifile;

    #[test]
    fn every_builtin_melody_produces_valid_playable_midi() {
        assert!(all().len() >= 10);
        for info in all() {
            let bytes = to_midi_bytes(info.id, None).expect("known id");
            let piece = midifile::parse(&bytes).expect("valid SMF");
            assert!(
                piece.duration_us > 1_000_000,
                "{} too short: {}us",
                info.id,
                piece.duration_us
            );
            let total_notes: usize = piece.voices.iter().map(|v| v.notes).sum();
            assert!(
                total_notes >= 10,
                "{} has too few notes: {total_notes}",
                info.id
            );
        }
    }

    #[test]
    fn tempo_override_scales_duration() {
        let slow = midifile::parse(&to_midi_bytes("brandenburg_3", Some(60)).unwrap()).unwrap();
        let fast = midifile::parse(&to_midi_bytes("brandenburg_3", Some(120)).unwrap()).unwrap();
        let ratio = slow.duration_us as f64 / fast.duration_us as f64;
        assert!(
            (ratio - 2.0).abs() < 0.05,
            "expected ~2x duration ratio, got {ratio}"
        );
    }

    #[test]
    fn unknown_melody_returns_none() {
        assert!(to_midi_bytes("nonexistent", None).is_none());
    }
}
