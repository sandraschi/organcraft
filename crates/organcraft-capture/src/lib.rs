//! Capture framework for sampling a real organ. Seeded from Module 3 of the OrganCraft
//! planning doc (2026-12-02): a `KeyActuator` abstraction (a person following prompts, or a
//! robot) and keybed calibration by interpolating between taught waypoints.
//!
//! Status: the human actuator and the calibration maths are real. The robot actuator has no
//! transport yet and says so with `not_implemented`.
#![forbid(unsafe_code)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum CaptureError {
    #[error("not_implemented: {0}")]
    NotImplemented(&'static str),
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

/// A robot reached over MCP (for example a key-pressing arm). Transport is Planned.
#[derive(Debug, Clone)]
pub struct McpRobotActuator {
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
            robot_ip: "192.0.2.1".into(),
        };
        assert!(matches!(
            r.press_key(60, 100),
            Err(CaptureError::NotImplemented(_))
        ));
    }
}
