//! Sheet music for a MIDI file, with a cursor that follows playback.
//!
//! A MIDI file holds a performance, not a score, so the notes are first put on organ staves
//! (right hand, left hand, pedal: the pedal line found the way the arranger finds it), snapped
//! to a sixteenth grid (a thirty-second grid when the piece needs it), and detached playing is
//! read as the written values (a note released just before the next one is held to it). The
//! result is engraved by [acorde](https://crates.io/crates/acorde) (MIT or Apache-2.0) to SVG.
//!
//! The engraver reports where each note was drawn. Those boxes are grouped into columns (one per
//! onset), and the columns are matched to the onsets of the tidied notes, bar by bar, so a time
//! in the piece maps to a place on the page.

use crate::CoreError;
use acorde::core::{Clef, PartGroupSymbol, StaffGroup};
use acorde::layout::{compute_layout, notation_density_units, LayoutConfig, RowLayout};
use acorde_render_svg::{
    render_svg_metadata_with_config, render_svg_with_layout_config, SvgRenderConfig,
    SvgRenderOptions,
};
use midly::num::{u15, u24, u28, u4, u7};
use midly::{Format, Header, MetaMessage, MidiMessage, Smf, Timing, TrackEvent, TrackEventKind};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The staves of an organ score, top to bottom.
pub const STAFF_NAMES: [&str; 3] = ["Right hand", "Left hand", "Pedal"];
pub const RIGHT: usize = 0;
pub const LEFT: usize = 1;
pub const PEDAL: usize = 2;

/// Most bars a score is drawn with; longer files are cut there.
const MAX_BARS: usize = 2_000;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SheetNote {
    /// Start and end in ticks, after tidying.
    pub on: u64,
    pub off: u64,
    pub key: u8,
    /// [`RIGHT`], [`LEFT`] or [`PEDAL`].
    pub staff: usize,
}

/// The notes of a MIDI file, ready to engrave.
#[derive(Debug, Clone)]
pub struct Sheet {
    pub title: String,
    pub tpq: u64,
    /// Sorted by start.
    pub notes: Vec<SheetNote>,
    /// (tick, microseconds at that tick, microseconds per quarter note).
    tempo: Vec<(u64, u64, u64)>,
    /// (tick, numerator, denominator as a power of two).
    meters: Vec<(u64, u8, u8)>,
    /// (tick, sharps (negative: flats), minor).
    keys: Vec<(u64, i8, bool)>,
    /// Bar starts in ticks, then the end of the last bar.
    pub bars: Vec<u64>,
    /// The staves that hold notes, top to bottom.
    pub staves: Vec<usize>,
    /// Ticks per grid step the notes were snapped to.
    pub grid: u64,
}

fn bad(e: impl std::fmt::Display) -> CoreError {
    CoreError::Unsupported(format!("sheet music: {e}"))
}

struct RawVoice {
    name: String,
    keys_sum: u64,
    count: u64,
}

impl Sheet {
    /// Read a standard MIDI file. Files timed in SMPTE frames have no beats and are refused.
    pub fn from_midi(bytes: &[u8], title: &str) -> Result<Sheet, CoreError> {
        let smf = Smf::parse(bytes).map_err(bad)?;
        let tpq = match smf.header.timing {
            Timing::Metrical(t) if t.as_int() > 0 => u64::from(t.as_int()),
            Timing::Metrical(_) => return Err(bad("zero ticks per quarter note")),
            Timing::Timecode(..) => {
                return Err(bad("the file is timed in SMPTE frames, so it has no bars"))
            }
        };
        let mut tempos: Vec<(u64, u64)> = Vec::new();
        let mut meters: Vec<(u64, u8, u8)> = Vec::new();
        let mut keys: Vec<(u64, i8, bool)> = Vec::new();
        let mut voices: Vec<RawVoice> = Vec::new();
        let mut index: HashMap<(usize, u8), usize> = HashMap::new();
        // (voice, on, off, key)
        let mut raw: Vec<(usize, u64, u64, u8)> = Vec::new();
        for (ti, track) in smf.tracks.iter().enumerate() {
            let mut tick = 0u64;
            let mut name = String::new();
            let mut sounding: HashMap<(u8, u8), Vec<u64>> = HashMap::new();
            for ev in track {
                tick += u64::from(ev.delta.as_int());
                match ev.kind {
                    TrackEventKind::Meta(MetaMessage::Tempo(t)) => {
                        tempos.push((tick, u64::from(t.as_int()).max(1)));
                    }
                    TrackEventKind::Meta(MetaMessage::TimeSignature(n, d, ..))
                        if n > 0 && d < 7 =>
                    {
                        meters.push((tick, n, d));
                    }
                    TrackEventKind::Meta(MetaMessage::KeySignature(sf, minor)) => {
                        keys.push((tick, sf.clamp(-7, 7), minor));
                    }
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
                        if on {
                            sounding.entry((ch, key)).or_default().push(tick);
                            continue;
                        }
                        let Some(start) = sounding
                            .get_mut(&(ch, key))
                            .and_then(|s| (!s.is_empty()).then(|| s.remove(0)))
                        else {
                            continue;
                        };
                        let v = *index.entry((ti, ch)).or_insert_with(|| {
                            voices.push(RawVoice {
                                name: name.clone(),
                                keys_sum: 0,
                                count: 0,
                            });
                            voices.len() - 1
                        });
                        voices[v].keys_sum += u64::from(key);
                        voices[v].count += 1;
                        raw.push((v, start, tick.max(start + 1), key));
                    }
                    _ => {}
                }
            }
        }
        if raw.is_empty() {
            return Err(bad("the file has no notes"));
        }
        tempos.sort_by_key(|t| t.0);
        if tempos.first().is_none_or(|t| t.0 != 0) {
            tempos.insert(0, (0, 500_000));
        }
        let mut tempo = Vec::with_capacity(tempos.len());
        let mut us = 0u64;
        for (i, (tick, upq)) in tempos.iter().enumerate() {
            if i > 0 {
                let (pt, _, pupq): (u64, u64, u64) = tempo[i - 1];
                us += (tick - pt) * pupq / tpq;
            }
            tempo.push((*tick, us, *upq));
        }
        meters.sort_by_key(|m| m.0);
        keys.sort_by_key(|k| k.0);

        let staff_of = assign_staves(&voices, &raw);
        let mut notes: Vec<SheetNote> = raw
            .iter()
            .map(|(v, on, off, key)| SheetNote {
                on: *on,
                off: *off,
                key: *key,
                staff: staff_of(*v, *key),
            })
            .collect();
        let grid = choose_grid(&notes, tpq);
        tidy(&mut notes, grid);
        let end = notes.iter().map(|n| n.off).max().unwrap_or(tpq);
        let bars = bar_starts(&meters, tpq, end);
        let last = *bars.last().unwrap_or(&end);
        notes.retain(|n| n.on < last);
        for n in &mut notes {
            n.off = n.off.min(last);
        }
        let staves: Vec<usize> = (0..3)
            .filter(|s| notes.iter().any(|n| n.staff == *s))
            .collect();
        Ok(Sheet {
            title: title.to_owned(),
            tpq,
            notes,
            tempo,
            meters,
            keys,
            bars,
            staves,
            grid,
        })
    }

    /// Number of bars.
    pub fn bar_count(&self) -> usize {
        self.bars.len().saturating_sub(1)
    }

    /// The tick reached `seconds` into the piece (the player's position, before any tempo
    /// change made while playing, which the player already folds into its position).
    pub fn tick_at(&self, seconds: f64) -> u64 {
        let us = (seconds.max(0.0) * 1e6) as u64;
        let i = self.tempo.partition_point(|t| t.1 <= us).saturating_sub(1);
        let (tick, at, upq) = self.tempo[i];
        tick + (us - at.min(us)) * self.tpq / upq.max(1)
    }

    /// Mean key of a staff, for choosing its clef.
    fn mean_key(&self, staff: usize) -> f32 {
        let (sum, n) = self
            .notes
            .iter()
            .filter(|n| n.staff == staff)
            .fold((0u64, 0u64), |(s, c), n| (s + u64::from(n.key), c + 1));
        if n == 0 {
            60.0
        } else {
            sum as f32 / n as f32
        }
    }

    /// The tidied notes as a standard MIDI file: a conductor track, then one track per staff.
    pub fn to_midi(&self) -> Vec<u8> {
        let mut conductor: Vec<(u64, TrackEventKind<'_>)> = vec![(
            0,
            TrackEventKind::Meta(MetaMessage::TrackName(self.title.as_bytes())),
        )];
        for (tick, _, upq) in &self.tempo {
            conductor.push((
                *tick,
                TrackEventKind::Meta(MetaMessage::Tempo(u24::new((*upq).min(0xFF_FFFF) as u32))),
            ));
        }
        for (tick, n, d) in &self.meters {
            conductor.push((
                *tick,
                TrackEventKind::Meta(MetaMessage::TimeSignature(*n, *d, 24, 8)),
            ));
        }
        for (tick, sf, minor) in &self.keys {
            conductor.push((
                *tick,
                TrackEventKind::Meta(MetaMessage::KeySignature(*sf, *minor)),
            ));
        }
        conductor.sort_by_key(|e| e.0);
        let mut tracks: Vec<Vec<TrackEvent<'_>>> = vec![timed_track(conductor)];
        for staff in &self.staves {
            let name: &'static [u8] = STAFF_NAMES[*staff].as_bytes();
            let mut timed: Vec<(u64, bool, TrackEventKind<'_>)> =
                vec![(0, false, TrackEventKind::Meta(MetaMessage::TrackName(name)))];
            let channel = u4::new(*staff as u8);
            for n in self.notes.iter().filter(|n| n.staff == *staff) {
                let key = u7::new(n.key.min(127));
                timed.push((
                    n.on,
                    true,
                    TrackEventKind::Midi {
                        channel,
                        message: MidiMessage::NoteOn {
                            key,
                            vel: u7::new(80),
                        },
                    },
                ));
                timed.push((
                    n.off,
                    false,
                    TrackEventKind::Midi {
                        channel,
                        message: MidiMessage::NoteOff {
                            key,
                            vel: u7::new(0),
                        },
                    },
                ));
            }
            // At equal times releases come first, so a repeated note is struck again.
            timed.sort_by_key(|e| (e.0, e.1));
            tracks.push(timed_track(
                timed.into_iter().map(|(t, _, k)| (t, k)).collect(),
            ));
        }
        let smf = Smf {
            header: Header::new(
                Format::Parallel,
                Timing::Metrical(u15::new(self.tpq.min(0x7FFF) as u16)),
            ),
            tracks,
        };
        let mut out = Vec::new();
        // Writing to a Vec cannot fail.
        let _ = smf.write_std(&mut out);
        out
    }

    /// Engrave the score `width` points wide with `staff_space` points between staff lines.
    pub fn engrave(&self, width: f32, staff_space: f32) -> Result<Engraving, CoreError> {
        let width = width.clamp(300.0, 6000.0);
        let sp = staff_space.clamp(4.0, 30.0);
        let mut score = acorde::io::parse_midi(&self.to_midi()).map_err(bad)?;
        if score.parts.is_empty() {
            return Err(bad("nothing to engrave"));
        }
        // One organ part: the staves of the separate tracks under one name.
        let mut parts = std::mem::take(&mut score.parts);
        let mut organ = parts.remove(0);
        for p in parts {
            organ.staves.extend(p.staves);
        }
        organ.name = "Organ".into();
        organ.short_name = "Org.".into();
        for (i, staff) in organ.staves.iter_mut().enumerate() {
            let id = self.staves.get(i).copied().unwrap_or(RIGHT);
            staff.clef = match id {
                RIGHT => Clef::Treble,
                LEFT if self.mean_key(LEFT) >= 60.0 => Clef::Treble,
                _ => Clef::Bass,
            };
        }
        // The manuals are braced; the pedal staff stands below them.
        let manuals = self.staves.iter().filter(|s| **s != PEDAL).count();
        organ.staff_groups = if manuals == 2 {
            vec![StaffGroup {
                first_staff: 0,
                last_staff: 1,
                symbol: PartGroupSymbol::Brace,
                barlines_connect: true,
            }]
        } else {
            Vec::new()
        };
        score.parts = vec![organ];

        let options = SvgRenderOptions {
            width,
            staff_size: sp,
            measures_per_system: 8,
            interactive: false,
        };
        let config = SvgRenderConfig::new(options).with_auto_beams();
        let mut layout = compute_layout(
            &score,
            &LayoutConfig {
                measures_per_row: 8,
                ..Default::default()
            },
        );
        // Rows by how busy the bars are, so a run of sixteenths gets room and a slow chorale
        // packs more bars per line. The rows are ours, so we know which bar is on which line.
        let available = ((width / sp) - 14.0).floor().max(8.0) as usize;
        let measures: Vec<usize> = {
            let mut seen = BTreeSet::new();
            layout
                .vis_slots
                .iter()
                .copied()
                .filter(|m| seen.insert(*m))
                .collect()
        };
        let mut rows: Vec<Vec<usize>> = Vec::new();
        let mut row: Vec<usize> = Vec::new();
        let mut used = 0usize;
        for m in measures {
            let units = notation_density_units(&score, m).max(3);
            if !row.is_empty() && (row.len() >= 6 || used + units > available) {
                rows.push(std::mem::take(&mut row));
                used = 0;
            }
            row.push(m);
            used += units;
        }
        if !row.is_empty() {
            rows.push(row);
        }
        layout.rows = rows
            .iter()
            .map(|r| RowLayout {
                measure_indices: r.clone(),
            })
            .collect();
        let svg = render_svg_with_layout_config(&score, &layout, &config).map_err(bad)?;
        let meta = render_svg_metadata_with_config(&score, &layout, &config).map_err(bad)?;

        let tie_ends: HashSet<(usize, usize, usize, usize)> = meta
            .note_semantics
            .iter()
            .filter(|n| n.tie_end && !n.tie_start)
            .map(|n| (n.staff, n.measure, n.voice, n.note))
            .collect();
        // Bar -> its row; then the boxes of each bar.
        let mut row_of: HashMap<usize, usize> = HashMap::new();
        for (r, ms) in rows.iter().enumerate() {
            for m in ms {
                row_of.insert(*m, r);
            }
        }
        let mut boxes: HashMap<usize, Vec<([f32; 4], bool)>> = HashMap::new();
        for b in &meta.address_bounds {
            let tied = tie_ends.contains(&(b.staff, b.measure, b.voice, b.note));
            boxes
                .entry(b.measure)
                .or_default()
                .push(([b.x, b.y, b.width, b.height], tied));
        }
        let right_edge = meta
            .address_bounds
            .iter()
            .map(|b| b.x + b.width)
            .fold(0.0f32, f32::max)
            .max(width * 0.5)
            + sp * 2.0;
        // Rows: vertical extent from their notes; empty rows borrow from their neighbours.
        let mut extents: Vec<Option<(f32, f32)>> = rows
            .iter()
            .map(|ms| {
                ms.iter()
                    .flat_map(|m| boxes.get(m).into_iter().flatten())
                    .fold(None, |acc: Option<(f32, f32)>, (b, _)| {
                        let (top, bottom) = (b[1], b[1] + b[3]);
                        Some(acc.map_or((top, bottom), |(t, bo)| (t.min(top), bo.max(bottom))))
                    })
            })
            .collect();
        let typical = extents
            .iter()
            .flatten()
            .map(|(t, b)| b - t)
            .fold(0.0f32, f32::max)
            .max(sp * 12.0);
        for i in 0..extents.len() {
            if extents[i].is_none() {
                let top = i
                    .checked_sub(1)
                    .and_then(|p| extents[p])
                    .map_or(sp * 4.0, |(_, b)| b + sp * 6.0);
                extents[i] = Some((top, top + typical));
            }
        }
        let extents: Vec<(f32, f32)> = extents.into_iter().flatten().collect();
        let mut out_rows = Vec::with_capacity(rows.len());
        for (i, ms) in rows.iter().enumerate() {
            let (top, bottom) = extents[i];
            let band_top = if i == 0 {
                0.0
            } else {
                (extents[i - 1].1 + top) / 2.0
            };
            let band_bottom = if i + 1 == rows.len() {
                meta.height.max(bottom + sp * 4.0)
            } else {
                (bottom + extents[i + 1].0) / 2.0
            };
            out_rows.push(Row {
                band_top,
                band_bottom,
                notes_top: top,
                notes_bottom: bottom,
                right: right_edge.min(width),
                first_bar: ms.first().copied().unwrap_or(0),
            });
        }

        // Columns, bar by bar.
        let mut columns: Vec<Column> = Vec::new();
        let mut matched = 0usize;
        let mut with_notes = 0usize;
        for (r, ms) in rows.iter().enumerate() {
            for m in ms {
                let Some(bs) = boxes.get(m) else { continue };
                let (Some(start), Some(end)) = (self.bars.get(*m), self.bars.get(m + 1)) else {
                    continue;
                };
                with_notes += 1;
                let mut sorted: Vec<&([f32; 4], bool)> = bs.iter().collect();
                sorted.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
                // (x, boxes, every box is the held end of a tie)
                let mut clusters: Vec<(f32, Vec<[f32; 4]>, bool)> = Vec::new();
                for (b, tied) in sorted {
                    let cx = b[0] + b[2] / 2.0;
                    match clusters.last_mut() {
                        Some((x, list, all_tied)) if cx - *x <= sp * 0.8 => {
                            list.push(*b);
                            *all_tied &= *tied;
                        }
                        _ => clusters.push((cx, vec![*b], *tied)),
                    }
                }
                // A column holding only tie ends strikes nothing: it is not an onset, wherever
                // the engraver split the note (at the bar line or inside the bar).
                let clusters: Vec<(f32, Vec<[f32; 4]>)> = clusters
                    .into_iter()
                    .filter(|c| !c.2)
                    .map(|c| (c.0, c.1))
                    .collect();
                let onsets: Vec<u64> = self
                    .notes
                    .iter()
                    .filter(|n| n.on >= *start && n.on < *end)
                    .map(|n| n.on)
                    .collect::<BTreeSet<u64>>()
                    .into_iter()
                    .collect();
                let ticks: Vec<u64> = if onsets.len() == clusters.len() {
                    matched += 1;
                    onsets
                } else {
                    // Spread evenly over the bar when the engraver drew the onsets differently.
                    let n = clusters.len().max(1) as u64;
                    (0..clusters.len() as u64)
                        .map(|i| start + (end - start) * i / n)
                        .collect()
                };
                for ((x, list), tick) in clusters.into_iter().zip(ticks) {
                    columns.push(Column {
                        tick,
                        x,
                        row: r,
                        boxes: list,
                    });
                }
            }
        }
        columns.sort_by_key(|c| c.tick);
        Ok(Engraving {
            svg,
            width: meta.width,
            height: meta.height,
            staff_space: sp,
            rows: out_rows,
            columns,
            end_tick: *self.bars.last().unwrap_or(&0),
            bars_matched: matched,
            bars_with_notes: with_notes,
            measures: meta.measure_count,
        })
    }
}

/// Events at absolute ticks as a track with deltas, ended.
fn timed_track(timed: Vec<(u64, TrackEventKind<'_>)>) -> Vec<TrackEvent<'_>> {
    let mut out = Vec::with_capacity(timed.len() + 1);
    let mut last = 0u64;
    for (t, kind) in timed {
        out.push(TrackEvent {
            delta: u28::new((t - last).min(0x0FFF_FFFF) as u32),
            kind,
        });
        last = t;
    }
    out.push(TrackEvent {
        delta: u28::new(0),
        kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
    });
    out
}

/// Which staff each note goes on, from its voice (and, for a single manual voice, its key).
fn assign_staves(
    voices: &[RawVoice],
    raw: &[(usize, u64, u64, u8)],
) -> impl Fn(usize, u8) -> usize {
    let mean = |v: usize| {
        let rv = &voices[v];
        if rv.count == 0 {
            60.0
        } else {
            rv.keys_sum as f32 / rv.count as f32
        }
    };
    let sounding: Vec<usize> = (0..voices.len()).filter(|v| voices[*v].count > 0).collect();
    let named_pedal = |v: usize| {
        let n = voices[v].name.to_lowercase();
        n.contains("ped") || (n.contains("bass") && !n.contains("contra"))
    };
    let mut pedal: Vec<usize> = sounding
        .iter()
        .copied()
        .filter(|v| named_pedal(*v))
        .collect();
    if pedal.is_empty() && sounding.len() >= 3 {
        if let Some(low) = sounding
            .iter()
            .copied()
            .min_by(|a, b| mean(*a).total_cmp(&mean(*b)))
        {
            if mean(low) < 52.0 {
                pedal.push(low);
            }
        }
    }
    let manual: Vec<usize> = sounding
        .iter()
        .copied()
        .filter(|v| !pedal.contains(v))
        .collect();
    let mut staff = vec![RIGHT; voices.len()];
    for v in &pedal {
        staff[*v] = PEDAL;
    }
    // A lone manual voice holds both hands: split it at middle C.
    let split = manual.len() == 1;
    if !split {
        for v in &manual {
            staff[*v] = if mean(*v) >= 60.0 { RIGHT } else { LEFT };
        }
        if manual.len() > 1 {
            let by_mean = |a: &usize, b: &usize| mean(*a).total_cmp(&mean(*b));
            if !manual.iter().any(|v| staff[*v] == RIGHT) {
                if let Some(top) = manual.iter().copied().max_by(by_mean) {
                    staff[top] = RIGHT;
                }
            }
            if !manual.iter().any(|v| staff[*v] == LEFT) {
                if let Some(low) = manual.iter().copied().min_by(by_mean) {
                    staff[low] = LEFT;
                }
            }
        }
    }
    let lone = manual.first().copied();
    let _ = raw;
    move |v: usize, key: u8| {
        if split && Some(v) == lone {
            if key >= 60 {
                RIGHT
            } else {
                LEFT
            }
        } else {
            staff.get(v).copied().unwrap_or(RIGHT)
        }
    }
}

/// A sixteenth, or a thirty-second when more than one onset in twenty needs it.
fn choose_grid(notes: &[SheetNote], tpq: u64) -> u64 {
    let sixteenth = (tpq / 4).max(1);
    let slack = (tpq / 32).max(1);
    let off = notes
        .iter()
        .filter(|n| {
            let r = n.on % sixteenth;
            r > slack && sixteenth - r > slack
        })
        .count();
    if off * 20 > notes.len() {
        (tpq / 8).max(1)
    } else {
        sixteenth
    }
}

/// Snap to the grid, read detached playing as written, drop duplicates.
fn tidy(notes: &mut Vec<SheetNote>, grid: u64) {
    let snap = |t: u64| (t + grid / 2) / grid * grid;
    for n in notes.iter_mut() {
        n.on = snap(n.on);
        n.off = snap(n.off).max(n.on + grid);
    }
    let mut onsets: HashMap<usize, Vec<u64>> = HashMap::new();
    for n in notes.iter() {
        onsets.entry(n.staff).or_default().push(n.on);
    }
    for list in onsets.values_mut() {
        list.sort_unstable();
        list.dedup();
    }
    for n in notes.iter_mut() {
        let Some(list) = onsets.get(&n.staff) else {
            continue;
        };
        let i = list.partition_point(|t| *t <= n.on);
        if let Some(next) = list.get(i) {
            if n.off < *next {
                let gap = next - n.off;
                let span = next - n.on;
                // Sounded for at least a third of the way to the next note: that is
                // articulation, not a written rest.
                if gap <= grid || gap * 3 <= span * 2 {
                    n.off = *next;
                }
            }
        }
    }
    notes.sort_by(|a, b| {
        (a.staff, a.on, a.key)
            .cmp(&(b.staff, b.on, b.key))
            .then(b.off.cmp(&a.off))
    });
    notes.dedup_by(|a, b| a.staff == b.staff && a.on == b.on && a.key == b.key);
    notes.sort_by_key(|n| (n.on, n.staff, n.key));
}

/// Bar starts from tick 0, following the meter changes (a change between bar lines takes effect
/// at the next one, as the engraver reads it), then the end of the last bar.
fn bar_starts(meters: &[(u64, u8, u8)], tpq: u64, end: u64) -> Vec<u64> {
    let mut bars = Vec::new();
    let (mut num, mut den) = (4u64, 2u32);
    let mut next = 0usize;
    let mut tick = 0u64;
    loop {
        while let Some((t, n, d)) = meters.get(next) {
            if *t > tick {
                break;
            }
            num = u64::from(*n);
            den = u32::from(*d);
            next += 1;
        }
        bars.push(tick);
        let len = (num * tpq * 4 / (1u64 << den)).max(1);
        tick += len;
        if tick >= end.max(1) || bars.len() >= MAX_BARS {
            bars.push(tick);
            return bars;
        }
    }
}

/// One line of the score.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    /// The strip of the page this line owns (half way to its neighbours).
    pub band_top: f32,
    pub band_bottom: f32,
    /// Where its notes are.
    pub notes_top: f32,
    pub notes_bottom: f32,
    /// Where the cursor ends at the end of the line.
    pub right: f32,
    pub first_bar: usize,
}

/// Notes struck together, drawn at one place.
#[derive(Debug, Clone, PartialEq)]
pub struct Column {
    pub tick: u64,
    pub x: f32,
    pub row: usize,
    /// x, y, width, height of each note box.
    pub boxes: Vec<[f32; 4]>,
}

/// Where the cursor stands.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cursor {
    pub row: usize,
    pub x: f32,
    /// Index into [`Engraving::columns`] of the notes now sounding.
    pub column: usize,
}

/// An engraved score.
#[derive(Debug, Clone)]
pub struct Engraving {
    pub svg: String,
    pub width: f32,
    pub height: f32,
    pub staff_space: f32,
    pub rows: Vec<Row>,
    /// Sorted by tick.
    pub columns: Vec<Column>,
    pub end_tick: u64,
    /// Bars whose drawn onsets matched the notes one for one (the rest are spread evenly).
    pub bars_matched: usize,
    pub bars_with_notes: usize,
    pub measures: usize,
}

impl Engraving {
    /// The cursor at `tick`: on the notes struck last, gliding towards the next ones.
    pub fn cursor(&self, tick: u64) -> Option<Cursor> {
        let first = self.columns.first()?;
        if tick <= first.tick {
            return Some(Cursor {
                row: first.row,
                x: first.x,
                column: 0,
            });
        }
        let i = self.columns.partition_point(|c| c.tick <= tick) - 1;
        let c = &self.columns[i];
        let (end_tick, end_x) = match self.columns.get(i + 1) {
            Some(n) if n.row == c.row => (n.tick, n.x),
            Some(n) => (n.tick, self.rows[c.row].right),
            None => (self.end_tick, self.rows[c.row].right),
        };
        let x = if end_tick > c.tick {
            let f = (tick - c.tick) as f32 / (end_tick - c.tick) as f32;
            c.x + (end_x - c.x) * f.clamp(0.0, 1.0)
        } else {
            c.x
        };
        Some(Cursor {
            row: c.row,
            x,
            column: i,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A little organ trio in 4/4 at 480 ticks per quarter: right hand quavers played detached,
    /// a left hand in crotchets, a pedal in minims.
    fn trio() -> Vec<u8> {
        let tpq = 480u64;
        let mut tracks: Vec<Vec<TrackEvent<'static>>> = Vec::new();
        let mk = |events: Vec<(u64, u8, bool)>, name: &'static [u8]| {
            let mut out = vec![TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::TrackName(name)),
            }];
            let mut last = 0;
            for (t, key, on) in events {
                out.push(TrackEvent {
                    delta: u28::new((t - last) as u32),
                    kind: TrackEventKind::Midi {
                        channel: u4::new(0),
                        message: if on {
                            MidiMessage::NoteOn {
                                key: u7::new(key),
                                vel: u7::new(90),
                            }
                        } else {
                            MidiMessage::NoteOff {
                                key: u7::new(key),
                                vel: u7::new(0),
                            }
                        },
                    },
                });
                last = t;
            }
            out.push(TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
            });
            out
        };
        tracks.push(vec![
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::Tempo(u24::new(600_000))),
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::TimeSignature(4, 2, 24, 8)),
            },
            TrackEvent {
                delta: u28::new(0),
                kind: TrackEventKind::Meta(MetaMessage::EndOfTrack),
            },
        ]);
        let mut rh = Vec::new();
        for i in 0..16u64 {
            let t = i * tpq / 2;
            // Played detached: released a little early.
            rh.push((t, 72 + (i % 5) as u8, true));
            rh.push((t + tpq / 2 - 60, 72 + (i % 5) as u8, false));
        }
        let mut lh = Vec::new();
        for i in 0..8u64 {
            lh.push((i * tpq, 55 - (i % 3) as u8, true));
            lh.push((i * tpq + tpq - 30, 55 - (i % 3) as u8, false));
        }
        let mut ped = Vec::new();
        for i in 0..4u64 {
            ped.push((i * 2 * tpq, 36 + (i % 2) as u8 * 7, true));
            ped.push((i * 2 * tpq + 2 * tpq - 40, 36 + (i % 2) as u8 * 7, false));
        }
        tracks.push(mk(rh, b"Manual I"));
        tracks.push(mk(lh, b"Manual II"));
        tracks.push(mk(ped, b"Pedal"));
        let smf = Smf {
            header: Header::new(Format::Parallel, Timing::Metrical(u15::new(tpq as u16))),
            tracks,
        };
        let mut out = Vec::new();
        smf.write_std(&mut out).unwrap();
        out
    }

    #[test]
    fn a_trio_lands_on_three_staves_with_written_values() {
        let s = Sheet::from_midi(&trio(), "Trio").unwrap();
        assert_eq!(s.staves, vec![RIGHT, LEFT, PEDAL]);
        assert_eq!(s.bar_count(), 2);
        assert_eq!(s.grid, 120);
        // Detached quavers become full quavers; the last note of each line keeps its length.
        let rh: Vec<&SheetNote> = s.notes.iter().filter(|n| n.staff == RIGHT).collect();
        assert_eq!(rh.len(), 16);
        assert!(rh[..15].iter().all(|n| n.off - n.on == 240));
        let ped: Vec<&SheetNote> = s.notes.iter().filter(|n| n.staff == PEDAL).collect();
        assert!(ped[..3].iter().all(|n| n.off - n.on == 960));
        // 600 000 us per quarter: one second is 800 ticks.
        assert_eq!(s.tick_at(1.0), 800);
        assert_eq!(s.tick_at(0.0), 0);
    }

    #[test]
    fn a_lone_voice_is_split_at_middle_c() {
        let tpq = 96u64;
        let mut events = Vec::new();
        let mut last = 0;
        for (i, key) in [48u8, 72, 50, 74].iter().enumerate() {
            let t = i as u64 * tpq;
            for (at, on) in [(t, true), (t + tpq, false)] {
                events.push(TrackEvent {
                    delta: u28::new((at - last) as u32),
                    kind: TrackEventKind::Midi {
                        channel: u4::new(0),
                        message: if on {
                            MidiMessage::NoteOn {
                                key: u7::new(*key),
                                vel: u7::new(64),
                            }
                        } else {
                            MidiMessage::NoteOff {
                                key: u7::new(*key),
                                vel: u7::new(0),
                            }
                        },
                    },
                });
                last = at;
            }
        }
        let smf = Smf {
            header: Header::new(Format::SingleTrack, Timing::Metrical(u15::new(tpq as u16))),
            tracks: vec![events],
        };
        let mut bytes = Vec::new();
        smf.write_std(&mut bytes).unwrap();
        let s = Sheet::from_midi(&bytes, "x").unwrap();
        let staves: Vec<usize> = s.notes.iter().map(|n| n.staff).collect();
        assert_eq!(staves, vec![LEFT, RIGHT, LEFT, RIGHT]);
    }

    #[test]
    fn the_trio_engraves_and_the_cursor_walks_through_it() {
        let s = Sheet::from_midi(&trio(), "Trio").unwrap();
        let e = s.engrave(1200.0, 8.0).unwrap();
        assert!(e.svg.starts_with("<svg") || e.svg.contains("<svg"));
        assert_eq!(e.measures, 2);
        assert!(!e.rows.is_empty());
        assert_eq!(
            e.bars_matched, e.bars_with_notes,
            "every bar's onsets should match the drawn columns"
        );
        // Sixteen quaver onsets over two bars, all of them columns.
        assert_eq!(e.columns.len(), 16);
        let mut last = (0usize, f32::MIN);
        for t in (0..s.bars[2]).step_by(60) {
            let c = e.cursor(t).unwrap();
            assert!(
                c.row > last.0 || c.x >= last.1 - 0.01,
                "cursor went back at {t}"
            );
            last = (c.row, c.x);
        }
        // Round trip: the tidied file reads back with the same notes.
        let again = Sheet::from_midi(&s.to_midi(), "Trio").unwrap();
        assert_eq!(again.notes, s.notes);
    }
}
