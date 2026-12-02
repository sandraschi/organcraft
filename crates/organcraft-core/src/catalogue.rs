//! Catalogues: free organ music from the Mutopia Project, sample sets to download from their
//! makers, and the demo programme.
//!
//! The Mutopia catalogue ships as a snapshot (every organ piece, all Public Domain or Creative
//! Commons) and can be refreshed from mutopiaproject.org. The organ list only points at makers'
//! own pages: OrganCraft never fetches paid or login-gated sets and never decrypts anything.

use crate::CoreError;
use serde::{Deserialize, Serialize};

/// One organ piece on Mutopia.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MutopiaPiece {
    pub id: u32,
    pub title: String,
    pub composer: String,
    pub opus: String,
    pub style: String,
    pub licence: String,
    /// A .mid file, or a zip of .mid files when `zipped`.
    pub midi_url: String,
    pub zipped: bool,
    pub pdf_url: String,
}

impl MutopiaPiece {
    pub fn info_url(&self) -> String {
        format!(
            "https://www.mutopiaproject.org/cgibin/piece-info.cgi?id={}",
            self.id
        )
    }

    fn haystack(&self) -> String {
        format!(
            "{} {} {} {}",
            self.title, self.composer, self.opus, self.style
        )
        .to_lowercase()
    }
}

const MUTOPIA_SNAPSHOT: &str = include_str!("../assets/mutopia_organ.json");
const ORGANS: &str = include_str!("../assets/organs.json");
const DEMOS: &str = include_str!("../assets/demos.json");

pub const MUTOPIA_HOST: &str = "https://www.mutopiaproject.org/";

/// The bundled Mutopia organ catalogue.
pub fn mutopia_snapshot() -> Result<Vec<MutopiaPiece>, CoreError> {
    Ok(serde_json::from_str(MUTOPIA_SNAPSHOT)?)
}

/// Every word of `query` must appear in title, composer, opus or style (case-insensitive).
pub fn search<'a>(pieces: &'a [MutopiaPiece], query: &str) -> Vec<&'a MutopiaPiece> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    pieces
        .iter()
        .filter(|p| {
            let h = p.haystack();
            words.iter().all(|w| h.contains(w.as_str()))
        })
        .collect()
}

fn decode_entities(s: &str) -> String {
    s.replace("&nbsp;", " ")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&apos;", "'")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
}

fn strip_tags(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    for ch in s.chars() {
        match ch {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag => out.push(c),
            _ => {}
        }
    }
    decode_entities(out.split_whitespace().collect::<Vec<_>>().join(" ").trim())
}

fn hrefs(s: &str) -> Vec<String> {
    s.split("href=\"")
        .skip(1)
        .filter_map(|rest| rest.split('"').next())
        .map(decode_entities)
        .collect()
}

fn cells(block: &str) -> Vec<&str> {
    block
        .split("<td")
        .skip(1)
        .map(|c| {
            let body = c.split_once('>').map_or("", |(_, b)| b);
            body.split("</td>").next().unwrap_or(body)
        })
        .collect()
}

/// Parse one page of Mutopia's search results (`make-table.cgi`). Pieces without a MIDI file are
/// left out, since there is nothing to play.
pub fn parse_mutopia_listing(html: &str) -> Vec<MutopiaPiece> {
    html.split("result-table\">")
        .skip(1)
        .filter_map(|block| {
            let block = block.split("</table>").next().unwrap_or(block);
            let c = cells(block);
            if c.len() < 10 {
                return None;
            }
            let links = hrefs(block);
            let id = links
                .iter()
                .find_map(|h| h.split("piece-info.cgi?id=").nth(1))
                .and_then(|n| n.trim().parse::<u32>().ok())?;
            let midi = links
                .iter()
                .find(|h| h.ends_with(".mid") || h.ends_with("-mids.zip"))?
                .clone();
            let composer_raw = strip_tags(c[1]);
            let composer = composer_raw
                .trim_start_matches("by ")
                .split(" (")
                .next()
                .unwrap_or("")
                .trim()
                .to_owned();
            Some(MutopiaPiece {
                id,
                title: strip_tags(c[0]),
                composer,
                opus: strip_tags(c[2]),
                style: strip_tags(c[6]),
                licence: strip_tags(c[9]),
                zipped: midi.ends_with(".zip"),
                midi_url: midi,
                pdf_url: links
                    .iter()
                    .find(|h| h.ends_with("-a4.pdf"))
                    .cloned()
                    .unwrap_or_default(),
            })
        })
        .collect()
}

/// The listing page that starts at `start` (10 pieces per page).
pub fn mutopia_page_url(start: usize) -> String {
    format!("{MUTOPIA_HOST}cgibin/make-table.cgi?startat={start}&Instrument=Organ")
}

/// Fetch the whole organ catalogue from Mutopia, page by page (about 19 pages).
pub fn refresh_mutopia(max_pages: usize) -> Result<Vec<MutopiaPiece>, CoreError> {
    let mut all: Vec<MutopiaPiece> = Vec::new();
    for page in 0..max_pages {
        let html = crate::net::get_text(&mutopia_page_url(page * 10))?;
        let found = parse_mutopia_listing(&html);
        if found.is_empty() {
            break;
        }
        for p in found {
            if !all.iter().any(|q| q.id == p.id) {
                all.push(p);
            }
        }
    }
    if all.is_empty() {
        return Err(CoreError::Unsupported(
            "Mutopia returned no organ pieces; the site layout may have changed".into(),
        ));
    }
    Ok(all)
}

/// A sample set and where its maker offers it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrganSet {
    pub id: String,
    pub maker: String,
    pub name: String,
    pub url: String,
    /// free, demo or commercial_odf
    pub kind: String,
    /// grandorgue, hauptwerk or odf_only
    pub format: String,
    /// church, theatre, carillon or other
    pub kind_of_organ: String,
    pub manuals: u32,
    pub pedal: bool,
    pub stops: u32,
    pub notes: String,
    /// Loaded and played in OrganCraft by us.
    pub tested: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct OrganCatalogue {
    pub source: String,
    pub policy: String,
    pub sets: Vec<OrganSet>,
}

pub fn organ_catalogue() -> Result<OrganCatalogue, CoreError> {
    Ok(serde_json::from_str(ORGANS)?)
}

/// Sets matching every word of `query`, optionally only one `kind`.
pub fn search_organs<'a>(
    cat: &'a OrganCatalogue,
    query: &str,
    kind: Option<&str>,
) -> Vec<&'a OrganSet> {
    let words: Vec<String> = query.split_whitespace().map(str::to_lowercase).collect();
    cat.sets
        .iter()
        .filter(|s| kind.is_none_or(|k| s.kind == k))
        .filter(|s| {
            let h = format!(
                "{} {} {} {} {}",
                s.maker, s.name, s.notes, s.kind_of_organ, s.format
            )
            .to_lowercase();
            words.iter().all(|w| h.contains(w.as_str()))
        })
        .collect()
}

/// One piece of the demo programme.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Demo {
    pub id: String,
    pub title: String,
    pub composer: String,
    /// The Mutopia piece the MIDI comes from.
    pub mutopia_id: u32,
    /// For zipped pieces: which file in the zip (substring of its name). Empty means the first.
    #[serde(default)]
    pub movement: String,
    /// Registration preset id (see arrange::Preset).
    pub preset: String,
    pub tempo: f32,
    /// Why it is in the programme and what to listen for.
    pub blurb: String,
    /// baroque, french, romantic, festive, theatre
    pub group: String,
}

pub fn demos() -> Result<Vec<Demo>, CoreError> {
    Ok(serde_json::from_str(DEMOS)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Written by hand in the shape of a Mutopia result table (not copied from the site).
    const FIXTURE: &str = r#"<html><body><table>
<tr><td><table class="table-bordered result-table">
<tr><td>Toccata &amp; Fugue in D minor</td><td>by J. S. Bach (1685-1750)</td><td>BWV 565</td><td>&nbsp;</td></tr>
<tr><td>for Organ</td><td>1708</td><td>Baroque</td><td></td></tr>
<tr><td>Edition X</td><td><a href="../legal.html#publicdomain">Public Domain</a></td>
<td><a href="piece-info.cgi?id=1780">More Information</a></td><td>2010/01/01</td></tr>
<tr><td>Download: <a href="https://example.org/ftp/T/T.ly">.ly file</a></td>
<td><a href="https://example.org/ftp/T/T.mid">.mid file</a></td><td></td><td></td></tr>
<tr><td><a href="https://example.org/ftp/T/T-a4.pdf">A4 .pdf file</a></td></tr>
</table></td></tr>
<tr><td><table class="table-bordered result-table">
<tr><td>Sonata</td><td>Anonymous</td><td>&nbsp;</td><td></td></tr>
<tr><td>for Organ</td><td></td><td>Classical</td><td></td></tr>
<tr><td>x</td><td><a href="../legal.html#ccbysa3">Creative Commons Attribution-ShareAlike 3.0</a></td>
<td><a href="piece-info.cgi?id=12">More Information</a></td><td></td></tr>
<tr><td class="zipped"><a href="https://example.org/ftp/S/S-mids.zip">.mid files (zipped)</a></td></tr>
</table></td></tr>
<tr><td><table class="table-bordered result-table">
<tr><td>No midi</td><td>Someone</td><td></td><td></td></tr><tr><td></td><td></td><td></td><td></td></tr>
<tr><td></td><td>PD</td><td><a href="piece-info.cgi?id=13">More</a></td><td></td></tr>
</table></td></tr></table></body></html>"#;

    #[test]
    fn a_listing_page_is_parsed_and_pieces_without_midi_are_skipped() {
        let p = parse_mutopia_listing(FIXTURE);
        assert_eq!(p.len(), 2);
        assert_eq!(p[0].id, 1780);
        assert_eq!(p[0].title, "Toccata & Fugue in D minor");
        assert_eq!(p[0].composer, "J. S. Bach");
        assert_eq!(p[0].opus, "BWV 565");
        assert_eq!(p[0].style, "Baroque");
        assert_eq!(p[0].licence, "Public Domain");
        assert!(!p[0].zipped);
        assert!(p[0].pdf_url.ends_with("T-a4.pdf"));
        assert_eq!(p[1].composer, "Anonymous");
        assert!(p[1].zipped);
        assert!(p[1].licence.starts_with("Creative Commons"));
    }

    #[test]
    fn bundled_catalogues_load_and_every_demo_points_at_a_real_entry() {
        let pieces = mutopia_snapshot().unwrap();
        assert!(pieces.len() > 150, "snapshot has {} pieces", pieces.len());
        assert!(
            pieces
                .iter()
                .all(|p| p.licence.contains("Public Domain")
                    || p.licence.contains("Creative Commons"))
        );
        assert_eq!(search(&pieces, "bwv 565").len(), 1);
        for d in demos().unwrap() {
            assert!(
                pieces.iter().any(|p| p.id == d.mutopia_id),
                "demo {} points at missing Mutopia id {}",
                d.id,
                d.mutopia_id
            );
            assert!(
                crate::arrange::Preset::from_id(&d.preset).is_some(),
                "{}",
                d.preset
            );
        }
        let organs = organ_catalogue().unwrap();
        assert!(organs.sets.len() >= 25);
        assert!(!search_organs(&organs, "theatre", None).is_empty());
        assert!(search_organs(&organs, "", Some("commercial_odf"))
            .iter()
            .all(|s| s.format == "odf_only"));
    }
}
