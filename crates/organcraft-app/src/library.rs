//! The organ library: every organ found in the usual folders, including each organ inside
//! a GrandOrgue package.

use std::path::{Path, PathBuf};

pub(crate) struct LibraryEntry {
    pub path: PathBuf,
    pub name: String,
    pub stops: usize,
}

pub(crate) fn library_dirs() -> Vec<PathBuf> {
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

pub(crate) fn scan(dir: &Path, depth: u8, out: &mut Vec<LibraryEntry>) {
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
            for organ in organcraft_core::source::package_organs(&p).unwrap_or_default() {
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
pub(crate) fn scan_all(extra: &[PathBuf]) -> Vec<LibraryEntry> {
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
