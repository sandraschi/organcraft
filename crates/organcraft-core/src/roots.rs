//! The folders an agent may use (`--automation-read-root`, `--automation-write-root`).
//!
//! [`Roots::guard`] looks at a command before it runs: every parameter that names a file is
//! resolved (`..`, links, relative paths) and must lie inside a folder the person gave. It
//! returns the parameters with the resolved paths, so the command opens what was checked.
//!
//! Not covered, and said so in `docs/CLI_AND_MCP.md`: hard links among the samples of an organ, a
//! folder swapped between the check and the opening, and OrganCraft's own data folder (library,
//! combinations, settings).

use crate::source;
use crate::CoreError;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::path::{Component, Path, PathBuf};

/// What a command does with a file it is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    Read,
    Write,
    /// Read an organ file or package, and the samples it names.
    Organ,
}

/// Every command parameter that names a file or folder. A test compares it with the catalog.
pub const FILE_PARAMS: &[(&str, &str, Access)] = &[
    ("sample.inspect", "path", Access::Read),
    ("odf.summary", "path", Access::Organ),
    ("organ.check", "path", Access::Organ),
    ("organ.load", "path", Access::Organ),
    ("organ.info", "path", Access::Organ),
    ("organ.ir_load", "path", Access::Read),
    ("package.organs", "path", Access::Organ),
    ("organs.installed", "folder", Access::Read),
    ("midi.import", "path", Access::Read),
    ("sheet.export", "path", Access::Read),
    ("sheet.export", "out", Access::Write),
    ("play.render", "path", Access::Read),
    ("play.render", "organ", Access::Organ),
    ("play.render", "out", Access::Write),
    ("capture.record_start", "path", Access::Write),
    ("capture.analyze_pipe", "path", Access::Read),
    ("capture.slice_take", "path", Access::Read),
    ("capture.slice_take", "out_dir", Access::Write),
    ("capture.build_odf", "out_path", Access::Write),
    ("capture.package", "organ_dir", Access::Read),
    ("capture.package", "out_path", Access::Write),
    ("sampleset.create", "ledger", Access::Write),
    ("sampleset.show", "ledger", Access::Read),
    ("sampleset.todo", "ledger", Access::Read),
    ("sampleset.add", "ledger", Access::Write),
    ("sampleset.remove", "ledger", Access::Write),
    ("sampleset.take", "ledger", Access::Write),
    ("sampleset.take", "file", Access::Read),
    ("sampleset.judge", "ledger", Access::Write),
    ("sampleset.move", "ledger", Access::Write),
    ("ui.screenshot", "path", Access::Write),
];

/// The folders one agent may use.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Roots {
    read: Vec<PathBuf>,
    write: Vec<PathBuf>,
}

fn folder(flag: &str, dir: &Path) -> Result<PathBuf, CoreError> {
    let wrong = |why: String| CoreError::BadParams(format!("{flag} {}: {why}", dir.display()));
    let real = dir.canonicalize().map_err(|e| wrong(e.to_string()))?;
    if real.is_dir() {
        Ok(real)
    } else {
        Err(wrong("this is not a folder".into()))
    }
}

impl Roots {
    /// Both kinds are needed, and every folder must be there.
    pub fn new(read: &[PathBuf], write: &[PathBuf]) -> Result<Self, CoreError> {
        let all = |flag: &str, dirs: &[PathBuf]| -> Result<Vec<PathBuf>, CoreError> {
            if dirs.is_empty() {
                return Err(CoreError::BadParams(format!(
                    "an agent needs to be told which folders it may use: {flag} DIR is missing (both --automation-read-root and --automation-write-root are required)"
                )));
            }
            dirs.iter().map(|d| folder(flag, d)).collect()
        };
        Ok(Self {
            read: all("--automation-read-root", read)?,
            write: all("--automation-write-root", write)?,
        })
    }

    /// The form a control connection carries.
    pub fn to_json(&self) -> Value {
        json!({ "read": self.read, "write": self.write })
    }

    /// The counterpart of [`Roots::to_json`]; checks the folders again.
    pub fn from_json(v: &Value) -> Result<Self, CoreError> {
        let list = |k: &str| -> Vec<PathBuf> {
            v[k].as_array().map_or_else(Vec::new, |a| {
                a.iter()
                    .filter_map(Value::as_str)
                    .map(PathBuf::from)
                    .collect()
            })
        };
        Self::new(&list("read"), &list("write"))
    }

    /// Check a command's files. Returns its parameters with every path resolved, or why it is
    /// refused.
    pub fn guard(&self, id: &str, params: &Value) -> Result<Value, String> {
        let mut checked = params.clone();
        for (_, key, access) in FILE_PARAMS.iter().filter(|(c, _, _)| *c == id) {
            let Some(given) = params.get(*key).and_then(Value::as_str) else {
                continue; // Missing or not text: the command itself says so.
            };
            // Markers are stamped into the file that was analysed.
            let writes = id == "capture.analyze_pipe" && params["write_markers"] == true;
            let access = if writes { Access::Write } else { *access };
            checked[*key] = json!(self.allowed(given, access)?);
        }
        match id {
            "capture.package" => {
                // A name inside organ_dir, not a way out of it.
                let name = params["organ_file"].as_str().unwrap_or_default();
                if leaves(name) {
                    return Err(format!("'{name}' is outside the organ's folder"));
                }
            }
            // It says which takes are missing, so it looks at every file the ledger names.
            "sampleset.show" => {
                self.takes_inside(Path::new(checked["ledger"].as_str().unwrap_or_default()))?
            }
            "organs.install_starter" => {
                let dir = crate::starter::packages_dir().map_err(|e| e.to_string())?;
                self.allowed(&dir.display().to_string(), Access::Write)?;
            }
            "llm.select" if params["base_url"].as_str().is_some_and(|u| !u.is_empty()) => {
                return Err(
                    "an agent cannot change the address the API key is sent to; do it in the window (LLM & AI)"
                        .into(),
                );
            }
            _ => {}
        }
        Ok(checked)
    }

    fn takes_inside(&self, ledger: &Path) -> Result<(), String> {
        let Ok(set) = organcraft_capture::ledger::Ledger::load(ledger) else {
            return Ok(()); // The command itself says what is wrong with it.
        };
        let base = ledger.parent().unwrap_or(ledger);
        for take in set.blocks.iter().flat_map(|b| &b.takes) {
            let file = base.join(&take.file);
            self.allowed(&file.display().to_string(), Access::Read)?;
        }
        Ok(())
    }

    fn allowed(&self, given: &str, access: Access) -> Result<String, String> {
        let (package, member) = source::split_spec(Path::new(given));
        let package = package.display().to_string();
        let (path, member) = match member {
            Some(m) if access == Access::Organ => (package.as_str(), Some(m)),
            _ => (given, None),
        };
        let what = if access == Access::Write {
            "write"
        } else {
            "read"
        };
        let refuse = |why: &str| {
            let list = |v: &[PathBuf]| v.iter().map(|p| shown(p)).collect::<Vec<_>>().join(", ");
            format!(
                "not allowed to {what} {path}: {why} (read folders: {}; write folders: {})",
                list(&self.read),
                list(&self.write)
            )
        };
        if let Some(why) = never_a_file(path) {
            return Err(refuse(why));
        }
        // A relative path belongs to the first write folder. `join` keeps an absolute one.
        let full = self.write.first().map_or_else(
            || PathBuf::from(path),
            |w| PathBuf::from(shown(w)).join(path),
        );
        let real = resolve(&full).ok_or_else(|| refuse("the path cannot be resolved"))?;
        let within = |dirs: &[PathBuf]| dirs.iter().any(|d| real.starts_with(d));
        if !(within(&self.write) || access != Access::Write && within(&self.read)) {
            return Err(refuse("it is outside the folders this agent was given"));
        }
        if real.is_file() && names(&real) != Some(1) {
            return Err(refuse(
                "it is a hard link: the same file has a second name, which may be outside; use a copy",
            ));
        }
        let real = shown(&real);
        // A package (a zip) holds its own samples; every other organ file names them.
        if access == Access::Organ && !source::is_package(Path::new(&real)) {
            if let Some(line) = way_out(Path::new(&real)) {
                return Err(refuse(&format!(
                    "the organ names a file outside its folder: {line}"
                )));
            }
        }
        Ok(match member {
            Some(m) => format!("{real}::{m}"),
            None => real,
        })
    }
}

/// How many names (hard links) a file has. `None` when the system does not say.
#[cfg(windows)]
fn names(file: &Path) -> Option<u64> {
    let handle = winapi_util::Handle::from_path(file).ok()?;
    let info = winapi_util::file::information(&handle).ok()?;
    Some(info.number_of_links())
}

/// How many names (hard links) a file has. `None` when the system does not say.
#[cfg(unix)]
fn names(file: &Path) -> Option<u64> {
    use std::os::unix::fs::MetadataExt;
    Some(file.metadata().ok()?.nlink())
}

/// A resolved path as people and programs write it, without Windows' `\\?\` in front.
fn shown(path: &Path) -> String {
    let text = path.display().to_string();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC") => rest.to_owned(),
        _ => text,
    }
}

/// Paths that must not even be looked at: network shares, devices, hidden streams.
fn never_a_file(path: &str) -> Option<&'static str> {
    let slashed = path.replace('\\', "/");
    if slashed.starts_with("//") || slashed.starts_with("/??/") {
        return Some("it is a network or device path");
    }
    let after_drive = match slashed.as_bytes() {
        [letter, b':', ..] if letter.is_ascii_alphabetic() => &slashed[2..],
        _ => slashed.as_str(),
    };
    if cfg!(windows) && after_drive.contains(':') {
        return Some("it names a hidden stream");
    }
    const DEVICES: [&str; 7] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$", "CLOCK$"];
    for part in after_drive.split('/') {
        let stem = part.split(['.', ':']).next().unwrap_or_default();
        let stem = stem.trim_end().to_uppercase();
        let port = stem
            .strip_prefix("COM")
            .or_else(|| stem.strip_prefix("LPT"))
            .is_some_and(|n| {
                n.chars().count() == 1 && n.chars().all(|c| "123456789¹²³".contains(c))
            });
        if port || DEVICES.contains(&stem.as_str()) {
            return Some("it is a device name");
        }
    }
    None
}

/// The real place of a path. What is not there yet is judged by its nearest folder that is.
fn resolve(path: &Path) -> Option<PathBuf> {
    let mut rest = Vec::new();
    let mut here = path;
    loop {
        match here.canonicalize() {
            Ok(real) => {
                return Some(rest.iter().rev().fold(real, |p, part| p.join(part)));
            }
            // A link to nowhere: writing to it would create its target.
            Err(_) if here.symlink_metadata().is_ok() => return None,
            Err(_) => {
                match here.components().next_back()? {
                    Component::Normal(name) => rest.push(name.to_owned()),
                    _ => return None, // `..` below something that is not there
                }
                here = here.parent()?;
            }
        }
    }
}

/// True for a file name in an organ definition that is not below the definition's folder.
fn leaves(name: &str) -> bool {
    let joined = source::relative(name);
    joined.starts_with('/')
        || joined.as_bytes().get(1) == Some(&b':')
        // `..`, also in the spellings Windows reduces to it (`.. `).
        || joined
            .split('/')
            .any(|part| part.trim().len() > 1 && part.chars().all(|c| c == '.' || c == ' '))
}

/// Keys of an organ definition that hold text for people and never name a file.
const FREE_TEXT: [&str; 6] = [
    "ChurchName",
    "ChurchAddress",
    "OrganBuilder",
    "OrganBuildDate",
    "OrganComments",
    "RecordingDetails",
];

/// The first line of an organ definition that leads out of its folder, by its name or by a link
/// on the way.
fn way_out(organ: &Path) -> Option<String> {
    let text = organcraft_odf::odf::decode(&std::fs::read(organ).ok()?);
    let base = organ.parent()?;
    let home = base.canonicalize().ok()?;
    let inside = |p: &Path| resolve(p).is_some_and(|real| real.starts_with(&home));
    // Thousands of pipes share a few folders.
    let mut folders: HashMap<PathBuf, bool> = HashMap::new();
    let mut out = |name: &str| {
        if leaves(name) {
            return true;
        }
        let joined = source::relative(name);
        if joined.split('/').all(|part| part.is_empty() || part == ".") {
            return false; // No file at all, like an empty comment.
        }
        let file = base.join(joined);
        let Some(folder) = file.parent() else {
            return true;
        };
        let known = folders.get(folder).copied();
        let folder_inside = known.unwrap_or_else(|| {
            let ok = inside(folder);
            folders.insert(folder.to_owned(), ok);
            ok
        });
        let linked = file.symlink_metadata().is_ok_and(|m| m.is_symlink());
        !folder_inside || linked && !inside(&file)
    };
    text.lines()
        .find(|l| {
            l.split_once('=').is_some_and(|(k, v)| {
                !FREE_TEXT.iter().any(|f| f.eq_ignore_ascii_case(k.trim())) && out(v.trim())
            })
        })
        .map(|l| l.trim().chars().take(120).collect())
}
