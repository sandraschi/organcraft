//! Capture framework for sampling a real organ. Seeded from Module 3 of the OrganCraft
//! planning doc (2026-12-02): a `KeyActuator` abstraction (a person following prompts, or a
//! robot) and keybed calibration by interpolating between taught waypoints.
//!
//! Three actuator tiers, cheapest first: a person following prompts, a DIY "keyboard hat" of
//! soft plungers that sits on the manual, and a robot arm (Nori A3 or saschirob).
//!
//! Status: the human actuator, the capture plan, the calibration maths and the plunger hat's
//! line protocol are real and tested against an in-memory writer. No hat firmware exists yet
//! and the protocol has never driven hardware. The robot actuator has no transport yet and
//! says so with `not_implemented`. Microphone recording is Planned.
//!
//! [`ledger`] keeps the sample set's progress across visits: blocks (a rank over a range of
//! notes), their takes and verdicts, and the stage each block has reached.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use serde::{Deserialize, Serialize};

pub mod ledger;

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CaptureError {
    #[error("not_implemented: {0}")]
    NotImplemented(&'static str),
    #[error("note {note} is outside this actuator's reach ({first} to {last})")]
    OutOfReach { note: u8, first: u8, last: u8 },
    #[error("actuator link failed: {0}")]
    Link(String),
    #[error("invalid capture plan: {0}")]
    InvalidPlan(&'static str),
    #[error("sample set: {0}")]
    Ledger(String),
}

/// How the keys get pressed during a capture session, cheapest first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActuatorTier {
    /// A person at the console following prompts. Needs nothing but patience.
    Human,
    /// A DIY frame of soft-tipped plungers resting on the keys, one per key in reach.
    PlungerHat,
    /// A robot arm taught a few key positions, interpolating the rest.
    RobotArm,
}

/// Robot arms the capture session knows by name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RobotProfile {
    NoriA3,
    Saschirob,
}

/// Something that can press and release a key on the instrument being sampled.
pub trait KeyActuator {
    fn press_key(&mut self, note: u8, velocity: u8) -> Result<(), CaptureError>;
    fn release_key(&mut self, note: u8) -> Result<(), CaptureError>;
}

/// A person at the console. Each action becomes a prompt line the UI or CLI shows.
#[derive(Debug, Default, Clone)]
pub struct HumanMetronomeActuator {
    pub prompts: Vec<String>,
}

impl KeyActuator for HumanMetronomeActuator {
    fn press_key(&mut self, note: u8, _velocity: u8) -> Result<(), CaptureError> {
        self.prompts.push(format!("PRESS note {note}"));
        Ok(())
    }

    fn release_key(&mut self, note: u8) -> Result<(), CaptureError> {
        self.prompts.push(format!("RELEASE note {note}"));
        Ok(())
    }
}

/// The plunger hat: a frame over the keys with one soft plunger per key, driven over any byte
/// link (normally a serial port). Protocol, one ASCII line per action: `P<n>` presses plunger
/// `n`, `R<n>` releases it, where `n` counts from 0 at `first_note`. `A` releases everything.
#[derive(Debug)]
pub struct PlungerHat<W: std::io::Write> {
    link: W,
    first_note: u8,
    plungers: u8,
}

impl<W: std::io::Write> PlungerHat<W> {
    pub fn new(link: W, first_note: u8, plungers: u8) -> Self {
        Self {
            link,
            first_note,
            plungers,
        }
    }

    fn send(&mut self, line: &str) -> Result<(), CaptureError> {
        self.link
            .write_all(line.as_bytes())
            .and_then(|()| self.link.flush())
            .map_err(|e| CaptureError::Link(e.to_string()))
    }

    fn index(&self, note: u8) -> Result<u8, CaptureError> {
        let last = self
            .first_note
            .saturating_add(self.plungers.saturating_sub(1));
        if self.plungers == 0 || note < self.first_note || note > last {
            return Err(CaptureError::OutOfReach {
                note,
                first: self.first_note,
                last,
            });
        }
        Ok(note - self.first_note)
    }

    /// Lift every plunger. Call this before moving the hat or on any error.
    pub fn release_all(&mut self) -> Result<(), CaptureError> {
        self.send("A\n")
    }

    pub fn into_link(self) -> W {
        self.link
    }
}

impl<W: std::io::Write> KeyActuator for PlungerHat<W> {
    fn press_key(&mut self, note: u8, _velocity: u8) -> Result<(), CaptureError> {
        let n = self.index(note)?;
        self.send(&format!("P{n}\n"))
    }

    fn release_key(&mut self, note: u8) -> Result<(), CaptureError> {
        let n = self.index(note)?;
        self.send(&format!("R{n}\n"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyAction {
    Press,
    Release,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureStep {
    pub at_ms: u64,
    pub note: u8,
    pub action: KeyAction,
}

/// One stop's worth of key presses: every note held long enough to find a loop, then silence
/// long enough to record the room's release tail, repeated `takes` times.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturePlan {
    pub first_note: u8,
    pub last_note: u8,
    pub hold_ms: u64,
    pub tail_ms: u64,
    pub takes: u8,
}

impl CapturePlan {
    pub fn validate(&self) -> Result<(), CaptureError> {
        if self.first_note > self.last_note || self.last_note > 127 {
            return Err(CaptureError::InvalidPlan(
                "first_note must not exceed last_note (0 to 127)",
            ));
        }
        if self.hold_ms == 0 || self.takes == 0 {
            return Err(CaptureError::InvalidPlan(
                "hold_ms and takes must be at least 1",
            ));
        }
        Ok(())
    }

    pub fn steps(&self) -> Result<Vec<CaptureStep>, CaptureError> {
        self.validate()?;
        let mut steps = Vec::new();
        let mut t = 0u64;
        for _ in 0..self.takes {
            for note in self.first_note..=self.last_note {
                steps.push(CaptureStep {
                    at_ms: t,
                    note,
                    action: KeyAction::Press,
                });
                steps.push(CaptureStep {
                    at_ms: t + self.hold_ms,
                    note,
                    action: KeyAction::Release,
                });
                t += self.hold_ms + self.tail_ms;
            }
        }
        Ok(steps)
    }

    pub fn total_ms(&self) -> u64 {
        let notes = u64::from(self.last_note.saturating_sub(self.first_note)) + 1;
        notes * u64::from(self.takes) * (self.hold_ms + self.tail_ms)
    }

    /// Drive an actuator through the plan. `wait_ms` is called with each gap, so a caller can
    /// sleep, or a test can record the gaps. Stops at the first actuator error.
    pub fn run(
        &self,
        actuator: &mut dyn KeyActuator,
        mut wait_ms: impl FnMut(u64),
    ) -> Result<usize, CaptureError> {
        let steps = self.steps()?;
        let mut now = 0u64;
        for step in &steps {
            if step.at_ms > now {
                wait_ms(step.at_ms - now);
                now = step.at_ms;
            }
            match step.action {
                KeyAction::Press => actuator.press_key(step.note, 100)?,
                KeyAction::Release => actuator.release_key(step.note)?,
            }
        }
        wait_ms(self.tail_ms);
        Ok(steps.len())
    }
}

/// A robot arm reached over MCP (Nori A3 or saschirob). Transport is Planned.
#[derive(Debug, Clone)]
pub struct McpRobotActuator {
    pub profile: RobotProfile,
    pub robot_ip: String,
}

impl KeyActuator for McpRobotActuator {
    fn press_key(&mut self, _note: u8, _velocity: u8) -> Result<(), CaptureError> {
        Err(CaptureError::NotImplemented("robot actuator transport"))
    }

    fn release_key(&mut self, _note: u8) -> Result<(), CaptureError> {
        Err(CaptureError::NotImplemented("robot actuator transport"))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Point3Mm {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct KeyWaypoint {
    pub midi_note: u8,
    pub target_pos: Point3Mm,
    pub press_depth_mm: f32,
}

/// Taught key positions; every other key is interpolated between its neighbours.
#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub struct KeybedCalibration {
    pub waypoints: Vec<KeyWaypoint>,
}

impl KeybedCalibration {
    /// Nominal spacing of adjacent semitones on a standard manual, used as a sanity check.
    pub fn semitone_pitch_mm() -> f32 {
        13.5
    }

    pub fn interpolate_position(&self, note: u8) -> Option<Point3Mm> {
        let lower = self
            .waypoints
            .iter()
            .filter(|w| w.midi_note <= note)
            .max_by_key(|w| w.midi_note);
        let upper = self
            .waypoints
            .iter()
            .filter(|w| w.midi_note >= note)
            .min_by_key(|w| w.midi_note);
        match (lower, upper) {
            (Some(l), Some(u)) if l.midi_note == u.midi_note => Some(l.target_pos),
            (Some(l), Some(u)) => {
                let t = f32::from(note - l.midi_note) / f32::from(u.midi_note - l.midi_note);
                Some(Point3Mm {
                    x: l.target_pos.x + t * (u.target_pos.x - l.target_pos.x),
                    y: l.target_pos.y + t * (u.target_pos.y - l.target_pos.y),
                    z: l.target_pos.z + t * (u.target_pos.z - l.target_pos.z),
                })
            }
            (Some(w), None) | (None, Some(w)) => Some(w.target_pos),
            (None, None) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plunger_hat_speaks_its_line_protocol_and_refuses_keys_out_of_reach() {
        let mut hat = PlungerHat::new(Vec::new(), 36, 12);
        hat.press_key(36, 100).unwrap();
        hat.release_key(36).unwrap();
        hat.press_key(47, 100).unwrap();
        assert_eq!(
            hat.press_key(48, 100),
            Err(CaptureError::OutOfReach {
                note: 48,
                first: 36,
                last: 47
            })
        );
        hat.release_all().unwrap();
        assert_eq!(hat.into_link(), b"P0\nR0\nP11\nA\n");
    }

    #[test]
    fn capture_plan_times_every_note_and_drives_an_actuator() {
        let plan = CapturePlan {
            first_note: 60,
            last_note: 61,
            hold_ms: 4_000,
            tail_ms: 6_000,
            takes: 2,
        };
        let steps = plan.steps().unwrap();
        assert_eq!(steps.len(), 8);
        assert_eq!(
            (steps[1].at_ms, steps[1].action),
            (4_000, KeyAction::Release)
        );
        assert_eq!((steps[2].at_ms, steps[2].note), (10_000, 61));
        assert_eq!(plan.total_ms(), 40_000);
        let mut human = HumanMetronomeActuator::default();
        let mut waited = 0u64;
        assert_eq!(plan.run(&mut human, |ms| waited += ms).unwrap(), 8);
        assert_eq!(waited, plan.total_ms());
        assert_eq!(human.prompts.len(), 8);
        let bad = CapturePlan { takes: 0, ..plan };
        assert!(matches!(bad.steps(), Err(CaptureError::InvalidPlan(_))));
    }

    fn wp(note: u8, x: f32) -> KeyWaypoint {
        KeyWaypoint {
            midi_note: note,
            target_pos: Point3Mm {
                x,
                y: 100.0,
                z: 50.0,
            },
            press_depth_mm: 10.0,
        }
    }

    #[test]
    fn linear_waypoint_interpolation_and_pitch() {
        let calib = KeybedCalibration {
            waypoints: vec![wp(36, 0.0), wp(60, 240.0)],
        };
        let mid = calib.interpolate_position(48).unwrap();
        assert_eq!((mid.x, mid.y), (120.0, 100.0));
        assert_eq!(calib.interpolate_position(60).unwrap().x, 240.0);
        assert_eq!(calib.interpolate_position(72).unwrap().x, 240.0);
        assert_eq!(KeybedCalibration::default().interpolate_position(60), None);
        assert_eq!(KeybedCalibration::semitone_pitch_mm(), 13.5);
    }

    #[test]
    fn human_actuator_prompts_and_robot_is_honest() {
        let mut h = HumanMetronomeActuator::default();
        h.press_key(60, 100).unwrap();
        h.release_key(60).unwrap();
        assert_eq!(h.prompts, vec!["PRESS note 60", "RELEASE note 60"]);
        let mut r = McpRobotActuator {
            profile: RobotProfile::NoriA3,
            robot_ip: "192.0.2.1".into(),
        };
        assert!(matches!(
            r.press_key(60, 100),
            Err(CaptureError::NotImplemented(_))
        ));
    }
}
