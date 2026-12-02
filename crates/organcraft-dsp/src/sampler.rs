//! Sampled pipe voices: attack and loop while the key is down, then a crossfade into the
//! release that the sample set recorded after its cue marker.
//!
//! `Sampler::process`, `note_on` and `note_off` do not allocate, lock or call the system.

use std::sync::Arc;

/// One pipe, ready to play: interleaved stereo frames plus its loop and release positions.
#[derive(Debug, Clone)]
pub struct PipeSample {
    /// Interleaved stereo (left, right). Shared between pipes that borrow the same recording.
    pub data: Arc<[f32]>,
    pub frames: usize,
    pub loop_start: usize,
    /// One past the last loop frame. Zero means the sample has no loop (one-shot).
    pub loop_end: usize,
    /// First frame of the recorded release, if the set has one.
    pub release_start: Option<usize>,
    pub gain: f32,
    /// Source frames advanced per output frame (rate conversion and tuning).
    pub step: f64,
    /// Windchest group (0 to `GROUPS - 1`): enclosure gain and tremulant are applied per group.
    pub group: u8,
}

/// Number of windchest groups the sampler can modulate separately.
pub const GROUPS: usize = 16;

impl PipeSample {
    fn has_loop(&self) -> bool {
        self.loop_end > self.loop_start && self.loop_end <= self.frames
    }

    fn frame(&self, pos: f64) -> (f32, f32) {
        let i = pos as usize;
        if i + 1 >= self.frames {
            let j = self.frames.saturating_sub(1) * 2;
            return (self.data[j], self.data[j + 1]);
        }
        let t = (pos - i as f64) as f32;
        let a = i * 2;
        (
            self.data[a] + (self.data[a + 2] - self.data[a]) * t,
            self.data[a + 1] + (self.data[a + 3] - self.data[a + 1]) * t,
        )
    }
}

#[derive(Clone, Default)]
struct Voice {
    sample: Option<Arc<PipeSample>>,
    id: u64,
    age: u64,
    sus_pos: f64,
    sus_gain: f32,
    released: bool,
    fade_step: f32,
    rel_active: bool,
    rel_pos: f64,
    rel_gain: f32,
}

/// A fixed pool of voices mixed into an interleaved stereo buffer.
pub struct Sampler {
    voices: Vec<Voice>,
    counter: u64,
    crossfade_step: f32,
    fadeout_step: f32,
    sample_rate: f32,
    encl_target: [f32; GROUPS],
    encl_now: [f32; GROUPS],
    trem_depth_target: [f32; GROUPS],
    trem_depth_now: [f32; GROUPS],
    trem_phase: [f32; GROUPS],
    trem_period_s: [f32; GROUPS],
    group_gain: [f32; GROUPS],
}

impl Sampler {
    /// `capacity` voices are allocated here, once.
    pub fn new(capacity: usize, sample_rate: f32) -> Self {
        Self {
            voices: vec![Voice::default(); capacity.max(1)],
            counter: 0,
            crossfade_step: 1.0 / (0.030 * sample_rate).max(1.0),
            fadeout_step: 1.0 / (0.150 * sample_rate).max(1.0),
            sample_rate: sample_rate.max(1.0),
            encl_target: [1.0; GROUPS],
            encl_now: [1.0; GROUPS],
            trem_depth_target: [0.0; GROUPS],
            trem_depth_now: [0.0; GROUPS],
            trem_phase: [0.0; GROUPS],
            trem_period_s: [0.175; GROUPS],
            group_gain: [1.0; GROUPS],
        }
    }

    /// Enclosure (swell) gain of a windchest group, 0.0 to 1.0. Changes are smoothed.
    pub fn set_group_gain(&mut self, group: usize, gain: f32) {
        if let Some(g) = self.encl_target.get_mut(group) {
            *g = gain.clamp(0.0, 1.0);
        }
    }

    /// Synthesised tremulant of a windchest group: the level dips by `depth` (0.0 to 1.0) once
    /// per `period_s`. Amplitude only; it fades in and out over a few tenths of a second.
    pub fn set_group_tremulant(&mut self, group: usize, on: bool, period_s: f32, depth: f32) {
        if group < GROUPS {
            self.trem_depth_target[group] = if on { depth.clamp(0.0, 1.0) } else { 0.0 };
            self.trem_period_s[group] = period_s.clamp(0.02, 5.0);
        }
    }

    pub fn active_voices(&self) -> usize {
        self.voices.iter().filter(|v| v.sample.is_some()).count()
    }

    /// Start a pipe. When the pool is full the oldest released voice is replaced, or failing
    /// that the oldest voice.
    pub fn note_on(&mut self, id: u64, sample: Arc<PipeSample>) {
        if sample.frames < 2 || sample.data.len() < sample.frames * 2 {
            return;
        }
        self.counter += 1;
        let slot = self
            .voices
            .iter()
            .position(|v| v.sample.is_none())
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .filter(|(_, v)| v.released)
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
            })
            .or_else(|| {
                self.voices
                    .iter()
                    .enumerate()
                    .min_by_key(|(_, v)| v.age)
                    .map(|(i, _)| i)
            })
            .unwrap_or(0);
        self.voices[slot] = Voice {
            sample: Some(sample),
            id,
            age: self.counter,
            sus_gain: 1.0,
            ..Voice::default()
        };
    }

    /// Release every sounding voice with this id.
    pub fn note_off(&mut self, id: u64) {
        let (xf, fo) = (self.crossfade_step, self.fadeout_step);
        for v in self.voices.iter_mut().filter(|v| v.id == id && !v.released) {
            let Some(s) = &v.sample else { continue };
            v.released = true;
            match s.release_start {
                Some(r) if s.has_loop() && r < s.frames => {
                    v.rel_active = true;
                    v.rel_pos = r as f64;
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
            v.rel_active = false;
            v.fade_step = xf;
        }
    }

    /// Add all voices into `out` (interleaved stereo). Returns the number of voices still sounding.
    pub fn process(&mut self, out: &mut [f32]) -> usize {
        let frames = (out.len() / 2).max(1) as f32;
        let block_s = frames / self.sample_rate;
        let (encl_coef, trem_coef) = (1.0 - (-block_s / 0.03).exp(), 1.0 - (-block_s / 0.25).exp());
        let start = self.group_gain;
        for g in 0..GROUPS {
            self.encl_now[g] += (self.encl_target[g] - self.encl_now[g]) * encl_coef;
            self.trem_depth_now[g] +=
                (self.trem_depth_target[g] - self.trem_depth_now[g]) * trem_coef;
            self.trem_phase[g] = (self.trem_phase[g]
                + std::f32::consts::TAU * block_s / self.trem_period_s[g])
                % std::f32::consts::TAU;
            self.group_gain[g] = self.encl_now[g]
                * (1.0 - self.trem_depth_now[g] * (0.5 - 0.5 * self.trem_phase[g].cos()));
        }
        let end = self.group_gain;
        let mut active = 0;
        for v in &mut self.voices {
            let Some(s) = v.sample.clone() else { continue };
            let looped = s.has_loop();
            let sustain_end = if looped { s.loop_end } else { s.frames };
            let loop_len = (s.loop_end.saturating_sub(s.loop_start)) as f64;
            let grp = usize::from(s.group).min(GROUPS - 1);
            let (g0, slope) = (start[grp], (end[grp] - start[grp]) / frames);
            for (i, frame) in out.as_chunks_mut::<2>().0.iter_mut().enumerate() {
                let (mut l, mut r) = (0.0f32, 0.0f32);
                if v.released {
                    v.sus_gain = (v.sus_gain - v.fade_step).max(0.0);
                }
                if v.sus_gain > 0.0 {
                    let (a, b) = s.frame(v.sus_pos);
                    l += a * v.sus_gain;
                    r += b * v.sus_gain;
                    v.sus_pos += s.step;
                    if v.sus_pos >= sustain_end as f64 {
                        if looped {
                            v.sus_pos -= loop_len;
                        } else {
                            v.sus_gain = 0.0;
                        }
                    }
                }
                if v.rel_active {
                    let (a, b) = s.frame(v.rel_pos);
                    v.rel_gain = (v.rel_gain + v.fade_step).min(1.0);
                    l += a * v.rel_gain;
                    r += b * v.rel_gain;
                    v.rel_pos += s.step;
                    if v.rel_pos >= (s.frames - 1) as f64 {
                        v.rel_active = false;
                    }
                }
                let level = s.gain * (g0 + slope * i as f32);
                frame[0] += l * level;
                frame[1] += r * level;
                if v.sus_gain <= 0.0 && !v.rel_active {
                    break;
                }
            }
            if v.sus_gain <= 0.0 && !v.rel_active {
                v.sample = None;
            } else {
                active += 1;
            }
        }
        active
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 1000 frames at 0.5, then (from frame 1000) a release at 0.25 fading to the end.
    fn pipe(with_loop: bool, with_release: bool) -> Arc<PipeSample> {
        let frames = 2_000;
        let mut data = Vec::with_capacity(frames * 2);
        for i in 0..frames {
            let v = if i < 1_000 {
                0.5
            } else {
                0.25 * (1.0 - (i - 1_000) as f32 / 1_000.0)
            };
            data.extend_from_slice(&[v, v]);
        }
        Arc::new(PipeSample {
            data: data.into(),
            frames,
            loop_start: 100,
            loop_end: if with_loop { 900 } else { 0 },
            release_start: with_release.then_some(1_000),
            gain: 1.0,
            step: 1.0,
            group: 0,
        })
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

    fn run(s: &mut Sampler, frames: usize) -> (f32, usize) {
        let mut buf = vec![0.0f32; frames * 2];
        let active = s.process(&mut buf);
        (buf.iter().fold(0.0f32, |m, v| m.max(v.abs())), active)
    }

    #[test]
    fn a_held_key_sounds_for_longer_than_the_recording() {
        let mut s = Sampler::new(8, 48_000.0);
        s.note_on(1, pipe(true, true));
        let (peak, active) = run(&mut s, 20_000);
        assert_eq!(active, 1);
        assert!((peak - 0.5).abs() < 1e-6);
        let (peak_later, _) = run(&mut s, 100);
        assert!(
            (peak_later - 0.5).abs() < 1e-6,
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
            peak > 0.2 && peak <= 0.5 + 1e-6,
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
}
