//! The Help Center, Licenses & Notices and About. The Help Center is `HELP.md` itself, split at
//! its `##` headings into tabs, so the file and the window always say the same thing.

use crate::skins::Skin;
use eframe::egui::{self, text::LayoutJob, FontId, RichText, TextFormat};

pub(crate) const HELP_MD: &str = include_str!("../../../HELP.md");
pub(crate) const THIRD_PARTY_MD: &str = include_str!("../../../docs/THIRD_PARTY.md");

/// The tabs the craft help standard requires, in order.
pub(crate) const REQUIRED_TABS: [&str; 7] = [
    "Get Started",
    "Functions",
    "Usage (GUI, CLI & MCP)",
    "Tips & Tricks",
    "Pitfalls & Safety",
    "Planned Extensions",
    "Other Crafts",
];

/// (title, body) for every `## ` section of a markdown text.
pub(crate) fn sections(md: &str) -> Vec<(&str, &str)> {
    let mut out = Vec::new();
    let mut rest = md;
    while let Some(start) = rest.find("\n## ") {
        let after = &rest[start + 4..];
        let title_end = after.find('\n').unwrap_or(after.len());
        let title = after[..title_end].trim();
        let body_start = (title_end + 1).min(after.len());
        let body = &after[body_start..];
        let body_end = body.find("\n## ").unwrap_or(body.len());
        out.push((title, body[..body_end].trim_matches('\n')));
        rest = &body[body_end..];
    }
    out
}

/// The tab after the HELP.md sections: the skills bundled for assistants.
pub(crate) const SKILLS_TAB: &str = "Bundled Skills";

pub(crate) fn tab_index(title: &str) -> usize {
    if title == SKILLS_TAB {
        return REQUIRED_TABS.len();
    }
    REQUIRED_TABS.iter().position(|t| *t == title).unwrap_or(0)
}

/// Every bundled skill: name, description, size, the text, and a Copy button.
fn bundled_skills(ui: &mut egui::Ui, skin: &Skin) {
    ui.label(RichText::new(SKILLS_TAB).color(skin.text).size(26.0));
    paragraph(
        ui,
        "What the chat assistant and outside agents know about OrganCraft and about organs. Agents read them as MCP resources (`skill://<name>/SKILL.md`) or with the `organcraft_skill_read` tool; the CLI has `organcraft-mcp skills list | show | export`.",
        skin,
        0.0,
        None,
    );
    ui.add_space(8.0);
    for s in organcraft_core::skills::all() {
        egui::CollapsingHeader::new(
            RichText::new(format!("{}  ({:.1} KB)", s.name, s.bytes as f32 / 1024.0))
                .color(skin.accent)
                .size(16.0),
        )
        .id_salt(s.name)
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                if ui.small_button("Copy").clicked() {
                    ui.ctx().copy_text(s.text.to_owned());
                }
                ui.label(
                    RichText::new(&s.uri)
                        .monospace()
                        .size(12.0)
                        .color(skin.muted),
                );
            });
            let body = s
                .text
                .strip_prefix("---\n")
                .and_then(|r| r.split_once("\n---\n"))
                .map_or(s.text, |(_, b)| b);
            render_markdown(
                ui,
                &body.replace("\n# ", "\n### ").replace("\n## ", "\n### "),
                skin,
            );
        });
        paragraph(ui, &s.description, skin, 8.0, None);
        ui.add_space(4.0);
    }
}

/// One line of inline markdown (`**bold**`, `` `code` ``) as a wrapping layout job.
fn inline(text: &str, skin: &Skin, size: f32) -> LayoutJob {
    let mut job = LayoutJob::default();
    let (mut bold, mut code) = (false, false);
    let mut buf = String::new();
    let flush = |job: &mut LayoutJob, buf: &mut String, bold: bool, code: bool| {
        if buf.is_empty() {
            return;
        }
        let format = TextFormat {
            font_id: if code {
                FontId::monospace(size - 1.0)
            } else {
                FontId::proportional(size)
            },
            color: if bold { skin.accent } else { skin.text },
            background: if code {
                skin.bed.gamma_multiply(if skin.dark { 0.9 } else { 0.12 })
            } else {
                egui::Color32::TRANSPARENT
            },
            ..Default::default()
        };
        job.append(buf, 0.0, format);
        buf.clear();
    };
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '`' {
            flush(&mut job, &mut buf, bold, code);
            code = !code;
        } else if c == '*' && chars.peek() == Some(&'*') && !code {
            chars.next();
            flush(&mut job, &mut buf, bold, code);
            bold = !bold;
        } else {
            buf.push(c);
        }
    }
    flush(&mut job, &mut buf, bold, code);
    job.wrap.max_width = f32::INFINITY;
    job
}

fn paragraph(ui: &mut egui::Ui, text: &str, skin: &Skin, indent: f32, lead: Option<&str>) {
    ui.horizontal_top(|ui| {
        ui.add_space(indent);
        if let Some(lead) = lead {
            ui.label(RichText::new(lead).color(skin.accent).size(15.0));
        }
        let mut job = inline(text, skin, 15.0);
        job.wrap.max_width = ui.available_width();
        // Labels in a horizontal layout extend by default; help text must wrap.
        ui.add(egui::Label::new(job).wrap());
    });
}

/// Render the small markdown subset HELP.md uses: `###` headings, `-` bullets, `1.` steps,
/// `|` tables and paragraphs, with continuation lines joined.
pub(crate) fn render_markdown(ui: &mut egui::Ui, body: &str, skin: &Skin) {
    let mut lines = body.lines().peekable();
    while let Some(line) = lines.next() {
        let t = line.trim_end();
        if t.trim().is_empty() {
            ui.add_space(6.0);
            continue;
        }
        if let Some(h) = t.strip_prefix("### ") {
            ui.add_space(6.0);
            ui.label(RichText::new(h).color(skin.accent).size(18.0).strong());
            continue;
        }
        if t.starts_with('|') {
            let mut rows = vec![t];
            while let Some(next) = lines.peek().filter(|l| l.starts_with('|')) {
                rows.push(next);
                lines.next();
            }
            egui::Grid::new(ui.next_auto_id())
                .striped(true)
                .spacing([18.0, 6.0])
                .show(ui, |ui| {
                    for (r, row) in rows.iter().enumerate() {
                        if row.contains("---") {
                            continue;
                        }
                        for cell in row.trim_matches('|').split('|') {
                            let job = inline(cell.trim(), skin, if r == 0 { 15.5 } else { 14.5 });
                            ui.add(egui::Label::new(job).wrap());
                        }
                        ui.end_row();
                    }
                });
            continue;
        }
        // Gather continuation lines (indented, not a new list item) into one paragraph.
        let mut text = t.trim_start().to_owned();
        while let Some(next) = lines.peek() {
            let n = next.trim();
            let new_item = n.starts_with("- ")
                || n.starts_with('|')
                || n.starts_with("### ")
                || n.split_once(". ")
                    .is_some_and(|(d, _)| d.chars().all(|c| c.is_ascii_digit()) && !d.is_empty());
            if n.is_empty() || new_item {
                break;
            }
            text.push(' ');
            text.push_str(n);
            lines.next();
        }
        if let Some(item) = text.strip_prefix("- ") {
            paragraph(ui, item, skin, 8.0, Some("-"));
        } else if let Some((num, item)) = text
            .split_once(". ")
            .filter(|(d, _)| !d.is_empty() && d.chars().all(|c| c.is_ascii_digit()))
        {
            paragraph(ui, item, skin, 8.0, Some(&format!("{num}.")));
        } else {
            paragraph(ui, &text, skin, 0.0, None);
        }
    }
}

/// The Help Center page: tabs on top, the selected section below.
pub(crate) fn help_center(ui: &mut egui::Ui, skin: &Skin, tab: &mut usize) {
    let all = sections(HELP_MD);
    ui.horizontal_wrapped(|ui| {
        for (i, (title, _)) in all.iter().enumerate() {
            if ui.selectable_label(*tab == i, *title).clicked() {
                *tab = i;
            }
        }
        if ui.selectable_label(*tab == all.len(), SKILLS_TAB).clicked() {
            *tab = all.len();
        }
    });
    ui.separator();
    if *tab == all.len() {
        egui::ScrollArea::vertical()
            .id_salt("help-skills")
            .show(ui, |ui| {
                ui.set_max_width(900.0);
                bundled_skills(ui, skin);
            });
        return;
    }
    let Some((title, body)) = all.get(*tab).or(all.first()) else {
        ui.label("HELP.md has no sections.");
        return;
    };
    egui::ScrollArea::vertical()
        .id_salt("help-body")
        .show(ui, |ui| {
            ui.set_max_width(900.0);
            ui.label(RichText::new(*title).color(skin.text).size(26.0));
            ui.add_space(8.0);
            render_markdown(ui, body, skin);
            ui.add_space(20.0);
        });
}

pub(crate) fn licenses(ui: &mut egui::Ui, skin: &Skin) {
    egui::ScrollArea::vertical()
        .id_salt("licenses")
        .show(ui, |ui| {
            ui.label(RichText::new("OrganCraft").size(20.0).color(skin.text));
            paragraph(
                ui,
                "Licensed under **MIT OR Apache-2.0**. Every crate of OrganCraft has `#![forbid(unsafe_code)]` and denies `unwrap`, `expect`, `panic`, `todo` and `unimplemented`. No GrandOrgue source code is used (GrandOrgue is GPL-2.0-or-later).",
                skin,
                0.0,
                None,
            );
            ui.add_space(10.0);
            let body = THIRD_PARTY_MD
                .split_once('\n')
                .map_or(THIRD_PARTY_MD, |(_, rest)| rest);
            render_markdown(ui, body, skin);
        });
}

pub(crate) fn about(ui: &mut egui::Ui, skin: &Skin) {
    ui.label(RichText::new("OrganCraft").size(28.0).color(skin.accent));
    ui.label(
        RichText::new(format!("Version {} (alpha)", env!("CARGO_PKG_VERSION")))
            .size(16.0)
            .color(skin.text),
    );
    ui.add_space(6.0);
    for line in [
        format!(
            "Commit {}, built {}",
            env!("ORGANCRAFT_GIT_SHA"),
            env!("ORGANCRAFT_BUILD_DATE")
        ),
        "100% safe Rust: #![forbid(unsafe_code)] in every crate of OrganCraft.".to_owned(),
        "A pipe organ workbench on the Storytold craft-app harness.".to_owned(),
        "Source: github.com/sandraschi/organcraft".to_owned(),
    ] {
        ui.label(RichText::new(line).size(14.5).color(skin.muted));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn help_md_has_every_required_tab_in_order() {
        let titles: Vec<&str> = sections(HELP_MD).iter().map(|s| s.0).collect();
        assert_eq!(titles, REQUIRED_TABS);
        for (title, body) in sections(HELP_MD) {
            assert!(body.len() > 200, "{title} is nearly empty");
        }
    }

    #[test]
    fn sections_split_at_level_two_headings_only() {
        let md = "# T\nintro\n## A\none\n### sub\ntwo\n## B\nthree\n";
        let s = sections(md);
        assert_eq!(s, vec![("A", "one\n### sub\ntwo"), ("B", "three")]);
    }

    #[test]
    fn notices_list_wavicle_with_its_licence() {
        assert!(THIRD_PARTY_MD.contains("| wavicle | 0.2.0 | MPL-2.0 |"));
    }
}
