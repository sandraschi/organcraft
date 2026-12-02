//! OrganCraft L2: command-line front end over `organcraft_core::dispatch`.
//! Output is JSON on stdout; errors are JSON on stderr with a non-zero exit code.
#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use organcraft_core::{dispatch, Command, CoreError};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "organcraft-mcp", version, about = "OrganCraft CLI: inspect sample sets and organ definitions")]
struct Cli {
    #[command(subcommand)]
    command: Verb,
}

#[derive(Subcommand)]
enum Verb {
    /// Show format, loops and cue points of a WAV file.
    Inspect { wav_file: PathBuf },
    /// Show the console (manuals, stops, tremulants, enclosures) of a .organ file.
    Odf { organ_file: PathBuf },
    /// Show a temperament table (equal, pythagorean, meantone, werckmeister, vallotti, just).
    Temperament {
        name: String,
        #[arg(long, default_value_t = 440.0)]
        a4: f64,
    },
    /// List built-in instrument presets.
    Presets,
    /// Load an organ into the audio engine (not built yet).
    Load { organ_file: PathBuf },
    /// Run as an MCP stdio server (not built yet).
    Mcp,
}

fn run(cli: Cli) -> Result<serde_json::Value, CoreError> {
    match cli.command {
        Verb::Inspect { wav_file } => dispatch(Command::InspectWav { path: wav_file }),
        Verb::Odf { organ_file } => dispatch(Command::OdfSummary { path: organ_file }),
        Verb::Temperament { name, a4 } => dispatch(Command::Temperament { name, a4_hz: a4 }),
        Verb::Presets => dispatch(Command::Presets),
        Verb::Load { organ_file } => dispatch(Command::LoadOrgan { path: organ_file }),
        Verb::Mcp => Err(CoreError::NotImplemented("MCP stdio server")),
    }
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(v) => {
            println!("{}", serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string()));
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{}", serde_json::json!({ "success": false, "error": e.to_string() }));
            ExitCode::from(if matches!(e, CoreError::NotImplemented(_)) { 2 } else { 1 })
        }
    }
}
