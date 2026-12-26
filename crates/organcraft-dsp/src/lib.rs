//! DSP building blocks. Seeded from Module 2 of the OrganCraft planning doc (2026-12-02).
//!
//! Rules for everything in this crate (AGENTS.md): no heap allocation, no locks and no system
//! calls in any `process_*` function. All state is fixed-size and owned by the caller.
//!
//! Includes sampled pipe voices ([`sampler`]), stereo church acoustic reverb ([`reverb`]),
//! windchest pressure model, 91-wheel gear-ratio tonewheel generator, and a two-way crossover
//! dual-rotor cabinet with Doppler pitch-shift delay lines.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod convolver;
pub mod reverb;
pub mod sampler;

use std::f32::consts::TAU;

/// Messages from the control thread to the audio thread (sent over a lock-free ring buffer).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AudioCommand {
    NoteOn {
        note: u8,
        velocity: u8,
    },
    NoteOff {
        note: u8,
    },
    SetDrawbar {
        index: usize,
        position: u8,
    },
    SetStop {
        index: usize,
        active: bool,
    },
    SetTremulant {
        active: bool,
        rate_hz: f32,
        depth: f32,
    },
}

/// Wind supply: pressure sags with the number of sounding pipes and recovers smoothly;
/// an optional tremulant modulates it.
#[derive(Debug, Clone)]
pub struct WindchestModel {
    pub base_pressure: f32,
    pub current_pressure: f32,
    pub active_pipe_count: usize,
    pub droop_per_pipe: f32,
    pub tremulant_active: bool,
    pub tremulant_rate_hz: f32,
    pub tremulant_depth: f32,
    tremulant_phase: f32,
}

impl Default for WindchestModel {
    fn default() -> Self {
        Self {
            base_pressure: 1.0,
            current_pressure: 1.0,
            active_pipe_count: 0,
            droop_per_pipe: 0.002,
            tremulant_active: false,
            tremulant_rate_hz: 5.5,
            tremulant_depth: 0.05,
            tremulant_phase: 0.0,
        }
    }
}

impl WindchestModel {
    /// Advance one sample frame and return the relative pressure (1.0 = nominal).
    pub fn process_frame(&mut self, sample_rate: f32) -> f32 {
        let sr = sample_rate.max(1.0);
        let alpha = 1.0 - (-1.0 / (0.004 * sr)).exp();
        let target = self.base_pressure - self.active_pipe_count as f32 * self.droop_per_pipe;
        self.current_pressure += (target - self.current_pressure) * alpha;
        let modulation = if self.tremulant_active {
            self.tremulant_phase += TAU * self.tremulant_rate_hz / sr;
            if self.tremulant_phase >= TAU {
                self.tremulant_phase -= TAU;
            }
            self.tremulant_phase.sin() * self.tremulant_depth
        } else {
            0.0
        };
        (self.current_pressure + modulation).max(0.1)
    }
}

pub const TONEWHEELS: usize = 91;
pub const DRAWBARS: usize = 9;
/// Semitone offset of each drawbar from the played key: 16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1'.
pub const DRAWBAR_OFFSETS: [i16; DRAWBARS] = [-12, 7, 0, 12, 19, 24, 28, 31, 36];
/// MIDI note of the lowest key of a 61-key manual.
pub const LOWEST_KEY: u8 = 36;
/// MIDI note whose pitch wheel 0 produces (one octave below the lowest key, for the 16' drawbar).
pub const WHEEL0_MIDI: i16 = 24;

/// Mechanical gear ratios (numerator, denominator) of the 12 pitch classes driven by a 20 Hz
/// synchronous motor shaft (C through B). Produces exact 440.0 Hz at A4 (88/64 * 20 * 16) and
/// the authentic tonewheel micro-detuning on the remaining pitch classes.
pub const TONEWHEEL_GEAR_RATIOS: [(f64, f64); 12] = [
    (85.0, 104.0),  // C
    (71.0, 82.0),   // C#
    (67.0, 73.0),   // D
    (105.0, 108.0), // D#
    (103.0, 100.0), // E
    (84.0, 77.0),   // F
    (74.0, 64.0),   // F#
    (98.0, 80.0),   // G
    (96.0, 74.0),   // G#
    (88.0, 64.0),   // A (exact 440.0 Hz at A4)
    (67.0, 46.0),   // A#
    (108.0, 70.0),  // B
];

/// Frequency in Hz of tonewheel `index` (`0..91`) from the mechanical gear-ratio table.
pub fn tonewheel_frequency_hz(index: usize) -> f64 {
    let octave = (index / 12) as i32;
    let (num, den) = TONEWHEEL_GEAR_RATIOS[index % 12];
    20.0 * (num / den) * f64::from(octave + 1).exp2()
}

/// 91 free-running sine generators using mechanical gear-ratio pitches, mixed through nine
/// drawbars, with single-trigger 2nd/3rd harmonic percussion, key-click, and warm tube drive.
#[derive(Debug, Clone)]
pub struct TonewheelEngine {
    sample_rate: f32,
    phases: [f32; TONEWHEELS],
    increments: [f32; TONEWHEELS],
    drawbars: [u8; DRAWBARS],
    active_keys: [bool; 128],
    held_count: usize,
    perc_on: bool,
    perc_third: bool,
    perc_fast: bool,
    perc_env: f32,
    click_env: f32,
    click_rng: u32,
    drive: f32,
}

impl TonewheelEngine {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(1.0);
        let mut increments = [0.0f32; TONEWHEELS];
        for (i, inc) in increments.iter_mut().enumerate() {
            let hz = tonewheel_frequency_hz(i) as f32;
            *inc = TAU * hz / sr;
        }
        Self {
            sample_rate: sr,
            phases: [0.0; TONEWHEELS],
            increments,
            drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            active_keys: [false; 128],
            held_count: 0,
            perc_on: false,
            perc_third: false,
            perc_fast: true,
            perc_env: 0.0,
            click_env: 0.0,
            click_rng: 0x1234_5678,
            drive: 0.0,
        }
    }

    pub fn set_key(&mut self, note: u8, active: bool) {
        if let Some(k) = self.active_keys.get_mut(usize::from(note)) {
            if *k == active {
                return;
            }
            let was_empty = self.held_count == 0;
            *k = active;
            if active {
                self.held_count += 1;
                // Percussion is single-trigger: fires when the first key goes down.
                if was_empty && self.perc_on {
                    self.perc_env = 1.0;
                }
                // Subtle mechanical busbar key-click on every key-down when any drawbar is out.
                if self.drawbars.iter().any(|&d| d > 0) {
                    self.click_env = 1.0;
                }
            } else {
                self.held_count = self.held_count.saturating_sub(1);
            }
        }
    }

    pub fn set_drawbar(&mut self, index: usize, position: u8) {
        if let Some(d) = self.drawbars.get_mut(index) {
            *d = position.min(8);
        }
    }

    /// Configure single-trigger harmonic percussion (`third`: 3rd harmonic vs 2nd; `fast`: short decay).
    pub fn set_percussion(&mut self, on: bool, third: bool, fast: bool) {
        self.perc_on = on;
        self.perc_third = third;
        self.perc_fast = fast;
        if !on {
            self.perc_env = 0.0;
        }
    }

    /// Set warm tube preamp overdrive (`0.0` = clean, `1.0` = saturated rock organ).
    pub fn set_drive(&mut self, drive: f32) {
        self.drive = drive.clamp(0.0, 1.0);
    }

    /// Wheel index for a key and drawbar, folded back by octaves at both ends of the generator.
    pub fn wheel_for(note: u8, drawbar: usize) -> usize {
        let mut w = i16::from(note) + DRAWBAR_OFFSETS[drawbar % DRAWBARS] - WHEEL0_MIDI;
        while w < 0 {
            w += 12;
        }
        while w >= TONEWHEELS as i16 {
            w -= 12;
        }
        w as usize
    }

    pub fn process_sample(&mut self) -> f32 {
        for (p, inc) in self.phases.iter_mut().zip(self.increments.iter()) {
            *p += *inc;
            if *p >= TAU {
                *p -= TAU;
            }
        }
        if self.held_count == 0 {
            self.perc_env = 0.0;
            self.click_env = 0.0;
            return 0.0;
        }
        let perc_bar = if self.perc_third { 4 } else { 3 };
        let mut mix = 0.0f32;
        for note in LOWEST_KEY..LOWEST_KEY + 61 {
            if !self.active_keys[usize::from(note)] {
                continue;
            }
            for (bar, &level) in self.drawbars.iter().enumerate() {
                if level > 0 {
                    mix += self.phases[Self::wheel_for(note, bar)].sin() * f32::from(level) / 8.0
                        * 0.05;
                }
            }
            if self.perc_env > 1e-4 {
                mix += self.phases[Self::wheel_for(note, perc_bar)].sin() * self.perc_env * 0.06;
            }
        }
        if self.perc_env > 0.0 {
            let tau_s = if self.perc_fast { 0.18 } else { 0.45 };
            self.perc_env *= (-1.0 / (tau_s * self.sample_rate)).exp();
            if self.perc_env < 1e-5 {
                self.perc_env = 0.0;
            }
        }
        if self.click_env > 0.0 {
            self.click_rng = self
                .click_rng
                .wrapping_mul(1_664_525)
                .wrapping_add(1_013_904_223);
            let noise = ((self.click_rng >> 8) as f32 / 8_388_608.0) - 1.0;
            mix += noise * self.click_env * 0.015;
            self.click_env *= (-1.0 / (0.0025 * self.sample_rate)).exp();
            if self.click_env < 1e-4 {
                self.click_env = 0.0;
            }
        }
        if self.drive > 1e-4 {
            let d = self.drive;
            let bias = 0.08 * d;
            let g = 1.0 + d * 6.0;
            mix = ((mix * g + bias).tanh() - bias.tanh()) / (1.0 + d * 1.6);
        }
        mix
    }
}

const ROTOR_DELAY_LEN: usize = 256;

/// Two-way crossover dual-rotor speaker cabinet (800 Hz horn/drum split, independent mechanical
/// inertia, amplitude modulation, and stereo Doppler pitch-shift delay lines). Zero allocations.
#[derive(Debug, Clone)]
pub struct DualRotorCabinet {
    horn_phase: f32,
    horn_hz: f32,
    horn_target_hz: f32,
    drum_phase: f32,
    drum_hz: f32,
    drum_target_hz: f32,
    xover_lp: f32,
    horn_buf: [f32; ROTOR_DELAY_LEN],
    drum_buf: [f32; ROTOR_DELAY_LEN],
    write_idx: usize,
}

impl Default for DualRotorCabinet {
    fn default() -> Self {
        Self {
            horn_phase: 0.0,
            horn_hz: 0.8,
            horn_target_hz: 0.8,
            drum_phase: 0.0,
            drum_hz: 0.7,
            drum_target_hz: 0.7,
            xover_lp: 0.0,
            horn_buf: [0.0; ROTOR_DELAY_LEN],
            drum_buf: [0.0; ROTOR_DELAY_LEN],
            write_idx: 0,
        }
    }
}

impl DualRotorCabinet {
    pub fn set_fast(&mut self, fast: bool) {
        (self.horn_target_hz, self.drum_target_hz) = if fast { (6.8, 5.8) } else { (0.8, 0.7) };
    }

    pub fn rotor_speeds_hz(&self) -> (f32, f32) {
        (self.horn_hz, self.drum_hz)
    }

    #[inline]
    fn read_delay(buf: &[f32; ROTOR_DELAY_LEN], write_idx: usize, delay_samples: f32) -> f32 {
        let d = delay_samples.clamp(1.0, (ROTOR_DELAY_LEN - 2) as f32);
        let read = (write_idx as f32 - d).rem_euclid(ROTOR_DELAY_LEN as f32);
        let whole = read as usize;
        // Rounding can lift a position just below zero to the full length.
        let i0 = whole % ROTOR_DELAY_LEN;
        let i1 = (i0 + 1) % ROTOR_DELAY_LEN;
        let frac = read - whole as f32;
        buf[i0] + (buf[i1] - buf[i0]) * frac
    }

    /// Process one mono sample through the 800 Hz crossover and dual Doppler rotors, returning `(L, R)`.
    pub fn process_sample(&mut self, input: f32, sample_rate: f32) -> (f32, f32) {
        let sr = sample_rate.max(8_000.0);
        // Sample-rate-independent mechanical inertia: horn spins up ~3x faster than the heavy drum.
        let horn_alpha = 1.0 - (-1.0 / (0.65 * sr)).exp();
        let drum_alpha = 1.0 - (-1.0 / (2.00 * sr)).exp();
        self.horn_hz += (self.horn_target_hz - self.horn_hz) * horn_alpha;
        self.drum_hz += (self.drum_target_hz - self.drum_hz) * drum_alpha;
        self.horn_phase = (self.horn_phase + TAU * self.horn_hz / sr) % TAU;
        self.drum_phase = (self.drum_phase + TAU * self.drum_hz / sr) % TAU;

        // 800 Hz 1-pole complementary crossover: low -> bass drum, high -> treble horn.
        let xover_alpha = 1.0 - (-TAU * 800.0 / sr).exp();
        self.xover_lp += xover_alpha * (input - self.xover_lp);
        if self.xover_lp.abs() < 1e-20 {
            self.xover_lp = 0.0;
        }
        let low = self.xover_lp;
        let high = input - low;

        self.horn_buf[self.write_idx] = high;
        self.drum_buf[self.write_idx] = low;

        // Modulated Doppler delay lines (L and R opposite microphones: +/- sin(phase)).
        // Horn: ~0.55 ms max excursion (~17 cm radius); drum: ~0.35 ms max excursion.
        let horn_base = 0.0012 * sr;
        let horn_mod = 0.00055 * sr * self.horn_phase.sin();
        let drum_base = 0.0010 * sr;
        let drum_mod = 0.00035 * sr * self.drum_phase.sin();

        let h_l = Self::read_delay(&self.horn_buf, self.write_idx, horn_base + horn_mod);
        let h_r = Self::read_delay(&self.horn_buf, self.write_idx, horn_base - horn_mod);
        let d_l = Self::read_delay(&self.drum_buf, self.write_idx, drum_base + drum_mod);
        let d_r = Self::read_delay(&self.drum_buf, self.write_idx, drum_base - drum_mod);

        self.write_idx = (self.write_idx + 1) % ROTOR_DELAY_LEN;

        // Directional amplitude modulation (cos is 90 deg from Doppler velocity sin).
        let h_amp_l = 0.75 + 0.25 * self.horn_phase.cos();
        let h_amp_r = 0.75 - 0.25 * self.horn_phase.cos();
        let d_amp_l = 0.80 + 0.20 * self.drum_phase.cos();
        let d_amp_r = 0.80 - 0.20 * self.drum_phase.cos();

        let flush = |v: f32| if v.abs() < 1e-20 { 0.0 } else { v };
        (
            flush(h_l * h_amp_l + d_l * d_amp_l),
            flush(h_r * h_amp_r + d_r * d_amp_r),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A read position a hair below zero wraps to the full length in `f32`, one past the end.
    #[test]
    fn a_rotor_reads_inside_its_buffer_at_every_position() {
        let buf = [0.5f32; ROTOR_DELAY_LEN];
        for write_idx in 0..ROTOR_DELAY_LEN {
            let at = write_idx as f32;
            for delay in [at.next_down(), at, at.next_up(), 1.0, 300.0] {
                let v = DualRotorCabinet::read_delay(&buf, write_idx, delay);
                assert!((v - 0.5).abs() < 1e-6, "{write_idx} {delay}: {v}");
            }
        }
    }

    #[test]
    fn windchest_sags_under_load_and_recovers() {
        let mut w = WindchestModel {
            active_pipe_count: 50,
            ..Default::default()
        };
        let mut p = 1.0;
        for _ in 0..2_000 {
            p = w.process_frame(48_000.0);
        }
        assert!((p - 0.9).abs() < 0.002, "pressure under load was {p}");
        w.active_pipe_count = 0;
        for _ in 0..2_000 {
            p = w.process_frame(48_000.0);
        }
        assert!((p - 1.0).abs() < 0.002);
    }

    #[test]
    fn tonewheel_gear_ratios_hit_exact_440_and_authentic_detuning() {
        // Wheel 45 = MIDI 69 (A4): exact 440.0 Hz.
        assert!((tonewheel_frequency_hz(45) - 440.0).abs() < 1e-9);
        // Wheel 36 = MIDI 60 (C4): 20 * (85/104) * 16 = 261.5385 Hz (~-0.58 cents from ET).
        assert!((tonewheel_frequency_hz(36) - 261.538_461_5).abs() < 1e-4);
    }

    #[test]
    fn tonewheel_is_silent_without_keys_and_sounds_with_one() {
        let mut t = TonewheelEngine::new(48_000.0);
        assert!((0..480).all(|_| t.process_sample() == 0.0));
        t.set_key(60, true);
        let peak = (0..4_800)
            .map(|_| t.process_sample().abs())
            .fold(0.0f32, f32::max);
        assert!(peak > 0.01);
        t.set_key(60, false);
        assert_eq!(t.process_sample(), 0.0);
    }

    #[test]
    fn drawbar_wheels_fold_back_inside_the_generator() {
        assert_eq!(TonewheelEngine::wheel_for(36, 0), 0);
        assert_eq!(TonewheelEngine::wheel_for(36, 2), 12);
        for note in LOWEST_KEY..LOWEST_KEY + 61 {
            for bar in 0..DRAWBARS {
                assert!(TonewheelEngine::wheel_for(note, bar) < TONEWHEELS);
            }
        }
        assert_eq!(TonewheelEngine::wheel_for(96, 8), 96 + 36 - 24 - 24);
    }

    #[test]
    fn rotors_accelerate_at_different_rates_and_produce_stereo_doppler() {
        let sr = 48_000.0;
        let mut c = DualRotorCabinet::default();
        c.set_fast(true);
        for _ in 0..48_000 {
            c.process_sample(0.0, sr);
        }
        let (horn, drum) = c.rotor_speeds_hz();
        assert!(horn > 5.0 && drum > 2.5 && horn > drum);

        // Feed a 2 kHz treble sine through the fast horn and verify stereo Doppler phase/time difference.
        let mut max_diff = 0.0f32;
        for i in 0..4_800 {
            let x = (TAU * 2_000.0 * i as f32 / sr).sin();
            let (l, r) = c.process_sample(x, sr);
            max_diff = max_diff.max((l - r).abs());
        }
        assert!(
            max_diff > 0.3,
            "expected strong stereo Doppler spread, got {max_diff}"
        );
    }
}
