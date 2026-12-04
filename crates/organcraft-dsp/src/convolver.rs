//! Real-time uniform partitioned overlap-save stereo FFT convolution reverb for loading real
//! church and cathedral impulse-response WAV files.
//!
//! Zero heap allocations, zero locks, and zero syscalls inside [`StereoConvolver::process`].
//! All FFT plans, scratch buffers, and frequency-domain delay lines are allocated once in
//! [`StereoConvolver::new`].

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};
use std::sync::Arc;

/// Processing partition size in frames (512 frames = 10.67 ms at 48 kHz).
pub const BLOCK: usize = 512;
/// FFT size for 50% overlap-save (`2 * BLOCK`).
pub const FFT_LEN: usize = BLOCK * 2;
/// Maximum IR partitions (512 * 512 = 262,144 frames = 5.46 s at 48 kHz).
pub const MAX_PARTITIONS: usize = 512;

/// Pre-computed frequency-domain stereo impulse response partitions (built off the audio thread).
pub struct PreparedIr {
    partitions_l: Box<[Complex<f32>]>,
    partitions_r: Box<[Complex<f32>]>,
    num_parts: usize,
    frames: usize,
}

impl PreparedIr {
    /// Prepare interleaved stereo IR samples into normalized frequency-domain partitions.
    /// Returns `None` if `interleaved` is empty or silent.
    pub fn from_stereo(interleaved: &[f32]) -> Option<Arc<Self>> {
        let total_frames = (interleaved.len() / 2).min(MAX_PARTITIONS * BLOCK);
        if total_frames == 0 {
            return None;
        }
        // Energy normalization: a unit impulse stays at unity gain (1.0), while long wet IRs
        // are scaled by 1/sqrt(energy) so they blend cleanly without clipping the master bus.
        let mut energy = 0.0f64;
        for frame in interleaved[..total_frames * 2].as_chunks::<2>().0 {
            energy += 0.5 * (f64::from(frame[0]).powi(2) + f64::from(frame[1]).powi(2));
        }
        if energy <= 1e-12 {
            return None;
        }
        let norm = (1.0 / energy.sqrt().max(1.0)) as f32;
        let num_parts = total_frames.div_ceil(BLOCK).clamp(1, MAX_PARTITIONS);

        let mut planner = FftPlanner::<f32>::new();
        let fft = planner.plan_fft_forward(FFT_LEN);
        let mut scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];

        let mut partitions_l = vec![Complex::new(0.0, 0.0); num_parts * FFT_LEN];
        let mut partitions_r = vec![Complex::new(0.0, 0.0); num_parts * FFT_LEN];

        for p in 0..num_parts {
            let base = p * FFT_LEN;
            let f_start = p * BLOCK;
            let f_end = (f_start + BLOCK).min(total_frames);
            for f in f_start..f_end {
                let k = f - f_start;
                partitions_l[base + k] = Complex::new(interleaved[f * 2] * norm, 0.0);
                partitions_r[base + k] = Complex::new(interleaved[f * 2 + 1] * norm, 0.0);
            }
            fft.process_with_scratch(&mut partitions_l[base..base + FFT_LEN], &mut scratch);
            fft.process_with_scratch(&mut partitions_r[base..base + FFT_LEN], &mut scratch);
        }

        Some(Arc::new(Self {
            partitions_l: partitions_l.into_boxed_slice(),
            partitions_r: partitions_r.into_boxed_slice(),
            num_parts,
            frames: total_frames,
        }))
    }

    /// Number of IR frames actually loaded (capped at `MAX_PARTITIONS * BLOCK`).
    pub fn frames(&self) -> usize {
        self.frames
    }

    /// Number of 512-frame FFT partitions.
    pub fn partitions(&self) -> usize {
        self.num_parts
    }
}

/// Real-time stereo partitioned FFT convolver.
pub struct StereoConvolver {
    fft_fwd: Arc<dyn Fft<f32>>,
    fft_inv: Arc<dyn Fft<f32>>,
    fft_scratch: Vec<Complex<f32>>,
    fdl_l: Vec<Complex<f32>>,
    fdl_r: Vec<Complex<f32>>,
    fdl_pos: usize,
    in_l: [f32; FFT_LEN],
    in_r: [f32; FFT_LEN],
    out_l: [f32; BLOCK],
    out_r: [f32; BLOCK],
    acc: Vec<Complex<f32>>,
    in_pos: usize,
    ir: Option<Arc<PreparedIr>>,
    wet: f32,
}

impl Default for StereoConvolver {
    fn default() -> Self {
        Self::new()
    }
}

impl StereoConvolver {
    /// Allocate all FFT plans, scratch buffers, and FDL slots once. Starts bypassed.
    pub fn new() -> Self {
        let mut planner = FftPlanner::<f32>::new();
        let fft_fwd = planner.plan_fft_forward(FFT_LEN);
        let fft_inv = planner.plan_fft_inverse(FFT_LEN);
        let scratch_len = fft_fwd
            .get_inplace_scratch_len()
            .max(fft_inv.get_inplace_scratch_len());
        Self {
            fft_fwd,
            fft_inv,
            fft_scratch: vec![Complex::new(0.0, 0.0); scratch_len],
            fdl_l: vec![Complex::new(0.0, 0.0); MAX_PARTITIONS * FFT_LEN],
            fdl_r: vec![Complex::new(0.0, 0.0); MAX_PARTITIONS * FFT_LEN],
            fdl_pos: 0,
            in_l: [0.0; FFT_LEN],
            in_r: [0.0; FFT_LEN],
            out_l: [0.0; BLOCK],
            out_r: [0.0; BLOCK],
            acc: vec![Complex::new(0.0, 0.0); FFT_LEN],
            in_pos: 0,
            ir: None,
            wet: 0.0,
        }
    }

    /// Swap the active IR and reset the delay line. Returns the previous `Arc<PreparedIr>` so
    /// the audio thread can retire it off-thread without calling `free()`.
    pub fn set_ir(&mut self, ir: Option<Arc<PreparedIr>>) -> Option<Arc<PreparedIr>> {
        let old = self.ir.take();
        self.ir = ir;
        self.fdl_l.fill(Complex::new(0.0, 0.0));
        self.fdl_r.fill(Complex::new(0.0, 0.0));
        self.in_l.fill(0.0);
        self.in_r.fill(0.0);
        self.out_l.fill(0.0);
        self.out_r.fill(0.0);
        self.fdl_pos = 0;
        self.in_pos = 0;
        old
    }

    /// Set wet mix (`0.0` = bypassed dry, `1.0` = full wet IR).
    pub fn set_wet(&mut self, wet: f32) {
        self.wet = wet.clamp(0.0, 1.0);
    }

    /// True when an IR is loaded and wet mix is active.
    pub fn is_active(&self) -> bool {
        self.ir.is_some() && self.wet > 1e-5
    }

    /// Convolve interleaved stereo samples in place. Exact bypass when no IR or `wet == 0.0`.
    pub fn process(&mut self, interleaved: &mut [f32]) {
        if !self.is_active() {
            return;
        }
        let wet = self.wet;
        let dry = 1.0 - wet * 0.5;
        for frame in interleaved.as_chunks_mut::<2>().0 {
            let x_l = frame[0];
            let x_r = frame[1];
            self.in_l[BLOCK + self.in_pos] = x_l;
            self.in_r[BLOCK + self.in_pos] = x_r;
            let y_l = self.out_l[self.in_pos];
            let y_r = self.out_r[self.in_pos];
            frame[0] = x_l * dry + y_l * wet;
            frame[1] = x_r * dry + y_r * wet;
            self.in_pos += 1;
            if self.in_pos == BLOCK {
                self.convolve_block();
                self.in_pos = 0;
            }
        }
    }

    fn convolve_block(&mut self) {
        let Some(ir) = self.ir.as_deref() else {
            return;
        };
        let num_parts = ir.num_parts;
        let slot = self.fdl_pos * FFT_LEN;

        // 1. Forward FFT of the 2*BLOCK overlap-save input window for L and R.
        for k in 0..FFT_LEN {
            self.fdl_l[slot + k] = Complex::new(self.in_l[k], 0.0);
            self.fdl_r[slot + k] = Complex::new(self.in_r[k], 0.0);
        }
        self.fft_fwd
            .process_with_scratch(&mut self.fdl_l[slot..slot + FFT_LEN], &mut self.fft_scratch);
        self.fft_fwd
            .process_with_scratch(&mut self.fdl_r[slot..slot + FFT_LEN], &mut self.fft_scratch);

        let inv_scale = 1.0 / FFT_LEN as f32;

        // 2. Left channel complex multiply-accumulate across active partitions + IFFT.
        self.acc.fill(Complex::new(0.0, 0.0));
        for p in 0..num_parts {
            let fdl_idx = (self.fdl_pos + MAX_PARTITIONS - p) % MAX_PARTITIONS;
            let fdl_slice = &self.fdl_l[fdl_idx * FFT_LEN..(fdl_idx + 1) * FFT_LEN];
            let ir_slice = &ir.partitions_l[p * FFT_LEN..(p + 1) * FFT_LEN];
            for k in 0..FFT_LEN {
                self.acc[k] += fdl_slice[k] * ir_slice[k];
            }
        }
        self.fft_inv
            .process_with_scratch(&mut self.acc, &mut self.fft_scratch);
        for k in 0..BLOCK {
            let v = self.acc[BLOCK + k].re * inv_scale;
            self.out_l[k] = if v.abs() < 1e-20 { 0.0 } else { v };
        }

        // 3. Right channel complex multiply-accumulate across active partitions + IFFT.
        self.acc.fill(Complex::new(0.0, 0.0));
        for p in 0..num_parts {
            let fdl_idx = (self.fdl_pos + MAX_PARTITIONS - p) % MAX_PARTITIONS;
            let fdl_slice = &self.fdl_r[fdl_idx * FFT_LEN..(fdl_idx + 1) * FFT_LEN];
            let ir_slice = &ir.partitions_r[p * FFT_LEN..(p + 1) * FFT_LEN];
            for k in 0..FFT_LEN {
                self.acc[k] += fdl_slice[k] * ir_slice[k];
            }
        }
        self.fft_inv
            .process_with_scratch(&mut self.acc, &mut self.fft_scratch);
        for k in 0..BLOCK {
            let v = self.acc[BLOCK + k].re * inv_scale;
            self.out_r[k] = if v.abs() < 1e-20 { 0.0 } else { v };
        }

        // 4. Overlap-save shift: move new BLOCK into the old half for the next transform.
        self.in_l.copy_within(BLOCK..FFT_LEN, 0);
        self.in_r.copy_within(BLOCK..FFT_LEN, 0);
        self.fdl_pos = (self.fdl_pos + 1) % MAX_PARTITIONS;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bypass_when_no_ir_or_zero_wet() {
        let mut c = StereoConvolver::new();
        let orig = vec![0.3f32, -0.2, 0.5, 0.1];
        let mut buf = orig.clone();
        c.process(&mut buf);
        assert_eq!(buf, orig);
    }

    #[test]
    fn delayed_stereo_echo_ir_convolves_exact_channel_delays() {
        // Stereo IR: L echo at frame 1000, R echo at frame 1500.
        let mut ir_pcm = vec![0.0f32; 2048 * 2];
        ir_pcm[1000 * 2] = 1.0;
        ir_pcm[1500 * 2 + 1] = 1.0;
        let ir = PreparedIr::from_stereo(&ir_pcm).unwrap();
        let mut conv = StereoConvolver::new();
        conv.set_ir(Some(ir));
        conv.set_wet(1.0);

        let mut buf = vec![0.0f32; 4096 * 2];
        buf[0] = 1.0;
        buf[1] = 1.0;
        conv.process(&mut buf);

        // Output has BLOCK (512) frames of overlap-save latency:
        // L impulse should peak at 512 + 1000 = 1512, R impulse at 512 + 1500 = 2012.
        let l_peak = buf[(BLOCK + 1000) * 2];
        let r_peak = buf[(BLOCK + 1500) * 2 + 1];
        assert!(l_peak > 0.9, "expected L echo at frame 1512, got {l_peak}");
        assert!(r_peak > 0.9, "expected R echo at frame 2012, got {r_peak}");
        // Cross-check channel isolation: R at 1512 and L at 2012 should be ~0.
        assert!(buf[(BLOCK + 1000) * 2 + 1].abs() < 1e-4);
        assert!(buf[(BLOCK + 1500) * 2].abs() < 1e-4);
    }
}
