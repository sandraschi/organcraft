//! Deterministic audio analysis for turning a long recording into per-pipe samples. Seeded
//! from Module 4 of the OrganCraft planning doc (2026-12-02). No machine learning anywhere:
//! the crate name follows the doc, the contents are plain signal processing.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

/// One candidate sustain loop `(start_frame, end_frame)` with a quality score in `0.0..=1.0`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LoopCandidate {
    /// First frame of the loop (inclusive, anchored at a positive-going zero crossing).
    pub start_frame: usize,
    /// Last frame of the loop (inclusive, matching RIFF `smpl` convention).
    pub end_frame: usize,
    /// Normalized waveform correlation and level continuity around the splice (`1.0` = seamless).
    pub score: f32,
}

/// Complete deterministic analysis of one recorded pipe sample.
#[derive(Debug, Clone, PartialEq)]
pub struct PipeAnalysis {
    /// Measured fundamental frequency in Hz, if pitched.
    pub f0_hz: Option<f32>,
    /// Pitch correction in cents needed to tune the pipe to `target_midi` (A4 = 440 Hz equal).
    pub pitch_correction_cents: f32,
    /// Steady-state sustain RMS level in dBFS.
    pub rms_db: f32,
    /// Peak sample level in dBFS.
    pub peak_db: f32,
    /// Detected start frame of the release tail (`cue ` marker), if found.
    pub release_frame: Option<usize>,
    /// Best loop candidates inside the steady sustain region, sorted by descending score.
    pub loops: Vec<LoopCandidate>,
}

/// Split a recording into sounding regions: (start_frame, end_frame) of every stretch whose
/// windowed RMS is at or above `threshold`.
pub fn slice_by_rms(signal: &[f32], window_size: usize, threshold: f32) -> Vec<(usize, usize)> {
    let mut regions = Vec::new();
    if window_size == 0 {
        return regions;
    }
    let mut start: Option<usize> = None;
    for (i, win) in signal.chunks(window_size).enumerate() {
        let rms = (win.iter().map(|v| v * v).sum::<f32>() / win.len() as f32).sqrt();
        let frame = i * window_size;
        match (rms >= threshold, start) {
            (true, None) => start = Some(frame),
            (false, Some(s)) => {
                regions.push((s, frame));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(s) = start {
        regions.push((s, signal.len()));
    }
    regions
}

/// Fundamental frequency by normalised autocorrelation, searched between `min_hz` and `max_hz`
/// with parabolic refinement of the peak. Returns `None` for silence or an unpitched signal.
pub fn estimate_f0_autocorr(
    samples: &[f32],
    sample_rate: f32,
    min_hz: f32,
    max_hz: f32,
) -> Option<f32> {
    if samples.is_empty() || sample_rate <= 0.0 || min_hz <= 0.0 || max_hz <= min_hz {
        return None;
    }
    let min_lag = ((sample_rate / max_hz).floor() as usize).max(2);
    let max_lag = ((sample_rate / min_hz).ceil() as usize).min(samples.len().saturating_sub(1));
    if max_lag <= min_lag + 1 {
        return None;
    }
    let energy: f32 = samples.iter().map(|v| v * v).sum();
    if energy <= f32::EPSILON {
        return None;
    }
    let corr = |lag: usize| -> f32 {
        let n = samples.len() - lag;
        let sum: f32 = samples[..n]
            .iter()
            .zip(&samples[lag..])
            .map(|(a, b)| a * b)
            .sum();
        sum / energy * samples.len() as f32 / n as f32
    };
    let values: Vec<f32> = (min_lag..=max_lag).map(corr).collect();
    let best_value = values.iter().copied().fold(f32::MIN, f32::max);
    if best_value < 0.5 {
        return None;
    }
    // The first local maximum close to the best one is the fundamental; later ones are its multiples.
    let idx = (1..values.len() - 1).find(|&i| {
        values[i] >= 0.9 * best_value && values[i] >= values[i - 1] && values[i] >= values[i + 1]
    })?;
    let (a, b, c) = (values[idx - 1], values[idx], values[idx + 1]);
    let denom = a - 2.0 * b + c;
    let shift = if denom.abs() > f32::EPSILON {
        0.5 * (a - c) / denom
    } else {
        0.0
    };
    Some(sample_rate / ((min_lag + idx) as f32 + shift))
}

fn window_rms(slice: &[f32]) -> f32 {
    if slice.is_empty() {
        return 0.0;
    }
    (slice.iter().map(|v| v * v).sum::<f32>() / slice.len() as f32).sqrt()
}

/// Detect the frame where a sustained pipe note transitions into its release decay (`cue ` point).
/// If `hint_frame` (e.g. from a capture timing file) is given, searches from `hint_frame - 50 ms`
/// onward; otherwise searches after the steady-state sustain plateau.
pub fn find_release_frame(
    samples: &[f32],
    sample_rate: f32,
    hint_frame: Option<usize>,
) -> Option<usize> {
    if samples.len() < 512 || sample_rate <= 0.0 {
        return None;
    }
    let win = ((0.020 * sample_rate).round() as usize).max(64);
    let rms: Vec<f32> = samples.chunks(win).map(window_rms).collect();
    if rms.len() < 6 {
        return None;
    }
    // Estimate steady-state plateau from the middle of the sustain (before hint if provided).
    let plateau_end = hint_frame
        .map(|h| (h / win).clamp(3, rms.len()))
        .unwrap_or((rms.len() * 55 / 100).max(3));
    let plateau_start = (plateau_end / 4).min(plateau_end.saturating_sub(1));
    let mut plateau_vals: Vec<f32> = rms[plateau_start..plateau_end].to_vec();
    plateau_vals.sort_by(f32::total_cmp);
    let plateau = plateau_vals
        .get(plateau_vals.len() / 2)
        .copied()
        .unwrap_or(0.0);
    if plateau <= 1e-5 {
        return None;
    }
    let threshold = plateau * 0.72;
    let search_start = hint_frame
        .map(|h| h.saturating_sub(win * 2) / win)
        .unwrap_or(plateau_start + 1)
        .min(rms.len().saturating_sub(2));
    for i in search_start..rms.len().saturating_sub(1) {
        if rms[i] < threshold && rms[i + 1] < threshold {
            return Some((i * win).min(samples.len().saturating_sub(1)));
        }
    }
    None
}

/// Find up to `max_loops` click-free sustain loops inside `[sustain_start, sustain_end)` by
/// anchoring on positive-going zero crossings separated by integer multiples of the fundamental
/// period and ranking by normalized waveform cross-correlation + level continuity.
pub fn find_loops(
    samples: &[f32],
    sample_rate: f32,
    sustain_start: usize,
    sustain_end: usize,
    max_loops: usize,
) -> Vec<LoopCandidate> {
    if max_loops == 0 || sample_rate <= 0.0 || sustain_end <= sustain_start {
        return Vec::new();
    }
    let end = sustain_end.min(samples.len());
    let start = sustain_start.min(end);
    let avail = end.saturating_sub(start);
    let corr_win = ((0.015 * sample_rate).round() as usize).clamp(32, 1024);
    if avail < corr_win * 6 {
        return Vec::new();
    }
    // Estimate fundamental period from the centre of the sustain region.
    let mid = start + avail / 2;
    let f0_len = ((0.20 * sample_rate) as usize).min(avail).max(corr_win * 2);
    let f0_start = mid.saturating_sub(f0_len / 2).max(start);
    let f0_end = (f0_start + f0_len).min(end);
    let period_f = estimate_f0_autocorr(&samples[f0_start..f0_end], sample_rate, 28.0, 4_500.0)
        .map(|hz| f64::from(sample_rate) / f64::from(hz));

    // Positive-going zero crossings inside the safe interior (leaving room for correlation windows).
    let safe_lo = start + corr_win;
    let safe_hi = end.saturating_sub(corr_win + 1);
    if safe_hi <= safe_lo {
        return Vec::new();
    }
    let mut zc: Vec<usize> = Vec::new();
    for i in safe_lo..safe_hi {
        if samples[i] <= 0.0 && samples[i + 1] > 0.0 {
            zc.push(i + 1);
        }
    }
    if zc.len() < 4 {
        return Vec::new();
    }

    let min_len = ((0.30 * sample_rate) as usize)
        .min(avail * 35 / 100)
        .max(corr_win * 2);
    let start_zone_end = start + avail * 35 / 100;
    let end_zone_start = start + avail * 55 / 100;

    // Sample up to 24 evenly spaced start zero-crossings in the early sustain region.
    let starts: Vec<usize> = zc
        .iter()
        .copied()
        .filter(|&p| p <= start_zone_end)
        .collect();
    if starts.is_empty() {
        return Vec::new();
    }
    let step_s = (starts.len() / 24).max(1);
    let ends: Vec<usize> = zc
        .iter()
        .copied()
        .filter(|&p| p >= end_zone_start)
        .collect();
    if ends.is_empty() {
        return Vec::new();
    }

    let score_pair = |a: usize, b: usize| -> f32 {
        let sa = &samples[a - corr_win..a + corr_win];
        let sb = &samples[b - corr_win..b + corr_win];
        let mut dot = 0.0f64;
        let mut ea = 0.0f64;
        let mut eb = 0.0f64;
        for (&x, &y) in sa.iter().zip(sb.iter()) {
            let (fx, fy) = (f64::from(x), f64::from(y));
            dot += fx * fy;
            ea += fx * fx;
            eb += fy * fy;
        }
        let denom = (ea * eb).sqrt();
        if denom <= 1e-12 {
            return 0.0;
        }
        let corr = (dot / denom).clamp(0.0, 1.0);
        let ra = ea.sqrt();
        let rb = eb.sqrt();
        let level_match = 1.0 - (ra - rb).abs() / (ra + rb + 1e-12);
        (corr * (0.7 + 0.3 * level_match)) as f32
    };

    let mut candidates: Vec<LoopCandidate> = Vec::new();
    for &s in starts.iter().step_by(step_s) {
        if let Some(period) = period_f {
            // Evaluate integer multiples of the period that fall into the late sustain zone.
            let min_k = ((min_len as f64) / period).ceil().max(1.0) as usize;
            let max_k = (((safe_hi.saturating_sub(s)) as f64) / period).floor() as usize;
            let k_step = ((max_k.saturating_sub(min_k)) / 24).max(1);
            let mut k = min_k;
            while k <= max_k {
                let target = s + (k as f64 * period).round() as usize;
                // Snap to nearest positive-going zero crossing in `ends`.
                let pos = ends.partition_point(|&e| e < target);
                for idx in [pos.saturating_sub(1), pos] {
                    if let Some(&e) = ends.get(idx) {
                        if e >= s + min_len
                            && e.abs_diff(target) <= (period * 0.25).ceil() as usize + 2
                        {
                            let score = score_pair(s, e);
                            candidates.push(LoopCandidate {
                                start_frame: s,
                                end_frame: e.saturating_sub(1),
                                score,
                            });
                        }
                    }
                }
                k += k_step;
            }
        } else {
            let step_e = (ends.len() / 24).max(1);
            for &e in ends.iter().step_by(step_e) {
                if e >= s + min_len {
                    candidates.push(LoopCandidate {
                        start_frame: s,
                        end_frame: e.saturating_sub(1),
                        score: score_pair(s, e),
                    });
                }
            }
        }
    }

    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut picked: Vec<LoopCandidate> = Vec::with_capacity(max_loops);
    for c in candidates {
        let too_close = picked.iter().any(|p| {
            p.start_frame.abs_diff(c.start_frame) < corr_win
                && p.end_frame.abs_diff(c.end_frame) < corr_win
        });
        if !too_close {
            picked.push(c);
            if picked.len() >= max_loops {
                break;
            }
        }
    }
    picked
}

/// Full deterministic analysis of one pipe recording: pitch, pitch correction to `target_midi`,
/// RMS/peak levels, release frame, and up to 3 click-free sustain loops.
pub fn analyze_pipe(
    samples: &[f32],
    sample_rate: f32,
    target_midi: u8,
    release_hint: Option<usize>,
) -> PipeAnalysis {
    let peak = samples.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    let peak_db = if peak > 1e-9 {
        20.0 * peak.log10()
    } else {
        -180.0
    };
    let release_frame = find_release_frame(samples, sample_rate, release_hint);
    let sustain_end = release_frame
        .unwrap_or(samples.len())
        .saturating_sub((0.05 * sample_rate) as usize);
    let sustain_start = ((0.15 * sample_rate) as usize).min(sustain_end / 3);
    let sustain_slice = if sustain_end > sustain_start {
        &samples[sustain_start..sustain_end]
    } else {
        samples
    };
    let rms = window_rms(sustain_slice);
    let rms_db = if rms > 1e-9 {
        20.0 * rms.log10()
    } else {
        -180.0
    };
    let f0_hz = estimate_f0_autocorr(
        &sustain_slice[..sustain_slice.len().min((0.35 * sample_rate) as usize)],
        sample_rate,
        28.0,
        4_500.0,
    );
    let target_hz = 440.0 * ((f64::from(target_midi) - 69.0) / 12.0).exp2();
    let pitch_correction_cents = f0_hz
        .map(|hz| (1200.0 * (target_hz / f64::from(hz)).log2()) as f32)
        .unwrap_or(0.0);
    let loops = find_loops(samples, sample_rate, sustain_start, sustain_end, 3);
    PipeAnalysis {
        f0_hz,
        pitch_correction_cents,
        rms_db,
        peak_db,
        release_frame,
        loops,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine(hz: f32, sr: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (TAU * hz * i as f32 / sr).sin() * 0.5)
            .collect()
    }

    /// Synthetic pipe: 80 ms ramp-in, steady harmonic sustain until `release_at`, exponential tail.
    fn synthetic_pipe(hz: f32, sr: f32, total_s: f32, release_s: f32) -> Vec<f32> {
        let total = (total_s * sr) as usize;
        let rel = (release_s * sr) as usize;
        let attack = (0.08 * sr) as usize;
        (0..total)
            .map(|i| {
                let env = if i < attack {
                    i as f32 / attack as f32
                } else if i < rel {
                    1.0
                } else {
                    let dt = (i - rel) as f32 / sr;
                    (-dt / 0.18).exp()
                };
                let t = i as f32 / sr;
                let wave = (TAU * hz * t).sin() * 0.45
                    + (TAU * 2.0 * hz * t).sin() * 0.15
                    + (TAU * 3.0 * hz * t).sin() * 0.08;
                wave * env
            })
            .collect()
    }

    #[test]
    fn slices_two_notes_separated_by_silence() {
        let mut s = vec![0.0f32; 1_000];
        s.extend(sine(220.0, 44_100.0, 4_000));
        s.extend(vec![0.0f32; 2_000]);
        s.extend(sine(330.0, 44_100.0, 3_000));
        let r = slice_by_rms(&s, 500, 0.05);
        assert_eq!(r, vec![(1_000, 5_000), (7_000, 10_000)]);
        assert!(slice_by_rms(&s, 0, 0.05).is_empty());
    }

    #[test]
    fn finds_the_pitch_of_a_sine_within_a_few_cents() {
        for hz in [65.41f32, 220.0, 440.0, 1_046.5] {
            let f0 =
                estimate_f0_autocorr(&sine(hz, 48_000.0, 9_600), 48_000.0, 30.0, 2_000.0).unwrap();
            let cents = 1200.0 * (f0 / hz).log2();
            assert!(
                cents.abs() < 5.0,
                "{hz} Hz estimated as {f0} Hz ({cents} cents off)"
            );
        }
    }

    #[test]
    fn silence_has_no_pitch() {
        assert_eq!(
            estimate_f0_autocorr(&[0.0; 4_800], 48_000.0, 30.0, 2_000.0),
            None
        );
        assert_eq!(estimate_f0_autocorr(&[], 48_000.0, 30.0, 2_000.0), None);
    }

    #[test]
    fn analyzes_synthetic_pipe_loop_release_and_pitch_correction() {
        let sr = 48_000.0;
        // C4 sharp by +10 cents: 261.6256 * 2^(10/1200) = 263.141 Hz.
        let hz = 261.6256 * (10.0f32 / 1200.0).exp2();
        let sig = synthetic_pipe(hz, sr, 2.5, 1.6);
        let a = analyze_pipe(&sig, sr, 60, None);
        // Pitch correction should pull it back by about -10 cents.
        assert!(
            (a.pitch_correction_cents + 10.0).abs() < 4.0,
            "expected ~-10 cents correction, got {}",
            a.pitch_correction_cents
        );
        // Release should be detected near 1.6 s (frame 76800), within 120 ms.
        let rel = a.release_frame.expect("release detected");
        assert!(
            rel.abs_diff((1.6 * sr) as usize) < (0.12 * sr) as usize,
            "release frame {rel} too far from 76800"
        );
        // At least one high-correlation loop before the release.
        let best = a.loops.first().expect("loop found");
        assert!(
            best.score > 0.98,
            "expected seamless loop, got {}",
            best.score
        );
        assert!(best.end_frame < rel);
        assert!(best.end_frame - best.start_frame >= (0.30 * sr) as usize);
    }
}
