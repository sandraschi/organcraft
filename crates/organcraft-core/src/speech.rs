//! Speaking replies aloud through the fleet voice layer, speech-mcp (port 10909), which talks to
//! Google's Gemini 3.8 Flash TTS (and other providers) and plays the audio on this computer.
//! OrganCraft sends text and a voice name; it never holds a Google key itself.

use crate::llm::LlmSettings;
use crate::CoreError;
use serde_json::{json, Value};
use std::time::Duration;

pub const DEFAULT_SERVER: &str = "http://127.0.0.1:10909";

/// The Gemini prebuilt voice for each chat persona (see Google's voice list: Kore firm,
/// Gacrux mature, Algieba smooth, Schedar even, Algenib gravelly, Puck upbeat).
pub fn voice_for(persona: &str) -> &'static str {
    match persona {
        "bach" => "Gacrux",
        "widor" => "Algieba",
        "kantor" => "Schedar",
        "builder" => "Algenib",
        "theatre" => "Puck",
        _ => "Kore",
    }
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

fn server(settings: &LlmSettings) -> String {
    let s = settings.speech_server.trim();
    if s.is_empty() { DEFAULT_SERVER } else { s }
        .trim_end_matches('/')
        .to_owned()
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
    base: &str,
) -> Result<Value, CoreError> {
    let mut resp = resp.map_err(|e| {
        CoreError::Control(format!("speech-mcp is not reachable at {base}: {e}. Start speech-mcp (the fleet voice layer) to hear replies."))
    })?;
    let status = resp.status().as_u16();
    let text = resp
        .body_mut()
        .read_to_string()
        .map_err(|e| CoreError::Control(format!("speech-mcp: {e}")))?;
    let v: Value = serde_json::from_str(&text).unwrap_or_else(|_| json!({ "text": text }));
    if status >= 400 {
        let detail = v["detail"]
            .as_str()
            .map_or_else(|| v.to_string(), str::to_owned);
        return Err(CoreError::Control(format!(
            "speech-mcp said HTTP {status}: {detail}"
        )));
    }
    Ok(v)
}

/// Is speech-mcp there, and which providers does it offer?
pub fn status(settings: &LlmSettings) -> Result<Value, CoreError> {
    let base = server(settings);
    let v = answer(
        // speech-mcp answers in milliseconds once warm, but its first reply can take ~2 s.
        agent(Duration::from_secs(5))
            .get(&format!("{base}/api/v1/health"))
            .call(),
        &base,
    )?;
    Ok(json!({ "server": base, "provider": settings.speech_provider, "health": v }))
}

/// Speak `text` and return when it has been played. Empty text is refused.
pub fn say(settings: &LlmSettings, text: &str, voice: Option<&str>) -> Result<Value, CoreError> {
    let spoken = clean_for_speech(text);
    if spoken.is_empty() {
        return Err(CoreError::BadParams("nothing to say".into()));
    }
    let base = server(settings);
    let voice = voice.unwrap_or_else(|| voice_for(&settings.persona));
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
        &base,
    )?;
    Ok(
        json!({ "spoken_chars": spoken.chars().count(), "voice": voice, "provider": provider, "result": v }),
    )
}

/// Stop whatever speech-mcp is saying.
pub fn stop(settings: &LlmSettings) -> Result<Value, CoreError> {
    let base = server(settings);
    answer(
        agent(Duration::from_secs(3))
            .post(&format!("{base}/api/v1/stop"))
            .send_empty(),
        &base,
    )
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
        assert_eq!(voice_for("bach"), "Gacrux");
        assert_eq!(voice_for("anyone"), "Kore");
        let s = LlmSettings::default();
        assert!(matches!(
            say(&s, "```\nonly code\n```", None),
            Err(CoreError::BadParams(_))
        ));
    }
}
