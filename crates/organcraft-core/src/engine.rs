//! The playing engine: loads an organ's pipes, opens the audio output and every MIDI input,
//! and turns keys and stops into sampler voices.
//!
//! Threads: the audio callback owns the sampler and only reads a lock-free ring buffer. MIDI
//! callbacks and the UI share the console state behind a mutex and push messages into that
//! ring. Nothing here reports a state it has not measured.
//!
//! Enclosures (with wooden-shutter low-pass darkening) and synthesised tremulants (level and
//! pitch) act per windchest group as the definition routes them; couplers add keys on their
//! destination manual and honour `UnisonOff`. Finished and stolen sample buffers are returned
//! over a second lock-free ring so the audio callback never deallocates.

use crate::midi_input::{self, InputRoutes, MidiEvent, MidiLog, Route, RouteResolved};
use crate::midi_ready::{midi_answers, NO_ANSWER};
use crate::CoreError;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use organcraft_dsp::convolver::{PreparedIr, StereoConvolver};
use organcraft_dsp::reverb::ChurchReverb;
use organcraft_dsp::sampler::{
    soft_limit, PipeSample, ReleaseSample, SampleBuf, StopVoicing, MAX_OUTPUT_PAIRS,
};
pub use organcraft_dsp::Vibrato;
use organcraft_dsp::{DualRotorCabinet, TonewheelEngine, DRAWBARS};
use organcraft_odf::{odf, riff, temperament};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

const VOICES: usize = 2048;
const RING: usize = 8192;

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
    Tuning {
        a4_hz: f64,
        transpose: i8,
        offsets_cents: [f64; 12],
    },
    Reverb {
        wet: f32,
        room_size: f32,
        damping: f32,
    },
    TwMode(bool),
    TwKey {
        note: u8,
        down: bool,
    },
    TwDrawbar {
        index: usize,
        position: u8,
    },
    TwRotary(bool),
    TwPercussion {
        on: bool,
        third: bool,
        fast: bool,
    },
    TwDrive(f32),
    TwVibrato(Vibrato),
    /// Expression (swell pedal) for the tonewheel voice, 0.0 to 1.0.
    TwExpression(f32),
    /// Amplitude tremolo on the tonewheel voice.
    TwTremolo {
        on: bool,
        rate_hz: f32,
        depth: f32,
    },
    Ir {
        ir: Option<Arc<PreparedIr>>,
        wet: f32,
    },
    StopVoicing {
        stop_idx: usize,
        voicing: StopVoicing,
    },
    ResetVoicing,
    MaxVoices(usize),
    WindDepth(f32),
    GroupBus {
        group: usize,
        pair: u8,
    },
}

/// Persisted per-stop voicing overrides (`gain_db`, `tuning_cents`, `pan`, `brightness_db`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, serde::Deserialize)]
pub struct StopVoicingParams {
    pub gain_db: f32,
    pub tuning_cents: f32,
    pub pan: f32,
    #[serde(default)]
    pub brightness_db: f32,
}

impl StopVoicingParams {
    /// Convert to DSP multipliers (`StopVoicing`).
    pub fn to_dsp(self) -> StopVoicing {
        StopVoicing::from_params_with_eq(
            self.gain_db,
            self.tuning_cents,
            self.pan,
            self.brightness_db,
        )
    }

    /// True if all values are neutral (0 dB, 0 cents, center pan, 0 dB brightness).
    pub fn is_neutral(self) -> bool {
        self.gain_db.abs() < 1e-4
            && self.tuning_cents.abs() < 1e-4
            && self.pan.abs() < 1e-4
            && self.brightness_db.abs() < 1e-4
    }
}

/// Snapshot of the built-in tonewheel voice and rotary speaker state.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TonewheelState {
    pub enabled: bool,
    pub drawbars: [u8; DRAWBARS],
    pub rotary_fast: bool,
    pub perc_on: bool,
    pub perc_third: bool,
    pub perc_fast: bool,
    pub drive: f32,
    pub vibrato: &'static str,
}

impl Default for TonewheelState {
    fn default() -> Self {
        Self {
            enabled: false,
            drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            rotary_fast: false,
            perc_on: false,
            perc_third: false,
            perc_fast: true,
            drive: 0.0,
            vibrato: Vibrato::Off.as_str(),
        }
    }
}

/// What loading an organ actually did.
#[derive(Debug, Clone, Serialize)]
pub struct LoadReport {
    pub path: PathBuf,
    pub church_name: String,
    pub stops: usize,
    pub skipped_stops: usize,
    pub pipes_loaded: usize,
    pub pipes_silent: usize,
    pub sample_files: usize,
    pub sample_megabytes: f64,
    pub seconds: f64,
    pub problems: Vec<String>,
    pub not_applied: Vec<String>,
}

/// One stop of a loaded organ. A clone shares the samples.
#[derive(Clone)]
pub struct LoadedStop {
    pub group: String,
    pub label: String,
    pub manual: usize,
    /// False when the stop was excluded via selective rank loading to save RAM.
    pub loaded: bool,
    /// Pipes to play for each MIDI note on the stop's manual (one per sounding rank/variant).
    by_note: Vec<Vec<Arc<PipeSample>>>,
    /// Wave-tremulant mode for each entry in `by_note` (parallel indices).
    by_note_trem: Vec<Vec<odf::TremulantMode>>,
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
    /// Return the first loaded pipe sample for a MIDI note, if this stop has one.
    pub fn pipe(&self, note: u8) -> Option<&Arc<PipeSample>> {
        self.by_note.get(usize::from(note)).and_then(|v| v.first())
    }

    /// Return all loaded pipe samples (across every rank of this stop) for a MIDI note.
    pub fn pipes(&self, note: u8) -> &[Arc<PipeSample>] {
        self.by_note
            .get(usize::from(note))
            .map_or(&[], Vec::as_slice)
    }
}

/// An organ in memory. A clone shares the samples.
#[derive(Clone)]
pub struct LoadedOrgan {
    pub def: odf::OrganDef,
    pub stops: Vec<LoadedStop>,
    pub report: LoadReport,
}

/// Decode a PCM WAV into interleaved stereo `i16` plus its loop and release positions.
pub fn decode_wav(bytes: &[u8]) -> Result<(SampleBuf, riff::SamplerMeta), CoreError> {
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
    let samples: Vec<i16> = match (fmt.format_tag, fmt.bits_per_sample) {
        (1 | 0xFFFE, 16) => raw
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]]))
            .collect(),
        (1 | 0xFFFE, 24) => raw
            .as_chunks::<3>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[1], b[2]]))
            .collect(),
        (3, 32) => raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| (f32::from_le_bytes(*b).clamp(-1.0, 1.0) * 32_767.0).round() as i16)
            .collect(),
        (1 | 0xFFFE, 32) => raw
            .as_chunks::<4>()
            .0
            .iter()
            .map(|b| (i32::from_le_bytes(*b) >> 16) as i16)
            .collect(),
        (tag, bits) => {
            return Err(CoreError::Unsupported(format!(
                "WAV format tag {tag} with {bits} bits"
            )))
        }
    };
    let stereo: Vec<i16> = if ch == 2 {
        samples
    } else {
        samples.iter().flat_map(|v| [*v, *v]).collect()
    };
    Ok((SampleBuf::from_interleaved(stereo.into()), meta))
}

/// A decoded sample file and its loop and release markers; `None` when it could not be read.
type DecodedSample = Option<(SampleBuf, riff::SamplerMeta)>;

/// Decode one sample file: a PCM WAV, or a WavPack stream (organ packages store those under
/// a `.wav` name).
pub fn decode_sample(bytes: &[u8]) -> Result<(SampleBuf, riff::SamplerMeta), CoreError> {
    if bytes.starts_with(b"wvpk") {
        decode_wav(&crate::source::wavpack_to_wav(bytes)?)
    } else {
        decode_wav(bytes)
    }
}

/// One sample file's decoding outcome, keyed by its lower-cased path.
type DecodeOutcome = (String, Result<(SampleBuf, riff::SamplerMeta), String>);

/// How far a load has got, readable from another thread while it runs. Each sample file counts
/// twice: once when it has been read, once when it has been decoded.
#[derive(Debug, Default)]
pub struct LoadProgress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    /// Set from another thread to stop the load early (it then fails with `Interrupted`).
    pub cancel: std::sync::atomic::AtomicBool,
}

impl LoadProgress {
    /// Whether the load was asked to stop.
    pub fn cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }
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

fn load_cancelled() -> CoreError {
    CoreError::Io(std::io::Error::new(
        std::io::ErrorKind::Interrupted,
        "loading was cancelled",
    ))
}

/// Voicing overrides by stop group name (`Stop003`); neutral stops are left out.
pub type VoicingMap = std::collections::BTreeMap<String, StopVoicingParams>;

/// The sound system. Use this instead of cpal's own `default_host`.
///
/// On Windows cpal keeps one device list for the whole program, made by the first thread that
/// asks. Windows takes it away when that thread ends and no other one uses the sound system: the
/// next question then ends the program. So the first question comes from a thread that stays.
pub fn sound_host() -> cpal::Host {
    static KEEPER: std::sync::Once = std::sync::Once::new();
    KEEPER.call_once(|| {
        let (ready, wait) = std::sync::mpsc::channel();
        let keeper = std::thread::Builder::new()
            .name("sound-system".into())
            .spawn(move || {
                let _ = cpal::default_host().default_output_device();
                let _ = ready.send(());
                loop {
                    std::thread::park();
                }
            });
        if keeper.is_ok() {
            let _ = wait.recv();
        }
    });
    cpal::default_host()
}

/// The name an organ's saved files go by: its church name, or its path when it has none.
pub fn organ_id(path: &Path, church_name: &str) -> String {
    if church_name.is_empty() {
        path.display().to_string()
    } else {
        church_name.to_owned()
    }
}

/// `%LOCALAPPDATA%\organcraft\<name>`.
pub(crate) fn data_folder(name: &str) -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir)
        .join("organcraft")
        .join(name)
}

/// The file in `dir` that belongs to the organ `organ_id`.
pub(crate) fn per_organ_file(dir: &Path, organ_id: &str) -> PathBuf {
    let slug: String = organ_id
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .collect();
    dir.join(format!(
        "{}.json",
        if slug.is_empty() { "organ" } else { &slug }
    ))
}

/// The voicing saved in `file`; empty when there is no such file.
pub(crate) fn read_voicing(file: &Path) -> Result<VoicingMap, CoreError> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(VoicingMap::new()),
        Err(e) => return Err(e.into()),
    };
    serde_json::from_str(&text).map_err(|e| {
        CoreError::BadParams(format!(
            "the saved voicing in {} cannot be read ({e}); the stops sound as recorded",
            file.display()
        ))
    })
}

/// Save `voicing` to `file`; without any the file goes away.
pub(crate) fn write_voicing(file: &Path, voicing: &VoicingMap) -> std::io::Result<()> {
    if voicing.is_empty() {
        return match std::fs::remove_file(file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(
        file,
        serde_json::to_string_pretty(voicing).map_err(std::io::Error::other)?,
    )
}

/// Path to the persisted selective-rank-loading exclusion list for `organ_id`.
pub fn rank_load_path(organ_id: &str) -> PathBuf {
    per_organ_file(&data_folder("rank_load"), organ_id)
}

/// Read the persisted set of excluded stop group names (e.g. `Stop003`) for `organ_id`.
pub fn load_rank_exclusions(organ_id: &str) -> std::collections::BTreeSet<String> {
    let path = rank_load_path(organ_id);
    std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default()
}

/// Save the set of excluded stop group names for `organ_id` (deletes the file when empty).
pub fn save_rank_exclusions(
    organ_id: &str,
    excluded: &std::collections::BTreeSet<String>,
) -> std::io::Result<()> {
    let path = rank_load_path(organ_id);
    if excluded.is_empty() {
        let _ = std::fs::remove_file(&path);
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let json = serde_json::to_string_pretty(excluded).map_err(std::io::Error::other)?;
    std::fs::write(&path, json)
}

/// [`load_organ`], counting files into `progress` as it goes; stops early (with an
/// `Interrupted` error) when `progress.cancel` is set. Honors persisted selective rank
/// exclusions in `%LOCALAPPDATA%\organcraft\rank_load\<organ>.json`.
pub fn load_organ_with_progress(
    path: &Path,
    output_rate: u32,
    progress: &LoadProgress,
) -> Result<LoadedOrgan, CoreError> {
    load_organ_excluding(path, output_rate, progress, None)
}

/// Like [`load_organ_with_progress`], with an explicit optional set of stop group names
/// (`Stop001`, ...) to skip decoding so their samples consume zero RAM.
pub fn load_organ_excluding(
    path: &Path,
    output_rate: u32,
    progress: &LoadProgress,
    explicit_excluded: Option<&std::collections::BTreeSet<String>>,
) -> Result<LoadedOrgan, CoreError> {
    let started = Instant::now();
    let mut source = crate::source::OrganSource::open(path)?;
    let def = source.definition()?;
    let organ_id = organ_id(path, &def.church_name);
    let persisted_excluded;
    let excluded = match explicit_excluded {
        Some(set) => set,
        None => {
            persisted_excluded = load_rank_exclusions(&organ_id);
            &persisted_excluded
        }
    };
    let mut problems: Vec<String> = Vec::new();
    // Which sample files does this organ use? Each is read once, however many pipes share it.
    let mut wanted: Vec<(String, String)> = Vec::new();
    let mut seen: std::collections::HashSet<String> = std::collections::HashSet::new();
    for m in &def.manuals {
        for s in &m.stops {
            if excluded.contains(&s.group) {
                continue;
            }
            for note in 0..128u32 {
                let (pipes, _) = def.resolve_pipes_for_note(m, &s.group, note);
                for res in pipes {
                    for path in std::iter::once(&res.path)
                        .chain(res.alt_attacks.iter().map(|a| &a.path))
                        .chain(res.releases.iter().map(|r| &r.path))
                    {
                        let rel = path.replace('\\', "/");
                        let key = rel.to_ascii_lowercase();
                        if seen.insert(key.clone()) {
                            wanted.push((key, rel));
                        }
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
            let bytes = if progress.cancelled() {
                Err(load_cancelled())
            } else {
                source.read(&rel)
            };
            progress.done.fetch_add(1, Ordering::Relaxed);
            (key, rel, bytes)
        })
        .collect();
    if progress.cancelled() {
        return Err(load_cancelled());
    }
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
                                Ok(_) if progress.cancelled() => Err(String::from("cancelled")),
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
    if progress.cancelled() {
        return Err(load_cancelled());
    }
    let mut bytes = 0u64;
    let mut cache: HashMap<String, DecodedSample> = HashMap::with_capacity(decoded.len());
    for (key, result) in decoded {
        match result {
            Ok(v) => {
                // Count what is held in memory: decoded stereo i16 (2 bytes per sample).
                bytes += (v.0.pcm.len() * 2) as u64;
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
    let (mut loaded, mut silent, mut skipped_stops) = (0usize, 0usize, 0usize);
    let mut stops = Vec::new();
    for (mi, m) in def.manuals.iter().enumerate() {
        for s in &m.stops {
            let stop_idx = stops.len().min(u16::MAX as usize) as u16;
            let mut by_note: Vec<Vec<Arc<PipeSample>>> = vec![Vec::new(); 128];
            let mut by_note_trem: Vec<Vec<odf::TremulantMode>> = vec![Vec::new(); 128];
            let is_excluded = excluded.contains(&s.group);
            if is_excluded {
                skipped_stops += 1;
            }
            let build_variant = |sustain: &SampleBuf,
                                 meta: &riff::SamplerMeta,
                                 alt_sustains: Vec<SampleBuf>,
                                 releases_in: &[&odf::ReleaseDef],
                                 res: &odf::ResolvedPipe,
                                 note: u32|
             -> Arc<PipeSample> {
                let frames = sustain.frames;
                let rate = meta.format.as_ref().map_or(output_rate, |f| f.sample_rate);
                let loops: Vec<(usize, usize)> = meta
                    .loops
                    .iter()
                    .map(|l| {
                        (
                            l.start_frame as usize,
                            (l.end_frame as usize + 1).min(frames),
                        )
                    })
                    .filter(|(a, b)| b > a)
                    .collect();
                let max_loop_end = loops.iter().map(|&(_, b)| b).max().unwrap_or(0);
                let mut releases: Vec<ReleaseSample> = releases_in
                    .iter()
                    .filter_map(|r| {
                        let k = r.path.replace('\\', "/").to_ascii_lowercase();
                        let Some(Some((tail, _))) = cache.get(&k) else {
                            return None;
                        };
                        Some(ReleaseSample {
                            buf: tail.clone(),
                            start_frame: 0,
                            max_key_press_ms: r.max_key_press_ms,
                        })
                    })
                    .collect();
                if releases.is_empty() {
                    if let Some(cue) = meta
                        .cue_frames
                        .first()
                        .map(|c| *c as usize)
                        .filter(|c| *c >= max_loop_end && *c + 1 < frames)
                    {
                        releases.push(ReleaseSample {
                            buf: sustain.clone(),
                            start_frame: cue,
                            max_key_press_ms: None,
                        });
                    }
                }
                Arc::new(PipeSample {
                    sustain: sustain.clone(),
                    alt_sustains: alt_sustains.into_boxed_slice(),
                    loops: loops.into_boxed_slice(),
                    releases: releases.into_boxed_slice(),
                    gain: res.gain,
                    group: res.windchest_group.min(15) as u8,
                    stop_idx,
                    pitch_class: (note % 12) as u8,
                    step: f64::from(rate) / f64::from(output_rate.max(1))
                        * (f64::from(res.pitch_correction_cents) / 1200.0).exp2(),
                })
            };
            for note in if is_excluded { 0..0u32 } else { 0..128u32 } {
                let (resolved, missing) = def.resolve_pipes_for_note(m, &s.group, note);
                silent += missing;
                for res in resolved {
                    let rel = res.path.replace('\\', "/");
                    let Some(Some((sustain, meta))) = cache.get(&rel.to_ascii_lowercase()) else {
                        silent += 1;
                        continue;
                    };
                    let has_trem_alt = res
                        .alt_attacks
                        .iter()
                        .any(|a| a.tremulant == odf::TremulantMode::Tremulant);
                    let has_nontrem_alt = res
                        .alt_attacks
                        .iter()
                        .any(|a| a.tremulant == odf::TremulantMode::NonTremulant);
                    let split_wave = (res.tremulant != odf::TremulantMode::Tremulant
                        && has_trem_alt)
                        || (res.tremulant == odf::TremulantMode::Tremulant && has_nontrem_alt);
                    if split_wave {
                        let collect_alts =
                            |want_trem: bool| -> Vec<(&SampleBuf, &riff::SamplerMeta)> {
                                res.alt_attacks
                                    .iter()
                                    .filter(|a| a.tremulant.matches_wave(want_trem))
                                    .filter_map(|a| {
                                        let k = a.path.replace('\\', "/").to_ascii_lowercase();
                                        match cache.get(&k) {
                                            Some(Some((buf, m))) => Some((buf, m)),
                                            _ => None,
                                        }
                                    })
                                    .collect()
                            };
                        let collect_rels = |want_trem: bool| -> Vec<&odf::ReleaseDef> {
                            res.releases
                                .iter()
                                .filter(|r| r.tremulant.matches_wave(want_trem))
                                .collect()
                        };
                        let primary_is_trem = res.tremulant == odf::TremulantMode::Tremulant;
                        // Non-tremulant variant.
                        let non_alts = collect_alts(false);
                        let non_rels = collect_rels(false);
                        if !primary_is_trem {
                            let alts = non_alts.iter().map(|(b, _)| (*b).clone()).collect();
                            by_note[note as usize]
                                .push(build_variant(sustain, meta, alts, &non_rels, &res, note));
                            by_note_trem[note as usize].push(odf::TremulantMode::NonTremulant);
                        } else if let Some((first_buf, first_meta)) = non_alts.first() {
                            let alts = non_alts.iter().skip(1).map(|(b, _)| (*b).clone()).collect();
                            by_note[note as usize].push(build_variant(
                                first_buf, first_meta, alts, &non_rels, &res, note,
                            ));
                            by_note_trem[note as usize].push(odf::TremulantMode::NonTremulant);
                        }
                        // Tremulant variant.
                        let trem_alts = collect_alts(true);
                        let trem_rels = collect_rels(true);
                        if primary_is_trem {
                            let alts = trem_alts.iter().map(|(b, _)| (*b).clone()).collect();
                            by_note[note as usize]
                                .push(build_variant(sustain, meta, alts, &trem_rels, &res, note));
                            by_note_trem[note as usize].push(odf::TremulantMode::Tremulant);
                        } else if let Some((first_buf, first_meta)) = trem_alts.first() {
                            let alts = trem_alts
                                .iter()
                                .skip(1)
                                .map(|(b, _)| (*b).clone())
                                .collect();
                            by_note[note as usize].push(build_variant(
                                first_buf, first_meta, alts, &trem_rels, &res, note,
                            ));
                            by_note_trem[note as usize].push(odf::TremulantMode::Tremulant);
                        }
                    } else {
                        let alt_sustains: Vec<SampleBuf> = res
                            .alt_attacks
                            .iter()
                            .filter_map(|a| {
                                let k = a.path.replace('\\', "/").to_ascii_lowercase();
                                match cache.get(&k) {
                                    Some(Some((alt, _))) => Some(alt.clone()),
                                    _ => None,
                                }
                            })
                            .collect();
                        let rels: Vec<&odf::ReleaseDef> = res.releases.iter().collect();
                        by_note[note as usize].push(build_variant(
                            sustain,
                            meta,
                            alt_sustains,
                            &rels,
                            &res,
                            note,
                        ));
                        by_note_trem[note as usize].push(res.tremulant);
                    }
                    loaded += 1;
                }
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
                loaded: !is_excluded,
                by_note,
                by_note_trem,
            });
        }
    }
    let mut not_applied = Vec::new();
    let has_synth_trem = def
        .tremulant_params
        .iter()
        .any(|t| t.kind == odf::TremulantType::Synth);
    if has_synth_trem {
        not_applied
            .push("synthesised tremulants use OrganCraft's level-and-pitch LFO model".to_owned());
    }
    let report = LoadReport {
        path: path.to_owned(),
        church_name: def.church_name.clone(),
        stops: stops.len(),
        skipped_stops,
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

/// For each stop, the switch that serves as its drawknob: a stop with `Function=And` over
/// switches, one of which no other stop refers to. GrandOrgue shows that switch as the stop's
/// knob, so drawing the stop means turning the switch on.
fn own_switches(organ: &LoadedOrgan) -> Vec<Option<usize>> {
    let refs = |s: &LoadedStop| -> Vec<u32> {
        organ
            .def
            .stop_details
            .get(&s.group)
            .filter(|d| d.function == odf::SwitchFunction::And)
            .map(|d| d.switch_refs.clone())
            .unwrap_or_default()
    };
    let mut uses: std::collections::HashMap<u32, usize> = std::collections::HashMap::new();
    for s in &organ.stops {
        for r in refs(s) {
            *uses.entry(r).or_default() += 1;
        }
    }
    organ
        .stops
        .iter()
        .map(|s| {
            let unique: Vec<usize> = refs(s)
                .into_iter()
                .filter(|r| uses.get(r) == Some(&1))
                .filter_map(|r| r.checked_sub(1).map(|r| r as usize))
                .filter(|&r| r < organ.def.switch_defaults.len())
                .collect();
            let name = |r: usize| {
                organ
                    .def
                    .switches
                    .get(r)
                    .map(|c| c.name.trim().to_lowercase())
                    .unwrap_or_default()
            };
            let label = s.label.trim().to_lowercase();
            // A switch named like the stop is its knob, even when other stops use it too (sets
            // wire a "stopknob noise" stop to the same knob switch, as the Burea choir organ does).
            // Otherwise only a single private switch is taken, so a stop with two private
            // switches keeps the old behaviour.
            let named = refs(s)
                .into_iter()
                .filter_map(|r| r.checked_sub(1).map(|r| r as usize))
                .filter(|&r| r < organ.def.switch_defaults.len())
                .find(|&r| {
                    let n = name(r);
                    !n.is_empty() && (label.starts_with(&n) || n.starts_with(&label))
                });
            named.or_else(|| (unique.len() == 1).then(|| unique[0]))
        })
        .collect()
}

/// Whether stop `index` sounds: its drawn state combined with its switches.
fn stop_effective_in(
    org: &LoadedOrgan,
    drawn: &[bool],
    switches_on: &[bool],
    index: usize,
) -> bool {
    let d = drawn.get(index).copied().unwrap_or(false);
    let Some(stop) = org.stops.get(index) else {
        return d;
    };
    match org.def.stop_details.get(&stop.group) {
        Some(det) => det.function.eval(d, &det.switch_refs, switches_on),
        None => d,
    }
}

struct Control {
    organ: Option<LoadedOrgan>,
    tx: rtrb::Producer<Msg>,
    trash_rx: rtrb::Consumer<Arc<PipeSample>>,
    ir_trash_rx: rtrb::Consumer<Arc<PreparedIr>>,
    drawn: Vec<bool>,
    /// For a stop that sounds only through `Function=And` switches (Pitea and many other
    /// modern sets), the switch that is its drawknob: the one no other stop refers to.
    own_switch: Vec<Option<usize>>,
    /// The manual (index into the definition's manuals) each coupler adds, resolved at install.
    coupler_dest: Vec<Option<usize>>,
    /// Keys physically held, per manual.
    held: Vec<[bool; 128]>,
    /// How many sources (the key itself, couplers) currently sound each key, per manual.
    sounding: Vec<[u8; 128]>,
    couplers_on: Vec<bool>,
    tremulants_on: Vec<bool>,
    /// Per-windchest-group active wave-tremulant state (`0..16`, stack-only so zero allocations).
    wave_trem_on: [bool; 16],
    /// Per-stop live voicing overrides (indexed by stop index).
    stop_voicing: Vec<StopVoicingParams>,
    /// Active polyphony cap (`16..=VOICES`).
    max_voices: usize,
    /// 2nd-order windchest bellows depth (`0.0` = steady / off, `1.0` = Baroque wind).
    wind_depth: f32,
    /// Stereo output pair (`0..MAX_OUTPUT_PAIRS`) per windchest group (`0..16`).
    group_bus: [u8; 16],
    switches_on: Vec<bool>,
    /// Enclosure positions, 0.0 closed to 1.0 open.
    enclosure_values: Vec<f32>,
    temperament: temperament::Temperament,
    a4_hz: f64,
    transpose: i8,
    reverb: (f32, f32, f32),
    ir_path: Option<PathBuf>,
    ir_wet: f32,
    crescendo: f32,
    tonewheel: TonewheelState,
    midi_map: crate::midi_map::MidiMap,
    learn_target: Option<crate::midi_map::MidiTarget>,
    /// Saved per-input routes, and where they are saved (`None`: not written to disk).
    input_routes: InputRoutes,
    routes_path: Option<PathBuf>,
    /// Names of the open MIDI inputs, by port index.
    port_names: Vec<String>,
    /// `input_routes` looked up against the loaded organ, by port index.
    routes: Vec<[RouteResolved; 16]>,
    /// Last expression (CC 7/11 or the plug-in's swell), 0.0 to 1.0.
    expression: f32,
    dropped: u64,
    /// The counters shared with the renderer and the console handles (`changes`).
    shared: Arc<Shared>,
    /// Room for one flag per stop, coupler and tremulant, sized at install, so applying a
    /// registration (a plug-in's Program Change, on the audio thread) does not allocate.
    scratch: Vec<Option<bool>>,
}

impl Control {
    fn empty(
        tx: rtrb::Producer<Msg>,
        trash_rx: rtrb::Consumer<Arc<PipeSample>>,
        ir_trash_rx: rtrb::Consumer<Arc<PreparedIr>>,
        midi_map: crate::midi_map::MidiMap,
        shared: Arc<Shared>,
    ) -> Self {
        Self {
            shared,
            organ: None,
            tx,
            trash_rx,
            ir_trash_rx,
            drawn: Vec::new(),
            scratch: Vec::new(),
            own_switch: Vec::new(),
            coupler_dest: Vec::new(),
            held: Vec::new(),
            sounding: Vec::new(),
            couplers_on: Vec::new(),
            tremulants_on: Vec::new(),
            wave_trem_on: [false; 16],
            stop_voicing: Vec::new(),
            max_voices: VOICES,
            wind_depth: 0.0,
            group_bus: [0; 16],
            switches_on: Vec::new(),
            enclosure_values: Vec::new(),
            temperament: temperament::Temperament::Equal,
            a4_hz: 440.0,
            transpose: 0,
            reverb: (0.0, 0.87, 0.45),
            ir_path: None,
            ir_wet: 0.0,
            crescendo: 0.0,
            tonewheel: TonewheelState::default(),
            midi_map,
            learn_target: None,
            input_routes: InputRoutes::default(),
            routes_path: None,
            port_names: Vec::new(),
            routes: Vec::new(),
            expression: 1.0,
            dropped: 0,
        }
    }

    fn drain_trash(&mut self) {
        while self.trash_rx.pop().is_ok() {}
        while self.ir_trash_rx.pop().is_ok() {}
    }

    /// Make `organ` the playing instrument: stops in, couplers and tremulants off, swell open.
    fn install(&mut self, organ: LoadedOrgan) {
        self.shared.changes.fetch_add(1, Ordering::Relaxed);
        self.drain_trash();
        self.push(Msg::AllOff);
        self.drawn = vec![false; organ.stops.len()];
        self.scratch = Vec::with_capacity(
            organ.stops.len()
                + organ.def.couplers.len()
                + organ.def.tremulants.len()
                + organ.def.switches.len(),
        );
        self.held = vec![[false; 128]; organ.def.manuals.len()];
        self.sounding = vec![[0; 128]; organ.def.manuals.len()];
        self.couplers_on = vec![false; organ.def.couplers.len()];
        self.tremulants_on = vec![false; organ.def.tremulants.len()];
        self.wave_trem_on = [false; 16];
        self.stop_voicing = vec![StopVoicingParams::default(); organ.stops.len()];
        self.push(Msg::ResetVoicing);
        self.switches_on = organ.def.switch_defaults.clone();
        self.enclosure_values = vec![1.0; organ.def.enclosures.len()];
        self.own_switch = own_switches(&organ);
        self.coupler_dest = organ
            .def
            .couplers
            .iter()
            .map(|c| {
                let group = format!("Manual{:03}", c.destination_manual);
                organ
                    .def
                    .manuals
                    .iter()
                    .position(|m| m.group.eq_ignore_ascii_case(&group))
            })
            .collect();
        // A stop whose drawknob is a switch passes its own input: the switch decides.
        for (d, own) in self.drawn.iter_mut().zip(&self.own_switch) {
            *d = own.is_some();
        }
        self.organ = Some(organ);
        self.rebuild_routes();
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
        self.push_tuning();
    }

    fn push(&mut self, m: Msg) {
        self.drain_trash();
        if self.tx.push(m).is_err() {
            self.dropped += 1;
        }
    }

    fn push_tuning(&mut self) {
        let offsets_cents = temperament::offsets_cents(self.temperament);
        self.push(Msg::Tuning {
            a4_hz: self.a4_hz,
            transpose: self.transpose,
            offsets_cents,
        });
    }

    fn set_tuning(&mut self, temp: temperament::Temperament, a4_hz: f64, transpose: i8) {
        self.temperament = temp;
        self.a4_hz = a4_hz.clamp(350.0, 520.0);
        self.transpose = transpose.clamp(-12, 12);
        self.push_tuning();
    }

    fn set_reverb(&mut self, wet: f32, room_size: f32, damping: f32) {
        let w = wet.clamp(0.0, 1.0);
        let r = room_size.clamp(0.1, 0.98);
        let d = damping.clamp(0.0, 0.95);
        self.reverb = (w, r, d);
        self.push(Msg::Reverb {
            wet: w,
            room_size: r,
            damping: d,
        });
    }

    fn voice_id(stop: usize, rank: usize, note: usize) -> u64 {
        ((stop as u64) << 16) | ((rank as u64) << 8) | (note as u64)
    }

    /// Whether stop `index` is drawn as the player sees it: its drawknob switch when it has
    /// one, else its own state.
    fn stop_drawn(&self, index: usize) -> bool {
        match self.own_switch.get(index).copied().flatten() {
            Some(sw) => self.switches_on.get(sw).copied().unwrap_or(false),
            None => self.drawn.get(index).copied().unwrap_or(false),
        }
    }

    fn stop_effective(&self, index: usize) -> bool {
        match &self.organ {
            Some(org) => stop_effective_in(org, &self.drawn, &self.switches_on, index),
            None => self.drawn.get(index).copied().unwrap_or(false),
        }
    }

    /// Start or stop the pipes of `manual` at `note`: every effective stop, or just `only_stop`.
    /// Pushes straight to the renderer without collecting the messages first, so a key press
    /// allocates nothing (it runs on the plug-in's audio thread).
    fn send_pipes(&mut self, manual: usize, note: usize, only_stop: Option<usize>, on: bool) {
        let Some(org) = self.organ.take() else {
            return;
        };
        for (i, s) in org.stops.iter().enumerate() {
            let wanted = only_stop.map_or_else(
                || stop_effective_in(&org, &self.drawn, &self.switches_on, i),
                |o| o == i,
            );
            if s.manual != manual || !wanted {
                continue;
            }
            for (ri, p) in s.by_note[note].iter().enumerate() {
                let mode = s
                    .by_note_trem
                    .get(note)
                    .and_then(|v| v.get(ri))
                    .copied()
                    .unwrap_or(odf::TremulantMode::Any);
                let wave_on = self
                    .wave_trem_on
                    .get(usize::from(p.group))
                    .copied()
                    .unwrap_or(false);
                if on && !mode.matches_wave(wave_on) {
                    continue;
                }
                let id = Self::voice_id(i, ri, note);
                self.push(if on {
                    Msg::On {
                        id,
                        sample: p.clone(),
                    }
                } else {
                    Msg::Off { id }
                });
            }
        }
        self.organ = Some(org);
    }

    fn switch(&mut self, index: usize, on: bool) {
        self.shared.changes.fetch_add(1, Ordering::Relaxed);
        let Some(cur) = self.switches_on.get(index).copied() else {
            return;
        };
        if cur == on {
            return;
        }
        let stop_count = self.drawn.len();
        // One stop at a time, old state against new, so that nothing is allocated: a Program
        // Change runs this on the audio thread.
        for i in 0..stop_count {
            self.switches_on[index] = cur;
            let was = self.stop_effective(i);
            self.switches_on[index] = on;
            let now = self.stop_effective(i);
            if was == now {
                continue;
            }
            let Some(manual) = self
                .organ
                .as_ref()
                .and_then(|o| o.stops.get(i))
                .map(|s| s.manual)
            else {
                continue;
            };
            for n in 0..128 {
                if self.sounding.get(manual).is_some_and(|c| c[n] > 0) {
                    self.send_pipes(manual, n, Some(i), now);
                }
            }
        }
        self.switches_on[index] = on;
    }

    /// True if any active `UnisonOff` coupler suppresses direct keys on `manual`.
    fn unison_off_active(&self, manual: usize) -> bool {
        let Some(org) = &self.organ else {
            return false;
        };
        org.def.couplers.iter().enumerate().any(|(i, c)| {
            c.unison_off
                && c.source_manual == manual
                && self.couplers_on.get(i).copied().unwrap_or(false)
        })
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
        self.send_pipes(manual, note, None, after > 0);
    }

    /// The key that coupler `ci` adds when `note` sounds on `manual`: only if the coupler is drawn
    /// on `manual` and (with `only`) is that coupler, else when it is on. Destinations are
    /// resolved at install, so this allocates nothing.
    fn coupler_target(
        &self,
        ci: usize,
        manual: usize,
        note: usize,
        only: Option<usize>,
    ) -> Option<(usize, usize)> {
        let org = self.organ.as_ref()?;
        let c = org.def.couplers.get(ci)?;
        let active = only.map_or_else(
            || self.couplers_on.get(ci).copied().unwrap_or(false),
            |o| o == ci,
        );
        if c.source_manual != manual || !active {
            return None;
        }
        let dest = self.coupler_dest.get(ci).copied().flatten()?;
        let n = note as i32 + c.keyshift;
        (0..128).contains(&n).then_some((dest, n as usize))
    }

    fn key(&mut self, manual: usize, note: u8, down: bool) {
        let n = usize::from(note & 0x7F);
        if self.tonewheel.enabled {
            self.push(Msg::TwKey {
                note: n as u8,
                down,
            });
            if self.organ.is_none() {
                return;
            }
        }
        let Some(held) = self.held.get_mut(manual) else {
            return;
        };
        if held[n] == down {
            return;
        }
        held[n] = down;
        if !self.unison_off_active(manual) {
            self.sound(manual, n, down);
        }
        for ci in 0..self.couplers_on.len() {
            if let Some((m, k)) = self.coupler_target(ci, manual, n, None) {
                self.sound(m, k, down);
            }
        }
    }

    fn stop(&mut self, index: usize, on: bool) {
        self.shared.changes.fetch_add(1, Ordering::Relaxed);
        if let Some(sw) = self.own_switch.get(index).copied().flatten() {
            self.switch(sw, on);
            return;
        }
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
            self.send_pipes(manual, n, Some(index), on);
        }
    }

    fn coupler(&mut self, index: usize, on: bool) {
        self.shared.changes.fetch_add(1, Ordering::Relaxed);
        let Some(c) = self.couplers_on.get(index).copied() else {
            return;
        };
        if c == on {
            return;
        }
        let Some((source, is_unison_off)) = self
            .organ
            .as_ref()
            .and_then(|o| o.def.couplers.get(index))
            .map(|c| (c.source_manual, c.unison_off))
        else {
            return;
        };
        let was_unison_off = self.unison_off_active(source);
        self.couplers_on[index] = on;
        let now_unison_off = self.unison_off_active(source);
        let notes: Vec<usize> = self
            .held
            .get(source)
            .map_or_else(Vec::new, |h| (0..128).filter(|n| h[*n]).collect());
        if is_unison_off && was_unison_off != now_unison_off {
            for &n in &notes {
                self.sound(source, n, !now_unison_off);
            }
        }
        for n in notes {
            if let Some((m, k)) = self.coupler_target(index, source, n, Some(index)) {
                self.sound(m, k, on);
            }
        }
    }

    fn tremulant(&mut self, index: usize, on: bool) {
        self.shared.changes.fetch_add(1, Ordering::Relaxed);
        let Some(cur) = self.tremulants_on.get(index).copied() else {
            return;
        };
        if cur == on {
            return;
        }
        let was_wave = self.wave_trem_on;
        self.tremulants_on[index] = on;
        self.refresh_groups();
        if self.wave_trem_on != was_wave {
            // Reconcile held notes on windchests whose wave-tremulant state changed (zero alloc).
            let Some(org) = self.organ.take() else {
                return;
            };
            for (i, s) in org.stops.iter().enumerate() {
                if !stop_effective_in(&org, &self.drawn, &self.switches_on, i) {
                    continue;
                }
                for n in 0..128 {
                    if !self.sounding.get(s.manual).is_some_and(|c| c[n] > 0) {
                        continue;
                    }
                    for (ri, p) in s.by_note[n].iter().enumerate() {
                        let g = usize::from(p.group);
                        if g >= 16 || was_wave[g] == self.wave_trem_on[g] {
                            continue;
                        }
                        let mode = s
                            .by_note_trem
                            .get(n)
                            .and_then(|v| v.get(ri))
                            .copied()
                            .unwrap_or(odf::TremulantMode::Any);
                        let was_match = mode.matches_wave(was_wave[g]);
                        let now_match = mode.matches_wave(self.wave_trem_on[g]);
                        if was_match == now_match {
                            continue;
                        }
                        let id = Self::voice_id(i, ri, n);
                        self.push(if now_match {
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
            self.organ = Some(org);
        }
    }

    fn enclosure(&mut self, index: usize, value: f32) {
        if let Some(e) = self.enclosure_values.get_mut(index) {
            *e = value.clamp(0.0, 1.0);
            self.refresh_groups();
        }
    }

    /// Expression from a swell pedal: every enclosure of the organ and the tonewheel voice.
    fn set_expression(&mut self, value: f32) {
        let v = value.clamp(0.0, 1.0);
        self.expression = v;
        for i in 0..self.enclosure_values.len() {
            self.enclosure(i, v);
        }
        self.push(Msg::TwExpression(v));
    }

    /// Send every windchest group its enclosure gain and tremulant state (zero allocations).
    fn refresh_groups(&mut self) {
        self.wave_trem_on = [false; 16];
        let Some(org) = self.organ.take() else {
            return;
        };
        for (number, wc) in &org.def.windchests {
            let gain: f32 = wc
                .enclosures
                .iter()
                .map(|e| {
                    let i = (*e as usize).saturating_sub(1);
                    let min = org.def.enclosure_min_percent.get(i).copied().unwrap_or(0.0) / 100.0;
                    min + (1.0 - min) * self.enclosure_values.get(i).copied().unwrap_or(1.0)
                })
                .product();
            let wave_on = wc.tremulants.iter().any(|t| {
                let i = (*t as usize).saturating_sub(1);
                self.tremulants_on.get(i).copied().unwrap_or(false)
                    && org
                        .def
                        .tremulant_params
                        .get(i)
                        .is_some_and(|p| p.kind == odf::TremulantType::Wave)
            });
            if let Some(slot) = self.wave_trem_on.get_mut(*number as usize) {
                *slot = wave_on;
            }
            let synth_trem = wc
                .tremulants
                .iter()
                .map(|t| (*t as usize).saturating_sub(1))
                .find(|i| {
                    self.tremulants_on.get(*i).copied().unwrap_or(false)
                        && org
                            .def
                            .tremulant_params
                            .get(*i)
                            .is_some_and(|p| p.kind == odf::TremulantType::Synth)
                })
                .and_then(|i| org.def.tremulant_params.get(i));
            self.push(Msg::Group {
                group: *number as usize,
                gain,
                tremulant: synth_trem.is_some(),
                period_s: synth_trem.map_or(0.175, |t| t.period_ms / 1000.0),
                depth: synth_trem.map_or(0.0, |t| t.amp_mod_depth_percent / 100.0),
            });
        }
        self.organ = Some(org);
    }

    /// Zero-config MIDI plan: channels 1 to 3 play the keyboards in order, channel 4 the pedal.
    fn manual_for_channel(&self, channel: u8) -> Option<usize> {
        manual_for_channel(&self.organ.as_ref()?.def, channel)
    }

    /// Look the saved routes up against the open ports and the loaded organ's manuals, so
    /// that [`Control::midi_from`] only indexes a table.
    fn rebuild_routes(&mut self) {
        let manuals: Vec<&str> = self.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def.manuals.iter().map(|m| m.name.as_str()).collect()
        });
        self.routes = self
            .port_names
            .iter()
            .map(|p| self.input_routes.resolve(p, &manuals))
            .collect();
    }

    /// Release every key, keeping stops and couplers.
    fn release_keys(&mut self) {
        self.held.fill([false; 128]);
        self.sounding.fill([0; 128]);
        self.push(Msg::AllOff);
    }

    /// A message with no port: the plug-in and tests.
    fn midi(&mut self, bytes: &[u8]) {
        self.midi_from(usize::MAX, bytes);
    }

    /// Notes play keys; CC messages trigger learned bindings (per-box enclosures, stops,
    /// couplers, tremulants, reverb, GC) or fall back on CC 7/11 to move all enclosures together.
    /// `port` picks the input's channel routes; a port without routes follows the plan.
    fn midi_from(&mut self, port: usize, bytes: &[u8]) {
        let [status, data1, rest @ ..] = bytes else {
            return;
        };
        let data2 = rest.first().copied().unwrap_or(0);
        let channel = status & 0x0F;
        let route = self
            .routes
            .get(port)
            .map_or(RouteResolved::Plan, |r| r[usize::from(channel)]);
        if route == RouteResolved::Ignore && *status < 0xF0 {
            return;
        }
        match status & 0xF0 {
            0x90 | 0x80 => {
                let down = status & 0xF0 == 0x90 && data2 > 0;
                if self.tonewheel.enabled {
                    self.push(Msg::TwKey {
                        note: *data1 & 0x7F,
                        down,
                    });
                }
                let manual = match route {
                    RouteResolved::Manual(m) => Some(m),
                    _ => self.manual_for_channel(channel),
                };
                if let Some(manual) = manual {
                    self.key(manual, *data1, down);
                }
            }
            0xB0 => {
                let cc = *data1 & 0x7F;
                if cc == 1 && self.tonewheel.enabled {
                    let fast = data2 >= 64;
                    self.tonewheel.rotary_fast = fast;
                    self.push(Msg::TwRotary(fast));
                }
                if let Some(target) = self.learn_target.take() {
                    self.midi_map.bind(Some(channel), cc, target);
                    let _ = self
                        .midi_map
                        .save(&crate::midi_map::MidiMap::default_path());
                }
                let targets = self.midi_map.targets_for_cc(channel, cc);
                if !targets.is_empty() {
                    let norm = f32::from(data2) / 127.0;
                    let on = data2 >= 64;
                    for t in targets {
                        match t {
                            crate::midi_map::MidiTarget::Enclosure { index } => {
                                self.enclosure(index, norm);
                            }
                            crate::midi_map::MidiTarget::Stop { index } => self.stop(index, on),
                            crate::midi_map::MidiTarget::Coupler { index } => {
                                self.coupler(index, on);
                            }
                            crate::midi_map::MidiTarget::Tremulant { index } => {
                                self.tremulant(index, on);
                            }
                            crate::midi_map::MidiTarget::ReverbWet => {
                                let (_, r, d) = self.reverb;
                                self.set_reverb(norm, r, d);
                            }
                            crate::midi_map::MidiTarget::GeneralCancel if on => {
                                for i in 0..self.drawn.len() {
                                    self.stop(i, false);
                                }
                                for i in 0..self.couplers_on.len() {
                                    self.coupler(i, false);
                                }
                                for i in 0..self.tremulants_on.len() {
                                    self.tremulant(i, false);
                                }
                            }
                            crate::midi_map::MidiTarget::GeneralCancel => {}
                        }
                    }
                } else if matches!(cc, 7 | 11) && !self.midi_map.has_enclosure_bindings() {
                    self.set_expression(f32::from(data2) / 127.0);
                }
            }
            _ => {}
        }
    }
}

impl Control {
    /// See [`Console::midi_reading`].
    fn reading(&self, port: &str, bytes: &[u8]) -> String {
        use midi_input::MidiEventKind as K;
        let kind = midi_input::describe(bytes);
        let Some(channel) = kind.channel() else {
            return "Not used".to_owned();
        };
        let what = match kind {
            K::NoteOn { note, velocity, .. } => format!(
                "Note On {} velocity {velocity}",
                midi_input::note_name(note)
            ),
            K::NoteOff { note, .. } => format!("Note Off {}", midi_input::note_name(note)),
            K::ControlChange {
                controller, value, ..
            } => format!("CC {controller} = {value}"),
            K::ProgramChange { program, .. } => format!("Program Change {program}"),
            K::PitchBend { value, .. } => format!("Pitch Bend {value}"),
            K::ChannelPressure { pressure, .. } => format!("Channel Pressure {pressure}"),
            K::PolyPressure { note, pressure, .. } => {
                format!("Poly Pressure {} {pressure}", midi_input::note_name(note))
            }
            K::Other => String::new(),
        };
        let route = self.input_routes.of(port)[usize::from(channel - 1)].clone();
        if route == Route::Ignore {
            return format!("{what}, ignored by this input's routing");
        }
        match kind {
            K::NoteOn { note, .. } | K::NoteOff { note, .. } => {
                format!("{what} {}", self.note_target(&route, channel - 1, note))
            }
            K::ControlChange {
                controller, value, ..
            } => format!("{what}, {}", self.cc_target(channel - 1, controller, value)),
            _ => format!("{what}, not used"),
        }
    }

    fn note_target(&self, route: &Route, channel: u8, note: u8) -> String {
        let tonewheel = if self.tonewheel.enabled {
            "on the tonewheel voice and "
        } else {
            ""
        };
        let Some(organ) = &self.organ else {
            return if self.tonewheel.enabled {
                "on the tonewheel voice".to_owned()
            } else {
                "with no organ loaded".to_owned()
            };
        };
        let manuals = &organ.def.manuals;
        let mut missing = String::new();
        let mut manual = None;
        if let Route::Manual(name) = route {
            manual = manuals
                .iter()
                .position(|m| m.name.eq_ignore_ascii_case(name));
            if manual.is_none() {
                missing = format!(
                    " (routed to {name}, which this organ does not have: channel plan used)"
                );
            }
        }
        let Some(m) = manual
            .or_else(|| self.manual_for_channel(channel))
            .and_then(|i| manuals.get(i))
        else {
            return format!(
                "{tonewheel}on no manual: the plan has none for channel {}{missing}",
                channel + 1
            );
        };
        let first = m.first_midi_note;
        let outside = if u32::from(note) < first || u32::from(note) >= first + m.keys {
            " (outside its keys)"
        } else {
            ""
        };
        format!("{tonewheel}on manual {}{outside}{missing}", m.name)
    }

    fn cc_target(&self, channel: u8, cc: u8, value: u8) -> String {
        use crate::midi_map::MidiTarget as T;
        let organ = self.organ.as_ref();
        let bound: Vec<String> = self
            .midi_map
            .targets_for_cc(channel, cc)
            .into_iter()
            .map(|target| match target {
                T::Enclosure { index } => {
                    organ.and_then(|o| o.def.enclosures.get(index)).map_or_else(
                        || format!("swell box {}", index + 1),
                        |e| format!("swell box {}", e.name),
                    )
                }
                T::Stop { index } => organ.and_then(|o| o.stops.get(index)).map_or_else(
                    || format!("stop {}", index + 1),
                    |s| format!("stop {}", s.label),
                ),
                T::Coupler { index } => organ.and_then(|o| o.def.couplers.get(index)).map_or_else(
                    || format!("coupler {}", index + 1),
                    |c| format!("coupler {}", c.name),
                ),
                T::Tremulant { index } => format!("tremulant {}", index + 1),
                T::ReverbWet => "the reverb".to_owned(),
                T::GeneralCancel => "General Cancel".to_owned(),
            })
            .collect();
        let rotary = (cc == 1 && self.tonewheel.enabled).then_some(if value >= 64 {
            "rotary fast"
        } else {
            "rotary slow"
        });
        if !bound.is_empty() {
            format!("bound to {}", bound.join(" and "))
        } else if matches!(cc, 7 | 11) && !self.midi_map.has_enclosure_bindings() {
            "moves all swell boxes".to_owned()
        } else {
            rotary.map_or_else(|| "not bound".to_owned(), str::to_owned)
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

/// Buffers come many times a second; a pause this long is no hiccup.
const STALLED_MS: u64 = 5_000;

/// Whether the sound still comes out. The audio thread only sets flags.
struct SoundHealth {
    crashed: AtomicBool,
    lost: AtomicBool,
    opened: Instant,
    /// When the system last asked for a buffer, in ms after `opened`.
    last_fill_ms: AtomicU64,
}

impl Default for SoundHealth {
    fn default() -> Self {
        Self {
            crashed: AtomicBool::new(false),
            lost: AtomicBool::new(false),
            opened: Instant::now(),
            last_fill_ms: AtomicU64::new(0),
        }
    }
}

impl SoundHealth {
    /// Fill one buffer. A fault in the engine gives silence and is reported, instead of ending
    /// the audio thread without a word.
    fn fill(&self, data: &mut [f32], render: impl FnOnce(&mut [f32])) {
        let now = self.opened.elapsed().as_millis() as u64;
        self.last_fill_ms.store(now, Ordering::Relaxed);
        if !self.crashed.load(Ordering::Relaxed) {
            let run = std::panic::AssertUnwindSafe(|| render(data));
            if std::panic::catch_unwind(run).is_ok() {
                self.lost.store(false, Ordering::Relaxed);
                return;
            }
            self.crashed.store(true, Ordering::Relaxed);
        }
        data.fill(0.0);
    }

    fn failed(&self, error: &cpal::StreamError) {
        eprintln!("audio stream error: {error}");
        self.lost.store(true, Ordering::Relaxed);
    }

    fn problem(&self) -> Option<&'static str> {
        self.problem_at(self.opened.elapsed().as_millis() as u64)
    }

    /// `now_ms` counts from the opening of the device.
    fn problem_at(&self, now_ms: u64) -> Option<&'static str> {
        if self.crashed.load(Ordering::Relaxed) {
            Some("the sound engine stopped after an internal error; restart OrganCraft")
        } else if self.lost.load(Ordering::Relaxed) {
            Some("the sound output stopped; choose a device in Settings or restart OrganCraft")
        } else if now_ms.saturating_sub(self.last_fill_ms.load(Ordering::Relaxed)) > STALLED_MS {
            Some("the system no longer asks for sound; choose a device in Settings or restart OrganCraft")
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct EngineStatus {
    pub audio_device: String,
    /// Why no sound comes out although the device was opened.
    pub sound_problem: Option<&'static str>,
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
    /// Counts changes of what a console view shows (stops, couplers, tremulants, switches, a
    /// new organ), so a window can redraw from its copy until it moves, without the lock.
    changes: AtomicU64,
}

/// What a MIDI input callback does with one message: note it in the monitor log, then play it.
/// The log lock is released before the console lock is taken, so reading the log never waits
/// for the console. Runs on midir's thread, not the audio thread.
fn deliver(
    log: &Mutex<MidiLog>,
    control: &Mutex<Control>,
    port: usize,
    port_name: &Arc<str>,
    t_ms: u64,
    bytes: &[u8],
) {
    log.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .push(port, port_name, t_ms, bytes);
    lock(control).midi_from(port, bytes);
}

struct MidiPort {
    name: String,
    error: Option<String>,
    messages: Arc<AtomicU64>,
    _conn: Option<midir::MidiInputConnection<()>>,
}

/// The control side of the organ engine: stops, couplers, keys, swell, tuning, registration.
/// It needs no audio device; its [`Renderer`] turns what it decides into sound, either inside
/// the app's audio callback ([`Engine`]) or in a plug-in host's process call
/// ([`Console::headless`]).
pub struct Console {
    control: Arc<Mutex<Control>>,
    shared: Arc<Shared>,
    sample_rate: u32,
    midi_out: Arc<Mutex<crate::midi_out::MidiOutFeedback>>,
}

/// The app's engine: a [`Console`] playing through the system audio device, with MIDI inputs.
/// Every [`Console`] method is available on it.
pub struct Engine {
    console: Console,
    midi: Vec<MidiPort>,
    midi_log: Arc<Mutex<MidiLog>>,
    started: Instant,
    device: String,
    channels: u16,
    health: Arc<SoundHealth>,
    _stream: cpal::Stream,
}

impl std::ops::Deref for Engine {
    type Target = Console;
    fn deref(&self) -> &Console {
        &self.console
    }
}

fn lock(c: &Mutex<Control>) -> std::sync::MutexGuard<'_, Control> {
    c.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn lock_out(
    out: &Mutex<crate::midi_out::MidiOutFeedback>,
) -> std::sync::MutexGuard<'_, crate::midi_out::MidiOutFeedback> {
    out.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// What a console with lamps should show: one message per stop, coupler, tremulant, free switch
/// and swell box that has a number in the MIDI plan.
fn lamps(control: &Mutex<Control>, ch: u8) -> Vec<[u8; 3]> {
    use crate::midi_out as m;
    let c = lock(control);
    let Some(org) = &c.organ else {
        return Vec::new();
    };
    let on = |list: &[bool], i: usize| list.get(i).copied().unwrap_or(false);
    let mut all: Vec<Option<[u8; 3]>> = Vec::new();
    all.extend((0..org.stops.len()).map(|i| m::encode_stop(ch, i, c.stop_drawn(i))));
    all.extend((0..c.couplers_on.len()).map(|i| m::encode_coupler(ch, i, on(&c.couplers_on, i))));
    all.extend(
        (0..c.tremulants_on.len()).map(|i| m::encode_tremulant(ch, i, on(&c.tremulants_on, i))),
    );
    all.extend(
        (0..c.switches_on.len())
            .filter(|i| !c.own_switch.contains(&Some(*i)))
            .map(|i| m::encode_switch(ch, i, on(&c.switches_on, i))),
    );
    all.extend(
        c.enclosure_values
            .iter()
            .enumerate()
            .map(|(i, v)| m::encode_enclosure(ch, i, *v)),
    );
    all.into_iter().flatten().collect()
}

fn panic_control(control: &Mutex<Control>) {
    lock(control).release_keys();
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

/// One system audio output device reported by `Engine::audio_devices`.
#[derive(Debug, Clone, Serialize)]
pub struct AudioDeviceInfo {
    pub name: String,
    pub is_default: bool,
    pub channels: u16,
    pub default_rate: u32,
}

impl Engine {
    /// List all available system audio output devices.
    pub fn audio_devices() -> Vec<AudioDeviceInfo> {
        let host = sound_host();
        let default_name = host.default_output_device().and_then(|d| d.name().ok());
        let Ok(devices) = host.output_devices() else {
            return Vec::new();
        };
        devices
            .filter_map(|d| {
                let name = d.name().ok()?;
                let cfg = d.default_output_config().ok()?;
                Some(AudioDeviceInfo {
                    is_default: default_name.as_deref() == Some(name.as_str()),
                    name,
                    channels: cfg.channels(),
                    default_rate: cfg.sample_rate().0,
                })
            })
            .collect()
    }

    /// Open the default audio output. Fails with the system's own error text.
    pub fn start() -> Result<Self, CoreError> {
        Self::start_with(None, None)
    }

    /// Open a named audio output device (or default when `None`) with an optional fixed buffer
    /// size in frames (for lower live-play latency).
    pub fn start_with(
        device_name: Option<&str>,
        buffer_frames: Option<u32>,
    ) -> Result<Self, CoreError> {
        let host = sound_host();
        let dev = match device_name {
            Some(want) if !want.trim().is_empty() => host
                .output_devices()
                .map_err(|e| CoreError::Audio(e.to_string()))?
                .find(|d| d.name().is_ok_and(|n| n.eq_ignore_ascii_case(want.trim())))
                .ok_or_else(|| CoreError::Audio(format!("audio device not found: {want}")))?,
            _ => host
                .default_output_device()
                .ok_or_else(|| CoreError::Audio("no default output device".into()))?,
        };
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
        let mut stream_cfg: cpal::StreamConfig = cfg.into();
        if let Some(frames) = buffer_frames {
            stream_cfg.buffer_size = cpal::BufferSize::Fixed(frames.clamp(64, 4096));
        }
        let (console, mut renderer) = Console::headless_with_map(
            sample_rate,
            crate::midi_map::MidiMap::load_or_default(&crate::midi_map::MidiMap::default_path()),
        );
        let ch = usize::from(channels.max(1));
        let health = Arc::new(SoundHealth::default());
        let (filling, failing) = (Arc::clone(&health), Arc::clone(&health));
        let stream = dev
            .build_output_stream(
                &stream_cfg,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    filling.fill(data, |data| renderer.render_interleaved(data, ch));
                },
                move |e| {
                    failing.failed(&e);
                },
                None,
            )
            .map_err(|e| CoreError::Audio(e.to_string()))?;
        stream.play().map_err(|e| CoreError::Audio(e.to_string()))?;
        let routes_path = InputRoutes::default_path();
        console.set_midi_routes(
            InputRoutes::load_or_default(&routes_path),
            Some(routes_path),
        );
        Ok(Self {
            console,
            midi: Vec::new(),
            midi_log: Arc::default(),
            started: Instant::now(),
            device,
            channels,
            health,
            _stream: stream,
        })
    }

    /// Open every MIDI input the system lists. A port that cannot be opened stays in the list
    /// with its error; none is skipped.
    pub fn open_midi(&mut self) {
        self.midi.clear();
        let probe = if midi_answers() {
            midir::MidiInput::new("organcraft-probe").map_err(|e| e.to_string())
        } else {
            Err(NO_ANSWER.to_owned())
        };
        let probe = match probe {
            Ok(p) => p,
            Err(e) => {
                self.console.set_midi_ports(Vec::new());
                self.midi.push(MidiPort {
                    name: "(MIDI system)".into(),
                    error: Some(e),
                    messages: Arc::default(),
                    _conn: None,
                });
                return;
            }
        };
        let listed = list_ports(&probe);
        // Before connecting, so that the first message of a port already finds its routes.
        self.console
            .set_midi_ports(listed.iter().map(|(_, n)| n.clone()).collect());
        for (index, (port, name)) in listed.into_iter().enumerate() {
            let messages = Arc::new(AtomicU64::new(0));
            let (count, control) = (messages.clone(), self.console.control.clone());
            let (log, started) = (self.midi_log.clone(), self.started);
            let port_name: Arc<str> = name.as_str().into();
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
                                let t_ms = started.elapsed().as_millis() as u64;
                                deliver(&log, &control, index, &port_name, t_ms, bytes);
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

    /// Names of the inputs in the port list, open or not.
    pub fn midi_port_names(&self) -> Vec<String> {
        self.midi.iter().map(|p| p.name.clone()).collect()
    }

    /// The monitor's messages newer than `seq`, and the newest `seq`.
    pub fn midi_log_since(&self, seq: u64) -> (Vec<MidiEvent>, u64) {
        let log = self
            .midi_log
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        (log.since(seq), log.last_seq())
    }

    /// Hot-plug: compare the inputs the system lists with the port list and rescan when they
    /// differ. True when it rescanned. midir has no plug notification, so call this every
    /// few seconds, never from the audio callback.
    pub fn poll_midi_ports(&mut self) -> bool {
        if !midi_answers() {
            return false;
        }
        let Ok(probe) = midir::MidiInput::new("organcraft-probe") else {
            return false;
        };
        let listed: Vec<String> = list_ports(&probe).into_iter().map(|(_, n)| n).collect();
        if !midi_input::ports_changed(&self.midi_port_names(), &listed) {
            return false;
        }
        self.rescan_midi();
        true
    }

    /// Re-open all system MIDI inputs (hot-plug rescan) and return the new port list. When an
    /// input has gone, every key is released (stops stay): its Note Off will never come, and
    /// the console does not record which input pressed a key.
    pub fn rescan_midi(&mut self) -> Vec<MidiPortStatus> {
        let before = self.midi_port_names();
        self.open_midi();
        if !midi_input::port_changes(&before, &self.midi_port_names())
            .1
            .is_empty()
        {
            self.console.panic();
        }
        self.midi
            .iter()
            .map(|p| MidiPortStatus {
                name: p.name.clone(),
                open: p.error.is_none(),
                error: p.error.clone(),
                messages: p.messages.load(Ordering::Relaxed),
            })
            .collect()
    }

    /// Why no sound comes out although the device was opened, if that is so.
    pub fn sound_problem(&self) -> Option<&'static str> {
        self.health.problem()
    }

    /// Measured state. Reading it resets the peak meter.
    pub fn status(&self) -> EngineStatus {
        let mut c = lock(&self.console.control);
        c.drain_trash();
        EngineStatus {
            audio_device: self.device.clone(),
            sound_problem: self.sound_problem(),
            sample_rate: self.console.sample_rate,
            channels: self.channels,
            organ: c.organ.as_ref().map(|o| o.def.church_name.clone()),
            voices: self.console.shared.voices.load(Ordering::Relaxed),
            peak: f32::from_bits(self.console.shared.peak_bits.swap(0, Ordering::Relaxed)),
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

/// Every input the system lists, with its name.
fn list_ports(probe: &midir::MidiInput) -> Vec<(midir::MidiInputPort, String)> {
    probe
        .ports()
        .into_iter()
        .map(|port| {
            let name = probe
                .port_name(&port)
                .unwrap_or_else(|_| "unknown port".into());
            (port, name)
        })
        .collect()
}

impl Console {
    /// A console with no audio device and no learned MIDI bindings, and the renderer that
    /// plays it. The renderer goes to whoever produces audio (a plug-in's process call); the
    /// console stays with whoever changes the organ.
    pub fn headless(sample_rate: u32) -> (Console, Renderer) {
        Self::headless_with_map(sample_rate, crate::midi_map::MidiMap::default())
    }

    fn headless_with_map(
        sample_rate: u32,
        midi_map: crate::midi_map::MidiMap,
    ) -> (Console, Renderer) {
        let (tx, rx) = rtrb::RingBuffer::<Msg>::new(RING);
        let (trash_tx, trash_rx) = rtrb::RingBuffer::<Arc<PipeSample>>::new(RING);
        let (ir_trash_tx, ir_trash_rx) = rtrb::RingBuffer::<Arc<PreparedIr>>::new(16);
        let shared = Arc::new(Shared {
            voices: AtomicUsize::new(0),
            peak_bits: AtomicU32::new(0),
            master_bits: AtomicU32::new(0.25f32.to_bits()),
            changes: AtomicU64::new(0),
        });
        let renderer = Renderer::new(sample_rate, rx, trash_tx, ir_trash_tx, Arc::clone(&shared));
        let control = Arc::new(Mutex::new(Control::empty(
            tx,
            trash_rx,
            ir_trash_rx,
            midi_map,
            Arc::clone(&shared),
        )));
        (
            Console {
                control,
                shared,
                sample_rate,
                midi_out: Arc::new(Mutex::new(crate::midi_out::MidiOutFeedback::default())),
            },
            renderer,
        )
    }

    /// One raw MIDI message, handled as from a MIDI input: notes by the channel plan (and
    /// couplers), CC 7/11 as expression, CC 1 rotary, learned bindings.
    pub fn midi(&self, bytes: &[u8]) {
        lock(&self.control).midi(bytes);
    }

    /// One raw MIDI message from the input at `port` (see [`Console::set_midi_ports`]), with
    /// that input's channel routes.
    pub fn midi_from(&self, port: usize, bytes: &[u8]) {
        lock(&self.control).midi_from(port, bytes);
    }

    /// Name the inputs by port index, so their routes apply to [`Console::midi_from`].
    pub fn set_midi_ports(&self, names: Vec<String>) {
        let mut c = lock(&self.control);
        c.port_names = names;
        c.rebuild_routes();
    }

    /// Replace the per-input routes. `path` is where later changes are saved.
    pub fn set_midi_routes(&self, routes: InputRoutes, path: Option<PathBuf>) {
        let mut c = lock(&self.control);
        c.input_routes = routes;
        c.routes_path = path;
        c.rebuild_routes();
    }

    /// The saved per-input routes.
    pub fn midi_routes(&self) -> InputRoutes {
        lock(&self.control).input_routes.clone()
    }

    /// Route one channel (0-based, `None` for all) of the input named `port`, and save. A
    /// manual the loaded organ does not have is refused. When an open input's routing
    /// changes, every key is released so no Note Off goes astray.
    pub fn set_midi_route(
        &self,
        port: &str,
        channel: Option<u8>,
        route: Route,
    ) -> Result<(), CoreError> {
        let mut c = lock(&self.control);
        if let (Route::Manual(name), Some(organ)) = (&route, &c.organ) {
            let manuals = &organ.def.manuals;
            if !manuals.iter().any(|m| m.name.eq_ignore_ascii_case(name)) {
                let names: Vec<&str> = manuals.iter().map(|m| m.name.as_str()).collect();
                return Err(CoreError::BadParams(format!(
                    "this organ has no manual '{name}'; its manuals are: {}",
                    names.join(", ")
                )));
            }
        }
        let mut routes = c.input_routes.clone();
        routes.set(port, channel, route);
        if let Some(path) = &c.routes_path {
            routes
                .save(path)
                .map_err(|e| CoreError::BadParams(format!("could not save the routes: {e}")))?;
        }
        c.input_routes = routes;
        let before = c.routes.clone();
        c.rebuild_routes();
        if c.routes != before {
            c.release_keys();
        }
        Ok(())
    }

    /// What a message from the input named `port` does right now, in words: the monitor's
    /// reading. It reflects the routes, bindings and organ at the time of asking.
    pub fn midi_reading(&self, port: &str, bytes: &[u8]) -> String {
        lock(&self.control).reading(port, bytes)
    }

    /// Messages the console could not send to the renderer because its queue was full.
    pub fn dropped_messages(&self) -> u64 {
        lock(&self.control).dropped
    }

    /// Expression (swell pedal), 0.0 to 1.0: every enclosure and the tonewheel voice.
    pub fn set_expression(&self, value: f32) {
        lock(&self.control).set_expression(value);
    }

    /// Last expression set by CC 7/11 or [`Console::set_expression`].
    pub fn expression(&self) -> f32 {
        lock(&self.control).expression
    }

    /// Amplitude tremolo on the tonewheel voice (the organ's own tremulants are separate).
    pub fn set_tonewheel_tremolo(&self, on: bool, rate_hz: f32, depth: f32) {
        lock(&self.control).push(Msg::TwTremolo {
            on,
            rate_hz: rate_hz.clamp(0.5, 12.0),
            depth: depth.clamp(0.0, 1.0),
        });
    }

    /// Name of the loaded organ (church), if one is loaded.
    pub fn organ_name(&self) -> Option<String> {
        lock(&self.control)
            .organ
            .as_ref()
            .map(|o| o.def.church_name.clone())
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Load an organ and make it the playing instrument. All stops start pushed in.
    pub fn load(&self, path: &Path) -> Result<LoadReport, CoreError> {
        let organ = load_organ(path, self.sample_rate)?;
        Ok(self.install(organ))
    }

    /// Make an organ loaded elsewhere (for example on a worker thread with
    /// [`load_organ_with_progress`] at this engine's sample rate) the playing instrument.
    pub fn install(&self, organ: LoadedOrgan) -> LoadReport {
        let report = organ.report.clone();
        lock(&self.control).install(organ);
        report
    }

    /// The loaded organ, sharing its samples.
    pub fn organ_copy(&self) -> Option<LoadedOrgan> {
        lock(&self.control).organ.clone()
    }

    /// (label, manual index, drawn) for every stop of the loaded organ.
    pub fn stops(&self) -> Vec<(String, usize, bool)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.stops
                .iter()
                .enumerate()
                .map(|(i, s)| (s.label.clone(), s.manual, c.stop_drawn(i)))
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

    /// Current MIDI output feedback status: `(connected_port, channel_1_based, sent_count)`.
    pub fn midi_output_status(&self) -> (Option<String>, u8, u64) {
        let out = lock_out(&self.midi_out);
        (
            out.port_name().map(str::to_owned),
            out.channel() + 1,
            out.sent_count(),
        )
    }

    /// Connect or disconnect the MIDI output feedback port (`channel_1_based` in `1..=16`).
    /// The connected console shows the full state at once and then follows every change,
    /// whether it comes from the window, a piston, a combination, an agent or a MIDI input.
    pub fn set_midi_output(
        &self,
        port_name: Option<&str>,
        channel_1_based: u8,
    ) -> Result<Option<String>, CoreError> {
        let ch = channel_1_based.saturating_sub(1).min(15);
        let mut out = lock_out(&self.midi_out);
        match port_name.map(str::trim).filter(|s| !s.is_empty()) {
            None => {
                out.disconnect();
                out.set_channel(ch);
                Ok(None)
            }
            Some(name) => {
                let resolved = out.connect(name, ch)?;
                drop(out);
                self.follow_with_lamps();
                Ok(Some(resolved))
            }
        }
    }

    /// Show the state on the connected console now, and keep it up to date from a thread of
    /// its own until that port is disconnected: no change waits for MIDI, and none is missed.
    pub(crate) fn follow_with_lamps(&self) {
        let session = {
            let mut out = lock_out(&self.midi_out);
            let ch = out.channel();
            out.show(&lamps(&self.control, ch));
            out.session()
        };
        let control = Arc::downgrade(&self.control);
        let out = Arc::downgrade(&self.midi_out);
        let _ = std::thread::Builder::new()
            .name("organcraft-lamps".into())
            .spawn(move || loop {
                std::thread::sleep(std::time::Duration::from_millis(15));
                let (Some(control), Some(out)) = (control.upgrade(), out.upgrade()) else {
                    return;
                };
                let mut out = lock_out(&out);
                if out.session() != session {
                    return;
                }
                let ch = out.channel();
                out.show(&lamps(&control, ch));
            });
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

    /// How many couplers the loaded organ has (without building [`Self::couplers`]).
    pub fn coupler_count(&self) -> usize {
        lock(&self.control)
            .organ
            .as_ref()
            .map_or(0, |o| o.def.couplers.len())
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

    /// `(name, on)` for every `[SwitchNNN]` console switch of the loaded organ.
    pub fn switches(&self) -> Vec<(String, bool)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .switches
                .iter()
                .enumerate()
                .map(|(i, s)| {
                    (
                        s.name.clone(),
                        c.switches_on.get(i).copied().unwrap_or(false),
                    )
                })
                .collect()
        })
    }

    /// `(index, name, on)` for the switches a console panel should show: every switch that is
    /// not the drawknob of a stop (those move with their stop), so the player sees the set's own
    /// extra switches (wind, effects, "Introduction") once, not a second copy of every stop.
    pub fn panel_switches(&self) -> Vec<(usize, String, bool)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def
                .switches
                .iter()
                .enumerate()
                .filter(|(i, _)| !c.own_switch.contains(&Some(*i)))
                .map(|(i, s)| {
                    (
                        i,
                        s.name.clone(),
                        c.switches_on.get(i).copied().unwrap_or(false),
                    )
                })
                .collect()
        })
    }

    /// Toggle one `[SwitchNNN]` console switch, updating any sounding stops that reference it.
    pub fn set_switch(&self, index: usize, on: bool) {
        lock(&self.control).switch(index, on);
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

    /// Set live temperament, concert pitch (`a4_hz`), and semitone transposition (`-12..=12`).
    pub fn set_tuning(&self, temp: temperament::Temperament, a4_hz: f64, transpose: i8) {
        lock(&self.control).set_tuning(temp, a4_hz, transpose);
    }

    /// Current live tuning: `(temperament, a4_hz, transpose_semitones)`.
    pub fn tuning(&self) -> (temperament::Temperament, f64, i8) {
        let c = lock(&self.control);
        (c.temperament, c.a4_hz, c.transpose)
    }

    /// Set stereo church acoustic reverb `(wet, room_size, damping)`.
    pub fn set_reverb(&self, wet: f32, room_size: f32, damping: f32) {
        lock(&self.control).set_reverb(wet, room_size, damping);
    }

    /// Current stereo church acoustic reverb `(wet, room_size, damping)`.
    pub fn reverb(&self) -> (f32, f32, f32) {
        lock(&self.control).reverb
    }

    /// Arm MIDI Learn so the next incoming CC binds to `target` and persists to `midi_map.json`.
    pub fn arm_midi_learn(&self, target: crate::midi_map::MidiTarget) {
        lock(&self.control).learn_target = Some(target);
    }

    /// Cancel any armed MIDI Learn.
    pub fn cancel_midi_learn(&self) {
        lock(&self.control).learn_target = None;
    }

    /// Current MIDI CC bindings and any armed learn target.
    pub fn midi_map(
        &self,
    ) -> (
        crate::midi_map::MidiMap,
        Option<crate::midi_map::MidiTarget>,
    ) {
        let c = lock(&self.control);
        (c.midi_map.clone(), c.learn_target)
    }

    /// Clear all learned MIDI CC bindings and save.
    pub fn clear_midi_map(&self) {
        let mut c = lock(&self.control);
        c.midi_map.clear();
        let _ = c.midi_map.save(&crate::midi_map::MidiMap::default_path());
    }

    /// Snapshot of the built-in tonewheel voice and rotary speaker state.
    pub fn tonewheel_state(&self) -> TonewheelState {
        lock(&self.control).tonewheel.clone()
    }

    /// Switch the built-in tonewheel voice and rotary speaker on or off.
    pub fn set_tonewheel_mode(&self, enabled: bool) {
        let mut c = lock(&self.control);
        c.tonewheel.enabled = enabled;
        c.push(Msg::TwMode(enabled));
    }

    /// Set one tonewheel drawbar (`0..9`, position `0..=8`).
    pub fn set_tonewheel_drawbar(&self, index: usize, position: u8) {
        if index < DRAWBARS {
            let mut c = lock(&self.control);
            let pos = position.min(8);
            c.tonewheel.drawbars[index] = pos;
            c.push(Msg::TwDrawbar {
                index,
                position: pos,
            });
        }
    }

    /// Switch the rotary speaker's speed (`true` = fast, `false` = slow).
    pub fn set_tonewheel_rotary(&self, fast: bool) {
        let mut c = lock(&self.control);
        c.tonewheel.rotary_fast = fast;
        c.push(Msg::TwRotary(fast));
    }

    /// Configure single-trigger harmonic percussion.
    pub fn set_tonewheel_percussion(&self, on: bool, third: bool, fast: bool) {
        let mut c = lock(&self.control);
        c.tonewheel.perc_on = on;
        c.tonewheel.perc_third = third;
        c.tonewheel.perc_fast = fast;
        c.push(Msg::TwPercussion { on, third, fast });
    }

    /// Set warm tube preamp overdrive (`0.0..=1.0`).
    pub fn set_tonewheel_drive(&self, drive: f32) {
        let mut c = lock(&self.control);
        let d = drive.clamp(0.0, 1.0);
        c.tonewheel.drive = d;
        c.push(Msg::TwDrive(d));
    }

    /// Select scanner vibrato / chorus mode (`Off`, `V1`..`V3`, `C1`..`C3`).
    /// Does not allocate (callable from the CLAP audio thread).
    pub fn set_tonewheel_vibrato(&self, mode: Vibrato) {
        let mut c = lock(&self.control);
        c.tonewheel.vibrato = mode.as_str();
        c.push(Msg::TwVibrato(mode));
    }

    /// Load a real church/hall impulse-response WAV into the partitioned FFT convolver.
    /// Returns `(ir_frames, fft_partitions)`.
    pub fn load_ir(&self, path: &Path, wet: f32) -> Result<(usize, usize), CoreError> {
        let bytes = std::fs::read(path)?;
        let (buf, _) = decode_wav(&bytes)?;
        let f32_pcm: Vec<f32> = buf.pcm.iter().map(|&s| f32::from(s) / 32_768.0).collect();
        let ir = PreparedIr::from_stereo(&f32_pcm).ok_or_else(|| {
            CoreError::BadParams("impulse response WAV is empty or silent".into())
        })?;
        let info = (ir.frames(), ir.partitions());
        let w = wet.clamp(0.0, 1.0);
        let mut c = lock(&self.control);
        c.ir_path = Some(path.to_path_buf());
        c.ir_wet = w;
        c.push(Msg::Ir {
            ir: Some(ir),
            wet: w,
        });
        Ok(info)
    }

    /// Clear the active convolution IR and return to dry or algorithmic `ChurchReverb`.
    pub fn clear_ir(&self) {
        let mut c = lock(&self.control);
        c.ir_path = None;
        c.ir_wet = 0.0;
        c.push(Msg::Ir { ir: None, wet: 0.0 });
    }

    /// Active convolution IR path and wet mix.
    pub fn ir_status(&self) -> (Option<PathBuf>, f32) {
        let c = lock(&self.control);
        (c.ir_path.clone(), c.ir_wet)
    }

    /// Progressive 16-stage Crescendo pedal (`0.0` = off/clear, `1.0` = full tutti).
    /// Ranks every stop from quiet 8' flues up through principals, mixtures, and reeds.
    pub fn set_crescendo(&self, position: f32) -> usize {
        let pos = position.clamp(0.0, 1.0);
        let mut c = lock(&self.control);
        c.crescendo = pos;
        let ranked: Vec<usize> = match &c.organ {
            Some(org) => {
                let mut pairs: Vec<(u32, usize)> = org
                    .stops
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        let fam = crate::arrange::family(&s.label);
                        let ft = crate::arrange::footage(&s.label).unwrap_or(8.0);
                        let tier: u32 = match fam {
                            crate::arrange::Family::String => 10,
                            crate::arrange::Family::Flute if ft >= 8.0 => 20,
                            crate::arrange::Family::Flute => 35,
                            crate::arrange::Family::Principal if ft >= 8.0 => 45,
                            crate::arrange::Family::Principal if ft >= 4.0 => 55,
                            crate::arrange::Family::Principal => 65,
                            crate::arrange::Family::Mutation => 75,
                            crate::arrange::Family::Mixture => 85,
                            crate::arrange::Family::Reed => 95,
                            _ => 50,
                        };
                        (tier * 100 + i as u32, i)
                    })
                    .collect();
                pairs.sort_unstable();
                pairs.into_iter().map(|(_, i)| i).collect()
            }
            None => return 0,
        };
        let target_count = if pos < 0.02 {
            0
        } else {
            ((pos * ranked.len() as f32).ceil() as usize).min(ranked.len())
        };
        for (rank_pos, &stop_idx) in ranked.iter().enumerate() {
            c.stop(stop_idx, rank_pos < target_count);
        }
        let coupler_count = c.couplers_on.len();
        let draw_couplers = pos >= 0.72;
        for i in 0..coupler_count {
            let is_unison_off = c
                .organ
                .as_ref()
                .and_then(|o| o.def.couplers.get(i))
                .is_some_and(|k| k.unison_off);
            if !is_unison_off {
                c.coupler(i, draw_couplers);
            }
        }
        target_count
    }

    /// Current Crescendo pedal position (`0.0..=1.0`).
    pub fn crescendo(&self) -> f32 {
        lock(&self.control).crescendo
    }

    /// Snapshot the current registration (drawn stops, couplers, tremulants) by ODF group id.
    pub fn registration(&self) -> crate::combinations::Registration {
        let c = lock(&self.control);
        let Some(org) = &c.organ else {
            return crate::combinations::Registration::default();
        };
        let stops = org
            .stops
            .iter()
            .enumerate()
            .filter(|&(i, _)| c.stop_drawn(i))
            .map(|(_, s)| s.group.clone())
            .collect();
        let couplers = org
            .def
            .couplers
            .iter()
            .enumerate()
            .filter(|&(i, _)| c.couplers_on.get(i).copied().unwrap_or(false))
            .map(|(_, k)| k.group.clone())
            .collect();
        let tremulants = org
            .def
            .tremulants
            .iter()
            .enumerate()
            .filter(|&(i, _)| c.tremulants_on.get(i).copied().unwrap_or(false))
            .map(|(_, t)| t.group.clone())
            .collect();
        // Switches that are a stop's drawknob are already said by `stops`.
        let free: Vec<usize> = (0..org.def.switches.len())
            .filter(|i| !c.own_switch.contains(&Some(*i)))
            .collect();
        let switches = (!free.is_empty()).then(|| {
            free.iter()
                .filter(|&&i| c.switches_on.get(i).copied().unwrap_or(false))
                .filter_map(|&i| org.def.switches.get(i))
                .map(|s| s.group.clone())
                .collect()
        });
        crate::combinations::Registration {
            stops,
            couplers,
            tremulants,
            switches,
            governs: Vec::new(),
        }
    }

    /// The combinations the loaded organ's definition ships.
    pub fn odf_bank(&self) -> crate::combinations::OdfBank {
        lock(&self.control)
            .organ
            .as_ref()
            .map(|o| crate::combinations::OdfBank::from_def(&o.def))
            .unwrap_or_default()
    }

    /// Apply a registration (generals, stepper, undo/redo). A registration that `governs`
    /// some sections sets only those and leaves everything else as it is.
    pub fn apply_registration(&self, reg: &crate::combinations::Registration) {
        let mut c = lock(&self.control);
        // Decide every flag first (borrowing the organ), then switch (mutating the control),
        // in the room `install` reserved: no allocation.
        let mut on = std::mem::take(&mut c.scratch);
        on.clear();
        let Some(org) = c.organ.as_ref() else {
            c.scratch = on;
            return;
        };
        let named = |list: &[String], g: &str| list.iter().any(|x| x.eq_ignore_ascii_case(g));
        // `None`: leave it as it is.
        let whole = reg.governs.is_empty();
        let governed = |g: &str| whole || named(&reg.governs, g);
        let switches = reg.switches.as_deref().unwrap_or_default();
        // A stop whose drawknob is a switch is one control with it.
        on.extend(org.stops.iter().enumerate().map(|(i, s)| {
            let own = c
                .own_switch
                .get(i)
                .copied()
                .flatten()
                .and_then(|sw| org.def.switches.get(sw));
            (governed(&s.group) || own.is_some_and(|sw| governed(&sw.group))).then(|| {
                named(&reg.stops, &s.group) || own.is_some_and(|sw| named(switches, &sw.group))
            })
        }));
        on.extend(
            org.def
                .couplers
                .iter()
                .map(|k| governed(&k.group).then(|| named(&reg.couplers, &k.group))),
        );
        on.extend(
            org.def
                .tremulants
                .iter()
                .map(|t| governed(&t.group).then(|| named(&reg.tremulants, &t.group))),
        );
        // A stored registration without switches leaves them all.
        on.extend(org.def.switches.iter().map(|s| {
            (reg.switches.is_some() && governed(&s.group)).then(|| named(switches, &s.group))
        }));
        let (stops, couplers) = (org.stops.len(), org.def.couplers.len());
        let tremulants = org.def.tremulants.len();
        for (i, &flag) in on.iter().enumerate() {
            let Some(flag) = flag else {
                continue;
            };
            if i < stops {
                c.stop(i, flag);
            } else if i < stops + couplers {
                c.coupler(i - stops, flag);
            } else if i < stops + couplers + tremulants {
                c.tremulant(i - stops - couplers, flag);
            } else {
                let sw = i - stops - couplers - tremulants;
                if !c.own_switch.contains(&Some(sw)) {
                    c.switch(sw, flag);
                }
            }
        }
        c.scratch = on;
    }

    /// Apply a divisional. Without `governs` that is the stops of `manual`, all of them;
    /// with it, exactly the sections it names.
    pub fn apply_manual_registration(
        &self,
        manual: usize,
        reg: &crate::combinations::Registration,
    ) {
        let mut c = lock(&self.control);
        let named = |list: &[String], g: &str| list.iter().any(|x| x.eq_ignore_ascii_case(g));
        let switches = reg.switches.as_deref().unwrap_or_default();
        let Some(org) = &c.organ else {
            return;
        };
        let stops: Vec<(usize, bool)> = org
            .stops
            .iter()
            .enumerate()
            .filter(|(_, s)| s.manual == manual)
            .filter_map(|(i, s)| {
                let own = c
                    .own_switch
                    .get(i)
                    .copied()
                    .flatten()
                    .and_then(|sw| org.def.switches.get(sw));
                let governed = reg.governs.is_empty()
                    || named(&reg.governs, &s.group)
                    || own.is_some_and(|sw| named(&reg.governs, &sw.group));
                let on =
                    named(&reg.stops, &s.group) || own.is_some_and(|sw| named(switches, &sw.group));
                governed.then_some((i, on))
            })
            .collect();
        let couplers: Vec<(usize, bool)> = org
            .def
            .couplers
            .iter()
            .enumerate()
            .filter(|(_, k)| named(&reg.governs, &k.group))
            .map(|(i, k)| (i, named(&reg.couplers, &k.group)))
            .collect();
        let tremulants: Vec<(usize, bool)> = org
            .def
            .tremulants
            .iter()
            .enumerate()
            .filter(|(_, t)| named(&reg.governs, &t.group))
            .map(|(i, t)| (i, named(&reg.tremulants, &t.group)))
            .collect();
        let free: Vec<(usize, bool)> = org
            .def
            .switches
            .iter()
            .enumerate()
            .filter(|(i, s)| named(&reg.governs, &s.group) && !c.own_switch.contains(&Some(*i)))
            .map(|(i, s)| (i, named(switches, &s.group)))
            .collect();
        for (i, on) in stops {
            c.stop(i, on);
        }
        for (i, on) in couplers {
            c.coupler(i, on);
        }
        for (i, on) in tremulants {
            c.tremulant(i, on);
        }
        for (i, on) in free {
            c.switch(i, on);
        }
    }

    /// Clear every stop, coupler, tremulant, and free console switch (General Cancel).
    pub fn general_cancel(&self) {
        self.apply_registration(&crate::combinations::Registration {
            switches: Some(Vec::new()),
            ..crate::combinations::Registration::default()
        });
        let mut out = lock_out(&self.midi_out);
        let ch = out.channel();
        out.send(&crate::midi_out::encode_general_cancel(ch));
    }

    /// Return `(index, group, label, voicing)` for every stop of the loaded organ.
    pub fn voicing_list(&self) -> Vec<(usize, String, String, StopVoicingParams)> {
        let c = lock(&self.control);
        let Some(org) = &c.organ else {
            return Vec::new();
        };
        org.stops
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let v = c.stop_voicing.get(i).copied().unwrap_or_default();
                (i, s.group.clone(), s.label.clone(), v)
            })
            .collect()
    }

    /// Set live per-stop voicing (`gain_db` in `-24..=12`, `tuning_cents` in `-100..=100`,
    /// `pan` in `-1.0..=1.0`, `brightness_db` in `-12.0..=12.0`). Returns the clamped values,
    /// or `None` if `index` is out of range.
    pub fn set_stop_voicing(
        &self,
        index: usize,
        gain_db: Option<f32>,
        tuning_cents: Option<f32>,
        pan: Option<f32>,
        brightness_db: Option<f32>,
    ) -> Option<StopVoicingParams> {
        let mut c = lock(&self.control);
        let cur = c.stop_voicing.get_mut(index)?;
        if let Some(g) = gain_db {
            cur.gain_db = g.clamp(-24.0, 12.0);
        }
        if let Some(t) = tuning_cents {
            cur.tuning_cents = t.clamp(-100.0, 100.0);
        }
        if let Some(p) = pan {
            cur.pan = p.clamp(-1.0, 1.0);
        }
        if let Some(b) = brightness_db {
            cur.brightness_db = b.clamp(-12.0, 12.0);
        }
        let updated = *cur;
        c.push(Msg::StopVoicing {
            stop_idx: index,
            voicing: updated.to_dsp(),
        });
        Some(updated)
    }

    /// The voicing that is not neutral, by stop group name.
    pub fn voicing(&self) -> VoicingMap {
        self.voicing_list()
            .into_iter()
            .filter(|(_, _, _, v)| !v.is_neutral())
            .map(|(_, group, _, v)| (group, v))
            .collect()
    }

    /// Apply saved voicing to the stops it names.
    pub fn apply_voicing(&self, saved: &VoicingMap) {
        for (i, group, _, _) in self.voicing_list() {
            if let Some(v) = saved.get(&group) {
                self.set_stop_voicing(
                    i,
                    Some(v.gain_db),
                    Some(v.tuning_cents),
                    Some(v.pan),
                    Some(v.brightness_db),
                );
            }
        }
    }

    /// Take over polyphony, wind and output routing from the engine this one replaces.
    pub(crate) fn sound_like(&self, old: &Console) {
        self.set_max_voices(old.max_voices());
        self.set_wind_depth(old.wind_depth());
        let routes = lock(&old.control).group_bus;
        for (group, pair) in routes.into_iter().enumerate() {
            self.set_audio_route(group, pair);
        }
    }

    /// `(index, manual_name, group, label, loaded, pipe_count)` for every stop of the loaded organ.
    pub fn rank_load_status(&self) -> Vec<(usize, String, String, String, bool, usize)> {
        let c = lock(&self.control);
        let Some(organ) = c.organ.as_ref() else {
            return Vec::new();
        };
        organ
            .stops
            .iter()
            .enumerate()
            .map(|(i, s)| {
                let manual_name = organ
                    .def
                    .manuals
                    .get(s.manual)
                    .map_or_else(String::new, |m| m.name.clone());
                let pipes: usize = s.by_note.iter().map(Vec::len).sum();
                (
                    i,
                    manual_name,
                    s.group.clone(),
                    s.label.clone(),
                    s.loaded,
                    pipes,
                )
            })
            .collect()
    }

    /// Reset voicing for one stop (`Some(index)`) or all stops (`None`).
    pub fn reset_stop_voicing(&self, index: Option<usize>) -> bool {
        let mut c = lock(&self.control);
        match index {
            Some(i) => {
                let Some(slot) = c.stop_voicing.get_mut(i) else {
                    return false;
                };
                *slot = StopVoicingParams::default();
                c.push(Msg::StopVoicing {
                    stop_idx: i,
                    voicing: StopVoicing::default(),
                });
                true
            }
            None => {
                c.stop_voicing.fill(StopVoicingParams::default());
                c.push(Msg::ResetVoicing);
                true
            }
        }
    }

    /// Current polyphony limit (`16..=2048`).
    pub fn max_voices(&self) -> usize {
        lock(&self.control).max_voices
    }

    /// Set the polyphony limit (`16..=2048`, clamped). Takes effect immediately with zero alloc.
    pub fn set_max_voices(&self, max_voices: usize) -> usize {
        let capped = max_voices.clamp(16, VOICES);
        let mut c = lock(&self.control);
        c.max_voices = capped;
        c.push(Msg::MaxVoices(capped));
        capped
    }

    /// Current 2nd-order windchest bellows depth (`0.0` = steady / off, `1.0` = Baroque wind).
    pub fn wind_depth(&self) -> f32 {
        lock(&self.control).wind_depth
    }

    /// Set 2nd-order windchest bellows depth (`0.0..=1.0`, clamped). Zero allocation.
    pub fn set_wind_depth(&self, depth: f32) -> f32 {
        let clamped = depth.clamp(0.0, 1.0);
        let mut c = lock(&self.control);
        c.wind_depth = clamped;
        c.push(Msg::WindDepth(clamped));
        clamped
    }

    /// Per-windchest-group multi-output stereo pair routing: `(group_index, label, output_pair)`.
    /// Empty without an organ: its windchests are not known yet.
    pub fn audio_routing(&self) -> Vec<(usize, String, u8)> {
        let c = lock(&self.control);
        let Some(org) = c.organ.as_ref() else {
            return Vec::new();
        };
        if org.def.windchests.is_empty() {
            return vec![(0, "All stops".to_owned(), c.group_bus[0])];
        }
        org.def
            .windchests
            .keys()
            .map(|&num| {
                let g = (num as usize).min(15);
                (g, format!("Windchest {num}"), c.group_bus[g])
            })
            .collect()
    }

    /// Assign a windchest group (`0..16`) to a stereo output channel pair (`0..MAX_OUTPUT_PAIRS`).
    pub fn set_audio_route(&self, group: usize, pair: u8) -> u8 {
        let g = group.min(15);
        let p = pair.min((MAX_OUTPUT_PAIRS - 1) as u8);
        let mut c = lock(&self.control);
        c.group_bus[g] = p;
        c.push(Msg::GroupBus { group: g, pair: p });
        p
    }

    /// Photographic console panel metadata from the loaded organ's ODF, if any.
    pub fn odf_panel(&self) -> Option<odf::ConsolePanel> {
        lock(&self.control)
            .organ
            .as_ref()
            .and_then(|o| o.def.panel.clone())
    }

    /// How often what a console view shows has changed (lock-free): redraw from a copy until it
    /// moves.
    pub fn changes(&self) -> u64 {
        self.shared.changes.load(Ordering::Relaxed)
    }

    /// Voices sounding now, release tails included. Lock-free and without side effects
    /// (unlike `status`, which resets the peak meter), so it can be read every frame.
    pub fn voices(&self) -> usize {
        self.shared.voices.load(Ordering::Relaxed)
    }
}

/// The audio side of a [`Console`]: plays its pipes, the tonewheel voice, reverb or impulse
/// response, applies the master gain and a soft limiter. Real-time safe: no locks, no
/// allocation after construction.
pub struct Renderer {
    rx: rtrb::Consumer<Msg>,
    trash_tx: rtrb::Producer<Arc<PipeSample>>,
    ir_trash_tx: rtrb::Producer<Arc<PreparedIr>>,
    shared: Arc<Shared>,
    /// The pipes' voices, spread over a few cores when many sound (see `voicepool`).
    voices: crate::voicepool::VoicePool,
    reverb: ChurchReverb,
    convolver: StereoConvolver,
    tonewheel: TonewheelEngine,
    cabinet: DualRotorCabinet,
    tw_enabled: bool,
    tw_expression: f32,
    tw_tremolo: (bool, f32, f32),
    tw_phase: f32,
    scratch: Vec<f32>,
    /// Per-stereo-pair scratch buffers for multi-output routing (allocated once at startup).
    bus_scratch: Vec<Vec<f32>>,
    /// Mirror of windchest group -> stereo output pair (`0..MAX_OUTPUT_PAIRS`).
    group_bus: [u8; 16],
    sample_rate: f32,
}

/// Brings one key of the tonewheel voice to the loudness of a drawn organ stop.
const TONEWHEEL_LEVEL: f32 = 5.0;

/// Frames rendered per inner pass; longer host blocks are split.
const RENDER_CHUNK: usize = 8192;

impl Renderer {
    fn new(
        sample_rate: u32,
        rx: rtrb::Consumer<Msg>,
        trash_tx: rtrb::Producer<Arc<PipeSample>>,
        ir_trash_tx: rtrb::Producer<Arc<PreparedIr>>,
        shared: Arc<Shared>,
    ) -> Self {
        let sr = sample_rate as f32;
        Self {
            rx,
            trash_tx,
            ir_trash_tx,
            shared,
            voices: crate::voicepool::VoicePool::new(VOICES, sr, RENDER_CHUNK),
            reverb: ChurchReverb::new(sr),
            convolver: StereoConvolver::new(),
            tonewheel: TonewheelEngine::new(sr),
            cabinet: DualRotorCabinet::default(),
            tw_enabled: false,
            tw_expression: 1.0,
            tw_tremolo: (false, 5.5, 0.0),
            tw_phase: 0.0,
            scratch: vec![0.0; 2 * RENDER_CHUNK],
            bus_scratch: (0..MAX_OUTPUT_PAIRS)
                .map(|_| vec![0.0; 2 * RENDER_CHUNK])
                .collect(),
            group_bus: [0; 16],
            sample_rate: sr,
        }
    }

    pub fn sample_rate(&self) -> f32 {
        self.sample_rate
    }

    /// Apply everything the console sent since the last call.
    fn drain(&mut self) {
        while let Ok(m) = self.rx.pop() {
            match m {
                Msg::On { id, sample } => {
                    if let Some(old) = self.voices.note_on(id, sample) {
                        let _ = self.trash_tx.push(old);
                    }
                }
                Msg::Off { id } => self.voices.note_off(id),
                Msg::AllOff => {
                    self.voices.all_off();
                    for n in 0..128u8 {
                        self.tonewheel.set_key(n, false);
                    }
                }
                Msg::Group {
                    group,
                    gain,
                    tremulant,
                    period_s,
                    depth,
                } => {
                    self.voices.set_group_gain(group, gain);
                    self.voices
                        .set_group_tremulant(group, tremulant, period_s, depth);
                }
                Msg::Tuning {
                    a4_hz,
                    transpose,
                    offsets_cents,
                } => self.voices.set_tuning(a4_hz, transpose, offsets_cents),
                Msg::Reverb {
                    wet,
                    room_size,
                    damping,
                } => self.reverb.set_params(wet, room_size, damping),
                Msg::TwMode(on) => {
                    self.tw_enabled = on;
                    if !on {
                        for n in 0..128u8 {
                            self.tonewheel.set_key(n, false);
                        }
                    }
                }
                Msg::TwKey { note, down } => self.tonewheel.set_key(note, down),
                Msg::TwDrawbar { index, position } => {
                    self.tonewheel.set_drawbar(index, position);
                }
                Msg::TwRotary(fast) => self.cabinet.set_fast(fast),
                Msg::TwPercussion { on, third, fast } => {
                    self.tonewheel.set_percussion(on, third, fast);
                }
                Msg::TwDrive(d) => self.tonewheel.set_drive(d),
                Msg::TwVibrato(mode) => self.tonewheel.set_vibrato(mode),
                Msg::TwExpression(v) => self.tw_expression = v,
                Msg::TwTremolo { on, rate_hz, depth } => self.tw_tremolo = (on, rate_hz, depth),
                Msg::Ir { ir, wet } => {
                    self.convolver.set_wet(wet);
                    if let Some(old) = self.convolver.set_ir(ir) {
                        let _ = self.ir_trash_tx.push(old);
                    }
                }
                Msg::StopVoicing { stop_idx, voicing } => {
                    self.voices.set_stop_voicing(stop_idx, voicing);
                }
                Msg::ResetVoicing => self.voices.reset_voicing(),
                Msg::MaxVoices(cap) => self.voices.set_max_voices(cap),
                Msg::WindDepth(d) => self.voices.set_wind_depth(d),
                Msg::GroupBus { group, pair } => {
                    let g = group.min(15);
                    let p = pair.min((MAX_OUTPUT_PAIRS - 1) as u8);
                    self.group_bus[g] = p;
                    self.voices.set_group_bus(g, p);
                }
            }
        }
    }

    /// Render `frames` (at most [`RENDER_CHUNK`]) stereo frames into the scratch buffer, master
    /// gain and limiter applied. Returns the voices sounding.
    fn mix(&mut self, frames: usize, master: f32, peak: &mut f32) -> usize {
        let mix = &mut self.scratch[..frames * 2];
        mix.fill(0.0);
        let trash = &mut self.trash_tx;
        let voices = self.voices.mix(mix, |retired| {
            let _ = trash.push(retired);
        });
        if self.tw_enabled {
            let (trem_on, rate, depth) = self.tw_tremolo;
            let step = rate / self.sample_rate;
            for frame in mix.as_chunks_mut::<2>().0 {
                let mut g = self.tw_expression;
                if trem_on {
                    self.tw_phase = (self.tw_phase + step).fract();
                    g *= 1.0 - depth * 0.5 * (1.0 - (std::f32::consts::TAU * self.tw_phase).cos());
                }
                let mono = self.tonewheel.process_sample() * g;
                let (tl, tr) = self.cabinet.process_sample(mono, self.sample_rate);
                frame[0] += tl * TONEWHEEL_LEVEL;
                frame[1] += tr * TONEWHEEL_LEVEL;
            }
        }
        if self.convolver.is_active() {
            self.convolver.process(mix);
        } else {
            self.reverb.process(mix);
        }
        for m in mix.as_chunks_mut::<2>().0 {
            m[0] = soft_limit(m[0] * master);
            m[1] = soft_limit(m[1] * master);
            *peak = peak.max(m[0].abs()).max(m[1].abs());
        }
        voices
    }

    /// Fill an interleaved buffer with `channels` channels. On stereo devices (or when every
    /// windchest group is routed to pair 0), the first two channels get left and right; on
    /// multi-channel devices with per-windchest routing, each stereo pair (`0..MAX_OUTPUT_PAIRS`)
    /// receives its assigned windchest groups.
    pub fn render_interleaved(&mut self, data: &mut [f32], channels: usize) {
        self.drain();
        let ch = channels.max(1);
        let master = f32::from_bits(self.shared.master_bits.load(Ordering::Relaxed));
        let mut peak = f32::from_bits(self.shared.peak_bits.load(Ordering::Relaxed));
        let mut voices = 0;
        let avail_pairs = (ch / 2).clamp(1, MAX_OUTPUT_PAIRS);
        let multi = avail_pairs > 1
            && self
                .group_bus
                .iter()
                .any(|&p| p > 0 && usize::from(p) < avail_pairs);
        for block in data.chunks_mut(ch * RENDER_CHUNK) {
            let frames = block.len() / ch;
            if !multi {
                voices = self.mix(frames, master, &mut peak);
                for (out, m) in block
                    .chunks_exact_mut(ch)
                    .zip(self.scratch[..frames * 2].as_chunks::<2>().0)
                {
                    out.fill(0.0);
                    out[0] = m[0];
                    if ch > 1 {
                        out[1] = m[1];
                    }
                }
            } else {
                for pair_buf in self.bus_scratch.iter_mut().take(avail_pairs) {
                    pair_buf[..frames * 2].fill(0.0);
                }
                let trash = &mut self.trash_tx;
                {
                    let mut slices: [&mut [f32]; MAX_OUTPUT_PAIRS] =
                        [&mut [], &mut [], &mut [], &mut []];
                    for (slot, buf) in slices.iter_mut().zip(self.bus_scratch.iter_mut()) {
                        *slot = &mut buf[..frames * 2];
                    }
                    voices = self
                        .voices
                        .mix_multi(&mut slices[..avail_pairs], |retired| {
                            let _ = trash.push(retired);
                        });
                }
                // Tonewheel and room reverb/convolver live on the primary stereo pair (Ch 1-2).
                let primary = &mut self.bus_scratch[0][..frames * 2];
                if self.tw_enabled {
                    let (trem_on, rate, depth) = self.tw_tremolo;
                    let step = rate / self.sample_rate;
                    for frame in primary.as_chunks_mut::<2>().0 {
                        let mut g = self.tw_expression;
                        if trem_on {
                            self.tw_phase = (self.tw_phase + step).fract();
                            g *= 1.0
                                - depth
                                    * 0.5
                                    * (1.0 - (std::f32::consts::TAU * self.tw_phase).cos());
                        }
                        let mono = self.tonewheel.process_sample() * g;
                        let (tl, tr) = self.cabinet.process_sample(mono, self.sample_rate);
                        frame[0] += tl * TONEWHEEL_LEVEL;
                        frame[1] += tr * TONEWHEEL_LEVEL;
                    }
                }
                if self.convolver.is_active() {
                    self.convolver.process(primary);
                } else {
                    self.reverb.process(primary);
                }
                for pair_buf in self.bus_scratch.iter_mut().take(avail_pairs) {
                    for m in pair_buf[..frames * 2].as_chunks_mut::<2>().0 {
                        m[0] = soft_limit(m[0] * master);
                        m[1] = soft_limit(m[1] * master);
                        peak = peak.max(m[0].abs()).max(m[1].abs());
                    }
                }
                for (fi, out) in block.chunks_exact_mut(ch).enumerate() {
                    out.fill(0.0);
                    for p in 0..avail_pairs {
                        out[p * 2] = self.bus_scratch[p][fi * 2];
                        out[p * 2 + 1] = self.bus_scratch[p][fi * 2 + 1];
                    }
                }
            }
        }
        self.shared
            .peak_bits
            .store(peak.to_bits(), Ordering::Relaxed);
        self.shared.voices.store(voices, Ordering::Relaxed);
    }

    /// Fill separate left and right buffers (a plug-in host's planar output).
    pub fn render_planar(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.drain();
        let frames = left.len().min(right.len());
        let master = f32::from_bits(self.shared.master_bits.load(Ordering::Relaxed));
        let mut peak = f32::from_bits(self.shared.peak_bits.load(Ordering::Relaxed));
        let mut voices = 0;
        let mut offset = 0;
        while offset < frames {
            let n = (frames - offset).min(RENDER_CHUNK);
            voices = self.mix(n, master, &mut peak);
            for (i, m) in self.scratch[..n * 2].as_chunks::<2>().0.iter().enumerate() {
                left[offset + i] = m[0];
                right[offset + i] = m[1];
            }
            offset += n;
        }
        self.shared
            .peak_bits
            .store(peak.to_bits(), Ordering::Relaxed);
        self.shared.voices.store(voices, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_error_is_reported_until_sound_flows_again() {
        let health = SoundHealth::default();
        let mut data = [0.0f32; 8];
        // On Windows every error ends the stream, not only a device that is gone.
        health.failed(&cpal::StreamError::BackendSpecific {
            err: cpal::BackendSpecificError {
                description: "the audio service stopped".into(),
            },
        });
        assert!(health.problem().is_some());
        // Elsewhere the stream goes on after a dropout.
        health.fill(&mut data, |d| d.fill(0.25));
        assert!(health.problem().is_none());
    }

    /// Some drivers just stop asking for sound, without an error.
    #[test]
    fn sound_nobody_asks_for_any_more_is_reported() {
        let health = SoundHealth::default();
        let mut data = [0.0f32; 8];
        assert!(health.problem_at(100).is_none(), "it has just started");
        assert!(health.problem_at(60_000).is_some(), "it never started");
        health.fill(&mut data, |d| d.fill(0.25));
        let last = health.last_fill_ms.load(Ordering::Relaxed);
        assert!(health.problem_at(last + 100).is_none());
        assert!(health.problem_at(last + 60_000).is_some());
    }

    #[test]
    fn a_fault_in_the_engine_is_silence_and_is_reported() {
        let health = SoundHealth::default();
        let mut data = [0.5f32; 8];
        health.fill(&mut data, |d| d.fill(0.25));
        assert_eq!((data, health.problem()), ([0.25; 8], None));
        health.fill(&mut data, |d| {
            d.fill(1.0);
            panic!("a fault");
        });
        assert_eq!(data, [0.0; 8]);
        assert!(health.problem().is_some());
        // Its state cannot be trusted any more: it is not asked again.
        health.fill(&mut data, |d| d.fill(1.0));
        assert_eq!(data, [0.0; 8]);
    }

    /// Great (channel 1) and Swell (channel 2), one stop each, two keys from middle C.
    fn two_manual_organ(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("organcraft-core-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let samples: Vec<u8> = (0..4410i32)
            .flat_map(|i| (((i % 100) * 200 - 10_000) as i16).to_le_bytes())
            .collect();
        std::fs::write(dir.join("p.wav"), wav(1, 16, &samples)).unwrap();
        let manual = |n: u8, name: &str| {
            format!(
                "[Manual00{n}]\nName={name}\nNumberOfLogicalKeys=2\n\
                 FirstAccessibleKeyLogicalKeyNumber=1\nFirstAccessibleKeyMIDINoteNumber=60\n\
                 NumberOfAccessibleKeys=2\nNumberOfStops=1\nStop001=00{n}\n"
            )
        };
        let stop = |n: u8| {
            format!(
                "[Stop00{n}]\nName=Stop {n}\nNumberOfLogicalPipes=2\n\
                 FirstAccessiblePipeLogicalKeyNumber=1\nNumberOfAccessiblePipes=2\n\
                 Pipe001=p.wav\nPipe002=p.wav\n"
            )
        };
        let odf = format!(
            "[Organ]\nChurchName=Test\nNumberOfManuals=2\nHasPedals=N\n{}{}{}{}",
            manual(1, "Great"),
            manual(2, "Swell"),
            stop(1),
            stop(2)
        );
        let path = dir.join("Test.organ");
        std::fs::write(&path, odf).unwrap();
        path
    }

    fn keys(console: &Console) -> Vec<Vec<u8>> {
        console.keys_down()
    }

    #[test]
    fn an_input_route_sends_a_channel_to_another_manual_or_drops_it() {
        let path = two_manual_organ("routes");
        let (console, _renderer) = Console::headless(48_000);
        console.load(&path).unwrap();
        console.set_midi_ports(vec!["Keys".into(), "Other".into()]);
        console
            .set_midi_route("Keys", Some(0), Route::Manual("swell".into()))
            .unwrap();

        console.midi_from(0, &[0x90, 60, 90]);
        assert_eq!(keys(&console), [vec![], vec![60]]);
        console.midi_from(0, &[0x80, 60, 0]);
        // Another input, and no port at all, keep the plan.
        console.midi_from(1, &[0x90, 60, 90]);
        assert_eq!(keys(&console), [vec![60], vec![]]);
        console.midi_from(1, &[0x80, 60, 0]);
        console.midi(&[0x90, 61, 90]);
        assert_eq!(keys(&console), [vec![61], vec![]]);

        // A change of routing releases what was held.
        console
            .set_midi_route("Keys", Some(0), Route::Ignore)
            .unwrap();
        assert_eq!(keys(&console), [Vec::<u8>::new(), vec![]]);
        console.midi_from(0, &[0x90, 60, 90]);
        console.midi_from(0, &[0xB0, 11, 0]);
        assert_eq!(keys(&console), [Vec::<u8>::new(), vec![]]);
        assert_eq!(console.expression(), 1.0, "Ignore drops controllers too");
        assert!(console
            .midi_reading("Keys", &[0x90, 60, 90])
            .contains("ignored"));
        console.midi_from(1, &[0xB0, 11, 0]);
        assert_eq!(console.expression(), 0.0);

        assert!(console
            .set_midi_route("Keys", Some(0), Route::Manual("Choir".into()))
            .is_err());
    }

    #[test]
    fn a_manual_the_organ_does_not_have_follows_the_plan_and_the_reading_says_so() {
        let path = two_manual_organ("unknownmanual");
        let (console, _renderer) = Console::headless(48_000);
        let mut routes = InputRoutes::default();
        routes.set("Keys", Some(1), Route::Manual("Choir".into()));
        console.set_midi_routes(routes, None);
        console.set_midi_ports(vec!["Keys".into()]);
        // Routes set before the organ loads apply once it has.
        console.load(&path).unwrap();
        console.midi_from(0, &[0x91, 60, 90]);
        assert_eq!(keys(&console), [vec![], vec![60]]);
        let reading = console.midi_reading("Keys", &[0x91, 60, 90]);
        assert!(reading.contains("on manual Swell"), "{reading}");
        assert!(reading.contains("Choir"), "{reading}");
    }

    #[test]
    fn a_delivered_message_is_logged_and_played() {
        let path = two_manual_organ("deliver");
        let (console, _renderer) = Console::headless(48_000);
        console.load(&path).unwrap();
        console.set_midi_ports(vec!["Keys".into()]);
        let log = Mutex::new(MidiLog::default());
        let name: Arc<str> = "Keys".into();
        deliver(&log, &console.control, 0, &name, 7, &[0x91, 61, 80]);
        assert_eq!(keys(&console), [vec![], vec![61]]);
        let events = log.lock().unwrap().since(0);
        assert_eq!(events.len(), 1);
        assert_eq!(&*events[0].port_name, "Keys");
        assert_eq!(events[0].bytes(), [0x91, 61, 80]);
        assert_eq!(
            console.midi_reading("Keys", events[0].bytes()),
            "Note On C#4 velocity 80 on manual Swell"
        );
    }

    #[test]
    fn view_changes_count_registration_changes_not_keys() {
        let (console, _renderer) = Console::headless(48_000);
        let before = console.changes();
        console.key(0, 60, true);
        console.key(0, 60, false);
        assert_eq!(
            console.changes(),
            before,
            "keys are not a change of the view"
        );
        console.set_stop(0, true);
        console.set_coupler(0, true);
        console.set_tremulant(0, true);
        assert_eq!(console.changes(), before + 3);
    }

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
        let (buf, meta) = decode_wav(&wav(1, 16, &[0x00, 0x40, 0x00, 0xC0])).unwrap();
        assert_eq!(&buf.pcm[..], &[16_384, 16_384, -16_384, -16_384]);
        assert_eq!(buf.frames, 2);
        assert_eq!(meta.format.unwrap().data_frames, 2);
    }

    #[test]
    fn decodes_24_bit_stereo_with_sign() {
        let (buf, _) = decode_wav(&wav(2, 24, &[0x00, 0x00, 0x40, 0x00, 0x00, 0xC0])).unwrap();
        assert_eq!(&buf.pcm[..], &[16_384, -16_384]);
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

    #[test]
    fn wave_tremulant_switches_between_recorded_untremmed_and_tremmed_samples() {
        let dir = std::env::temp_dir().join(format!("organcraft-wavetrem-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        // Build two distinct 16-bit mono WAVs with smpl loops: 440 Hz (untremmed) and 880 Hz (tremmed).
        let make_sine_wav = |hz: f32| -> Vec<u8> {
            let sr = 44_100u32;
            let frames = 4_410usize; // 100 ms
            let mut pcm = Vec::with_capacity(frames * 2);
            for i in 0..frames {
                let s = (std::f32::consts::TAU * hz * i as f32 / sr as f32).sin();
                pcm.extend_from_slice(&((s * 16_000.0) as i16).to_le_bytes());
            }
            let base = wav(1, 16, &pcm);
            let mut smpl = Vec::new();
            // 9 header u32 fields (loops = 1 at index 7) + 6 loop u32 fields (start=441, end=3969).
            let hdr: [u32; 9] = [0, 0, 0, 60, 0, 0, 0, 1, 0];
            for w in hdr {
                smpl.extend_from_slice(&w.to_le_bytes());
            }
            let lp: [u32; 6] = [0, 0, 441, 3_969, 0, 0];
            for w in lp {
                smpl.extend_from_slice(&w.to_le_bytes());
            }
            let mut out = base;
            out.extend_from_slice(b"smpl");
            out.extend_from_slice(&(smpl.len() as u32).to_le_bytes());
            out.extend_from_slice(&smpl);
            let riff_len = (out.len() - 8) as u32;
            out[4..8].copy_from_slice(&riff_len.to_le_bytes());
            out
        };

        std::fs::write(dir.join("dry.wav"), make_sine_wav(440.0)).unwrap();
        std::fs::write(dir.join("trem.wav"), make_sine_wav(880.0)).unwrap();
        let odf = "[Organ]\nChurchName=Wave Trem Test\nNumberOfManuals=1\n\
NumberOfWindchestGroups=1\nNumberOfTremulants=1\n\
[Manual001]\nName=Great\nNumberOfLogicalKeys=1\nFirstAccessibleKeyMIDINoteNumber=60\n\
NumberOfStops=1\nStop001=001\nNumberOfTremulants=1\nTremulant001=001\n\
[WindchestGroup001]\nNumberOfTremulants=1\nTremulant001=001\n\
[Tremulant001]\nName=Wave Trem\nTremulantType=Wave\n\
[Stop001]\nName=Flute 8\nWindchestGroup=001\nNumberOfLogicalPipes=1\n\
Pipe001=dry.wav\nPipe001IsTremulant=0\n\
Pipe001AttackCount=1\nPipe001Attack001=trem.wav\nPipe001Attack001IsTremulant=1\n";
        let organ_path = dir.join("wave.organ");
        std::fs::write(&organ_path, odf).unwrap();

        let (console, mut renderer) = Console::headless(44_100);
        let report = console.load(&organ_path).unwrap();
        assert!(
            report.not_applied.is_empty(),
            "wave-only organ should have no synth-tremulant warning: {:?}",
            report.not_applied
        );
        console.set_stop(0, true);
        console.key(0, 60, true);

        let measure_hz = |r: &mut Renderer| -> f32 {
            // Settle past 30 ms crossfade (2,205 frames).
            let mut settle = vec![0.0f32; 4_410 * 2];
            r.render_interleaved(&mut settle, 2);
            let mut buf = vec![0.0f32; 4_410 * 2];
            r.render_interleaved(&mut buf, 2);
            let mut up = 0usize;
            for i in 1..4_410 {
                if buf[(i - 1) * 2] <= 0.0 && buf[i * 2] > 0.0 {
                    up += 1;
                }
            }
            up as f32 / 0.1
        };

        let f_dry = measure_hz(&mut renderer);
        assert!(
            (f_dry - 440.0).abs() < 30.0,
            "expected ~440 Hz untremmed, got {f_dry}"
        );

        // Toggle wave tremulant ON mid-note: crossfades to 880 Hz recorded tremulant sample.
        console.set_tremulant(0, true);
        let f_trem = measure_hz(&mut renderer);
        assert!(
            (f_trem - 880.0).abs() < 40.0,
            "expected ~880 Hz recorded wave tremulant, got {f_trem}"
        );

        // Toggle wave tremulant OFF mid-note: crossfades back to 440 Hz untremmed sample.
        console.set_tremulant(0, false);
        let f_back = measure_hz(&mut renderer);
        assert!(
            (f_back - 440.0).abs() < 30.0,
            "expected ~440 Hz after turning wave tremulant off, got {f_back}"
        );

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn general_cancel_clears_free_console_switches() {
        let dir = std::env::temp_dir().join(format!("organcraft-gc-sw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let odf = "[Organ]\nChurchName=GC Switch Test\nNumberOfManuals=1\nNumberOfSwitches=1\n\
[Manual001]\nName=Great\nNumberOfLogicalKeys=1\nFirstAccessibleKeyMIDINoteNumber=60\n\
NumberOfStops=1\nStop001=001\n\
[Stop001]\nName=Principal 8\nNumberOfLogicalPipes=1\nPipe001=DUMMY\n\
[Switch001]\nName=Free Switch\nDefaultToEngaged=N\n";
        let path = dir.join("gc.organ");
        std::fs::write(&path, odf).unwrap();
        let (console, _r) = Console::headless(44_100);
        console.load(&path).unwrap();
        console.set_stop(0, true);
        console.set_switch(0, true);
        assert!(console.switches()[0].1);
        console.general_cancel();
        assert!(!console.stops()[0].2);
        assert!(
            !console.switches()[0].1,
            "general_cancel must clear free console switches"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn another_sound_device_keeps_polyphony_wind_and_routing() {
        let (old, _r) = Console::headless(48_000);
        old.set_max_voices(300);
        old.set_wind_depth(0.5);
        old.set_audio_route(2, 1);
        let (new, _r) = Console::headless(44_100);
        new.sound_like(&old);
        assert_eq!(new.max_voices(), old.max_voices());
        assert_eq!(new.wind_depth().to_bits(), old.wind_depth().to_bits());
        assert_eq!(lock(&new.control).group_bus, lock(&old.control).group_bus);
    }

    /// The lamps of a real console follow every way a stop can move, not only a click on it.
    #[test]
    fn lamps_follow_combinations_cancel_swell_and_the_next_organ() {
        let dir = std::env::temp_dir().join(format!("organcraft-lamps-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let organ = |stops: usize| {
            let mut t = format!(
                "[Organ]\nChurchName=Lamps\nNumberOfManuals=1\nNumberOfEnclosures=1\n\
[Enclosure001]\nName=Swell\n[Manual001]\nName=Great\nNumberOfStops={stops}\n"
            );
            for i in 1..=stops {
                t += &format!("Stop{i:03}={i:03}\n");
            }
            for i in 1..=stops {
                t += &format!("[Stop{i:03}]\nName=Stop {i}\n");
            }
            let path = dir.join(format!("{stops}.organ"));
            std::fs::write(&path, t).unwrap();
            path
        };
        let (console, _r) = Console::headless(48_000);
        console.load(&organ(3)).unwrap();
        // What the hardware console shows: the last value it was sent per control.
        let seen = Arc::new(Mutex::new(HashMap::<(u8, u8), u8>::new()));
        let into = Arc::clone(&seen);
        lock_out(&console.midi_out).open(
            "test",
            0,
            Box::new(move |b| {
                if let [status, number, value] = *b {
                    into.lock().unwrap().insert((status, number), value);
                }
                true
            }),
        );
        console.follow_with_lamps();
        let wait = |what: &str, control: (u8, u8), value: u8| {
            let started = Instant::now();
            while seen.lock().unwrap().get(&control) != Some(&value) {
                assert!(started.elapsed().as_secs() < 10, "{what}: {seen:?}");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        };
        wait("the state on connecting", (0x90, 2), 0);
        console.set_all_stops(true);
        wait("all stops", (0x90, 2), 127);
        console.general_cancel();
        wait("general cancel", (0x90, 2), 0);
        console.apply_registration(&crate::combinations::Registration {
            stops: vec!["Stop003".to_owned()],
            ..Default::default()
        });
        wait("a combination", (0x90, 2), 127);
        console.set_enclosure(0, 0.0);
        wait("the swell", (0xB0, 11), 0);
        console.load(&organ(1)).unwrap();
        wait("a stop the next organ does not have", (0x90, 2), 0);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn per_stop_voicing_adjusts_gain_pan_and_polyphony_cap_works() {
        let dir = std::env::temp_dir().join(format!("organcraft-voicing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let sr = 44_100u32;
        let frames = 4_410usize;
        let mut pcm = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let s = (std::f32::consts::TAU * 440.0 * i as f32 / sr as f32).sin();
            pcm.extend_from_slice(&((s * 12_000.0) as i16).to_le_bytes());
        }
        let mut w = wav(1, 16, &pcm);
        let mut smpl = Vec::new();
        for x in [0u32, 0, 0, 60, 0, 0, 0, 1, 0, 0, 0, 441, 3_969, 0, 0] {
            smpl.extend_from_slice(&x.to_le_bytes());
        }
        w.extend_from_slice(b"smpl");
        w.extend_from_slice(&(smpl.len() as u32).to_le_bytes());
        w.extend_from_slice(&smpl);
        let riff_len = (w.len() - 8) as u32;
        w[4..8].copy_from_slice(&riff_len.to_le_bytes());
        std::fs::write(dir.join("p.wav"), w).unwrap();

        let odf = "[Organ]\nChurchName=Voicing Test\nNumberOfManuals=1\n\
[Manual001]\nName=Great\nNumberOfLogicalKeys=1\nFirstAccessibleKeyMIDINoteNumber=60\n\
NumberOfStops=1\nStop001=001\n\
[Stop001]\nName=Principal 8\nNumberOfLogicalPipes=1\nPipe001=p.wav\n";
        let path = dir.join("voicing.organ");
        std::fs::write(&path, odf).unwrap();

        let (console, mut renderer) = Console::headless(sr);
        console.load(&path).unwrap();
        console.set_stop(0, true);
        console.key(0, 60, true);

        let peak_lr = |r: &mut Renderer| -> (f32, f32) {
            let mut buf = vec![0.0f32; 1024 * 2];
            r.render_interleaved(&mut buf, 2);
            let mut pl = 0.0f32;
            let mut pr = 0.0f32;
            for f in buf.as_chunks::<2>().0 {
                pl = pl.max(f[0].abs());
                pr = pr.max(f[1].abs());
            }
            (pl, pr)
        };

        let (l0, r0) = peak_lr(&mut renderer);
        assert!((l0 - r0).abs() < 1e-3 && l0 > 0.05, "center: {l0}, {r0}");

        // Pan hard left and cut by -6 dB (~half amplitude on left, silent on right).
        console.set_stop_voicing(0, Some(-6.0), Some(0.0), Some(-1.0), Some(0.0));
        let (l1, r1) = peak_lr(&mut renderer);
        assert!(
            r1 < 1e-4,
            "expected silent right channel on hard-left pan, got {r1}"
        );
        assert!(
            l1 < l0 * 0.65 && l1 > l0 * 0.35,
            "expected ~-6 dB on left: before={l0}, after={l1}"
        );

        // Reset restores centered full level.
        assert!(console.reset_stop_voicing(Some(0)));
        let (l2, r2) = peak_lr(&mut renderer);
        assert!((l2 - r2).abs() < 1e-3 && (l2 - l0).abs() < 0.02);

        // Polyphony cap clamps and stores cleanly.
        assert_eq!(console.set_max_voices(64), 64);
        assert_eq!(console.max_voices(), 64);
        assert_eq!(console.set_max_voices(4), 16);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn selective_rank_loading_skips_excluded_stop_and_saves_ram() {
        let dir =
            std::env::temp_dir().join(format!("organcraft-rank-load-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make_wav = |freq: f32| {
            let pcm: Vec<i16> = (0..1200)
                .map(|i| {
                    ((std::f32::consts::TAU * freq * i as f32 / 48_000.0).sin() * 14_000.0) as i16
                })
                .collect();
            let mut out = Vec::new();
            let data_bytes = (pcm.len() * 2) as u32;
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
            out.extend_from_slice(b"WAVEfmt ");
            out.extend_from_slice(&16u32.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&48_000u32.to_le_bytes());
            out.extend_from_slice(&(48_000u32 * 2).to_le_bytes());
            out.extend_from_slice(&2u16.to_le_bytes());
            out.extend_from_slice(&16u16.to_le_bytes());
            out.extend_from_slice(b"data");
            out.extend_from_slice(&data_bytes.to_le_bytes());
            for s in pcm {
                out.extend_from_slice(&s.to_le_bytes());
            }
            out
        };
        std::fs::write(dir.join("p1.wav"), make_wav(440.0)).unwrap();
        std::fs::write(dir.join("p2.wav"), make_wav(880.0)).unwrap();
        let odf = "[Organ]\nChurchName=RankLoadTest\nNumberOfManuals=1\n\
[Manual001]\nName=Great\nFirstAccessibleKeyLogicalKeyNumber=1\nFirstAccessibleKeyMIDINoteNumber=60\n\
NumberOfAccessibleKeys=1\nNumberOfLogicalKeys=1\nNumberOfStops=2\nStop001=001\nStop002=002\n\
[Stop001]\nName=Principal 8'\nFirstAccessiblePipeLogicalKeyNumber=1\n\
FirstAccessiblePipeLogicalPipeNumber=1\nNumberOfAccessiblePipes=1\nNumberOfLogicalPipes=1\n\
Pipe001=p1.wav\n\
[Stop002]\nName=Octave 4'\nFirstAccessiblePipeLogicalKeyNumber=1\n\
FirstAccessiblePipeLogicalPipeNumber=1\nNumberOfAccessiblePipes=1\nNumberOfLogicalPipes=1\n\
Pipe001=p2.wav\n";
        let odf_path = dir.join("test.organ");
        std::fs::write(&odf_path, odf).unwrap();

        let full = load_organ_excluding(
            &odf_path,
            48_000,
            &LoadProgress::default(),
            Some(&std::collections::BTreeSet::new()),
        )
        .unwrap();
        assert_eq!(full.report.stops, 2);
        assert_eq!(full.report.skipped_stops, 0);
        assert_eq!(full.report.pipes_loaded, 2);
        assert!(full.stops[0].loaded && full.stops[1].loaded);

        let mut excluded = std::collections::BTreeSet::new();
        excluded.insert("Stop002".to_owned());
        let partial =
            load_organ_excluding(&odf_path, 48_000, &LoadProgress::default(), Some(&excluded))
                .unwrap();
        assert_eq!(partial.report.stops, 2);
        assert_eq!(partial.report.skipped_stops, 1);
        assert_eq!(partial.report.pipes_loaded, 1);
        assert!(partial.report.sample_megabytes < full.report.sample_megabytes);
        assert!(partial.stops[0].loaded);
        assert!(!partial.stops[1].loaded);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn multi_output_routing_separates_windchest_groups_into_channel_pairs() {
        let dir =
            std::env::temp_dir().join(format!("organcraft-multi-out-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let make_wav = |freq: f32| {
            let pcm: Vec<i16> = (0..2400)
                .map(|i| {
                    ((std::f32::consts::TAU * freq * i as f32 / 48_000.0).sin() * 16_000.0) as i16
                })
                .collect();
            let mut out = Vec::new();
            let data_bytes = (pcm.len() * 2) as u32;
            out.extend_from_slice(b"RIFF");
            out.extend_from_slice(&(36 + data_bytes).to_le_bytes());
            out.extend_from_slice(b"WAVEfmt ");
            out.extend_from_slice(&16u32.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&1u16.to_le_bytes());
            out.extend_from_slice(&48_000u32.to_le_bytes());
            out.extend_from_slice(&(48_000u32 * 2).to_le_bytes());
            out.extend_from_slice(&2u16.to_le_bytes());
            out.extend_from_slice(&16u16.to_le_bytes());
            out.extend_from_slice(b"data");
            out.extend_from_slice(&data_bytes.to_le_bytes());
            for s in pcm {
                out.extend_from_slice(&s.to_le_bytes());
            }
            out
        };
        std::fs::write(dir.join("p1.wav"), make_wav(440.0)).unwrap();
        let odf = "[Organ]\nChurchName=MultiOut\nNumberOfManuals=1\nNumberOfWindchestGroups=2\n\
[WindchestGroup001]\nName=Great\n\
[WindchestGroup002]\nName=Swell\n\
[Manual001]\nName=Great\nFirstAccessibleKeyLogicalKeyNumber=1\nFirstAccessibleKeyMIDINoteNumber=60\n\
NumberOfAccessibleKeys=1\nNumberOfLogicalKeys=1\nNumberOfStops=1\nStop001=001\n\
[Stop001]\nName=Principal 8'\nWindchestGroup=002\nFirstAccessiblePipeLogicalKeyNumber=1\n\
FirstAccessiblePipeLogicalPipeNumber=1\nNumberOfAccessiblePipes=1\nNumberOfLogicalPipes=1\n\
Pipe001=p1.wav\n";
        let odf_path = dir.join("test.organ");
        std::fs::write(&odf_path, odf).unwrap();

        let organ = load_organ(&odf_path, 48_000).unwrap();
        let (console, mut renderer) = Console::headless(48_000);
        console.install(organ);
        console.set_reverb(0.0, 0.5, 0.5);
        // WindchestGroup002 has group index 2 -> route to stereo pair 1 (Ch 3-4).
        console.set_audio_route(2, 1);
        console.set_stop(0, true);
        console.key(0, 60, true);

        let mut buf4 = vec![0.0f32; 512 * 4];
        renderer.render_interleaved(&mut buf4, 4);
        let mut p01 = 0.0f32;
        let mut p23 = 0.0f32;
        for f in buf4.as_chunks::<4>().0 {
            p01 = p01.max(f[0].abs()).max(f[1].abs());
            p23 = p23.max(f[2].abs()).max(f[3].abs());
        }
        assert!(
            p01 < 1e-4,
            "expected silent Ch 1-2 when routed to Ch 3-4, got {p01}"
        );
        assert!(p23 > 0.05, "expected audio on Ch 3-4, got {p23}");

        let _ = std::fs::remove_dir_all(&dir);
    }
}
