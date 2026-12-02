//! The command registry: one catalog of dotted command ids with JSON parameters, executed
//! against one session. The CLI (`commands`, `describe`, `run --cmd id={json}`), the MCP
//! server (`tools/list`, `tools/call`) and later the app's control port all go through
//! [`Session::execute`], so a command that is not in [`catalog`] does not exist anywhere.
//!
//! Headless plane: a session owns an in-process engine that opens the default audio device
//! and every MIDI input when the first organ is loaded. Live plane: the app window owns the
//! session and runs commands that arrive on its control port (see `control`).

use crate::engine::{Engine, LoadReport};
use crate::recorder::{self, Recorder};
use crate::{dispatch, Command, CoreError};
use organcraft_capture::CapturePlan;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// One parameter of a command: (name, JSON type, required, description).
type Param = (&'static str, &'static str, bool, &'static str);

#[derive(Debug, Clone, Copy)]
pub struct CommandSpec {
    pub id: &'static str,
    pub label: &'static str,
    /// True when the command needs an organ loaded in this session.
    pub needs_organ: bool,
    params: &'static [Param],
}

impl CommandSpec {
    /// JSON Schema of the parameter object.
    pub fn input_schema(&self) -> Value {
        let mut props = serde_json::Map::new();
        let mut required = Vec::new();
        for (name, ty, req, desc) in self.params {
            props.insert(
                (*name).to_string(),
                json!({ "type": ty, "description": desc }),
            );
            if *req {
                required.push(*name);
            }
        }
        json!({ "type": "object", "properties": props, "required": required })
    }

    pub fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "label": self.label,
            "needs_organ": self.needs_organ,
            "params": self.input_schema(),
        })
    }
}

const PATH: Param = (
    "path",
    "string",
    true,
    "Absolute path of the file. An organ inside a package is package.orgue::Organ.organ.",
);
const INDEX: Param = (
    "index",
    "integer",
    true,
    "Position in the list from organ.console, from 0.",
);
const ON: Param = (
    "on",
    "boolean",
    true,
    "true to switch on, false to switch off.",
);
const MANUAL: Param = (
    "manual",
    "integer",
    true,
    "Manual index from organ.console, from 0.",
);
const NOTE: Param = ("note", "integer", true, "MIDI note number, 0 to 127.");

const CATALOG: &[CommandSpec] = &[
    CommandSpec { id: "craft.health", label: "Is the server alive, and which version.", needs_organ: false, params: &[] },
    CommandSpec { id: "craft.status", label: "Engine status: audio device, loaded organ, voices, peak level, MIDI ports.", needs_organ: false, params: &[] },
    CommandSpec { id: "sample.inspect", label: "Format, loop points and cue points of one WAV sample.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "odf.summary", label: "Console of a .organ definition file, without loading samples.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "temperament.table", label: "Cent table of a temperament (equal, pythagorean, meantone, werckmeister, vallotti, just).", needs_organ: false, params: &[
        ("name", "string", true, "Temperament name."),
        ("a4_hz", "number", false, "Reference pitch, default 440."),
    ] },
    CommandSpec { id: "preset.list", label: "Built-in instrument presets.", needs_organ: false, params: &[] },
    CommandSpec { id: "organ.check", label: "Read every pipe of an organ into memory and report problems, without sounding it.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "organ.load", label: "Load an organ into the live engine. Opens the audio device and all MIDI inputs on first use.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "package.organs", label: "Organs inside a GrandOrgue package (.orgue), each with the path that loads it.", needs_organ: false, params: &[PATH] },
    CommandSpec { id: "organ.console", label: "Manuals, stops, couplers, tremulants and enclosures of the loaded organ, with their state.", needs_organ: true, params: &[] },
    CommandSpec { id: "stop.set", label: "Draw or retire one stop.", needs_organ: true, params: &[INDEX, ON] },
    CommandSpec { id: "stop.set_all", label: "Draw or retire every stop.", needs_organ: true, params: &[ON] },
    CommandSpec { id: "coupler.set", label: "Switch one coupler.", needs_organ: true, params: &[INDEX, ON] },
    CommandSpec { id: "tremulant.set", label: "Switch one tremulant.", needs_organ: true, params: &[INDEX, ON] },
    CommandSpec { id: "enclosure.set", label: "Move one swell enclosure.", needs_organ: true, params: &[
        INDEX,
        ("position", "number", true, "0.0 closed to 1.0 open."),
    ] },
    CommandSpec { id: "key.press", label: "Hold a key down until key.release or engine.panic.", needs_organ: true, params: &[MANUAL, NOTE] },
    CommandSpec { id: "key.release", label: "Release a held key.", needs_organ: true, params: &[MANUAL, NOTE] },
    CommandSpec { id: "key.play", label: "Press a key, hold it, release it, and report the level heard while it was held.", needs_organ: true, params: &[
        MANUAL,
        NOTE,
        ("ms", "integer", false, "Hold time in milliseconds, default 1000, at most 10000."),
    ] },
    CommandSpec { id: "engine.panic", label: "Release every key at once.", needs_organ: false, params: &[] },
    CommandSpec { id: "engine.gain", label: "Set the master gain.", needs_organ: true, params: &[
        ("gain", "number", true, "Linear gain, 0.0 to 4.0."),
    ] },
    CommandSpec { id: "capture.tiers", label: "Ways to press keys when sampling a real organ, and what is built for each.", needs_organ: false, params: &[] },
    CommandSpec { id: "capture.plan", label: "Timed press and release schedule for sampling one stop across a key range.", needs_organ: false, params: &[
        ("first_note", "integer", true, "Lowest MIDI note."),
        ("last_note", "integer", true, "Highest MIDI note."),
        ("hold_ms", "integer", false, "Time each key is held, default 6000."),
        ("tail_ms", "integer", false, "Silence after release for the room tail, default 8000."),
        ("takes", "integer", false, "Passes over the range, default 1."),
    ] },
    CommandSpec { id: "capture.inputs", label: "Audio inputs (microphones, interfaces) and the format each would record in.", needs_organ: false, params: &[] },
    CommandSpec { id: "capture.record_start", label: "Start recording an audio input to a 32-bit float WAV file. One take at a time.", needs_organ: false, params: &[
        ("path", "string", true, "Absolute path of the WAV file to write. An existing file is refused."),
        ("device", "string", false, "Input name from capture.inputs. Default: the system's default input."),
    ] },
    CommandSpec { id: "capture.record_status", label: "Length, peak level and dropped samples of the take being recorded.", needs_organ: false, params: &[] },
    CommandSpec { id: "capture.record_stop", label: "Stop the take, finish the file and report what was recorded.", needs_organ: false, params: &[] },
];

pub fn catalog() -> &'static [CommandSpec] {
    CATALOG
}

pub fn find(id: &str) -> Option<&'static CommandSpec> {
    CATALOG.iter().find(|c| c.id == id)
}

fn bad(msg: impl Into<String>) -> CoreError {
    CoreError::BadParams(msg.into())
}

fn p_str<'a>(p: &'a Value, key: &str) -> Result<&'a str, CoreError> {
    p.get(key)
        .and_then(Value::as_str)
        .ok_or_else(|| bad(format!("'{key}' (string) is required")))
}

fn p_path(p: &Value) -> Result<PathBuf, CoreError> {
    p_str(p, "path").map(PathBuf::from)
}

fn p_bool(p: &Value, key: &str) -> Result<bool, CoreError> {
    p.get(key)
        .and_then(Value::as_bool)
        .ok_or_else(|| bad(format!("'{key}' (true or false) is required")))
}

fn p_f64(p: &Value, key: &str) -> Result<f64, CoreError> {
    p.get(key)
        .and_then(Value::as_f64)
        .ok_or_else(|| bad(format!("'{key}' (number) is required")))
}

fn p_u64(p: &Value, key: &str) -> Result<u64, CoreError> {
    p.get(key)
        .and_then(Value::as_u64)
        .ok_or_else(|| bad(format!("'{key}' (whole number, 0 or more) is required")))
}

fn p_u64_or(p: &Value, key: &str, default: u64) -> Result<u64, CoreError> {
    match p.get(key) {
        None | Some(Value::Null) => Ok(default),
        Some(_) => p_u64(p, key),
    }
}

fn p_note(p: &Value, key: &str) -> Result<u8, CoreError> {
    u8::try_from(p_u64(p, key)?)
        .ok()
        .filter(|n| *n <= 127)
        .ok_or_else(|| bad(format!("'{key}' must be a MIDI note, 0 to 127")))
}

fn p_index(p: &Value, key: &str, len: usize, what: &str) -> Result<usize, CoreError> {
    let i = usize::try_from(p_u64(p, key)?).unwrap_or(usize::MAX);
    if i >= len {
        return Err(bad(format!(
            "{what} {i} does not exist; this organ has {len}"
        )));
    }
    Ok(i)
}

fn console(e: &Engine) -> Value {
    let keys = e.keys_down();
    json!({
        "manuals": e.manuals().iter().enumerate().map(|(i, (name, pedal, first, count))| json!({
            "index": i, "name": name, "pedal": pedal, "first_note": first, "keys": count,
            "keys_down": keys.get(i).cloned().unwrap_or_default(),
        })).collect::<Vec<_>>(),
        "stops": e.stops().iter().enumerate().map(|(i, (label, manual, on))| json!({
            "index": i, "label": label, "manual": manual, "on": on,
        })).collect::<Vec<_>>(),
        "couplers": e.couplers().iter().enumerate().map(|(i, (name, on))| json!({
            "index": i, "name": name, "on": on,
        })).collect::<Vec<_>>(),
        "tremulants": e.tremulants().iter().enumerate().map(|(i, (name, on))| json!({
            "index": i, "name": name, "on": on,
        })).collect::<Vec<_>>(),
        "enclosures": e.enclosures().iter().enumerate().map(|(i, (name, position))| json!({
            "index": i, "name": name, "position": position,
        })).collect::<Vec<_>>(),
    })
}

fn capture_tiers() -> Value {
    json!([
        {
            "tier": "human",
            "what": "A person at the console presses each key when prompted.",
            "needs": "Nothing beyond the microphones.",
            "status": "Built: organcraft-mcp capture records one take while prompting each key. Never tried on a real organ.",
        },
        {
            "tier": "plunger_hat",
            "what": "A DIY frame resting on the manual with one soft-tipped plunger per key.",
            "needs": "The hat, a microcontroller and a serial link.",
            "status": "Line protocol (P<n>, R<n>, A) built and tested in memory. No firmware, never run on hardware.",
        },
        {
            "tier": "robot_arm",
            "what": "A robot arm (Nori A3 or saschirob) taught a few key positions, interpolating the rest.",
            "needs": "The robot and its MCP server.",
            "status": "Keybed calibration maths built. Robot transport returns not_implemented.",
        },
    ])
}

/// One headless session: at most one engine, created when the first organ is loaded.
#[derive(Default)]
pub struct Session {
    engine: Option<Engine>,
    last_load: Option<(PathBuf, LoadReport)>,
    recorder: Option<Recorder>,
}

impl Session {
    pub fn new() -> Self {
        Self::default()
    }

    /// A session around an engine that is already running (the app starts its engine early so
    /// the window can show audio and MIDI status before any organ is loaded).
    pub fn with_engine(engine: Engine) -> Self {
        Self {
            engine: Some(engine),
            last_load: None,
            recorder: None,
        }
    }

    /// Read access for drawing. Changes go through [`Session::execute`].
    pub fn engine(&self) -> Option<&Engine> {
        self.engine.as_ref()
    }

    /// Install an organ the caller loaded itself, so a window can load on a worker thread and
    /// show progress. Same end state as `organ.load`. Needs a running engine.
    pub fn install_loaded(
        &mut self,
        path: PathBuf,
        organ: crate::engine::LoadedOrgan,
    ) -> Result<LoadReport, CoreError> {
        let e = self
            .engine
            .as_mut()
            .ok_or_else(|| CoreError::Audio("no audio engine is running".into()))?;
        let report = e.install(organ);
        self.last_load = Some((path, report.clone()));
        Ok(report)
    }

    /// Path and load report of the organ most recently loaded in this session.
    pub fn last_load(&self) -> Option<&(PathBuf, LoadReport)> {
        self.last_load.as_ref()
    }

    fn start_engine(&mut self) -> Result<&mut Engine, CoreError> {
        let engine = match self.engine.take() {
            Some(e) => e,
            None => {
                let mut e = Engine::start()?;
                e.open_midi();
                e
            }
        };
        Ok(self.engine.insert(engine))
    }

    fn organ(&self) -> Result<&Engine, CoreError> {
        self.engine
            .as_ref()
            .filter(|e| e.status().organ.is_some())
            .ok_or_else(|| bad("no organ is loaded in this session; run organ.load first"))
    }

    /// Run one command. Parameters are checked before anything is changed.
    pub fn execute(&mut self, id: &str, p: &Value) -> Result<Value, CoreError> {
        if find(id).is_none() {
            return Err(CoreError::UnknownCommand(id.to_string()));
        }
        match id {
            "craft.health" => Ok(json!({
                "ok": true,
                "name": "organcraft",
                "version": env!("CARGO_PKG_VERSION"),
                "engine_started": self.engine.is_some(),
            })),
            "craft.status" => match &self.engine {
                Some(e) => Ok(json!({ "engine_started": true, "status": e.status() })),
                None => {
                    Ok(json!({ "engine_started": false, "hint": "organ.load starts the engine" }))
                }
            },
            "sample.inspect" => dispatch(Command::InspectWav { path: p_path(p)? }),
            "odf.summary" => dispatch(Command::OdfSummary { path: p_path(p)? }),
            "temperament.table" => dispatch(Command::Temperament {
                name: p_str(p, "name")?.to_string(),
                a4_hz: match p.get("a4_hz") {
                    None | Some(Value::Null) => 440.0,
                    Some(_) => p_f64(p, "a4_hz")?,
                },
            }),
            "preset.list" => dispatch(Command::Presets),
            "organ.check" => dispatch(Command::LoadOrgan { path: p_path(p)? }),
            "organ.load" => {
                let path = p_path(p)?;
                if !crate::source::exists(Path::new(&path)) {
                    return Err(bad(format!("no such file: {}", path.display())));
                }
                let e = self.start_engine()?;
                let report = e.load(&path)?;
                let out = json!({ "loaded": &report, "console": console(e), "status": e.status() });
                self.last_load = Some((path, report));
                Ok(out)
            }
            "package.organs" => Ok(serde_json::to_value(crate::source::package_organs(
                &p_path(p)?,
            )?)?),
            "organ.console" => Ok(console(self.organ()?)),
            "stop.set" => {
                let e = self.organ()?;
                let i = p_index(p, "index", e.stops().len(), "stop")?;
                let on = p_bool(p, "on")?;
                e.set_stop(i, on);
                Ok(json!({ "stop": i, "label": e.stops().get(i).map(|s| s.0.clone()), "on": on }))
            }
            "stop.set_all" => {
                let e = self.organ()?;
                let on = p_bool(p, "on")?;
                e.set_all_stops(on);
                Ok(json!({ "stops": e.stops().len(), "on": on }))
            }
            "coupler.set" => {
                let e = self.organ()?;
                let i = p_index(p, "index", e.couplers().len(), "coupler")?;
                let on = p_bool(p, "on")?;
                e.set_coupler(i, on);
                Ok(json!({ "coupler": i, "on": on }))
            }
            "tremulant.set" => {
                let e = self.organ()?;
                let i = p_index(p, "index", e.tremulants().len(), "tremulant")?;
                let on = p_bool(p, "on")?;
                e.set_tremulant(i, on);
                Ok(json!({ "tremulant": i, "on": on }))
            }
            "enclosure.set" => {
                let e = self.organ()?;
                let i = p_index(p, "index", e.enclosures().len(), "enclosure")?;
                let position = p_f64(p, "position")?;
                if !(0.0..=1.0).contains(&position) {
                    return Err(bad("'position' must be between 0.0 and 1.0"));
                }
                e.set_enclosure(i, position as f32);
                Ok(json!({ "enclosure": i, "position": position }))
            }
            "key.press" | "key.release" => {
                let e = self.organ()?;
                let m = p_index(p, "manual", e.manuals().len(), "manual")?;
                let note = p_note(p, "note")?;
                let down = id == "key.press";
                e.key(m, note, down);
                Ok(json!({ "manual": m, "note": note, "down": down }))
            }
            "key.play" => {
                let e = self.organ()?;
                let m = p_index(p, "manual", e.manuals().len(), "manual")?;
                let note = p_note(p, "note")?;
                let ms = p_u64_or(p, "ms", 1_000)?.clamp(200, 10_000);
                e.key(m, note, true);
                std::thread::sleep(Duration::from_millis(150));
                e.status();
                std::thread::sleep(Duration::from_millis(ms - 150));
                let held = e.status();
                e.key(m, note, false);
                Ok(json!({
                    "manual": m, "note": note, "held_ms": ms,
                    "voices_while_held": held.voices, "peak_while_held": held.peak,
                    "silent": held.voices == 0,
                }))
            }
            "engine.panic" => {
                if let Some(e) = &self.engine {
                    e.panic();
                }
                Ok(json!({ "released": true, "engine_started": self.engine.is_some() }))
            }
            "engine.gain" => {
                let e = self.organ()?;
                let gain = p_f64(p, "gain")?;
                if !(0.0..=4.0).contains(&gain) {
                    return Err(bad("'gain' must be between 0.0 and 4.0"));
                }
                e.set_master_gain(gain as f32);
                Ok(json!({ "gain": gain }))
            }
            "capture.inputs" => Ok(serde_json::to_value(recorder::inputs()?)?),
            "capture.record_start" => {
                let path = p_path(p)?;
                if self.recorder.is_some() {
                    return Err(bad(
                        "a take is already being recorded; run capture.record_stop first",
                    ));
                }
                if path.exists() {
                    return Err(bad(format!(
                        "{} already exists; recordings are never overwritten",
                        path.display()
                    )));
                }
                let device = match p.get("device") {
                    None | Some(Value::Null) => None,
                    Some(_) => Some(p_str(p, "device")?),
                };
                let rec = Recorder::start(&path, device)?;
                let report = rec.report();
                self.recorder = Some(rec);
                Ok(serde_json::to_value(report)?)
            }
            "capture.record_status" => match &self.recorder {
                Some(rec) => Ok(serde_json::to_value(rec.report())?),
                None => Ok(json!({ "running": false })),
            },
            "capture.record_stop" => match self.recorder.take() {
                Some(rec) => {
                    let report = rec.stop()?;
                    let warning = if report.peak == 0.0 {
                        Some("digital silence: the input delivered no signal (muted, unplugged or blocked by privacy settings)")
                    } else if report.peak >= 0.999 {
                        Some("the take reached full scale and is probably clipped; lower the input gain")
                    } else if report.dropped_samples > 0 {
                        Some("samples were dropped; the take has gaps")
                    } else {
                        None
                    };
                    let mut v = serde_json::to_value(report)?;
                    v["warning"] = json!(warning);
                    Ok(v)
                }
                None => Err(bad("no take is being recorded")),
            },
            "capture.tiers" => Ok(capture_tiers()),
            "capture.plan" => {
                let plan = CapturePlan {
                    first_note: p_note(p, "first_note")?,
                    last_note: p_note(p, "last_note")?,
                    hold_ms: p_u64_or(p, "hold_ms", 6_000)?,
                    tail_ms: p_u64_or(p, "tail_ms", 8_000)?,
                    takes: u8::try_from(p_u64_or(p, "takes", 1)?)
                        .map_err(|_| bad("'takes' must be 1 to 255"))?,
                };
                let steps = plan.steps()?;
                Ok(json!({
                    "plan": plan,
                    "notes": u32::from(plan.last_note - plan.first_note) + 1,
                    "total_seconds": plan.total_ms() as f64 / 1000.0,
                    "steps": steps,
                    "recording": "this is the key schedule only; organcraft-mcp capture runs it against a recording",
                }))
            }
            other => Err(CoreError::UnknownCommand(other.to_string())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_catalog_command_is_handled_and_ids_are_unique() {
        let mut s = Session::new();
        for (i, spec) in catalog().iter().enumerate() {
            assert!(
                catalog().iter().skip(i + 1).all(|o| o.id != spec.id),
                "duplicate id {}",
                spec.id
            );
            // Empty parameters must never reach the "unknown" arm, and must never start audio.
            let r = s.execute(spec.id, &json!({}));
            assert!(
                !matches!(r, Err(CoreError::UnknownCommand(_))),
                "{} is in the catalog but not handled",
                spec.id
            );
            assert!(s.engine.is_none(), "{} started the engine", spec.id);
        }
        assert!(matches!(
            s.execute("nope.nothing", &json!({})),
            Err(CoreError::UnknownCommand(_))
        ));
    }

    #[test]
    fn organ_commands_refuse_without_an_organ_and_say_why() {
        let mut s = Session::new();
        let e = s
            .execute("stop.set", &json!({ "index": 0, "on": true }))
            .unwrap_err();
        assert!(e.to_string().contains("organ.load"), "{e}");
        assert!(matches!(
            s.execute("organ.load", &json!({ "path": "no/such.organ" })),
            Err(CoreError::BadParams(_))
        ));
        assert_eq!(
            s.execute("engine.panic", &json!({})).unwrap()["engine_started"],
            false
        );
    }

    #[test]
    fn capture_plan_and_schema_come_through_the_bus() {
        let mut s = Session::new();
        let v = s
            .execute(
                "capture.plan",
                &json!({ "first_note": 36, "last_note": 96, "takes": 2 }),
            )
            .unwrap();
        assert_eq!(v["notes"], 61);
        assert_eq!(v["steps"].as_array().unwrap().len(), 244);
        assert_eq!(v["total_seconds"], 1708.0);
        assert!(matches!(
            s.execute(
                "capture.plan",
                &json!({ "first_note": 60, "last_note": 36 })
            ),
            Err(CoreError::Capture(_))
        ));
        assert_eq!(
            s.execute("capture.tiers", &json!({}))
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            3
        );
        let schema = find("enclosure.set").unwrap().input_schema();
        assert_eq!(schema["required"], json!(["index", "position"]));
        assert_eq!(schema["properties"]["position"]["type"], "number");
    }
}
