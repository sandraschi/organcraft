//! OrganCraft L1: one command bus used by the CLI, the MCP server and the egui app.
//!
//! Every verb goes through [`dispatch`]. A verb that is not built yet returns
//! [`CoreError::NotImplemented`]; nothing reports success without doing the work.
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

pub mod arrange;
pub mod builder;
pub mod bus;
pub mod catalogue;
pub mod chat;
pub mod combinations;
pub mod control;
pub mod engine;
pub mod library;
pub mod llm;
pub mod melodies;
pub mod midi_input;
pub mod midi_map;
pub mod midi_out;
mod midi_ready;
pub mod midifile;
pub mod midilib;
pub mod net;
pub mod organ_info;
pub mod player;
pub mod presets;
pub mod recorder;
pub mod render;
pub mod roots;
pub mod sheet;
pub mod skills;
pub mod source;
pub mod speech;
pub mod starter;
pub mod voice;
mod voicepool;

use organcraft_odf::{odf, riff, temperament};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Format, loops and cue points of one WAV file.
    InspectWav { path: PathBuf },
    /// Console layer of an organ definition file.
    OdfSummary { path: PathBuf },
    /// Cent table and reference pitches of a temperament.
    Temperament { name: String, a4_hz: f64 },
    /// Built-in instrument presets.
    Presets,
    /// Load every pipe of an organ into memory and report what happened (no audio device needed).
    LoadOrgan { path: PathBuf },
    /// Sound a note on the loaded organ.
    PlayNote { manual: u8, note: u8 },
}

#[derive(Debug, thiserror::Error)]
pub enum CoreError {
    #[error("not_implemented: {0}")]
    NotImplemented(&'static str),
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error(transparent)]
    Riff(#[from] riff::RiffError),
    #[error(transparent)]
    Odf(#[from] odf::OdfError),
    #[error("unknown temperament '{0}'")]
    UnknownTemperament(String),
    #[error("audio: {0}")]
    Audio(String),
    #[error("unsupported: {0}")]
    Unsupported(String),
    #[error("serialisation: {0}")]
    Json(#[from] serde_json::Error),
    #[error("unknown command '{0}' (see the commands list)")]
    UnknownCommand(String),
    #[error("bad parameters: {0}")]
    BadParams(String),
    #[error("{0}")]
    Control(String),
    #[error(transparent)]
    Capture(#[from] organcraft_capture::CaptureError),
}

pub fn dispatch(cmd: Command) -> Result<Value, CoreError> {
    match cmd {
        Command::InspectWav { path } => {
            let mut f = std::fs::File::open(&path)?;
            let meta = riff::read_sampler_meta(&mut f)?;
            Ok(json!({ "path": path, "meta": serde_json::to_value(meta)? }))
        }
        Command::OdfSummary { path } => {
            let org = source::OrganSource::open(&path)?.definition()?;
            Ok(
                json!({ "path": path, "stop_count": org.stop_count(), "organ": serde_json::to_value(org)? }),
            )
        }
        Command::Temperament { name, a4_hz } => {
            let t = temperament::Temperament::from_name(&name)
                .ok_or(CoreError::UnknownTemperament(name))?;
            Ok(json!({
                "temperament": serde_json::to_value(t)?,
                "cents_above_c": temperament::cents_above_c(t),
                "offsets_from_equal_cents": temperament::offsets_cents(t),
                "a4_hz": a4_hz,
                "c4_hz": temperament::frequency_hz(t, a4_hz, 60),
            }))
        }
        Command::Presets => Ok(serde_json::to_value(presets::all())?),
        Command::LoadOrgan { path } => Ok(serde_json::to_value(
            engine::load_organ(&path, 48_000)?.report,
        )?),
        Command::PlayNote { .. } => Err(CoreError::NotImplemented(
            "play note over the stateless bus (use the play verb or the app)",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn temperament_verb_returns_a_table() {
        let v = dispatch(Command::Temperament {
            name: "werckmeister".into(),
            a4_hz: 440.0,
        })
        .unwrap();
        assert_eq!(v["cents_above_c"].as_array().unwrap().len(), 12);
        assert!(matches!(
            dispatch(Command::Temperament {
                name: "nope".into(),
                a4_hz: 440.0
            }),
            Err(CoreError::UnknownTemperament(_))
        ));
    }

    #[test]
    fn unbuilt_verbs_say_not_implemented() {
        assert!(matches!(
            dispatch(Command::PlayNote {
                manual: 1,
                note: 60
            }),
            Err(CoreError::NotImplemented(_))
        ));
        assert!(matches!(
            dispatch(Command::LoadOrgan {
                path: "x.organ".into()
            }),
            Err(CoreError::Io(_))
        ));
    }

    #[test]
    fn missing_file_is_an_io_error_not_a_success() {
        assert!(matches!(
            dispatch(Command::InspectWav {
                path: "no/such/file.wav".into()
            }),
            Err(CoreError::Io(_))
        ));
    }

    #[test]
    fn presets_cover_the_planned_instrument_kinds() {
        let all = presets::all();
        assert!(all
            .iter()
            .any(|p| p.category == presets::InstrumentCategory::PipeChurch));
        assert!(all
            .iter()
            .any(|p| p.category == presets::InstrumentCategory::Orchestrion));
        let hollabrunn = presets::hollabrunn_st_ulrich();
        assert_eq!(hollabrunn.stops.len(), 32);
        assert_eq!(
            hollabrunn
                .stops
                .iter()
                .filter(|s| s.division == "Pedal")
                .count(),
            8
        );
    }
}
