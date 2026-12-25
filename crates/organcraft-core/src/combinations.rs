//! Organ combinations (generals, divisionals), setter, stepper (sequencer), and registration
//! undo/redo history, persisted per organ as JSON under `%LOCALAPPDATA%\organcraft\combinations`.

use organcraft_odf::odf::{OdfCombination, OrganDef};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Number of default general pistons (G1..G10).
pub const DEFAULT_GENERALS: usize = 10;
/// Number of default divisional pistons per manual (D1..D6).
pub const DEFAULT_DIVISIONALS: usize = 6;
/// Maximum number of registration undo steps kept in memory.
pub const MAX_UNDO: usize = 64;

/// A console registration snapshot using ODF section group ids (stable across reloads).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Registration {
    pub stops: Vec<String>,
    pub couplers: Vec<String>,
    pub tremulants: Vec<String>,
    /// Console switches that are not the drawknob of a stop, those that are on. `None` (and
    /// every bank written before this field): leave the switches as they are.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub switches: Option<Vec<String>>,
    /// The sections a recall sets, on when listed above and otherwise off; everything else
    /// stays as it is (how a combination of the organ definition works). Empty (the person's
    /// own combinations): the whole registration, for a divisional the stops of its manual.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub governs: Vec<String>,
}

/// Slots of a bank that generals can occupy.
pub const MAX_GENERALS: usize = 64;
/// Slots of a bank that the divisionals of one manual can occupy.
pub const MAX_DIVISIONALS: usize = 32;

/// One combination of the organ definition, placed on a piston slot.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OdfPiston {
    /// 0-based piston slot.
    pub slot: usize,
    pub name: String,
    pub registration: Registration,
}

impl OdfPiston {
    /// Turns nothing on: a placeholder of the set's maker. It is listed but put on no piston.
    pub fn is_empty(&self) -> bool {
        let r = &self.registration;
        r.stops.is_empty()
            && r.couplers.is_empty()
            && r.tremulants.is_empty()
            && r.switches.as_ref().is_none_or(Vec::is_empty)
    }
}

/// The combinations the organ definition ships, ready for a [`CombinationBank`]. How the
/// definition is read, and what a recall does with entries it does not list, is described
/// at [`OdfCombination`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OdfBank {
    pub generals: Vec<OdfPiston>,
    /// By 0-based manual index.
    pub divisionals: BTreeMap<usize, Vec<OdfPiston>>,
    /// What was left out, and why.
    pub warnings: Vec<String>,
}

fn drawn(entries: &[(String, bool)]) -> Vec<String> {
    entries
        .iter()
        .filter(|(_, on)| *on)
        .map(|(g, _)| g.clone())
        .collect()
}

fn piston(c: &OdfCombination) -> OdfPiston {
    OdfPiston {
        slot: c.number.saturating_sub(1),
        name: c.name.clone(),
        registration: Registration {
            stops: drawn(&c.stops),
            couplers: drawn(&c.couplers),
            tremulants: drawn(&c.tremulants),
            switches: (!c.switches.is_empty()).then(|| drawn(&c.switches)),
            governs: [&c.stops, &c.couplers, &c.tremulants, &c.switches]
                .into_iter()
                .flatten()
                .map(|(g, _)| g.clone())
                .collect(),
        },
    }
}

impl OdfBank {
    pub fn from_def(def: &OrganDef) -> Self {
        let mut warnings = def.odf_warnings.clone();
        let mut fit = |list: &[OdfCombination], room: usize, what: &str| -> Vec<OdfPiston> {
            let out: Vec<OdfPiston> = list
                .iter()
                .filter(|c| c.number <= room)
                .map(piston)
                .collect();
            if out.len() < list.len() {
                warnings.push(format!(
                    "{} {what} of the organ definition are beyond the {room} slots; left out",
                    list.len() - out.len()
                ));
            }
            out
        };
        let generals = fit(&def.odf_generals, MAX_GENERALS, "generals");
        let divisionals = def
            .odf_divisionals
            .iter()
            .map(|(m, list)| (*m, fit(list, MAX_DIVISIONALS, "divisionals")))
            .collect();
        Self {
            generals,
            divisionals,
            warnings,
        }
    }

    /// Whether no combination turns anything on.
    pub fn is_empty(&self) -> bool {
        self.general_count() == 0 && self.divisional_count() == 0
    }

    /// How many generals turn something on.
    pub fn general_count(&self) -> usize {
        self.generals.iter().filter(|p| !p.is_empty()).count()
    }

    /// How many divisionals, on all manuals together, turn something on.
    pub fn divisional_count(&self) -> usize {
        self.divisionals
            .values()
            .flatten()
            .filter(|p| !p.is_empty())
            .count()
    }
}

/// `pistons` on their slots, in a row of at least `least` slots. A placeholder leaves its
/// slot empty.
fn slots(pistons: &[OdfPiston], least: usize) -> Vec<Option<Registration>> {
    let filled = || pistons.iter().filter(|p| !p.is_empty());
    let len = filled().map(|p| p.slot + 1).max().unwrap_or(0).max(least);
    let mut out = vec![None; len];
    for p in filled() {
        if let Some(s) = out.get_mut(p.slot) {
            *s = Some(p.registration.clone());
        }
    }
    out
}

/// Saved combinations for one organ: generals, per-manual divisionals, and an ordered stepper.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CombinationBank {
    pub organ_id: String,
    pub generals: Vec<Option<Registration>>,
    pub divisionals: BTreeMap<usize, Vec<Option<Registration>>>,
    pub stepper: Vec<Registration>,
    pub stepper_index: usize,
}

impl CombinationBank {
    /// Empty bank for `organ_id` with default general slots.
    pub fn new(organ_id: impl Into<String>) -> Self {
        Self {
            organ_id: organ_id.into(),
            generals: vec![None; DEFAULT_GENERALS],
            divisionals: BTreeMap::new(),
            stepper: Vec::new(),
            stepper_index: 0,
        }
    }

    /// Store a general piston (`0`-based slot; grows up to 64 slots if needed).
    pub fn store_general(&mut self, slot: usize, reg: Registration) -> Result<(), String> {
        if slot >= 64 {
            return Err("general slot must be 0..64".into());
        }
        if slot >= self.generals.len() {
            self.generals.resize(slot + 1, None);
        }
        self.generals[slot] = Some(reg);
        Ok(())
    }

    /// Recall a general piston (`0`-based slot).
    pub fn recall_general(&self, slot: usize) -> Option<&Registration> {
        self.generals.get(slot).and_then(Option::as_ref)
    }

    /// Store a divisional piston for `manual` (`0`-based slot, up to 32 per manual).
    pub fn store_divisional(
        &mut self,
        manual: usize,
        slot: usize,
        reg: Registration,
    ) -> Result<(), String> {
        if slot >= 32 {
            return Err("divisional slot must be 0..32".into());
        }
        let bank = self
            .divisionals
            .entry(manual)
            .or_insert_with(|| vec![None; DEFAULT_DIVISIONALS]);
        if slot >= bank.len() {
            bank.resize(slot + 1, None);
        }
        bank[slot] = Some(reg);
        Ok(())
    }

    /// Recall a divisional piston for `manual`.
    pub fn recall_divisional(&self, manual: usize, slot: usize) -> Option<&Registration> {
        self.divisionals
            .get(&manual)
            .and_then(|b| b.get(slot))
            .and_then(Option::as_ref)
    }

    /// Store into stepper cue `slot` (or append if `slot >= stepper.len()`).
    pub fn store_stepper(&mut self, slot: Option<usize>, reg: Registration) -> usize {
        match slot {
            Some(i) if i < self.stepper.len() => {
                self.stepper[i] = reg;
                self.stepper_index = i;
                i
            }
            _ => {
                self.stepper.push(reg);
                self.stepper_index = self.stepper.len() - 1;
                self.stepper_index
            }
        }
    }

    /// Advance the stepper by one cue (wrapping or clamping at the end) and return it.
    pub fn stepper_next(&mut self) -> Option<(usize, &Registration)> {
        if self.stepper.is_empty() {
            return None;
        }
        let next = (self.stepper_index + 1).min(self.stepper.len() - 1);
        self.stepper_index = next;
        self.stepper.get(next).map(|r| (next, r))
    }

    /// Move the stepper back by one cue (clamping at 0) and return it.
    pub fn stepper_prev(&mut self) -> Option<(usize, &Registration)> {
        if self.stepper.is_empty() {
            return None;
        }
        let prev = self.stepper_index.saturating_sub(1);
        self.stepper_index = prev;
        self.stepper.get(prev).map(|r| (prev, r))
    }

    /// Stable filename slug derived from an organ path or church name.
    pub fn slug(organ_name_or_path: &str) -> String {
        let mut s: String = organ_name_or_path
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() {
                    c.to_ascii_lowercase()
                } else {
                    '_'
                }
            })
            .collect();
        while s.contains("__") {
            s = s.replace("__", "_");
        }
        let trimmed = s.trim_matches('_');
        let trimmed = if trimmed.is_empty() { "organ" } else { trimmed };
        let cut = trimmed.len().min(64);
        trimmed[..cut].to_owned()
    }

    /// Default persistence path under `%LOCALAPPDATA%\organcraft\combinations\<slug>.json`.
    pub fn default_path(organ_id: &str) -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        Self::path_in(&base.join("organcraft").join("combinations"), organ_id)
    }

    /// The bank file of `organ_id` in the folder `dir`.
    pub fn path_in(dir: &Path, organ_id: &str) -> PathBuf {
        dir.join(format!("{}.json", Self::slug(organ_id)))
    }

    /// Replace the generals and divisionals with those of the organ definition. The stepper
    /// stays.
    pub fn replace_from_odf(&mut self, odf: &OdfBank) {
        self.generals = slots(&odf.generals, DEFAULT_GENERALS);
        self.divisionals = odf
            .divisionals
            .iter()
            .filter(|(_, list)| list.iter().any(|p| !p.is_empty()))
            .map(|(m, list)| (*m, slots(list, DEFAULT_DIVISIONALS)))
            .collect();
    }

    /// Copy the bank file at `path` beside itself as `<file>.bak-<seconds since 1970>`. An
    /// earlier backup is never overwritten.
    pub fn backup(path: &Path) -> Result<PathBuf, String> {
        use std::io::Write;
        let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
        let stamp = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_err(|e| e.to_string())?
            .as_secs();
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        for n in 0..100 {
            let suffix = if n == 0 {
                String::new()
            } else {
                format!("-{n}")
            };
            let to = path.with_file_name(format!("{name}.bak-{stamp}{suffix}"));
            match std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&to)
            {
                Ok(mut f) => {
                    f.write_all(&bytes).map_err(|e| e.to_string())?;
                    return Ok(to);
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(e.to_string()),
            }
        }
        Err("too many backups in the same second".into())
    }

    /// Load a bank from `path`, or return a fresh empty bank if the file does not exist.
    pub fn load_or_new(path: &Path, organ_id: &str) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|text| serde_json::from_str::<Self>(&text).ok())
            .unwrap_or_else(|| Self::new(organ_id))
    }

    /// Persist the bank as pretty JSON to `path`, creating parent folders as needed.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }
}

/// Bounded undo/redo stack for console registration changes.
#[derive(Debug, Default, Clone)]
pub struct UndoStack {
    past: Vec<Registration>,
    future: Vec<Registration>,
}

impl UndoStack {
    /// Record the state *before* a mutation; clears the redo stack.
    pub fn push(&mut self, before: Registration) {
        if self.past.last() == Some(&before) {
            return;
        }
        if self.past.len() >= MAX_UNDO {
            self.past.remove(0);
        }
        self.past.push(before);
        self.future.clear();
    }

    /// Pop the previous registration, pushing `current` onto the redo stack.
    pub fn undo(&mut self, current: Registration) -> Option<Registration> {
        let prev = self.past.pop()?;
        self.future.push(current);
        Some(prev)
    }

    /// Pop the next registration, pushing `current` onto the undo stack.
    pub fn redo(&mut self, current: Registration) -> Option<Registration> {
        let next = self.future.pop()?;
        self.past.push(current);
        Some(next)
    }

    /// Clear both stacks (e.g. when loading a new organ).
    pub fn clear(&mut self) {
        self.past.clear();
        self.future.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.past.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.future.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(stops: &[&str]) -> Registration {
        Registration {
            stops: stops.iter().map(|s| (*s).to_owned()).collect(),
            couplers: Vec::new(),
            tremulants: Vec::new(),
            ..Registration::default()
        }
    }

    #[test]
    fn generals_divisionals_and_stepper_round_trip_on_disk() {
        let mut bank = CombinationBank::new("Pitea Extended");
        bank.store_general(0, reg(&["Stop001", "Stop002"])).unwrap();
        bank.store_divisional(1, 2, reg(&["Stop010"])).unwrap();
        assert_eq!(bank.store_stepper(None, reg(&["Stop001"])), 0);
        assert_eq!(bank.store_stepper(None, reg(&["Stop001", "Stop002"])), 1);

        let dir = std::env::temp_dir().join("organcraft_combo_test");
        let path = dir.join("pitea.json");
        bank.save(&path).unwrap();
        let loaded = CombinationBank::load_or_new(&path, "Pitea Extended");
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded, bank);
        assert_eq!(
            loaded.recall_general(0),
            Some(&reg(&["Stop001", "Stop002"]))
        );
        assert_eq!(loaded.recall_divisional(1, 2), Some(&reg(&["Stop010"])));
    }

    #[test]
    fn stepper_clamps_at_bounds() {
        let mut bank = CombinationBank::new("Test");
        bank.store_stepper(None, reg(&["Stop001"]));
        bank.store_stepper(None, reg(&["Stop002"]));
        bank.stepper_index = 0;
        assert_eq!(bank.stepper_prev().map(|(i, _)| i), Some(0));
        assert_eq!(bank.stepper_next().map(|(i, _)| i), Some(1));
        assert_eq!(bank.stepper_next().map(|(i, _)| i), Some(1));
    }

    #[test]
    fn undo_and_redo_preserve_history() {
        let mut u = UndoStack::default();
        assert!(!u.can_undo() && !u.can_redo());
        u.push(reg(&[]));
        u.push(reg(&["Stop001"]));
        let r1 = u.undo(reg(&["Stop001", "Stop002"])).unwrap();
        assert_eq!(r1, reg(&["Stop001"]));
        assert!(u.can_redo());
        let r2 = u.redo(r1).unwrap();
        assert_eq!(r2, reg(&["Stop001", "Stop002"]));
    }
}
