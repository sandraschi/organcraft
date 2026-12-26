//! Starter organs: a short, fixed list of free sample sets that come as one `.orgue` package
//! each, so installing one is a single download into the packages folder (nothing to unpack).
//! Only these addresses are ever fetched; a caller cannot pass its own.
//!
//! Licences checked on the maker's pages (2026-12-13): Lars Palo publishes these sets under
//! Creative Commons Attribution-ShareAlike 2.5. OrganCraft downloads them from the maker's own
//! server and does not redistribute them.

use crate::CoreError;
use serde::Serialize;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

#[derive(Debug, Clone, Copy, Serialize)]
pub struct Starter {
    pub id: &'static str,
    pub name: &'static str,
    pub maker: &'static str,
    pub licence: &'static str,
    /// The maker's page about the set (credit, details, the licence).
    pub page: &'static str,
    pub url: &'static str,
    pub file_name: &'static str,
    /// Approximate download size as the maker states it.
    pub megabytes: u32,
    pub about: &'static str,
}

pub const STARTERS: [Starter; 2] = [
    Starter {
        id: "burea-choir",
        name: "Bure\u{e5} Church, choir organ",
        maker: "Lars Palo",
        licence: "CC BY-SA 2.5",
        page: "https://familjenpalo.se/vpo/download/",
        url: "https://familjenpalo.se/sites/default/files/sampleset/packages/BureaChoir20160108.orgue",
        file_name: "BureaChoir20160108.orgue",
        megabytes: 643,
        about: "A small Swedish church organ: quick to download and load, a good first organ.",
    },
    Starter {
        id: "pitea-mhs",
        name: "Pite\u{e5} School of Music",
        maker: "Lars Palo",
        licence: "CC BY-SA 2.5",
        page: "http://familjenpalo.se/vpo/pitea-mhs/",
        url: "https://familjenpalo.se/sites/default/files/sampleset/packages/PiteaMHS20250727.orgue",
        file_name: "PiteaMHS20250727.orgue",
        megabytes: 1024,
        about: "Three manuals and pedal, with a 61-stop Extended version: a full concert organ.",
    },
];

pub fn find(id: &str) -> Option<&'static Starter> {
    STARTERS.iter().find(|s| s.id == id)
}

/// The user's home folder (Windows `USERPROFILE`, elsewhere `HOME`).
pub fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
}

/// Where packages go: `<home>/GrandOrgue/packages`, the folder the Library scans and GrandOrgue
/// uses too.
pub fn packages_dir() -> Result<PathBuf, CoreError> {
    home()
        .map(|h| h.join("GrandOrgue").join("packages"))
        .ok_or_else(|| CoreError::Control("no home folder to install organs into".into()))
}

/// The installed file of a starter set, if it is there.
pub fn installed(s: &Starter) -> Option<PathBuf> {
    let p = packages_dir().ok()?.join(s.file_name);
    p.is_file().then_some(p)
}

/// Largest download accepted (the biggest starter is about 1 GB).
const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;

/// Download starter `id` into the packages folder. `done` counts bytes so far, `total` is set
/// from the server's length when it gives one; setting `cancel` stops the download and removes
/// the partial file. The file appears under its final name only when complete.
pub fn install(
    id: &str,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<PathBuf, CoreError> {
    let s = find(id).ok_or_else(|| CoreError::BadParams(format!("no starter organ '{id}'")))?;
    let dir = packages_dir()?;
    install_from(s.url, &dir, s.file_name, done, total, cancel)
}

fn install_from(
    url: &str,
    dir: &Path,
    file_name: &str,
    done: &AtomicU64,
    total: &AtomicU64,
    cancel: &AtomicBool,
) -> Result<PathBuf, CoreError> {
    let fail =
        |e: &dyn std::fmt::Display| CoreError::Control(format!("download of {url} failed: {e}"));
    fs::create_dir_all(dir).map_err(|e| fail(&e))?;
    let target = dir.join(file_name);
    if target.is_file() {
        return Ok(target);
    }
    let part = dir.join(format!("{file_name}.part"));
    // No overall timeout: a gigabyte takes minutes. A stalled connection still ends.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .timeout_connect(Some(Duration::from_secs(30)))
        .timeout_recv_response(Some(Duration::from_secs(60)))
        .http_status_as_error(true)
        .build()
        .into();
    let mut resp = agent
        .get(url)
        .header("User-Agent", crate::net::USER_AGENT)
        .call()
        .map_err(|e| fail(&e))?;
    if let Some(len) = resp
        .headers()
        .get("content-length")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.parse::<u64>().ok())
    {
        if len > MAX_BYTES {
            return Err(fail(&format!(
                "{len} bytes is more than this download allows"
            )));
        }
        total.store(len, Ordering::Relaxed);
    }
    let mut reader = resp.body_mut().with_config().limit(MAX_BYTES).reader();
    let result = (|| -> Result<(), CoreError> {
        let mut out = fs::File::create(&part).map_err(|e| fail(&e))?;
        let mut buf = vec![0u8; 256 * 1024];
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(CoreError::Control("download cancelled".into()));
            }
            let n = reader.read(&mut buf).map_err(|e| fail(&e))?;
            if n == 0 {
                break;
            }
            out.write_all(&buf[..n]).map_err(|e| fail(&e))?;
            done.fetch_add(n as u64, Ordering::Relaxed);
        }
        out.flush().map_err(|e| fail(&e))?;
        Ok(())
    })();
    if let Err(e) = result {
        let _ = fs::remove_file(&part);
        return Err(e);
    }
    let want = total.load(Ordering::Relaxed);
    if want > 0 && done.load(Ordering::Relaxed) != want {
        let _ = fs::remove_file(&part);
        return Err(fail(&"the download ended early"));
    }
    fs::rename(&part, &target).map_err(|e| fail(&e))?;
    Ok(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_listed_sets_install() {
        let z = AtomicU64::new(0);
        let t = AtomicU64::new(0);
        let c = AtomicBool::new(false);
        assert!(matches!(
            install("https://example.com/x.orgue", &z, &t, &c),
            Err(CoreError::BadParams(_))
        ));
    }

    #[test]
    fn starters_are_packages_from_the_makers_server() {
        for s in STARTERS {
            assert!(s.url.starts_with("https://familjenpalo.se/"), "{}", s.url);
            assert!(s.file_name.ends_with(".orgue") && s.url.ends_with(s.file_name));
        }
    }

    #[test]
    fn a_cancelled_download_leaves_nothing() {
        let dir = std::env::temp_dir().join(format!("organcraft-starter-{}", std::process::id()));
        let z = AtomicU64::new(0);
        let t = AtomicU64::new(0);
        let c = AtomicBool::new(true);
        // The address is never reached: cancel is checked before the first read, and a refused
        // connection is an error too. Either way no file may remain.
        let _ = install_from("http://127.0.0.1:9/x.orgue", &dir, "x.orgue", &z, &t, &c);
        assert!(!dir.join("x.orgue").exists() && !dir.join("x.orgue.part").exists());
        let _ = fs::remove_dir_all(&dir);
    }
}
