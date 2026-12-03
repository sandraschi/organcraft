//! Voice tool lists and the spoken prompt for talking to the Bach persona.
//!
//! SpeechCraft runs the live session; OrganCraft supplies the persona prompt and the tools
//! allowed per mode. Only a small, safe subset of the command catalog is ever offered by voice.

use crate::bus::catalog;
use crate::chat::{system_prompt_with, tool_name};
use crate::speech::voice_for;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::time::Duration;

/// What the voice session may do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    /// Talking only: read-only tools.
    Gespraech,
    /// At the console: he may also play and change the registration, after a clear yes.
    AmSpieltisch,
}

/// Where the sound goes; decides whether the microphone is gated while he speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioMode {
    Speaker,
    Headphones,
}

/// Read-only tools offered in every mode.
pub const TALK_TOOLS: &[&str] = &[
    "craft.status",
    "organ.console",
    "organ.info",
    "player.status",
    "midi.list",
    "midi.info",
    "demo.list",
    "registration.presets",
    "registration.preview",
    "music.catalogue",
    "organs.catalogue",
    "temperament.table",
    "organcraft.skill_list",
    "organcraft.skill_read",
];

/// Tools added in `AmSpieltisch` mode.
pub const PLAY_EXTRA_TOOLS: &[&str] = &[
    "demo.play",
    "midi.play",
    "player.stop",
    "player.pause",
    "player.tempo",
    "registration.apply",
    "stop.set",
    "stop.set_all",
    "coupler.set",
    "tremulant.set",
    "enclosure.set",
    "key.play",
    "engine.panic",
];

fn ids_for(mode: VoiceMode) -> Vec<&'static str> {
    let mut ids: Vec<&'static str> = TALK_TOOLS.to_vec();
    if mode == VoiceMode::AmSpieltisch {
        ids.extend_from_slice(PLAY_EXTRA_TOOLS);
    }
    ids
}

/// Every voice tool (TALK plus PLAY) as `{name, command, description, parameters}`.
pub fn voice_tools() -> Vec<Value> {
    ids_for(VoiceMode::AmSpieltisch)
        .into_iter()
        .filter_map(|id| catalog().iter().find(|c| c.id == id))
        .map(|c| {
            let note = if c.read_only() {
                "read-only"
            } else {
                "changes something"
            };
            json!({
                "name": tool_name(c.id),
                "command": c.id,
                "description": format!("{} ({note})", c.label),
                "parameters": c.input_schema(),
            })
        })
        .collect()
}

/// Tool names the model may call in `mode`.
pub fn allowed_names(mode: VoiceMode) -> Vec<String> {
    ids_for(mode).into_iter().map(tool_name).collect()
}

/// The persona prompt plus a German addendum for spoken conversation.
pub fn voice_system_prompt(state: &str, mode: VoiceMode) -> String {
    let style = voice_for("bach").style;
    let mut p = system_prompt_with(state, "bach");
    p.push_str("\n\n");
    p.push_str("SPRECHMODUS. Du sprichst jetzt mit dem Nutzer, du schreibst nicht. ");
    p.push_str("Sprich in der Sprache deiner Zeit, im frühen achtzehnten Jahrhundert, also in altem Deutsch im Kanzleistil, ");
    p.push_str("und bleibe dabei, es sei denn, der Nutzer bittet dich, die Sprache zu wechseln. ");
    p.push_str("Sprich niemals Listen, Aufzählungszeichen, Überschriften oder Markup aus; sprich in ganzen Sätzen. ");
    p.push_str("Antworte in zwei oder drei Sätzen, außer der Nutzer verlangt ausdrücklich mehr. ");
    p.push_str(&format!(
        "Deine Stimme ist tief, ruhig und unhastig (Vorgabe: {style}). "
    ));
    p.push_str("Bevor du ein Werkzeug aufrufst, das lange dauert, sage ein kurzes Wort, etwa dass du es gleich tust. ");
    p.push_str(&format!("{}\n", mode_rules(mode)));
    p
}

fn mode_rules(mode: VoiceMode) -> &'static str {
    match mode {
        VoiceMode::Gespraech => {
            "GESPRÄCH. Du darfst mit deinen Werkzeugen nachschlagen (Zustand, Stücke, Registrierungen, Wissen), \
             dann beschreiben, erklären und Vorschläge machen, aber du darfst nichts spielen und nichts ändern; \
             in diesem Modus stehen dir nur Werkzeuge zum Nachschlagen zur Verfügung."
        }
        VoiceMode::AmSpieltisch => {
            "AM SPIELTISCH. Frage, bevor du etwas spielst oder am Spieltisch änderst, \
             und handle erst nach einem klaren Ja des Nutzers. Ohne dieses Ja bleibst du bei Vorschlägen. \
             Anhalten ist davon ausgenommen: Sagt der Nutzer Stopp, oder klingt etwas falsch, \
             halte sofort an (player_stop oder engine_panic), ohne vorher zu fragen."
        }
    }
}

/// One German line sent to the model when the mode is switched.
pub fn mode_note(mode: VoiceMode) -> String {
    match mode {
        VoiceMode::Gespraech => "Der Nutzer hat auf Gespräch umgestellt: Du darfst weiterhin mit deinen Werkzeugen nachschlagen, erklären und vorschlagen, aber nichts spielen und nichts ändern.".to_string(),
        VoiceMode::AmSpieltisch => "Der Nutzer hat auf Am Spieltisch umgestellt: Du darfst spielen und die Registrierung ändern, aber erst nach einem klaren Ja.".to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// SpeechCraft live client
// ---------------------------------------------------------------------------------------------

/// Every call to SpeechCraft is bounded by this, so a dead or hanging SpeechCraft never freezes us.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
const NO_ANSWER: &str = "SpeechCraft antwortet nicht";

/// Starts and controls the live voice session that SpeechCraft runs, over local HTTP.
pub struct LiveClient {
    base: String,
}

impl LiveClient {
    pub fn new(base: &str) -> Self {
        Self {
            base: base.trim_end_matches('/').to_string(),
        }
    }

    fn agent() -> ureq::Agent {
        ureq::Agent::config_builder()
            .timeout_global(Some(CALL_TIMEOUT))
            .http_status_as_error(false)
            .build()
            .into()
    }

    /// One bounded call; `Ok((status, json))` for any HTTP answer, `Err` when nothing answers.
    fn call(&self, path: &str, body: Option<&Value>) -> Result<(u16, Value), String> {
        let url = format!("{}{path}", self.base);
        let agent = Self::agent();
        let resp = match body {
            Some(b) => agent.post(&url).send_json(b),
            None => agent.get(&url).call(),
        };
        let mut resp = resp.map_err(|_| NO_ANSWER.to_string())?;
        let status = resp.status().as_u16();
        let text = resp
            .body_mut()
            .read_to_string()
            .map_err(|_| NO_ANSWER.to_string())?;
        Ok((status, serde_json::from_str(&text).unwrap_or(Value::Null)))
    }

    /// Like `call`, but maps HTTP errors to the short German messages shown to the user.
    fn call_ok(&self, path: &str, body: Option<&Value>) -> Result<Value, String> {
        let (status, v) = self.call(path, body)?;
        match status {
            200..=299 => Ok(v),
            409 => Err(format!(
                "SpeechCraft spricht schon mit {}",
                v["owner"].as_str().unwrap_or("einer anderen App")
            )),
            _ => Err(v["error"].as_str().map_or_else(
                || format!("SpeechCraft meldet HTTP {status}"),
                str::to_owned,
            )),
        }
    }

    /// True when SpeechCraft answers within 2 s and supports live sessions.
    pub fn available(&self) -> bool {
        self.call("/api/v1/health", None).is_ok_and(|(status, v)| {
            status == 200
                && v["endpoints"]
                    .as_array()
                    .is_some_and(|e| e.iter().any(|x| x == "/api/v1/live/start"))
        })
    }

    /// Start a session; returns the session id.
    pub fn start(
        &self,
        tool_port: u16,
        state: &str,
        mode: VoiceMode,
        audio: AudioMode,
    ) -> Result<String, String> {
        let body = json!({
            "app": "organcraft",
            "system_instruction": voice_system_prompt(state, mode),
            "voice": "Algenib",
            "tools": voice_tools(),
            "tool_port": tool_port,
            "allowed_tools": allowed_names(mode),
            "audio_mode": audio,
        });
        let v = self.call_ok("/api/v1/live/start", Some(&body))?;
        v["session_id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "SpeechCraft lieferte keine Sitzung".to_string())
    }

    /// Fire and forget.
    pub fn stop(&self) {
        let _ = self.call("/api/v1/live/stop", Some(&json!({})));
    }

    /// Switch the allowed tool set and tell the model about it.
    pub fn set_mode(&self, mode: VoiceMode) -> Result<(), String> {
        let body = json!({ "allowed_tools": allowed_names(mode), "note": mode_note(mode) });
        self.call_ok("/api/v1/live/update", Some(&body)).map(drop)
    }

    pub fn set_audio(&self, audio: AudioMode) -> Result<(), String> {
        let body = json!({ "audio_mode": audio });
        self.call_ok("/api/v1/live/update", Some(&body)).map(drop)
    }

    /// Push to talk; fire and forget.
    pub fn talk(&self, down: bool) {
        let _ = self.call("/api/v1/live/talk", Some(&json!({ "down": down })));
    }

    /// Tell SpeechCraft that other sound is playing (mic gate); fire and forget.
    pub fn gate(&self, external_sound: bool) {
        let _ = self.call(
            "/api/v1/live/gate",
            Some(&json!({ "external_sound": external_sound })),
        );
    }

    /// Events after `since`: (events, next cursor, status).
    pub fn events(&self, since: u64) -> Result<(Vec<Value>, u64, Value), String> {
        let v = self.call_ok(&format!("/api/v1/live/events?since={since}"), None)?;
        let events = v["events"].as_array().cloned().unwrap_or_default();
        let next = v["next"].as_u64().unwrap_or(since);
        Ok((events, next, v["status"].clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::catalog;

    #[test]
    fn every_voice_tool_exists_in_the_catalog() {
        for id in TALK_TOOLS.iter().chain(PLAY_EXTRA_TOOLS) {
            assert!(catalog().iter().any(|c| c.id == *id), "missing {id}");
        }
    }

    #[test]
    fn talk_tools_are_all_read_only() {
        for id in TALK_TOOLS {
            let spec = catalog().iter().find(|c| c.id == *id).unwrap();
            assert!(spec.read_only(), "{id} changes something");
        }
    }

    #[test]
    fn dangerous_commands_are_never_offered() {
        for id in [
            "midi.delete",
            "midi.import",
            "midi.update",
            "music.download",
            "music.refresh",
            "capture.record_start",
            "sampleset.create",
            "llm.select",
            "speech.say",
            "organ.load",
            "engine.gain",
            "key.press",
        ] {
            assert!(
                voice_tools().iter().all(|t| t["command"] != id),
                "{id} offered"
            );
        }
    }

    #[test]
    fn allowed_names_follow_the_mode() {
        let talk = allowed_names(VoiceMode::Gespraech);
        assert_eq!(talk.len(), 14);
        for id in PLAY_EXTRA_TOOLS {
            assert!(!talk.contains(&crate::chat::tool_name(id)));
        }
        assert_eq!(allowed_names(VoiceMode::AmSpieltisch).len(), 27);
        assert_eq!(voice_tools().len(), 27);
    }

    #[test]
    fn voice_prompt_is_bach_spoken_and_mode_aware() {
        let p = voice_system_prompt("x", VoiceMode::AmSpieltisch);
        assert!(p.contains("Kanzleistil"));
        assert!(p.contains("zwei oder drei"));
        assert!(p.contains("erst nach einem klaren Ja"));
        assert!(p.contains("halte sofort an"));
        assert!(!p.contains('\u{2014}'));
        let g = voice_system_prompt("x", VoiceMode::Gespraech);
        assert!(!g.contains("erst nach einem klaren Ja"));
        assert!(g.contains("mit deinen Werkzeugen nachschlagen"));
        assert!(mode_note(VoiceMode::Gespraech).contains("nachschlagen"));
        assert!(!g.contains('\u{2014}'));
        assert!(!mode_note(VoiceMode::Gespraech).contains('\u{2014}'));
    }

    #[test]
    fn modes_use_the_wire_names() {
        assert_eq!(
            serde_json::to_value(VoiceMode::AmSpieltisch).unwrap(),
            "am_spieltisch"
        );
        assert_eq!(
            serde_json::to_value(VoiceMode::Gespraech).unwrap(),
            "gespraech"
        );
        assert_eq!(
            serde_json::to_value(AudioMode::Headphones).unwrap(),
            "headphones"
        );
    }

    // ---- client tests against a fake HTTP server ----

    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::sync::{Arc, Mutex};
    use std::time::Instant;

    type Seen = Arc<Mutex<Vec<(String, Value)>>>;

    /// Fake SpeechCraft: records (request line, json body); answers `status`/`body`, or never answers.
    fn fake(status: u16, body: &str, hang: bool) -> (String, Seen) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", listener.local_addr().unwrap());
        let seen: Seen = Arc::default();
        let (log, body) = (seen.clone(), body.to_string());
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut s = stream.unwrap();
                let mut buf = Vec::new();
                let mut chunk = [0u8; 4096];
                let head_end = loop {
                    let n = s.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break buf.len();
                    }
                    buf.extend_from_slice(&chunk[..n]);
                    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        break i + 4;
                    }
                };
                let head = String::from_utf8_lossy(&buf[..head_end]).to_string();
                let len = head
                    .lines()
                    .find_map(|l| {
                        l.to_ascii_lowercase()
                            .strip_prefix("content-length:")
                            .map(|v| v.trim().parse::<usize>().unwrap_or(0))
                    })
                    .unwrap_or(0);
                while buf.len() < head_end + len {
                    let n = s.read(&mut chunk).unwrap_or(0);
                    if n == 0 {
                        break;
                    }
                    buf.extend_from_slice(&chunk[..n]);
                }
                let req_body = serde_json::from_slice(&buf[head_end..]).unwrap_or(Value::Null);
                let line = head.lines().next().unwrap_or("").to_string();
                log.lock().unwrap().push((line, req_body));
                if hang {
                    std::thread::sleep(Duration::from_secs(30));
                    continue;
                }
                let resp = format!(
                    "HTTP/1.1 {status} X\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        (base, seen)
    }

    #[test]
    fn start_posts_session_parameters() {
        let (base, seen) = fake(200, r#"{"success":true,"session_id":"s1"}"#, false);
        let id = LiveClient::new(&base)
            .start(4242, "state", VoiceMode::Gespraech, AudioMode::Speaker)
            .unwrap();
        assert_eq!(id, "s1");
        let seen = seen.lock().unwrap();
        let (line, b) = &seen[0];
        assert!(line.starts_with("POST /api/v1/live/start"));
        assert_eq!(b["app"], "organcraft");
        assert_eq!(b["tool_port"], 4242);
        assert_eq!(b["voice"], "Algenib");
        assert_eq!(b["audio_mode"], "speaker");
        assert_eq!(b["tools"].as_array().unwrap().len(), 27);
        assert_eq!(b["allowed_tools"].as_array().unwrap().len(), 14);
        assert!(!b["system_instruction"].as_str().unwrap().is_empty());
    }

    #[test]
    fn start_conflict_names_the_owner() {
        let (base, _) = fake(
            409,
            r#"{"success":false,"error":"busy","owner":"smbcraft"}"#,
            false,
        );
        let e = LiveClient::new(&base)
            .start(1, "s", VoiceMode::Gespraech, AudioMode::Headphones)
            .unwrap_err();
        assert_eq!(e, "SpeechCraft spricht schon mit smbcraft");
    }

    #[test]
    fn start_503_shows_the_server_error() {
        let (base, _) = fake(503, r#"{"success":false,"error":"kein Schluessel"}"#, false);
        let e = LiveClient::new(&base)
            .start(1, "s", VoiceMode::Gespraech, AudioMode::Speaker)
            .unwrap_err();
        assert_eq!(e, "kein Schluessel");
    }

    #[test]
    fn set_mode_sends_allowed_tools_and_note() {
        let (base, seen) = fake(200, r#"{"success":true}"#, false);
        LiveClient::new(&base)
            .set_mode(VoiceMode::AmSpieltisch)
            .unwrap();
        let seen = seen.lock().unwrap();
        let (line, b) = &seen[0];
        assert!(line.starts_with("POST /api/v1/live/update"));
        assert_eq!(b["allowed_tools"].as_array().unwrap().len(), 27);
        assert!(!b["note"].as_str().unwrap().is_empty());
    }

    #[test]
    fn set_audio_and_fire_and_forget_calls_hit_their_routes() {
        let (base, seen) = fake(200, r#"{"success":true,"stopped":true}"#, false);
        let c = LiveClient::new(&base);
        c.set_audio(AudioMode::Headphones).unwrap();
        c.talk(true);
        c.gate(true);
        c.stop();
        let seen = seen.lock().unwrap();
        assert_eq!(seen[0].1["audio_mode"], "headphones");
        assert!(seen[1].0.starts_with("POST /api/v1/live/talk"));
        assert_eq!(seen[1].1["down"], true);
        assert!(seen[2].0.starts_with("POST /api/v1/live/gate"));
        assert_eq!(seen[2].1["external_sound"], true);
        assert!(seen[3].0.starts_with("POST /api/v1/live/stop"));
    }

    #[test]
    fn events_parses_events_next_and_status() {
        let (base, seen) = fake(
            200,
            r#"{"events":[{"seq":3,"kind":"text","data":"x"}],"next":4,"status":{"active":true}}"#,
            false,
        );
        let (ev, next, status) = LiveClient::new(&base).events(3).unwrap();
        assert_eq!(ev.len(), 1);
        assert_eq!(next, 4);
        assert_eq!(status["active"], true);
        assert!(seen.lock().unwrap()[0]
            .0
            .starts_with("GET /api/v1/live/events?since=3"));
    }

    #[test]
    fn available_needs_the_live_endpoint() {
        let (base, _) = fake(
            200,
            r#"{"endpoints":["/api/v1/health","/api/v1/live/start"]}"#,
            false,
        );
        assert!(LiveClient::new(&base).available());
        let (base, _) = fake(200, r#"{"endpoints":["/api/v1/health"]}"#, false);
        assert!(!LiveClient::new(&base).available());
    }

    #[test]
    fn a_hanging_server_times_out_within_two_and_a_half_seconds() {
        let (base, _) = fake(200, "{}", true);
        let t = Instant::now();
        let e = LiveClient::new(&base).events(0).unwrap_err();
        assert!(
            t.elapsed() < Duration::from_millis(2500),
            "{:?}",
            t.elapsed()
        );
        assert_eq!(e, "SpeechCraft antwortet nicht");
    }

    #[test]
    fn a_dead_port_is_unavailable_quickly() {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        drop(l);
        let c = LiveClient::new(&base);
        let t = Instant::now();
        assert!(!c.available());
        assert!(t.elapsed() < Duration::from_millis(2500));
        let t = Instant::now();
        assert_eq!(c.events(0).unwrap_err(), "SpeechCraft antwortet nicht");
        assert!(t.elapsed() < Duration::from_millis(2500));
        let t = Instant::now();
        c.talk(false);
        assert!(t.elapsed() < Duration::from_millis(2500));
    }
}
