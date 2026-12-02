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

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    fn sine(hz: f32, sr: f32, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| (TAU * hz * i as f32 / sr).sin() * 0.5)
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
}
