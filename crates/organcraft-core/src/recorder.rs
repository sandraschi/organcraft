//! Microphone recorder for capture sessions: the default (or a named) audio input, written as
//! a 32-bit float WAV at the device's own sample rate and channel count.
//!
//! The audio callback only pushes samples into a lock-free ring and updates atomics. A writer
//! thread drains the ring to disk, so the callback never allocates, locks or touches a file.
//! Samples that do not fit in the ring are counted as dropped and reported, never hidden.

use crate::CoreError;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// Ring size in samples: about ten seconds of 48 kHz stereo.
const RING: usize = 1 << 20;

#[derive(Debug, Clone, Serialize)]
pub struct InputDevice {
    pub name: String,
    pub is_default: bool,
    pub sample_rate: Option<u32>,
    pub channels: Option<u16>,
    pub sample_format: Option<String>,
}

/// What a finished (or running) take looks like.
#[derive(Debug, Clone, Serialize)]
pub struct TakeReport {
    pub path: PathBuf,
    pub device: String,
    pub sample_rate: u32,
    pub channels: u16,
    pub frames: u64,
    pub seconds: f64,
    /// Highest absolute sample value seen, 1.0 is full scale. 0.0 means digital silence.
    pub peak: f32,
    pub dropped_samples: u64,
    pub running: bool,
}

#[derive(Default)]
struct Shared {
    stop: AtomicBool,
    written_samples: AtomicU64,
    dropped_samples: AtomicU64,
    peak_bits: AtomicU32,
}

fn audio(e: impl std::fmt::Display) -> CoreError {
    CoreError::Audio(e.to_string())
}

/// Every audio input the system offers, with the format it would record in.
pub fn inputs() -> Result<Vec<InputDevice>, CoreError> {
    let host = crate::engine::sound_host();
    let default = host.default_input_device().and_then(|d| d.name().ok());
    let mut out = Vec::new();
    for dev in host.input_devices().map_err(audio)? {
        let name = dev.name().unwrap_or_else(|_| "(unnamed input)".to_string());
        let cfg = dev.default_input_config().ok();
        out.push(InputDevice {
            is_default: default.as_deref() == Some(name.as_str()),
            sample_rate: cfg.as_ref().map(|c| c.sample_rate().0),
            channels: cfg.as_ref().map(cpal::SupportedStreamConfig::channels),
            sample_format: cfg.as_ref().map(|c| format!("{:?}", c.sample_format())),
            name,
        });
    }
    Ok(out)
}

/// Drain `rx` into a float WAV until `shared.stop` is set and the ring is empty.
fn spawn_writer(
    path: &Path,
    sample_rate: u32,
    channels: u16,
    mut rx: rtrb::Consumer<f32>,
    shared: Arc<Shared>,
) -> Result<JoinHandle<Result<(), String>>, CoreError> {
    let spec = hound::WavSpec {
        channels,
        sample_rate,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).map_err(audio)?;
    std::thread::Builder::new()
        .name("organcraft-recorder".into())
        .spawn(move || {
            loop {
                let stopping = shared.stop.load(Ordering::Acquire);
                let mut wrote = 0u64;
                while let Ok(s) = rx.pop() {
                    writer.write_sample(s).map_err(|e| e.to_string())?;
                    wrote += 1;
                }
                shared.written_samples.fetch_add(wrote, Ordering::Relaxed);
                if stopping {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            writer.finalize().map_err(|e| e.to_string())
        })
        .map_err(CoreError::Io)
}

/// Push one callback's samples into the ring. Runs on the audio thread.
fn push_block(tx: &mut rtrb::Producer<f32>, shared: &Shared, samples: impl Iterator<Item = f32>) {
    let mut peak = f32::from_bits(shared.peak_bits.load(Ordering::Relaxed));
    let mut dropped = 0u64;
    for s in samples {
        peak = peak.max(s.abs());
        if tx.push(s).is_err() {
            dropped += 1;
        }
    }
    shared.peak_bits.store(peak.to_bits(), Ordering::Relaxed);
    if dropped > 0 {
        shared.dropped_samples.fetch_add(dropped, Ordering::Relaxed);
    }
}

/// A take in progress. Dropping it stops the take and closes the file.
pub struct Recorder {
    stream: Option<cpal::Stream>,
    writer: Option<JoinHandle<Result<(), String>>>,
    shared: Arc<Shared>,
    path: PathBuf,
    device: String,
    sample_rate: u32,
    channels: u16,
    started: Instant,
}

impl Recorder {
    /// Start recording to `path` from the named input, or the default input.
    pub fn start(path: &Path, device: Option<&str>) -> Result<Self, CoreError> {
        let host = crate::engine::sound_host();
        let dev = match device {
            None => host
                .default_input_device()
                .ok_or_else(|| CoreError::Audio("no default audio input".into()))?,
            Some(wanted) => host
                .input_devices()
                .map_err(audio)?
                .find(|d| d.name().is_ok_and(|n| n == wanted))
                .ok_or_else(|| CoreError::Audio(format!("no audio input named '{wanted}'")))?,
        };
        let name = dev.name().unwrap_or_else(|_| "(unnamed input)".to_string());
        let cfg = dev.default_input_config().map_err(audio)?;
        let (sample_rate, channels, format) =
            (cfg.sample_rate().0, cfg.channels(), cfg.sample_format());
        if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
            std::fs::create_dir_all(dir)?;
        }
        let (mut tx, rx) = rtrb::RingBuffer::<f32>::new(RING);
        let shared = Arc::new(Shared::default());
        let writer = spawn_writer(path, sample_rate, channels, rx, Arc::clone(&shared))?;
        let sh = Arc::clone(&shared);
        let on_error =
            |e: cpal::StreamError| eprintln!("organcraft recorder: input stream error: {e}");
        let config: cpal::StreamConfig = cfg.into();
        let built = match format {
            cpal::SampleFormat::F32 => dev.build_input_stream(
                &config,
                move |d: &[f32], _: &cpal::InputCallbackInfo| {
                    push_block(&mut tx, &sh, d.iter().copied())
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::I16 => dev.build_input_stream(
                &config,
                move |d: &[i16], _: &cpal::InputCallbackInfo| {
                    push_block(&mut tx, &sh, d.iter().map(|s| f32::from(*s) / 32_768.0));
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::I32 => dev.build_input_stream(
                &config,
                move |d: &[i32], _: &cpal::InputCallbackInfo| {
                    push_block(
                        &mut tx,
                        &sh,
                        d.iter().map(|s| (f64::from(*s) / 2_147_483_648.0) as f32),
                    );
                },
                on_error,
                None,
            ),
            cpal::SampleFormat::U16 => dev.build_input_stream(
                &config,
                move |d: &[u16], _: &cpal::InputCallbackInfo| {
                    push_block(
                        &mut tx,
                        &sh,
                        d.iter().map(|s| (f32::from(*s) - 32_768.0) / 32_768.0),
                    );
                },
                on_error,
                None,
            ),
            other => {
                shared.stop.store(true, Ordering::Release);
                return Err(CoreError::Unsupported(format!(
                    "input sample format {other:?}"
                )));
            }
        };
        let stream = match built
            .map_err(audio)
            .and_then(|s| s.play().map_err(audio).map(|()| s))
        {
            Ok(s) => s,
            Err(e) => {
                shared.stop.store(true, Ordering::Release);
                return Err(e);
            }
        };
        Ok(Self {
            stream: Some(stream),
            writer: Some(writer),
            shared,
            path: path.to_owned(),
            device: name,
            sample_rate,
            channels,
            started: Instant::now(),
        })
    }

    pub fn elapsed(&self) -> Duration {
        self.started.elapsed()
    }

    pub fn report(&self) -> TakeReport {
        let frames =
            self.shared.written_samples.load(Ordering::Relaxed) / u64::from(self.channels.max(1));
        TakeReport {
            path: self.path.clone(),
            device: self.device.clone(),
            sample_rate: self.sample_rate,
            channels: self.channels,
            frames,
            seconds: frames as f64 / f64::from(self.sample_rate.max(1)),
            peak: f32::from_bits(self.shared.peak_bits.load(Ordering::Relaxed)),
            dropped_samples: self.shared.dropped_samples.load(Ordering::Relaxed),
            running: self.writer.is_some(),
        }
    }

    fn close(&mut self) -> Result<(), CoreError> {
        // Stop the device first so nothing more is pushed, then let the writer drain the ring.
        self.stream = None;
        self.shared.stop.store(true, Ordering::Release);
        match self.writer.take() {
            None => Ok(()),
            Some(handle) => match handle.join() {
                Ok(Ok(())) => Ok(()),
                Ok(Err(e)) => Err(CoreError::Audio(format!(
                    "writing {}: {e}",
                    self.path.display()
                ))),
                Err(_) => Err(CoreError::Audio(
                    "the recorder's writer thread crashed".into(),
                )),
            },
        }
    }

    /// Stop the take, finish the file and say what was recorded.
    pub fn stop(mut self) -> Result<TakeReport, CoreError> {
        self.close()?;
        Ok(self.report())
    }
}

impl Drop for Recorder {
    fn drop(&mut self) {
        let _ = self.close();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_writer_drains_the_ring_into_a_float_wav_and_drops_are_counted() {
        let dir = std::env::temp_dir().join(format!("organcraft-rec-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("take.wav");
        let (mut tx, rx) = rtrb::RingBuffer::<f32>::new(8);
        let shared = Arc::new(Shared::default());
        // Ten samples into a ring of eight, before the writer starts: two are dropped.
        push_block(&mut tx, &shared, (0..10).map(|i| i as f32 / 10.0));
        let writer = spawn_writer(&path, 48_000, 2, rx, Arc::clone(&shared)).unwrap();
        shared.stop.store(true, Ordering::Release);
        writer.join().unwrap().unwrap();
        assert_eq!(shared.dropped_samples.load(Ordering::Relaxed), 2);
        assert_eq!(shared.written_samples.load(Ordering::Relaxed), 8);
        assert!((f32::from_bits(shared.peak_bits.load(Ordering::Relaxed)) - 0.9).abs() < 1e-6);
        let mut reader = hound::WavReader::open(&path).unwrap();
        assert_eq!(reader.spec().channels, 2);
        assert_eq!(reader.spec().sample_format, hound::SampleFormat::Float);
        let samples: Vec<f32> = reader.samples::<f32>().map(Result::unwrap).collect();
        assert_eq!(samples.len(), 8);
        assert!((samples[7] - 0.7).abs() < 1e-6);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
