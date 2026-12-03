//! The playing engine: loads an organ's pipes, opens the audio output and every MIDI input,
//! and turns keys and stops into sampler voices.
//!
//! Threads: the audio callback owns the sampler and only reads a lock-free ring buffer. MIDI
//! callbacks and the UI share the console state behind a mutex and push messages into that
//! ring. Nothing here reports a state it has not measured.
//!
//! Enclosures and (synthesised) tremulants act per windchest group as the definition routes
//! them; couplers add keys on their destination manual. Not built yet: `.orgue` archives.

use crate::CoreError;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use organcraft_dsp::sampler::{PipeSample, Sampler};
use organcraft_odf::{odf, riff};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const VOICES: usize = 512;
const RING: usize = 4096;

enum Msg {
    On {
        id: u64,
        sample: Arc<PipeSample>,
    },
    Off {
        id: u64,
    },
    AllOff,
    Group {
        group: usize,
        gain: f32,
        tremulant: bool,
        period_s: f32,
        depth: f32,
    },
}

/// What loading an organ actually did.
#[derive(Debug, Clone, Serialize)]
pub struct LoadReport {
    pub path: PathBuf,
    pub church_name: String,
    pub stops: usize,
    pub pipes_loaded: usize,
    pub pipes_silent: usize,
    pub sample_files: usize,
    pub sample_megabytes: f64,
    pub seconds: f64,
    pub problems: Vec<String>,
    pub not_applied: Vec<String>,
}

/// One stop of a loaded organ.
pub struct LoadedStop {
    pub group: String,
    pub label: String,
    pub manual: usize,
    /// Pipe to play for each MIDI note on the stop's manual.
    by_note: Vec<Option<Arc<PipeSample>>>,
}

/// The manual a MIDI channel (0-based) plays under the zero-config plan: channels 1 to 3 the
/// keyboards in order, channel 4 the pedal, wherever the organ definition lists them. Shared by
/// the engine and the CLAP plug-in so both map the same way. None: the organ has no such manual.
pub fn manual_for_channel(def: &odf::OrganDef, channel: u8) -> Option<usize> {
    if channel == 3 {
        return def.manuals.iter().position(|m| m.is_pedal);
    }
    def.manuals
        .iter()
        .enumerate()
        .filter(|(_, m)| !m.is_pedal)
        .map(|(i, _)| i)
        .nth(usize::from(channel))
}

impl LoadedStop {
    /// Return the loaded pipe sample for a MIDI note, if this stop has one.
    pub fn pipe(&self, note: u8) -> Option<&Arc<PipeSample>> {
        self.by_note.get(usize::from(note)).and_then(Option::as_ref)
    }
}

pub struct LoadedOrgan {
    pub def: odf::OrganDef,
    pub stops: Vec<LoadedStop>,
    pub report: LoadReport,
}

/// Decode a PCM WAV into interleaved stereo f32 plus its loop and release positions.
pub fn decode_wav(bytes: &[u8]) -> Result<(Arc<[f32]>, riff::SamplerMeta), CoreError> {
    let meta = riff::read_sampler_meta(&mut std::io::Cursor::new(bytes))?;
    let fmt = meta
        .format
        .clone()
        .ok_or(riff::RiffError::Malformed("no fmt chunk"))?;
    let start = meta
        .data_offset
        .ok_or(riff::RiffError::Malformed("no data chunk"))? as usize;
    let end = (start + meta.data_bytes as usize).min(bytes.len());
    let raw = &bytes[start.min(end)..end];
    let ch = usize::from(fmt.channels);
    if ch == 0 || ch > 2 {
        return Err(CoreError::Unsupported(format!("{} channels", fmt.channels)));
    }
    let mono: Vec<f32> = match (fmt.format_tag, fmt.bits_per_sample) {
        (1 | 0xFFFE, 16) => raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0)
            .collect(),
        (1 | 0xFFFE, 24) => raw
            .as_chunks::<3>()
            .0
            .iter()
            .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0)
            .collect(),
        (3, 32) => raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .collect(),
        (1 | 0xFFFE, 32) => raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| (f64::from(i32::from_le_bytes(*b)) / 2_147_483_648.0) as f32)
            .collect(),
        (tag, bits) => {
            return Err(CoreError::Unsupported(format!(
                "WAV format tag {tag} with {bits} bits"
            )))
        }
    };
    let stereo: Vec<f32> = if ch == 2 {
        mono
    } else {
        mono.iter().flat_map(|v| [*v, *v]).collect()
    };
    Ok((stereo.into(), meta))
}

/// A decoded sample file and its loop and release markers; `None` when it could not be read.
type DecodedSample = Option<(Arc<[f32]>, riff::SamplerMeta)>;

/// Decode one sample file: a PCM WAV, or a WavPack stream (organ packages store those under
/// a `.wav` name).
pub fn decode_sample(bytes: &[u8]) -> Result<(Arc<[f32]>, riff::SamplerMeta), CoreError> {
    if bytes.starts_with(b"wvpk") {
        decode_wav(&crate::source::wavpack_to_wav(bytes)?)
    } else {
        decode_wav(bytes)
    }
}

/// One sample file's decoding outcome, keyed by its lower-cased path.
type DecodeOutcome = (String, Result<(Arc<[f32]>, riff::SamplerMeta), String>);

/// How far a load has got, readable from another thread while it runs. Each sample file counts
/// twice: once when it has been read, once when it has been decoded.
#[derive(Debug, Default)]
pub struct LoadProgress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
}

impl LoadProgress {
    /// 0.0 to 1.0; 0.0 until the number of files is known.
    pub fn fraction(&self) -> f32 {
        let total = self.total.load(Ordering::Relaxed);
        if total == 0 {
            return 0.0;
        }
        (self.done.load(Ordering::Relaxed) as f32 / total as f32).min(1.0)
    }
}

/// Read the definition and every pipe it uses into memory, tuned for `output_rate`.
/// `path` is a `.organ` file, a `.orgue` package, or `package.orgue::member.organ`.
pub fn load_organ(path: &Path, output_rate: u32) -> Result<LoadedOrgan, CoreError> {
    load_organ_with_progress(path, output_rate, &LoadProgress::default())
}

/// [`load_organ`], counting files into `progress` as it goes.
pub fn load_organ_with_progress(
    path: &Path,
    output_rate: u32,
    progress: &LoadProgress,
) -> Result<LoadedOrgan, CoreError> {
    let started = Instant::now();
    let mut source = crate::source::OrganSource::open(path)?;
    let def = source.definition()?;
    let mut problems: Vec<String> = Vec::new();
    // Which sample files does this organ use? Each is read once, however many pipes share it.
    let mut wanted: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for m in &def.manuals {
        for s in &m.stops {
            for note in 0..128u32 {
                let Some(res) = def
                    .pipe_for_note(m, &s.group, note)
                    .and_then(|pipe| def.resolve_pipe(&s.group, pipe))
                else {
                    continue;
                };
                for path in std::iter::once(&res.path).chain(res.release_path.as_ref()) {
                    let rel = path.replace('\\', "/");
                    let key = rel.to_ascii_lowercase();
                    if seen.insert(key.clone()) {
                        wanted.push((key, rel));
                    }
                }
            }
        }
    }
    // Reading is sequential (one file handle); decoding is the slow part and runs on all cores.
    progress.total.store(wanted.len() * 2, Ordering::Relaxed);
    let raw: Vec<(String, String, Result<Vec<u8>, CoreError>)> = wanted
        .into_iter()
        .map(|(key, rel)| {
            let bytes = source.read(&rel);
            progress.done.fetch_add(1, Ordering::Relaxed);
            (key, rel, bytes)
        })
        .collect();
    let workers = std::thread::available_parallelism().map_or(4, usize::from);
    let chunk = raw.len().div_ceil(workers).max(1);
    let decoded: Vec<DecodeOutcome> = std::thread::scope(|scope| {
        let handles: Vec<_> = raw
            .chunks(chunk)
            .map(|part| {
                scope.spawn(move || {
                    part.iter()
                        .map(|(key, rel, bytes)| {
                            let result = match bytes {
                                Ok(b) => decode_sample(b).map_err(|e| format!("{rel}: {e}")),
                                Err(e) => Err(format!("{rel}: {e}")),
                            };
                            progress.done.fetch_add(1, Ordering::Relaxed);
                            (key.clone(), result)
                        })
                        .collect::<Vec<_>>()
                })
            })
            .collect();
        handles
            .into_iter()
            .flat_map(|h| h.join().unwrap_or_default())
            .collect()
    });
    if decoded.len() != raw.len() {
        problems.push("a decoding worker crashed; some pipes are missing".to_owned());
    }
    drop(raw);
    let mut bytes = 0u64;
    let mut cache: HashMap<String, DecodedSample> = HashMap::with_capacity(decoded.len());
    for (key, result) in decoded {
        match result {
            Ok(v) => {
                // Count what is held in memory: decoded stereo f32.
                bytes += (v.0.len() * 4) as u64;
                cache.insert(key, Some(v));
            }
            Err(e) => {
                if problems.len() < 20 {
                    problems.push(e);
                }
                cache.insert(key, None);
            }
        }
    }
    let (mut loaded, mut silent) = (0usize, 0usize);
    // A pipe whose release is a separate file gets one buffer: sustain file, then release file.
    let mut joined: HashMap<(String, String), Arc<[f32]>> = HashMap::new();
    let mut stops = Vec::new();
    for (mi, m) in def.manuals.iter().enumerate() {
        for s in &m.stops {
            let mut by_note: Vec<Option<Arc<PipeSample>>> = vec![None; 128];
            let windchest = def
                .stop_details
                .get(&s.group)
                .map_or(0, |d| d.windchest_group)
                .min(15) as u8;
            for note in 0..128u32 {
                let Some(pipe) = def.pipe_for_note(m, &s.group, note) else {
                    continue;
                };
                let Some(res) = def.resolve_pipe(&s.group, pipe) else {
                    silent += 1;
                    continue;
                };
                let rel = res.path.replace('\\', "/");
                let Some(Some((data, meta))) = cache.get(&rel.to_ascii_lowercase()) else {
                    silent += 1;
                    continue;
                };
                let frames = data.len() / 2;
                let rate = meta.format.as_ref().map_or(output_rate, |f| f.sample_rate);
                let (loop_start, loop_end) = meta
                    .loops
                    .first()
                    .map(|l| {
                        (
                            l.start_frame as usize,
                            (l.end_frame as usize + 1).min(frames),
                        )
                    })
                    .filter(|(a, b)| b > a)
                    .unwrap_or((0, 0));
                let release_start = meta
                    .cue_frames
                    .first()
                    .map(|c| *c as usize)
                    .filter(|c| *c >= loop_end && *c + 1 < frames);
                let release_file = res
                    .release_path
                    .as_ref()
                    .filter(|_| release_start.is_none())
                    .map(|p| p.replace('\\', "/").to_ascii_lowercase())
                    .and_then(|k| match cache.get(&k) {
                        Some(Some((tail, _))) => Some((k, tail)),
                        _ => None,
                    });
                let (data, frames, release_start) = match release_file {
                    Some((k, tail)) => {
                        let both = joined
                            .entry((rel.to_ascii_lowercase(), k))
                            .or_insert_with(|| {
                                bytes += (tail.len() * 4) as u64;
                                data.iter().chain(tail.iter()).copied().collect()
                            })
                            .clone();
                        let total = both.len() / 2;
                        (both, total, Some(frames))
                    }
                    None => (data.clone(), frames, release_start),
                };
                by_note[note as usize] = Some(Arc::new(PipeSample {
                    data,
                    frames,
                    loop_start,
                    loop_end,
                    release_start,
                    gain: res.gain,
                    group: windchest,
                    step: f64::from(rate) / f64::from(output_rate.max(1))
                        * (f64::from(res.pitch_correction_cents) / 1200.0).exp2(),
                }));
                loaded += 1;
            }
            // Divided stops share one name in the definition; tell the halves apart by where they start.
            let first_key_of = |group: &str| {
                def.stop_details
                    .get(group)
                    .map_or(1, |d| d.first_key_number)
            };
            let twin_keys: Vec<u32> = m
                .stops
                .iter()
                .filter(|o| o.name == s.name)
                .map(|o| first_key_of(&o.group))
                .collect();
            let twins = twin_keys.len() > 1;
            let lowest = twin_keys.iter().copied().min().unwrap_or(1);
            let label = match (twins, first_key_of(&s.group) > lowest) {
                (true, false) => format!("{} (bass)", s.name),
                (true, true) => format!("{} (treble)", s.name),
                _ => s.name.clone(),
            };
            stops.push(LoadedStop {
                group: s.group.clone(),
                label,
                manual: mi,
                by_note,
            });
        }
    }
    let mut not_applied = Vec::new();
    if !def.tremulants.is_empty() {
        not_applied.push(
            "tremulants are synthesised (level only), not the organ's recorded tremulant"
                .to_owned(),
        );
    }
    let extra_ranks: u32 = def.stop_details.values().map(|d| d.ignored_ranks).sum();
    if extra_ranks > 0 {
        not_applied.push(format!(
            "{extra_ranks} extra ranks of multi-rank stops are silent: only each stop's first rank sounds"
        ));
    }
    if def.switch_sections > 0 {
        not_applied.push(
            "switches are not evaluated: every stop is drawn directly, division 'introduction' switches have no effect"
                .to_owned(),
        );
    }
    if !joined.is_empty() {
        not_applied.push(
            "releases chosen by key press time are not used: every pipe uses its long-press release"
                .to_owned(),
        );
    }
    if def.couplers.iter().any(|c| c.unison_off) {
        not_applied.push("coupler 'unison off' is ignored".to_owned());
    }
    let report = LoadReport {
        path: path.to_owned(),
        church_name: def.church_name.clone(),
        stops: stops.len(),
        pipes_loaded: loaded,
        pipes_silent: silent,
        sample_files: cache.values().filter(|v| v.is_some()).count(),
        sample_megabytes: bytes as f64 / 1_048_576.0,
        seconds: started.elapsed().as_secs_f64(),
        problems,
        not_applied,
    };
    Ok(LoadedOrgan { def, stops, report })
}

struct Control {
    organ: Option<LoadedOrgan>,
    tx: rtrb::Producer<Msg>,
    drawn: Vec<bool>,
    /// Keys physically held, per manual.
    held: Vec<[bool; 128]>,
    /// How many sources (the key itself, couplers) currently sound each key, per manual.
    sounding: Vec<[u8; 128]>,
    couplers_on: Vec<bool>,
    tremulants_on: Vec<bool>,
    /// Enclosure positions, 0.0 closed to 1.0 open.
    enclosure_values: Vec<f32>,
    dropped: u64,
}

impl Control {
    fn empty(tx: rtrb::Producer<Msg>) -> Self {
        Self {
            organ: None,
            tx,
            drawn: Vec::new(),
            held: Vec::new(),
            sounding: Vec::new(),
            couplers_on: Vec::new(),
            tremulants_on: Vec::new(),
            enclosure_values: Vec::new(),
            dropped: 0,
        }
    }

    /// Make `organ` the playing instrument: stops in, couplers and tremulants off, swell open.
    fn install(&mut self, organ: LoadedOrgan) {
        self.push(Msg::AllOff);
        self.drawn = vec![false; organ.stops.len()];
        self.held = vec![[false; 128]; organ.def.manuals.len()];
        self.sounding = vec![[0; 128]; organ.def.manuals.len()];
        self.couplers_on = vec![false; organ.def.couplers.len()];
        self.tremulants_on = vec![false; organ.def.tremulants.len()];
        self.enclosure_values = vec![1.0; organ.def.enclosures.len()];
        self.organ = Some(organ);
        for group in 0..organcraft_dsp::sampler::GROUPS {
            self.push(Msg::Group {
                group,
                gain: 1.0,
                tremulant: false,
                period_s: 0.175,
                depth: 0.0,
            });
        }
        self.refresh_groups();
    }

    fn push(&mut self, m: Msg) {
        if self.tx.push(m).is_err() {
            self.dropped += 1;
        }
    }

    fn voice_id(stop: usize, note: usize) -> u64 {
        (stop as u64) << 8 | note as u64
    }

    fn pipe_messages(
        &self,
        manual: usize,
        note: usize,
        only_stop: Option<usize>,
        on: bool,
    ) -> Vec<Msg> {
        let mut out = Vec::new();
        if let Some(org) = &self.organ {
            for (i, s) in org.stops.iter().enumerate() {
                let wanted =
                    only_stop.map_or(self.drawn.get(i).copied().unwrap_or(false), |o| o == i);
                if s.manual == manual && wanted {
                    if let Some(p) = &s.by_note[note] {
                        let id = Self::voice_id(i, note);
                        out.push(if on {
                            Msg::On {
                                id,
                                sample: p.clone(),
                            }
                        } else {
                            Msg::Off { id }
                        });
                    }
                }
            }
        }
        out
    }

    /// One more (or one fewer) source wants this key to sound.
    fn sound(&mut self, manual: usize, note: usize, down: bool) {
        let Some(counts) = self.sounding.get_mut(manual) else {
            return;
        };
        let before = counts[note];
        let after = if down {
            before.saturating_add(1)
        } else {
            before.saturating_sub(1)
        };
        counts[note] = after;
        if (before == 0) == (after == 0) {
            return;
        }
        for m in self.pipe_messages(manual, note, None, after > 0) {
            self.push(m);
        }
    }

    /// Keys on other manuals that `note` on `manual` plays through couplers. With `only`, just
    /// that coupler regardless of its state; otherwise every coupler that is on.
    fn coupled(&self, manual: usize, note: usize, only: Option<usize>) -> Vec<(usize, usize)> {
        let Some(org) = &self.organ else {
            return Vec::new();
        };
        org.def
            .couplers
            .iter()
            .enumerate()
            .filter(|(i, c)| {
                c.source_manual == manual
                    && only.map_or(self.couplers_on.get(*i).copied().unwrap_or(false), |o| {
                        o == *i
                    })
            })
            .filter_map(|(_, c)| {
                let dest = org.def.manuals.iter().position(|m| {
                    m.group
                        .eq_ignore_ascii_case(&format!("Manual{:03}", c.destination_manual))
                })?;
                let n = note as i32 + c.keyshift;
                (0..128).contains(&n).then_some((dest, n as usize))
            })
            .collect()
    }

    fn key(&mut self, manual: usize, note: u8, down: bool) {
        let n = usize::from(note & 0x7F);
        let Some(held) = self.held.get_mut(manual) else {
            return;
        };
        if held[n] == down {
            return;
        }
        held[n] = down;
        self.sound(manual, n, down);
        for (m, k) in self.coupled(manual, n, None) {
            self.sound(m, k, down);
        }
    }

    fn stop(&mut self, index: usize, on: bool) {
        let Some(d) = self.drawn.get_mut(index) else {
            return;
        };
        if *d == on {
            return;
        }
        *d = on;
        let Some(manual) = self
            .organ
            .as_ref()
            .and_then(|o| o.stops.get(index))
            .map(|s| s.manual)
        else {
            return;
        };
        let notes: Vec<usize> = self
            .sounding
            .get(manual)
            .map_or_else(Vec::new, |c| (0..128).filter(|n| c[*n] > 0).collect());
        for n in notes {
            for m in self.pipe_messages(manual, n, Some(index), on) {
                self.push(m);
            }
        }
    }

    fn coupler(&mut self, index: usize, on: bool) {
        let Some(c) = self.couplers_on.get_mut(index) else {
            return;
        };
        if *c == on {
            return;
        }
        *c = on;
        let Some(source) = self
            .organ
            .as_ref()
            .and_then(|o| o.def.couplers.get(index))
            .map(|c| c.source_manual)
        else {
            return;
        };
        let notes: Vec<usize> = self
            .held
            .get(source)
            .map_or_else(Vec::new, |h| (0..128).filter(|n| h[*n]).collect());
        for n in notes {
            for (m, k) in self.coupled(source, n, Some(index)) {
                self.sound(m, k, on);
            }
        }
    }

    fn tremulant(&mut self, index: usize, on: bool) {
        if let Some(t) = self.tremulants_on.get_mut(index) {
            *t = on;
            self.refresh_groups();
        }
    }

    fn enclosure(&mut self, index: usize, value: f32) {
        if let Some(e) = self.enclosure_values.get_mut(index) {
            *e = value.clamp(0.0, 1.0);
            self.refresh_groups();
        }
    }

    /// Send every windchest group its enclosure gain and tremulant state.
    fn refresh_groups(&mut self) {
        let mut out = Vec::new();
        if let Some(org) = &self.organ {
            for (number, wc) in &org.def.windchests {
                let gain: f32 = wc
                    .enclosures
                    .iter()
                    .map(|e| {
                        let i = (*e as usize).saturating_sub(1);
                        let min =
                            org.def.enclosure_min_percent.get(i).copied().unwrap_or(0.0) / 100.0;
                        min + (1.0 - min) * self.enclosure_values.get(i).copied().unwrap_or(1.0)
                    })
                    .product();
                let trem = wc
                    .tremulants
                    .iter()
                    .map(|t| (*t as usize).saturating_sub(1))
                    .find(|i| self.tremulants_on.get(*i).copied().unwrap_or(false))
                    .and_then(|i| org.def.tremulant_params.get(i));
                out.push(Msg::Group {
                    group: *number as usize,
                    gain,
                    tremulant: trem.is_some(),
                    period_s: trem.map_or(0.175, |t| t.period_ms / 1000.0),
                    depth: trem.map_or(0.0, |t| t.amp_mod_depth_percent / 100.0),
                });
            }
        }
        for m in out {
            self.push(m);
        }
    }

    /// Zero-config MIDI plan: channels 1 to 3 play the keyboards in order, channel 4 the pedal.
    fn manual_for_channel(&self, channel: u8) -> Option<usize> {
        manual_for_channel(&self.organ.as_ref()?.def, channel)
    }

    /// Notes play keys; controller 11 (expression) or 7 (volume) on any channel moves every
    /// enclosure.
    fn midi(&mut self, bytes: &[u8]) {
        let [status, data1, rest @ ..] = bytes else {
            return;
        };
        let data2 = rest.first().copied().unwrap_or(0);
        match status & 0xF0 {
            0x90 | 0x80 => {
                let down = status & 0xF0 == 0x90 && data2 > 0;
                if let Some(manual) = self.manual_for_channel(status & 0x0F) {
                    self.key(manual, *data1, down);
                }
            }
            0xB0 if matches!(*data1, 7 | 11) => {
                for i in 0..self.enclosure_values.len() {
                    self.enclosure(i, f32::from(data2) / 127.0);
                }
            }
            _ => {}
        }
    }
}

/// One MIDI input the system offers, and whether it could be opened.
#[derive(Debug, Clone, Serialize)]
pub struct MidiPortStatus {
    pub name: String,
    pub open: bool,
    pub error: Option<String>,
    pub messages: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub audio_device: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub organ: Option<String>,
    pub voices: usize,
    /// Peak output level since the last status call (1.0 = full scale).
    pub peak: f32,
    pub midi_ports: Vec<MidiPortStatus>,
    pub dropped_messages: u64,
}

struct Shared {
    voices: AtomicUsize,
    peak_bits: AtomicU32,
    master_bits: AtomicU32,
}

struct MidiPort {
    name: String,
    error: Option<String>,
    messages: Arc<AtomicU64>,
    _conn: Option<midir::MidiInputConnection<()>>,
}

pub struct Engine {
    control: Arc<Mutex<Control>>,
    shared: Arc<Shared>,
    midi: Vec<MidiPort>,
    device: String,
    sample_rate: u32,
    channels: u16,
    _stream: cpal::Stream,
}

fn lock(c: &Mutex<Control>) -> std::sync::MutexGuard<'_, Control> {
    c.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn panic_control(control: &Mutex<Control>) {
    let mut c = lock(control);
    c.held.fill([false; 128]);
    c.sounding.fill([0; 128]);
    c.push(Msg::AllOff);
}

/// See [`Engine::keys`].
#[derive(Clone)]
pub struct KeyHandle(Arc<Mutex<Control>>);

impl KeyHandle {
    pub fn key(&self, manual: usize, note: u8, down: bool) {
        lock(&self.0).key(manual, note, down);
    }

    /// Release every key at once.
    pub fn panic(&self) {
        panic_control(&self.0);
    }

    /// (name, is_pedal, first MIDI note, key count) of every manual of the loaded organ.
    pub fn manuals(&self) -> Vec<(String, bool, u8, u8)> {
        let c = lock(&self.0);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .manuals
                .iter()
                .map(|m| {
                    (
                        m.name.clone(),
                        m.is_pedal,
                        m.first_midi_note.min(127) as u8,
                        m.keys.min(127) as u8,
                    )
                })
                .collect()
        })
    }
}

impl Engine {
    /// Open the default audio output. Fails with the system's own error text.
    pub fn start() -> Result<Self, CoreError> {
        let host = cpal::default_host();
        let dev = host
            .default_output_device()
            .ok_or_else(|| CoreError::Audio("no default output device".into()))?;
        let device = dev.name().unwrap_or_else(|_| "unknown device".into());
        let cfg = dev
            .default_output_config()
            .map_err(|e| CoreError::Audio(e.to_string()))?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(CoreError::Unsupported(format!(
                "output sample format {:?}",
                cfg.sample_format()
            )));
        }
        let sample_rate = cfg.sample_rate().0;
        let channels = cfg.channels();
        let (tx, mut rx) = rtrb::RingBuffer::<Msg>::new(RING);
        let shared = Arc::new(Shared {
            voices: AtomicUsize::new(0),
            peak_bits: AtomicU32::new(0),
            master_bits: AtomicU32::new(0.25f32.to_bits()),
        });
        let sh = shared.clone();
        let mut sampler = Sampler::new(VOICES, sample_rate as f32);
        let mut scratch = vec![0.0f32; 2 * 8192];
        let ch = usize::from(channels.max(1));
        let stream = dev
            .build_output_stream(
                &cfg.into(),
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    while let Ok(m) = rx.pop() {
                        match m {
                            Msg::On { id, sample } => sampler.note_on(id, sample),
                            Msg::Off { id } => sampler.note_off(id),
                            Msg::AllOff => sampler.all_off(),
                            Msg::Group {
                                group,
                                gain,
                                tremulant,
                                period_s,
                                depth,
                            } => {
                                sampler.set_group_gain(group, gain);
                                sampler.set_group_tremulant(group, tremulant, period_s, depth);
                            }
                        }
                    }
                    let master = f32::from_bits(sh.master_bits.load(Ordering::Relaxed));
                    let mut peak = f32::from_bits(sh.peak_bits.load(Ordering::Relaxed));
                    let mut voices = 0;
                    for block in data.chunks_mut(ch * 8192) {
                        let frames = block.len() / ch;
                        let mix = &mut scratch[..frames * 2];
                        mix.fill(0.0);
                        voices = sampler.process(mix);
                        for (out, m) in block.chunks_exact_mut(ch).zip(mix.as_chunks::<2>().0) {
                            let (l, r) = ((m[0] * master).tanh(), (m[1] * master).tanh());
                            peak = peak.max(l.abs()).max(r.abs());
                            out.fill(0.0);
                            out[0] = l;
                            if ch > 1 {
                                out[1] = r;
                            }
                        }
                    }
                    sh.peak_bits.store(peak.to_bits(), Ordering::Relaxed);
                    sh.voices.store(voices, Ordering::Relaxed);
                },
                |e| eprintln!("audio stream error: {e}"),
                None,
            )
            .map_err(|e| CoreError::Audio(e.to_string()))?;
        stream.play().map_err(|e| CoreError::Audio(e.to_string()))?;
        let control = Arc::new(Mutex::new(Control::empty(tx)));
        Ok(Self {
            control,
            shared,
            midi: Vec::new(),
            device,
            sample_rate,
            channels,
            _stream: stream,
        })
    }

    /// Open every MIDI input the system lists. A port that cannot be opened stays in the list
    /// with its error; none is skipped.
    pub fn open_midi(&mut self) {
        self.midi.clear();
        let probe = match midir::MidiInput::new("organcraft-probe") {
            Ok(p) => p,
            Err(e) => {
                self.midi.push(MidiPort {
                    name: "(MIDI system)".into(),
                    error: Some(e.to_string()),
                    messages: Arc::default(),
                    _conn: None,
                });
                return;
            }
        };
        for port in probe.ports() {
            let name = probe
                .port_name(&port)
                .unwrap_or_else(|_| "unknown port".into());
            let messages = Arc::new(AtomicU64::new(0));
            let (count, control) = (messages.clone(), self.control.clone());
            let result = midir::MidiInput::new("organcraft")
                .map_err(|e| e.to_string())
                .and_then(|mut input| {
                    input.ignore(midir::Ignore::All);
                    input
                        .connect(
                            &port,
                            "organcraft-in",
                            move |_, bytes, _| {
                                count.fetch_add(1, Ordering::Relaxed);
                                lock(&control).midi(bytes);
                            },
                            (),
                        )
                        .map_err(|e| e.to_string())
                });
            let (conn, error) = match result {
                Ok(c) => (Some(c), None),
                Err(e) => (None, Some(e)),
            };
            self.midi.push(MidiPort {
                name,
                error,
                messages,
                _conn: conn,
            });
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Load an organ and make it the playing instrument. All stops start pushed in.
    pub fn load(&mut self, path: &Path) -> Result<LoadReport, CoreError> {
        let organ = load_organ(path, self.sample_rate)?;
        Ok(self.install(organ))
    }

    /// Make an organ loaded elsewhere (for example on a worker thread with
    /// [`load_organ_with_progress`] at this engine's sample rate) the playing instrument.
    pub fn install(&mut self, organ: LoadedOrgan) -> LoadReport {
        let report = organ.report.clone();
        lock(&self.control).install(organ);
        report
    }

    /// (label, manual index, drawn) for every stop of the loaded organ.
    pub fn stops(&self) -> Vec<(String, usize, bool)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.stops
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    (
                        s.label.clone(),
                        s.manual,
                        c.drawn.get(i).copied().unwrap_or(false),
                    )
                })
                .collect()
        })
    }

    /// (name, is_pedal, first MIDI note, key count) for every manual of the loaded organ.
    pub fn manuals(&self) -> Vec<(String, bool, u8, u8)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .manuals
                .iter()
                .map(|m| {
                    (
                        m.name.clone(),
                        m.is_pedal,
                        m.first_midi_note.min(127) as u8,
                        m.keys.min(127) as u8,
                    )
                })
                .collect()
        })
    }

    /// Notes currently sounding on each manual: played directly, by MIDI or through a coupler.
    pub fn keys_down(&self) -> Vec<Vec<u8>> {
        let c = lock(&self.control);
        c.sounding
            .iter()
            .map(|m| (0..128u8).filter(|n| m[usize::from(*n)] > 0).collect())
            .collect()
    }

    pub fn set_stop(&self, index: usize, on: bool) {
        lock(&self.control).stop(index, on);
    }

    pub fn set_all_stops(&self, on: bool) {
        let mut c = lock(&self.control);
        for i in 0..c.drawn.len() {
            c.stop(i, on);
        }
    }

    /// (name, on) for every coupler of the loaded organ.
    pub fn couplers(&self) -> Vec<(String, bool)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .couplers
                .iter()
                .enumerate()
                .map(|(i, k)| {
                    (
                        k.name.clone(),
                        c.couplers_on.get(i).copied().unwrap_or(false),
                    )
                })
                .collect()
        })
    }

    /// Where each coupler goes: (manual it is drawn on, manual it adds), both as indexes into
    /// `manuals()`. `None` when the destination is not a manual of this organ.
    pub fn coupler_routes(&self) -> Vec<(usize, Option<usize>)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .couplers
                .iter()
                .map(|k| {
                    let dest = format!("Manual{:03}", k.destination_manual);
                    let to = o
                        .def
                        .manuals
                        .iter()
                        .position(|m| m.group.eq_ignore_ascii_case(&dest));
                    (k.source_manual, to)
                })
                .collect()
        })
    }

    /// (name, on) for every tremulant of the loaded organ.
    pub fn tremulants(&self) -> Vec<(String, bool)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .tremulants
                .iter()
                .enumerate()
                .map(|(i, t)| {
                    (
                        t.name.clone(),
                        c.tremulants_on.get(i).copied().unwrap_or(false),
                    )
                })
                .collect()
        })
    }

    /// (name, position 0.0 closed to 1.0 open) for every enclosure of the loaded organ.
    pub fn enclosures(&self) -> Vec<(String, f32)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .enclosures
                .iter()
                .enumerate()
                .map(|(i, e)| {
                    (
                        e.name.clone(),
                        c.enclosure_values.get(i).copied().unwrap_or(1.0),
                    )
                })
                .collect()
        })
    }

    pub fn set_coupler(&self, index: usize, on: bool) {
        lock(&self.control).coupler(index, on);
    }

    pub fn set_tremulant(&self, index: usize, on: bool) {
        lock(&self.control).tremulant(index, on);
    }

    pub fn set_enclosure(&self, index: usize, position: f32) {
        lock(&self.control).enclosure(index, position);
    }

    pub fn key(&self, manual: usize, note: u8, down: bool) {
        lock(&self.control).key(manual, note, down);
    }

    pub fn panic(&self) {
        panic_control(&self.control);
    }

    /// A cheap, sendable handle that can press and release keys from another thread (the MIDI
    /// file player). It reaches the same control state as the window and MIDI input.
    pub fn keys(&self) -> KeyHandle {
        KeyHandle(Arc::clone(&self.control))
    }

    pub fn set_master_gain(&self, gain: f32) {
        self.shared
            .master_bits
            .store(gain.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
    }

    /// Measured state. Reading it resets the peak meter.
    pub fn status(&self) -> EngineStatus {
        let c = lock(&self.control);
        EngineStatus {
            audio_device: self.device.clone(),
            sample_rate: self.sample_rate,
            channels: self.channels,
            organ: c.organ.as_ref().map(|o| o.def.church_name.clone()),
            voices: self.shared.voices.load(Ordering::Relaxed),
            peak: f32::from_bits(self.shared.peak_bits.swap(0, Ordering::Relaxed)),
            midi_ports: self
                .midi
                .iter()
                .map(|p| MidiPortStatus {
                    name: p.name.clone(),
                    open: p.error.is_none(),
                    error: p.error.clone(),
                    messages: p.messages.load(Ordering::Relaxed),
                })
                .collect(),
            dropped_messages: c.dropped,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(channels: u16, bits: u16, data: &[u8]) -> Vec<u8> {
        let mut v = Vec::new();
        v.extend_from_slice(b"RIFF");
        v.extend_from_slice(&((36 + data.len()) as u32).to_le_bytes());
        v.extend_from_slice(b"WAVEfmt ");
        v.extend_from_slice(&16u32.to_le_bytes());
        v.extend_from_slice(&1u16.to_le_bytes());
        v.extend_from_slice(&channels.to_le_bytes());
        v.extend_from_slice(&44_100u32.to_le_bytes());
        let align = channels * bits / 8;
        v.extend_from_slice(&(44_100 * u32::from(align)).to_le_bytes());
        v.extend_from_slice(&align.to_le_bytes());
        v.extend_from_slice(&bits.to_le_bytes());
        v.extend_from_slice(b"data");
        v.extend_from_slice(&(data.len() as u32).to_le_bytes());
        v.extend_from_slice(data);
        v
    }

    #[test]
    fn decodes_16_bit_mono_to_stereo() {
        let (data, meta) = decode_wav(&wav(1, 16, &[0x00, 0x40, 0x00, 0xC0])).unwrap();
        assert_eq!(&data[..], &[0.5, 0.5, -0.5, -0.5]);
        assert_eq!(meta.format.unwrap().data_frames, 2);
    }

    #[test]
    fn decodes_24_bit_stereo_with_sign() {
        let (data, _) = decode_wav(&wav(2, 24, &[0x00, 0x00, 0x40, 0x00, 0x00, 0xC0])).unwrap();
        assert_eq!(&data[..], &[0.5, -0.5]);
    }

    #[test]
    fn refuses_formats_it_cannot_play() {
        assert!(matches!(
            decode_wav(&wav(1, 8, &[0, 0])),
            Err(CoreError::Unsupported(_))
        ));
        assert!(matches!(
            decode_wav(&wav(6, 16, &[0; 12])),
            Err(CoreError::Unsupported(_))
        ));
    }

    #[test]
    fn loading_a_missing_organ_is_an_error() {
        assert!(load_organ(Path::new("no/such/organ.organ"), 48_000).is_err());
    }
}
