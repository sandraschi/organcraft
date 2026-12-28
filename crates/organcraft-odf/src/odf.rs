//! Reader for the GrandOrgue `.organ` definition dialect (INI): console layer.
//!
//! Covers manuals, stops, tremulants, enclosures and the pipes listed inside stops (old-style
//! layout), including `REF:manual:stop:pipe` borrowing. Rank sections, switches, couplers and
//! windchest routing are Planned. Written against real sample sets, not against GrandOrgue source.

use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Debug, thiserror::Error)]
pub enum OdfError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("no [Organ] section: not an organ definition file")]
    NoOrganSection,
}

/// Files in the wild are UTF-8 with BOM, plain UTF-8, or a single-byte Western code page.
pub fn decode(bytes: &[u8]) -> String {
    let body = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    match std::str::from_utf8(body) {
        Ok(s) => s.to_owned(),
        Err(_) => body.iter().map(|&b| char::from(b)).collect(),
    }
}

#[derive(Debug, Default, Clone)]
pub struct Ini {
    /// Section name (as written) and its keys (lower-cased) in file order.
    pub sections: Vec<(String, BTreeMap<String, String>)>,
}

impl Ini {
    pub fn parse(text: &str) -> Self {
        let mut ini = Ini::default();
        for raw in text.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with(';') {
                continue;
            }
            if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
                ini.sections.push((name.trim().to_owned(), BTreeMap::new()));
            } else if let (Some((k, v)), Some(last)) =
                (line.split_once('='), ini.sections.last_mut())
            {
                last.1
                    .insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        ini
    }

    pub fn section(&self, name: &str) -> Option<&BTreeMap<String, String>> {
        self.sections
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, s)| s)
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section)?
            .get(&key.to_ascii_lowercase())
            .map(String::as_str)
    }

    fn int(&self, section: &str, key: &str) -> u32 {
        self.get(section, key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(0)
    }

    fn float(&self, section: &str, key: &str, default: f32) -> f32 {
        self.get(section, key)
            .and_then(|v| v.trim().parse().ok())
            .unwrap_or(default)
    }

    fn text(&self, section: &str, key: &str, default: &str) -> String {
        self.get(section, key)
            .filter(|v| !v.is_empty())
            .unwrap_or(default)
            .to_owned()
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Control {
    /// ODF section name, for example `Stop101`.
    pub group: String,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Manual {
    pub group: String,
    pub name: String,
    pub is_pedal: bool,
    pub first_midi_note: u32,
    /// Logical key number (1-based) of the first playable key.
    pub first_logical_key: u32,
    pub keys: u32,
    pub stops: Vec<Control>,
}

/// Where a pipe's sound comes from.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub enum PipeSource {
    /// Sample file, path relative to the definition file.
    File { path: String },
    /// Borrowed pipe: manual number, stop entry within that manual, pipe number (all 1-based,
    /// manual 0 is the pedal).
    Ref { manual: u32, stop: u32, pipe: u32 },
    /// Silent placeholder.
    Dummy,
}

/// Whether a sample (pipe, attack, or release) belongs to a wave-tremulant state (`IsTremulant`).
///
/// Matches the published GrandOrgue ODF specification:
/// - `-1` (or omitted): [`Self::Any`] (plays regardless of wave tremulant state)
/// - `0`: [`Self::NonTremulant`] (plays only when the windchest's wave tremulant is off)
/// - `1`: [`Self::Tremulant`] (plays only when the windchest's wave tremulant is on)
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TremulantMode {
    #[default]
    Any,
    NonTremulant,
    Tremulant,
}

impl TremulantMode {
    /// Parse an ODF `*IsTremulant` integer value (`0`, `1`, or `-1`/omitted).
    pub fn from_odf(raw: Option<&str>) -> Self {
        match raw.and_then(|s| s.trim().parse::<i32>().ok()) {
            Some(0) => Self::NonTremulant,
            Some(1) => Self::Tremulant,
            _ => Self::Any,
        }
    }

    /// True if this sample should play when `wave_on` is the windchest's wave-tremulant state.
    pub const fn matches_wave(self, wave_on: bool) -> bool {
        match self {
            Self::Any => true,
            Self::NonTremulant => !wave_on,
            Self::Tremulant => wave_on,
        }
    }
}

/// One alternative attack sample for a pipe (`PipeNNNAttackMMM`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AttackDef {
    pub path: String,
    pub tremulant: TremulantMode,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReleaseDef {
    pub path: String,
    /// Maximum key hold time in milliseconds (`PipeNNNReleaseMMMMaxKeyPressTime`).
    /// `None` (or negative in ODF) means the default / long-press release.
    pub max_key_press_ms: Option<u32>,
    /// Wave-tremulant applicability (`PipeNNNReleaseMMMIsTremulant`).
    pub tremulant: TremulantMode,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PipeDef {
    pub source: PipeSource,
    pub amplitude_percent: f32,
    /// `PipeNNNGain`, decibels on top of the amplitude level.
    pub gain_db: f32,
    /// `PipeNNNPitchTuning` plus `PipeNNNPitchCorrection`, in cents.
    pub pitch_cents: f32,
    /// Wave-tremulant applicability of the primary pipe sample (`PipeNNNIsTremulant`).
    pub tremulant: TremulantMode,
    /// Alternative attack samples (`PipeNNNAttackCount` / `PipeNNNAttackMMM`).
    pub alt_attacks: Vec<AttackDef>,
    /// Separate release samples sorted by `max_key_press_ms` ascending (`None` last).
    pub releases: Vec<ReleaseDef>,
}

/// Logic function combining a stop with its referenced `[SwitchNNN]` entries.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SwitchFunction {
    #[default]
    Input,
    And,
    Or,
    Not,
    Xor,
    Nand,
    Nor,
}

impl SwitchFunction {
    /// Parse an ODF `Function=...` value (case-insensitive).
    pub fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "and" => Self::And,
            "or" => Self::Or,
            "not" => Self::Not,
            "xor" => Self::Xor,
            "nand" => Self::Nand,
            "nor" => Self::Nor,
            _ => Self::Input,
        }
    }

    /// Evaluate whether a stop is effectively sounding given its drawn knob state and switches.
    pub fn eval(self, drawn: bool, switch_refs: &[u32], switches_on: &[bool]) -> bool {
        if switch_refs.is_empty() || self == Self::Input {
            return drawn;
        }
        let get = |id: u32| {
            id.checked_sub(1)
                .and_then(|i| switches_on.get(i as usize))
                .copied()
                .unwrap_or(false)
        };
        match self {
            Self::Input => drawn,
            Self::And => drawn && switch_refs.iter().all(|&id| get(id)),
            Self::Or => drawn || switch_refs.iter().any(|&id| get(id)),
            Self::Not => drawn && !switch_refs.iter().any(|&id| get(id)),
            Self::Xor => {
                let mut acc = drawn;
                for &id in switch_refs {
                    acc ^= get(id);
                }
                acc
            }
            Self::Nand => !(drawn && switch_refs.iter().all(|&id| get(id))),
            Self::Nor => !(drawn || switch_refs.iter().any(|&id| get(id))),
        }
    }
}

/// One sounding rank belonging to a stop (the stop's own pipes or one `[RankNNN]` slice).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RankSlice {
    pub first_pipe_number: u32,
    /// Logical key number the first accessible pipe of this rank sits on.
    pub first_key_number: u32,
    pub amplitude_percent: f32,
    /// `Gain` of the stop and rank combined, in decibels.
    pub gain_db: f32,
    pub pitch_correction_cents: f32,
    pub windchest_group: u32,
    pub pipes: Vec<PipeDef>,
}

/// Sounding data of one stop.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StopDetail {
    /// Logical key number the first accessible pipe sits on (divided stops start mid-keyboard).
    pub first_key_number: u32,
    /// Logic function combining this stop with `switch_refs`.
    pub function: SwitchFunction,
    /// 1-based `[SwitchNNN]` indices referenced by this stop.
    pub switch_refs: Vec<u32>,
    /// All sounding ranks of this stop (one for legacy stops, `NumberOfRanks` for new-style stops).
    pub ranks: Vec<RankSlice>,
}

/// A pipe after following `REF` chains: the file to play and its combined gain, tuning and windchest.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedPipe {
    pub path: String,
    pub gain: f32,
    pub pitch_correction_cents: f32,
    pub windchest_group: u32,
    pub tremulant: TremulantMode,
    pub alt_attacks: Vec<AttackDef>,
    pub releases: Vec<ReleaseDef>,
}

/// Which enclosures and tremulants act on the pipes of a windchest group (1-based numbers).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Windchest {
    pub enclosures: Vec<u32>,
    pub tremulants: Vec<u32>,
}

/// Whether a `[TremulantNNN]` uses synthesised LFO modulation (`Synth`) or recorded samples (`Wave`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TremulantType {
    #[default]
    Synth,
    Wave,
}

impl TremulantType {
    /// Parse an ODF `TremulantType=...` value (`Wave` or `Synth`, case-insensitive; default `Synth`).
    pub fn parse(s: &str) -> Self {
        if s.trim().eq_ignore_ascii_case("wave") {
            Self::Wave
        } else {
            Self::Synth
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TremulantParams {
    pub kind: TremulantType,
    pub period_ms: f32,
    pub amp_mod_depth_percent: f32,
}

/// A coupler: keys played on the source manual also play the destination manual.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CouplerDef {
    pub group: String,
    pub name: String,
    /// Index into `OrganDef::manuals`.
    pub source_manual: usize,
    /// Manual number as written in the definition (0 is the pedal).
    pub destination_manual: u32,
    pub keyshift: i32,
    pub unison_off: bool,
}

/// One `[GeneralNNN]` or `[DivisionalNNN]` combination of the definition. Every entry is a
/// section name (`Stop003`, `Coupler001`) with `true` for "on" and `false` for "off".
///
/// # Format rules
///
/// The keys are taken from the published GrandOrgue manual (`help/grandorgue.xml`, sections
/// "Combination data store", "General object" and "Divisional objects", and the `[Organ]`
/// keys) and from real sample sets. The recall rule below was checked against the source,
/// as said there.
///
/// * `[Organ] NumberOfGenerals` counts `[General001]` onwards. `[ManualNNN]
///   NumberOfDivisionals` with `DivisionalKKK=MMM` names `[DivisionalMMM]` sections.
/// * A general lists `StopManualKKK` + `StopNumberKKK` and `CouplerManualKKK` +
///   `CouplerNumberKKK` (manual 000 is the pedal; the number is the 1-based position in that
///   manual's own list), and `TremulantNumberKKK` / `SwitchNumberKKK` (organ numbering).
/// * A divisional lists `StopKKK`, `CouplerKKK`, `TremulantKKK` and `SwitchKKK`, all
///   positions in its manual's own lists.
/// * A negative number means off, a positive one on.
/// * `DivisionalsStoreIntramanualCouplers`, `DivisionalsStoreIntermanualCouplers` and
///   `DivisionalsStoreTremulants` decide whether a divisional sets the couplers (to its own
///   manual, or to another) and the tremulants of its manual. A missing key counts as `N`.
/// * `GeneralsStoreDivisionalCouplers` concerns divisional couplers, which OrganCraft does
///   not have. `CombinationsStoreNonDisplayedDrawstops` concerns drawstops whose state is
///   computed from others; OrganCraft sets only what a combination lists, so neither changes
///   a recall here. The per-drawstop `StoreInGeneral` and `StoreInDivisional` keys are not
///   read.
///
/// # What a recall does with entries that are not listed
///
/// An entry that is not listed is **left as it is**, for generals and divisionals alike and
/// for stops, couplers, tremulants and switches: loading a combination leaves every element
/// unset, then sets only the listed ones on or off, and recalling it sets only elements that
/// are set. Verified 2026-12-24 by the lead agent against `GOCombination::LoadCombination`
/// and `GOCombination::Push` (`src/grandorgue/combinations/model/GOCombination.cpp`);
/// behaviour only, no code taken.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct OdfCombination {
    /// 1-based position: the general's number, or the position in the manual's list.
    pub number: usize,
    /// `Name` of the section.
    pub name: String,
    pub stops: Vec<(String, bool)>,
    pub couplers: Vec<(String, bool)>,
    pub tremulants: Vec<(String, bool)>,
    pub switches: Vec<(String, bool)>,
}

/// One background or decorative image layer in a GrandOrgue photographic console (`[ImageNNN]`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PanelImage {
    pub path: String,
    pub x: i32,
    pub y: i32,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

/// Which kind of console element a [`PanelControl`] represents.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PanelControlKind {
    Stop,
    Coupler,
    Tremulant,
    Switch,
    Enclosure,
}

/// One interactive control positioned on an ODF photographic console panel.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PanelControl {
    pub kind: PanelControlKind,
    /// Index into the corresponding engine list (`stops`, `couplers`, `tremulants`, `switches`, `enclosures`).
    pub index: usize,
    pub label: String,
    /// Absolute pixel coordinates when `PositionX`/`PositionY` are present in the ODF.
    pub x: Option<i32>,
    pub y: Option<i32>,
    /// Drawstop jamb grid column/row (1-based; >= 100 for right jamb) when `DispDrawstopCol`/`Row` are present.
    pub col: Option<u32>,
    pub row: Option<u32>,
    /// On/off bitmaps for stops, couplers, tremulants, switches (`ImageOn`, `ImageOff`).
    pub image_on: Option<String>,
    pub image_off: Option<String>,
    /// Stepped frames for enclosures (`Bitmap001..BitmapNNN`).
    pub bitmaps: Vec<String>,
}

/// Photographic console layout read from `[Organ]`, `[ImageNNN]`, and control sections.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConsolePanel {
    pub width: u32,
    pub height: u32,
    pub drawstop_cols: u32,
    pub drawstop_rows: u32,
    pub images: Vec<PanelImage>,
    pub controls: Vec<PanelControl>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OrganDef {
    pub church_name: String,
    pub church_address: String,
    pub builder: String,
    pub manuals: Vec<Manual>,
    pub tremulants: Vec<Control>,
    pub enclosures: Vec<Control>,
    /// `[SwitchNNN]` console switches and their `DefaultToEngaged` initial state.
    pub switches: Vec<Control>,
    pub switch_defaults: Vec<bool>,
    pub rank_sections: u32,
    pub logical_pipes: u32,
    /// Sounding data per stop, keyed by the stop's section name as used in `Control::group`.
    pub stop_details: BTreeMap<String, StopDetail>,
    /// Windchest groups by number.
    pub windchests: BTreeMap<u32, Windchest>,
    /// Gain of each enclosure when fully closed, in percent (same order as `enclosures`).
    pub enclosure_min_percent: Vec<f32>,
    /// Same order as `tremulants`.
    pub tremulant_params: Vec<TremulantParams>,
    pub couplers: Vec<CouplerDef>,
    /// Organ-wide level: `AmplitudeLevel` (percent) and `Gain` (decibels) of `[Organ]`.
    pub amplitude_percent: f32,
    pub gain_db: f32,
    /// `[SwitchNNN]` sections. Stops are drawn directly; switch logic is not evaluated.
    pub switch_sections: u32,
    /// The definition's own generals, in `NumberOfGenerals` order.
    pub odf_generals: Vec<OdfCombination>,
    /// The definition's own divisionals, keyed by index into `manuals`.
    pub odf_divisionals: BTreeMap<usize, Vec<OdfCombination>>,
    /// Combination entries that could not be resolved and were left out.
    pub odf_warnings: Vec<String>,
    /// Photographic console layout, present when the ODF declares console images or control bitmaps.
    pub panel: Option<ConsolePanel>,
}

/// Upper bound for any count in a combination, so a broken definition cannot stall a load.
const MAX_COMBINATION_COUNT: u32 = 999;

/// The key that counts the entries of `kind`.
fn count_key(kind: &str) -> String {
    match kind {
        "Switch" => "NumberOfSwitches".to_owned(),
        _ => format!("NumberOf{kind}s"),
    }
}

/// Reads combination sections and resolves their numbers to section names.
struct Combinations<'a> {
    ini: &'a Ini,
    manuals: &'a [Manual],
    warnings: Vec<String>,
}

impl Combinations<'_> {
    fn count(&self, section: &str, key: &str) -> u32 {
        self.ini.int(section, key).min(MAX_COMBINATION_COUNT)
    }

    fn number(&self, section: &str, key: &str) -> Option<i32> {
        self.ini.get(section, key)?.trim().parse().ok()
    }

    fn flag(&self, key: &str) -> bool {
        self.ini
            .text("Organ", key, "N")
            .to_ascii_uppercase()
            .starts_with('Y')
    }

    fn manual_index(&self, number: i32) -> Option<usize> {
        let group = format!("Manual{:03}", u32::try_from(number).ok()?);
        self.manuals
            .iter()
            .position(|m| m.group.eq_ignore_ascii_case(&group))
    }

    fn stop(&self, manual: usize, position: u32) -> Option<String> {
        let i = position.checked_sub(1)? as usize;
        Some(self.manuals.get(manual)?.stops.get(i)?.group.clone())
    }

    /// The section a manual's `CouplerNNN`, `TremulantNNN` or `SwitchNNN` entry names.
    fn of_manual(&self, manual: usize, kind: &str, position: u32) -> Option<String> {
        let m = &self.manuals.get(manual)?.group;
        if position == 0 || position > self.count(m, &count_key(kind)) {
            return None;
        }
        self.existing(kind, self.ini.int(m, &format!("{kind}{position:03}")))
    }

    fn existing(&self, kind: &str, number: u32) -> Option<String> {
        let group = format!("{kind}{number:03}");
        (number > 0 && self.ini.section(&group).is_some()).then_some(group)
    }

    /// Every section of `kind` the manual lists.
    fn all_of_manual(&self, manual: usize, kind: &str) -> Vec<String> {
        let count = self
            .manuals
            .get(manual)
            .map_or(0, |m| self.count(&m.group, &count_key(kind)));
        (1..=count)
            .filter_map(|p| self.of_manual(manual, kind, p))
            .collect()
    }

    /// Entry `k` of a general (`manual` is `None`) or of the divisional of `manual`, as the
    /// section it names and whether it is on.
    fn entry(
        &self,
        section: &str,
        kind: &str,
        k: u32,
        manual: Option<usize>,
    ) -> Option<(String, bool)> {
        let n = match manual {
            Some(_) => self.number(section, &format!("{kind}{k:03}"))?,
            None => self.number(section, &format!("{kind}Number{k:03}"))?,
        };
        let position = n.unsigned_abs();
        let manual = match manual {
            Some(m) => Some(m),
            None if kind == "Stop" || kind == "Coupler" => {
                let number = self.number(section, &format!("{kind}Manual{k:03}"))?;
                Some(self.manual_index(number)?)
            }
            None => None,
        };
        let group = match (kind, manual) {
            ("Stop", Some(m)) => self.stop(m, position),
            (_, Some(m)) => self.of_manual(m, kind, position),
            (_, None) => {
                let count = self.count("Organ", &count_key(kind));
                (position <= count)
                    .then(|| self.existing(kind, position))
                    .flatten()
            }
        }?;
        Some((group, n > 0))
    }

    fn entries(&mut self, section: &str, kind: &str, manual: Option<usize>) -> Vec<(String, bool)> {
        let mut out = Vec::new();
        for k in 1..=self.count(section, &count_key(kind)) {
            match self.entry(section, kind, k, manual) {
                Some(e) => out.push(e),
                None => self.warnings.push(format!(
                    "[{section}] {} entry {k} names nothing this organ has; left out",
                    kind.to_ascii_lowercase()
                )),
            }
        }
        out
    }

    fn read(
        &mut self,
        section: &str,
        number: usize,
        manual: Option<usize>,
    ) -> Option<OdfCombination> {
        if self.ini.section(section).is_none() {
            self.warnings
                .push(format!("[{section}] is listed but missing; left out"));
            return None;
        }
        Some(OdfCombination {
            number,
            name: self.ini.text(section, "Name", &number.to_string()),
            stops: self.entries(section, "Stop", manual),
            couplers: self.entries(section, "Coupler", manual),
            tremulants: self.entries(section, "Tremulant", manual),
            switches: self.entries(section, "Switch", manual),
        })
    }

    fn generals(&mut self) -> Vec<OdfCombination> {
        (1..=self.count("Organ", "NumberOfGenerals"))
            .filter_map(|i| self.read(&format!("General{i:03}"), i as usize, None))
            .collect()
    }

    fn divisionals(&mut self) -> BTreeMap<usize, Vec<OdfCombination>> {
        let intra = self.flag("DivisionalsStoreIntramanualCouplers");
        let inter = self.flag("DivisionalsStoreIntermanualCouplers");
        let tremulants = self.flag("DivisionalsStoreTremulants");
        let mut out = BTreeMap::new();
        for mi in 0..self.manuals.len() {
            let group = self.manuals[mi].group.clone();
            // The couplers and tremulants a divisional of this manual does not store.
            let kept: Vec<String> = self
                .all_of_manual(mi, "Coupler")
                .into_iter()
                .filter(|c| {
                    let same = i32::try_from(self.ini.int(c, "DestinationManual"))
                        .ok()
                        .and_then(|n| self.manual_index(n))
                        == Some(mi);
                    !(if same { intra } else { inter })
                })
                .chain(
                    self.all_of_manual(mi, "Tremulant")
                        .into_iter()
                        .filter(|_| !tremulants),
                )
                .collect();
            let mut list = Vec::new();
            for i in 1..=self.count(&group, "NumberOfDivisionals") {
                let n = self.ini.int(&group, &format!("Divisional{i:03}"));
                let section = format!("Divisional{n:03}");
                if let Some(mut d) = self.read(&section, i as usize, Some(mi)) {
                    d.couplers.retain(|(g, _)| !kept.contains(g));
                    d.tremulants.retain(|(g, _)| !kept.contains(g));
                    list.push(d);
                }
            }
            if !list.is_empty() {
                out.insert(mi, list);
            }
        }
        out
    }
}

fn db_to_gain(db: f32) -> f32 {
    10f32.powf(db / 20.0)
}

impl OrganDef {
    pub fn stop_count(&self) -> usize {
        self.manuals.iter().map(|m| m.stops.len()).sum()
    }

    /// Pipe number (1-based) of a single rank slice that sounds for `midi_note` on `manual`.
    fn rank_pipe_for_note(manual: &Manual, r: &RankSlice, midi_note: u32) -> Option<u32> {
        let offset = midi_note.checked_sub(manual.first_midi_note)?;
        if offset >= manual.keys {
            return None;
        }
        let key = i64::from(offset) + i64::from(manual.first_logical_key.max(1));
        let pipe =
            key - i64::from(r.first_key_number.max(1)) + i64::from(r.first_pipe_number.max(1));
        (pipe >= 1 && pipe as usize <= r.pipes.len()).then_some(pipe as u32)
    }

    /// Pipe number (1-based) of `stop_group`'s first rank that sounds for `midi_note` on `manual`.
    pub fn pipe_for_note(&self, manual: &Manual, stop_group: &str, midi_note: u32) -> Option<u32> {
        let d = self.stop_details.get(stop_group)?;
        let r = d.ranks.first()?;
        Self::rank_pipe_for_note(manual, r, midi_note)
    }

    /// Follow `REF` chains from a specific rank slice and 1-based pipe number.
    fn resolve_rank_pipe(&self, first_rank: &RankSlice, pipe_number: u32) -> Option<ResolvedPipe> {
        let mut gain = self.amplitude_percent / 100.0 * db_to_gain(self.gain_db);
        let mut current: Option<&RankSlice> = Some(first_rank);
        let mut number = pipe_number;
        for _ in 0..8 {
            let r = current?;
            let p = r.pipes.get(number.checked_sub(1)? as usize)?;
            gain *= r.amplitude_percent / 100.0 * p.amplitude_percent / 100.0
                * db_to_gain(r.gain_db + p.gain_db);
            match &p.source {
                PipeSource::File { path } => {
                    return Some(ResolvedPipe {
                        path: path.clone(),
                        gain,
                        pitch_correction_cents: r.pitch_correction_cents + p.pitch_cents,
                        windchest_group: r.windchest_group,
                        tremulant: p.tremulant,
                        alt_attacks: p.alt_attacks.clone(),
                        releases: p.releases.clone(),
                    });
                }
                PipeSource::Ref { manual, stop, pipe } => {
                    let m = self
                        .manuals
                        .iter()
                        .find(|m| m.group.eq_ignore_ascii_case(&format!("Manual{manual:03}")))?;
                    let target_group = &m.stops.get(stop.checked_sub(1)? as usize)?.group;
                    current = self
                        .stop_details
                        .get(target_group)
                        .and_then(|d| d.ranks.first());
                    number = *pipe;
                }
                PipeSource::Dummy => return None,
            }
        }
        None
    }

    /// Follow `REF` entries from `stop_group`'s first rank. Gains multiply along the chain.
    pub fn resolve_pipe(&self, stop_group: &str, pipe_number: u32) -> Option<ResolvedPipe> {
        let r = self.stop_details.get(stop_group)?.ranks.first()?;
        self.resolve_rank_pipe(r, pipe_number)
    }

    /// All resolved pipes (across every rank of `stop_group`) that sound for `midi_note` on `manual`.
    /// Also reports how many ranks had a key mapped to a `DUMMY` or broken `REF` pipe.
    pub fn resolve_pipes_for_note(
        &self,
        manual: &Manual,
        stop_group: &str,
        midi_note: u32,
    ) -> (Vec<ResolvedPipe>, usize) {
        let Some(d) = self.stop_details.get(stop_group) else {
            return (Vec::new(), 0);
        };
        let mut out = Vec::new();
        let mut silent = 0;
        for r in &d.ranks {
            let Some(pipe_num) = Self::rank_pipe_for_note(manual, r, midi_note) else {
                continue;
            };
            match self.resolve_rank_pipe(r, pipe_num) {
                Some(res) => out.push(res),
                None => silent += 1,
            }
        }
        (out, silent)
    }
}

fn parse_pipe_source(value: &str) -> PipeSource {
    let v = value.trim();
    if v.eq_ignore_ascii_case("DUMMY") {
        return PipeSource::Dummy;
    }
    if v.len() > 4 && v[..4].eq_ignore_ascii_case("REF:") {
        let n: Vec<u32> = v[4..]
            .split(':')
            .filter_map(|x| x.trim().parse().ok())
            .collect();
        if let [manual, stop, pipe] = n[..] {
            return PipeSource::Ref { manual, stop, pipe };
        }
    }
    PipeSource::File { path: v.to_owned() }
}

/// The pipes written in a `[StopNNN]` or `[RankNNN]` section.
fn section_pipes(ini: &Ini, group: &str) -> Vec<PipeDef> {
    (1..=ini.int(group, "NumberOfLogicalPipes"))
        .map(|i| {
            let pipe = format!("Pipe{i:03}");
            let attack_count = ini.int(group, &format!("{pipe}AttackCount"));
            let alt_attacks: Vec<AttackDef> = (1..=attack_count)
                .filter_map(|a| {
                    let path = ini.get(group, &format!("{pipe}Attack{a:03}"))?.trim();
                    if path.is_empty() {
                        return None;
                    }
                    let tremulant = TremulantMode::from_odf(
                        ini.get(group, &format!("{pipe}Attack{a:03}IsTremulant")),
                    );
                    Some(AttackDef {
                        path: path.to_owned(),
                        tremulant,
                    })
                })
                .collect();
            let release_count = ini.int(group, &format!("{pipe}ReleaseCount"));
            let mut releases: Vec<ReleaseDef> = (1..=release_count)
                .filter_map(|r| {
                    let path = ini.get(group, &format!("{pipe}Release{r:03}"))?.trim();
                    if path.is_empty() {
                        return None;
                    }
                    let max_ms = ini
                        .get(group, &format!("{pipe}Release{r:03}MaxKeyPressTime"))
                        .and_then(|v| v.trim().parse::<i64>().ok())
                        .and_then(|v| (v >= 0).then_some(v as u32));
                    let tremulant = TremulantMode::from_odf(
                        ini.get(group, &format!("{pipe}Release{r:03}IsTremulant")),
                    );
                    Some(ReleaseDef {
                        path: path.to_owned(),
                        max_key_press_ms: max_ms,
                        tremulant,
                    })
                })
                .collect();
            // Sort by ascending key-press threshold, with `None` (default / long press) last.
            releases.sort_by_key(|r| r.max_key_press_ms.unwrap_or(u32::MAX));
            PipeDef {
                source: ini
                    .get(group, &pipe)
                    .map_or(PipeSource::Dummy, parse_pipe_source),
                amplitude_percent: ini.float(group, &format!("{pipe}AmplitudeLevel"), 100.0),
                gain_db: ini.float(group, &format!("{pipe}Gain"), 0.0),
                pitch_cents: ini.float(group, &format!("{pipe}PitchTuning"), 0.0)
                    + ini.float(group, &format!("{pipe}PitchCorrection"), 0.0),
                tremulant: TremulantMode::from_odf(ini.get(group, &format!("{pipe}IsTremulant"))),
                alt_attacks,
                releases,
            }
        })
        .collect()
}

fn section_pitch(ini: &Ini, group: &str) -> f32 {
    ini.float(group, "PitchTuning", 0.0) + ini.float(group, "PitchCorrection", 0.0)
}

fn stop_detail(ini: &Ini, group: &str) -> StopDetail {
    let first_key_number = ini.int(group, "FirstAccessiblePipeLogicalKeyNumber").max(1);
    let function = SwitchFunction::parse(&ini.text(group, "Function", "Input"));
    let switch_refs: Vec<u32> = (1..=ini.int(group, "SwitchCount"))
        .map(|k| ini.int(group, &format!("Switch{k:03}")))
        .filter(|&n| n > 0)
        .collect();
    let rank_count = ini.int(group, "NumberOfRanks");
    if rank_count > 0 {
        // New-style definition: the stop borrows one or more runs of pipes from `[RankNNN]` sections.
        let mut ranks = Vec::with_capacity(rank_count as usize);
        let stop_amp = ini.float(group, "AmplitudeLevel", 100.0);
        let stop_gain = ini.float(group, "Gain", 0.0);
        let stop_pitch = section_pitch(ini, group);
        for r in 1..=rank_count {
            let prefix = format!("Rank{r:03}");
            let rank_num = ini.int(group, &prefix);
            if rank_num == 0 {
                continue;
            }
            let rank = format!("Rank{rank_num:03}");
            let all = section_pipes(ini, &rank);
            let first = ini.int(group, &format!("{prefix}FirstPipeNumber")).max(1) as usize;
            let available = all.len().saturating_sub(first - 1);
            let count = match ini.int(group, &format!("{prefix}PipeCount")) as usize {
                0 => available,
                n => n.min(available),
            };
            let rank_first_key = ini
                .int(group, &format!("{prefix}FirstAccessibleKeyNumber"))
                .max(1);
            ranks.push(RankSlice {
                first_pipe_number: 1,
                first_key_number: first_key_number + rank_first_key - 1,
                amplitude_percent: stop_amp * ini.float(&rank, "AmplitudeLevel", 100.0) / 100.0,
                gain_db: stop_gain + ini.float(&rank, "Gain", 0.0),
                pitch_correction_cents: stop_pitch + section_pitch(ini, &rank),
                windchest_group: ini.int(&rank, "WindchestGroup"),
                pipes: all.into_iter().skip(first - 1).take(count).collect(),
            });
        }
        let min_key = ranks
            .iter()
            .map(|r| r.first_key_number)
            .min()
            .unwrap_or(first_key_number);
        return StopDetail {
            first_key_number: min_key,
            function,
            switch_refs,
            ranks,
        };
    }
    StopDetail {
        first_key_number,
        function,
        switch_refs,
        ranks: vec![RankSlice {
            first_pipe_number: ini
                .int(group, "FirstAccessiblePipeLogicalPipeNumber")
                .max(1),
            first_key_number,
            amplitude_percent: ini.float(group, "AmplitudeLevel", 100.0),
            gain_db: ini.float(group, "Gain", 0.0),
            pitch_correction_cents: section_pitch(ini, group),
            windchest_group: ini.int(group, "WindchestGroup"),
            pipes: section_pipes(ini, group),
        }],
    }
}

fn numbered(ini: &Ini, count_key: &str, prefix: &str) -> Vec<Control> {
    (1..=ini.int("Organ", count_key))
        .map(|i| {
            let group = format!("{prefix}{i:03}");
            let name = ini.text(&group, "Name", &group);
            Control { group, name }
        })
        .collect()
}

pub fn parse_odf_text(text: &str) -> Result<OrganDef, OdfError> {
    let ini = Ini::parse(text);
    if ini.section("Organ").is_none() {
        return Err(OdfError::NoOrganSection);
    }
    let has_pedals = ini
        .text("Organ", "HasPedals", "N")
        .to_ascii_uppercase()
        .starts_with('Y');
    let first = if has_pedals { 0 } else { 1 };
    let mut manuals = Vec::new();
    for idx in first..=ini.int("Organ", "NumberOfManuals") {
        let group = format!("Manual{idx:03}");
        if ini.section(&group).is_none() {
            continue;
        }
        let stops = (1..=ini.int(&group, "NumberOfStops"))
            .map(|i| {
                let sgroup = format!("Stop{:03}", ini.int(&group, &format!("Stop{i:03}")));
                let name = ini.text(&sgroup, "Name", &sgroup);
                Control {
                    group: sgroup,
                    name,
                }
            })
            .collect();
        manuals.push(Manual {
            name: ini.text(&group, "Name", &group),
            is_pedal: idx == 0,
            first_midi_note: ini.int(&group, "FirstAccessibleKeyMIDINoteNumber"),
            first_logical_key: ini.int(&group, "FirstAccessibleKeyLogicalKeyNumber").max(1),
            keys: ini.int(&group, "NumberOfLogicalKeys"),
            stops,
            group,
        });
    }
    let is_numbered = |name: &str, prefix: &str| {
        name.len() == prefix.len() + 3
            && name[..prefix.len()].eq_ignore_ascii_case(prefix)
            && name[prefix.len()..].bytes().all(|b| b.is_ascii_digit())
    };
    let mut rank_sections = 0;
    let mut switch_sections = 0;
    let mut logical_pipes = 0;
    for (name, keys) in &ini.sections {
        let rank = is_numbered(name, "Rank");
        if rank {
            rank_sections += 1;
        }
        if is_numbered(name, "Switch") {
            switch_sections += 1;
        }
        if rank || is_numbered(name, "Stop") {
            logical_pipes += keys
                .get("numberoflogicalpipes")
                .and_then(|v| v.parse::<u32>().ok())
                .unwrap_or(0);
        }
    }
    let refs = |group: &str, count_key: &str, prefix: &str| -> Vec<u32> {
        (1..=ini.int(group, count_key))
            .map(|k| ini.int(group, &format!("{prefix}{k:03}")))
            .filter(|n| *n > 0)
            .collect()
    };
    let mut windchests = BTreeMap::new();
    for i in 1..=ini.int("Organ", "NumberOfWindchestGroups") {
        let g = format!("WindchestGroup{i:03}");
        windchests.insert(
            i,
            Windchest {
                enclosures: refs(&g, "NumberOfEnclosures", "Enclosure"),
                tremulants: refs(&g, "NumberOfTremulants", "Tremulant"),
            },
        );
    }
    let mut couplers = Vec::new();
    for (mi, m) in manuals.iter().enumerate() {
        for n in refs(&m.group, "NumberOfCouplers", "Coupler") {
            let group = format!("Coupler{n:03}");
            if ini.section(&group).is_none() {
                continue;
            }
            couplers.push(CouplerDef {
                name: ini.text(&group, "Name", &group),
                source_manual: mi,
                destination_manual: ini.int(&group, "DestinationManual"),
                keyshift: ini
                    .get(&group, "DestinationKeyshift")
                    .and_then(|v| v.trim().parse().ok())
                    .unwrap_or(0),
                unison_off: ini
                    .text(&group, "UnisonOff", "N")
                    .to_ascii_uppercase()
                    .starts_with('Y'),
                group,
            });
        }
    }
    let enclosure_min_percent = (1..=ini.int("Organ", "NumberOfEnclosures"))
        .map(|i| ini.float(&format!("Enclosure{i:03}"), "AmpMinimumLevel", 0.0))
        .collect();
    let tremulant_params = (1..=ini.int("Organ", "NumberOfTremulants"))
        .map(|i| {
            let g = format!("Tremulant{i:03}");
            TremulantParams {
                kind: TremulantType::parse(&ini.text(&g, "TremulantType", "Synth")),
                period_ms: ini.float(&g, "Period", 160.0),
                amp_mod_depth_percent: ini.float(&g, "AmpModDepth", 15.0),
            }
        })
        .collect();
    let mut stop_details = BTreeMap::new();
    for s in manuals.iter().flat_map(|m: &Manual| m.stops.iter()) {
        if ini.section(&s.group).is_some() && !stop_details.contains_key(&s.group) {
            stop_details.insert(s.group.clone(), stop_detail(&ini, &s.group));
        }
    }
    let switches = numbered(&ini, "NumberOfSwitches", "Switch");
    let switch_defaults = switches
        .iter()
        .map(|s| {
            ini.text(&s.group, "DefaultToEngaged", "N")
                .to_ascii_uppercase()
                .starts_with('Y')
        })
        .collect();
    let mut combinations = Combinations {
        ini: &ini,
        manuals: &manuals,
        warnings: Vec::new(),
    };
    let odf_generals = combinations.generals();
    let odf_divisionals = combinations.divisionals();
    let odf_warnings = combinations.warnings;
    let tremulants = numbered(&ini, "NumberOfTremulants", "Tremulant");
    let enclosures = numbered(&ini, "NumberOfEnclosures", "Enclosure");
    let panel = parse_console_panel(
        &ini,
        &manuals,
        &couplers,
        &tremulants,
        &switches,
        &enclosures,
    );
    Ok(OrganDef {
        odf_generals,
        odf_divisionals,
        odf_warnings,
        panel,
        stop_details,
        windchests,
        enclosure_min_percent,
        tremulant_params,
        couplers,
        church_name: ini.text("Organ", "ChurchName", ""),
        church_address: ini.text("Organ", "ChurchAddress", ""),
        builder: ini.text("Organ", "OrganBuilder", ""),
        manuals,
        tremulants,
        enclosures,
        switches,
        switch_defaults,
        rank_sections,
        logical_pipes,
        amplitude_percent: ini.float("Organ", "AmplitudeLevel", 100.0),
        gain_db: ini.float("Organ", "Gain", 0.0),
        switch_sections,
    })
}

fn opt_i32(ini: &Ini, section: &str, key: &str) -> Option<i32> {
    ini.get(section, key)?.trim().parse().ok()
}

fn opt_u32_pos(ini: &Ini, section: &str, key: &str) -> Option<u32> {
    ini.get(section, key)?
        .trim()
        .parse::<u32>()
        .ok()
        .filter(|&v| v > 0)
}

fn opt_nonempty(ini: &Ini, section: &str, key: &str) -> Option<String> {
    let v = ini.get(section, key)?.trim();
    (!v.is_empty()).then(|| v.to_owned())
}

fn parse_panel_control(
    ini: &Ini,
    section: &str,
    kind: PanelControlKind,
    index: usize,
    label: &str,
) -> Option<PanelControl> {
    if ini
        .get(section, "Displayed")
        .is_some_and(|v| v.trim().to_ascii_uppercase().starts_with('N'))
    {
        return None;
    }
    let x = opt_i32(ini, section, "PositionX");
    let y = opt_i32(ini, section, "PositionY");
    let col = opt_u32_pos(ini, section, "DispDrawstopCol");
    let row = opt_u32_pos(ini, section, "DispDrawstopRow");
    let image_on = opt_nonempty(ini, section, "ImageOn");
    let image_off = opt_nonempty(ini, section, "ImageOff");
    let mut bitmaps = Vec::new();
    if kind == PanelControlKind::Enclosure {
        let count = ini.int(section, "BitmapCount").min(128);
        for i in 1..=count {
            if let Some(p) = opt_nonempty(ini, section, &format!("Bitmap{i:03}")) {
                bitmaps.push(p);
            }
        }
    }
    let has_pos = x.is_some() && y.is_some();
    let has_grid = col.is_some() && row.is_some();
    let has_art = image_on.is_some() || image_off.is_some() || !bitmaps.is_empty();
    if !has_pos && !has_grid && !has_art {
        return None;
    }
    Some(PanelControl {
        kind,
        index,
        label: label.to_owned(),
        x,
        y,
        col,
        row,
        image_on,
        image_off,
        bitmaps,
    })
}

fn parse_console_panel(
    ini: &Ini,
    manuals: &[Manual],
    couplers: &[CouplerDef],
    tremulants: &[Control],
    switches: &[Control],
    enclosures: &[Control],
) -> Option<ConsolePanel> {
    let width = opt_u32_pos(ini, "Organ", "DispScreenSizeHoriz").unwrap_or(1000);
    let height = opt_u32_pos(ini, "Organ", "DispScreenSizeVert").unwrap_or(660);
    let drawstop_cols = opt_u32_pos(ini, "Organ", "DispDrawstopCols").unwrap_or(4);
    let drawstop_rows = opt_u32_pos(ini, "Organ", "DispDrawstopRows").unwrap_or(6);
    let mut images = Vec::new();
    let image_count = ini.int("Organ", "NumberOfImages").min(256);
    for i in 1..=image_count {
        let sec = format!("Image{i:03}");
        if let Some(path) = opt_nonempty(ini, &sec, "Image") {
            images.push(PanelImage {
                path,
                x: opt_i32(ini, &sec, "PositionX").unwrap_or(0),
                y: opt_i32(ini, &sec, "PositionY").unwrap_or(0),
                width: opt_u32_pos(ini, &sec, "Width"),
                height: opt_u32_pos(ini, &sec, "Height"),
            });
        }
    }
    let mut controls = Vec::new();
    for (i, s) in manuals.iter().flat_map(|m| m.stops.iter()).enumerate() {
        if let Some(c) = parse_panel_control(ini, &s.group, PanelControlKind::Stop, i, &s.name) {
            controls.push(c);
        }
    }
    for (i, cp) in couplers.iter().enumerate() {
        if let Some(c) = parse_panel_control(ini, &cp.group, PanelControlKind::Coupler, i, &cp.name)
        {
            controls.push(c);
        }
    }
    for (i, t) in tremulants.iter().enumerate() {
        if let Some(c) = parse_panel_control(ini, &t.group, PanelControlKind::Tremulant, i, &t.name)
        {
            controls.push(c);
        }
    }
    for (i, sw) in switches.iter().enumerate() {
        if let Some(c) = parse_panel_control(ini, &sw.group, PanelControlKind::Switch, i, &sw.name)
        {
            controls.push(c);
        }
    }
    for (i, enc) in enclosures.iter().enumerate() {
        if let Some(c) =
            parse_panel_control(ini, &enc.group, PanelControlKind::Enclosure, i, &enc.name)
        {
            controls.push(c);
        }
    }
    let has_visuals = !images.is_empty()
        || controls
            .iter()
            .any(|c| c.image_on.is_some() || c.image_off.is_some() || !c.bitmaps.is_empty());
    has_visuals.then_some(ConsolePanel {
        width,
        height,
        drawstop_cols,
        drawstop_rows,
        images,
        controls,
    })
}

pub fn parse_odf_file(path: &Path) -> Result<OrganDef, OdfError> {
    parse_odf_text(&decode(&std::fs::read(path)?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ODF: &str = "; comment\n[Organ]\nChurchName=Test Kirche\nNumberOfManuals=1\nHasPedals=Y\nNumberOfTremulants=1\nNumberOfEnclosures=1\n\
[Manual000]\nName=Pedal\nNumberOfLogicalKeys=30\nFirstAccessibleKeyMIDINoteNumber=36\nNumberOfStops=1\nStop001=1\n\
[Manual001]\nName=Hauptwerk\nNumberOfLogicalKeys=56\nFirstAccessibleKeyMIDINoteNumber=36\nNumberOfStops=2\nStop001=2\nStop002=3\n\
[Stop001]\nName=Subbass 16\nNumberOfLogicalPipes=30\n[Stop002]\nName=Prinzipal 8\nNumberOfLogicalPipes=56\n[stop003]\nname=Oktave 4\nNumberOfLogicalPipes=56\n\
[Tremulant001]\nName=Tremulant\n[Enclosure001]\nName=Schweller\n";

    #[test]
    fn rank_based_stops_borrow_pipes_with_gain_tuning_and_release_files() {
        let text = "[Organ]\nChurchName=New Style\nNumberOfManuals=0\nHasPedals=Y\nGain=6.0\nNumberOfRanks=2\n\
[Manual000]\nName=Pedal\nNumberOfLogicalKeys=32\nFirstAccessibleKeyLogicalKeyNumber=1\nFirstAccessibleKeyMIDINoteNumber=36\nNumberOfStops=2\nStop001=001\nStop002=002\n\
[Switch001]\nName=On\n\
[Stop001]\nName=Bourdon 32\nFunction=And\nSwitchCount=1\nSwitch001=001\nFirstAccessiblePipeLogicalKeyNumber=1\nNumberOfAccessiblePipes=3\nNumberOfRanks=1\nRank001=001\nRank001PipeCount=2\n\
[Stop002]\nName=Mixture\nFirstAccessiblePipeLogicalKeyNumber=1\nNumberOfAccessiblePipes=3\nNumberOfRanks=2\nRank001=002\nRank001FirstPipeNumber=2\nRank002=001\n\
[Rank001]\nName=Subbas\nFirstMidiNoteNumber=24\nNumberOfLogicalPipes=3\nWindchestGroup=002\nGain=-6.0\nPitchTuning=3\n\
Pipe001=Sub\\024-C.wav\nPipe001Gain=6.0\nPipe001PitchTuning=-5\nPipe001LoadRelease=N\nPipe001ReleaseCount=2\nPipe001Release001=Sub\\rel00150\\024-C.wav\nPipe001Release001MaxKeyPressTime=150\nPipe001Release002=Sub\\rel99999\\024-C.wav\n\
Pipe002=Sub\\025-C#.wav\nPipe003=Sub\\026-D.wav\n\
[Rank002]\nName=Mix\nNumberOfLogicalPipes=3\nWindchestGroup=001\nPipe001=Mix\\a.wav\nPipe002=Mix\\b.wav\nPipe003=Mix\\c.wav\n";
        let org = parse_odf_text(text).unwrap();
        assert_eq!((org.rank_sections, org.switch_sections), (2, 1));
        let pedal = &org.manuals[0];
        // The stop takes two pipes from the rank; the third key has nothing.
        assert_eq!(org.pipe_for_note(pedal, "Stop001", 36), Some(1));
        assert_eq!(org.pipe_for_note(pedal, "Stop001", 38), None);
        let p = org.resolve_pipe("Stop001", 1).unwrap();
        assert_eq!(p.path, "Sub\\024-C.wav");
        assert_eq!(
            p.releases,
            vec![
                ReleaseDef {
                    path: "Sub\\rel00150\\024-C.wav".into(),
                    max_key_press_ms: Some(150),
                    tremulant: TremulantMode::Any,
                },
                ReleaseDef {
                    path: "Sub\\rel99999\\024-C.wav".into(),
                    max_key_press_ms: None,
                    tremulant: TremulantMode::Any,
                },
            ]
        );
        assert!((p.pitch_correction_cents - -2.0).abs() < 1e-6);
        // Organ +6 dB, rank -6 dB, pipe +6 dB: +6 dB overall.
        assert!((p.gain - 10f32.powf(6.0 / 20.0)).abs() < 1e-4);
        assert_eq!(p.windchest_group, 2);
        // The second pipe has no separate release and no pipe gain: 0 dB overall.
        let q = org.resolve_pipe("Stop001", 2).unwrap();
        assert!(q.releases.is_empty());
        assert!((q.gain - 1.0).abs() < 1e-4);
        // Multi-rank stop resolves both ranks (Mix\b.wav from Rank002 and Sub\024-C.wav from Rank001).
        let (mix_pipes, silent) = org.resolve_pipes_for_note(pedal, "Stop002", 36);
        assert_eq!(silent, 0);
        assert_eq!(mix_pipes.len(), 2);
        assert_eq!(mix_pipes[0].path, "Mix\\b.wav");
        assert_eq!(mix_pipes[0].windchest_group, 1);
        assert_eq!(mix_pipes[1].path, "Sub\\024-C.wav");
        assert_eq!(mix_pipes[1].windchest_group, 2);
    }

    #[test]
    fn reads_real_stop_names_per_manual() {
        let org = parse_odf_text(ODF).unwrap();
        assert_eq!(org.church_name, "Test Kirche");
        assert_eq!(
            org.manuals
                .iter()
                .map(|m| m.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Pedal", "Hauptwerk"]
        );
        assert!(org.manuals[0].is_pedal);
        assert_eq!(
            org.manuals[1]
                .stops
                .iter()
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            vec!["Prinzipal 8", "Oktave 4"]
        );
        assert_eq!(
            (org.manuals[1].keys, org.manuals[1].first_midi_note),
            (56, 36)
        );
        assert_eq!(org.stop_count(), 3);
        assert_eq!(org.logical_pipes, 142);
        assert_eq!(org.tremulants[0].name, "Tremulant");
        assert_eq!(org.enclosures[0].name, "Schweller");
    }

    #[test]
    fn divided_stop_and_borrowed_pipes_resolve() {
        let odf = "[Organ]\nNumberOfManuals=1\nHasPedals=N\n\
[Manual001]\nName=M\nNumberOfLogicalKeys=56\nFirstAccessibleKeyLogicalKeyNumber=1\nFirstAccessibleKeyMIDINoteNumber=36\nNumberOfStops=3\nStop001=101\nStop002=102\nStop003=103\n\
[Stop101]\nName=Sal Bas\nNumberOfLogicalPipes=2\nFirstAccessiblePipeLogicalKeyNumber=1\nAmplitudeLevel=50\nPipe001=REF:001:003:001\nPipe002=REF:001:003:002\n\
[Stop102]\nName=Sal Disk\nNumberOfLogicalPipes=2\nFirstAccessiblePipeLogicalKeyNumber=25\nPipe001=.\\Sal\\060-C.wav\nPipe002=DUMMY\n\
[Stop103]\nName=Ged Bas\nNumberOfLogicalPipes=2\nAmplitudeLevel=200\nPitchCorrection=5\nPipe001=.\\Ged\\036-C.wav\nPipe002=.\\Ged\\037-C#.wav\nPipe002AmplitudeLevel=50\n";
        let org = parse_odf_text(odf).unwrap();
        let m = &org.manuals[0];
        assert_eq!(org.pipe_for_note(m, "Stop102", 60), Some(1));
        assert_eq!(org.pipe_for_note(m, "Stop102", 59), None);
        assert_eq!(org.pipe_for_note(m, "Stop101", 37), Some(2));
        assert_eq!(org.pipe_for_note(m, "Stop101", 38), None);
        assert_eq!(org.pipe_for_note(m, "Stop101", 35), None);
        let borrowed = org.resolve_pipe("Stop101", 2).unwrap();
        assert_eq!(borrowed.path, ".\\Ged\\037-C#.wav");
        assert!((borrowed.gain - 0.5 * 2.0 * 0.5).abs() < 1e-6);
        assert_eq!(borrowed.pitch_correction_cents, 5.0);
        assert_eq!(org.resolve_pipe("Stop102", 2), None);
        assert_eq!(
            org.resolve_pipe("Stop102", 1).unwrap().path,
            ".\\Sal\\060-C.wav"
        );
    }

    #[test]
    fn reads_windchest_routing_tremulant_and_coupler() {
        let odf = "[Organ]\nNumberOfManuals=1\nHasPedals=Y\nNumberOfWindchestGroups=2\nNumberOfEnclosures=1\nNumberOfTremulants=1\n\
[Manual000]\nName=Ped\nNumberOfCouplers=1\nCoupler001=001\n[Manual001]\nName=Man\n\
[WindchestGroup001]\nNumberOfEnclosures=0\nNumberOfTremulants=0\n\
[WindchestGroup002]\nNumberOfEnclosures=1\nEnclosure001=001\nNumberOfTremulants=1\nTremulant001=001\n\
[Enclosure001]\nName=SW\nAmpMinimumLevel=20\n[Tremulant001]\nName=Trem\nPeriod=175\nAmpModDepth=20\n\
[Coupler001]\nName=Man/Ped\nUnisonOff=N\nDestinationManual=001\nDestinationKeyshift=-12\n";
        let org = parse_odf_text(odf).unwrap();
        assert_eq!(org.windchests[&1], Windchest::default());
        assert_eq!(
            org.windchests[&2],
            Windchest {
                enclosures: vec![1],
                tremulants: vec![1]
            }
        );
        assert_eq!(org.enclosure_min_percent, vec![20.0]);
        assert_eq!(
            org.tremulant_params,
            vec![TremulantParams {
                kind: TremulantType::Synth,
                period_ms: 175.0,
                amp_mod_depth_percent: 20.0
            }]
        );
        let c = &org.couplers[0];
        assert_eq!(
            (
                c.name.as_str(),
                c.source_manual,
                c.destination_manual,
                c.keyshift,
                c.unison_off
            ),
            ("Man/Ped", 0, 1, -12, false)
        );
    }

    /// Pedal (manual 000) and one manual, two generals and one divisional. Laid out like the
    /// generals of a real set, trailing spaces included.
    const COMBINATIONS: &str = "[Organ]\nNumberOfManuals=1\nHasPedals=Y\nNumberOfGenerals=2\n\
NumberOfTremulants=1\nDivisionalsStoreTremulants=N\nDivisionalsStoreIntermanualCouplers=Y\n\
[Manual000]\nNumberOfStops=2\nStop001=001\nStop002=002\nNumberOfCouplers=1\nCoupler001=001\n\
[Manual001]\nNumberOfStops=2\nStop001=101\nStop002=102\nNumberOfTremulants=1\nTremulant001=001\n\
NumberOfCouplers=1\nCoupler001=002\nNumberOfDivisionals=1\nDivisional001=005\n\
[Stop001]\n[Stop002]\n[Stop101]\n[Stop102]\n[Tremulant001]\n\
[Coupler001]\nDestinationManual=001\n[Coupler002]\nDestinationManual=001\n\
[General001]\nName=Soft\nNumberOfStops=3\n; PEDAL\n\
StopManual001=000 \nStopNumber001=-001\nStopManual002=000\nStopNumber002=002 \n\
StopManual003=001 \nStopNumber003=001\n\
NumberOfCouplers=1\nCouplerManual001=000\nCouplerNumber001=001\n\
NumberOfTremulants=1\nTremulantNumber001=-001\n\
[General002]\nName=Broken\nNumberOfStops=2\n\
StopManual001=001\nStopNumber001=009\nStopManual002=001\nStopNumber002=002\n\
[Divisional005]\nName=D1\nNumberOfStops=2\nStop001=-001\nStop002=002\n\
NumberOfTremulants=1\nTremulant001=001\nNumberOfCouplers=1\nCoupler001=001\n";

    fn on(list: &[(&str, bool)]) -> Vec<(String, bool)> {
        list.iter().map(|(g, v)| ((*g).to_owned(), *v)).collect()
    }

    #[test]
    fn generals_resolve_signed_numbers_to_section_names() {
        let org = parse_odf_text(COMBINATIONS).unwrap();
        let soft = &org.odf_generals[0];
        assert_eq!((soft.number, soft.name.as_str()), (1, "Soft"));
        assert_eq!(
            soft.stops,
            on(&[("Stop001", false), ("Stop002", true), ("Stop101", true)])
        );
        assert_eq!(soft.couplers, on(&[("Coupler001", true)]));
        assert_eq!(soft.tremulants, on(&[("Tremulant001", false)]));
        assert!(soft.switches.is_empty());
    }

    #[test]
    fn a_number_the_organ_does_not_have_is_left_out_with_a_warning() {
        let org = parse_odf_text(COMBINATIONS).unwrap();
        assert_eq!(org.odf_generals[1].stops, on(&[("Stop102", true)]));
        assert_eq!(org.odf_warnings.len(), 1, "{:?}", org.odf_warnings);
        assert!(org.odf_warnings[0].contains("General002"));
    }

    #[test]
    fn divisionals_are_manual_local_and_obey_the_store_flags() {
        let org = parse_odf_text(COMBINATIONS).unwrap();
        let d = &org.odf_divisionals[&1][0];
        assert_eq!((d.number, d.name.as_str()), (1, "D1"));
        assert_eq!(d.stops, on(&[("Stop101", false), ("Stop102", true)]));
        // The coupler to its own manual is not stored (no intramanual flag), nor is the
        // tremulant.
        assert!(d.couplers.is_empty() && d.tremulants.is_empty());
        let stored = parse_odf_text(
            &COMBINATIONS
                .replace("StoreTremulants=N", "StoreTremulants=Y")
                .replace(
                    "[Organ]\n",
                    "[Organ]\nDivisionalsStoreIntramanualCouplers=Y\n",
                ),
        )
        .unwrap();
        let d = &stored.odf_divisionals[&1][0];
        assert_eq!(d.couplers, on(&[("Coupler002", true)]));
        assert_eq!(d.tremulants, on(&[("Tremulant001", true)]));
    }

    #[test]
    fn switch_entries_are_read_with_organ_and_manual_numbering() {
        let text = COMBINATIONS
            .replace("[Organ]\n", "[Organ]\nNumberOfSwitches=2\n")
            .replace(
                "[Manual001]\n",
                "[Manual001]\nNumberOfSwitches=1\nSwitch001=002\n",
            )
            .replace(
                "Name=Soft\n",
                "Name=Soft\nNumberOfSwitches=1\nSwitchNumber001=001\n",
            )
            .replace("Name=D1\n", "Name=D1\nNumberOfSwitches=1\nSwitch001=-001\n")
            + "[Switch001]\n[Switch002]\n";
        let org = parse_odf_text(&text).unwrap();
        assert_eq!(org.odf_generals[0].switches, on(&[("Switch001", true)]));
        let d = &org.odf_divisionals[&1][0];
        assert_eq!(d.switches, on(&[("Switch002", false)]));
    }

    #[test]
    fn a_missing_combination_section_keeps_the_other_numbers() {
        let text = COMBINATIONS.replace("[General001]", "[NotAGeneral]");
        let org = parse_odf_text(&text).unwrap();
        assert_eq!(org.odf_generals.len(), 1);
        assert_eq!(org.odf_generals[0].number, 2);
        assert!(org.odf_warnings.iter().any(|w| w.contains("General001")));
    }

    #[test]
    fn section_and_key_lookup_ignore_case() {
        let ini = Ini::parse(ODF);
        assert_eq!(ini.get("STOP003", "NAME"), Some("Oktave 4"));
    }

    #[test]
    fn rejects_text_without_organ_section() {
        assert!(matches!(
            parse_odf_text("[Stop001]\nName=x\n"),
            Err(OdfError::NoOrganSection)
        ));
    }

    #[test]
    fn decodes_bom_utf8_and_single_byte_text() {
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a']), "a");
        assert_eq!(decode(&[b'B', b'u', b'r', b'e', 0xE5]), "Bure\u{e5}");
    }

    #[test]
    fn reads_wave_tremulant_type_and_pipe_is_tremulant_flags() {
        let odf = "[Organ]\nNumberOfManuals=1\nNumberOfWindchestGroups=1\nNumberOfTremulants=2\n\
[Manual001]\nName=Great\nNumberOfStops=1\nStop001=001\n\
[WindchestGroup001]\nNumberOfTremulants=2\nTremulant001=001\nTremulant002=002\n\
[Tremulant001]\nName=Wave Trem\nTremulantType=Wave\n\
[Tremulant002]\nName=Synth Trem\nPeriod=180\nAmpModDepth=18\n\
[Stop001]\nName=Flute 8'\nWindchestGroup=001\nNumberOfLogicalPipes=1\n\
Pipe001=flute_dry.wav\nPipe001IsTremulant=0\n\
Pipe001AttackCount=1\nPipe001Attack001=flute_trem.wav\nPipe001Attack001IsTremulant=1\n\
Pipe001ReleaseCount=2\n\
Pipe001Release001=rel_dry.wav\nPipe001Release001IsTremulant=0\n\
Pipe001Release002=rel_trem.wav\nPipe001Release002IsTremulant=1\n";
        let org = parse_odf_text(odf).unwrap();
        assert_eq!(org.tremulant_params[0].kind, TremulantType::Wave);
        assert_eq!(org.tremulant_params[1].kind, TremulantType::Synth);
        let pipe = org.resolve_pipe("Stop001", 1).unwrap();
        assert_eq!(pipe.tremulant, TremulantMode::NonTremulant);
        assert_eq!(pipe.alt_attacks.len(), 1);
        assert_eq!(pipe.alt_attacks[0].path, "flute_trem.wav");
        assert_eq!(pipe.alt_attacks[0].tremulant, TremulantMode::Tremulant);
        assert_eq!(pipe.releases.len(), 2);
        assert_eq!(pipe.releases[0].tremulant, TremulantMode::NonTremulant);
        assert_eq!(pipe.releases[1].tremulant, TremulantMode::Tremulant);
    }

    #[test]
    fn reads_photographic_console_panel_and_bitmaps() {
        let odf = "[Organ]\nChurchName=Burea\nNumberOfManuals=1\nNumberOfEnclosures=1\n\
DispScreenSizeHoriz=960\nDispScreenSizeVert=580\nDispDrawstopCols=4\nDispDrawstopRows=6\n\
NumberOfImages=1\n\
[Image001]\nImage=.\\ConsoleImages\\Background.png\nPositionX=0\nPositionY=0\nWidth=960\nHeight=580\n\
[Manual001]\nName=Great\nNumberOfStops=2\nStop001=001\nStop002=002\n\
[Stop001]\nName=Principal 8'\nPositionX=120\nPositionY=80\n\
ImageOn=.\\ConsoleImages\\StopOn.png\nImageOff=.\\ConsoleImages\\StopOff.png\n\
[Stop002]\nName=Hidden\nDisplayed=N\nPositionX=200\nPositionY=80\n\
[Enclosure001]\nName=Swell\nPositionX=525\nPositionY=429\nBitmapCount=2\n\
Bitmap001=./ConsoleImages/Swell-0.png\nBitmap002=./ConsoleImages/Swell-1.png\n";
        let org = parse_odf_text(odf).unwrap();
        let panel = org.panel.expect("expected photographic console panel");
        assert_eq!(panel.width, 960);
        assert_eq!(panel.height, 580);
        assert_eq!(panel.images.len(), 1);
        assert_eq!(panel.images[0].path, ".\\ConsoleImages\\Background.png");
        assert_eq!(panel.controls.len(), 2);
        assert_eq!(panel.controls[0].kind, PanelControlKind::Stop);
        assert_eq!(panel.controls[0].x, Some(120));
        assert_eq!(
            panel.controls[0].image_on.as_deref(),
            Some(".\\ConsoleImages\\StopOn.png")
        );
        assert_eq!(panel.controls[1].kind, PanelControlKind::Enclosure);
        assert_eq!(panel.controls[1].bitmaps.len(), 2);
    }
}
