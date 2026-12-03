//! Speaking replies aloud. Two fleet voice services can do it; OrganCraft never holds a Google
//! key itself:
//!
//! 1. **SpeechCraft** (`speechcraft-mcp --serve`, 127.0.0.1:14132): Gemini 3.8 Flash TTS with a
//!    voice *and* a delivery style, so Johann Sebastian can be slow, deep and dignified.
//! 2. **speech-mcp** (127.0.0.1:10909): Gemini TTS with a voice name only.
//!
//! SpeechCraft is used when it answers, speech-mcp otherwise.

use crate::llm::LlmSettings;
use crate::CoreError;
use serde_json::{json, Value};
use std::time::Duration;

pub const SPEECHCRAFT: &str = "http://127.0.0.1:14132";
pub const DEFAULT_SERVER: &str = "http://127.0.0.1:10909";

/// The voice of a chat persona: a Gemini prebuilt voice and how to deliver the lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PersonaVoice {
    pub voice: &'static str,
    pub style: &'static str,
}

/// Voices chosen by ear and by measurement (Google lists Algenib, Algieba, Schedar, Charon and
/// Puck as male, Kore as female). Johann Sebastian: Algenib with the deep style measured a
/// median pitch of 96 Hz, the lowest of the male voices tried (Orus 116, Charon 113,
/// Alnilam 125 with the same style; Orus without it 157).
pub fn voice_for(persona: &str) -> PersonaVoice {
    let (voice, style) = match persona {
        "bach" => (
            "Algenib",
            "deep, slow and dignified bass voice of an elderly German cantor, warm, solemn and unhurried",
        ),
        "widor" => (
            "Algieba",
            "elegant Parisian baritone, unhurried, a little grand, with a gentle French lilt",
        ),
        "kantor" => (
            "Schedar",
            "calm, precise and patient teacher, clear and measured",
        ),
        "builder" => (
            "Charon",
            "relaxed, practical craftsman with dry humour",
        ),
        "theatre" => ("Puck", "cheerful 1920s showman, bright, lively and warm"),
        _ => ("Kore", "clear, friendly and calm"),
    };
    PersonaVoice { voice, style }
}

/// Text as it should be spoken: no Markdown marks, no code, tool chatter left out.
pub fn clean_for_speech(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_code_block = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") {
            in_code_block = !in_code_block;
            continue;
        }
        if in_code_block || t.starts_with('|') {
            continue;
        }
        let t = t
            .trim_start_matches('#')
            .trim_start_matches("- ")
            .trim_start_matches("* ");
        let t: String = t
            .chars()
            .filter(|c| !matches!(c, '*' | '`' | '_' | '#'))
            .collect();
        if !t.trim().is_empty() {
            out.push_str(t.trim());
            out.push('\n');
        }
    }
    out.trim().to_owned()
}

fn trimmed(s: &str, default: &str) -> String {
    let s = s.trim();
    if s.is_empty() { default } else { s }
        .trim_end_matches('/')
        .to_owned()
}

fn speech_mcp(settings: &LlmSettings) -> String {
    trimmed(&settings.speech_server, DEFAULT_SERVER)
}

pub(crate) fn speechcraft(settings: &LlmSettings) -> String {
    trimmed(&settings.speechcraft_server, SPEECHCRAFT)
}

fn agent(timeout: Duration) -> ureq::Agent {
    ureq::Agent::config_builder()
        .timeout_global(Some(timeout))
        .http_status_as_error(false)
        .build()
        .into()
}

fn answer(
    resp: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    who: &str,
    base: &str,
) -> Result<Value, CoreError> {
    let mut resp =
        resp.map_err(|e| CoreError::Control(format!("{who} is not reachable at {base}: {e}")))?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| CoreError::Control(format!("{who}: {e}")))?;
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "text": text }));
    if status >= 400 {
        let detail = v["detail"]
            .as_str()
            .or_else(|| v["error"].as_str())
            .map_or_else(|| v.to_string(), str::to_owned);
        return Err(CoreError::Control(format!(
            "{who} said HTTP {status}: {detail}"
        )));
    }
    Ok(v)
}

fn health(base: &str, who: &str, timeout: Duration) -> Result<Value, CoreError> {
    answer(
        agent(timeout).get(&format!("{base}/api/v1/health")).call(),
        who,
        base,
    )
}

/// Which voice services answer.
pub fn status(settings: &LlmSettings) -> Result<Value, CoreError> {
    let sc = speechcraft(settings);
    let sm = speech_mcp(settings);
    let speechcraft = health(&sc, "SpeechCraft", Duration::from_secs(2));
    // speech-mcp answers in milliseconds once warm, but its first reply can take ~2 s.
    let speech_mcp = health(&sm, "speech-mcp", Duration::from_secs(5));
    if speechcraft.is_err() && speech_mcp.is_err() {
        return Err(CoreError::Control(format!(
            "no voice service answers: start SpeechCraft (`speechcraft-mcp --serve`, {sc}) or speech-mcp ({sm})"
        )));
    }
    let persona = voice_for(&settings.persona);
    Ok(json!({
        "uses": if speechcraft.is_ok() { "speechcraft" } else { "speech-mcp" },
        "speechcraft": { "server": sc, "health": speechcraft.as_ref().ok(), "error": speechcraft.as_ref().err().map(ToString::to_string) },
        "speech_mcp": { "server": sm, "health": speech_mcp.as_ref().ok(), "error": speech_mcp.as_ref().err().map(ToString::to_string) },
        "persona": settings.persona, "voice": persona.voice, "style": persona.style,
    }))
}

/// Speak `text` and return when it has been played. Empty text is refused. `voice` overrides
/// the persona's voice (and then no style is sent, since the style belongs to that persona).
pub fn say(settings: &LlmSettings, text: &str, voice: Option<&str>) -> Result<Value, CoreError> {
    let spoken = clean_for_speech(text);
    if spoken.is_empty() {
        return Err(CoreError::BadParams("nothing to say".into()));
    }
    let persona = voice_for(&settings.persona);
    let (voice, style) = match voice {
        Some(v) => (v, None),
        None => (persona.voice, Some(persona.style)),
    };
    let sc = speechcraft(settings);
    let speechcraft_err = match health(&sc, "SpeechCraft", Duration::from_millis(800)) {
        Ok(_) => {
            let body = json!({ "text": spoken, "voice": voice, "style": style });
            // SpeechCraft is up: if it cannot speak (key, quota), say why instead of falling back.
            let v = answer(
                agent(Duration::from_secs(300))
                    .post(&format!("{sc}/api/v1/speak"))
                    .header("User-Agent", crate::net::USER_AGENT)
                    .send_json(&body),
                "SpeechCraft",
                &sc,
            )?;
            return Ok(json!({
                "service": "speechcraft", "spoken_chars": spoken.chars().count(),
                "voice": voice, "style": style, "result": v,
            }));
        }
        Err(e) => e,
    };
    let base = speech_mcp(settings);
    let provider = if settings.speech_provider.trim().is_empty() {
        "gemini"
    } else {
        settings.speech_provider.trim()
    };
    let body = json!({ "text": spoken, "provider": provider, "voice_id": voice });
    let v = answer(
        agent(Duration::from_secs(300))
            .post(&format!("{base}/api/v1/tts"))
            .header("User-Agent", crate::net::USER_AGENT)
            .send_json(&body),
        "speech-mcp",
        &base,
    )
    .map_err(|e| {
        CoreError::Control(format!(
            "{e}; SpeechCraft was not available either ({speechcraft_err})"
        ))
    })?;
    Ok(json!({
        "service": "speech-mcp", "spoken_chars": spoken.chars().count(),
        "voice": voice, "style": Value::Null,
        "note": "speech-mcp takes a voice but no delivery style; start SpeechCraft for the full voice",
        "provider": provider, "result": v,
    }))
}

/// Stop speaking, on whichever service is talking.
pub fn stop(settings: &LlmSettings) -> Result<Value, CoreError> {
    let mut stopped = Vec::new();
    for (who, base) in [
        ("speechcraft", speechcraft(settings)),
        ("speech-mcp", speech_mcp(settings)),
    ] {
        if agent(Duration::from_secs(2))
            .post(&format!("{base}/api/v1/stop"))
            .send_empty()
            .is_ok_and(|r| r.status().as_u16() < 400)
        {
            stopped.push(who);
        }
    }
    if stopped.is_empty() {
        return Err(CoreError::Control("no voice service answered".into()));
    }
    Ok(json!({ "stopped": stopped }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_and_code_are_not_read_aloud() {
        let md = "## Registrierung\n\n**Hochgeehrte** Frau,\n- *Principal* 8'\n```\nstop_set {}\n```\n| a | b |\nS. D. G.";
        assert_eq!(
            clean_for_speech(md),
            "Registrierung\nHochgeehrte Frau,\nPrincipal 8'\nS. D. G."
        );
        let s = LlmSettings::default();
        assert!(matches!(
            say(&s, "```\nonly code\n```", None),
            Err(CoreError::BadParams(_))
        ));
    }

    #[test]
    fn johann_sebastian_speaks_with_a_deep_male_voice() {
        let bach = voice_for("bach");
        assert_eq!(bach.voice, "Algenib");
        assert!(bach.style.contains("deep") && bach.style.contains("bass"));
        // Every persona voice is one Google lists as male, except the plain assistant.
        for p in ["bach", "widor", "kantor", "builder", "theatre"] {
            assert!(
                ["Algenib", "Algieba", "Schedar", "Charon", "Puck"].contains(&voice_for(p).voice),
                "{p}"
            );
        }
        assert_eq!(voice_for("anyone").voice, "Kore");
    }
}
