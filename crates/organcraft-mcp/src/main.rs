//! OrganCraft L2: command-line front end and MCP stdio server over the command catalog in
//! `organcraft_core::bus`. Output is JSON on stdout; errors are JSON on stderr with a
//! non-zero exit code (2 for not_implemented, 1 for everything else).
#![forbid(unsafe_code)]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod server;

use clap::{Parser, Subcommand};
use organcraft_core::bus::{self, Session};
use organcraft_core::engine::Engine;
use organcraft_core::{dispatch, Command, CoreError};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(
    name = "organcraft-mcp",
    version,
    about = "OrganCraft CLI and MCP server: every command in `commands` works here, in `run` and over MCP"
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
    /// List every command with its parameters. This catalog is the whole API.
    Commands {
        /// Machine-readable catalog with JSON Schemas.
        #[arg(long)]
        json: bool,
    },
    /// Show one command and its parameter schema.
    Describe { id: String },
    /// Run commands in order in one session: --cmd 'organ.load={"path":"x.organ"}' --cmd stop.set_all={"on":true}
    Run {
        /// A command id, optionally followed by = and a JSON object of parameters.
        #[arg(long = "cmd", required = true)]
        cmd: Vec<String>,
        /// Keep the session (and the sound) alive this long after the last command.
        #[arg(long, default_value_t = 0)]
        hold_seconds: u64,
        /// Run the commands in the open app window (started with organcraft --control PORT)
        /// instead of a private engine.
        #[arg(long, value_name = "PORT")]
        connect: Option<u16>,
    },
    /// Run as an MCP stdio server, one tool per command. Without --connect it plays through
    /// its own engine; with --connect PORT it drives the open app window.
    Mcp {
        #[arg(long, value_name = "PORT")]
        connect: Option<u16>,
    },
}

/// Where commands run: a private in-process session, or the open app window.
enum Plane {
    Headless(Box<Session>),
    Live(organcraft_core::control::ControlClient),
}

impl Plane {
    fn open(connect: Option<u16>) -> Result<Self, CoreError> {
        match connect {
            None => Ok(Self::Headless(Box::new(Session::new()))),
            Some(port) => organcraft_core::control::ControlClient::connect(port).map(Self::Live),
        }
    }

    fn name(&self) -> String {
        match self {
            Self::Headless(_) => "headless, own engine".to_string(),
            Self::Live(c) => format!("live, app on port {}", c.port()),
        }
    }

    fn execute(
        &mut self,
        id: &str,
        params: &serde_json::Value,
    ) -> Result<serde_json::Value, CoreError> {
        match self {
            Self::Headless(s) => s.execute(id, params),
            Self::Live(c) => c.execute(id, params).map_err(CoreError::Control),
        }
    }
}

fn run_script(
    cmds: &[String],
    hold_seconds: u64,
    connect: Option<u16>,
) -> Result<serde_json::Value, CoreError> {
    let mut session = Plane::open(connect)?;
    let mut results = Vec::new();
    for entry in cmds {
        let (id, params) = match entry.split_once('=') {
            Some((id, raw)) => (id.trim(), serde_json::from_str::<serde_json::Value>(raw)?),
            None => (entry.trim(), serde_json::json!({})),
        };
        // Stop at the first failure so later commands never run against a wrong state.
        let result = session.execute(id, &params)?;
        results.push(serde_json::json!({ "command": id, "result": result }));
    }
    if hold_seconds > 0 {
        std::thread::sleep(std::time::Duration::from_secs(hold_seconds));
        results.push(serde_json::json!({
            "command": "craft.status",
            "result": session.execute("craft.status", &serde_json::json!({}))?,
        }));
    }
    // A private engine ends with the process, so release its keys. The app window keeps
    // whatever state the script left; that is the point of driving it.
    if connect.is_none() {
        session.execute("engine.panic", &serde_json::json!({}))?;
    }
    Ok(serde_json::json!({ "success": true, "plane": session.name(), "results": results }))
}

fn run(cli: Cli) -> Result<serde_json::Value, CoreError> {
    match cli.command {
        Verb::Inspect { wav_file } => dispatch(Command::InspectWav { path: wav_file }),
        Verb::Odf { organ_file } => dispatch(Command::OdfSummary { path: organ_file }),
        Verb::Temperament { name, a4 } => dispatch(Command::Temperament { name, a4_hz: a4 }),
        Verb::Presets => dispatch(Command::Presets),
        Verb::Load { organ_file } => dispatch(Command::LoadOrgan { path: organ_file }),
        Verb::Commands { .. } => Ok(serde_json::Value::Array(
            bus::catalog()
                .iter()
                .map(bus::CommandSpec::to_json)
                .collect(),
        )),
        Verb::Describe { id } => bus::find(&id)
            .map(bus::CommandSpec::to_json)
            .ok_or(CoreError::UnknownCommand(id)),
        Verb::Run {
            cmd,
            hold_seconds,
            connect,
        } => run_script(&cmd, hold_seconds, connect),
        Verb::Mcp { connect } => {
            let mut plane = Plane::open(connect)?;
            let name = plane.name();
            let answered = server::serve(
                std::io::stdin().lock(),
                std::io::stdout().lock(),
                &mut |id, p| plane.execute(id, p).map_err(|e| e.to_string()),
                &name,
            )?;
            eprintln!("organcraft-mcp: stdin closed after {answered} replies");
            Ok(serde_json::Value::Null)
        }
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
    let cli = Cli::parse();
    if matches!(cli.command, Verb::Commands { json: false }) {
        for c in bus::catalog() {
            println!("{:<20} {}", c.id, c.label);
        }
        return ExitCode::SUCCESS;
    }
    match run(cli) {
        Ok(serde_json::Value::Null) => ExitCode::SUCCESS,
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
