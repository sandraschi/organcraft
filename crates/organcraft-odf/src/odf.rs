//! Reader for the GrandOrgue `.organ` definition dialect (INI): console layer.
//!
//! Covers manuals, stops, tremulants, enclosures and pipe counts. Ranks, pipes, switches and
//! couplers are Planned. Written against real sample sets, not against GrandOrgue source.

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
            } else if let (Some((k, v)), Some(last)) = (line.split_once('='), ini.sections.last_mut()) {
                last.1.insert(k.trim().to_ascii_lowercase(), v.trim().to_owned());
            }
        }
        ini
    }

    pub fn section(&self, name: &str) -> Option<&BTreeMap<String, String>> {
        self.sections.iter().find(|(n, _)| n.eq_ignore_ascii_case(name)).map(|(_, s)| s)
    }

    pub fn get(&self, section: &str, key: &str) -> Option<&str> {
        self.section(section)?.get(&key.to_ascii_lowercase()).map(String::as_str)
    }

    fn int(&self, section: &str, key: &str) -> u32 {
        self.get(section, key).and_then(|v| v.trim().parse().ok()).unwrap_or(0)
    }

    fn text(&self, section: &str, key: &str, default: &str) -> String {
        self.get(section, key).filter(|v| !v.is_empty()).unwrap_or(default).to_owned()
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
    pub keys: u32,
    pub stops: Vec<Control>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct OrganDef {
    pub church_name: String,
    pub church_address: String,
    pub builder: String,
    pub manuals: Vec<Manual>,
    pub tremulants: Vec<Control>,
    pub enclosures: Vec<Control>,
    pub rank_sections: u32,
    pub logical_pipes: u32,
}

impl OrganDef {
    pub fn stop_count(&self) -> usize {
        self.manuals.iter().map(|m| m.stops.len()).sum()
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
    let has_pedals = ini.text("Organ", "HasPedals", "N").to_ascii_uppercase().starts_with('Y');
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
                Control { group: sgroup, name }
            })
            .collect();
        manuals.push(Manual {
            name: ini.text(&group, "Name", &group),
            is_pedal: idx == 0,
            first_midi_note: ini.int(&group, "FirstAccessibleKeyMIDINoteNumber"),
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
    let mut logical_pipes = 0;
    for (name, keys) in &ini.sections {
        let rank = is_numbered(name, "Rank");
        if rank {
            rank_sections += 1;
        }
        if rank || is_numbered(name, "Stop") {
            logical_pipes += keys.get("numberoflogicalpipes").and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        }
    }
    Ok(OrganDef {
        church_name: ini.text("Organ", "ChurchName", ""),
        church_address: ini.text("Organ", "ChurchAddress", ""),
        builder: ini.text("Organ", "OrganBuilder", ""),
        manuals,
        tremulants: numbered(&ini, "NumberOfTremulants", "Tremulant"),
        enclosures: numbered(&ini, "NumberOfEnclosures", "Enclosure"),
        rank_sections,
        logical_pipes,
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
    fn reads_real_stop_names_per_manual() {
        let org = parse_odf_text(ODF).unwrap();
        assert_eq!(org.church_name, "Test Kirche");
        assert_eq!(org.manuals.iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), vec!["Pedal", "Hauptwerk"]);
        assert!(org.manuals[0].is_pedal);
        assert_eq!(org.manuals[1].stops.iter().map(|s| s.name.as_str()).collect::<Vec<_>>(), vec!["Prinzipal 8", "Oktave 4"]);
        assert_eq!((org.manuals[1].keys, org.manuals[1].first_midi_note), (56, 36));
        assert_eq!(org.stop_count(), 3);
        assert_eq!(org.logical_pipes, 142);
        assert_eq!(org.tremulants[0].name, "Tremulant");
        assert_eq!(org.enclosures[0].name, "Schweller");
    }

    #[test]
    fn section_and_key_lookup_ignore_case() {
        let ini = Ini::parse(ODF);
        assert_eq!(ini.get("STOP003", "NAME"), Some("Oktave 4"));
    }

    #[test]
    fn rejects_text_without_organ_section() {
        assert!(matches!(parse_odf_text("[Stop001]\nName=x\n"), Err(OdfError::NoOrganSection)));
    }

    #[test]
    fn decodes_bom_utf8_and_single_byte_text() {
        assert_eq!(decode(&[0xEF, 0xBB, 0xBF, b'a']), "a");
        assert_eq!(decode(&[b'B', b'u', b'r', b'e', 0xE5]), "Bure\u{e5}");
    }
}
