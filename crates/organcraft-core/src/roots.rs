//! The folders an agent may use (`--automation-read-root`, `--automation-write-root`).
//!
//! [`Roots::guard`] looks at a command before it runs: every parameter that names a file is
//! resolved (`..`, links, relative paths) and must lie inside a folder the person gave. It
//! returns the parameters with the resolved paths, so the command opens what was checked.
//!
//! Not covered, and said so in `docs/CLI_AND_MCP.md`: hard links, a folder swapped between the
//! check and the opening, and OrganCraft's own data folder (library, combinations, settings).

use crate::CoreError;
use serde_json::{json, Value};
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
            checked[*key] = json!(self.allowed(given, *access)?);
        }
        match id {
            "capture.package" => {
                // A name inside organ_dir, not a way out of it.
                let name = params["organ_file"].as_str().unwrap_or_default();
                if leaves(name) {
                    return Err(format!("'{name}' is outside the organ's folder"));
                }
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

    fn allowed(&self, given: &str, access: Access) -> Result<String, String> {
        let (path, member) = match given.split_once("::") {
            Some((package, member)) if access == Access::Organ => (package, Some(member)),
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
        let real = shown(&real);
        if access == Access::Organ && member.is_none() {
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
    let slashed = name.replace('\\', "/");
    slashed.starts_with('/')
        || slashed.as_bytes().get(1) == Some(&b':')
        || slashed.split('/').any(|part| part.trim() == "..")
}

/// The first line of an organ definition that leads out of its folder.
fn way_out(organ: &Path) -> Option<String> {
    // A package (a zip) holds its own samples; it is not text and has no such line.
    if organ
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("orgue"))
    {
        return None;
    }
    let text = organcraft_odf::odf::decode(&std::fs::read(organ).ok()?);
    text.lines()
        .find(|l| l.split_once('=').is_some_and(|(_, v)| leaves(v.trim())))
        .map(|l| l.trim().chars().take(120).collect())
}
