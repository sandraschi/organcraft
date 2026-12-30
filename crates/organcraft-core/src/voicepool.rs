//! The sampler's voices spread over a few cores, for big registrations.
//!
//! A full tutti of a large set holds close to a thousand voices, more than one core mixes in
//! real time on a laptop. The voices live in `parts`, each a [`Sampler`] of its own with the
//! same windchest, tremulant and tuning state (every such message goes to all parts). A new
//! note goes to the part with the fewest voices sounding. For each block the audio thread
//! opens the parts to claim, wakes the workers and claims parts itself; whoever claims a part
//! mixes it into the part's own buffer. When every part is done the audio thread adds the
//! buffers in part order, so the result does not depend on which thread mixed which part.
//!
//! Real-time rules: the audio thread never waits on a lock (a part's mutex is only taken by
//! whoever claimed it, and by the audio thread after all parts are done, so it is always free),
//! allocates nothing after construction, and is never worse off than mixing alone: a worker
//! that is late or asleep simply leaves its part to the audio thread. Below
//! [`PARALLEL_FROM`] voices no worker is woken.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::JoinHandle;

use organcraft_dsp::sampler::{PipeSample, Sampler, StopVoicing, GROUPS};

/// Voices sounding in the last block from which the workers are woken.
pub(crate) const PARALLEL_FROM: usize = 128;
/// At most this many parts, the audio thread's included.
const MAX_PARTS: usize = 4;

struct PartState {
    sampler: Sampler,
    buf: Vec<f32>,
    active: usize,
    /// Samples of voices that finished, handed to the trash queue by the audio thread. Its
    /// capacity is the part's voice count, so pushing never allocates.
    retired: Vec<Arc<PipeSample>>,
}

struct Part {
    state: Mutex<PartState>,
    claimed: AtomicBool,
}

struct Job {
    parts: Vec<Arc<Part>>,
    /// Stereo frames of the current block.
    frames: AtomicUsize,
    /// Parts finished in the current block.
    done: AtomicUsize,
    shutdown: AtomicBool,
}

fn lock(m: &Mutex<PartState>) -> MutexGuard<'_, PartState> {
    m.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

impl Job {
    /// Claim and mix parts until none is left to claim.
    fn work(&self) {
        for part in &self.parts {
            if part
                .claimed
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Relaxed)
                .is_ok()
            {
                let frames = self.frames.load(Ordering::Acquire);
                {
                    let mut st = lock(&part.state);
                    let PartState {
                        sampler,
                        buf,
                        active,
                        retired,
                    } = &mut *st;
                    let out = &mut buf[..frames * 2];
                    out.fill(0.0);
                    *active = sampler.process_retiring(out, |s| {
                        // Within capacity: a part never holds more voices than that.
                        if retired.len() < retired.capacity() {
                            retired.push(s);
                        }
                    });
                }
                self.done.fetch_add(1, Ordering::AcqRel);
            }
        }
    }
}

pub(crate) struct VoicePool {
    job: Arc<Job>,
    workers: Vec<JoinHandle<()>>,
    /// Voices per part in the last block, to place new notes.
    load: [usize; MAX_PARTS],
    last_voices: usize,
}

impl VoicePool {
    /// `voices` in all, over up to [`MAX_PARTS`] parts (fewer on a machine with few cores).
    /// `max_frames` is the longest block [`VoicePool::mix`] is given.
    pub(crate) fn new(voices: usize, sample_rate: f32, max_frames: usize) -> Self {
        let cores = std::thread::available_parallelism().map_or(1, std::num::NonZero::get);
        // `ORGANCRAFT_VOICE_PARTS=1` mixes on the audio thread alone (troubleshooting, and
        // the tutti benchmark's comparison).
        let parts = std::env::var("ORGANCRAFT_VOICE_PARTS")
            .ok()
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(cores / 2);
        Self::with_parts(parts, voices, sample_rate, max_frames)
    }

    pub(crate) fn with_parts(
        parts: usize,
        voices: usize,
        sample_rate: f32,
        max_frames: usize,
    ) -> Self {
        let n = parts.clamp(1, MAX_PARTS);
        let per = voices.div_ceil(n);
        let job = Arc::new(Job {
            parts: (0..n)
                .map(|_| {
                    Arc::new(Part {
                        state: Mutex::new(PartState {
                            sampler: Sampler::new(per, sample_rate),
                            buf: vec![0.0; max_frames * 2],
                            active: 0,
                            retired: Vec::with_capacity(per),
                        }),
                        // Nothing to claim until the first block opens them.
                        claimed: AtomicBool::new(true),
                    })
                })
                .collect(),
            frames: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
            shutdown: AtomicBool::new(false),
        });
        let mut workers = Vec::new();
        for w in 1..n {
            let job = Arc::clone(&job);
            let spawned = std::thread::Builder::new()
                .name(format!("organcraft-voices-{w}"))
                .spawn(move || loop {
                    std::thread::park();
                    if job.shutdown.load(Ordering::Acquire) {
                        return;
                    }
                    job.work();
                });
            // Without a worker the audio thread mixes that part itself.
            if let Ok(h) = spawned {
                workers.push(h);
            }
        }
        Self {
            job,
            workers,
            load: [0; MAX_PARTS],
            last_voices: 0,
        }
    }

    pub(crate) fn parts(&self) -> usize {
        self.job.parts.len()
    }

    fn each(&self, mut f: impl FnMut(&mut Sampler)) {
        for p in &self.job.parts {
            f(&mut lock(&p.state).sampler);
        }
    }

    /// Start a voice in the part with the fewest voices; a stolen voice's sample comes back.
    pub(crate) fn note_on(&mut self, id: u64, sample: Arc<PipeSample>) -> Option<Arc<PipeSample>> {
        let n = self.parts();
        let k = (0..n).min_by_key(|&k| self.load[k]).unwrap_or(0);
        self.load[k] += 1;
        lock(&self.job.parts[k].state).sampler.note_on(id, sample)
    }

    pub(crate) fn note_off(&mut self, id: u64) {
        self.each(|s| s.note_off(id));
    }

    pub(crate) fn all_off(&mut self) {
        self.each(Sampler::all_off);
    }

    pub(crate) fn set_group_gain(&mut self, group: usize, gain: f32) {
        self.each(|s| s.set_group_gain(group, gain));
    }

    pub(crate) fn set_group_tremulant(
        &mut self,
        group: usize,
        on: bool,
        period_s: f32,
        depth: f32,
    ) {
        self.each(|s| s.set_group_tremulant(group, on, period_s, depth));
    }

    pub(crate) fn set_tuning(&mut self, a4_hz: f64, transpose: i8, offsets_cents: [f64; 12]) {
        self.each(|s| s.set_tuning(a4_hz, transpose, offsets_cents));
    }

    pub(crate) fn set_stop_voicing(&mut self, stop_idx: usize, voicing: StopVoicing) {
        self.each(|s| s.set_stop_voicing(stop_idx, voicing));
    }

    pub(crate) fn reset_voicing(&mut self) {
        self.each(Sampler::reset_voicing);
    }

    pub(crate) fn set_max_voices(&mut self, max_voices: usize) {
        let per = max_voices.div_ceil(self.parts()).max(1);
        self.each(|s| s.set_max_voices(per));
    }

    pub(crate) fn set_wind_depth(&mut self, depth: f32) {
        self.each(|s| s.set_wind_depth(depth));
    }

    pub(crate) fn set_group_bus(&mut self, group: usize, pair: u8) {
        self.each(|s| s.set_group_bus(group, pair));
    }

    /// Tell every part what the others draw from the wind supply (nothing to do with one part
    /// or steady wind).
    fn share_wind(&self) {
        let parts = &self.job.parts;
        if parts.len() < 2 || lock(&parts[0].state).sampler.wind_depth() <= 0.0 {
            return;
        }
        let mut own = [[0.0f32; GROUPS]; MAX_PARTS];
        let mut all = [0.0f32; GROUPS];
        for (o, p) in own.iter_mut().zip(parts) {
            *o = lock(&p.state).sampler.wind_load();
            for (a, x) in all.iter_mut().zip(o.iter()) {
                *a += x;
            }
        }
        for (o, p) in own.iter().zip(parts) {
            let mut elsewhere = all;
            for (e, x) in elsewhere.iter_mut().zip(o) {
                *e -= x;
            }
            lock(&p.state).sampler.set_wind_elsewhere(elsewhere);
        }
    }

    /// Mix all parts into multiple stereo output pairs (`buses[0]` = Ch 1-2, `buses[1]` = Ch 3-4,
    /// ...). Zero allocations on the audio thread.
    pub(crate) fn mix_multi(
        &mut self,
        buses: &mut [&mut [f32]],
        mut retire: impl FnMut(Arc<PipeSample>),
    ) -> usize {
        self.share_wind();
        let mut voices = 0;
        for (k, p) in self.job.parts.iter().enumerate() {
            let mut st = lock(&p.state);
            let active = st.sampler.process_multi_retiring(buses, &mut retire);
            self.load[k] = active;
            voices += active;
        }
        self.last_voices = voices;
        voices
    }

    /// Mix every voice into `out` (interleaved stereo, added to what is there, at most
    /// `max_frames` frames) and hand finished samples to `retire`. Returns the voices sounding.
    pub(crate) fn mix(
        &mut self,
        out: &mut [f32],
        mut retire: impl FnMut(Arc<PipeSample>),
    ) -> usize {
        self.share_wind();
        let frames = out.len() / 2;
        let job = &self.job;
        job.frames.store(frames, Ordering::Release);
        job.done.store(0, Ordering::Release);
        for p in &job.parts {
            p.claimed.store(false, Ordering::Release);
        }
        if self.last_voices >= PARALLEL_FROM {
            for w in &self.workers {
                w.thread().unpark();
            }
        }
        job.work();
        let n = job.parts.len();
        while job.done.load(Ordering::Acquire) < n {
            std::hint::spin_loop();
        }
        let mut voices = 0;
        for (k, p) in job.parts.iter().enumerate() {
            let mut st = lock(&p.state);
            for (o, b) in out.iter_mut().zip(&st.buf[..frames * 2]) {
                *o += *b;
            }
            for s in st.retired.drain(..) {
                retire(s);
            }
            self.load[k] = st.active;
            voices += st.active;
        }
        self.last_voices = voices;
        voices
    }
}

impl Drop for VoicePool {
    fn drop(&mut self) {
        self.job.shutdown.store(true, Ordering::Release);
        for w in &self.workers {
            w.thread().unpark();
        }
        for w in self.workers.drain(..) {
            let _ = w.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use organcraft_dsp::sampler::SampleBuf;

    fn sine(hz: f32, frames: usize, pc: u8) -> Arc<PipeSample> {
        let pcm: Vec<i16> = (0..frames)
            .flat_map(|i| {
                let v = ((std::f32::consts::TAU * hz * i as f32 / 48_000.0).sin() * 8_000.0) as i16;
                [v, v]
            })
            .collect();
        Arc::new(PipeSample {
            sustain: SampleBuf::from_interleaved(pcm.into()),
            alt_sustains: Vec::new().into_boxed_slice(),
            loops: vec![(10, frames - 10)].into_boxed_slice(),
            releases: Vec::new().into_boxed_slice(),
            gain: 1.0,
            step: 1.0 + f64::from(pc) * 0.01,
            pitch_class: pc,
            group: 0,
            stop_idx: 0,
        })
    }

    /// The same notes through one part and through four (workers woken from 128 voices on):
    /// the same sound, up to the rounding of adding the parts in another order; and every
    /// voice that ends reaches the retire callback exactly once.
    #[test]
    fn four_parts_sound_like_one() {
        let render = |parts: usize| {
            let mut pool = VoicePool::with_parts(parts, 512, 48_000.0, 256);
            for k in 0..300u64 {
                let _ = pool.note_on(k, sine(80.0 + k as f32, 2_000, (k % 12) as u8));
            }
            pool.set_group_gain(0, 0.8);
            let (mut out, mut retired, mut voices) = (Vec::new(), 0, Vec::new());
            for b in 0..120 {
                if b == 20 {
                    for k in 0..150u64 {
                        pool.note_off(k);
                    }
                }
                let mut block = vec![0.0f32; 256];
                voices.push(pool.mix(&mut block, |_| retired += 1));
                out.extend_from_slice(&block);
            }
            (out, retired, voices)
        };
        let (one, r1, v1) = render(1);
        let (four, r4, v4) = render(4);
        assert_eq!(v1, v4, "voice counts differ");
        assert_eq!(v1[0], 300);
        assert_eq!(r1, r4);
        assert_eq!(r1, 150, "released voices did not all retire");
        let peak = one.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        assert!(peak > 0.1, "silent");
        for (k, (a, b)) in one.iter().zip(&four).enumerate() {
            assert!((a - b).abs() <= peak * 1e-5, "sample {k}: {a} vs {b}");
        }
    }

    /// All pipes of a windchest draw from one wind supply, whichever part plays them: the chord
    /// sags as much on a computer with many cores as on one with few.
    #[test]
    fn the_wind_sags_the_same_with_one_part_and_with_four() {
        let render = |parts: usize, multi: bool| {
            let mut pool = VoicePool::with_parts(parts, 512, 48_000.0, 256);
            pool.set_wind_depth(1.0);
            for k in 0..14u64 {
                let _ = pool.note_on(k, sine(80.0 + k as f32, 2_000, (k % 12) as u8));
            }
            let mut out = Vec::new();
            for _ in 0..150 {
                let mut block = vec![0.0f32; 256];
                if multi {
                    pool.mix_multi(&mut [&mut block], |_| {});
                } else {
                    pool.mix(&mut block, |_| {});
                }
                out.extend_from_slice(&block);
            }
            out
        };
        let one = render(1, false);
        let peak = one.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        for other in [render(4, false), render(4, true)] {
            for (k, (a, b)) in one.iter().zip(&other).enumerate() {
                assert!((a - b).abs() <= peak * 1e-4, "sample {k}: {a} vs {b}");
            }
        }
    }

    #[test]
    fn notes_go_to_the_emptiest_part_and_workers_stop_on_drop() {
        let mut pool = VoicePool::with_parts(3, 30, 48_000.0, 64);
        assert_eq!(pool.parts(), 3);
        for k in 0..9u64 {
            let _ = pool.note_on(k, sine(100.0, 500, 0));
        }
        let mut block = vec![0.0f32; 128];
        assert_eq!(pool.mix(&mut block, |_| {}), 9);
        assert_eq!(pool.load[..3], [3, 3, 3]);
        drop(pool); // joins the two workers; a hang here fails the test by timeout
    }
}
