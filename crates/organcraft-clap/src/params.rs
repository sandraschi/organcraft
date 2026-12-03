//! Automatable CLAP parameter definitions and serialisable plug-in state.

use serde::{Deserialize, Serialize};

pub const PARAM_MASTER_VOLUME: u32 = 0x2001;
pub const PARAM_SWELL: u32 = 0x2002;
pub const PARAM_TREMULANT: u32 = 0x2003;
pub const PARAM_TREMULANT_RATE: u32 = 0x2004;
pub const PARAM_TREMULANT_DEPTH: u32 = 0x2005;
pub const PARAM_ROTARY_FAST: u32 = 0x2006;
pub const PARAM_DRAWBAR_BASE: u32 = 0x2010;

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

pub const N_PARAMS: usize = 15;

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
    pub drawbars: [u8; 9],
    /// Optional path to a GrandOrgue `.organ` file or `.orgue` package.
    pub organ_path: Option<String>,
    /// Indices of drawn stops when an organ sample set is loaded.
    pub active_stops: Vec<usize>,
}

impl Default for PluginState {
    fn default() -> Self {
        Self {
            schema_version: 1,
            master_volume: 0.85,
            swell: 1.0,
            tremulant: false,
            tremulant_rate_hz: 5.5,
            tremulant_depth: 0.15,
            rotary_fast: false,
            drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            organ_path: None,
            active_stops: Vec::new(),
        }
    }
}
