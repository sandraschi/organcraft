//! Bundled skills: what an assistant should know to use OrganCraft and to talk about organs.
//! Served as MCP resources (`skill://<name>/SKILL.md`), by the `organcraft.skill_read` command,
//! the CLI (`skills list|show|export`) and Help > Bundled Skills. The files live in `skills/`.

use serde::Serialize;

const FILES: &[(&str, &str)] = &[
    (
        "organcraft-workflow",
        include_str!("../../../skills/organcraft-workflow/SKILL.md"),
    ),
    (
        "organcraft-registration",
        include_str!("../../../skills/organcraft-registration/SKILL.md"),
    ),
    (
        "organcraft-repertoire",
        include_str!("../../../skills/organcraft-repertoire/SKILL.md"),
    ),
    (
        "organcraft-midi",
        include_str!("../../../skills/organcraft-midi/SKILL.md"),
    ),
    (
        "organcraft-sample-sets",
        include_str!("../../../skills/organcraft-sample-sets/SKILL.md"),
    ),
    (
        "organcraft-organ-building",
        include_str!("../../../skills/organcraft-organ-building/SKILL.md"),
    ),
    (
        "organcraft-diy-building",
        include_str!("../../../skills/organcraft-diy-building/SKILL.md"),
    ),
    (
        "organcraft-recording",
        include_str!("../../../skills/organcraft-recording/SKILL.md"),
    ),
    (
        "organcraft-theatre-and-tonewheel",
        include_str!("../../../skills/organcraft-theatre-and-tonewheel/SKILL.md"),
    ),
    (
        "organcraft-bach-life-and-works",
        include_str!("../../../skills/organcraft-bach-life-and-works/SKILL.md"),
    ),
];

/// Limits from the fleet skills standard.
pub const MAX_SKILL_BYTES: usize = 12 * 1024;
pub const MAX_TOTAL_BYTES: usize = 40 * 1024;
pub const MAX_DESCRIPTION_CHARS: usize = 200;

#[derive(Debug, Clone, Serialize)]
pub struct Skill {
    pub name: &'static str,
    pub description: String,
    pub uri: String,
    pub bytes: usize,
    /// The whole SKILL.md, frontmatter included.
    #[serde(skip)]
    pub text: &'static str,
}

fn frontmatter_value(text: &str, key: &str) -> Option<String> {
    let body = text.strip_prefix("---\n")?;
    let (front, _) = body.split_once("\n---")?;
    front.lines().find_map(|l| {
        l.strip_prefix(key)
            .and_then(|r| r.strip_prefix(':'))
            .map(|v| v.trim().to_owned())
    })
}

pub fn uri(name: &str) -> String {
    format!("skill://{name}/SKILL.md")
}

/// The skill name in a `skill://<name>/SKILL.md` URI.
pub fn name_from_uri(uri: &str) -> Option<&str> {
    uri.strip_prefix("skill://")?.strip_suffix("/SKILL.md")
}

pub fn all() -> Vec<Skill> {
    FILES
        .iter()
        .map(|(name, text)| Skill {
            name,
            description: frontmatter_value(text, "description").unwrap_or_default(),
            uri: uri(name),
            bytes: text.len(),
            text,
        })
        .collect()
}

pub fn get(name: &str) -> Option<Skill> {
    all().into_iter().find(|s| s.name == name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skills_meet_the_fleet_limits_and_name_themselves() {
        let skills = all();
        assert_eq!(skills.len(), 10);
        let mut total = 0;
        for s in &skills {
            assert!(
                s.bytes <= MAX_SKILL_BYTES,
                "{} is {} bytes",
                s.name,
                s.bytes
            );
            total += s.bytes;
            assert_eq!(frontmatter_value(s.text, "name").as_deref(), Some(s.name));
            assert!(
                !s.description.is_empty() && s.description.chars().count() <= MAX_DESCRIPTION_CHARS,
                "{}",
                s.name
            );
            assert!(
                !s.text.contains('\u{2014}'),
                "{} contains an em dash",
                s.name
            );
            assert!(!s.text.contains('\r'), "{} has CRLF line endings", s.name);
            assert_eq!(name_from_uri(&s.uri), Some(s.name));
        }
        assert!(total <= MAX_TOTAL_BYTES, "skills total {total} bytes");
        assert!(get("organcraft-midi").is_some());
        assert!(get("nope").is_none());
        assert_eq!(name_from_uri("skill://x/other.md"), None);
    }
}
