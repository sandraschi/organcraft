//! The organ library: every organ found in the usual folders, including each organ inside a
//! GrandOrgue package. Shared by the window's Library page and the `organs.installed` command,
//! so the command line and MCP see the same list as the window.

use std::path::{Path, PathBuf};

/// One playable organ on disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LibraryEntry {
    /// What `organ.load` takes: a `.organ` file, or `package.orgue::Member.organ`.
    pub path: PathBuf,
    pub name: String,
    pub stops: usize,
}

/// The usual folders under the user's home that exist on this machine.
pub fn library_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    [
        "GrandOrgue/organs",
        "GrandOrgue/packages",
        "OneDrive/Dokumente/GrandOrgue/Organs",
        "OneDrive/Documents/GrandOrgue/Organs",
        "Documents/GrandOrgue/Organs",
        "OrganCraft/organs",
    ]
    .iter()
    .map(|d| d.split('/').fold(home.clone(), |p, part| p.join(part)))
    .filter(|d| d.is_dir())
    .collect()
}

/// Add every organ under `dir` (down to `depth` folders) to `out`.
pub fn scan(dir: &Path, depth: u8, out: &mut Vec<LibraryEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            scan(&p, depth - 1, out);
        } else if p
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("orgue"))
        {
            // A package can hold several organs; list each one.
            for organ in crate::source::package_organs(&p).unwrap_or_default() {
                out.push(LibraryEntry {
                    name: if organ.church_name.is_empty() {
                        organ.filename
                    } else {
                        organ.church_name
                    },
                    path: organ.path,
                    stops: organ.stops,
                });
            }
        } else if p
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("organ"))
        {
            if let Ok(def) = organcraft_odf::odf::parse_odf_file(&p) {
                let name = if def.church_name.is_empty() {
                    p.file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default()
                } else {
                    def.church_name.clone()
                };
                out.push(LibraryEntry {
                    path: p,
                    name,
                    stops: def.stop_count(),
                });
            }
        }
    }
}

/// Scan the usual folders plus `extra`, sorted by name, without duplicates.
pub fn scan_all(extra: &[PathBuf]) -> Vec<LibraryEntry> {
    let mut out = Vec::new();
    let mut dirs = library_dirs();
    dirs.extend(extra.iter().filter(|d| d.is_dir()).cloned());
    dirs.dedup();
    for d in &dirs {
        scan(d, 3, &mut out);
    }
    out.sort_by_key(|e| e.name.to_lowercase());
    out.dedup_by(|a, b| a.path == b.path);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_empty_folder_lists_nothing_and_a_missing_one_is_skipped() {
        let dir = std::env::temp_dir().join("organcraft-library-empty");
        let _ = std::fs::create_dir_all(&dir);
        let mut out = Vec::new();
        scan(&dir, 3, &mut out);
        assert!(out.is_empty());
        scan(&dir.join("not-there"), 3, &mut out);
        assert!(out.is_empty());
    }
}
