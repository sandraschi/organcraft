//! Real-time organ synthesis and sampled-pipe playback engine for the CLAP plug-in.
//!
//! When a GrandOrgue `.organ` / `.orgue` sample set is loaded (via saved project state or the
//! `ORGANCRAFT_ORGAN` environment variable on `activate`), MIDI notes play the sampled pipes
//! through [`organcraft_dsp::sampler::Sampler`]. When no sample set is loaded, MIDI notes play
//! the built-in zero-config 9-drawbar [`TonewheelEngine`] through [`WindchestModel`] and
//! [`DualRotorCabinet`] so the plug-in sounds immediately in any DAW.

use crate::params::{
    param_def, PluginState, N_PARAMS, PARAMS, PARAM_DRAWBAR_BASE, PARAM_MASTER_VOLUME,
    PARAM_ROTARY_FAST, PARAM_SWELL, PARAM_TREMULANT, PARAM_TREMULANT_DEPTH, PARAM_TREMULANT_RATE,
};
use organcraft_core::arrange::{self, OrganView, Preset};
use organcraft_core::combinations::{CombinationBank, Registration};
use organcraft_core::engine::{load_organ, manual_for_channel, LoadedOrgan};
use organcraft_dsp::sampler::{Sampler, GROUPS};
use organcraft_dsp::{DualRotorCabinet, TonewheelEngine, WindchestModel, DRAWBARS};
use serde_json::{json, Value};
use std::path::Path;

const SAMPLER_VOICES: usize = 512;
/// Sampled sets are recorded hot: at the default master volume (0.85) this puts a set at the
/// level the app plays it (master 0.25), so a full registration does not clip the bus.
const SAMPLED_GAIN: f32 = 0.3;
const MAX_BLOCK_FRAMES: usize = 4096;

/// Organ engine owned by one CLAP plug-in instance.
pub struct ClapOrganEngine {
    sample_rate: f32,
    state: PluginState,
    sampler: Sampler,
    tonewheel: TonewheelEngine,
    cabinet: DualRotorCabinet,
    windchest: WindchestModel,
    organ: Option<LoadedOrgan>,
    combos: Option<CombinationBank>,
    drawn_stops: Vec<bool>,
    interleaved_scratch: Vec<f32>,
}

impl ClapOrganEngine {
    pub fn new(sample_rate: f32) -> Self {
        let sr = sample_rate.max(8_000.0);
        let mut eng = Self {
            sample_rate: sr,
            state: PluginState::default(),
            sampler: Sampler::new(SAMPLER_VOICES, sr),
            tonewheel: TonewheelEngine::new(sr),
            cabinet: DualRotorCabinet::default(),
            windchest: WindchestModel::default(),
            organ: None,
            combos: None,
            drawn_stops: Vec::new(),
            interleaved_scratch: vec![0.0; MAX_BLOCK_FRAMES * 2],
        };
        eng.apply_state_to_dsp();
        eng
    }

    /// Re-initialise DSP state for a new host sample rate (called on `activate`).
    pub fn set_sample_rate(&mut self, sample_rate: f32) {
        let sr = sample_rate.max(8_000.0);
        if (self.sample_rate - sr).abs() < 1.0 {
            return;
        }
        self.sample_rate = sr;
        self.sampler = Sampler::new(SAMPLER_VOICES, sr);
        self.tonewheel = TonewheelEngine::new(sr);
        self.apply_state_to_dsp();
        if let Some(path) = self.state.organ_path.clone() {
            let _ = self.load_organ_path(Path::new(&path));
        }
    }

    /// Load a GrandOrgue `.organ` or `.orgue` sample set on the main thread.
    pub fn load_organ_path(&mut self, path: &Path) -> Result<(), String> {
        let loaded = load_organ(path, self.sample_rate as u32).map_err(|e| e.to_string())?;
        let stop_count = loaded.stops.len();
        let mut drawn = vec![false; stop_count];
        if self.state.active_stops.is_empty() {
            // Draw the app's Foundations registration so the organ sounds at once on every
            // keyboard and the pedal.
            for i in default_stops(&loaded) {
                if let Some(slot) = drawn.get_mut(i) {
                    *slot = true;
                }
            }
        } else {
            for &idx in &self.state.active_stops {
                if let Some(slot) = drawn.get_mut(idx) {
                    *slot = true;
                }
            }
        }
        self.state.organ_path = Some(path.display().to_string());
        self.state.active_stops = drawn
            .iter()
            .enumerate()
            .filter_map(|(i, &on)| on.then_some(i))
            .collect();
        self.drawn_stops = drawn;
        let organ_id = if loaded.report.church_name.is_empty() {
            path.display().to_string()
        } else {
            loaded.report.church_name.clone()
        };
        let combo_path = CombinationBank::default_path(&organ_id);
        self.combos = Some(CombinationBank::load_or_new(&combo_path, &organ_id));
        self.organ = Some(loaded);
        self.sampler.all_off();
        self.apply_state_to_dsp();
        Ok(())
    }

    /// Sync `state.active_stops` from `drawn_stops`.
    fn sync_active_stops(&mut self) {
        self.state.active_stops = self
            .drawn_stops
            .iter()
            .enumerate()
            .filter_map(|(i, &on)| on.then_some(i))
            .collect();
    }

    /// Apply a saved `Registration` snapshot (by ODF stop group id) to the loaded organ.
    pub fn apply_registration(&mut self, reg: &Registration) {
        let Some(organ) = &self.organ else {
            return;
        };
        for (i, stop) in organ.stops.iter().enumerate() {
            if let Some(slot) = self.drawn_stops.get_mut(i) {
                *slot = reg
                    .stops
                    .iter()
                    .any(|g| g.eq_ignore_ascii_case(&stop.group));
            }
        }
        self.sync_active_stops();
    }

    /// Apply one of the 6 built-in arranger registration presets.
    pub fn apply_preset(&mut self, preset: Preset) {
        let Some(organ) = &self.organ else {
            return;
        };
        let view = organ_view(organ);
        let reg = arrange::registration(&view, preset);
        self.drawn_stops.fill(false);
        for i in reg.stops {
            if let Some(slot) = self.drawn_stops.get_mut(i) {
                *slot = true;
            }
        }
        self.sync_active_stops();
    }

    /// Handle MIDI Program Change (`0..=127`):
    /// - `0`: General Cancel (clear all stops)
    /// - `1..=64`: Recall saved General `program - 1`, falling back on `1..=6` to built-in
    ///   registration presets (Foundations, Plenum, Quiet, Solo, Tutti, PedalSolo)
    /// - `126`: Stepper Previous
    /// - `127`: Stepper Next
    pub fn program_change(&mut self, program: u8) {
        if self.organ.is_none() {
            return;
        }
        match program {
            0 => {
                self.drawn_stops.fill(false);
                self.sync_active_stops();
            }
            1..=64 => {
                let slot = usize::from(program - 1);
                if let Some(reg) = self
                    .combos
                    .as_ref()
                    .and_then(|b| b.recall_general(slot))
                    .cloned()
                {
                    self.apply_registration(&reg);
                } else if let Some(&preset) = Preset::ALL.get(slot) {
                    self.apply_preset(preset);
                }
            }
            126 => {
                if let Some(reg) = self
                    .combos
                    .as_mut()
                    .and_then(|b| b.stepper_prev().map(|(_, r)| r.clone()))
                {
                    self.apply_registration(&reg);
                }
            }
            127 => {
                if let Some(reg) = self
                    .combos
                    .as_mut()
                    .and_then(|b| b.stepper_next().map(|(_, r)| r.clone()))
                {
                    self.apply_registration(&reg);
                }
            }
            _ => {}
        }
    }

    /// Execute one JSON command from the opt-in CLAP control port (`ORGANCRAFT_CLAP_CONTROL`).
    pub fn execute_control(&mut self, command: &str, params: &Value) -> Result<Value, String> {
        match command {
            "craft.health" => Ok(json!({
                "ok": true,
                "name": "organcraft-clap",
                "version": env!("CARGO_PKG_VERSION"),
                "sampled_organ": self.organ.is_some(),
            })),
            "organ.console" => {
                let organ = self
                    .organ
                    .as_ref()
                    .ok_or("no organ loaded in CLAP instance")?;
                let stops: Vec<Value> = organ
                    .stops
                    .iter()
                    .enumerate()
                    .map(|(i, s)| {
                        json!({
                            "index": i,
                            "group": s.group,
                            "label": s.label,
                            "manual": s.manual,
                            "on": self.drawn_stops.get(i).copied().unwrap_or(false),
                        })
                    })
                    .collect();
                Ok(json!({
                    "church_name": organ.def.church_name,
                    "stops": stops,
                    "master_volume": self.state.master_volume,
                    "swell": self.state.swell,
                    "tremulant": self.state.tremulant,
                }))
            }
            "stop.set" => {
                let idx = params
                    .get("index")
                    .and_then(Value::as_u64)
                    .ok_or("missing 'index'")? as usize;
                let on = params
                    .get("on")
                    .and_then(Value::as_bool)
                    .ok_or("missing 'on'")?;
                let slot = self
                    .drawn_stops
                    .get_mut(idx)
                    .ok_or("stop index out of range")?;
                *slot = on;
                self.sync_active_stops();
                Ok(json!({ "stop": idx, "on": on }))
            }
            "stop.set_all" => {
                let on = params
                    .get("on")
                    .and_then(Value::as_bool)
                    .ok_or("missing 'on'")?;
                self.drawn_stops.fill(on);
                self.sync_active_stops();
                Ok(json!({ "stops": self.drawn_stops.len(), "on": on }))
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
                let on = params
                    .get("on")
                    .and_then(Value::as_bool)
                    .ok_or("missing 'on'")?;
                let _ = self.set_param(PARAM_TREMULANT, if on { 1.0 } else { 0.0 });
                Ok(json!({ "on": on }))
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
            PARAM_TREMULANT => Some(if self.state.tremulant { 1.0 } else { 0.0 }),
            PARAM_TREMULANT_RATE => Some(self.state.tremulant_rate_hz),
            PARAM_TREMULANT_DEPTH => Some(self.state.tremulant_depth),
            PARAM_ROTARY_FAST => Some(if self.state.rotary_fast { 1.0 } else { 0.0 }),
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
        let clamped = if def.stepped { val.round() } else { val };
        match id {
            PARAM_MASTER_VOLUME => self.state.master_volume = clamped,
            PARAM_SWELL => self.state.swell = clamped,
            PARAM_TREMULANT => self.state.tremulant = clamped >= 0.5,
            PARAM_TREMULANT_RATE => self.state.tremulant_rate_hz = clamped,
            PARAM_TREMULANT_DEPTH => self.state.tremulant_depth = clamped,
            PARAM_ROTARY_FAST => self.state.rotary_fast = clamped >= 0.5,
            id if (PARAM_DRAWBAR_BASE..PARAM_DRAWBAR_BASE + DRAWBARS as u32).contains(&id) => {
                let idx = (id - PARAM_DRAWBAR_BASE) as usize;
                if let Some(slot) = self.state.drawbars.get_mut(idx) {
                    *slot = (clamped as u8).min(8);
                }
            }
            _ => return None,
        }
        self.apply_state_to_dsp();
        Some(clamped)
    }

    fn apply_state_to_dsp(&mut self) {
        for (i, &pos) in self.state.drawbars.iter().enumerate() {
            self.tonewheel.set_drawbar(i, pos);
        }
        self.cabinet.set_fast(self.state.rotary_fast);
        self.windchest.tremulant_active = self.state.tremulant;
        self.windchest.tremulant_rate_hz = self.state.tremulant_rate_hz;
        self.windchest.tremulant_depth = self.state.tremulant_depth;
        let period_s = 1.0 / self.state.tremulant_rate_hz.max(0.5);
        for g in 0..GROUPS {
            self.sampler.set_group_gain(g, self.state.swell);
            self.sampler.set_group_tremulant(
                g,
                self.state.tremulant,
                period_s,
                self.state.tremulant_depth,
            );
        }
    }

    /// Trigger a note on a MIDI channel (0-based: 0..=2 = manuals, 3 = pedal).
    pub fn note_on(&mut self, channel: u8, note: u8, velocity: f32) {
        if velocity <= 0.0 {
            self.note_off(channel, note);
            return;
        }
        if let Some(organ) = &self.organ {
            // A channel the organ has no manual for (an organ without pedal, channel 4) is silent.
            let Some(target_manual) = manual_for_channel(&organ.def, channel) else {
                return;
            };
            let voice_id = voice_key(channel, note);
            for (idx, stop) in organ.stops.iter().enumerate() {
                if !self.drawn_stops.get(idx).copied().unwrap_or(false) {
                    continue;
                }
                if stop.manual == target_manual {
                    for pipe in stop.pipes(note) {
                        let _ = self.sampler.note_on(voice_id, pipe.clone());
                    }
                }
            }
        } else {
            self.tonewheel.set_key(note, true);
        }
    }

    pub fn note_off(&mut self, channel: u8, note: u8) {
        if self.organ.is_some() {
            self.sampler.note_off(voice_key(channel, note));
        } else {
            self.tonewheel.set_key(note, false);
        }
    }

    pub fn all_notes_off(&mut self) {
        self.sampler.all_off();
        for n in 0..128u8 {
            self.tonewheel.set_key(n, false);
        }
    }

    /// Render planar stereo audio into `left` and `right` (length = block frame count).
    /// Zero heap allocations on the audio thread.
    pub fn render_stereo(&mut self, left: &mut [f32], right: &mut [f32]) {
        let frames = left.len().min(right.len());
        if frames == 0 {
            return;
        }
        let master = self.state.master_volume;
        if self.organ.is_some() {
            let master = master * SAMPLED_GAIN;
            let mut offset = 0;
            while offset < frames {
                let chunk = (frames - offset).min(MAX_BLOCK_FRAMES);
                let slice = &mut self.interleaved_scratch[..chunk * 2];
                slice.fill(0.0);
                let _ = self.sampler.process(slice);
                for i in 0..chunk {
                    left[offset + i] = slice[i * 2] * master;
                    right[offset + i] = slice[i * 2 + 1] * master;
                }
                offset += chunk;
            }
        } else {
            let swell = self.state.swell;
            let sr = self.sample_rate;
            for i in 0..frames {
                let pressure = self.windchest.process_frame(sr);
                let mono = self.tonewheel.process_sample() * pressure * swell;
                let (l, r) = self.cabinet.process_sample(mono, sr);
                left[i] = l * master;
                right[i] = r * master;
            }
        }
    }

    pub fn save_state_json(&self) -> Result<Vec<u8>, String> {
        serde_json::to_vec(&self.state).map_err(|e| e.to_string())
    }

    pub fn load_state_json(&mut self, bytes: &[u8]) -> Result<(), String> {
        let parsed: PluginState = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        self.state = parsed;
        self.apply_state_to_dsp();
        if let Some(path) = self.state.organ_path.clone() {
            // A package organ is `set.orgue::Organ.organ`, which is not a file name itself.
            let p = Path::new(&path);
            if organcraft_core::source::exists(p) {
                let _ = self.load_organ_path(p);
            }
        }
        Ok(())
    }
}

fn organ_view(organ: &LoadedOrgan) -> OrganView {
    OrganView {
        manuals: organ
            .def
            .manuals
            .iter()
            .map(|m| {
                (
                    m.name.clone(),
                    m.is_pedal,
                    u8::try_from(m.first_midi_note).unwrap_or(36),
                    u8::try_from(m.keys).unwrap_or(61),
                )
            })
            .collect(),
        stops: organ
            .stops
            .iter()
            .map(|s| (s.label.clone(), s.manual, false))
            .collect(),
        couplers: Vec::new(),
    }
}

/// The stops drawn when a set is loaded without saved stops: the app's Foundations preset (8'
/// and 4' flues on the main and second keyboard, 16' and 8' flues in the pedal), plus one
/// unison stop on every keyboard left silent, so every MIDI channel plays.
fn default_stops(organ: &LoadedOrgan) -> Vec<usize> {
    let view = organ_view(organ);
    let mut drawn = arrange::registration(&view, Preset::Foundations).stops;
    // Foundations registers the main and second keyboard; a DAW part may be on any channel, so
    // every other keyboard (and a pedal the arranger left empty) gets one quiet unison stop:
    // its first 8' flue (16' in the pedal), else its first stop.
    for (m, manual) in organ.def.manuals.iter().enumerate() {
        if drawn
            .iter()
            .any(|&i| organ.stops.get(i).is_some_and(|s| s.manual == m))
        {
            continue;
        }
        let unison = if manual.is_pedal { 16.0 } else { 8.0 };
        let on_manual = || {
            organ
                .stops
                .iter()
                .enumerate()
                .filter(|(_, s)| s.manual == m)
        };
        let pick = on_manual()
            .find(|(_, s)| {
                matches!(
                    arrange::family(&s.label),
                    arrange::Family::Flute | arrange::Family::Principal
                ) && arrange::footage(&s.label) == Some(unison)
            })
            .or_else(|| on_manual().next())
            .map(|(i, _)| i);
        drawn.extend(pick);
    }
    drawn.sort_unstable();
    drawn.dedup();
    drawn
}

fn voice_key(channel: u8, note: u8) -> u64 {
    (u64::from(channel) << 8) | u64::from(note)
}
