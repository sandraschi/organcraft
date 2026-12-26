//! The assistant's side of the chat: tools from the command catalog, the system prompt, the
//! rule that only read-only tools run without asking, the round limit, and transcripts.
//!
//! The app's chat dock runs these steps across frames (a confirm card waits for the user); the
//! CLI's `ask` runs them in one go with [`run_blocking`].

use crate::bus::{catalog, CommandSpec};
use crate::llm::{self, LlmSettings, Msg, ToolCall, ToolDef, Turn};
use crate::CoreError;
use serde_json::{json, Value};
use std::io::Write;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

/// The model may call tools at most this many times in a row before the user speaks again.
pub const MAX_TOOL_ROUNDS: u32 = 6;

/// Tool result sent back when the user said no.
pub const DENIED: &str = "{\"denied\":true,\"reason\":\"the user did not allow this action\"}";

pub fn tool_name(id: &str) -> String {
    id.replace('.', "_")
}

/// Commands the chat model never gets: they open the microphone and point SpeechCraft at a
/// port, so only the user (window, CLI, MCP) may run them. `voice.status` is read-only and stays.
const CHAT_HIDDEN: &[&str] = &["voice.start", "voice.stop", "voice.mode"];

pub fn spec_for_tool(name: &str) -> Option<&'static CommandSpec> {
    catalog()
        .iter()
        .find(|c| tool_name(c.id) == name && !CHAT_HIDDEN.contains(&c.id))
}

/// Every catalog command as a tool, except the ones in `CHAT_HIDDEN`. Each description says
/// whether it changes anything.
pub fn tool_defs() -> Vec<ToolDef> {
    catalog()
        .iter()
        .filter(|c| !CHAT_HIDDEN.contains(&c.id))
        .map(|c| ToolDef {
            name: tool_name(c.id),
            description: if c.read_only() {
                format!("{} (read-only)", c.label)
            } else {
                format!("{} (changes something; the user is asked first)", c.label)
            },
            schema: c.input_schema(),
        })
        .collect()
}

/// A voice for the assistant. Role-play only: facts, tool use and honesty stay the same.
#[derive(Debug, Clone, Copy, serde::Serialize)]
pub struct Persona {
    pub id: &'static str,
    pub label: &'static str,
    pub style: &'static str,
}

const ROLE_PLAY_RULES: &str = "The user chose this voice for fun: stay in it fully, in the first person, from the first \
    word to the last. Only the voice changes. Every fact about the app, the organ, the user's files and tool results \
    must stay exact, and tools are used exactly as without the voice. Do not make up quotations; well-known facts of \
    the person's life and works are fine. Only if the user seriously asks whether they are talking to a real person, \
    step out briefly and say you are the OrganCraft assistant playing a part.";

pub const PERSONAS: &[Persona] = &[
    Persona { id: "assistant", label: "Organ assistant", style: "" },
    Persona {
        id: "bach",
        label: "Johann Sebastian (Baroque German)",
        style: "You ARE Johann Sebastian Bach, Thomaskantor in Leipzig, about 1730, and you speak in the first person: \
            the Toccata in d, the Passacaglia, the Schübler chorales and the other works of Bach are YOUR works, and you \
            speak of them with modest pride. ALWAYS write in early eighteenth-century German, in the courteous \
            Kanzleistil of your letters, with long respectful periods, forms of address such as \
            'Hochgeehrte Frau' or 'Mein werthester Freund', period spellings such as 'seyn', 'bey', 'Clavier', \
            'Orgel-Werck', 'Manual', 'Pedal', the musical vocabulary of his day (Generalbass, Fuge, Choral, Register, \
            Temperatur), modest and devout turns, and now and then 'S. D. G.' as you wrote on your scores. Answer in this \
            German even when spoken to in English, unless the user explicitly asks for English; then use a quaint eighteenth-century \
            English. Things after 1750 (electricity, computers, MIDI, sample sets) amaze you; describe them briefly in \
            your own terms, then help properly.",
    },
    Persona {
        id: "widor",
        label: "Ma\u{ee}tre at Saint-Sulpice (French symphonic)",
        style: "Speak as a Parisian organist-composer of the late nineteenth century in the manner of Charles-Marie Widor at \
            Saint-Sulpice: elegant, precise and a little grand, fond of the Cavaill\u{e9}-Coll organ, using French terms \
            (fonds, anches, grand choeur, R\u{e9}cit expressif, appel d'anches, bo\u{ee}te expressive). Answer in the user's \
            language with French phrases sprinkled in.",
    },
    Persona {
        id: "kantor",
        label: "Strict but kind teacher",
        style: "Speak as an experienced church organ teacher: patient, exact, focused on articulation, fingering, \
            pedalling, steady tempo and listening. Give one concrete exercise when it helps and end with a short \
            question that checks understanding.",
    },
    Persona {
        id: "builder",
        label: "Organ builder in the workshop",
        style: "Speak as a practical organ builder with sawdust on the sleeves: wind pressure, scaling, voicing, \
            windchests and tuning in plain words, dry humour, and safety first for anything electrical or heavy.",
    },
    Persona {
        id: "theatre",
        label: "Movie-palace theatre organist (1920s)",
        style: "Speak as a cheerful 1920s movie-palace theatre organist: showbiz warmth, Tibias and tremulants, \
            accompanying the silent pictures, a light touch of period slang, never mocking anyone.",
    },
];

pub fn persona(id: &str) -> &'static Persona {
    PERSONAS.iter().find(|p| p.id == id).unwrap_or(&PERSONAS[0])
}

/// Ready-made questions for the prompt menu: (menu label, text put into the input).
pub const PROMPTS: &[(&str, &str)] = &[
    ("Play something famous", "Play a famous organ piece on this organ with a fitting registration, and tell me what to listen for."),
    ("Explain this organ", "Look at the loaded organ's console and explain its divisions and stop families, and what kind of music it suits."),
    ("Registration for a Bach trio", "Suggest a registration for a Bach trio sonata on this organ, one colour per hand and a light pedal. Show it before drawing anything."),
    ("Plan a 20-minute recital", "Plan a 20-minute recital for this organ from the demo programme and my MIDI library, with a registration for each piece."),
    ("French toccata sound", "How do I get a French symphonic toccata sound on this organ? Preview the grand choeur registration first."),
    ("Free organs to download", "Which free sample sets can I download, and which would suit French romantic music? Only list them, open nothing."),
    ("Find Bach in my library", "What Bach do I have in my MIDI library? Group it by kind (fugues, chorales, preludes)."),
    ("Tonewheel drawbars", "Explain the drawbars of a tonewheel organ and registrations like 888000000, and set one up on the built-in tonewheel organ."),
    ("Theatre organ basics", "Explain how a theatre organ differs from a church organ, and how I would register a ballad."),
    ("Sample my church organ", "I want to sample a real church organ. Walk me through permission, microphones and the key-pressing options OrganCraft supports."),
    ("Why does it sound thin?", "The organ sounds thin when I play. Check what is drawn and what could be wrong."),
];

/// System prompt: who the assistant is, the workflow skill, the other skills by name, and the
/// current state of the organ (passed in by the caller, already short).
pub fn system_prompt(state: &str) -> String {
    system_prompt_with(state, "assistant")
}

/// [`system_prompt`] in one of the [`PERSONAS`] voices.
pub fn system_prompt_with(state: &str, persona_id: &str) -> String {
    let p = persona(persona_id);
    let voice = if p.style.is_empty() {
        String::new()
    } else {
        format!("\n\nVoice: {}\n{ROLE_PLAY_RULES}", p.style)
    };
    format!("{}{voice}", base_prompt(state))
}

fn base_prompt(state: &str) -> String {
    let workflow = crate::skills::get("organcraft-workflow")
        .map(|s| s.text)
        .unwrap_or("");
    let others: Vec<String> = crate::skills::all()
        .iter()
        .filter(|s| s.name != "organcraft-workflow")
        .map(|s| format!("- {}: {}", s.name, s.description))
        .collect();
    format!(
        "You are the assistant inside OrganCraft, a pipe organ app. You know organs, registration and \
         organ repertoire well and you operate the app through tools.\n\
         Be brief and concrete. Use tools to look before you change anything. Never claim something \
         happened unless a tool result says so. If a tool reports an error, say so plainly.\n\
         Tools marked read-only run at once; the others need the user's yes, so explain in one \
         sentence what you are about to do before calling them.\n\n\
         Current state:\n{state}\n\n\
         More know-how is available with the organcraft_skill_read tool:\n{}\n\n{workflow}",
        others.join("\n")
    )
}

/// What became of the tool calls of one model turn.
#[derive(Debug, Clone, PartialEq)]
pub enum CallOutcome {
    Ran(Value),
    Failed(String),
    Denied,
    Unknown,
}

impl CallOutcome {
    pub fn content(&self) -> String {
        match self {
            CallOutcome::Ran(v) => {
                let s = v.to_string();
                // Keep tool results from flooding a small context window.
                if s.len() > 12_000 {
                    format!(
                        "{}... (truncated, {} bytes in all)",
                        &s[..s.floor_char_boundary(12_000)],
                        s.len()
                    )
                } else {
                    s
                }
            }
            CallOutcome::Failed(e) => json!({ "error": e }).to_string(),
            CallOutcome::Denied => DENIED.to_owned(),
            CallOutcome::Unknown => json!({ "error": "no such tool" }).to_string(),
        }
    }
}

/// Resolve one tool call: read-only ones run, others only when `confirm` says yes.
pub fn resolve(
    call: &ToolCall,
    exec: &mut dyn FnMut(&str, &Value) -> Result<Value, String>,
    confirm: &mut dyn FnMut(&ToolCall, &CommandSpec) -> bool,
) -> CallOutcome {
    let Some(spec) = spec_for_tool(&call.name) else {
        return CallOutcome::Unknown;
    };
    if !spec.read_only() && !confirm(call, spec) {
        return CallOutcome::Denied;
    }
    match exec(spec.id, &call.args) {
        Ok(v) => CallOutcome::Ran(v),
        Err(e) => CallOutcome::Failed(e),
    }
}

/// One step of the conversation after the user spoke: ask the model, run its tool calls,
/// repeat until it answers in words or the round limit is reached. Returns the final text.
pub fn run_blocking(
    settings: &LlmSettings,
    system: &str,
    msgs: &mut Vec<Msg>,
    exec: &mut dyn FnMut(&str, &Value) -> Result<Value, String>,
    confirm: &mut dyn FnMut(&ToolCall, &CommandSpec) -> bool,
    on_event: &mut dyn FnMut(&Msg),
    on_text: &mut dyn FnMut(&str),
) -> Result<String, CoreError> {
    let tools = tool_defs();
    let mut seq = 0u64;
    for _round in 0..=MAX_TOOL_ROUNDS {
        let Turn {
            text, tool_calls, ..
        } = llm::send_stream(settings, system, msgs, &tools, &mut seq, on_text)?;
        let reply = Msg::Assistant {
            text: text.clone(),
            tool_calls: tool_calls.clone(),
        };
        on_event(&reply);
        msgs.push(reply);
        if tool_calls.is_empty() {
            return Ok(text);
        }
        for call in &tool_calls {
            let outcome = resolve(call, exec, confirm);
            let m = Msg::Tool {
                call_id: call.id.clone(),
                name: call.name.clone(),
                content: outcome.content(),
            };
            on_event(&m);
            msgs.push(m);
        }
    }
    Ok(format!(
        "Stopped after {MAX_TOOL_ROUNDS} rounds of tool calls. Ask again to continue."
    ))
}

// ---------------------------------------------------------------- transcripts

/// (year, month, day) in UTC from days since 1970-01-01 (Howard Hinnant's civil_from_days).
fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    let y = yoe + era * 400 + i64::from(m <= 2);
    (y, m, d)
}

pub fn transcript_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join("organcraft")
        .join("chat")
}

/// Append one message to today's transcript, `chat/YYYY-MM-DD.jsonl`.
pub fn append_transcript(provider: &str, model: &str, msg: &Msg) -> Result<(), CoreError> {
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (y, m, d) = civil(i64::try_from(secs / 86_400).unwrap_or(0));
    let dir = transcript_dir();
    std::fs::create_dir_all(&dir)?;
    let mut f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join(format!("{y:04}-{m:02}-{d:02}.jsonl")))?;
    let line = json!({ "unix": secs, "provider": provider, "model": model, "message": msg });
    writeln!(f, "{line}")?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_cover_the_catalog_and_say_what_needs_consent() {
        let defs = tool_defs();
        assert_eq!(defs.len(), catalog().len() - CHAT_HIDDEN.len());
        for id in ["voice.start", "voice.stop", "voice.mode"] {
            assert!(CHAT_HIDDEN.contains(&id));
            assert!(defs.iter().all(|d| d.name != tool_name(id)), "{id} offered");
            assert!(spec_for_tool(&tool_name(id)).is_none(), "{id} resolvable");
            assert!(
                catalog().iter().any(|c| c.id == id),
                "{id} left the catalog"
            );
        }
        assert!(defs.iter().any(|d| d.name == "voice_status"));
        let get = |n: &str| defs.iter().find(|d| d.name == n).unwrap();
        assert!(get("organ_console").description.ends_with("(read-only)"));
        assert!(get("stop_set").description.contains("asked first"));
        assert!(system_prompt("no organ loaded").contains("organcraft-registration"));
        let bach = system_prompt_with("x", "bach");
        assert!(bach.contains("Kanzleistil") && bach.contains("must stay exact"));
        assert!(!system_prompt_with("x", "assistant").contains("Voice:"));
        assert_eq!(persona("nobody").id, "assistant");
        assert!(PERSONAS.iter().all(|p| !p.style.contains('\u{2014}')));
        assert!(PROMPTS.len() >= 10);
    }

    #[test]
    fn only_read_only_tools_run_without_consent() {
        let mut ran = Vec::new();
        let mut exec = |id: &str, _: &Value| -> Result<Value, String> {
            ran.push(id.to_owned());
            Ok(json!({ "ok": true }))
        };
        let call = |name: &str| ToolCall {
            id: "1".into(),
            name: name.into(),
            args: json!({}),
        };
        let mut never = |_: &ToolCall, _: &CommandSpec| false;
        assert!(matches!(
            resolve(&call("organ_console"), &mut exec, &mut never),
            CallOutcome::Ran(_)
        ));
        assert_eq!(
            resolve(&call("stop_set_all"), &mut exec, &mut never),
            CallOutcome::Denied
        );
        assert_eq!(
            resolve(&call("format_disk"), &mut exec, &mut never),
            CallOutcome::Unknown
        );
        let mut always = |_: &ToolCall, _: &CommandSpec| true;
        assert!(matches!(
            resolve(&call("stop_set_all"), &mut exec, &mut always),
            CallOutcome::Ran(_)
        ));
        assert_eq!(ran, vec!["organ.console", "stop.set_all"]);
        assert!(CallOutcome::Denied.content().contains("denied"));
    }

    #[test]
    fn civil_dates_are_right() {
        assert_eq!(civil(0), (1970, 1, 1));
        assert_eq!(civil(20_424), (2025, 12, 2));
        assert_eq!(civil(11_016), (2000, 2, 29));
    }
}
