//! What a sample set says about its organ: the `[Organ]` facts of the definition (church,
//! builder, year, recording, licence), the info page the set maker wrote (GrandOrgue's
//! `InfoFilename`, often `OrganInfo/index.html`) read as plain paragraphs, and the pictures that
//! come with the set, those on the info page first.

use crate::source::OrganSource;
use crate::CoreError;
use organcraft_odf::odf::{self, Ini};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;

/// Pictures smaller than this are badges and buttons, not photographs.
const MIN_PICTURE_BYTES: u64 = 20_000;
const MAX_PICTURES: usize = 12;

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Picture {
    /// Name inside the set, to pass to [`picture`].
    pub name: String,
    pub caption: String,
    pub bytes: u64,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct Paragraph {
    pub heading: bool,
    pub text: String,
}

#[derive(Debug, Clone, Serialize, PartialEq, Default)]
pub struct OrganInfo {
    pub name: String,
    pub address: String,
    pub builder: String,
    pub built: String,
    pub recorded: String,
    pub comments: String,
    /// The info page the history comes from, if the set has one.
    pub info_page: Option<String>,
    pub history: Vec<Paragraph>,
    pub pictures: Vec<Picture>,
}

/// Read the facts, the info page and the list of pictures of the organ `spec` names.
pub fn read(spec: &Path) -> Result<OrganInfo, CoreError> {
    let mut src = OrganSource::open(spec)?;
    let ini = Ini::parse(src.definition_text());
    let get = |k: &str| ini.get("Organ", k).unwrap_or("").trim().to_owned();
    let mut info = OrganInfo {
        name: get("ChurchName"),
        address: get("ChurchAddress"),
        builder: get("OrganBuilder"),
        built: get("OrganBuildDate"),
        recorded: get("RecordingDetails"),
        comments: get("OrganComments"),
        ..OrganInfo::default()
    };
    let pages = src.files_with(&[".html", ".htm"]);
    // InfoFilename is often written `.\OrganInfo\index.html`; a name that is not there falls
    // back to the search.
    let named = resolve("", &get("InfoFilename"));
    let page = pages
        .iter()
        .find(|(n, _)| !named.is_empty() && resolve("", n).eq_ignore_ascii_case(&named))
        .map(|(n, _)| n.clone())
        .or_else(|| {
            pages
                .iter()
                .map(|(n, _)| n.clone())
                .filter(|n| n.to_ascii_lowercase().contains("info"))
                .min_by_key(|n| (n.matches('/').count(), n.len()))
        });
    let images = src.files_with(&[".jpg", ".jpeg", ".png"]);
    let size_of = |name: &str| {
        images
            .iter()
            .find(|(n, _)| resolve("", n).eq_ignore_ascii_case(name))
            .map(|(_, s)| *s)
    };
    let mut seen: HashSet<String> = HashSet::new();
    if let Some(page) = page {
        if let Ok(bytes) = src.read(&page) {
            let html = match String::from_utf8(bytes) {
                Ok(s) => s,
                Err(e) => odf::decode(e.as_bytes()),
            };
            let (paragraphs, imgs) = page_text(&html);
            info.history = paragraphs;
            let page_name = resolve("", &page);
            let dir = page_name.rsplit_once('/').map_or("", |(d, _)| d);
            for (srcattr, alt) in imgs {
                if srcattr.contains("://") {
                    continue;
                }
                let name = resolve(dir, &srcattr);
                let Some(bytes) = size_of(&name) else {
                    continue;
                };
                if bytes < MIN_PICTURE_BYTES || !seen.insert(name.to_ascii_lowercase()) {
                    continue;
                }
                info.pictures.push(Picture {
                    caption: if alt.is_empty() { stem(&name) } else { alt },
                    name,
                    bytes,
                });
            }
            // Thumbnails on the page ("front-small") after the full-size photographs.
            info.pictures.sort_by_key(|p| {
                let n = p.name.to_ascii_lowercase();
                n.contains("small") || n.contains("thumb")
            });
            info.info_page = Some(page);
        }
    }
    // Other photographs in the set (JPEG: the PNGs of a set are mostly console graphics),
    // largest first.
    let mut rest: Vec<&(String, u64)> = images
        .iter()
        .filter(|(n, s)| {
            let lower = n.to_ascii_lowercase();
            *s >= 50_000
                && (lower.ends_with(".jpg") || lower.ends_with(".jpeg"))
                && !seen.contains(&lower)
        })
        .collect();
    rest.sort_by_key(|r| std::cmp::Reverse(r.1));
    for (n, s) in rest {
        if info.pictures.len() >= MAX_PICTURES {
            break;
        }
        info.pictures.push(Picture {
            name: n.clone(),
            caption: stem(n),
            bytes: *s,
        });
    }
    info.pictures.truncate(MAX_PICTURES);
    Ok(info)
}

/// The bytes of one picture named by [`read`].
pub fn picture(spec: &Path, name: &str) -> Result<Vec<u8>, CoreError> {
    OrganSource::open(spec)?.read(name)
}

fn stem(name: &str) -> String {
    let file = name.rsplit('/').next().unwrap_or(name);
    file.rsplit_once('.')
        .map_or(file, |(s, _)| s)
        .replace(['-', '_'], " ")
}

/// `src` of an image relative to the page's folder, with `..` and `.` resolved.
fn resolve(dir: &str, src: &str) -> String {
    let src = src
        .split(['?', '#'])
        .next()
        .unwrap_or(src)
        .replace('\\', "/");
    let joined = if src.starts_with('/') {
        src.clone()
    } else {
        format!("{}/{src}", dir.replace('\\', "/"))
    };
    let mut parts: Vec<&str> = Vec::new();
    for p in joined.split('/') {
        match p {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            p => parts.push(p),
        }
    }
    parts.join("/").replace("%20", " ")
}

fn entity(name: &str) -> Option<char> {
    Some(match name {
        "amp" => '&',
        "lt" => '<',
        "gt" => '>',
        "quot" => '"',
        "apos" | "#39" => '\'',
        "nbsp" => ' ',
        "auml" => '\u{e4}',
        "ouml" => '\u{f6}',
        "uuml" => '\u{fc}',
        "Auml" => '\u{c4}',
        "Ouml" => '\u{d6}',
        "Uuml" => '\u{dc}',
        "aring" => '\u{e5}',
        "Aring" => '\u{c5}',
        "szlig" => '\u{df}',
        "eacute" => '\u{e9}',
        "egrave" => '\u{e8}',
        "ecirc" => '\u{ea}',
        "agrave" => '\u{e0}',
        "ccedil" => '\u{e7}',
        "rsquo" | "lsquo" => '\'',
        "ldquo" | "rdquo" => '"',
        "ndash" | "mdash" => '-',
        _ => {
            let n = name.strip_prefix('#')?;
            let code = match n.strip_prefix(['x', 'X']) {
                Some(h) => u32::from_str_radix(h, 16).ok()?,
                None => n.parse().ok()?,
            };
            return char::from_u32(code).map(|c| if c == '\u{2014}' { '-' } else { c });
        }
    })
}

fn attr(tag: &str, name: &str) -> String {
    let lower = tag.to_ascii_lowercase();
    let mut from = 0;
    while let Some(i) = lower[from..].find(name) {
        let at = from + i;
        // A whole attribute name: `src`, not the end of `data-src`.
        let before_ok = at == 0 || lower.as_bytes()[at - 1].is_ascii_whitespace();
        let rest = tag[at + name.len()..].trim_start();
        if before_ok {
            if let Some(v) = rest.strip_prefix('=') {
                let v = v.trim_start();
                let value = match v.chars().next() {
                    Some(q @ ('"' | '\'')) => v[1..].split(q).next().unwrap_or(""),
                    _ => v
                        .split(|c: char| c.is_whitespace() || c == '>')
                        .next()
                        .unwrap_or(""),
                };
                return value.to_owned();
            }
        }
        from = at + name.len();
    }
    String::new()
}

/// Paragraphs (headings marked) and images (src, alt) of an HTML page. Scripts, styles and
/// tables (a specification table is shown from the definition instead) are left out.
pub fn page_text(html: &str) -> (Vec<Paragraph>, Vec<(String, String)>) {
    let mut paragraphs = Vec::new();
    let mut images = Vec::new();
    let mut text = String::new();
    let mut heading = false;
    let mut skip: Option<&'static str> = None;
    // Tables inside the skipped table.
    let mut depth = 0usize;
    let flush = |text: &mut String, heading: bool, out: &mut Vec<Paragraph>| {
        let t = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if !t.is_empty() {
            out.push(Paragraph { heading, text: t });
        }
        text.clear();
    };
    let mut rest = html.trim_start_matches('\u{feff}');
    while !rest.is_empty() {
        let Some(lt) = rest.find('<') else {
            if skip.is_none() {
                push_text(&mut text, rest);
            }
            break;
        };
        if skip.is_none() {
            push_text(&mut text, &rest[..lt]);
        }
        rest = &rest[lt..];
        if rest.starts_with("<!--") {
            rest = rest.find("-->").map_or("", |e| &rest[e + 3..]);
            continue;
        }
        // A `<` not followed by a tag name is text ("1 < 2").
        if !rest[1..].starts_with(|c: char| c.is_ascii_alphabetic() || c == '/' || c == '!') {
            if skip.is_none() {
                text.push('<');
            }
            rest = &rest[1..];
            continue;
        }
        // The tag ends at the first `>` outside quotes.
        let mut quote: Option<char> = None;
        let Some(gt) = rest.char_indices().skip(1).find_map(|(i, c)| {
            match (quote, c) {
                (None, '"' | '\'') => quote = Some(c),
                (Some(q), c) if c == q => quote = None,
                (None, '>') => return Some(i),
                _ => {}
            }
            None
        }) else {
            break;
        };
        let tag = &rest[1..gt];
        rest = &rest[gt + 1..];
        let closing = tag.starts_with('/');
        let name: String = tag
            .trim_start_matches('/')
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .collect::<String>()
            .to_ascii_lowercase();
        if let Some(s) = skip {
            if s == "table" && name == "table" && !closing {
                depth += 1;
            } else if closing && name == s {
                if depth == 0 {
                    skip = None;
                } else {
                    depth -= 1;
                }
            }
            continue;
        }
        match name.as_str() {
            // Not <head>: pages often never close it.
            "style" | "script" | "table" | "title" if !closing => {
                flush(&mut text, heading, &mut paragraphs);
                skip = Some(match name.as_str() {
                    "style" => "style",
                    "script" => "script",
                    "title" => "title",
                    _ => "table",
                });
            }
            "h1" | "h2" | "h3" | "h4" => {
                flush(&mut text, heading, &mut paragraphs);
                heading = !closing;
            }
            "p" | "div" | "br" | "li" | "ul" | "ol" | "body" | "html" => {
                flush(&mut text, heading, &mut paragraphs);
            }
            "img" => images.push((attr(tag, "src"), attr(tag, "alt"))),
            _ => {}
        }
    }
    flush(&mut text, heading, &mut paragraphs);
    (paragraphs, images)
}

fn push_text(out: &mut String, raw: &str) {
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        match after.find(';').filter(|e| *e <= 8) {
            Some(e) => match entity(&after[..e]) {
                Some(c) => {
                    out.push(c);
                    rest = &after[e + 1..];
                }
                None => {
                    out.push('&');
                    rest = after;
                }
            },
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_info_page_becomes_paragraphs_and_pictures() {
        let html = r#"<html><head><title>T</title><style>p{}</style><body>
            <h1>Pite&aring; organ</h1><img src="images/front.jpg" alt="The front">
            <p>Built in 1989 by <a href="x">Gr&ouml;nlund</a>.</p>
            <table><tr><td>Principal 8'</td></tr></table>
            <p>Recorded<br>in 2010.</p><!-- <p>hidden</p> -->
            <img src='images/badge.png'></body></html>"#;
        let (p, imgs) = page_text(html);
        let texts: Vec<(bool, &str)> = p.iter().map(|x| (x.heading, x.text.as_str())).collect();
        assert_eq!(
            texts,
            vec![
                (true, "Pite\u{e5} organ"),
                (false, "Built in 1989 by Gr\u{f6}nlund."),
                (false, "Recorded"),
                (false, "in 2010."),
            ]
        );
        assert_eq!(
            imgs,
            vec![
                ("images/front.jpg".into(), "The front".into()),
                ("images/badge.png".into(), String::new())
            ]
        );
        assert_eq!(
            resolve("OrganInfo", "images/a b.jpg"),
            "OrganInfo/images/a b.jpg"
        );
        assert_eq!(resolve("a/b", "../c.png"), "a/c.png");
        assert_eq!(resolve("./OrganInfo", "a.jpg"), "OrganInfo/a.jpg");
        assert_eq!(
            resolve("", ".\\OrganInfo\\index.html"),
            "OrganInfo/index.html"
        );
        // Quotes, bare `<`, nested tables, a byte order mark, data-src.
        let (p, imgs) = page_text(
            "\u{feff}<p>1 < 2 cents</p><table><tr><td><table><tr><td>x</td></tr></table>y</td></tr></table><p>Next</p><img data-src=\"no.jpg\" alt=\"a > b\" src=\"x.jpg\">",
        );
        let texts: Vec<&str> = p.iter().map(|x| x.text.as_str()).collect();
        assert_eq!(texts, vec!["1 < 2 cents", "Next"]);
        assert_eq!(imgs, vec![("x.jpg".into(), "a > b".into())]);
        assert_eq!(stem("OrganInfo/images/left-jamb.jpg"), "left jamb");
    }

    #[test]
    fn a_folder_organ_shows_its_facts_page_and_pictures() {
        let dir = std::env::temp_dir().join(format!("organcraft-info-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Info/img")).unwrap();
        std::fs::write(
            dir.join("Test.organ"),
            "[Organ]\nChurchName=St. Test\nOrganBuilder=Nobody\nOrganBuildDate=1734\nInfoFilename=Info\\page.html\nNumberOfManuals=0\nHasPedals=N\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("Info/page.html"),
            "<p>History here.</p><img src=\"img/photo.jpg\" alt=\"Case\"><img src=\"img/tiny.png\">",
        )
        .unwrap();
        std::fs::write(dir.join("Info/img/photo.jpg"), vec![0u8; 30_000]).unwrap();
        std::fs::write(dir.join("Info/img/tiny.png"), vec![0u8; 500]).unwrap();
        std::fs::write(dir.join("other.jpg"), vec![0u8; 60_000]).unwrap();
        let info = read(&dir.join("Test.organ")).unwrap();
        assert_eq!(info.name, "St. Test");
        assert_eq!(info.built, "1734");
        assert_eq!(info.info_page.as_deref(), Some("Info/page.html"));
        assert_eq!(info.history[0].text, "History here.");
        let names: Vec<&str> = info.pictures.iter().map(|p| p.name.as_str()).collect();
        assert_eq!(names, vec!["Info/img/photo.jpg", "other.jpg"]);
        assert_eq!(info.pictures[0].caption, "Case");
        assert_eq!(
            picture(&dir.join("Test.organ"), "Info/img/photo.jpg")
                .unwrap()
                .len(),
            30_000
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
