//! Automatable CLAP parameter definitions and serialisable plug-in state.

#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};

pub const PARAM_MASTER_VOLUME: u32 = 0x2001;
pub const PARAM_SWELL: u32 = 0x2002;
pub const PARAM_TREMULANT: u32 = 0x2003;
pub const PARAM_TREMULANT_RATE: u32 = 0x2004;
pub const PARAM_TREMULANT_DEPTH: u32 = 0x2005;
pub const PARAM_ROTARY_FAST: u32 = 0x2006;
/// Stepped: 0 leaves the stops alone, 1 to 6 draw the built-in registrations [`REGISTRATIONS`].
pub const PARAM_REGISTRATION: u32 = 0x2007;
/// Stepped: 0 = Off, 1..=3 = V1..V3, 4..=6 = C1..C3 ([`VIBRATOS`]).
pub const PARAM_VIBRATO: u32 = 0x2008;
pub const PARAM_DRAWBAR_BASE: u32 = 0x2010;

/// A parameter edit from the editor window, on its way to the audio thread and the host.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum GuiMsg {
    Begin(u32),
    Set(u32, f32),
    End(u32),
}

/// Metadata for one automatable CLAP parameter.
#[derive(Debug, Clone, Copy)]
pub struct ParamDef {
    pub id: u32,
    pub name: &'static str,
    pub module: &'static str,
    pub min: f32,
    pub max: f32,
    pub default: f32,
    pub stepped: bool,
}

pub const N_PARAMS: usize = 17;

/// Names of the Vibrato parameter's steps, 0 first.
pub const VIBRATOS: [&str; 7] = ["Off", "V1", "V2", "V3", "C1", "C2", "C3"];

/// Names of the Registration parameter's steps, 0 first. Steps 1 to 6 follow
/// `organcraft_core::arrange::Preset::ALL`.
pub const REGISTRATIONS: [&str; 7] = [
    "Manual",
    "Plenum",
    "Grand Choeur",
    "Festive",
    "Foundations",
    "Soft",
    "Solo Reed",
];

pub const PARAMS: [ParamDef; N_PARAMS] = [
    ParamDef {
        id: PARAM_MASTER_VOLUME,
        name: "Master Volume",
        module: "Console",
        min: 0.0,
        max: 1.5,
        default: 0.85,
        stepped: false,
    },
    ParamDef {
        id: PARAM_SWELL,
        name: "Swell Expression",
        module: "Console",
        min: 0.0,
        max: 1.0,
        default: 1.0,
        stepped: false,
    },
    ParamDef {
        id: PARAM_TREMULANT,
        name: "Tremulant",
        module: "Console",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_TREMULANT_RATE,
        name: "Tremulant Rate Hz",
        module: "Console",
        min: 2.0,
        max: 9.0,
        default: 5.5,
        stepped: false,
    },
    ParamDef {
        id: PARAM_TREMULANT_DEPTH,
        name: "Tremulant Depth",
        module: "Console",
        min: 0.0,
        max: 0.5,
        default: 0.15,
        stepped: false,
    },
    ParamDef {
        id: PARAM_ROTARY_FAST,
        name: "Rotary Fast",
        module: "Tonewheel",
        min: 0.0,
        max: 1.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_REGISTRATION,
        name: "Registration",
        module: "Console",
        min: 0.0,
        max: 6.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_VIBRATO,
        name: "Vibrato",
        module: "Tonewheel",
        min: 0.0,
        max: 6.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE,
        name: "Drawbar 16'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 8.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 1,
        name: "Drawbar 5 1/3'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 8.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 2,
        name: "Drawbar 8'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 8.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 3,
        name: "Drawbar 4'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 4,
        name: "Drawbar 2 2/3'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 5,
        name: "Drawbar 2'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 6,
        name: "Drawbar 1 3/5'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 7,
        name: "Drawbar 1 1/3'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 0.0,
        stepped: true,
    },
    ParamDef {
        id: PARAM_DRAWBAR_BASE + 8,
        name: "Drawbar 1'",
        module: "Tonewheel",
        min: 0.0,
        max: 8.0,
        default: 0.0,
        stepped: true,
    },
];

pub fn param_index(id: u32) -> Option<usize> {
    PARAMS.iter().position(|p| p.id == id)
}

pub fn param_def(id: u32) -> Option<&'static ParamDef> {
    PARAMS.iter().find(|p| p.id == id)
}

/// Persistent CLAP project state (serialised as UTF-8 JSON).
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct PluginState {
    pub schema_version: u32,
    pub master_volume: f32,
    pub swell: f32,
    pub tremulant: bool,
    pub tremulant_rate_hz: f32,
    pub tremulant_depth: f32,
    pub rotary_fast: bool,
    pub vibrato: u8,
    pub drawbars: [u8; 9],
    /// Optional path to a GrandOrgue `.organ` file or `.orgue` package.
    pub organ_path: Option<String>,
    /// Indices of drawn stops when an organ sample set is loaded.
    pub active_stops: Vec<usize>,
    /// Indices of drawn couplers.
    pub active_couplers: Vec<usize>,
    /// Indices of the organ's own tremulants that are on.
    pub active_tremulants: Vec<usize>,
    /// The console switches (not a stop's drawknob) that are on, by index; `None` in projects
    /// saved before 2026-12-14, which keep the set's default switches.
    pub active_switches: Option<Vec<usize>>,
    /// `true` when the stop, coupler and tremulant lists above were saved with the organ, so an
    /// empty list means "all pushed in" rather than "use the default registration".
    pub has_registration: bool,
    /// Last step of the Registration parameter (0 = manual).
    pub registration: u8,
}

impl Default for PluginState {
    fn default() -> Self {
        Self {
            schema_version: 2,
            master_volume: 0.85,
            swell: 1.0,
            tremulant: false,
            tremulant_rate_hz: 5.5,
            tremulant_depth: 0.15,
            rotary_fast: false,
            vibrato: 0,
            drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            organ_path: None,
            active_stops: Vec::new(),
            active_couplers: Vec::new(),
            active_tremulants: Vec::new(),
            active_switches: None,
            has_registration: false,
            registration: 0,
        }
    }
}
