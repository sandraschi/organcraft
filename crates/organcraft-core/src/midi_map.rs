//! MIDI CC learn and per-box expression / console control mapping, persisted to
//! `%LOCALAPPDATA%\organcraft\midi_map.json`.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Console control that a MIDI CC message can drive.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MidiTarget {
    Enclosure { index: usize },
    Stop { index: usize },
    Coupler { index: usize },
    Tremulant { index: usize },
    ReverbWet,
    GeneralCancel,
}

/// One MIDI CC binding (optionally filtered to a 0-based MIDI channel).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiBinding {
    pub channel: Option<u8>,
    pub cc: u8,
    pub target: MidiTarget,
}

/// Persisted table of MIDI CC bindings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct MidiMap {
    pub bindings: Vec<MidiBinding>,
}

impl MidiMap {
    /// Default persistence path `%LOCALAPPDATA%\organcraft\midi_map.json`.
    pub fn default_path() -> PathBuf {
        let base = std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        base.join("organcraft").join("midi_map.json")
    }

    /// Load from `path`, returning an empty map if missing or unreadable.
    pub fn load_or_default(path: &Path) -> Self {
        std::fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str::<Self>(&s).ok())
            .unwrap_or_default()
    }

    /// Save as pretty JSON, creating parent folders as needed.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        let text = serde_json::to_string_pretty(self).map_err(|e| e.to_string())?;
        std::fs::write(path, text).map_err(|e| e.to_string())
    }

    /// Bind `(channel, cc)` to `target`, replacing any previous binding for the same target.
    pub fn bind(&mut self, channel: Option<u8>, cc: u8, target: MidiTarget) {
        self.bindings.retain(|b| b.target != target);
        self.bindings.push(MidiBinding {
            channel,
            cc: cc & 0x7F,
            target,
        });
    }

    /// Remove all bindings.
    pub fn clear(&mut self) {
        self.bindings.clear();
    }

    /// All targets triggered by an incoming `(channel, cc)` message.
    pub fn targets_for_cc(&self, channel: u8, cc: u8) -> Vec<MidiTarget> {
        self.bindings
            .iter()
            .filter(|b| b.cc == cc && b.channel.is_none_or(|ch| ch == channel))
            .map(|b| b.target)
            .collect()
    }

    /// True if any enclosure has an explicit per-box CC binding (disables the all-boxes fallback).
    pub fn has_enclosure_bindings(&self) -> bool {
        self.bindings
            .iter()
            .any(|b| matches!(b.target, MidiTarget::Enclosure { .. }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn per_box_enclosure_bindings_and_disk_round_trip() {
        let mut map = MidiMap::default();
        assert!(!map.has_enclosure_bindings());
        map.bind(Some(0), 11, MidiTarget::Enclosure { index: 0 });
        map.bind(Some(0), 4, MidiTarget::Enclosure { index: 1 });
        assert!(map.has_enclosure_bindings());
        assert_eq!(
            map.targets_for_cc(0, 11),
            vec![MidiTarget::Enclosure { index: 0 }]
        );
        assert_eq!(
            map.targets_for_cc(0, 4),
            vec![MidiTarget::Enclosure { index: 1 }]
        );
        assert!(map.targets_for_cc(1, 11).is_empty());

        let path = std::env::temp_dir().join("organcraft_midi_map_test.json");
        map.save(&path).unwrap();
        let loaded = MidiMap::load_or_default(&path);
        let _ = std::fs::remove_file(&path);
        assert_eq!(loaded, map);
    }
}
