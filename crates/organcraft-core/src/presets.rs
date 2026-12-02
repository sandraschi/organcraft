//! Instrument presets. Seeded from the presets module of the OrganCraft planning doc
//! (2026-12-02), with the Hollabrunn stop list replaced by the published disposition.

use serde::{Deserialize, Serialize};

/// Instrument domains. Names are generic on purpose (no brand names).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum InstrumentCategory {
    PipeChurch,
    TheatreOrgan,
    ParlorReed,
    TonewheelConsole,
    Orchestrion,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PresetStop {
    pub name: String,
    pub division: String,
    pub is_active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InstrumentPreset {
    pub name: String,
    pub category: InstrumentCategory,
    pub default_a4_hz: f32,
    /// Where the stop list comes from and how far it has been checked.
    pub provenance: String,
    pub stops: Vec<PresetStop>,
    /// Each piston is a list of indices into `stops`.
    pub combination_pistons: Vec<Vec<usize>>,
}

fn stops(division: &str, names: &[&str]) -> Vec<PresetStop> {
    names
        .iter()
        .map(|n| PresetStop {
            name: (*n).to_owned(),
            division: division.to_owned(),
            is_active: false,
        })
        .collect()
}

/// Stadtpfarrkirche St. Ulrich, Hollabrunn: Gregor Hradetzky 1961, mechanical slider chest,
/// three manuals (C-f3) and pedal (C-f1).
pub fn hollabrunn_st_ulrich() -> InstrumentPreset {
    let mut all = Vec::new();
    all.extend(stops(
        "Hauptwerk",
        &[
            "Gedackt Pommer 16'",
            "Prinzipal 8'",
            "Rohrfloete 8'",
            "Salizional 8'",
            "Oktave 4'",
            "Spitzfloete 4'",
            "Superoktave 2'",
            "Mixtur 1 1/3'",
            "Trompete 8'",
        ],
    ));
    all.extend(stops(
        "Oberwerk",
        &[
            "Gedeckt 8'",
            "Quintatoen 8'",
            "Praestant 4'",
            "Floete 4'",
            "Nachthorn 2'",
            "Naseat 2 2/3'",
            "Schalmei 8'",
        ],
    ));
    all.extend(stops(
        "Positiv",
        &[
            "Kopula 8'",
            "Prinzipal 4'",
            "Rohrfloete 4'",
            "Oktave 2'",
            "Sesquialter II",
            "Quinte 1 1/3'",
            "Scharff 1'",
            "Krummhorn 8'",
        ],
    ));
    all.extend(stops(
        "Pedal",
        &[
            "Subbass 16'",
            "Untersatz 16'",
            "Gedeckter Bass 8'",
            "Oktavbass 8'",
            "Choralbass 4'",
            "Blockfloete 2'",
            "Pedal-Mixtur",
            "Posaune 16'",
        ],
    ));
    InstrumentPreset {
        name: "Stadtpfarrkirche St. Ulrich Hollabrunn, Hradetzky 1961".to_owned(),
        category: InstrumentCategory::PipeChurch,
        default_a4_hz: 440.0,
        provenance: "Erzdioezese Wien, Orgel des Monats (PDF), machine-read 2026-12-02. UNVERIFIED: the source \
                     states 33 stops, this list has 32; couplers, pitch and pistons are not published. Check at the console."
            .to_owned(),
        stops: all,
        combination_pistons: Vec::new(),
    }
}

/// A virtual orchestrion in four divisions, tuned to A = 432 Hz (use with just intonation).
pub fn holywell_orchestrion() -> InstrumentPreset {
    let mut all = Vec::new();
    all.extend(stops(
        "Flute & Wood",
        &["Stopped Wood Diapason 8'", "Melodia 4'", "Piccolo 2'"],
    ));
    all.extend(stops(
        "Reeds & Brass",
        &["Free-Reed Clarinet 8'", "Brass Trumpet 8'", "Vox Humana 8'"],
    ));
    all.extend(stops(
        "Percussion",
        &[
            "Struck Glass Metallophone 4'",
            "Steel Glockenspiel 2'",
            "Orchestral Snare & Triangle",
        ],
    ));
    all.extend(stops(
        "Strings",
        &["Pizzicato Violone 16'", "Bowed Cello 8'", "Aeolienne 8'"],
    ));
    for i in [0, 3, 10] {
        all[i].is_active = true;
    }
    InstrumentPreset {
        name: "Virtual Holywell Orchestrion (A432 Just)".to_owned(),
        category: InstrumentCategory::Orchestrion,
        default_a4_hz: 432.0,
        provenance: "Invented instrument from the OrganCraft planning doc; voices are Planned (no synthesis yet).".to_owned(),
        stops: all,
        combination_pistons: vec![vec![0, 3, 10], vec![0, 1, 3, 4, 10], vec![0, 1, 2, 3, 4, 6, 7, 10], (0..12).collect()],
    }
}

pub fn all() -> Vec<InstrumentPreset> {
    vec![hollabrunn_st_ulrich(), holywell_orchestrion()]
}
