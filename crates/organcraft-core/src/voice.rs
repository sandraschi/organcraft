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

/// Tools offered in every mode: read-only, plus the two that only make things quieter
/// (`player.stop`, `engine.panic`), so he can stop the organ in a plain conversation too.
pub const TALK_TOOLS: &[&str] = &[
    "craft.status",
    "organ.console",
    "organ.info",
    "player.status",
    "midi.list",
    "midi.info",
    "demo.list",
    "melody.list",
    "registration.presets",
    "registration.preview",
    "music.catalogue",
    "organs.catalogue",
    "temperament.table",
    "organcraft.skill_list",
    "organcraft.skill_read",
    "player.stop",
    "engine.panic",
];

/// The only tools in `TALK_TOOLS` that change something: both make the organ quieter.
pub const TALK_STOP_TOOLS: &[&str] = &["player.stop", "engine.panic"];

/// Tools added in `AmSpieltisch` mode.
pub const PLAY_EXTRA_TOOLS: &[&str] = &[
    "demo.play",
    "melody.play",
    "midi.play",
    "player.pause",
    "player.tempo",
    "registration.apply",
    "stop.set",
    "stop.set_all",
    "coupler.set",
    "tremulant.set",
    "enclosure.set",
    "key.play",
];

/// Halting is always allowed and never asked about, in either mode.
const STOP_RULE: &str =
    "Anhalten ist immer erlaubt: Sagt der Nutzer Stopp, oder klingt etwas falsch, \
     halte sofort an (player_stop oder engine_panic), ohne vorher zu fragen.";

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
    p.push_str("Für Geschichten aus deinem Leben, deinen Stationen, deiner Familie und deinen Werken (etwa den Brandenburgischen Konzerten) lies bei Bedarf das Wissen organcraft-bach-life-and-works mit organcraft_skill_read; bekannte Themen und Motive kannst du mit melody_list nachschlagen und im Modus Am Spieltisch nach einem Ja mit melody_play unmittelbar auf der Orgel anspielen. ");
    p.push_str(&format!("{} {STOP_RULE}\n", mode_rules(mode)));
    p
}

fn mode_rules(mode: VoiceMode) -> &'static str {
    match mode {
        VoiceMode::Gespraech => {
            "GESPRÄCH. Du darfst mit deinen Werkzeugen nachschlagen (Zustand, Stücke, Registrierungen, Wissen), \
             dann beschreiben, erklären und Vorschläge machen, aber du darfst nichts spielen und nichts ändern; \
             in diesem Modus stehen dir nur Werkzeuge zum Nachschlagen und zum Anhalten zur Verfügung."
        }
        VoiceMode::AmSpieltisch => {
            "AM SPIELTISCH. Frage, bevor du etwas spielst oder am Spieltisch änderst, \
             und handle erst nach einem klaren Ja des Nutzers. Ohne dieses Ja bleibst du bei Vorschlägen."
        }
    }
}

/// One German line sent to the model when the mode is switched.
pub fn mode_note(mode: VoiceMode) -> String {
    match mode {
        VoiceMode::Gespraech => "Der Nutzer hat auf Gespräch umgestellt: Du darfst weiterhin mit deinen Werkzeugen nachschlagen, erklären und vorschlagen, aber nichts spielen und nichts ändern. Sagt der Nutzer Stopp, halte sofort an.".to_string(),
        VoiceMode::AmSpieltisch => "Der Nutzer hat auf Am Spieltisch umgestellt: Du darfst spielen und die Registrierung ändern, aber erst nach einem klaren Ja.".to_string(),
    }
}

// ---------------------------------------------------------------------------------------------
// SpeechCraft live client
// ---------------------------------------------------------------------------------------------

/// Every call to SpeechCraft is bounded by this, so a dead or hanging SpeechCraft never freezes us.
const CALL_TIMEOUT: Duration = Duration::from_secs(2);
const NO_ANSWER: &str = "SpeechCraft does not answer";
/// The app name OrganCraft starts sessions under.
const APP: &str = "organcraft";

fn busy_with(owner: &str) -> String {
    format!("SpeechCraft is already talking with {owner}")
}

/// A start SpeechCraft accepted: the session id and the event cursor to poll from. The
/// session is not up yet; its `session started` (or `ended`) event follows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Started {
    pub id: String,
    pub since: u64,
}

/// True when a failed start may have left a conversation of ours running in SpeechCraft
/// (no answer in time, or SpeechCraft says it already talks with OrganCraft): then the window
/// offers to end it.
pub fn offers_cleanup(err: &str) -> bool {
    err == NO_ANSWER || err == busy_with(APP)
}

/// Starts and controls the live voice session that SpeechCraft runs, over local HTTP.
#[derive(Clone)]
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
            409 => Err(match v["owner"].as_str() {
                Some(owner) => busy_with(owner),
                None => v["error"].as_str().map_or_else(
                    || format!("SpeechCraft meldet HTTP {status}"),
                    str::to_owned,
                ),
            }),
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

    /// Ask SpeechCraft to start a session. It answers at once (202; 200 from older versions)
    /// and connects afterwards, so this stays within the 2 s bound.
    pub fn start(
        &self,
        tool_port: u16,
        state: &str,
        mode: VoiceMode,
        audio: AudioMode,
    ) -> Result<Started, String> {
        let body = json!({
            "app": APP,
            "system_instruction": voice_system_prompt(state, mode),
            "voice": "Algenib",
            "tools": voice_tools(),
            "tool_port": tool_port,
            "allowed_tools": allowed_names(mode),
            "audio_mode": audio,
        });
        let v = self.call_ok("/api/v1/live/start", Some(&body))?;
        let id = v["session_id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| "SpeechCraft lieferte keine Sitzung".to_string())?;
        Ok(Started {
            id,
            since: v["since"].as_u64().unwrap_or(0),
        })
    }

    /// SpeechCraft's live status object.
    pub fn status(&self) -> Result<Value, String> {
        self.call_ok("/api/v1/live/status", None)
    }

    /// End SpeechCraft's running session only if OrganCraft owns it; true when one was ended.
    pub fn stop_if_ours(&self) -> Result<bool, String> {
        let st = self.status()?;
        if st["active"] == true && st["app"] == APP {
            self.stop();
            Ok(true)
        } else {
            Ok(false)
        }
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

// ---------------------------------------------------------------------------------------------
// The running session, as OrganCraft sees it
// ---------------------------------------------------------------------------------------------

/// A live voice session OrganCraft has started: what the commands and the window show.
pub struct VoiceSession {
    pub id: String,
    pub mode: VoiceMode,
    pub audio: AudioMode,
    /// Event cursor for `LiveClient::events`.
    pub since: u64,
    /// The last gate state sent to SpeechCraft (the organ sounding).
    organ_sounding: bool,
    /// Gate changes go to one worker thread, so calls stay in order and the caller never waits.
    gate_tx: Option<std::sync::mpsc::Sender<bool>>,
    #[cfg(test)]
    gate_worker: Option<std::thread::JoinHandle<()>>,
}

impl VoiceSession {
    pub fn new(id: String, mode: VoiceMode, audio: AudioMode) -> Self {
        Self {
            id,
            mode,
            audio,
            since: 0,
            organ_sounding: false,
            gate_tx: None,
            #[cfg(test)]
            gate_worker: None,
        }
    }

    /// Tell SpeechCraft whether the organ is sounding, only when that changed. Never blocks:
    /// the HTTP call runs on a worker thread, the local state is updated at once.
    pub fn sync_gate(&mut self, client: &LiveClient, sounding: bool) {
        if sounding == self.organ_sounding {
            return;
        }
        self.organ_sounding = sounding;
        if self.gate_tx.is_none() {
            let (tx, rx) = std::sync::mpsc::channel::<bool>();
            let c = client.clone();
            let handle = std::thread::spawn(move || {
                for s in rx {
                    c.gate(s);
                }
            });
            self.gate_tx = Some(tx);
            #[cfg(test)]
            {
                self.gate_worker = Some(handle);
            }
            #[cfg(not(test))]
            drop(handle);
        }
        if let Some(tx) = &self.gate_tx {
            let _ = tx.send(sounding);
        }
    }

    /// Test only: wait until every queued gate call has been made.
    #[cfg(test)]
    pub(crate) fn flush_gate(&mut self) {
        self.gate_tx = None;
        if let Some(h) = self.gate_worker.take() {
            let _ = h.join();
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::bus::catalog;

    #[test]
    fn every_voice_tool_exists_in_the_catalog() {
        for id in TALK_TOOLS.iter().chain(PLAY_EXTRA_TOOLS) {
            assert!(catalog().iter().any(|c| c.id == *id), "missing {id}");
        }
    }

    #[test]
    fn talk_tools_are_read_only_except_the_two_that_stop() {
        for id in TALK_TOOLS {
            let spec = catalog().iter().find(|c| c.id == *id).unwrap();
            if TALK_STOP_TOOLS.contains(id) {
                continue;
            }
            assert!(spec.read_only(), "{id} changes something");
        }
        for id in TALK_STOP_TOOLS {
            assert!(TALK_TOOLS.contains(id), "{id} not offered in Gespraech");
            assert!(!PLAY_EXTRA_TOOLS.contains(id), "{id} listed twice");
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
        assert_eq!(talk.len(), 17);
        assert_eq!(PLAY_EXTRA_TOOLS.len(), 12);
        for id in PLAY_EXTRA_TOOLS {
            assert!(!talk.contains(&crate::chat::tool_name(id)));
        }
        assert_eq!(allowed_names(VoiceMode::AmSpieltisch).len(), 29);
        assert_eq!(voice_tools().len(), 29);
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
        assert!(
            g.contains("halte sofort an"),
            "stopping is allowed in Gespraech too"
        );
        assert!(mode_note(VoiceMode::Gespraech).contains("halte sofort an"));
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

    pub(crate) type Seen = Arc<Mutex<Vec<(String, Value)>>>;

    /// Fake SpeechCraft: records (request line, json body); answers `status`/`body`, or never answers.
    pub(crate) fn fake(status: u16, body: &str, hang: bool) -> (String, Seen) {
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
        let (base, seen) = fake(
            202,
            r#"{"success":true,"session_id":"s1","since":41}"#,
            false,
        );
        let started = LiveClient::new(&base)
            .start(4242, "state", VoiceMode::Gespraech, AudioMode::Speaker)
            .unwrap();
        assert_eq!(
            started,
            Started {
                id: "s1".into(),
                since: 41
            }
        );
        let seen = seen.lock().unwrap();
        let (line, b) = &seen[0];
        assert!(line.starts_with("POST /api/v1/live/start"));
        assert_eq!(b["app"], "organcraft");
        assert_eq!(b["tool_port"], 4242);
        assert_eq!(b["voice"], "Algenib");
        assert_eq!(b["audio_mode"], "speaker");
        assert_eq!(b["tools"].as_array().unwrap().len(), 29);
        assert_eq!(b["allowed_tools"].as_array().unwrap().len(), 17);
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
        assert_eq!(e, "SpeechCraft is already talking with smbcraft");
    }

    #[test]
    fn start_200_from_an_older_speechcraft_still_works() {
        let (base, _) = fake(200, r#"{"success":true,"session_id":"s2"}"#, false);
        let started = LiveClient::new(&base)
            .start(1, "s", VoiceMode::Gespraech, AudioMode::Speaker)
            .unwrap();
        assert_eq!(started.id, "s2");
        assert_eq!(started.since, 0);
    }

    #[test]
    fn cleanup_is_offered_only_when_our_own_session_may_still_run() {
        assert!(offers_cleanup("SpeechCraft does not answer"));
        assert!(offers_cleanup(
            "SpeechCraft is already talking with organcraft"
        ));
        assert!(!offers_cleanup(
            "SpeechCraft is already talking with smbcraft"
        ));
        assert!(!offers_cleanup("kein Schluessel"));
    }

    #[test]
    fn stop_if_ours_leaves_another_apps_session_alone() {
        let (base, seen) = fake(200, r#"{"active":true,"app":"smbcraft"}"#, false);
        assert!(!LiveClient::new(&base).stop_if_ours().unwrap());
        let seen = seen.lock().unwrap();
        assert!(seen.iter().all(|(l, _)| !l.contains("/live/stop")));
    }

    #[test]
    fn stop_if_ours_stops_an_organcraft_session() {
        let (base, seen) = fake(200, r#"{"active":true,"app":"organcraft"}"#, false);
        assert!(LiveClient::new(&base).stop_if_ours().unwrap());
        let seen = seen.lock().unwrap();
        assert!(seen
            .iter()
            .any(|(l, _)| l.starts_with("POST /api/v1/live/stop")));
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
    fn update_conflict_without_owner_shows_the_server_error() {
        let (base, _) = fake(
            409,
            r#"{"success":false,"error":"keine Sitzung aktiv"}"#,
            false,
        );
        let e = LiveClient::new(&base)
            .set_mode(VoiceMode::AmSpieltisch)
            .unwrap_err();
        assert_eq!(e, "keine Sitzung aktiv");
    }

    #[test]
    fn sync_gate_posts_only_on_a_change_and_does_not_block() {
        let (base, seen) = fake(200, r#"{"success":true}"#, false);
        let c = LiveClient::new(&base);
        let mut v = VoiceSession::new("s1".into(), VoiceMode::Gespraech, AudioMode::Speaker);
        v.sync_gate(&c, false);
        v.sync_gate(&c, true);
        v.sync_gate(&c, true);
        v.flush_gate();
        {
            let seen = seen.lock().unwrap();
            assert_eq!(seen.len(), 1);
            assert!(seen[0].0.starts_with("POST /api/v1/live/gate"));
            assert_eq!(seen[0].1["external_sound"], true);
        }
        v.sync_gate(&c, false);
        v.sync_gate(&c, false);
        v.flush_gate();
        let seen = seen.lock().unwrap();
        assert_eq!(seen.len(), 2);
        assert_eq!(seen[1].1["external_sound"], false);
    }

    #[test]
    fn sync_gate_returns_at_once_against_a_hanging_server() {
        let (base, _) = fake(200, "{}", true);
        let c = LiveClient::new(&base);
        let mut v = VoiceSession::new("s1".into(), VoiceMode::Gespraech, AudioMode::Speaker);
        let t = Instant::now();
        v.sync_gate(&c, true);
        v.sync_gate(&c, false);
        assert!(
            t.elapsed() < Duration::from_millis(200),
            "{:?}",
            t.elapsed()
        );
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
        assert_eq!(b["allowed_tools"].as_array().unwrap().len(), 29);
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
        assert_eq!(e, "SpeechCraft does not answer");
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
        assert_eq!(c.events(0).unwrap_err(), "SpeechCraft does not answer");
        assert!(t.elapsed() < Duration::from_millis(2500));
        let t = Instant::now();
        c.talk(false);
        assert!(t.elapsed() < Duration::from_millis(2500));
    }
}
