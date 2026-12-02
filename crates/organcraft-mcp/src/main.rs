//! OrganCraft L2: command-line front end over `organcraft_core::dispatch`.
//! Output is JSON on stdout; errors are JSON on stderr with a non-zero exit code.
#![forbid(unsafe_code)]

use clap::{Parser, Subcommand};
use organcraft_core::engine::Engine;
use organcraft_core::{dispatch, Command, CoreError};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "organcraft-mcp",
    version,
    about = "OrganCraft CLI: inspect sample sets and organ definitions"
)]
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
    /// Load every pipe of an organ into memory and print the load report.
    Load { organ_file: PathBuf },
    /// Load an organ, draw all stops and play it from every MIDI input (channel 1 = first
    /// manual, 4 = pedal). Runs until Enter is pressed, or for --seconds.
    Play {
        organ_file: PathBuf,
        /// Stop after this many seconds instead of waiting for Enter.
        #[arg(long)]
        seconds: Option<u64>,
        /// Also sound this MIDI note on the first keyboard for two seconds (self-test).
        #[arg(long)]
        test_note: Option<u8>,
        /// Play the self-test note on the pedal instead of the first keyboard.
        #[arg(long)]
        test_pedal: bool,
        /// Switch every coupler on.
        #[arg(long)]
        couplers: bool,
        /// Switch every tremulant on.
        #[arg(long)]
        tremulants: bool,
        /// Enclosure position, 0.0 (closed) to 1.0 (open).
        #[arg(long)]
        enclosure: Option<f32>,
    },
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
        Verb::Play {
            organ_file,
            seconds,
            test_note,
            test_pedal,
            couplers,
            tremulants,
            enclosure,
        } => play(
            &organ_file,
            seconds,
            test_note,
            test_pedal,
            couplers,
            tremulants,
            enclosure,
        ),
    }
}

fn play(
    organ_file: &std::path::Path,
    seconds: Option<u64>,
    test_note: Option<u8>,
    test_pedal: bool,
    couplers: bool,
    tremulants: bool,
    enclosure: Option<f32>,
) -> Result<serde_json::Value, CoreError> {
    use std::time::Duration;
    let mut engine = Engine::start()?;
    engine.open_midi();
    let report = engine.load(organ_file)?;
    engine.set_all_stops(true);
    for i in 0..engine.couplers().len() {
        engine.set_coupler(i, couplers);
    }
    for i in 0..engine.tremulants().len() {
        engine.set_tremulant(i, tremulants);
    }
    if let Some(pos) = enclosure {
        for i in 0..engine.enclosures().len() {
            engine.set_enclosure(i, pos);
        }
    }
    eprintln!(
        "{}",
        serde_json::json!({ "loaded": &report, "status": engine.status() })
    );
    let mut test_peak = None;
    if let Some(note) = test_note {
        let manual = engine
            .manuals()
            .iter()
            .position(|m| m.1 == test_pedal)
            .unwrap_or(0);
        std::thread::sleep(Duration::from_millis(300));
        engine.key(manual, note, true);
        std::thread::sleep(Duration::from_millis(600));
        engine.status();
        let mut levels = Vec::new();
        for _ in 0..28 {
            std::thread::sleep(Duration::from_millis(50));
            levels.push(engine.status().peak);
        }
        let held = engine.status();
        let (lo, hi) = (
            levels.iter().copied().fold(1.0f32, f32::min),
            levels.iter().copied().fold(0.0f32, f32::max),
        );
        engine.key(manual, note, false);
        std::thread::sleep(Duration::from_millis(2500));
        let after = engine.status();
        test_peak = Some(
            serde_json::json!({ "note": note, "peak_while_held": hi, "lowest_50ms_peak_while_held": lo, "voices_while_held": held.voices, "voices_after_release": after.voices }),
        );
    }
    let mut max_peak = 0.0f32;
    match seconds {
        Some(s) => {
            for _ in 0..s {
                std::thread::sleep(Duration::from_secs(1));
                let st = engine.status();
                max_peak = max_peak.max(st.peak);
                eprintln!(
                    "voices {:3}  peak {:.3}  midi messages {}",
                    st.voices,
                    st.peak,
                    st.midi_ports.iter().map(|p| p.messages).sum::<u64>()
                );
            }
        }
        None => {
            eprintln!("Playing. Press Enter to stop.");
            let mut line = String::new();
            let _ = std::io::stdin().read_line(&mut line);
        }
    }
    let status = engine.status();
    engine.panic();
    Ok(
        serde_json::json!({ "loaded": report, "test": test_peak, "max_peak_during_run": max_peak.max(status.peak), "final_status": status }),
    )
}

fn main() -> ExitCode {
    match run(Cli::parse()) {
        Ok(v) => {
            println!(
                "{}",
                serde_json::to_string_pretty(&v).unwrap_or_else(|_| v.to_string())
            );
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!(
                "{}",
                serde_json::json!({ "success": false, "error": e.to_string() })
            );
            ExitCode::from(if matches!(e, CoreError::NotImplemented(_)) {
                2
            } else {
                1
            })
        }
    }
}
