//! DSP building blocks. Seeded from Module 2 of the OrganCraft planning doc (2026-12-02).
//!
//! Rules for everything in this crate (AGENTS.md): no heap allocation, no locks and no system
//! calls in any `process_*` function. All state is fixed-size and owned by the caller.
//!
//! Status: these are first-order models. The windchest is a one-pole pressure follower, the
//! tonewheel generator uses equal-tempered wheel pitches (the real gear-ratio table is Planned)
//! and the rotary cabinet is amplitude-only (Doppler is Planned). The sampled pipe voices
//! are in [`sampler`].
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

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
        let target = self.base_pressure - self.active_pipe_count as f32 * self.droop_per_pipe;
        self.current_pressure += (target - self.current_pressure) * 0.01;
        let modulation = if self.tremulant_active {
            self.tremulant_phase += TAU * self.tremulant_rate_hz / sample_rate;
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

/// 91 free-running sine generators mixed through nine drawbars.
#[derive(Debug, Clone)]
pub struct TonewheelEngine {
    phases: [f32; TONEWHEELS],
    increments: [f32; TONEWHEELS],
    drawbars: [u8; DRAWBARS],
    active_keys: [bool; 128],
}

impl TonewheelEngine {
    pub fn new(sample_rate: f32) -> Self {
        let mut increments = [0.0f32; TONEWHEELS];
        for (i, inc) in increments.iter_mut().enumerate() {
            let midi = f32::from(WHEEL0_MIDI) + i as f32;
            let hz = 440.0 * ((midi - 69.0) / 12.0).exp2();
            *inc = TAU * hz / sample_rate;
        }
        Self {
            phases: [0.0; TONEWHEELS],
            increments,
            drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            active_keys: [false; 128],
        }
    }

    pub fn set_key(&mut self, note: u8, active: bool) {
        if let Some(k) = self.active_keys.get_mut(usize::from(note)) {
            *k = active;
        }
    }

    pub fn set_drawbar(&mut self, index: usize, position: u8) {
        if let Some(d) = self.drawbars.get_mut(index) {
            *d = position.min(8);
        }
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
        }
        mix
    }
}

/// Two-rotor speaker cabinet: horn and drum with separate inertia. Amplitude modulation only.
#[derive(Debug, Clone)]
pub struct DualRotorCabinet {
    horn_phase: f32,
    horn_hz: f32,
    horn_target_hz: f32,
    drum_phase: f32,
    drum_hz: f32,
    drum_target_hz: f32,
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
        }
    }
}

impl DualRotorCabinet {
    pub fn set_fast(&mut self, fast: bool) {
        (self.horn_target_hz, self.drum_target_hz) = if fast { (7.0, 6.0) } else { (0.8, 0.7) };
    }

    pub fn rotor_speeds_hz(&self) -> (f32, f32) {
        (self.horn_hz, self.drum_hz)
    }

    /// Returns (left, right).
    pub fn process_sample(&mut self, input: f32, sample_rate: f32) -> (f32, f32) {
        self.horn_hz += (self.horn_target_hz - self.horn_hz) * 0.0001;
        self.drum_hz += (self.drum_target_hz - self.drum_hz) * 0.00005;
        self.horn_phase = (self.horn_phase + TAU * self.horn_hz / sample_rate) % TAU;
        self.drum_phase = (self.drum_phase + TAU * self.drum_hz / sample_rate) % TAU;
        let m = self.horn_phase.sin() * 0.3 + self.drum_phase.cos() * 0.4;
        (input * (1.0 + m) * 0.5, input * (1.0 - m) * 0.5)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!((p - 0.9).abs() < 0.001, "pressure under load was {p}");
        w.active_pipe_count = 0;
        for _ in 0..2_000 {
            p = w.process_frame(48_000.0);
        }
        assert!((p - 1.0).abs() < 0.001);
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
    fn rotors_accelerate_at_different_rates() {
        let mut c = DualRotorCabinet::default();
        c.set_fast(true);
        for _ in 0..20_000 {
            c.process_sample(1.0, 48_000.0);
        }
        let (horn, drum) = c.rotor_speeds_hz();
        assert!(horn > 5.0 && drum > 3.0 && horn > drum);
    }
}
