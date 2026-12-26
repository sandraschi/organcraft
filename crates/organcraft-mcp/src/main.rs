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
use organcraft_core::roots::Roots;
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
    /// Record one stop of a real organ: starts a take, prompts each key press and release
    /// on the terminal, stops the take and writes the timing next to it (<out>.steps.json).
    Capture {
        /// WAV file to write. Never overwrites.
        #[arg(long)]
        out: PathBuf,
        /// Lowest MIDI note (36 is the C two octaves below middle C).
        #[arg(long)]
        first: u8,
        /// Highest MIDI note.
        #[arg(long)]
        last: u8,
        /// How long each key is held, in milliseconds.
        #[arg(long, default_value_t = 6000)]
        hold_ms: u64,
        /// Silence after each release, for the room to die away.
        #[arg(long, default_value_t = 8000)]
        tail_ms: u64,
        #[arg(long, default_value_t = 1)]
        takes: u8,
        /// Quiet time before the first key, also recorded (room noise reference).
        #[arg(long, default_value_t = 3000)]
        lead_in_ms: u64,
        /// Audio input name from `run --cmd capture.inputs`. Default: the system default.
        #[arg(long)]
        device: Option<String>,
        /// Who presses the keys: human. (plunger-hat and robot-arm are not built.)
        #[arg(long, default_value = "human")]
        tier: String,
        /// Sample set ledger to log the take in (see `run --cmd sampleset.show`). Needs --block.
        #[arg(long, requires = "block")]
        ledger: Option<PathBuf>,
        /// Block id in the ledger that this take records.
        #[arg(long, requires = "ledger")]
        block: Option<u32>,
    },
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
    /// its own engine; with --connect PORT it drives the open app window. Files outside the
    /// folders you name are refused; both kinds of folder are required and may be repeated.
    Mcp {
        /// A folder the agent may read, for example the one with your organs.
        #[arg(long, value_name = "DIR")]
        automation_read_root: Vec<PathBuf>,
        /// A folder the agent may read and write, for recordings and exports.
        #[arg(long, value_name = "DIR")]
        automation_write_root: Vec<PathBuf>,
        #[arg(long, value_name = "PORT")]
        connect: Option<u16>,
    },
    /// Ask the assistant (the model chosen in LLM settings). Read-only tools run at once; a
    /// tool that changes something asks on the terminal unless --yes is given.
    Ask {
        question: String,
        /// Allow every changing tool without asking.
        #[arg(long)]
        yes: bool,
        /// Voice: assistant, bach, widor, kantor, builder, theatre. Default: the one in LLM settings.
        #[arg(long)]
        persona: Option<String>,
        /// Work on the open app window (organcraft --control PORT) instead of a private engine.
        #[arg(long, value_name = "PORT")]
        connect: Option<u16>,
    },
    /// Bundled skills (also MCP resources skill://<name>/SKILL.md).
    Skills {
        #[command(subcommand)]
        action: SkillsVerb,
    },
}

#[derive(Subcommand)]
enum SkillsVerb {
    /// Name, size and description of every skill.
    List,
    /// Print one skill as Markdown.
    Show { name: String },
    /// Write every skill to <dir>/<name>/SKILL.md. Existing files are not overwritten.
    Export { dir: PathBuf },
}

fn ask(
    question: &str,
    yes: bool,
    persona: Option<&str>,
    connect: Option<u16>,
) -> Result<serde_json::Value, CoreError> {
    use organcraft_core::{chat, llm};
    let settings = llm::LlmSettings::load();
    let mut plane = Plane::open(connect)?;
    let state = plane
        .execute("craft.status", &serde_json::json!({}))
        .map(|v| v.to_string())
        .unwrap_or_else(|e| format!("status unavailable: {e}"));
    let persona = persona.unwrap_or(&settings.persona).to_owned();
    let system = chat::system_prompt_with(&state, &persona);
    let mut msgs = vec![llm::Msg::User {
        text: question.to_owned(),
    }];
    let _ = chat::append_transcript(&settings.provider, &settings.model, &msgs[0]);
    let provider = settings.provider.clone();
    let model = settings.model.clone();
    let answer = chat::run_blocking(
        &settings,
        &system,
        &mut msgs,
        &mut |id, p| plane.execute(id, p).map_err(|e| e.to_string()),
        &mut |call, spec| {
            if yes {
                eprintln!("allowed (--yes): {} {}", spec.id, call.args);
                return true;
            }
            eprint!(
                "The assistant wants to run {} {} ({}). Allow? [y/N] ",
                spec.id, call.args, spec.label
            );
            let mut line = String::new();
            std::io::stdin().read_line(&mut line).is_ok() && line.trim().eq_ignore_ascii_case("y")
        },
        &mut |m| {
            let _ = chat::append_transcript(&provider, &model, m);
            match m {
                llm::Msg::Assistant { tool_calls, .. } => {
                    for c in tool_calls {
                        eprintln!("tool call: {} {}", c.name, c.args);
                    }
                }
                llm::Msg::Tool { name, content, .. } => {
                    eprintln!(
                        "tool result: {name}: {}",
                        content.chars().take(160).collect::<String>()
                    );
                }
                llm::Msg::User { .. } => {}
            }
        },
        &mut |t| {
            use std::io::Write;
            eprint!("{t}");
            let _ = std::io::stderr().flush();
        },
    )?;
    eprintln!();
    Ok(serde_json::json!({
        "provider": settings.provider, "model": settings.model, "persona": persona, "answer": answer,
    }))
}

fn skills_verb(action: SkillsVerb) -> Result<serde_json::Value, CoreError> {
    use organcraft_core::skills;
    match action {
        SkillsVerb::List => Ok(serde_json::to_value(skills::all())?),
        SkillsVerb::Show { name } => {
            let s = skills::get(&name).ok_or_else(|| {
                CoreError::BadParams(format!("no skill '{name}'; see skills list"))
            })?;
            print!("{}", s.text);
            Ok(serde_json::Value::Null)
        }
        SkillsVerb::Export { dir } => {
            let mut written = Vec::new();
            let mut kept = Vec::new();
            for s in skills::all() {
                let folder = dir.join(s.name);
                std::fs::create_dir_all(&folder)?;
                let file = folder.join("SKILL.md");
                if file.exists() {
                    kept.push(file);
                } else {
                    std::fs::write(&file, s.text)?;
                    written.push(file);
                }
            }
            Ok(serde_json::json!({ "written": written, "kept_existing": kept }))
        }
    }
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

fn note_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        NAMES[usize::from(note % 12)],
        i32::from(note) / 12 - 1
    )
}

/// The human tier of a capture session, composed from catalog commands: capture.plan,
/// capture.record_start, prompts at the planned times, capture.record_stop.
#[allow(clippy::too_many_arguments)]
fn capture_session(
    out: &std::path::Path,
    first: u8,
    last: u8,
    hold_ms: u64,
    tail_ms: u64,
    takes: u8,
    lead_in_ms: u64,
    device: Option<String>,
    tier: &str,
    ledger: Option<(PathBuf, u32)>,
) -> Result<serde_json::Value, CoreError> {
    use serde_json::json;
    use std::time::{Duration, Instant};
    match tier {
        "human" => {}
        "plunger-hat" => return Err(CoreError::NotImplemented("plunger hat serial link")),
        "robot-arm" => return Err(CoreError::NotImplemented("robot arm transport")),
        other => {
            return Err(CoreError::BadParams(format!(
                "unknown tier '{other}' (human, plunger-hat, robot-arm)"
            )))
        }
    }
    let mut session = Session::new();
    // Validate the plan before the microphone opens.
    let plan = session.execute(
        "capture.plan",
        &json!({ "first_note": first, "last_note": last, "hold_ms": hold_ms, "tail_ms": tail_ms, "takes": takes }),
    )?;
    let steps = plan["steps"].as_array().cloned().unwrap_or_default();
    // Check the ledger and the block before the microphone opens, too.
    let ledger = match ledger {
        Some((path, block)) => {
            let path = std::path::absolute(&path)?;
            let show = session.execute("sampleset.show", &json!({ "ledger": path }))?;
            let found = show["blocks"]
                .as_array()
                .and_then(|b| b.iter().find(|b| b["id"] == block).cloned());
            let Some(found) = found else {
                return Err(CoreError::BadParams(format!(
                    "block {block} is not in {}",
                    path.display()
                )));
            };
            // A take logs against the whole block, so it must cover the whole block.
            let (lo, hi) = (
                found["first_note"].as_u64().unwrap_or(0),
                found["last_note"].as_u64().unwrap_or(127),
            );
            if u64::from(first) > lo || u64::from(last) < hi {
                return Err(CoreError::BadParams(format!(
                    "this take covers notes {first} to {last}, block {block} is {lo} to {hi}; record the whole block, or log a partial take by hand with sampleset.take"
                )));
            }
            Some((path, block))
        }
        None => None,
    };
    let started = session.execute(
        "capture.record_start",
        &json!({ "path": out, "device": device }),
    )?;
    eprintln!(
        "Recording {} from '{}'. {} keys, about {:.0} s. First key in {:.1} s. Keep quiet between keys.",
        out.display(),
        started["device"].as_str().unwrap_or("?"),
        steps.len() / 2,
        plan["total_seconds"].as_f64().unwrap_or(0.0) + lead_in_ms as f64 / 1000.0,
        lead_in_ms as f64 / 1000.0
    );
    let zero = Instant::now() + Duration::from_millis(lead_in_ms);
    let mut timed = Vec::new();
    for step in &steps {
        let at = zero + Duration::from_millis(step["at_ms"].as_u64().unwrap_or(0));
        std::thread::sleep(at.saturating_duration_since(Instant::now()));
        let note = step["note"].as_u64().unwrap_or(0) as u8;
        let press = step["action"] == "press";
        eprintln!(
            "{} {} ({note})",
            if press { "PRESS  " } else { "RELEASE" },
            note_name(note)
        );
        timed.push(json!({
            "note": note,
            "action": step["action"],
            "prompt_at_ms": lead_in_ms + step["at_ms"].as_u64().unwrap_or(0),
        }));
    }
    std::thread::sleep(Duration::from_millis(tail_ms));
    let take = session.execute("capture.record_stop", &json!({}))?;
    let sidecar = out.with_extension("steps.json");
    let record = json!({
        "take": take,
        "tier": tier,
        "lead_in_ms": lead_in_ms,
        "plan": plan["plan"],
        "note": "prompt_at_ms is when the prompt was shown, measured from the start of the file; a person presses a little later",
        "steps": timed,
    });
    std::fs::write(&sidecar, serde_json::to_string_pretty(&record)?)?;
    // The take is safe on disk by now: a ledger that cannot be written must not hide that.
    let logged = ledger.map(|(path, block)| {
        std::path::absolute(out)
            .map_err(CoreError::from)
            .and_then(|file| {
                session.execute(
                    "sampleset.take",
                    &json!({ "ledger": path, "block": block, "file": file }),
                )
            })
            .unwrap_or_else(|e| {
                eprintln!("The take is recorded, but logging it in the ledger failed: {e}");
                json!({ "error": e.to_string(), "log_by_hand": "sampleset.take" })
            })
    });
    Ok(
        json!({ "success": true, "take": record["take"], "steps_file": sidecar, "prompts": steps.len(), "ledger": logged }),
    )
}

fn run_script(
    cmds: &[String],
    hold_seconds: u64,
    connect: Option<u16>,
) -> Result<serde_json::Value, CoreError> {
    // Read every parameter before the first command runs.
    let mut script = Vec::new();
    for entry in cmds {
        script.push(match entry.split_once('=') {
            Some((id, raw)) => {
                let params: serde_json::Value = serde_json::from_str(raw).map_err(|e| {
                    CoreError::BadParams(format!("{}: parameters are not JSON: {e}", id.trim()))
                })?;
                (id.trim(), params)
            }
            None => (entry.trim(), serde_json::json!({})),
        });
    }
    let mut session = Plane::open(connect)?;
    let mut results = Vec::new();
    for (id, params) in script {
        // Stop at the first failure so later commands never run against a wrong state.
        match session.execute(id, &params) {
            Ok(result) => results.push(serde_json::json!({ "command": id, "result": result })),
            Err(e) => {
                return Ok(serde_json::json!({
                    "success": false,
                    "plane": session.name(),
                    "results": results,
                    "failed": {
                        "command": id,
                        "error": e.to_string(),
                        "not_implemented": matches!(e, CoreError::NotImplemented(_)),
                    },
                }))
            }
        }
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
        Verb::Capture {
            out,
            first,
            last,
            hold_ms,
            tail_ms,
            takes,
            lead_in_ms,
            device,
            tier,
            ledger,
            block,
        } => capture_session(
            &out,
            first,
            last,
            hold_ms,
            tail_ms,
            takes,
            lead_in_ms,
            device,
            &tier,
            ledger.zip(block),
        ),
        Verb::Run {
            cmd,
            hold_seconds,
            connect,
        } => run_script(&cmd, hold_seconds, connect),
        Verb::Skills { action } => skills_verb(action),
        Verb::Ask {
            question,
            yes,
            persona,
            connect,
        } => ask(&question, yes, persona.as_deref(), connect),
        Verb::Mcp {
            automation_read_root,
            automation_write_root,
            connect,
        } => {
            let roots = Roots::new(&automation_read_root, &automation_write_root)?;
            let mut plane = Plane::open(connect)?;
            if let Plane::Live(app) = &mut plane {
                app.confine(&roots)?;
            }
            let name = plane.name();
            let answered = server::serve(
                std::io::stdin().lock(),
                std::io::stdout().lock(),
                &mut |id, p| {
                    let p = roots.guard(id, p)?;
                    plane.execute(id, &p).map_err(|e| e.to_string())
                },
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
            let Some(failed) = v.get("failed") else {
                return ExitCode::SUCCESS;
            };
            eprintln!(
                "{}",
                serde_json::json!({ "success": false, "command": failed["command"], "error": failed["error"] })
            );
            ExitCode::from(if failed["not_implemented"] == true {
                2
            } else {
                1
            })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_script_that_fails_keeps_what_ran_before() {
        let cmds = ["craft.health", "no.such", "craft.health"].map(String::from);
        let v = run_script(&cmds, 0, None).unwrap();
        assert_eq!(v["success"], false);
        assert_eq!(v["results"].as_array().unwrap().len(), 1, "{v}");
        assert_eq!(v["failed"]["command"], "no.such");
        assert!(v["failed"]["error"]
            .as_str()
            .unwrap()
            .contains("unknown command"));
    }

    #[test]
    fn a_script_with_unreadable_parameters_runs_nothing() {
        let cmds = ["craft.health", "stop.set={index:"].map(String::from);
        let e = run_script(&cmds, 0, None).unwrap_err().to_string();
        assert!(e.contains("stop.set"), "{e}");
    }
}
