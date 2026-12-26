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

/// Scanner vibrato and chorus settings of a tonewheel organ.
///
/// Models the classic 18-stage LC ladder delay line (~1.0 ms total delay) scanned by a
/// synchronous capacitive rotor at 412.5 RPM (6.875 Hz; Hammond service manuals and
/// Stefan Vorkoetter / Juergen Haible published LC line-box analyses):
/// - `V1` / `V2` / `V3`: vibrato only (100% wet), sweeping peak delay excursions of
///   0.161 ms (+/-12 cents), 0.269 ms (+/-20 cents), and 0.378 ms (+/-28 cents) around a
///   0.50 ms midpoint (`delta_f / f = 2 * pi * f_lfo * A`).
/// - `C1` / `C2` / `C3`: same three depths blended 50/50 with the dry signal for chorus.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Vibrato {
    #[default]
    Off,
    V1,
    V2,
    V3,
    C1,
    C2,
    C3,
}

impl Vibrato {
    /// Every setting in stepped-parameter order (`0..=6`).
    pub const ALL: [Self; 7] = [
        Self::Off,
        Self::V1,
        Self::V2,
        Self::V3,
        Self::C1,
        Self::C2,
        Self::C3,
    ];

    /// Lowercase identifier for CLI, MCP, and saved state.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::V1 => "v1",
            Self::V2 => "v2",
            Self::V3 => "v3",
            Self::C1 => "c1",
            Self::C2 => "c2",
            Self::C3 => "c3",
        }
    }

    /// Short display label for UI controls and CLAP parameter formatting.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::V1 => "V1",
            Self::V2 => "V2",
            Self::V3 => "V3",
            Self::C1 => "C1",
            Self::C2 => "C2",
            Self::C3 => "C3",
        }
    }

    /// Parse a case-insensitive mode name (`off`, `v1`..`v3`, `c1`..`c3`).
    pub fn parse(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "off" => Some(Self::Off),
            "v1" => Some(Self::V1),
            "v2" => Some(Self::V2),
            "v3" => Some(Self::V3),
            "c1" => Some(Self::C1),
            "c2" => Some(Self::C2),
            "c3" => Some(Self::C3),
            _ => None,
        }
    }

    /// Stepped index (`0..=6`) for automatable parameters.
    pub const fn to_index(self) -> u8 {
        match self {
            Self::Off => 0,
            Self::V1 => 1,
            Self::V2 => 2,
            Self::V3 => 3,
            Self::C1 => 4,
            Self::C2 => 5,
            Self::C3 => 6,
        }
    }

    /// Convert a stepped index (`0..=6`, clamped) to a [`Vibrato`] setting.
    pub const fn from_index(index: u8) -> Self {
        match index {
            0 => Self::Off,
            1 => Self::V1,
            2 => Self::V2,
            3 => Self::V3,
            4 => Self::C1,
            5 => Self::C2,
            _ => Self::C3,
        }
    }

    /// Peak delay modulation excursion in seconds (`A` in `d(t) = d_mid + A * sin(2*pi*f*t)`).
    pub const fn depth_seconds(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::V1 | Self::C1 => 0.000_161,
            Self::V2 | Self::C2 => 0.000_269,
            Self::V3 | Self::C3 => 0.000_378,
        }
    }

    /// Wet mix (`0.0` = bypassed, `1.0` = pure vibrato, `0.5` = 50/50 chorus).
    pub const fn wet_mix(self) -> f32 {
        match self {
            Self::Off => 0.0,
            Self::V1 | Self::V2 | Self::V3 => 1.0,
            Self::C1 | Self::C2 | Self::C3 => 0.5,
        }
    }
}

/// Scanner LFO frequency in Hz (412.5 RPM synchronous rotor = 6.875 Hz).
pub const VIBRATO_RATE_HZ: f32 = 6.875;
/// Center delay of the LC ladder model in seconds (0.50 ms; sweeps stay inside 0.12..0.88 ms).
const VIBRATO_CENTER_DELAY_S: f32 = 0.000_500;
/// Fixed ring-buffer length for the fractional delay line (512 samples = 2.66 ms at 192 kHz).
const VIBRATO_DELAY_LEN: usize = 512;
/// Mode-switch smoothing ramp duration in seconds (~10 ms, prevents clicks on switch).
const VIBRATO_RAMP_S: f32 = 0.010;

/// 91 free-running sine generators using mechanical gear-ratio pitches, mixed through nine
/// drawbars, with single-trigger 2nd/3rd harmonic percussion, key-click, scanner vibrato/chorus,
/// and warm tube drive.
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
    vibrato: Vibrato,
    vib_buf: [f32; VIBRATO_DELAY_LEN],
    vib_write: usize,
    vib_phase: f32,
    vib_depth_s: f32,
    vib_wet: f32,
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
            vibrato: Vibrato::Off,
            vib_buf: [0.0; VIBRATO_DELAY_LEN],
            vib_write: 0,
            vib_phase: 0.0,
            vib_depth_s: 0.0,
            vib_wet: 0.0,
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

    /// Select scanner vibrato / chorus mode (`Off`, `V1`..`V3`, `C1`..`C3`).
    /// Depth and wet mix ramp smoothly over ~10 ms so switching mid-note does not click.
    pub fn set_vibrato(&mut self, mode: Vibrato) {
        self.vibrato = mode;
    }

    /// Current scanner vibrato / chorus setting.
    pub const fn vibrato(&self) -> Vibrato {
        self.vibrato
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
            self.vib_buf[self.vib_write] = 0.0;
            self.vib_write = (self.vib_write + 1) & (VIBRATO_DELAY_LEN - 1);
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
        // Scanner vibrato / chorus: after drawbar mix, before tube preamp drive.
        self.vib_buf[self.vib_write] = mix;
        let target_depth = self.vibrato.depth_seconds();
        let target_wet = self.vibrato.wet_mix();
        let ramp_samples = (VIBRATO_RAMP_S * self.sample_rate).max(1.0);
        let wet_step = 1.0 / ramp_samples;
        let depth_step = Vibrato::V3.depth_seconds() / ramp_samples;
        if (self.vib_wet - target_wet).abs() <= wet_step {
            self.vib_wet = target_wet;
        } else if self.vib_wet < target_wet {
            self.vib_wet += wet_step;
        } else {
            self.vib_wet -= wet_step;
        }
        if (self.vib_depth_s - target_depth).abs() <= depth_step {
            self.vib_depth_s = target_depth;
        } else if self.vib_depth_s < target_depth {
            self.vib_depth_s += depth_step;
        } else {
            self.vib_depth_s -= depth_step;
        }
        self.vib_phase += TAU * VIBRATO_RATE_HZ / self.sample_rate;
        if self.vib_phase >= TAU {
            self.vib_phase -= TAU;
        }
        if self.vib_wet > 0.0 {
            let delay_s =
                (VIBRATO_CENTER_DELAY_S + self.vib_depth_s * self.vib_phase.sin()).max(0.0);
            let max_delay = (VIBRATO_DELAY_LEN - 2) as f32;
            let delay_samples = (delay_s * self.sample_rate).clamp(0.0, max_delay);
            let d_int = delay_samples as usize;
            let frac = delay_samples - d_int as f32;
            let mask = VIBRATO_DELAY_LEN - 1;
            let i0 = (self.vib_write.wrapping_sub(d_int)) & mask;
            let i1 = (self.vib_write.wrapping_sub(d_int + 1)) & mask;
            let delayed = self.vib_buf[i0] + (self.vib_buf[i1] - self.vib_buf[i0]) * frac;
            mix = mix * (1.0 - self.vib_wet) + delayed * self.vib_wet;
        }
        self.vib_write = (self.vib_write + 1) & (VIBRATO_DELAY_LEN - 1);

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

    #[test]
    fn tonewheel_vibrato_off_is_bit_identical_to_bypass() {
        // Render 1 s with Vibrato::Off and compare sample-for-sample against the exact
        // pre-vibrato drawbar+click equations (no delay line, no wet mix).
        let sr = 48_000.0f32;
        let mut t = TonewheelEngine::new(sr);
        t.set_vibrato(Vibrato::Off);
        t.set_key(60, true);

        let mut phases = [0.0f32; TONEWHEELS];
        let mut increments = [0.0f32; TONEWHEELS];
        for (i, inc) in increments.iter_mut().enumerate() {
            *inc = TAU * (tonewheel_frequency_hz(i) as f32) / sr;
        }
        let drawbars = [8u8, 8, 8, 0, 0, 0, 0, 0, 0];
        let mut click_env = 1.0f32;
        let mut click_rng = 0x1234_5678u32;

        for i in 0..48_000 {
            for (p, inc) in phases.iter_mut().zip(increments.iter()) {
                *p += *inc;
                if *p >= TAU {
                    *p -= TAU;
                }
            }
            let mut expected = 0.0f32;
            for (bar, &level) in drawbars.iter().enumerate() {
                if level > 0 {
                    expected +=
                        phases[TonewheelEngine::wheel_for(60, bar)].sin() * f32::from(level) / 8.0
                            * 0.05;
                }
            }
            if click_env > 0.0 {
                click_rng = click_rng
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                let noise = ((click_rng >> 8) as f32 / 8_388_608.0) - 1.0;
                expected += noise * click_env * 0.015;
                click_env *= (-1.0 / (0.0025 * sr)).exp();
                if click_env < 1e-4 {
                    click_env = 0.0;
                }
            }
            let got = t.process_sample();
            assert_eq!(
                got.to_bits(),
                expected.to_bits(),
                "sample {i} differed: got {got}, expected {expected}"
            );
        }
    }

    #[test]
    fn tonewheel_vibrato_v3_and_v1_modulate_frequency_at_scanner_rate() {
        let sr = 48_000.0f32;
        let measure_swing_and_rate = |mode: Vibrato| -> (f32, f32) {
            let mut t = TonewheelEngine::new(sr);
            for b in 0..DRAWBARS {
                t.set_drawbar(b, if b == 2 { 8 } else { 0 }); // 8' drawbar only -> pure 440 Hz on A4
            }
            t.set_vibrato(mode);
            t.set_key(69, true);
            // Settle past click (2.5 ms) and mode ramp (10 ms).
            for _ in 0..4_800 {
                t.process_sample();
            }
            // Collect rising zero crossings over 1.0 s.
            let mut prev = t.process_sample();
            let mut crossings = Vec::new();
            for i in 1..48_000usize {
                let cur = t.process_sample();
                if prev <= 0.0 && cur > 0.0 {
                    let frac = -prev / (cur - prev);
                    crossings.push((i as f32 - 1.0) + frac);
                }
                prev = cur;
            }
            let mut freqs = Vec::with_capacity(crossings.len().saturating_sub(1));
            let mut times = Vec::with_capacity(crossings.len().saturating_sub(1));
            for w in crossings.windows(2) {
                let period = w[1] - w[0];
                freqs.push(sr / period);
                times.push(0.5 * (w[0] + w[1]) / sr);
            }
            let f_min = freqs.iter().copied().fold(f32::INFINITY, f32::min);
            let f_max = freqs.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            let swing_ratio = 0.5 * (f_max - f_min) / 440.0;

            // Count upward crossings of the carrier (440 Hz) to measure the LFO rate.
            let mut lfo_up = Vec::new();
            for i in 1..freqs.len() {
                if freqs[i - 1] <= 440.0 && freqs[i] > 440.0 {
                    lfo_up.push(times[i]);
                }
            }
            let lfo_hz = if lfo_up.len() >= 2 {
                let span = lfo_up[lfo_up.len() - 1] - lfo_up[0];
                (lfo_up.len() - 1) as f32 / span
            } else {
                0.0
            };
            (swing_ratio, lfo_hz)
        };

        let (v3_swing, v3_rate) = measure_swing_and_rate(Vibrato::V3);
        let (v1_swing, _) = measure_swing_and_rate(Vibrato::V1);
        let expected_v3 = TAU * VIBRATO_RATE_HZ * Vibrato::V3.depth_seconds();

        assert!(
            (v3_swing - expected_v3).abs() / expected_v3 < 0.10,
            "V3 frequency swing ratio {v3_swing:.5} not within 10% of expected {expected_v3:.5}"
        );
        assert!(
            (v3_rate - VIBRATO_RATE_HZ).abs() / VIBRATO_RATE_HZ < 0.10,
            "V3 LFO rate {v3_rate:.3} Hz not within 10% of {VIBRATO_RATE_HZ} Hz"
        );
        assert!(
            v1_swing < v3_swing * 0.65 && v1_swing > 0.002,
            "expected V1 swing ({v1_swing:.5}) smaller than V3 ({v3_swing:.5})"
        );
    }

    #[test]
    fn tonewheel_chorus_c3_produces_amplitude_beating_unlike_v3() {
        let sr = 48_000.0f32;
        let env_variance = |mode: Vibrato| -> f32 {
            let mut t = TonewheelEngine::new(sr);
            for b in 0..DRAWBARS {
                t.set_drawbar(b, if b == 2 { 8 } else { 0 });
            }
            t.set_vibrato(mode);
            t.set_key(69, true);
            for _ in 0..4_800 {
                t.process_sample();
            }
            // RMS over 10 ms windows across 1 s.
            let win = 480usize;
            let mut rms = Vec::new();
            for _ in 0..100 {
                let mut sum_sq = 0.0f32;
                for _ in 0..win {
                    let s = t.process_sample();
                    sum_sq += s * s;
                }
                rms.push((sum_sq / win as f32).sqrt());
            }
            let mean = rms.iter().sum::<f32>() / rms.len() as f32;
            rms.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / rms.len() as f32
        };

        let var_v3 = env_variance(Vibrato::V3);
        let var_c3 = env_variance(Vibrato::C3);
        assert!(
            var_c3 > var_v3 * 20.0 && var_c3 > 1e-6,
            "expected C3 chorus envelope variance ({var_c3:.2e}) far above V3 ({var_v3:.2e})"
        );
    }

    #[test]
    fn tonewheel_vibrato_mode_switch_mid_note_has_no_click() {
        let sr = 48_000.0f32;
        let mut t = TonewheelEngine::new(sr);
        for b in 0..DRAWBARS {
            t.set_drawbar(b, if b == 2 { 8 } else { 0 }); // amplitude 0.05 at 440 Hz
        }
        t.set_key(69, true);
        for _ in 0..4_800 {
            t.process_sample();
        }
        // Max natural step of a 0.05-amplitude 440 Hz sine at 48 kHz is 0.05 * 2*pi*440/48000 = 0.00288.
        // With ramp over 10 ms (480 samples) and max phase shift, a smooth transition stays well
        // under 0.015 (a click/hard switch between dry and 0.5 ms delayed wave can jump by ~0.09).
        let max_allowed_step = 0.015f32;
        let mut prev = t.process_sample();
        let mut worst = 0.0f32;
        for mode in [Vibrato::V3, Vibrato::C3, Vibrato::V1, Vibrato::Off] {
            t.set_vibrato(mode);
            for _ in 0..2_400 {
                let cur = t.process_sample();
                worst = worst.max((cur - prev).abs());
                prev = cur;
            }
        }
        assert!(
            worst < max_allowed_step,
            "mode switch produced step {worst:.5} >= {max_allowed_step}"
        );
    }
}
