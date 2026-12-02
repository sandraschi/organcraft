//! The user's MIDI collection: files in one folder plus an `index.json` with title, composer,
//! where each file came from and under which licence.
//!
//! Default folder: `%LOCALAPPDATA%\organcraft\midi`. Every file is checked with the MIDI parser
//! before it is added, so the library never holds something the player cannot read.

use crate::catalogue::MutopiaPiece;
use crate::{midifile, CoreError};
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MidiEntry {
    pub id: u64,
    pub title: String,
    pub composer: String,
    /// mutopia, import or demo
    pub source: String,
    pub licence: String,
    /// File name inside the library folder.
    pub file: String,
    #[serde(default)]
    pub mutopia_id: Option<u32>,
    #[serde(default)]
    pub notes: String,
    pub voices: usize,
    pub seconds: f64,
    pub added_unix: u64,
}

/// Fields that may be changed with `update`; `None` leaves a field as it is.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct EntryUpdate {
    pub title: Option<String>,
    pub composer: Option<String>,
    pub licence: Option<String>,
    pub notes: Option<String>,
}

pub struct Library {
    dir: PathBuf,
    entries: Vec<MidiEntry>,
}

pub const UNKNOWN_LICENCE: &str = "unknown (personal use only)";

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// A file name that is safe on Windows and unique enough.
fn safe_name(stem: &str, id: u64) -> String {
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '-' || c == '_' {
                c
            } else {
                '_'
            }
        })
        .take(60)
        .collect();
    format!("{id}_{cleaned}.mid")
}

impl Library {
    pub fn default_dir() -> PathBuf {
        std::env::var_os("LOCALAPPDATA")
            .map_or_else(std::env::temp_dir, PathBuf::from)
            .join("organcraft")
            .join("midi")
    }

    /// Open (or create) a library folder.
    pub fn open(dir: &Path) -> Result<Self, CoreError> {
        std::fs::create_dir_all(dir)?;
        let index = dir.join("index.json");
        let entries = if index.exists() {
            serde_json::from_slice(&std::fs::read(&index)?)?
        } else {
            Vec::new()
        };
        Ok(Self {
            dir: dir.to_path_buf(),
            entries,
        })
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn entries(&self) -> &[MidiEntry] {
        &self.entries
    }

    pub fn get(&self, id: u64) -> Option<&MidiEntry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn path_of(&self, e: &MidiEntry) -> PathBuf {
        self.dir.join(&e.file)
    }

    pub fn read(&self, id: u64) -> Result<Vec<u8>, CoreError> {
        let e = self
            .get(id)
            .ok_or_else(|| CoreError::BadParams(format!("no MIDI entry {id}")))?;
        Ok(std::fs::read(self.path_of(e))?)
    }

    fn save(&self) -> Result<(), CoreError> {
        let tmp = self.dir.join("index.json.tmp");
        let mut json = serde_json::to_string_pretty(&self.entries)?;
        json.push('\n');
        std::fs::write(&tmp, json)?;
        std::fs::rename(&tmp, self.dir.join("index.json"))?;
        Ok(())
    }

    fn next_id(&self) -> u64 {
        self.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1
    }

    /// Add a MIDI file from bytes. The bytes must parse.
    pub fn add_bytes(
        &mut self,
        bytes: &[u8],
        title: &str,
        composer: &str,
        source: &str,
        licence: &str,
        mutopia_id: Option<u32>,
    ) -> Result<MidiEntry, CoreError> {
        let piece = midifile::parse(bytes)?;
        let id = self.next_id();
        let file = safe_name(title, id);
        std::fs::write(self.dir.join(&file), bytes)?;
        let entry = MidiEntry {
            id,
            title: title.to_owned(),
            composer: composer.to_owned(),
            source: source.to_owned(),
            licence: licence.to_owned(),
            file,
            mutopia_id,
            notes: String::new(),
            voices: piece.voices.iter().filter(|v| v.notes > 0).count(),
            seconds: piece.seconds(),
            added_unix: now(),
        };
        self.entries.push(entry.clone());
        self.save()?;
        Ok(entry)
    }

    /// Import a .mid file or every .mid in a folder (not recursive). Mac resource forks
    /// (`._name.mid`) and files that do not parse are skipped and reported.
    pub fn import_path(
        &mut self,
        path: &Path,
        composer: &str,
        licence: &str,
    ) -> Result<ImportReport, CoreError> {
        let files: Vec<PathBuf> = if path.is_dir() {
            let mut v: Vec<PathBuf> = std::fs::read_dir(path)?
                .filter_map(Result::ok)
                .map(|e| e.path())
                .filter(|p| {
                    p.extension().is_some_and(|x| {
                        x.eq_ignore_ascii_case("mid") || x.eq_ignore_ascii_case("midi")
                    })
                })
                .collect();
            v.sort();
            v
        } else {
            vec![path.to_path_buf()]
        };
        let mut report = ImportReport::default();
        for f in files {
            let name = f
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("")
                .to_owned();
            if name.starts_with("._") {
                report
                    .skipped
                    .push(format!("{name}: macOS resource fork, not music"));
                continue;
            }
            let stem = f
                .file_stem()
                .and_then(|s| s.to_str())
                .unwrap_or("untitled")
                .to_owned();
            match std::fs::read(&f)
                .map_err(CoreError::from)
                .and_then(|b| self.add_bytes(&b, &stem, composer, "import", licence, None))
            {
                Ok(e) => report.added.push(e),
                Err(e) => report.skipped.push(format!("{name}: {e}")),
            }
        }
        Ok(report)
    }

    /// Download a Mutopia piece into the library. A zipped set becomes one entry per file.
    /// A piece already in the library is not downloaded again.
    pub fn add_mutopia(&mut self, piece: &MutopiaPiece) -> Result<Vec<MidiEntry>, CoreError> {
        let have: Vec<MidiEntry> = self
            .entries
            .iter()
            .filter(|e| e.mutopia_id == Some(piece.id))
            .cloned()
            .collect();
        if !have.is_empty() {
            return Ok(have);
        }
        let bytes = crate::net::get_bytes(&piece.midi_url)?;
        self.add_mutopia_bytes(piece, &bytes)
    }

    /// The offline half of [`add_mutopia`]: store downloaded bytes (a .mid or a zip of them).
    pub fn add_mutopia_bytes(
        &mut self,
        piece: &MutopiaPiece,
        bytes: &[u8],
    ) -> Result<Vec<MidiEntry>, CoreError> {
        let mut out = Vec::new();
        if piece.zipped {
            let mut zip = zip::ZipArchive::new(std::io::Cursor::new(bytes))
                .map_err(|e| CoreError::Unsupported(format!("zip: {e}")))?;
            let mut names: Vec<String> = zip
                .file_names()
                .map(|n| n.map(|c| c.into_owned()))
                .collect::<Result<_, _>>()
                .map_err(|e| CoreError::Unsupported(format!("zip: {e}")))?;
            names.sort();
            for name in names.iter().filter(|n| n.to_lowercase().ends_with(".mid")) {
                let mut data = Vec::new();
                zip.by_name(name)
                    .map_err(|e| CoreError::Unsupported(format!("zip: {e}")))?
                    .take(crate::net::MAX_BYTES)
                    .read_to_end(&mut data)?;
                let movement = Path::new(name)
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or(name);
                let title = format!("{} ({movement})", piece.title);
                out.push(self.add_bytes(
                    &data,
                    &title,
                    &piece.composer,
                    "mutopia",
                    &piece.licence,
                    Some(piece.id),
                )?);
            }
            if out.is_empty() {
                return Err(CoreError::Unsupported("the zip held no .mid files".into()));
            }
        } else {
            out.push(self.add_bytes(
                bytes,
                &piece.title,
                &piece.composer,
                "mutopia",
                &piece.licence,
                Some(piece.id),
            )?);
        }
        Ok(out)
    }

    pub fn update(&mut self, id: u64, u: &EntryUpdate) -> Result<MidiEntry, CoreError> {
        let e = self
            .entries
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or_else(|| CoreError::BadParams(format!("no MIDI entry {id}")))?;
        if let Some(t) = &u.title {
            e.title.clone_from(t);
        }
        if let Some(c) = &u.composer {
            e.composer.clone_from(c);
        }
        if let Some(l) = &u.licence {
            e.licence.clone_from(l);
        }
        if let Some(n) = &u.notes {
            e.notes.clone_from(n);
        }
        let out = e.clone();
        self.save()?;
        Ok(out)
    }

    /// Remove an entry and its file.
    pub fn delete(&mut self, id: u64) -> Result<MidiEntry, CoreError> {
        let pos = self
            .entries
            .iter()
            .position(|e| e.id == id)
            .ok_or_else(|| CoreError::BadParams(format!("no MIDI entry {id}")))?;
        let e = self.entries.remove(pos);
        let path = self.dir.join(&e.file);
        if path.exists() {
            std::fs::remove_file(path)?;
        }
        self.save()?;
        Ok(e)
    }

    /// Entries matching every word of `query` in title, composer, licence or notes.
    pub fn search(&self, query: &str) -> Vec<&MidiEntry> {
        let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
        self.entries
            .iter()
            .filter(|e| {
                let h = format!(
                    "{} {} {} {} {}",
                    e.title, e.composer, e.licence, e.notes, e.source
                )
                .to_lowercase();
                words.iter().all(|w| h.contains(w.as_str()))
            })
            .collect()
    }
}

#[derive(Debug, Default, Serialize)]
pub struct ImportReport {
    pub added: Vec<MidiEntry>,
    pub skipped: Vec<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_dir(tag: &str) -> PathBuf {
        let d =
            std::env::temp_dir().join(format!("organcraft-midilib-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    fn piece(zipped: bool) -> MutopiaPiece {
        MutopiaPiece {
            id: 42,
            title: "Trio".into(),
            composer: "Test".into(),
            opus: String::new(),
            style: "Baroque".into(),
            licence: "Public Domain".into(),
            midi_url: "https://example.org/t.mid".into(),
            zipped,
            pdf_url: String::new(),
        }
    }

    #[test]
    fn create_read_update_delete_and_the_index_survives_reopening() {
        let dir = temp_dir("crud");
        let mut lib = Library::open(&dir).unwrap();
        let bytes = midifile::tests::organ_trio();
        let e = lib
            .add_bytes(&bytes, "Trio: one", "Anon", "import", UNKNOWN_LICENCE, None)
            .unwrap();
        assert_eq!(e.voices, 3);
        assert!(lib.path_of(&e).exists());
        assert!(lib.add_bytes(b"junk", "x", "", "import", "", None).is_err());
        lib.update(
            e.id,
            &EntryUpdate {
                title: Some("Trio in C".into()),
                ..EntryUpdate::default()
            },
        )
        .unwrap();
        let again = Library::open(&dir).unwrap();
        assert_eq!(again.entries().len(), 1);
        assert_eq!(again.entries()[0].title, "Trio in C");
        assert_eq!(again.search("trio anon").len(), 1);
        assert_eq!(again.read(e.id).unwrap(), bytes);
        let mut again = again;
        let gone = again.delete(e.id).unwrap();
        assert!(!dir.join(gone.file).exists());
        assert!(again.entries().is_empty());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn folder_import_skips_resource_forks_and_junk_and_zips_split_into_movements() {
        let dir = temp_dir("import");
        let src = dir.join("src");
        std::fs::create_dir_all(&src).unwrap();
        std::fs::write(src.join("fugue1.mid"), midifile::tests::organ_trio()).unwrap();
        std::fs::write(src.join("._fugue1.mid"), [0u8; 82]).unwrap();
        std::fs::write(src.join("broken.mid"), b"MThd").unwrap();
        let mut lib = Library::open(&dir.join("lib")).unwrap();
        let r = lib
            .import_path(&src, "J. S. Bach", UNKNOWN_LICENCE)
            .unwrap();
        assert_eq!(r.added.len(), 1);
        assert_eq!(r.added[0].title, "fugue1");
        assert_eq!(r.skipped.len(), 2);

        let mut zbuf = std::io::Cursor::new(Vec::new());
        {
            let mut z = zip::ZipWriter::new(&mut zbuf);
            let opt = zip::write::SimpleFileOptions::default();
            for name in ["T/T-1.mid", "T/T-2.mid", "T/readme.txt"] {
                z.start_file(name, opt).unwrap();
                if name.ends_with(".mid") {
                    z.write_all(&midifile::tests::organ_trio()).unwrap();
                } else {
                    z.write_all(b"hi").unwrap();
                }
            }
            z.finish().unwrap();
        }
        let added = lib.add_mutopia_bytes(&piece(true), zbuf.get_ref()).unwrap();
        assert_eq!(added.len(), 2);
        assert_eq!(added[0].title, "Trio (T-1)");
        assert!(added
            .iter()
            .all(|e| e.mutopia_id == Some(42) && e.licence == "Public Domain"));
        // Already present: no second download, same entries back.
        assert_eq!(lib.add_mutopia(&piece(true)).unwrap(), added);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
