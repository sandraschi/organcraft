//! The plug-in's organ engine: the app's own engine ([`Console`] for stops, couplers,
//! tremulants, keys and swell; [`Renderer`] for sound) behind the plug-in's parameters, project
//! state, Program Change and control port.
//!
//! With a GrandOrgue `.organ` / `.orgue` sample set loaded (from saved project state, the
//! editor, or the `ORGANCRAFT_ORGAN` environment variable on `activate`), notes play the sampled
//! pipes with the organ's couplers, switches and tremulants, exactly as in the app. Without one,
//! notes play the built-in 9-drawbar tonewheel voice and rotary cabinet so the plug-in sounds in
//! any DAW at once.

#![forbid(unsafe_code)]

use crate::params::{
    param_def, GuiMsg, PluginState, N_PARAMS, PARAMS, PARAM_DRAWBAR_BASE, PARAM_MASTER_VOLUME,
    PARAM_REGISTRATION, PARAM_ROTARY_FAST, PARAM_SWELL, PARAM_TREMULANT, PARAM_TREMULANT_DEPTH,
    PARAM_TREMULANT_RATE, PARAM_VIBRATO,
};
use organcraft_core::arrange::{self, OrganView, Preset};
use organcraft_core::combinations::CombinationBank;
use organcraft_core::engine::Vibrato;
use organcraft_core::engine::{Console, Renderer};
use organcraft_dsp::DRAWBARS;
use serde_json::{json, Value};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

/// Sampled sets are recorded hot: at the default master volume (0.85) this puts a set at the
/// level the app plays it (master 0.25), so a full registration does not clip the bus.
const SAMPLED_GAIN: f32 = 0.3;
/// The renderer mixes the tonewheel voice at 1.5x (the app's level); the plug-in keeps the
/// level it always had.
const TONEWHEEL_GAIN: f32 = 1.0 / 1.5;

/// The console currently in use, shared with the editor window. Replaced when the host changes
/// the sample rate, so the editor reads it through this slot rather than keeping its own copy.
pub type ConsoleSlot = Arc<Mutex<Arc<Console>>>;

struct OrganInfo {
    name: String,
    path: String,
    enclosures: usize,
}

/// Organ engine owned by one CLAP plug-in instance.
pub struct ClapOrganEngine {
    sample_rate: f32,
    state: PluginState,
    console: Arc<Console>,
    renderer: Renderer,
    slot: ConsoleSlot,
    organ: Option<OrganInfo>,
    combos: Option<CombinationBank>,
    /// The built-in registrations for this organ, in [`Preset::ALL`] order, worked out at
    /// install so drawing one (Program Change, the Registration parameter) does not allocate.
    presets: Vec<arrange::Registration>,
    /// Parameter edits from the editor window, applied on the audio thread.
    pub(crate) gui_rx: Option<rtrb::Consumer<GuiMsg>>,
    /// `false` until the host first activates the plug-in: a project's set is decoded only then,
    /// at the host's sample rate, not first at a guessed rate and again at the real one.
    activated: bool,
    /// The project's set, to be decoded off this thread (taken by the plug-in, see
    /// [`crate::loader`]).
    wanted: Option<String>,
}

impl ClapOrganEngine {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let (console, renderer) = Console::headless(sr as u32);
        let console = Arc::new(console);
        console.set_tonewheel_mode(true);
        let mut eng = Self {
            sample_rate: sr,
            state: PluginState::default(),
            slot: Arc::new(Mutex::new(Arc::clone(&console))),
            console,
            renderer,
            organ: None,
            combos: None,
            presets: Vec::new(),
            gui_rx: None,
            activated: false,
            wanted: None,
        };
        eng.apply_state();
        eng
    }

    /// The shared slot holding the current console (for the editor window).
    pub fn console_slot(&self) -> ConsoleSlot {
        Arc::clone(&self.slot)
    }

    #[cfg(test)]
    pub fn console(&self) -> &Console {
        &self.console
    }

    /// Called on `activate`: rebuild for a new host sample rate if it changed (registration
    /// carried over), then load the project's set if it is not loaded yet.
    pub fn activate(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8_000.0);
        if (self.sample_rate - sr).abs() >= 1.0 {
            self.capture_registration();
            self.sample_rate = sr;
            self.reset_console();
        }
        self.activated = true;
        if self.organ.is_none() {
            if let Some(path) = self.state.organ_path.clone() {
                let p = Path::new(&path);
                if organcraft_core::source::exists(p) {
                    self.want(path);
                }
            }
        }
        self.apply_state();
    }

    /// Ask for the project's set at `path`: silence until the loader has decoded it (the
    /// tonewheel voice would be the wrong instrument in a project made with this set).
    pub fn want(&mut self, path: String) {
        self.console.set_tonewheel_mode(false);
        self.wanted = Some(path);
    }

    /// Whether the project's set is waiting to be handed to the loader.
    pub fn wants_set(&self) -> bool {
        self.wanted.is_some()
    }

    /// The project's set that should be decoded now, taken once.
    pub fn take_wanted(&mut self) -> Option<String> {
        self.wanted.take()
    }

    /// A decode of `path` failed: a project's set leaves the tonewheel voice playing and keeps
    /// its path and registration in the state, so the project has them when the set is back.
    /// (The error itself is kept by the loader, where the editor reads it.)
    pub fn load_failed(&mut self, path: &str, project: bool) {
        if project {
            self.reset_console();
            self.state.organ_path = Some(path.to_string());
        }
    }

    /// Tests: decode the wanted set here and now, as the loader and main thread would.
    #[cfg(test)]
    pub fn load_wanted_now(&mut self) {
        if let Some(p) = self.wanted.take() {
            self.load_organ_path(Path::new(&p)).unwrap();
        }
    }

    /// A fresh console and renderer at the current rate: no organ, the tonewheel voice.
    fn reset_console(&mut self) {
        let (console, renderer) = Console::headless(self.sample_rate as u32);
        self.console = Arc::new(console);
        self.renderer = renderer;
        *self.slot.lock().unwrap_or_else(PoisonError::into_inner) = Arc::clone(&self.console);
        self.console.set_tonewheel_mode(true);
        self.organ = None;
        self.combos = None;
        self.presets.clear();
    }

    /// The rate sets are decoded at (for decoding off the engine lock, then [`Self::install`]).
    pub fn decode_rate(&self) -> u32 {
        self.sample_rate as u32
    }

    /// Load a GrandOrgue `.organ` file or `.orgue` package here and now (tests; the plug-in
    /// decodes on the loader's thread). Decoding happens
    /// without holding the console, so the audio thread keeps running).
    #[cfg(test)]
    pub fn load_organ_path(&mut self, path: &Path) -> Result<(), String> {
        let loaded = organcraft_core::engine::load_organ(path, self.decode_rate())
            .map_err(|e| e.to_string())?;
        self.install(path, loaded);
        Ok(())
    }

    /// Take `bank` in place of the saved one, so a test never reads or writes the user's.
    #[cfg(test)]
    pub(crate) fn set_combos(&mut self, bank: CombinationBank) {
        self.combos = Some(bank);
    }

    /// Make a set decoded elsewhere (at [`Self::decode_rate`]) the playing organ: the editor
    /// decodes on its own time and holds the engine only for this.
    pub fn install(&mut self, path: &Path, loaded: organcraft_core::engine::LoadedOrgan) {
        let report = self.console.install(loaded);
        let path_s = path.display().to_string();
        let saved = self.state.organ_path.as_deref() == Some(path_s.as_str())
            && (self.state.has_registration || !self.state.active_stops.is_empty());
        let name = if report.church_name.is_empty() {
            path_s.clone()
        } else {
            report.church_name.clone()
        };
        self.console.set_tonewheel_mode(false);
        self.organ = Some(OrganInfo {
            name: name.clone(),
            path: path_s.clone(),
            enclosures: self.console.enclosures().len(),
        });
        self.state.organ_path = Some(path_s);
        let view = arrange::view(&self.console);
        self.presets = Preset::ALL
            .iter()
            .map(|&p| arrange::registration(&view, p))
            .collect();
        if saved {
            self.restore_registration();
        } else if let Some(&preset) =
            Preset::ALL.get(usize::from(self.state.registration).wrapping_sub(1))
        {
            // The Registration parameter was set while the set was still decoding.
            self.apply_preset(preset);
        } else {
            // Draw the app's Foundations registration so the organ sounds at once on every
            // keyboard and the pedal.
            for i in default_stops(&arrange::view(&self.console)) {
                self.console.set_stop(i, true);
            }
        }
        let bank_path = CombinationBank::default_path(&name);
        let mut bank = CombinationBank::load_or_new(&bank_path, &name);
        if !bank_path.try_exists().unwrap_or(true) {
            let odf = self.console.odf_bank();
            if !odf.is_empty() {
                bank.replace_from_odf(&odf);
            }
        }
        self.combos = Some(bank);
        self.capture_registration();
        self.apply_state();
    }

    /// Draw exactly the stops, couplers and tremulants listed in the state.
    fn restore_registration(&mut self) {
        self.console.set_all_stops(false);
        for &i in &self.state.active_stops {
            self.console.set_stop(i, true);
        }
        let couplers = self.console.couplers().len();
        for i in 0..couplers {
            self.console
                .set_coupler(i, self.state.active_couplers.contains(&i));
        }
        let tremulants = self.console.tremulants().len();
        for i in 0..tremulants {
            self.console
                .set_tremulant(i, self.state.active_tremulants.contains(&i));
        }
        if let Some(on) = &self.state.active_switches {
            for (i, _, _) in self.console.panel_switches() {
                self.console.set_switch(i, on.contains(&i));
            }
        }
    }

    /// Copy the console's stops, couplers and tremulants into the state.
    fn capture_registration(&mut self) {
        if self.organ.is_none() {
            return;
        }
        self.state.active_stops = on_indices(self.console.stops().iter().map(|s| s.2));
        self.state.active_couplers = on_indices(self.console.couplers().iter().map(|c| c.1));
        self.state.active_tremulants = on_indices(self.console.tremulants().iter().map(|t| t.1));
        self.state.active_switches = Some(on_switches(&self.console));
        self.state.has_registration = true;
    }

    /// Draw one of the built-in registrations (stops and couplers; swell and tremulants stay).
    pub fn apply_preset(&mut self, preset: Preset) {
        if self.organ.is_none() {
            return;
        }
        let Some(reg) = Preset::ALL
            .iter()
            .position(|&p| p == preset)
            .and_then(|i| self.presets.get(i))
        else {
            return;
        };
        self.console.set_all_stops(false);
        for i in 0..self.console.coupler_count() {
            self.console.set_coupler(i, false);
        }
        for &i in &reg.stops {
            self.console.set_stop(i, true);
        }
        for &i in &reg.couplers {
            self.console.set_coupler(i, true);
        }
    }

    /// Handle MIDI Program Change (`0..=127`):
    /// - `0`: General Cancel (stops, couplers and tremulants off)
    /// - `1..=64`: recall saved General `program - 1`, falling back on `1..=6` to the built-in
    ///   registrations in [`Preset::ALL`] order
    /// - `126`: stepper previous
    /// - `127`: stepper next
    pub fn program_change(&mut self, program: u8) {
        if self.organ.is_none() {
            return;
        }
        // Whatever a Program Change draws, it is no longer the Registration parameter's step.
        self.state.registration = 0;
        match program {
            0 => self.console.general_cancel(),
            // Borrowed, not cloned: this runs on the audio thread.
            1..=64 => {
                let slot = usize::from(program - 1);
                if let Some(reg) = self.combos.as_ref().and_then(|b| b.recall_general(slot)) {
                    self.console.apply_registration(reg);
                } else if let Some(&preset) = Preset::ALL.get(slot) {
                    self.apply_preset(preset);
                }
            }
            126 => {
                if let Some((_, reg)) = self.combos.as_mut().and_then(|b| b.stepper_prev()) {
                    self.console.apply_registration(reg);
                }
            }
            127 => {
                if let Some((_, reg)) = self.combos.as_mut().and_then(|b| b.stepper_next()) {
                    self.console.apply_registration(reg);
                }
            }
            _ => {}
        }
    }

    /// Execute one JSON command from the opt-in CLAP control port (`ORGANCRAFT_CLAP_CONTROL`).
    pub fn execute_control(&mut self, command: &str, params: &Value) -> Result<Value, String> {
        let index = || {
            params
                .get("index")
                .and_then(Value::as_u64)
                .map(|i| i as usize)
                .ok_or("missing 'index'")
        };
        let on = || {
            params
                .get("on")
                .and_then(Value::as_bool)
                .ok_or("missing 'on'")
        };
        match command {
            "craft.health" => Ok(json!({
                "ok": true,
                "name": "organcraft-clap",
                "version": env!("CARGO_PKG_VERSION"),
                "sampled_organ": self.organ.is_some(),
                "voices": self.console.voices(),
            })),
            "organ.console" => {
                let organ = self
                    .organ
                    .as_ref()
                    .ok_or("no organ loaded in CLAP instance")?;
                let stops: Vec<Value> = self
                    .console
                    .stops()
                    .into_iter()
                    .enumerate()
                    .map(|(i, (label, manual, on))| {
                        json!({ "index": i, "label": label, "manual": manual, "on": on })
                    })
                    .collect();
                let named = |v: Vec<(String, bool)>| -> Vec<Value> {
                    v.into_iter()
                        .enumerate()
                        .map(|(i, (name, on))| json!({ "index": i, "name": name, "on": on }))
                        .collect()
                };
                Ok(json!({
                    "church_name": organ.name,
                    "stops": stops,
                    "couplers": named(self.console.couplers()),
                    "tremulants": named(self.console.tremulants()),
                    "switches": self
                        .console
                        .panel_switches()
                        .into_iter()
                        .map(|(i, name, on)| json!({ "index": i, "name": name, "on": on }))
                        .collect::<Vec<_>>(),
                    "master_volume": self.state.master_volume,
                    "swell": self.state.swell,
                    "tremulant": self.state.tremulant,
                    "voices": self.console.voices(),
                }))
            }
            "stop.set" => {
                let (i, on) = (index()?, on()?);
                if i >= self.console.stops().len() {
                    return Err("stop index out of range".into());
                }
                self.console.set_stop(i, on);
                Ok(json!({ "stop": i, "on": on }))
            }
            "stop.set_all" => {
                let on = on()?;
                self.console.set_all_stops(on);
                Ok(json!({ "stops": self.console.stops().len(), "on": on }))
            }
            "coupler.set" => {
                let (i, on) = (index()?, on()?);
                if i >= self.console.couplers().len() {
                    return Err("coupler index out of range".into());
                }
                self.console.set_coupler(i, on);
                Ok(json!({ "coupler": i, "on": on }))
            }
            "enclosure.set" => {
                let pos = params
                    .get("position")
                    .and_then(Value::as_f64)
                    .ok_or("missing 'position'")? as f32;
                let v = self
                    .set_param(PARAM_SWELL, pos)
                    .ok_or("swell param unavailable")?;
                Ok(json!({ "position": v }))
            }
            "tremulant.set" => {
                let on = on()?;
                if let Ok(i) = index() {
                    if i >= self.console.tremulants().len() {
                        return Err("tremulant index out of range".into());
                    }
                    self.console.set_tremulant(i, on);
                    return Ok(json!({ "tremulant": i, "on": on }));
                }
                let _ = self.set_param(PARAM_TREMULANT, if on { 1.0 } else { 0.0 });
                Ok(json!({ "on": on }))
            }
            "registration.set" => {
                let step = params
                    .get("step")
                    .and_then(Value::as_f64)
                    .ok_or("missing 'step'")? as f32;
                let v = self
                    .set_param(PARAM_REGISTRATION, step)
                    .ok_or("registration param unavailable")?;
                Ok(json!({ "step": v }))
            }
            "engine.gain" => {
                let gain = params
                    .get("gain")
                    .and_then(Value::as_f64)
                    .ok_or("missing 'gain'")? as f32;
                let v = self
                    .set_param(PARAM_MASTER_VOLUME, gain)
                    .ok_or("gain param unavailable")?;
                Ok(json!({ "gain": v }))
            }
            "engine.panic" => {
                self.all_notes_off();
                Ok(json!({ "panic": true }))
            }
            "combo.general_cancel" => {
                self.program_change(0);
                Ok(json!({ "cleared": true }))
            }
            "combo.recall" => {
                let slot = params
                    .get("slot")
                    .and_then(Value::as_u64)
                    .ok_or("missing 'slot'")? as u8;
                self.program_change(slot.saturating_add(1).min(64));
                Ok(json!({ "slot": slot }))
            }
            "combo.stepper_next" => {
                self.program_change(127);
                Ok(json!({ "step": "next" }))
            }
            "combo.stepper_prev" => {
                self.program_change(126);
                Ok(json!({ "step": "prev" }))
            }
            "switch.set" => {
                let (i, on) = (index()?, on()?);
                if i >= self.console.switches().len() {
                    return Err("switch index out of range".into());
                }
                self.console.set_switch(i, on);
                Ok(json!({ "switch": i, "on": on }))
            }
            "coupler.set_all" => {
                let on = on()?;
                let n = self.console.coupler_count();
                for i in 0..n {
                    self.console.set_coupler(i, on);
                }
                Ok(json!({ "couplers": n, "on": on }))
            }
            "tremulant.set_all" => {
                let on = on()?;
                let n = self.console.tremulants().len();
                for i in 0..n {
                    self.console.set_tremulant(i, on);
                }
                Ok(json!({ "tremulants": n, "on": on }))
            }
            "tonewheel.drawbar" => {
                let i = index()?;
                if i >= DRAWBARS {
                    return Err(format!("drawbar index 0 to {}", DRAWBARS - 1));
                }
                let pos = params
                    .get("position")
                    .and_then(Value::as_f64)
                    .ok_or("missing 'position' (0 to 8)")? as f32;
                let v = self
                    .set_param(PARAM_DRAWBAR_BASE + i as u32, pos.clamp(0.0, 8.0))
                    .ok_or("drawbar param unavailable")?;
                Ok(json!({ "drawbar": i, "position": v }))
            }
            "tonewheel.rotary" => {
                let fast = params
                    .get("fast")
                    .and_then(Value::as_bool)
                    .ok_or("missing 'fast'")?;
                let v = self
                    .set_param(PARAM_ROTARY_FAST, if fast { 1.0 } else { 0.0 })
                    .ok_or("rotary param unavailable")?;
                Ok(json!({ "fast": v >= 0.5 }))
            }
            "tonewheel.vibrato" => {
                let raw = params
                    .get("mode")
                    .and_then(Value::as_str)
                    .ok_or("missing 'mode' (off, v1, v2, v3, c1, c2, c3)")?;
                let mode = Vibrato::parse(raw)
                    .ok_or("unknown vibrato mode; use off, v1, v2, v3, c1, c2, or c3")?;
                let v = self
                    .set_param(PARAM_VIBRATO, f32::from(mode.to_index()))
                    .ok_or("vibrato param unavailable")?;
                Ok(json!({ "vibrato": Vibrato::from_index(v.round() as u8).as_str() }))
            }
            "combo.store" => {
                let slot = params.get("slot").and_then(Value::as_u64).ok_or(
                    "missing 'slot' (0 to 63, the General recalled by Program Change slot + 1)",
                )? as usize;
                let organ = self
                    .organ
                    .as_ref()
                    .ok_or("no organ loaded in CLAP instance")?;
                let path = CombinationBank::default_path(&organ.name);
                let reg = self.console.registration();
                let bank = self.combos.as_mut().ok_or("no combination bank loaded")?;
                bank.store_general(slot, reg)?;
                bank.save(&path)?;
                Ok(json!({ "slot": slot, "saved": path }))
            }
            "organs.installed" => {
                let organs: Vec<Value> = organcraft_core::library::scan_all(&[])
                    .into_iter()
                    .map(|e| json!({ "name": e.name, "path": e.path, "stops": e.stops }))
                    .collect();
                Ok(json!({ "count": organs.len(), "organs": organs }))
            }
            _ => Err(format!(
                "command '{command}' is not supported by organcraft-clap"
            )),
        }
    }

    pub fn has_sampled_organ(&self) -> bool {
        self.organ.is_some()
    }

    /// Return current value for every parameter in [`PARAMS`] order.
    pub fn param_values(&self) -> [f32; N_PARAMS] {
        let mut out = [0.0f32; N_PARAMS];
        for (i, def) in PARAMS.iter().enumerate() {
            out[i] = self.get_param(def.id).unwrap_or(def.default);
        }
        out
    }

    pub fn get_param(&self, id: u32) -> Option<f32> {
        match id {
            PARAM_MASTER_VOLUME => Some(self.state.master_volume),
            PARAM_SWELL => Some(self.state.swell),
            PARAM_TREMULANT => {
                // With an organ that has tremulants, the parameter shows whether any is on (the
                // editor and control port switch them one by one).
                let trems = self.console.tremulants();
                let on = if self.organ.is_some() && !trems.is_empty() {
                    trems.iter().any(|t| t.1)
                } else {
                    self.state.tremulant
                };
                Some(if on { 1.0 } else { 0.0 })
            }
            PARAM_TREMULANT_RATE => Some(self.state.tremulant_rate_hz),
            PARAM_TREMULANT_DEPTH => Some(self.state.tremulant_depth),
            PARAM_ROTARY_FAST => Some(if self.state.rotary_fast { 1.0 } else { 0.0 }),
            PARAM_REGISTRATION => Some(f32::from(self.state.registration)),
            PARAM_VIBRATO => Some(f32::from(self.state.vibrato)),
            id if (PARAM_DRAWBAR_BASE..PARAM_DRAWBAR_BASE + DRAWBARS as u32).contains(&id) => {
                let idx = (id - PARAM_DRAWBAR_BASE) as usize;
                self.state.drawbars.get(idx).map(|&v| f32::from(v))
            }
            _ => None,
        }
    }

    /// Set one automatable parameter, clamped to its declared range. Returns the clamped value.
    pub fn set_param(&mut self, id: u32, raw: f32) -> Option<f32> {
        let def = param_def(id)?;
        let val = if raw.is_finite() {
            raw.clamp(def.min, def.max)
        } else {
            def.default
        };
        let v = if def.stepped { val.round() } else { val };
        match id {
            PARAM_MASTER_VOLUME => {
                self.state.master_volume = v;
                self.apply_gain();
            }
            PARAM_SWELL => {
                self.state.swell = v;
                self.console.set_expression(v);
                self.apply_gain();
            }
            PARAM_TREMULANT => {
                let on = v >= 0.5;
                self.state.tremulant = on;
                for i in 0..self.console.tremulants().len() {
                    self.console.set_tremulant(i, on);
                }
                self.apply_tremolo();
            }
            PARAM_TREMULANT_RATE => {
                self.state.tremulant_rate_hz = v;
                self.apply_tremolo();
            }
            PARAM_TREMULANT_DEPTH => {
                self.state.tremulant_depth = v;
                self.apply_tremolo();
            }
            PARAM_ROTARY_FAST => {
                self.state.rotary_fast = v >= 0.5;
                self.console.set_tonewheel_rotary(self.state.rotary_fast);
                self.console
                    .set_tonewheel_vibrato(Vibrato::from_index(self.state.vibrato));
            }
            PARAM_REGISTRATION => {
                let step = v as u8;
                // Only a change draws: a host re-sending the same automation value (on play or
                // seek) must not wipe a registration made by hand since.
                if step != self.state.registration {
                    self.state.registration = step;
                    if let Some(&preset) = Preset::ALL.get(usize::from(step).wrapping_sub(1)) {
                        self.apply_preset(preset);
                    }
                }
            }
            PARAM_VIBRATO => {
                let step = (v as u8).min(6);
                self.state.vibrato = step;
                self.console
                    .set_tonewheel_vibrato(Vibrato::from_index(step));
            }
            id if (PARAM_DRAWBAR_BASE..PARAM_DRAWBAR_BASE + DRAWBARS as u32).contains(&id) => {
                let idx = (id - PARAM_DRAWBAR_BASE) as usize;
                let pos = (v as u8).min(8);
                if let Some(slot) = self.state.drawbars.get_mut(idx) {
                    *slot = pos;
                }
                self.console.set_tonewheel_drawbar(idx, pos);
            }
            _ => return None,
        }
        Some(v)
    }

    /// Master gain. An organ without enclosures has nothing for the swell to close, so the
    /// swell acts as a volume pedal on it.
    fn apply_gain(&self) {
        let master = self.state.master_volume;
        let gain = match &self.organ {
            Some(o) if o.enclosures == 0 => master * SAMPLED_GAIN * self.state.swell,
            Some(_) => master * SAMPLED_GAIN,
            None => master * TONEWHEEL_GAIN,
        };
        self.console.set_master_gain(gain);
    }

    fn apply_tremolo(&self) {
        self.console.set_tonewheel_tremolo(
            self.state.tremulant,
            self.state.tremulant_rate_hz,
            self.state.tremulant_depth,
        );
    }

    /// Send every parameter in the state to the console.
    fn apply_state(&mut self) {
        self.console.set_expression(self.state.swell);
        self.apply_gain();
        self.apply_tremolo();
        self.console.set_tonewheel_rotary(self.state.rotary_fast);
        self.console
            .set_tonewheel_vibrato(Vibrato::from_index(self.state.vibrato));
        for (i, &pos) in self.state.drawbars.iter().enumerate() {
            self.console.set_tonewheel_drawbar(i, pos);
        }
    }

    /// A note on a MIDI channel (0-based): channels 0 to 2 play the manuals, 3 the pedal,
    /// through the organ's couplers.
    pub fn note_on(&mut self, channel: u8, note: u8, velocity: f32) {
        if velocity <= 0.0 {
            self.note_off(channel, note);
            return;
        }
        let vel = (velocity * 127.0).round().clamp(1.0, 127.0) as u8;
        self.console
            .midi(&[0x90 | (channel & 0x0F), note & 0x7F, vel]);
    }

    pub fn note_off(&mut self, channel: u8, note: u8) {
        self.console
            .midi(&[0x80 | (channel & 0x0F), note & 0x7F, 0]);
    }

    pub fn all_notes_off(&mut self) {
        self.console.panic();
    }

    /// Render planar stereo audio into `left` and `right` (length = block frame count).
    pub fn render_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        self.renderer.render_planar(left, right);
    }

    /// The state as it would be saved now: the console's registration included.
    pub fn snapshot_state(&self) -> PluginState {
        let mut state = self.state.clone();
        if self.organ.is_some() {
            state.active_stops = on_indices(self.console.stops().iter().map(|s| s.2));
            state.active_couplers = on_indices(self.console.couplers().iter().map(|c| c.1));
            state.active_tremulants = on_indices(self.console.tremulants().iter().map(|t| t.1));
            state.active_switches = Some(on_switches(&self.console));
            state.has_registration = true;
        }
        state
    }

    pub fn save_state_json(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&self.snapshot_state()).map_err(|e| e.to_string())
    }

    pub fn load_state_json(&mut self, bytes: &[u8]) -> Result<(), String> {
        let parsed: PluginState = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        self.state = parsed;
        let loaded = self.organ.as_ref().map(|o| o.path.clone());
        match (self.state.organ_path.clone(), loaded) {
            // Same organ: no reload, just its registration.
            (Some(path), Some(cur)) if path == cur => {
                if self.state.has_registration || !self.state.active_stops.is_empty() {
                    self.restore_registration();
                }
            }
            // A project without a set: the tonewheel voice, whatever was loaded before.
            (None, Some(_)) => self.reset_console(),
            (None, None) => {}
            (Some(path), _) => {
                // Not activated yet: `activate` decodes it once, at the host's rate.
                if self.activated {
                    // A package organ is `set.orgue::Organ.organ`, not a file name itself.
                    if organcraft_core::source::exists(Path::new(&path)) {
                        // Decoded by the loader; silence meanwhile, not the previous organ.
                        if self.organ.is_some() {
                            self.reset_console();
                        }
                        self.want(path);
                    } else {
                        // Missing set: play the tonewheel voice, but keep the path and the saved
                        // registration in the state so the project still has them when the set
                        // is back.
                        self.reset_console();
                        self.state.organ_path = Some(path);
                    }
                } else if self.organ.is_some() {
                    self.reset_console();
                }
            }
        }
        self.apply_state();
        Ok(())
    }
}

/// The panel switches (not a stop's drawknob) that are on.
fn on_switches(console: &Console) -> Vec<usize> {
    console
        .panel_switches()
        .into_iter()
        .filter_map(|(i, _, on)| on.then_some(i))
        .collect()
}

fn on_indices(flags: impl Iterator<Item = bool>) -> Vec<usize> {
    flags
        .enumerate()
        .filter_map(|(i, on)| on.then_some(i))
        .collect()
}

/// The stops drawn when a set is loaded without saved stops: the app's Foundations preset (8'
/// and 4' flues on the main and second keyboard, 16' and 8' flues in the pedal), plus one
/// unison stop on every keyboard left silent, so every MIDI channel plays.
fn default_stops(view: &OrganView) -> Vec<usize> {
    let mut drawn = arrange::registration(view, Preset::Foundations).stops;
    // Foundations registers the main and second keyboard; a DAW part may be on any channel, so
    // every other keyboard (and a pedal the arranger left empty) gets one quiet unison stop:
    // its first 8' flue (16' in the pedal), else its first stop.
    for (m, (_, is_pedal, _, _)) in view.manuals.iter().enumerate() {
        if drawn
            .iter()
            .any(|&i| view.stops.get(i).is_some_and(|s| s.1 == m))
        {
            continue;
        }
        let unison = if *is_pedal { 16.0 } else { 8.0 };
        let on_manual = || view.stops.iter().enumerate().filter(|(_, s)| s.1 == m);
        let pick = on_manual()
            .find(|(_, s)| {
                matches!(
                    arrange::family(&s.0),
                    arrange::Family::Flute | arrange::Family::Principal
                ) && arrange::footage(&s.0) == Some(unison)
            })
            .or_else(|| on_manual().next())
            .map(|(i, _)| i);
        drawn.extend(pick);
    }
    drawn.sort_unstable();
    drawn.dedup();
    drawn
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::path::PathBuf;

    const SR: f32 = 48_000.0;

    /// A 16-bit mono WAV of `secs` seconds of a sine at `hz`.
    fn sine_wav(hz: f32, secs: f32) -> Vec<u8> {
        let n = (SR * secs) as usize;
        let mut pcm = Vec::with_capacity(n * 2);
        for i in 0..n {
            let x = (std::f32::consts::TAU * hz * i as f32 / SR).sin() * 0.5;
            pcm.extend_from_slice(&((x * 32_767.0) as i16).to_le_bytes());
        }
        let mut w = Vec::new();
        w.extend_from_slice(b"RIFF");
        w.extend_from_slice(&(36 + pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(b"WAVEfmt ");
        w.extend_from_slice(&16u32.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&1u16.to_le_bytes());
        w.extend_from_slice(&(SR as u32).to_le_bytes());
        w.extend_from_slice(&(SR as u32 * 2).to_le_bytes());
        w.extend_from_slice(&2u16.to_le_bytes());
        w.extend_from_slice(&16u16.to_le_bytes());
        w.extend_from_slice(b"data");
        w.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
        w.extend_from_slice(&pcm);
        w
    }

    /// Two manuals (Great on channel 1, Swell on channel 2), one stop each, and a Swell to
    /// Great coupler. Written to a temp folder; returns the `.organ` path.
    #[test]
    fn panel_switches_skip_knob_switches_and_are_saved_with_the_project() {
        let path = synthetic_organ_with("panelswitch", true);
        let mut e = ClapOrganEngine::new(SR);
        e.activate(SR);
        e.load_organ_path(&path).unwrap();
        let panel = e.console().panel_switches();
        assert_eq!(
            panel.len(),
            1,
            "only the shared switch, not the knob switch: {panel:?}"
        );
        let (intro, _, on) = panel[0].clone();
        assert!(on, "the shared switch is on by default");
        e.console().set_switch(intro, false);
        let saved = e.save_state_json().unwrap();
        let mut f = ClapOrganEngine::new(SR);
        f.load_state_json(&saved).unwrap();
        f.activate(SR);
        f.load_wanted_now();
        assert!(
            !f.console().panel_switches()[0].2,
            "the switch came back on after reload"
        );
    }

    #[test]
    fn control_port_switches_whole_divisions_and_the_tonewheel() {
        let path = synthetic_organ_with("ctlport", true);
        let mut e = ClapOrganEngine::new(SR);
        e.activate(SR);
        // Without a set: the tonewheel commands work.
        let r = e
            .execute_control("tonewheel.drawbar", &json!({ "index": 3, "position": 6 }))
            .unwrap();
        assert_eq!(r["position"], json!(6.0));
        assert!(e
            .execute_control("tonewheel.drawbar", &json!({ "index": 9, "position": 1 }))
            .is_err());
        let r = e
            .execute_control("tonewheel.rotary", &json!({ "fast": true }))
            .unwrap();
        assert_eq!(r["fast"], json!(true));
        e.load_organ_path(&path).unwrap();
        let r = e
            .execute_control("coupler.set_all", &json!({ "on": true }))
            .unwrap();
        assert_eq!(r["couplers"], json!(1));
        assert!(e.console().couplers().iter().all(|c| c.1));
        e.execute_control("tremulant.set_all", &json!({ "on": false }))
            .unwrap();
        let c = e.execute_control("organ.console", &json!({})).unwrap();
        let sw = c["switches"][0]["index"].as_u64().unwrap();
        e.execute_control("switch.set", &json!({ "index": sw, "on": false }))
            .unwrap();
        assert!(!e.console().panel_switches()[0].2);
        assert!(e
            .execute_control("switch.set", &json!({ "index": 99, "on": true }))
            .is_err());
        assert!(e.execute_control("no.such", &json!({})).is_err());
    }

    pub(crate) fn synthetic_organ(tag: &str) -> PathBuf {
        synthetic_organ_with(tag, false)
    }

    /// With `switches`, the Swell's flute sounds only through `Function=And` switches, the way
    /// Pitea and other modern sets wire their drawknobs: a shared "Introduction" switch (on by
    /// default) and the stop's own knob switch (off).
    pub(crate) fn synthetic_organ_with(tag: &str, switches: bool) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("organcraft-clap-{tag}-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("pipes")).unwrap();
        for (name, hz) in [
            ("g60", 261.6),
            ("g61", 277.2),
            ("s60", 523.3),
            ("s61", 554.4),
        ] {
            std::fs::write(dir.join(format!("pipes/{name}.wav")), sine_wav(hz, 2.0)).unwrap();
        }
        let mut odf = "[Organ]\nChurchName=Test Chapel\nNumberOfManuals=2\nHasPedals=N\n\
            [Manual001]\nName=Great\nNumberOfLogicalKeys=2\nFirstAccessibleKeyLogicalKeyNumber=1\n\
            FirstAccessibleKeyMIDINoteNumber=60\nNumberOfAccessibleKeys=2\nNumberOfStops=1\n\
            Stop001=001\nNumberOfCouplers=1\nCoupler001=001\n\
            [Manual002]\nName=Swell\nNumberOfLogicalKeys=2\nFirstAccessibleKeyLogicalKeyNumber=1\n\
            FirstAccessibleKeyMIDINoteNumber=60\nNumberOfAccessibleKeys=2\nNumberOfStops=1\n\
            Stop001=002\n\
            [Stop001]\nName=Principal 8\nNumberOfLogicalPipes=2\n\
            FirstAccessiblePipeLogicalKeyNumber=1\nNumberOfAccessiblePipes=2\n\
            Pipe001=pipes\\g60.wav\nPipe002=pipes\\g61.wav\n\
            [Stop002]\nName=Flute 8\nNumberOfLogicalPipes=2\n\
            FirstAccessiblePipeLogicalKeyNumber=1\nNumberOfAccessiblePipes=2\n\
            Pipe001=pipes\\s60.wav\nPipe002=pipes\\s61.wav\n\
            [Coupler001]\nName=Swell to Great\nUnisonOff=N\nDestinationManual=002\n\
            DestinationKeyshift=0\n"
            .to_owned();
        if switches {
            odf = odf.replace("HasPedals=N\n", "HasPedals=N\nNumberOfSwitches=2\n");
            odf = odf.replace(
                "[Stop002]\nName=Flute 8\n",
                "[Stop002]\nName=Flute 8\nFunction=And\nSwitchCount=2\nSwitch001=001\n\
                 Switch002=002\n",
            );
            odf.push_str(
                "[Switch001]\nName=Introduction\nDefaultToEngaged=Y\n\
                 [Switch002]\nName=Flute 8\nDefaultToEngaged=N\n",
            );
            // A "stopknob noise" stop on the same knob switch, as real sets wire them: the knob
            // switch is then no longer private to the flute.
            odf = odf.replace(
                "NumberOfStops=1\n\
            Stop001=002\n",
                "NumberOfStops=2\nStop001=002\nStop002=003\n",
            );
            odf.push_str(
                "[Stop003]\nName=Flute stopknob noise\nFunction=And\nSwitchCount=2\n\
                 Switch001=001\nSwitch002=002\nNumberOfLogicalPipes=2\n\
                 FirstAccessiblePipeLogicalKeyNumber=1\nNumberOfAccessiblePipes=2\n\
                 Pipe001=pipes\\s60.wav\nPipe002=pipes\\s61.wav\n",
            );
        }
        let path = dir.join("Test.organ");
        std::fs::write(&path, odf).unwrap();
        path
    }

    fn rms(e: &mut ClapOrganEngine, frames: usize) -> f32 {
        let (mut l, mut r) = (vec![0.0; frames], vec![0.0; frames]);
        e.render_stereo(&mut l, &mut r);
        (l.iter().chain(&r).map(|x| x * x).sum::<f32>() / (2 * frames) as f32).sqrt()
    }

    #[test]
    fn couplers_and_stop_changes_reach_held_keys() {
        let path = synthetic_organ("coupler");
        let mut e = ClapOrganEngine::new(SR);
        e.load_organ_path(&path).unwrap();
        let c = e.console();
        assert_eq!(c.couplers().len(), 1);
        // Only the Swell's flute drawn, coupler off: a Great key is silent.
        c.set_all_stops(false);
        c.set_coupler(0, false);
        c.set_stop(1, true);
        e.note_on(0, 60, 1.0);
        assert!(rms(&mut e, 4800) < 1e-4, "Great key sounded without a stop");
        // Coupler drawn while the key is held: the Swell's flute speaks on the Great key.
        e.console().set_coupler(0, true);
        let _ = rms(&mut e, 480);
        assert!(
            rms(&mut e, 4800) > 0.01,
            "coupler did not reach the held key"
        );
        // Coupler off again: silent after the release.
        e.console().set_coupler(0, false);
        let _ = rms(&mut e, 48_000);
        assert!(
            rms(&mut e, 4800) < 1e-3,
            "coupler release left a note sounding"
        );
        // A stop drawn under the held key speaks at once.
        e.console().set_stop(0, true);
        let _ = rms(&mut e, 480);
        assert!(
            rms(&mut e, 4800) > 0.01,
            "stop drawn under a held key stayed silent"
        );
        e.note_off(0, 60);
        // State keeps the coupler and stop lists.
        e.console().set_coupler(0, true);
        let saved = e.save_state_json().unwrap();
        let state: PluginState = serde_json::from_slice(&saved).unwrap();
        assert_eq!(state.active_couplers, vec![0]);
        assert_eq!(state.active_stops, vec![0, 1]);
        assert!(state.has_registration);
        // A fresh instance restores exactly that, not the default registration.
        let mut f = ClapOrganEngine::new(SR);
        f.load_state_json(&saved).unwrap();
        assert!(!f.has_sampled_organ(), "decoded before activate");
        f.activate(SR);
        f.load_wanted_now();
        assert_eq!(
            f.console()
                .couplers()
                .iter()
                .map(|c| c.1)
                .collect::<Vec<_>>(),
            vec![true]
        );
        assert_eq!(
            f.console().stops().iter().map(|s| s.2).collect::<Vec<_>>(),
            vec![true, true]
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn a_stop_wired_through_switches_draws_with_its_knob_switch() {
        let path = synthetic_organ_with("switches", true);
        let mut e = ClapOrganEngine::new(SR);
        e.load_organ_path(&path).unwrap();
        let c = e.console();
        c.set_all_stops(false);
        assert!(c.stops().iter().all(|s| !s.2));
        assert_eq!(
            c.switches().iter().map(|s| s.1).collect::<Vec<_>>(),
            vec![true, false]
        );
        e.note_on(1, 60, 1.0);
        assert!(rms(&mut e, 4800) < 1e-4, "flute sounded with its knob in");
        // Drawing the stop turns its own switch on, under the held key.
        e.console().set_stop(1, true);
        assert_eq!(
            e.console()
                .switches()
                .iter()
                .map(|s| s.1)
                .collect::<Vec<_>>(),
            vec![true, true]
        );
        assert!(e.console().stops()[1].2);
        let _ = rms(&mut e, 480);
        assert!(rms(&mut e, 4800) > 0.01, "drawn flute stayed silent");
        // The shared switch still gates it.
        e.console().set_switch(0, false);
        let _ = rms(&mut e, 48_000);
        assert!(
            rms(&mut e, 4800) < 1e-3,
            "flute sounded with its switch chain off"
        );
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// One note schedule rendered as one block per event span, and again in random small
    /// blocks (1 to 300 frames, as a live host with small buffers would): the output must match.
    fn render_schedule(e: &mut ClapOrganEngine, blocks: &mut dyn FnMut() -> usize) -> Vec<f32> {
        let total = 48_000;
        let events: [(usize, u8, u8, bool); 6] = [
            (0, 0, 60, true),
            (1_003, 1, 61, true),
            (9_999, 0, 61, true),
            (20_000, 0, 60, false),
            (31_234, 1, 61, false),
            (40_001, 0, 61, false),
        ];
        let mut out = vec![0.0f32; total * 2];
        let (mut at, mut next) = (0usize, 0usize);
        while at < total {
            while next < events.len() && events[next].0 == at {
                let (_, ch, note, on) = events[next];
                if on {
                    e.note_on(ch, note, 0.8);
                } else {
                    e.note_off(ch, note);
                }
                next += 1;
            }
            let limit = events.get(next).map_or(total, |ev| ev.0);
            let n = blocks().min(limit - at).max(1);
            let (l, r) = out.split_at_mut(total);
            e.render_stereo(&mut l[at..at + n], &mut r[at..at + n]);
            at += n;
        }
        out
    }

    fn assert_block_size_invariant(make: &dyn Fn() -> ClapOrganEngine) {
        let big = render_schedule(&mut make(), &mut || usize::MAX);
        let mut seed = 0x2545_f491_u32;
        let small = render_schedule(&mut make(), &mut || {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            1 + (seed % 300) as usize
        });
        let energy: f32 = big.iter().map(|x| x * x).sum();
        assert!(energy > 1.0, "schedule rendered silence");
        let worst = big
            .iter()
            .zip(&small)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0f32, f32::max);
        assert!(
            worst < 1e-4,
            "small blocks differ from one block by {worst}"
        );
    }

    #[test]
    fn small_blocks_render_the_same_as_one_block_tonewheel() {
        assert_block_size_invariant(&|| ClapOrganEngine::new(SR));
    }

    #[test]
    fn small_blocks_render_the_same_as_one_block_organ() {
        let path = synthetic_organ("blocks");
        assert_block_size_invariant(&|| {
            let mut e = ClapOrganEngine::new(SR);
            e.load_organ_path(&path).unwrap();
            e.console().set_coupler(0, true);
            e
        });
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn registration_param_draws_a_preset_and_names_its_steps() {
        let path = synthetic_organ("registration");
        let mut e = ClapOrganEngine::new(SR);
        e.load_organ_path(&path).unwrap();
        e.console().set_all_stops(false);
        assert_eq!(e.set_param(PARAM_REGISTRATION, 4.2), Some(4.0));
        assert!(
            e.console().stops().iter().any(|s| s.2),
            "Foundations drew no stop"
        );
        assert_eq!(e.get_param(PARAM_REGISTRATION), Some(4.0));
        // Program Change 0 is General Cancel.
        e.program_change(0);
        assert!(e.console().stops().iter().all(|s| !s.2));
        // The control port reaches registrations and couplers.
        e.execute_control("registration.set", &json!({ "step": 4 }))
            .unwrap();
        assert!(e.console().stops().iter().any(|s| s.2));
        e.execute_control("coupler.set", &json!({ "index": 0, "on": true }))
            .unwrap();
        assert!(e.console().couplers()[0].1);
        let console = e.execute_control("organ.console", &json!({})).unwrap();
        assert_eq!(console["couplers"][0]["on"], json!(true));
        assert!(e
            .execute_control("coupler.set", &json!({ "index": 9, "on": true }))
            .is_err());
        // A host re-sending the same step does not wipe a hand registration.
        e.console().set_all_stops(false);
        let _ = e.set_param(PARAM_REGISTRATION, 4.0);
        assert!(e.console().stops().iter().all(|s| !s.2), "re-send re-drew");
        // A project without a set unloads the organ.
        let tonewheel = serde_json::to_vec(&PluginState::default()).unwrap();
        e.load_state_json(&tonewheel).unwrap();
        assert!(!e.has_sampled_organ());
        let _ = std::fs::remove_dir_all(path.parent().unwrap());
    }

    /// Full organ, every coupler, 48 keys held over four channels: no message lost on the way
    /// to the renderer, and faster than real time with 64-frame blocks. Needs a big sample set
    /// in `ORGANCRAFT_TEST_ORGAN` (a `.organ` path or `set.orgue::Organ.organ`); skipped
    /// otherwise.
    #[test]
    fn full_organ_tutti_renders_faster_than_real_time() {
        let Ok(path) = std::env::var("ORGANCRAFT_TEST_ORGAN") else {
            eprintln!("ORGANCRAFT_TEST_ORGAN not set: skipped");
            return;
        };
        let mut e = ClapOrganEngine::new(SR);
        e.load_organ_path(Path::new(&path)).unwrap();
        // Channel 1 (the first keyboard) is there on every organ.
        e.note_on(0, 60, 1.0);
        assert!(rms(&mut e, 9600) > 1e-3, "default registration is silent");
        e.note_off(0, 60);
        e.console().set_all_stops(true);
        for i in 0..e.console().couplers().len() {
            e.console().set_coupler(i, true);
        }
        let secs = 5.0;
        let frames = (SR * secs) as usize;
        let (mut l, mut r) = (vec![0.0; 64], vec![0.0; 64]);
        let t0 = std::time::Instant::now();
        let mut peak_voices = 0;
        for block in 0..frames / 64 {
            // The chord arrives one note per block, as from a player.
            if block < 48 {
                let ch = (block % 4) as u8;
                e.note_on(ch, 36 + (block as u8 / 4) * 3, 1.0);
            }
            e.render_stereo(&mut l, &mut r);
            peak_voices = peak_voices.max(e.console().voices());
        }
        let took = t0.elapsed().as_secs_f32();
        let dropped = e.console().dropped_messages();
        eprintln!("{peak_voices} voices, {dropped} dropped: {secs} s of audio in {took:.2} s");
        assert_eq!(dropped, 0, "messages to the renderer were dropped");
        // Pitea gives about 930, the small Burea choir organ about 120.
        assert!(peak_voices > 100, "only {peak_voices} voices");
        assert!(took < secs, "slower than real time: {took} s for {secs} s");
    }
}
