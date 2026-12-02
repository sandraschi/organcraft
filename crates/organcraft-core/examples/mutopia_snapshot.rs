//! Rebuild assets/mutopia_organ.json from saved Mutopia listing pages.
//!
//! `cargo run -p organcraft-core --example mutopia_snapshot -- <dir with page_*.html> <out.json>`
//!
//! Pages saved by PowerShell come back with UTF-8 read as Latin-1 (an en dash turns into three
//! odd characters); that is repaired before parsing.
use organcraft_core::catalogue::{parse_mutopia_listing, MutopiaPiece};
use std::path::PathBuf;

fn repair(s: &str) -> String {
    if s.chars().all(|c| (c as u32) < 256) {
        let bytes: Vec<u8> = s.chars().map(|c| c as u32 as u8).collect();
        if let Ok(fixed) = String::from_utf8(bytes) {
            return fixed;
        }
    }
    s.to_owned()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().ok_or("usage: <dir> <out.json>")?);
    let out = PathBuf::from(args.next().ok_or("usage: <dir> <out.json>")?);
    let mut pages: Vec<PathBuf> = std::fs::read_dir(&dir)?
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "html"))
        .collect();
    pages.sort_by_key(|p| {
        p.file_stem()
            .and_then(|s| s.to_str())
            .and_then(|s| s.trim_start_matches("page_").parse::<u32>().ok())
            .unwrap_or(0)
    });
    let mut all: Vec<MutopiaPiece> = Vec::new();
    for p in &pages {
        let text = repair(&std::fs::read_to_string(p)?);
        for piece in parse_mutopia_listing(&text) {
            if !all.iter().any(|q| q.id == piece.id) {
                all.push(piece);
            }
        }
    }
    let mut json = serde_json::to_string_pretty(&all)?;
    json.push('\n');
    std::fs::write(&out, json)?;
    println!(
        "{} pages, {} pieces -> {}",
        pages.len(),
        all.len(),
        out.display()
    );
    Ok(())
}
