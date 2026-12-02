//! The playing engine: loads an organ's pipes, opens the audio output and every MIDI input,
//! and turns keys and stops into sampler voices.
//!
//! Threads: the audio callback owns the sampler and only reads a lock-free ring buffer. MIDI
//! callbacks and the UI share the console state behind a mutex and push messages into that
//! ring. Nothing here reports a state it has not measured.
//!
//! Not built yet (and shown as such by callers): couplers, enclosures, tremulants, windchest
//! routing, `.orgue` archives.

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
    On { id: u64, sample: Arc<PipeSample> },
    Off { id: u64 },
    AllOff,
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

pub struct LoadedOrgan {
    pub def: odf::OrganDef,
    pub stops: Vec<LoadedStop>,
    pub report: LoadReport,
}

/// Decode a PCM WAV into interleaved stereo f32 plus its loop and release positions.
pub fn decode_wav(bytes: &[u8]) -> Result<(Arc<[f32]>, riff::SamplerMeta), CoreError> {
    let meta = riff::read_sampler_meta(&mut std::io::Cursor::new(bytes))?;
    let fmt = meta.format.clone().ok_or(riff::RiffError::Malformed("no fmt chunk"))?;
    let start = meta.data_offset.ok_or(riff::RiffError::Malformed("no data chunk"))? as usize;
    let end = (start + meta.data_bytes as usize).min(bytes.len());
    let raw = &bytes[start.min(end)..end];
    let ch = usize::from(fmt.channels);
    if ch == 0 || ch > 2 {
        return Err(CoreError::Unsupported(format!("{} channels", fmt.channels)));
    }
    let mono: Vec<f32> = match (fmt.format_tag, fmt.bits_per_sample) {
        (1 | 0xFFFE, 16) => raw.chunks_exact(2).map(|b| f32::from(i16::from_le_bytes([b[0], b[1]])) / 32_768.0).collect(),
        (1 | 0xFFFE, 24) => raw
            .chunks_exact(3)
            .map(|b| (i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8) as f32 / 8_388_608.0)
            .collect(),
        (3, 32) => raw.chunks_exact(4).map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect(),
        (tag, bits) => return Err(CoreError::Unsupported(format!("WAV format tag {tag} with {bits} bits"))),
    };
    let stereo: Vec<f32> = if ch == 2 { mono } else { mono.iter().flat_map(|v| [*v, *v]).collect() };
    Ok((stereo.into(), meta))
}

/// Read the definition and every pipe it uses into memory, tuned for `output_rate`.
pub fn load_organ(path: &Path, output_rate: u32) -> Result<LoadedOrgan, CoreError> {
    let started = Instant::now();
    let def = odf::parse_odf_file(path)?;
    let base = path.parent().unwrap_or(Path::new("."));
    let mut cache: HashMap<String, Option<(Arc<[f32]>, riff::SamplerMeta)>> = HashMap::new();
    let mut problems: Vec<String> = Vec::new();
    let (mut loaded, mut silent, mut bytes) = (0usize, 0usize, 0u64);
    let mut stops = Vec::new();
    for (mi, m) in def.manuals.iter().enumerate() {
        for s in &m.stops {
            let mut by_note: Vec<Option<Arc<PipeSample>>> = vec![None; 128];
            for note in 0..128u32 {
                let Some(pipe) = def.pipe_for_note(m, &s.group, note) else { continue };
                let Some(res) = def.resolve_pipe(&s.group, pipe) else {
                    silent += 1;
                    continue;
                };
                let rel = res.path.replace('\\', "/");
                let entry = cache.entry(rel.to_ascii_lowercase()).or_insert_with(|| {
                    let file = base.join(rel.trim_start_matches("./"));
                    match std::fs::read(&file).map_err(CoreError::from).and_then(|b| {
                        bytes += b.len() as u64;
                        decode_wav(&b)
                    }) {
                        Ok(v) => Some(v),
                        Err(e) => {
                            if problems.len() < 20 {
                                problems.push(format!("{}: {e}", file.display()));
                            }
                            None
                        }
                    }
                });
                let Some((data, meta)) = entry else {
                    silent += 1;
                    continue;
                };
                let frames = data.len() / 2;
                let rate = meta.format.as_ref().map_or(output_rate, |f| f.sample_rate);
                let (loop_start, loop_end) = meta
                    .loops
                    .first()
                    .map(|l| (l.start_frame as usize, (l.end_frame as usize + 1).min(frames)))
                    .filter(|(a, b)| b > a)
                    .unwrap_or((0, 0));
                let release_start = meta.cue_frames.first().map(|c| *c as usize).filter(|c| *c >= loop_end && *c + 1 < frames);
                by_note[note as usize] = Some(Arc::new(PipeSample {
                    data: data.clone(),
                    frames,
                    loop_start,
                    loop_end,
                    release_start,
                    gain: res.gain,
                    step: f64::from(rate) / f64::from(output_rate.max(1))
                        * (f64::from(res.pitch_correction_cents) / 1200.0).exp2(),
                }));
                loaded += 1;
            }
            // Divided stops share one name in the definition; tell the halves apart by where they start.
            let first_key_of = |group: &str| def.stop_details.get(group).map_or(1, |d| d.first_key_number);
            let twin_keys: Vec<u32> = m.stops.iter().filter(|o| o.name == s.name).map(|o| first_key_of(&o.group)).collect();
            let twins = twin_keys.len() > 1;
            let lowest = twin_keys.iter().copied().min().unwrap_or(1);
            let label = match (twins, first_key_of(&s.group) > lowest) {
                (true, false) => format!("{} (bass)", s.name),
                (true, true) => format!("{} (treble)", s.name),
                _ => s.name.clone(),
            };
            stops.push(LoadedStop { group: s.group.clone(), label, manual: mi, by_note });
        }
    }
    let mut not_applied = Vec::new();
    if !def.enclosures.is_empty() {
        not_applied.push("enclosures (swell) are not applied yet".to_owned());
    }
    if !def.tremulants.is_empty() {
        not_applied.push("tremulants are not applied yet".to_owned());
    }
    not_applied.push("couplers are not applied yet".to_owned());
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
    held: Vec<[bool; 128]>,
    dropped: u64,
}

impl Control {
    fn push(&mut self, m: Msg) {
        if self.tx.push(m).is_err() {
            self.dropped += 1;
        }
    }

    fn voice_id(stop: usize, note: u8) -> u64 {
        (stop as u64) << 8 | u64::from(note)
    }

    fn key(&mut self, manual: usize, note: u8, down: bool) {
        let n = usize::from(note & 0x7F);
        let Some(held) = self.held.get_mut(manual) else { return };
        if held[n] == down {
            return;
        }
        held[n] = down;
        let mut out = Vec::new();
        if let Some(org) = &self.organ {
            for (i, s) in org.stops.iter().enumerate() {
                if s.manual == manual && self.drawn.get(i).copied().unwrap_or(false) {
                    if let Some(p) = &s.by_note[n] {
                        out.push(if down { Msg::On { id: Self::voice_id(i, note), sample: p.clone() } } else { Msg::Off { id: Self::voice_id(i, note) } });
                    }
                }
            }
        }
        for m in out {
            self.push(m);
        }
    }

    fn stop(&mut self, index: usize, on: bool) {
        let Some(d) = self.drawn.get_mut(index) else { return };
        if *d == on {
            return;
        }
        *d = on;
        let mut out = Vec::new();
        if let Some(org) = &self.organ {
            let s = &org.stops[index];
            if let Some(held) = self.held.get(s.manual) {
                for n in (0..128u8).filter(|n| held[usize::from(*n)]) {
                    if let Some(p) = &s.by_note[usize::from(n)] {
                        out.push(if on { Msg::On { id: Self::voice_id(index, n), sample: p.clone() } } else { Msg::Off { id: Self::voice_id(index, n) } });
                    }
                }
            }
        }
        for m in out {
            self.push(m);
        }
    }

    /// Zero-config MIDI plan: channels 1 to 3 play the keyboards in order, channel 4 the pedal.
    fn manual_for_channel(&self, channel: u8) -> Option<usize> {
        let org = self.organ.as_ref()?;
        if channel == 3 {
            return org.def.manuals.iter().position(|m| m.is_pedal);
        }
        org.def.manuals.iter().enumerate().filter(|(_, m)| !m.is_pedal).map(|(i, _)| i).nth(usize::from(channel))
    }

    fn midi(&mut self, bytes: &[u8]) {
        let [status, note, rest @ ..] = bytes else { return };
        let velocity = rest.first().copied().unwrap_or(0);
        let down = match status & 0xF0 {
            0x90 => velocity > 0,
            0x80 => false,
            _ => return,
        };
        if let Some(manual) = self.manual_for_channel(status & 0x0F) {
            self.key(manual, *note, down);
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

impl Engine {
    /// Open the default audio output. Fails with the system's own error text.
    pub fn start() -> Result<Self, CoreError> {
        let host = cpal::default_host();
        let dev = host.default_output_device().ok_or_else(|| CoreError::Audio("no default output device".into()))?;
        let device = dev.name().unwrap_or_else(|_| "unknown device".into());
        let cfg = dev.default_output_config().map_err(|e| CoreError::Audio(e.to_string()))?;
        if cfg.sample_format() != cpal::SampleFormat::F32 {
            return Err(CoreError::Unsupported(format!("output sample format {:?}", cfg.sample_format())));
        }
        let sample_rate = cfg.sample_rate().0;
        let channels = cfg.channels();
        let (tx, mut rx) = rtrb::RingBuffer::<Msg>::new(RING);
        let shared = Arc::new(Shared { voices: AtomicUsize::new(0), peak_bits: AtomicU32::new(0), master_bits: AtomicU32::new(0.25f32.to_bits()) });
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
                        for (out, m) in block.chunks_exact_mut(ch).zip(mix.chunks_exact(2)) {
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
        let control = Arc::new(Mutex::new(Control { organ: None, tx, drawn: Vec::new(), held: Vec::new(), dropped: 0 }));
        Ok(Self { control, shared, midi: Vec::new(), device, sample_rate, channels, _stream: stream })
    }

    /// Open every MIDI input the system lists. A port that cannot be opened stays in the list
    /// with its error; none is skipped.
    pub fn open_midi(&mut self) {
        self.midi.clear();
        let probe = match midir::MidiInput::new("organcraft-probe") {
            Ok(p) => p,
            Err(e) => {
                self.midi.push(MidiPort { name: "(MIDI system)".into(), error: Some(e.to_string()), messages: Arc::default(), _conn: None });
                return;
            }
        };
        for port in probe.ports() {
            let name = probe.port_name(&port).unwrap_or_else(|_| "unknown port".into());
            let messages = Arc::new(AtomicU64::new(0));
            let (count, control) = (messages.clone(), self.control.clone());
            let result = midir::MidiInput::new("organcraft").map_err(|e| e.to_string()).and_then(|mut input| {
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
            self.midi.push(MidiPort { name, error, messages, _conn: conn });
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Load an organ and make it the playing instrument. All stops start pushed in.
    pub fn load(&mut self, path: &Path) -> Result<LoadReport, CoreError> {
        let organ = load_organ(path, self.sample_rate)?;
        let report = organ.report.clone();
        let mut c = lock(&self.control);
        c.push(Msg::AllOff);
        c.drawn = vec![false; organ.stops.len()];
        c.held = vec![[false; 128]; organ.def.manuals.len()];
        c.organ = Some(organ);
        Ok(report)
    }

    /// (label, manual index, drawn) for every stop of the loaded organ.
    pub fn stops(&self) -> Vec<(String, usize, bool)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.stops.iter().enumerate().map(|(i, s)| (s.label.clone(), s.manual, c.drawn.get(i).copied().unwrap_or(false))).collect()
        })
    }

    /// (name, is_pedal, first MIDI note, key count) for every manual of the loaded organ.
    pub fn manuals(&self) -> Vec<(String, bool, u8, u8)> {
        let c = lock(&self.control);
        c.organ.as_ref().map_or_else(Vec::new, |o| {
            o.def.manuals.iter().map(|m| (m.name.clone(), m.is_pedal, m.first_midi_note.min(127) as u8, m.keys.min(127) as u8)).collect()
        })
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

    pub fn key(&self, manual: usize, note: u8, down: bool) {
        lock(&self.control).key(manual, note, down);
    }

    pub fn panic(&self) {
        let mut c = lock(&self.control);
        for h in &mut c.held {
            *h = [false; 128];
        }
        c.push(Msg::AllOff);
    }

    pub fn set_master_gain(&self, gain: f32) {
        self.shared.master_bits.store(gain.clamp(0.0, 4.0).to_bits(), Ordering::Relaxed);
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
                .map(|p| MidiPortStatus { name: p.name.clone(), open: p.error.is_none(), error: p.error.clone(), messages: p.messages.load(Ordering::Relaxed) })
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
        assert!(matches!(decode_wav(&wav(1, 8, &[0, 0])), Err(CoreError::Unsupported(_))));
        assert!(matches!(decode_wav(&wav(6, 16, &[0; 12])), Err(CoreError::Unsupported(_))));
    }

    #[test]
    fn loading_a_missing_organ_is_an_error() {
        assert!(load_organ(Path::new("no/such/organ.organ"), 48_000).is_err());
    }
}
