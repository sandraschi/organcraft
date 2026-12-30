//! Sampled pipe voices: attack, multi-loop sustain while the key is down, then a crossfade into
//! the recorded release chosen by key hold duration.
//!
//! `Sampler::process_retiring`, `Sampler::process`, `note_on` and `note_off` do not allocate,
//! lock or call the system. Callers that want zero deallocations on the audio thread pass a
//! callback to `process_retiring` and capture the `Option<Arc<PipeSample>>` returned by
//! `note_on`, forwarding retired samples back to a non-real-time thread to drop.

use std::f32::consts::TAU;
use std::sync::Arc;

const INV_I16: f32 = 1.0 / 32_768.0;

/// Transparent soft-knee limiter: linear below -1 dBFS (0.891) and smoothly asymptotic to +/-1.0.
#[inline]
pub fn soft_limit(x: f32) -> f32 {
    const KNEE: f32 = 0.891_250_9; // 10^(-1/20)
    const HEADROOM: f32 = 1.0 - KNEE;
    let a = x.abs();
    if a <= KNEE {
        x
    } else {
        let over = (a - KNEE) / HEADROOM;
        x.signum() * (KNEE + HEADROOM * over.tanh())
    }
}

/// Interleaved stereo 16-bit PCM buffer shared between pipes that borrow the same recording.
#[derive(Debug, Clone)]
pub struct SampleBuf {
    /// Interleaved stereo samples `(L0, R0, L1, R1, ...)`.
    pub pcm: Arc<[i16]>,
    /// Number of stereo frames (`pcm.len() / 2`).
    pub frames: usize,
}

impl SampleBuf {
    /// Build a `SampleBuf` from interleaved stereo `i16` samples.
    pub fn from_interleaved(pcm: Arc<[i16]>) -> Self {
        let frames = pcm.len() / 2;
        Self { pcm, frames }
    }

    /// 4-point Catmull-Rom cubic Hermite interpolation at fractional frame `pos`.
    #[inline]
    pub fn frame(&self, pos: f64) -> (f32, f32) {
        if self.frames == 0 || self.pcm.len() < 2 {
            return (0.0, 0.0);
        }
        let last = self.frames - 1;
        let i = (pos.max(0.0) as usize).min(last);
        if i >= last {
            let a = last * 2;
            return (
                f32::from(self.pcm[a]) * INV_I16,
                f32::from(self.pcm[a + 1]) * INV_I16,
            );
        }
        let t = (pos - i as f64).clamp(0.0, 1.0) as f32;
        // Inside the buffer the four neighbours are 8 consecutive samples: one bounds check
        // instead of eight, and no clamping. Same arithmetic as below, so the same result.
        if i >= 1 && i + 2 <= last {
            let b = (i - 1) * 2;
            if let Some(w) = self.pcm.get(b..b + 8) {
                let l = catmull_rom(
                    f32::from(w[0]) * INV_I16,
                    f32::from(w[2]) * INV_I16,
                    f32::from(w[4]) * INV_I16,
                    f32::from(w[6]) * INV_I16,
                    t,
                );
                let r = catmull_rom(
                    f32::from(w[1]) * INV_I16,
                    f32::from(w[3]) * INV_I16,
                    f32::from(w[5]) * INV_I16,
                    f32::from(w[7]) * INV_I16,
                    t,
                );
                return (l, r);
            }
        }
        let i0 = i.saturating_sub(1) * 2;
        let i1 = i * 2;
        let i2 = (i + 1).min(last) * 2;
        let i3 = (i + 2).min(last) * 2;
        let l = catmull_rom(
            f32::from(self.pcm[i0]) * INV_I16,
            f32::from(self.pcm[i1]) * INV_I16,
            f32::from(self.pcm[i2]) * INV_I16,
            f32::from(self.pcm[i3]) * INV_I16,
            t,
        );
        let r = catmull_rom(
            f32::from(self.pcm[i0 + 1]) * INV_I16,
            f32::from(self.pcm[i1 + 1]) * INV_I16,
            f32::from(self.pcm[i2 + 1]) * INV_I16,
            f32::from(self.pcm[i3 + 1]) * INV_I16,
            t,
        );
        (l, r)
    }
}

/// One block of a held voice whose release is not playing and whose swell box is open: the
/// general loop in `process_retiring` with the branches that cannot be taken removed and the
/// buffer chosen once. Every sample is computed by the same operations in the same order, so
/// the output is identical (`held_block_matches_general_loop` checks it).
/// The fields of a [`Voice`] the held-voice loop changes, borrowed apart from its sample.
struct Held<'a> {
    held_frames: &'a mut u64,
    sus_pos: &'a mut f64,
    sus_gain: &'a mut f32,
    loop_idx: &'a mut usize,
    lp_l: &'a mut f32,
    lp_r: &'a mut f32,
    attack_idx: Option<usize>,
}

#[inline]
fn held_block(
    v: Held<'_>,
    s: &PipeSample,
    (step, g0, slope, looped): (f64, f32, f32, bool),
    out: &mut [f32],
) {
    let sus_buf = v
        .attack_idx
        .and_then(|idx| s.alt_sustains.get(idx))
        .unwrap_or(&s.sustain);
    let g = *v.sus_gain;
    let (mut last_l, mut last_r) = (*v.lp_l, *v.lp_r);
    let (mut pos, mut loop_idx, mut held) = (*v.sus_pos, *v.loop_idx, *v.held_frames);
    let mut gain_now = g;
    for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
        held += 1;
        let (mut l, mut r) = (0.0f32, 0.0f32);
        let (a, b) = sus_buf.frame(pos);
        l += a * g;
        r += b * g;
        pos += step;
        if looped {
            let (_ls, le) = s.loops[loop_idx.min(s.loops.len() - 1)];
            let eff_le = le.min(sus_buf.frames);
            if pos >= eff_le as f64 {
                let over = pos - eff_le as f64;
                if s.loops.len() > 1 {
                    loop_idx = (loop_idx + 1) % s.loops.len();
                }
                let (ns, ne) = s.loops[loop_idx];
                let nlen = (ne.min(sus_buf.frames).saturating_sub(ns)).max(1) as f64;
                pos = ns as f64 + over.rem_euclid(nlen);
            }
        } else if pos >= sus_buf.frames as f64 {
            gain_now = 0.0;
        }
        (last_l, last_r) = (l, r);
        let level = s.gain * (g0 + slope * i as f32);
        frame[0] += l * level;
        frame[1] += r * level;
        if gain_now <= 0.0 {
            break;
        }
    }
    (*v.sus_pos, *v.loop_idx, *v.held_frames, *v.sus_gain) = (pos, loop_idx, held, gain_now);
    *v.lp_l = last_l;
    *v.lp_r = last_r;
}

#[inline]
fn catmull_rom(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let a = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
    let b = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let c = -0.5 * y0 + 0.5 * y2;
    ((a * t + b) * t + c) * t + y1
}

/// One release tail for a pipe, selected by key hold duration on note-off.
#[derive(Debug, Clone)]
pub struct ReleaseSample {
    /// Release PCM buffer (either a separate release file or the sustain buffer itself).
    pub buf: SampleBuf,
    /// First frame of the release inside `buf` (`0` for a separate file, cue frame if embedded).
    pub start_frame: usize,
    /// Maximum key hold time in milliseconds; `None` matches any hold duration (default/long).
    pub max_key_press_ms: Option<u32>,
}

/// One pipe, ready to play: sustain PCM, optional alt-attack buffers, loop ranges, release tails,
/// gain, tuning and windchest.
#[derive(Debug, Clone)]
pub struct PipeSample {
    /// Primary attack and sustain PCM buffer.
    pub sustain: SampleBuf,
    /// Optional alternative attack buffers (`PipeNNNAttack001..NNN`) rotated round-robin per note-on.
    pub alt_sustains: Box<[SampleBuf]>,
    /// Valid `(loop_start, loop_end_exclusive)` ranges inside `sustain`. Empty means one-shot.
    pub loops: Box<[(usize, usize)]>,
    /// Release tails sorted ascending by `max_key_press_ms`, with `None` (default/long) last.
    pub releases: Box<[ReleaseSample]>,
    /// Linear pipe gain.
    pub gain: f32,
    /// Base source frames advanced per output frame (rate conversion and ODF pipe pitch).
    pub step: f64,
    /// Pitch class `0..12` (C = 0 .. B = 11) used for live temperament retuning.
    pub pitch_class: u8,
    /// Windchest group (`0..GROUPS`): enclosure LPF/gain and tremulant act per group.
    pub group: u8,
    /// Stop index (`0..MAX_VOICING_STOPS`) for live per-stop voicing overrides.
    pub stop_idx: u16,
}

/// Number of windchest groups the sampler can modulate separately.
pub const GROUPS: usize = 16;

/// Maximum number of stereo output channel pairs for multi-output routing (up to 8 channels).
pub const MAX_OUTPUT_PAIRS: usize = 4;
/// Maximum number of stops with live per-stop voicing overrides (fixed-size, zero allocation).
pub const MAX_VOICING_STOPS: usize = 1024;

/// Live per-stop voicing multipliers (level, fine tuning, stereo balance pan, high-shelf brightness).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StopVoicing {
    pub gain: f32,
    pub pitch_mult: f64,
    pub pan_l: f32,
    pub pan_r: f32,
    /// Linear boost/cut applied to the high band above ~1.5 kHz (`0.0` = bypass).
    pub high_shelf_gain: f32,
}

impl Default for StopVoicing {
    fn default() -> Self {
        Self {
            gain: 1.0,
            pitch_mult: 1.0,
            pan_l: 1.0,
            pan_r: 1.0,
            high_shelf_gain: 0.0,
        }
    }
}

impl StopVoicing {
    /// Convert user-facing voicing controls (`gain_db` in `-24..=12`, `tuning_cents` in
    /// `-100..=100`, `pan` in `-1.0..=1.0` where `0.0` is center) into linear multipliers.
    pub fn from_params(gain_db: f32, tuning_cents: f32, pan: f32) -> Self {
        Self::from_params_with_eq(gain_db, tuning_cents, pan, 0.0)
    }

    /// Convert user-facing voicing controls including high-shelf `brightness_db` (`-12..=12`).
    pub fn from_params_with_eq(
        gain_db: f32,
        tuning_cents: f32,
        pan: f32,
        brightness_db: f32,
    ) -> Self {
        let g = 10f32.powf(gain_db.clamp(-24.0, 12.0) / 20.0);
        let pitch_mult = (f64::from(tuning_cents.clamp(-100.0, 100.0)) / 1200.0).exp2();
        let p = pan.clamp(-1.0, 1.0);
        let b = brightness_db.clamp(-12.0, 12.0);
        let high_shelf_gain = if b.abs() < 1e-4 {
            0.0
        } else {
            10f32.powf(b / 20.0) - 1.0
        };
        Self {
            gain: g,
            pitch_mult,
            pan_l: (1.0 - p).min(1.0),
            pan_r: (1.0 + p).min(1.0),
            high_shelf_gain,
        }
    }
}

impl PipeSample {
    fn has_loop(&self) -> bool {
        self.loops
            .first()
            .is_some_and(|&(a, b)| b > a && b <= self.sustain.frames)
    }

    fn select_release(&self, held_ms: u64) -> Option<usize> {
        if self.releases.is_empty() {
            return None;
        }
        self.releases
            .iter()
            .position(|r| {
                r.max_key_press_ms
                    .is_none_or(|limit| held_ms <= u64::from(limit))
            })
            .or_else(|| Some(self.releases.len() - 1))
    }
}

#[derive(Clone, Default)]
struct Voice {
    sample: Option<Arc<PipeSample>>,
    id: u64,
    age: u64,
    held_frames: u64,
    attack_idx: Option<usize>,
    loop_idx: usize,
    sus_pos: f64,
    sus_gain: f32,
    released: bool,
    fade_step: f32,
    rel_idx: Option<usize>,
    rel_pos: f64,
    rel_gain: f32,
    lp_l: f32,
    lp_r: f32,
    eq_lp_l: f32,
    eq_lp_r: f32,
}

/// A fixed pool of voices mixed into an interleaved stereo buffer.
pub struct Sampler {
    voices: Vec<Voice>,
    counter: u64,
    crossfade_step: f32,
    fadeout_step: f32,
    sample_rate: f32,
    eq_alpha: f32,
    encl_target: [f32; GROUPS],
    encl_now: [f32; GROUPS],
    trem_depth_target: [f32; GROUPS],
    trem_depth_now: [f32; GROUPS],
    trem_phase: [f32; GROUPS],
    trem_period_s: [f32; GROUPS],
    group_gain: [f32; GROUPS],
    group_lpf_alpha: [f32; GROUPS],
    group_pitch: [f64; GROUPS],
    /// 2nd-order damped bellows windchest pressure (`1.0` = nominal) and velocity per group.
    wind_pressure: [f32; GROUPS],
    wind_vel: [f32; GROUPS],
    /// Wind supply flexibility (`0.0` = steady modern blower / off, `1.0` = lively Baroque bellows).
    wind_depth: f32,
    /// Held pipes per group that other samplers play from the same wind supply.
    wind_elsewhere: [f32; GROUPS],
    /// Stereo output pair (`0..MAX_OUTPUT_PAIRS`) assigned to each windchest group.
    group_bus: [u8; GROUPS],
    global_pitch_mult: f64,
    pitch_class_mult: [f64; 12],
    stop_voicing: [StopVoicing; MAX_VOICING_STOPS],
    max_voices: usize,
    /// Tests only: run the general loop for every voice, to compare with the held-voice path.
    #[cfg(test)]
    general_only: bool,
}

impl Sampler {
    /// `capacity` voices are allocated here, once.
    pub fn new(capacity: usize, sample_rate: f32) -> Self {
        let cap = capacity.max(1);
        Self {
            voices: vec![Voice::default(); cap],
            counter: 0,
            crossfade_step: 1.0 / (0.030 * sample_rate).max(1.0),
            fadeout_step: 1.0 / (0.150 * sample_rate).max(1.0),
            sample_rate: sample_rate.max(1.0),
            eq_alpha: (1.0 - (-TAU * 1_500.0 / sample_rate.max(1.0)).exp()).clamp(0.01, 1.0),
            encl_target: [1.0; GROUPS],
            encl_now: [1.0; GROUPS],
            trem_depth_target: [0.0; GROUPS],
            trem_depth_now: [0.0; GROUPS],
            trem_phase: [0.0; GROUPS],
            trem_period_s: [0.175; GROUPS],
            group_gain: [1.0; GROUPS],
            group_lpf_alpha: [1.0; GROUPS],
            group_pitch: [1.0; GROUPS],
            wind_pressure: [1.0; GROUPS],
            wind_vel: [0.0; GROUPS],
            wind_depth: 0.0,
            wind_elsewhere: [0.0; GROUPS],
            group_bus: [0; GROUPS],
            global_pitch_mult: 1.0,
            pitch_class_mult: [1.0; 12],
            stop_voicing: [StopVoicing::default(); MAX_VOICING_STOPS],
            max_voices: cap,
            #[cfg(test)]
            general_only: false,
        }
    }

    /// Set live voicing override for `stop_idx` (`0..MAX_VOICING_STOPS`), zero allocation.
    pub fn set_stop_voicing(&mut self, stop_idx: usize, voicing: StopVoicing) {
        if let Some(slot) = self.stop_voicing.get_mut(stop_idx) {
            *slot = voicing;
        }
    }

    /// Reset all per-stop voicing overrides back to neutral (`1.0` gain/pitch/pan).
    pub fn reset_voicing(&mut self) {
        self.stop_voicing.fill(StopVoicing::default());
    }

    /// Cap the number of active voices before voice-stealing kicks in (`1..=capacity`).
    pub fn set_max_voices(&mut self, max_voices: usize) {
        self.max_voices = max_voices.clamp(1, self.voices.len());
    }

    /// Set the 2nd-order windchest bellows depth (`0.0` = steady / bypass, `1.0` = Baroque wind).
    pub fn set_wind_depth(&mut self, depth: f32) {
        self.wind_depth = depth.clamp(0.0, 1.0);
        if self.wind_depth <= 0.0 {
            self.wind_pressure = [1.0; GROUPS];
            self.wind_vel = [0.0; GROUPS];
        }
    }

    /// Held pipes per windchest group: what this sampler draws from the wind supply.
    pub fn wind_load(&self) -> [f32; GROUPS] {
        let mut load = [0.0f32; GROUPS];
        for v in &self.voices {
            if let Some(s) = v.sample.as_deref() {
                if !v.released {
                    load[usize::from(s.group).min(GROUPS - 1)] += 1.0;
                }
            }
        }
        load
    }

    /// Current wind supply flexibility (see [`Sampler::set_wind_depth`]).
    pub const fn wind_depth(&self) -> f32 {
        self.wind_depth
    }

    /// Held pipes per group that other samplers play from the same wind supply. Samplers that
    /// share the voices of one organ need this before each block, or each sags for itself.
    pub fn set_wind_elsewhere(&mut self, load: [f32; GROUPS]) {
        self.wind_elsewhere = load;
    }

    /// Assign a windchest group (`0..GROUPS`) to a stereo output pair (`0..MAX_OUTPUT_PAIRS`).
    pub fn set_group_bus(&mut self, group: usize, pair: u8) {
        if group < GROUPS {
            self.group_bus[group] = pair.min((MAX_OUTPUT_PAIRS - 1) as u8);
        }
    }

    /// Enclosure (swell) opening of a windchest group, `0.0` (closed) to `1.0` (open).
    /// Controls both amplitude and wooden-shutter low-pass darkening; changes are smoothed.
    pub fn set_group_gain(&mut self, group: usize, gain: f32) {
        if let Some(g) = self.encl_target.get_mut(group) {
            *g = gain.clamp(0.0, 1.0);
        }
    }

    /// Synthesised tremulant of a windchest group: modulates both level and pitch (90 deg out of
    /// phase) once per `period_s`. Fades in and out smoothly.
    pub fn set_group_tremulant(&mut self, group: usize, on: bool, period_s: f32, depth: f32) {
        if group < GROUPS {
            self.trem_depth_target[group] = if on { depth.clamp(0.0, 1.0) } else { 0.0 };
            self.trem_period_s[group] = period_s.clamp(0.02, 5.0);
        }
    }

    /// Live concert pitch (`a4_hz`), semitone transposition (`-12..=12`), and per-pitch-class
    /// temperament deviations from equal temperament in cents (`C = 0 .. B = 11`).
    pub fn set_tuning(&mut self, a4_hz: f64, transpose_semitones: i8, offsets_cents: [f64; 12]) {
        let a4 = a4_hz.clamp(350.0, 520.0);
        let tr = f64::from(transpose_semitones.clamp(-12, 12));
        self.global_pitch_mult = (a4 / 440.0) * (tr / 12.0).exp2();
        for (slot, cents) in self.pitch_class_mult.iter_mut().zip(offsets_cents) {
            *slot = (cents.clamp(-200.0, 200.0) / 1200.0).exp2();
        }
    }

    /// Number of voices currently active (sustaining or releasing).
    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.sample.is_some()).count()
    }

    /// Start a pipe. When the pool is full, the oldest released voice is stolen first, or failing
    /// that the oldest voice. Returns any displaced `Arc<PipeSample>` so an audio callback can
    /// retire it off-thread without calling `free()`.
    pub fn note_on(&mut self, id: u64, sample: Arc<PipeSample>) -> Option<Arc<PipeSample>> {
        if sample.sustain.frames < 2 || sample.sustain.pcm.len() < sample.sustain.frames * 2 {
            return Some(sample);
        }
        self.counter += 1;
        let pool = &self.voices[..self.max_voices];
        let slot = pool
            .iter()
            .position(|v| v.sample.is_none())
            .or_else(|| {
                pool.iter()
                    .enumerate()
                    .filter(|(_, v)| v.released)
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
            })
            .or_else(|| {
                pool.iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        let attack_idx = if sample.alt_sustains.is_empty() {
            None
        } else {
            let total = 1 + sample.alt_sustains.len();
            ((self.counter as usize) % total).checked_sub(1)
        };
        let displaced = self.voices[slot].sample.take();
        self.voices[slot] = Voice {
            sample: Some(sample),
            id,
            age: self.counter,
            attack_idx,
            sus_gain: 1.0,
            ..Voice::default()
        };
        displaced
    }

    /// Release every sounding voice with this id, picking the release tail that matches its key
    /// hold duration.
    pub fn note_off(&mut self, id: u64) {
        let (xf, fo) = (self.crossfade_step, self.fadeout_step);
        let sr = (self.sample_rate as u64).max(1);
        for v in self.voices.iter_mut().filter(|v| v.id == id && !v.released) {
            let Some(s) = v.sample.as_deref() else {
                continue;
            };
            v.released = true;
            let held_ms = v.held_frames.saturating_mul(1_000) / sr;
            match s.has_loop().then(|| s.select_release(held_ms)).flatten() {
                Some(ri) if s.releases[ri].start_frame + 1 < s.releases[ri].buf.frames => {
                    v.rel_idx = Some(ri);
                    v.rel_pos = s.releases[ri].start_frame as f64;
                    v.rel_gain = 0.0;
                    v.fade_step = xf;
                }
                _ => v.fade_step = fo,
            }
        }
    }

    /// Release everything (fast fade, no release samples).
    pub fn all_off(&mut self) {
        let xf = self.crossfade_step;
        for v in self.voices.iter_mut().filter(|v| v.sample.is_some()) {
            v.released = true;
            v.rel_idx = None;
            v.fade_step = xf;
        }
    }

    /// Add all voices into `out` (interleaved stereo). Returns the number of voices still sounding.
    pub fn process(&mut self, out: &mut [f32]) -> usize {
        self.process_retiring(out, |_| {})
    }

    /// Like [`Sampler::process`], but hands finished `Arc<PipeSample>`s to `on_retire` instead of
    /// dropping them in place, guaranteeing zero deallocations on the audio thread.
    pub fn process_retiring<F: FnMut(Arc<PipeSample>)>(
        &mut self,
        out: &mut [f32],
        on_retire: F,
    ) -> usize {
        let mut buses = [out];
        self.process_multi_retiring(&mut buses, on_retire)
    }

    /// Mix all voices into one or more stereo output pairs (`buses[0]` = Ch 1-2, `buses[1]` =
    /// Ch 3-4, ...) according to `group_bus`. Any group routed beyond `buses.len()` folds down to
    /// `buses[0]`. Zero allocations on the audio thread.
    pub fn process_multi_retiring<F: FnMut(Arc<PipeSample>)>(
        &mut self,
        buses: &mut [&mut [f32]],
        mut on_retire: F,
    ) -> usize {
        if buses.is_empty() {
            return 0;
        }
        let pair_count = buses.len();
        let frames = (buses[0].len() / 2).max(1) as f32;
        let block_s = frames / self.sample_rate;
        let (encl_coef, trem_coef) = (1.0 - (-block_s / 0.03).exp(), 1.0 - (-block_s / 0.25).exp());
        let wind_demand = if self.wind_depth > 0.0 {
            self.wind_load()
        } else {
            [0.0; GROUPS]
        };
        let start = self.group_gain;
        for g in 0..GROUPS {
            self.encl_now[g] += (self.encl_target[g] - self.encl_now[g]) * encl_coef;
            self.trem_depth_now[g] +=
                (self.trem_depth_target[g] - self.trem_depth_now[g]) * trem_coef;
            self.trem_phase[g] = (self.trem_phase[g] + TAU * block_s / self.trem_period_s[g]) % TAU;
            let e = self.encl_now[g];
            let mut gain =
                e * (1.0 - self.trem_depth_now[g] * (0.5 - 0.5 * self.trem_phase[g].cos()));
            let mut pitch = 1.0
                + f64::from(self.trem_depth_now[g]) * 0.012 * f64::from(self.trem_phase[g].sin());
            if self.wind_depth > 0.0 {
                // 2nd-order damped bellows + regulator spring-mass model (~1.8 Hz natural bounce).
                // The first pipes cost 1 % each at full depth; a tutti levels off at 25 % (half
                // of that at half depth) instead of every registration ending at the same limit.
                let pipes = wind_demand[g] + self.wind_elsewhere[g];
                let sag = 0.010 * pipes / (1.0 + (pipes / 25.0).powi(4)).sqrt().sqrt();
                let target = 1.0 - sag * self.wind_depth;
                let dt = block_s.min(0.02);
                let accel = 140.0 * (target - self.wind_pressure[g]) - 14.0 * self.wind_vel[g];
                self.wind_vel[g] += accel * dt;
                self.wind_pressure[g] =
                    (self.wind_pressure[g] + self.wind_vel[g] * dt).clamp(0.75, 1.08);
                let p = self.wind_pressure[g];
                gain *= p;
                pitch *= 1.0 + f64::from(p - 1.0) * 0.06;
            }
            self.group_gain[g] = gain;
            // Wooden-shutter low-pass: fully transparent when open (e >= 0.999), darkens to ~700 Hz closed.
            self.group_lpf_alpha[g] = if e >= 0.999 {
                1.0
            } else {
                let fc = 700.0 * (18_000.0f32 / 700.0).powf(e);
                (1.0 - (-TAU * fc / self.sample_rate).exp()).clamp(0.01, 1.0)
            };
            // Subtle wind-tremulant pitch shimmer, 90 degrees out of phase with amplitude dip.
            self.group_pitch[g] = pitch;
        }
        let end = self.group_gain;
        let mut active = 0;
        #[cfg(test)]
        let allow_held = !self.general_only;
        #[cfg(not(test))]
        let allow_held = true;
        for v in &mut self.voices {
            let mut finished = false;
            if let Some(s) = v.sample.as_deref() {
                let grp = usize::from(s.group).min(GROUPS - 1);
                let bus_idx = usize::from(self.group_bus[grp]);
                let out: &mut [f32] = if bus_idx < pair_count {
                    buses[bus_idx]
                } else {
                    buses[0]
                };
                let pc = usize::from(s.pitch_class) % 12;
                let sv = self
                    .stop_voicing
                    .get(usize::from(s.stop_idx))
                    .copied()
                    .unwrap_or_default();
                let step = s.step
                    * self.global_pitch_mult
                    * self.pitch_class_mult[pc]
                    * self.group_pitch[grp]
                    * sv.pitch_mult;
                let (g0, slope) = (start[grp], (end[grp] - start[grp]) / frames);
                let lpf_alpha = self.group_lpf_alpha[grp];
                let looped = s.has_loop();
                if allow_held
                    && !v.released
                    && v.rel_idx.is_none()
                    && lpf_alpha >= 1.0
                    && v.sus_gain > 0.0
                    && sv.pan_l == 1.0
                    && sv.pan_r == 1.0
                    && sv.high_shelf_gain == 0.0
                {
                    let held = Held {
                        held_frames: &mut v.held_frames,
                        sus_pos: &mut v.sus_pos,
                        sus_gain: &mut v.sus_gain,
                        loop_idx: &mut v.loop_idx,
                        lp_l: &mut v.lp_l,
                        lp_r: &mut v.lp_r,
                        attack_idx: v.attack_idx,
                    };
                    held_block(held, s, (step, g0 * sv.gain, slope * sv.gain, looped), out);
                    if v.sus_gain <= 0.0 {
                        finished = true;
                    } else {
                        active += 1;
                    }
                    if finished {
                        if let Some(retired) = v.sample.take() {
                            on_retire(retired);
                        }
                    }
                    continue;
                }
                for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                    let (mut l, mut r) = (0.0f32, 0.0f32);
                    if v.released {
                        v.sus_gain = (v.sus_gain - v.fade_step).max(0.0);
                    } else {
                        v.held_frames += 1;
                    }
                    if v.sus_gain > 0.0 {
                        let sus_buf = v
                            .attack_idx
                            .and_then(|idx| s.alt_sustains.get(idx))
                            .unwrap_or(&s.sustain);
                        let (a, b) = sus_buf.frame(v.sus_pos);
                        l += a * v.sus_gain;
                        r += b * v.sus_gain;
                        v.sus_pos += step;
                        if looped {
                            let (_ls, le) = s.loops[v.loop_idx.min(s.loops.len() - 1)];
                            let eff_le = le.min(sus_buf.frames);
                            if v.sus_pos >= eff_le as f64 {
                                let over = v.sus_pos - eff_le as f64;
                                if s.loops.len() > 1 {
                                    v.loop_idx = (v.loop_idx + 1) % s.loops.len();
                                }
                                let (ns, ne) = s.loops[v.loop_idx];
                                let nlen =
                                    (ne.min(sus_buf.frames).saturating_sub(ns)).max(1) as f64;
                                v.sus_pos = ns as f64 + over.rem_euclid(nlen);
                            }
                        } else if v.sus_pos >= sus_buf.frames as f64 {
                            v.sus_gain = 0.0;
                        }
                    }
                    if let Some(ri) = v.rel_idx {
                        let rel = &s.releases[ri];
                        let (a, b) = rel.buf.frame(v.rel_pos);
                        v.rel_gain = (v.rel_gain + v.fade_step).min(1.0);
                        l += a * v.rel_gain;
                        r += b * v.rel_gain;
                        v.rel_pos += step;
                        if v.rel_pos >= (rel.buf.frames.saturating_sub(1)) as f64 {
                            v.rel_idx = None;
                        }
                    }
                    if lpf_alpha < 1.0 {
                        v.lp_l += lpf_alpha * (l - v.lp_l);
                        v.lp_r += lpf_alpha * (r - v.lp_r);
                        l = v.lp_l;
                        r = v.lp_r;
                    } else {
                        v.lp_l = l;
                        v.lp_r = r;
                    }
                    if sv.high_shelf_gain != 0.0 {
                        v.eq_lp_l += self.eq_alpha * (l - v.eq_lp_l);
                        v.eq_lp_r += self.eq_alpha * (r - v.eq_lp_r);
                        l += (l - v.eq_lp_l) * sv.high_shelf_gain;
                        r += (r - v.eq_lp_r) * sv.high_shelf_gain;
                    } else {
                        v.eq_lp_l = l;
                        v.eq_lp_r = r;
                    }
                    let level = s.gain * sv.gain * (g0 + slope * i as f32);
                    frame[0] += l * level * sv.pan_l;
                    frame[1] += r * level * sv.pan_r;
                    if v.sus_gain <= 0.0 && v.rel_idx.is_none() {
                        break;
                    }
                }
                if v.sus_gain <= 0.0 && v.rel_idx.is_none() {
                    finished = true;
                } else {
                    active += 1;
                }
            }
            if finished {
                if let Some(retired) = v.sample.take() {
                    on_retire(retired);
                }
            }
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn to_i16(v: f32) -> i16 {
        (v.clamp(-1.0, 1.0) * 32_767.0).round() as i16
    }

    /// 1000 frames at 0.5, then (from frame 1000) a release at 0.25 fading to the end.
    fn pipe(with_loop: bool, with_release: bool) -> Arc<PipeSample> {
        let frames = 2_000;
        let mut pcm = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = if i < 1_000 {
                0.5
            } else {
                0.25 * (1.0 - (i - 1_000) as f32 / 1_000.0)
            };
            let s = to_i16(v);
            pcm.extend_from_slice(&[s, s]);
        }
        let sustain = SampleBuf::from_interleaved(pcm.into());
        let releases = if with_release {
            vec![ReleaseSample {
                buf: sustain.clone(),
                start_frame: 1_000,
                max_key_press_ms: None,
            }]
        } else {
            Vec::new()
        };
        Arc::new(PipeSample {
            sustain,
            alt_sustains: Vec::new().into_boxed_slice(),
            loops: if with_loop {
                vec![(100, 900)].into_boxed_slice()
            } else {
                Vec::new().into_boxed_slice()
            },
            releases: releases.into_boxed_slice(),
            gain: 1.0,
            step: 1.0,
            pitch_class: 0,
            group: 0,
            stop_idx: 0,
        })
    }

    fn sine_pipe(hz: f32, sr: f32, frames: usize, group: u8, pitch_class: u8) -> Arc<PipeSample> {
        let mut pcm = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = (TAU * hz * i as f32 / sr).sin() * 0.5;
            let s = to_i16(v);
            pcm.extend_from_slice(&[s, s]);
        }
        Arc::new(PipeSample {
            sustain: SampleBuf::from_interleaved(pcm.into()),
            alt_sustains: Vec::new().into_boxed_slice(),
            loops: vec![(0, frames)].into_boxed_slice(),
            releases: Vec::new().into_boxed_slice(),
            gain: 1.0,
            step: 1.0,
            pitch_class,
            group,
            stop_idx: 0,
        })
    }

    /// The interpolation before 2026-12-24, kept to check the one-bounds-check path against.
    fn frame_reference(b: &SampleBuf, pos: f64) -> (f32, f32) {
        let last = b.frames - 1;
        let i = (pos.max(0.0) as usize).min(last);
        if i >= last {
            let a = last * 2;
            return (
                f32::from(b.pcm[a]) * INV_I16,
                f32::from(b.pcm[a + 1]) * INV_I16,
            );
        }
        let t = (pos - i as f64).clamp(0.0, 1.0) as f32;
        let i0 = i.saturating_sub(1) * 2;
        let i1 = i * 2;
        let i2 = (i + 1).min(last) * 2;
        let i3 = (i + 2).min(last) * 2;
        let px = |k: usize| f32::from(b.pcm[k]) * INV_I16;
        (
            catmull_rom(px(i0), px(i1), px(i2), px(i3), t),
            catmull_rom(px(i0 + 1), px(i1 + 1), px(i2 + 1), px(i3 + 1), t),
        )
    }

    #[test]
    fn interpolation_matches_the_reference_everywhere_in_the_buffer() {
        let p = sine_pipe(431.0, 48_000.0, 777, 0, 0);
        let b = &p.sustain;
        let mut pos = -0.5f64;
        while pos < 780.0 {
            assert_eq!(b.frame(pos), frame_reference(b, pos), "at {pos}");
            pos += 0.173;
        }
    }

    /// Held voices (looped, one-shot, an alternative attack), one released half-way, a swell
    /// box moving: the held-voice path and the general loop give the same samples.
    #[test]
    fn held_block_matches_general_loop() {
        let render = |general_only: bool| {
            let mut s = Sampler::new(16, 48_000.0);
            s.general_only = general_only;
            let mut detuned = (*sine_pipe(220.0, 48_000.0, 4_800, 1, 3)).clone();
            detuned.step = 1.371;
            detuned.gain = 0.7;
            let mut alt = (*sine_pipe(330.0, 48_000.0, 4_800, 0, 5)).clone();
            alt.alt_sustains =
                vec![sine_pipe(331.0, 48_000.0, 3_000, 0, 5).sustain.clone()].into_boxed_slice();
            s.note_on(1, Arc::new(detuned));
            s.note_on(2, pipe(false, true));
            s.note_on(3, pipe(true, true));
            s.note_on(4, Arc::new(alt.clone()));
            s.note_on(5, Arc::new(alt));
            s.set_tuning(
                442.0,
                0,
                [3.0, -2.0, 0.0, 5.0, 0.0, -4.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0],
            );
            let mut out = Vec::new();
            let mut block = vec![0.0f32; 128];
            for n in 0..120 {
                if n == 30 {
                    s.note_off(3);
                }
                if n == 50 {
                    s.set_group_gain(1, 0.4);
                }
                if n == 80 {
                    s.set_group_gain(1, 1.0);
                }
                block.iter_mut().for_each(|x| *x = 0.0);
                s.process(&mut block);
                out.extend_from_slice(&block);
            }
            out
        };
        let (fast, general) = (render(false), render(true));
        assert!(fast.iter().any(|x| x.abs() > 0.01), "silent");
        for (k, (a, b)) in fast.iter().zip(&general).enumerate() {
            assert_eq!(a, b, "sample {k}");
        }
    }

    /// Manual benchmark (`cargo test --release -p organcraft-dsp tutti_bench -- --ignored
    /// --nocapture`): 936 looped voices with their own 3 s buffers (about 1 GB of PCM, so the
    /// memory traffic of a real tutti), 5 s in 64-frame blocks, the held path against the
    /// general loop, alternating so that other load on the machine hits both alike.
    #[test]
    #[ignore = "manual benchmark"]
    fn tutti_bench() {
        let sr = 48_000.0;
        let pipes: Vec<_> = (0..936)
            .map(|k| {
                let mut p = (*sine_pipe(60.0 + k as f32, sr, 144_000, 0, (k % 12) as u8)).clone();
                p.step = 1.0 + (k % 7) as f64 * 0.013;
                p.loops = vec![(1_000, 143_000)].into_boxed_slice();
                Arc::new(p)
            })
            .collect();
        let mut best = [f64::MAX; 2];
        for round in 0..6 {
            let general_only = round % 2 == 1;
            let mut s = Sampler::new(1_024, sr);
            s.general_only = general_only;
            for (k, p) in pipes.iter().enumerate() {
                s.note_on(k as u64, p.clone());
            }
            let mut block = vec![0.0f32; 128];
            let t0 = std::time::Instant::now();
            for _ in 0..(5 * 48_000 / 64) {
                block.iter_mut().for_each(|x| *x = 0.0);
                s.process(&mut block);
            }
            let took = t0.elapsed().as_secs_f64();
            let k = usize::from(general_only);
            best[k] = best[k].min(took);
            eprintln!(
                "round {round} general_only={general_only}: 5 s of 936 voices in {took:.2} s"
            );
        }
        eprintln!(
            "best: held path {:.2} s, general loop {:.2} s",
            best[0], best[1]
        );
    }

    fn run(s: &mut Sampler, frames: usize) -> (f32, usize) {
        let mut buf = vec![0.0f32; frames * 2];
        let active = s.process(&mut buf);
        (buf.iter().fold(0.0f32, |m, v| m.max(v.abs())), active)
    }

    #[test]
    fn enclosure_and_tremulant_act_only_on_their_windchest_group() {
        let mut s = Sampler::new(8, 48_000.0);
        let mut enclosed = (*pipe(true, true)).clone();
        enclosed.group = 2;
        s.note_on(1, Arc::new(enclosed));
        s.set_group_gain(2, 0.2);
        for _ in 0..40 {
            run(&mut s, 480);
        }
        let (closed, _) = run(&mut s, 480);
        assert!(
            (closed - 0.1).abs() < 0.005,
            "closed swell should give 0.5 * 0.2, got {closed}"
        );
        s.note_on(2, pipe(true, true));
        let (with_open_group, _) = run(&mut s, 480);
        assert!(
            (with_open_group - 0.6).abs() < 0.01,
            "group 0 is not enclosed, got {with_open_group}"
        );
        s.note_off(2);
        s.set_group_gain(2, 1.0);
        s.set_group_tremulant(2, true, 0.175, 0.2);
        for _ in 0..400 {
            run(&mut s, 480);
        }
        let levels: Vec<f32> = (0..40).map(|_| run(&mut s, 480).0).collect();
        let (lo, hi) = (
            levels.iter().copied().fold(1.0f32, f32::min),
            levels.iter().copied().fold(0.0f32, f32::max),
        );
        assert!(
            (hi - 0.5).abs() < 0.01 && (lo - 0.4).abs() < 0.03,
            "tremulant should swing 0.4 to 0.5, got {lo} to {hi}"
        );
    }

    #[test]
    fn closed_swell_darkens_high_frequencies_more_than_bass() {
        let sr = 48_000.0;
        let mut low_s = Sampler::new(4, sr);
        let mut high_s = Sampler::new(4, sr);
        low_s.note_on(1, sine_pipe(200.0, sr, 48_000, 1, 0));
        high_s.note_on(1, sine_pipe(8_000.0, sr, 48_000, 1, 0));
        low_s.set_group_gain(1, 0.2);
        high_s.set_group_gain(1, 0.2);
        for _ in 0..40 {
            run(&mut low_s, 480);
            run(&mut high_s, 480);
        }
        let (low_peak, _) = run(&mut low_s, 2_400);
        let (high_peak, _) = run(&mut high_s, 2_400);
        assert!(
            low_peak > high_peak * 2.5,
            "closed swell should attenuate 8 kHz much more than 200 Hz: low={low_peak}, high={high_peak}"
        );
    }

    #[test]
    fn multi_release_selects_short_vs_long_by_hold_duration() {
        let sr = 48_000.0;
        let short_buf = SampleBuf::from_interleaved(vec![to_i16(0.2); 2_000 * 2].into());
        let long_buf = SampleBuf::from_interleaved(vec![to_i16(0.8); 2_000 * 2].into());
        let sustain = SampleBuf::from_interleaved(vec![to_i16(0.5); 2_000 * 2].into());
        let sample = Arc::new(PipeSample {
            sustain,
            alt_sustains: Vec::new().into_boxed_slice(),
            loops: vec![(100, 900)].into_boxed_slice(),
            releases: vec![
                ReleaseSample {
                    buf: short_buf,
                    start_frame: 0,
                    max_key_press_ms: Some(100),
                },
                ReleaseSample {
                    buf: long_buf,
                    start_frame: 0,
                    max_key_press_ms: None,
                },
            ]
            .into_boxed_slice(),
            gain: 1.0,
            step: 1.0,
            pitch_class: 0,
            group: 0,
            stop_idx: 0,
        });

        let mut s = Sampler::new(4, sr);
        // Short press (~20 ms): should pick the 0.2 release.
        s.note_on(1, sample.clone());
        run(&mut s, 960);
        s.note_off(1);
        run(&mut s, 1_500);
        let (short_peak, _) = run(&mut s, 200);
        assert!(
            (short_peak - 0.2).abs() < 0.02,
            "short press should use short release (~0.2), got {short_peak}"
        );

        // Long press (~200 ms): should pick the 0.8 release.
        let mut s2 = Sampler::new(4, sr);
        s2.note_on(1, sample);
        run(&mut s2, 9_600);
        s2.note_off(1);
        run(&mut s2, 1_500);
        let (long_peak, _) = run(&mut s2, 200);
        assert!(
            (long_peak - 0.8).abs() < 0.02,
            "long press should use long release (~0.8), got {long_peak}"
        );
    }

    #[test]
    fn tuning_and_temperament_shift_playback_speed() {
        let mut s = Sampler::new(4, 48_000.0);
        let mut offsets = [0.0; 12];
        offsets[4] = -14.0; // pure major third E
        s.set_tuning(440.0, 12, offsets); // +1 octave -> 2x speed
        let mut one_shot = (*pipe(false, false)).clone();
        one_shot.pitch_class = 0; // C (0 cents offset)
        s.note_on(1, Arc::new(one_shot));
        // 2000 frames at 2x speed finishes in ~1000 frames.
        assert_eq!(run(&mut s, 1_010).1, 0);
    }

    #[test]
    fn retiring_callback_receives_finished_and_stolen_samples() {
        let mut s = Sampler::new(2, 48_000.0);
        assert!(s.note_on(1, pipe(false, false)).is_none());
        assert!(s.note_on(2, pipe(false, false)).is_none());
        // Pool full -> third note steals and returns displaced Arc.
        assert!(s.note_on(3, pipe(false, false)).is_some());
        let mut retired = 0usize;
        let mut buf = vec![0.0f32; 2_100 * 2];
        s.process_retiring(&mut buf, |_| retired += 1);
        assert_eq!(retired, 2);
    }

    #[test]
    fn soft_limit_is_transparent_below_knee_and_bounded_above() {
        assert_eq!(soft_limit(0.5), 0.5);
        assert_eq!(soft_limit(-0.8), -0.8);
        assert!(soft_limit(5.0) <= 1.0 && soft_limit(5.0) > 0.95);
        assert!(soft_limit(-5.0) >= -1.0 && soft_limit(-5.0) < -0.95);
        // Just above knee is strictly compressed, not clipped flat.
        let mid = soft_limit(0.95);
        assert!(mid > 0.891 && mid < 0.95);
    }

    #[test]
    fn a_held_key_sounds_for_longer_than_the_recording() {
        let mut s = Sampler::new(8, 48_000.0);
        s.note_on(1, pipe(true, true));
        let (peak, active) = run(&mut s, 20_000);
        assert_eq!(active, 1);
        assert!((peak - 0.5).abs() < 0.001);
        let (peak_later, _) = run(&mut s, 100);
        assert!(
            (peak_later - 0.5).abs() < 0.001,
            "the loop never reaches the release part"
        );
    }

    #[test]
    fn key_up_crossfades_into_the_recorded_release_and_then_frees_the_voice() {
        let mut s = Sampler::new(8, 48_000.0);
        s.note_on(1, pipe(true, true));
        run(&mut s, 5_000);
        s.note_off(1);
        let (peak, active) = run(&mut s, 200);
        assert_eq!(active, 1);
        assert!(
            peak > 0.2 && peak <= 0.5 + 0.002,
            "no dropout and no overshoot at key-up, peak {peak}"
        );
        let (_, active) = run(&mut s, 3_000);
        assert_eq!(active, 0);
        assert_eq!(s.active_voices(), 0);
    }

    #[test]
    fn a_pipe_without_a_release_fades_out() {
        let mut s = Sampler::new(8, 48_000.0);
        s.note_on(1, pipe(true, false));
        run(&mut s, 2_000);
        s.note_off(1);
        let (_, active) = run(&mut s, 3_600);
        assert_eq!(active, 1, "150 ms fade is 7200 frames at 48 kHz");
        let (_, active) = run(&mut s, 4_000);
        assert_eq!(active, 0);
    }

    #[test]
    fn one_shot_ends_by_itself_and_tuning_changes_its_length() {
        let mut s = Sampler::new(8, 48_000.0);
        s.note_on(1, pipe(false, false));
        assert_eq!(run(&mut s, 1_990).1, 1);
        assert_eq!(run(&mut s, 20).1, 0);
        let mut fast = (*pipe(false, false)).clone();
        fast.step = 2.0;
        s.note_on(2, Arc::new(fast));
        assert_eq!(run(&mut s, 1_010).1, 0);
    }

    #[test]
    fn a_full_pool_steals_instead_of_growing() {
        let mut s = Sampler::new(4, 48_000.0);
        for id in 0..6 {
            s.note_on(id, pipe(true, true));
        }
        assert_eq!(s.active_voices(), 4);
        s.all_off();
        assert_eq!(run(&mut s, 2_000).1, 0);
    }

    #[test]
    fn stop_voicing_brightness_shelf_boosts_and_cuts_high_frequencies() {
        // 6 kHz stereo sine well above the 1.5 kHz shelf crossover.
        let sr = 48_000.0f32;
        let frames = 2_048usize;
        let mut pcm = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = to_i16(0.25 * (TAU * 6_000.0 * i as f32 / sr).sin());
            pcm.push(v);
            pcm.push(v);
        }
        let sample = Arc::new(PipeSample {
            sustain: SampleBuf {
                pcm: Arc::from(pcm),
                frames,
            },
            alt_sustains: Box::new([]),
            loops: Box::new([(0, frames)]),
            releases: Box::new([]),
            gain: 1.0,
            group: 0,
            stop_idx: 0,
            pitch_class: 0,
            step: 1.0,
        });
        let measure = |brightness_db: f32| -> f32 {
            let mut s = Sampler::new(4, sr);
            s.set_stop_voicing(
                0,
                StopVoicing::from_params_with_eq(0.0, 0.0, 0.0, brightness_db),
            );
            s.note_on(1, sample.clone());
            let mut buf = vec![0.0f32; 1024 * 2];
            s.process(&mut buf);
            // Measure RMS over the second half once the 1-pole filter settles.
            let tail = &buf[1024..];
            (tail.iter().map(|x| x * x).sum::<f32>() / tail.len() as f32).sqrt()
        };
        let rms_flat = measure(0.0);
        let rms_bright = measure(6.0);
        let rms_dark = measure(-6.0);
        assert!(
            rms_bright > rms_flat * 1.4,
            "expected +6 dB brightness to boost 6 kHz: bright={rms_bright}, flat={rms_flat}"
        );
        assert!(
            rms_dark < rms_flat * 0.7,
            "expected -6 dB brightness to attenuate 6 kHz: dark={rms_dark}, flat={rms_flat}"
        );
    }

    #[test]
    fn windchest_pressure_sags_under_load_and_multi_bus_routes_groups() {
        let mut s = Sampler::new(32, 48_000.0);
        s.set_wind_depth(1.0);
        s.set_group_bus(0, 0);
        s.set_group_bus(1, 1);

        let p0 = pipe(true, false);
        let mut p1_val = (*pipe(true, false)).clone();
        p1_val.group = 1;
        let p1 = Arc::new(p1_val);

        // Load group 0 with 12 pipes (heavy chord) and group 1 with 1 pipe.
        for id in 0..12u64 {
            s.note_on(id, p0.clone());
        }
        s.note_on(100, p1);

        let mut bus0 = vec![0.0f32; 512 * 2];
        let mut bus1 = vec![0.0f32; 512 * 2];
        for _ in 0..15 {
            bus0.fill(0.0);
            bus1.fill(0.0);
            let mut buses: [&mut [f32]; 2] = [&mut bus0, &mut bus1];
            s.process_multi_retiring(&mut buses, |_| {});
        }
        let peak0 = bus0.iter().map(|x| x.abs()).fold(0.0f32, f32::max);
        let peak1 = bus1.iter().map(|x| x.abs()).fold(0.0f32, f32::max);
        assert!(peak0 > 0.1, "expected group 0 audio on bus 0, got {peak0}");
        assert!(peak1 > 0.05, "expected group 1 audio on bus 1, got {peak1}");
        assert!(
            s.wind_pressure[0] < 0.92,
            "expected group 0 wind pressure sag under 12 pipes, got {}",
            s.wind_pressure[0]
        );
        assert!(
            s.wind_pressure[0] < s.wind_pressure[1],
            "heavy group 0 should sag more than light group 1"
        );
    }
}
