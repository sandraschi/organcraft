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

/// One separate release sample for a pipe, chosen by how long the key was held.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReleaseDef {
    pub path: String,
    /// Maximum key hold time in milliseconds (`PipeNNNReleaseMMMMaxKeyPressTime`).
    /// `None` (or negative in ODF) means the default / long-press release.
    pub max_key_press_ms: Option<u32>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PipeDef {
    pub source: PipeSource,
    pub amplitude_percent: f32,
    /// `PipeNNNGain`, decibels on top of the amplitude level.
    pub gain_db: f32,
    /// `PipeNNNPitchTuning` plus `PipeNNNPitchCorrection`, in cents.
    pub pitch_cents: f32,
    /// Alternative attack sample paths (`PipeNNNAttackCount` / `PipeNNNAttackMMM`).
    pub alt_attacks: Vec<String>,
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
    pub alt_attacks: Vec<String>,
    pub releases: Vec<ReleaseDef>,
}

/// Which enclosures and tremulants act on the pipes of a windchest group (1-based numbers).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct Windchest {
    pub enclosures: Vec<u32>,
    pub tremulants: Vec<u32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct TremulantParams {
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
            let alt_attacks: Vec<String> = (1..=attack_count)
                .filter_map(|a| {
                    let path = ini.get(group, &format!("{pipe}Attack{a:03}"))?.trim();
                    (!path.is_empty()).then(|| path.to_owned())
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
                    Some(ReleaseDef {
                        path: path.to_owned(),
                        max_key_press_ms: max_ms,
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
    Ok(OrganDef {
        stop_details,
        windchests,
        enclosure_min_percent,
        tremulant_params,
        couplers,
        church_name: ini.text("Organ", "ChurchName", ""),
        church_address: ini.text("Organ", "ChurchAddress", ""),
        builder: ini.text("Organ", "OrganBuilder", ""),
        manuals,
        tremulants: numbered(&ini, "NumberOfTremulants", "Tremulant"),
        enclosures: numbered(&ini, "NumberOfEnclosures", "Enclosure"),
        switches,
        switch_defaults,
        rank_sections,
        logical_pipes,
        amplitude_percent: ini.float("Organ", "AmplitudeLevel", 100.0),
        gain_db: ini.float("Organ", "Gain", 0.0),
        switch_sections,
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
                },
                ReleaseDef {
                    path: "Sub\\rel99999\\024-C.wav".into(),
                    max_key_press_ms: None,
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
}
