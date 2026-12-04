//! Real-time stereo church acoustic reverb (Schroeder-Moorer / Freeverb topology: 8 damped
//! parallel comb filters + 4 series allpass diffusers per channel with stereo delay spread).
//!
//! Zero heap allocations, zero locks, and zero syscalls inside [`ChurchReverb::process`].
//! All delay buffers are allocated once in [`ChurchReverb::new`].

/// Acoustic room presets for dry or semi-dry pipe organ sample sets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReverbPreset {
    /// Bypassed (0% wet).
    Dry,
    /// Small stone chapel (~1.4 s tail, bright).
    Chapel,
    /// Medium parish church (~2.6 s tail, warm).
    Parish,
    /// Large cathedral (~4.5 s tail, lush dark stone).
    Cathedral,
}

impl ReverbPreset {
    /// Parse a preset name (case-insensitive).
    pub fn from_name(name: &str) -> Option<Self> {
        match name.trim().to_ascii_lowercase().as_str() {
            "dry" | "off" | "none" => Some(Self::Dry),
            "chapel" | "small" => Some(Self::Chapel),
            "parish" | "church" | "medium" => Some(Self::Parish),
            "cathedral" | "large" | "hall" => Some(Self::Cathedral),
            _ => None,
        }
    }

    /// `(wet, room_size, damping)` parameters for this preset.
    pub fn params(self) -> (f32, f32, f32) {
        match self {
            Self::Dry => (0.0, 0.5, 0.5),
            Self::Chapel => (0.22, 0.78, 0.35),
            Self::Parish => (0.32, 0.87, 0.45),
            Self::Cathedral => (0.45, 0.94, 0.55),
        }
    }
}

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    filter_store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
            filter_store: 0.0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp1: f32, damp2: f32) -> f32 {
        let output = self.buf[self.idx];
        self.filter_store = output * damp2 + self.filter_store * damp1;
        // Flush denormals to zero to avoid CPU spikes during silent decay.
        if self.filter_store.abs() < 1e-20 {
            self.filter_store = 0.0;
        }
        self.buf[self.idx] = input + self.filter_store * feedback;
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
        }
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let bufout = self.buf[self.idx];
        let output = -input + bufout;
        let next = input + bufout * 0.5;
        self.buf[self.idx] = if next.abs() < 1e-20 { 0.0 } else { next };
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        output
    }
}

/// Stereo church reverb processor with fixed pre-allocated delay lines.
pub struct ChurchReverb {
    comb_l: [Comb; 8],
    comb_r: [Comb; 8],
    ap_l: [Allpass; 4],
    ap_r: [Allpass; 4],
    wet: f32,
    feedback: f32,
    damp1: f32,
    damp2: f32,
}

// Tuned prime-like delay lengths at 44.1 kHz, scaled proportionally for any sample rate.
const COMB_TUNING: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const AP_TUNING: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;

impl ChurchReverb {
    /// Allocate all delay lines once for `sample_rate`. Starts bypassed (`wet = 0.0`).
    pub fn new(sample_rate: f32) -> Self {
        let scale = (sample_rate.max(8_000.0) / 44_100.0) as f64;
        let s = |n: usize| ((n as f64 * scale).round() as usize).max(1);
        let mut r = Self {
            comb_l: std::array::from_fn(|i| Comb::new(s(COMB_TUNING[i]))),
            comb_r: std::array::from_fn(|i| Comb::new(s(COMB_TUNING[i] + STEREO_SPREAD))),
            ap_l: std::array::from_fn(|i| Allpass::new(s(AP_TUNING[i]))),
            ap_r: std::array::from_fn(|i| Allpass::new(s(AP_TUNING[i] + STEREO_SPREAD))),
            wet: 0.0,
            feedback: 0.84,
            damp1: 0.4,
            damp2: 0.6,
        };
        r.set_params(0.0, 0.84, 0.45);
        r
    }

    /// Update wet mix (`0.0..=1.0`), room size (`0.1..=0.98`), and high-frequency damping (`0.0..=0.95`).
    pub fn set_params(&mut self, wet: f32, room_size: f32, damping: f32) {
        self.wet = wet.clamp(0.0, 1.0);
        self.feedback = room_size.clamp(0.1, 0.98);
        self.damp1 = damping.clamp(0.0, 0.95);
        self.damp2 = 1.0 - self.damp1;
    }

    /// Apply a named room preset.
    pub fn set_preset(&mut self, preset: ReverbPreset) {
        let (wet, room, damp) = preset.params();
        self.set_params(wet, room, damp);
    }

    /// Process an interleaved stereo buffer in place. Exact bypass when `wet == 0.0`.
    pub fn process(&mut self, interleaved: &mut [f32]) {
        if self.wet <= 1e-5 {
            return;
        }
        let wet = self.wet;
        let dry = 1.0 - wet * 0.5;
        let fb = self.feedback;
        let d1 = self.damp1;
        let d2 = self.damp2;
        for frame in interleaved.as_chunks_mut::<2>().0 {
            let in_l = frame[0];
            let in_r = frame[1];
            let mono = (in_l + in_r) * 0.015;
            let mut out_l = 0.0f32;
            let mut out_r = 0.0f32;
            for c in &mut self.comb_l {
                out_l += c.process(mono, fb, d1, d2);
            }
            for c in &mut self.comb_r {
                out_r += c.process(mono, fb, d1, d2);
            }
            for ap in &mut self.ap_l {
                out_l = ap.process(out_l);
            }
            for ap in &mut self.ap_r {
                out_r = ap.process(out_r);
            }
            frame[0] = in_l * dry + out_l * wet;
            frame[1] = in_r * dry + out_r * wet;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dry_preset_is_bit_exact_bypass() {
        let mut r = ChurchReverb::new(48_000.0);
        let orig = vec![0.4f32, -0.3, 0.1, 0.2];
        let mut buf = orig.clone();
        r.process(&mut buf);
        assert_eq!(buf, orig);
    }

    #[test]
    fn cathedral_preset_produces_stereo_decay_tail_after_impulse() {
        let mut r = ChurchReverb::new(48_000.0);
        r.set_preset(ReverbPreset::Cathedral);
        let mut buf = vec![0.0f32; 48_000 * 2];
        buf[0] = 1.0;
        buf[1] = 1.0;
        r.process(&mut buf);
        // Tail at ~0.5 s should be audible and stereo (L != R due to spread).
        let tail = &buf[48_000..48_000 + 2000];
        let peak = tail.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let diff = tail
            .as_chunks::<2>()
            .0
            .iter()
            .fold(0.0f32, |m, &[l, r]| m.max((l - r).abs()));
        assert!(peak > 1e-4, "expected cathedral reverb tail, peak={peak}");
        assert!(diff > 1e-5, "expected stereo decorrelation, diff={diff}");
    }
}
