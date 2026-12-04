# Talk to Johann Sebastian Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Spoken real-time conversation with the Bach persona in OrganCraft, through generic Gemini Live voice sessions in SpeechCraft.

**Architecture:** Part A gives SpeechCraft a `live` module (protocol, gating, tool relay, event log, session engine) and `/api/v1/live/*` routes on its serve port; it owns mic, speaker, key and the Gemini WebSocket, and relays tool calls to an app's control port as JSON lines. Part B gives OrganCraft a `voice` module (tool lists per mode, voice prompt, SpeechCraft client), `voice.*` catalog commands, gating hooks and the chat dock voice panel. Part A ships and is testable on its own.

**Tech Stack:** Rust 2021; SpeechCraft: tiny_http 0.12, tungstenite 0.30 (feature `rustls-tls-webpki-roots`), cpal 0.15 (existing), base64 0.22, serde_json; OrganCraft: ureq 3, egui 0.37, existing control port and catalog.

**Spec:** `organcraft/docs/superpowers/specs/2026-12-03-talk-to-bach-design.md`

## Global Constraints

- LF line endings in every file; no em dash character anywhere (code, docs, commits).
- One trunk (`main`); commit through the repo's hooks; push after each task.
- Live endpoint: `wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key=<key>` (v1beta; v1 returns HTTP 404).
- Model `gemini-4-live`; voice `Algenib`; no `thinkingConfig` sent by default.
- Mic to model: 16-bit PCM, 16 kHz mono, 100 ms chunks (1600 samples), mime `audio/pcm;rate=16000`. Model to speaker: 16-bit PCM 24 kHz mono.
- Speaker-mode gate tail: 300 ms after his audio finishes playing.
- Tool relay timeout: 30 s. Disallowed tool reply text: `In diesem Modus nicht erlaubt`.
- The Gemini key comes only from SpeechCraft's existing `speak::api_key()` path (Credential Manager, then `GOOGLE_API_KEY`, then `GEMINI_API_KEY`) and is never logged or returned. OrganCraft never holds a Google key.
- All listeners and clients use 127.0.0.1 only.
- egui: high contrast, no light grey text on white, Ctrl+wheel zoom keeps working; every new window action goes in `actions.rs`.
- Tool lists (catalog ids), exact:
  - Gespraech: `craft.status, organ.console, organ.info, player.status, midi.list, midi.info, demo.list, registration.presets, registration.preview, music.catalogue, organs.catalogue, temperament.table, organcraft.skill_list, organcraft.skill_read`
  - Am Spieltisch adds: `demo.play, midi.play, player.stop, player.pause, player.tempo, registration.apply, stop.set, stop.set_all, coupler.set, tremulant.set, enclosure.set, key.play, engine.panic`
  - Every other catalog command is never offered over voice.

## Review Focus

- SpeechCraft not running, or killed mid-session: OrganCraft must not freeze; every call to it times out within 2 s and the dock shows "SpeechCraft antwortet nicht". Test in Task 9.
- OrganCraft closed or crashed mid-session: the next relay gets connection refused; SpeechCraft ends the session, releases mic and speaker, logs an `error` event. Test in Task 3 and Task 6.
- Mode switched to Gespraech while the model still calls a play tool (late call after the switch): refused without reaching the app. Test in Task 3.
- `goAway` or connection close at the session limit: reconnect with the latest resumption handle, keeping tools, allowed set, audio mode and gate state. Test in Task 6.
- A second app (or second OrganCraft window) starting a session while one runs: refused with HTTP 409 naming the owner app; the running session is untouched. Test in Task 7.

---

## Part A: SpeechCraft (repo `D:\Dev\repos\speechcraft`)

### Task 1: Live protocol messages

**Files:**
- Create: `crates/speechcraft-core/src/live/mod.rs`, `crates/speechcraft-core/src/live/proto.rs`
- Modify: `crates/speechcraft-core/src/lib.rs` (add `pub mod live;`)
- Create fixtures: `crates/speechcraft-core/tests/fixtures/live/{setup_complete,audio_and_transcript,tool_call,interrupted,turn_complete,resumption_update,go_away}.json`
- Create: `scripts/record_live_fixtures.py` (one-off recorder, uses speech-mcp's venv)
- Test: `crates/speechcraft-core/tests/live_proto_tests.rs`

**Interfaces:**
- Produces:
  - `pub struct LiveTool { pub name: String, pub command: String, pub description: String, pub parameters: serde_json::Value }` (serde Deserialize/Serialize/Clone)
  - `#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)] #[serde(rename_all = "lowercase")] pub enum AudioMode { Speaker, Headphones }`
  - `pub struct LiveConfig { pub app: String, pub model: String, pub voice: String, pub system_instruction: String, pub tools: Vec<LiveTool> }`
  - `pub fn endpoint_url(key: &str) -> String`
  - `pub fn setup_message(cfg: &LiveConfig, resume_handle: Option<&str>) -> Value`
  - `pub fn audio_message(pcm16: &[i16]) -> Value`
  - `pub fn text_message(text: &str) -> Value`
  - `pub fn tool_response_message(id: &str, name: &str, response: Value) -> Value`
  - `pub struct ToolCall { pub id: String, pub name: String, pub args: Value }`
  - `pub enum ServerEvent { SetupComplete, Audio(Vec<i16>), InputTranscript(String), OutputTranscript(String), Interrupted, TurnComplete, ToolCalls(Vec<ToolCall>), Resumption(String), GoAway, Other }`
  - `pub fn parse_server(text: &str) -> Vec<ServerEvent>`

- [ ] **Step 1: Record real server messages as fixtures.** Write `scripts/record_live_fixtures.py`: raw `websockets` connection to the endpoint (key from speech-mcp `.env`), setup with one function declaration `organ_console` and `sessionResumption: {}`, send the text "Was ist geladen? Benutze das Werkzeug.", answer the tool call with `{"organ": "Pitea"}`, save one example of each message kind named above (strip nothing but the key). Run it with `D:\Dev\repos\speech-mcp\.venv\Scripts\python.exe scripts\record_live_fixtures.py`. Expected: seven JSON files written; `go_away.json` may be absent if the server sends none in the run; then hand-write it from the API docs shape `{"goAway": {"timeLeft": "5s"}}` and say so in a comment file `fixtures/live/README.md`.

- [ ] **Step 2: Write the failing tests**

```rust
#[test] fn endpoint_is_v1beta() {
    let u = endpoint_url("K");
    assert!(u.starts_with("wss://generativelanguage.googleapis.com/ws/google.ai.generativelanguage.v1beta.GenerativeService.BidiGenerateContent?key="));
    assert!(u.ends_with("key=K"));
}
#[test] fn setup_carries_model_voice_tools_and_transcription() {
    let cfg = LiveConfig { app: "t".into(), model: "gemini-4-live".into(), voice: "Algenib".into(),
        system_instruction: "S".into(), tools: vec![LiveTool { name: "organ_console".into(), command: "organ.console".into(),
        description: "d".into(), parameters: json!({"type":"object","properties":{}}) }] };
    let m = setup_message(&cfg, None);
    assert_eq!(m["setup"]["model"], "models/gemini-4-live");
    assert_eq!(m["setup"]["generationConfig"]["speechConfig"]["voiceConfig"]["prebuiltVoiceConfig"]["voiceName"], "Algenib");
    assert_eq!(m["setup"]["generationConfig"]["responseModalities"][0], "AUDIO");
    assert_eq!(m["setup"]["tools"][0]["functionDeclarations"][0]["name"], "organ_console");
    assert!(m["setup"]["tools"][0]["functionDeclarations"][0].get("command").is_none());
    assert!(m["setup"]["inputAudioTranscription"].is_object() && m["setup"]["outputAudioTranscription"].is_object());
    assert!(m["setup"]["generationConfig"].get("thinkingConfig").is_none());
    assert!(m["setup"]["sessionResumption"].is_object());
    assert_eq!(setup_message(&cfg, Some("H"))["setup"]["sessionResumption"]["handle"], "H");
}
#[test] fn audio_message_is_base64_le_pcm16_at_16k() {
    let m = audio_message(&[1, -2]);
    assert_eq!(m["realtimeInput"]["audio"]["mimeType"], "audio/pcm;rate=16000");
    assert_eq!(m["realtimeInput"]["audio"]["data"], "AQD+/w==");
}
#[test] fn tool_response_shape() {
    let m = tool_response_message("i1", "organ_console", json!({"ok":true}));
    assert_eq!(m["toolResponse"]["functionResponses"][0]["id"], "i1");
    assert_eq!(m["toolResponse"]["functionResponses"][0]["response"]["ok"], true);
}
#[test] fn parses_every_recorded_fixture() { /* load each fixture, assert parse_server yields the matching variant:
    setup_complete -> SetupComplete; audio_and_transcript -> Audio(non-empty) and OutputTranscript;
    tool_call -> ToolCalls(vec with name "organ_console" and non-empty id); interrupted -> Interrupted;
    turn_complete -> TurnComplete; resumption_update -> Resumption(non-empty); go_away -> GoAway */ }
#[test] fn unknown_json_is_other_and_garbage_is_empty() {
    assert!(matches!(parse_server(r#"{"usageMetadata":{}}"#)[..], [ServerEvent::Other]));
    assert!(parse_server("not json").is_empty());
}
```

- [ ] **Step 3: Run to verify they fail.** Run: `cargo test -p speechcraft-core --test live_proto_tests`. Expected: compile error, `live` not found.

- [ ] **Step 4: Implement `proto.rs`.** Server messages arrive as text or binary frames holding JSON; `parse_server` takes the text. A `resumptionUpdate` yields `Resumption` only when `newHandle` is present and `resumable` is not false. Audio parts are `serverContent.modelTurn.parts[].inlineData.data` (base64 LE i16).

- [ ] **Step 5: Run to verify they pass.** Same command. Expected: all pass.

- [ ] **Step 6: Commit.** `git add crates/speechcraft-core scripts/record_live_fixtures.py` then `git commit -m "feat(live): Gemini Live protocol messages with recorded fixtures"`.

### Task 2: Speaker-mode gate

**Files:**
- Create: `crates/speechcraft-core/src/live/gate.rs`
- Test: `crates/speechcraft-core/tests/live_gate_tests.rs`

**Interfaces:**
- Consumes: `AudioMode` (Task 1)
- Produces: `pub const TAIL_MS: u64 = 300;` `#[derive(Clone, Debug)] pub struct Gate { pub mode: AudioMode, pub external_sound: bool, pub talk_down: bool, playing_until_ms: u64 }` with `pub fn new(mode: AudioMode) -> Self`, `pub fn model_audio_ends_at(&mut self, ms: u64)`, `pub fn should_send(&self, now_ms: u64) -> bool`, `pub fn reason(&self, now_ms: u64) -> Option<&'static str>` (`"speaking"`, `"external"` or None).

- [ ] **Step 1: Write the failing tests**

```rust
#[test] fn headphones_always_send() { let mut g = Gate::new(AudioMode::Headphones);
    g.external_sound = true; g.model_audio_ends_at(10_000); assert!(g.should_send(5_000)); }
#[test] fn speaker_closes_while_he_speaks_and_for_the_tail() { let mut g = Gate::new(AudioMode::Speaker);
    g.model_audio_ends_at(1_000);
    assert!(!g.should_send(900)); assert!(!g.should_send(1_299)); assert!(g.should_send(1_300));
    assert_eq!(g.reason(900), Some("speaking")); }
#[test] fn speaker_closes_while_organ_sounds() { let mut g = Gate::new(AudioMode::Speaker);
    g.external_sound = true; assert!(!g.should_send(0)); assert_eq!(g.reason(0), Some("external")); }
#[test] fn talk_key_overrides_everything() { let mut g = Gate::new(AudioMode::Speaker);
    g.external_sound = true; g.model_audio_ends_at(10_000); g.talk_down = true; assert!(g.should_send(5_000)); }
#[test] fn switching_to_headphones_opens_mid_speech() { let mut g = Gate::new(AudioMode::Speaker);
    g.model_audio_ends_at(10_000); g.mode = AudioMode::Headphones; assert!(g.should_send(5_000)); }
```

- [ ] **Step 2: Run to verify they fail.** `cargo test -p speechcraft-core --test live_gate_tests`. Expected: compile error.
- [ ] **Step 3: Implement `gate.rs`.** `model_audio_ends_at` keeps the max of the stored and given value.
- [ ] **Step 4: Run to verify they pass.** Expected: 5 passed.
- [ ] **Step 5: Commit.** `feat(live): speaker-mode mic gate`.

### Task 3: Tool relay to an app's control port

**Files:**
- Create: `crates/speechcraft-core/src/live/relay.rs`
- Test: `crates/speechcraft-core/tests/live_relay_tests.rs`

**Interfaces:**
- Consumes: `LiveTool`, `ToolCall` (Task 1)
- Produces: `pub const DENIED: &str = "In diesem Modus nicht erlaubt";` `pub const RELAY_TIMEOUT: Duration = Duration::from_secs(30);` `pub fn relay_call(port: u16, command: &str, params: &Value, timeout: Duration) -> Result<Value, String>`; `pub fn answer_tool_call(call: &ToolCall, tools: &[LiveTool], allowed: &HashSet<String>, port: u16, timeout: Duration) -> (Value, RelayOutcome)` where `pub enum RelayOutcome { Done, Denied, Unknown, AppGone }`. The returned Value is the `response` object for `tool_response_message`: `{"result": ...}` or `{"error": "..."}`.

- [ ] **Step 1: Write the failing tests** (a fake control port: `TcpListener::bind("127.0.0.1:0")`, a thread that reads one line and writes a canned reply line).

```rust
#[test] fn allowed_call_goes_out_as_one_json_line_with_the_catalog_id() {
    // fake replies {"ok":true,"result":{"organ":"Pitea"}} and records the line it got
    // assert recorded line parses to {"command":"organ.console","params":{}}
    // assert response == json!({"result":{"organ":"Pitea"}}) and outcome Done
}
#[test] fn app_error_reply_becomes_error_response() { /* fake replies {"ok":false,"error":"no organ loaded"}
    -> response {"error":"no organ loaded"}, outcome Done */ }
#[test] fn disallowed_call_never_reaches_the_app() { /* allowed = {"organ_console"}, call name "midi_play";
    fake listener must see zero connections; response {"error":"In diesem Modus nicht erlaubt"}, outcome Denied */ }
#[test] fn unknown_tool_name_is_refused() { /* name not in tools -> Unknown, error mentions the name */ }
#[test] fn closed_port_is_app_gone() { /* bind then drop a listener to get a dead port -> outcome AppGone */ }
#[test] fn slow_app_times_out() { /* fake sleeps 500 ms, timeout 100 ms -> Err contains "timed out" */ }
```

- [ ] **Step 2: Run to verify they fail.** `cargo test -p speechcraft-core --test live_relay_tests`.
- [ ] **Step 3: Implement `relay.rs`.** One connection per call (connect timeout 2 s, read timeout = `timeout`), write `{"command","params"}` plus `\n`, read one line, map `ok`.
- [ ] **Step 4: Run to verify they pass.** Expected: 6 passed.
- [ ] **Step 5: Commit.** `feat(live): relay tool calls to the app control port`.

### Task 4: Event log

**Files:**
- Create: `crates/speechcraft-core/src/live/events.rs`
- Test: `crates/speechcraft-core/tests/live_events_tests.rs`

**Interfaces:**
- Produces: `#[derive(Serialize, Clone, Debug)] pub struct LiveEvent { pub seq: u64, pub kind: &'static str, pub data: Value }` (kinds: `transcript`, `state`, `tool`, `error`, `session`); `pub struct EventLog` with `pub const CAP: usize = 2000;` `pub fn push(&mut self, kind: &'static str, data: Value) -> u64` (seq starts at 1), `pub fn since(&self, seq: u64) -> (Vec<LiveEvent>, u64)` (events with seq > given, and the latest seq).
- Transcript data shape: `{"role": "user"|"model", "text": "...", "final": bool}`; state data: `{"state": "listening"|"speaking"|"thinking"|"gated"|"reconnecting", "reason"?: "speaking"|"external"}`; tool data: `{"name","command","outcome": "done"|"denied"|"unknown"|"app_gone"}`; session data: `{"event": "started"|"ended"|"resumed", "reason"?}`.

- [ ] **Step 1: Write the failing tests:** `since(0)` returns all in order with next = last seq; `since(last)` empty; after `CAP + 10` pushes only `CAP` are kept, oldest dropped, seqs still increasing.
- [ ] **Step 2: Run to verify they fail.** `cargo test -p speechcraft-core --test live_events_tests`.
- [ ] **Step 3: Implement** with a `VecDeque`.
- [ ] **Step 4: Run to verify they pass.**
- [ ] **Step 5: Commit.** `feat(live): session event log`.

### Task 5: Streaming speaker output

**Files:**
- Create: `crates/speechcraft-dsp/src/stream_player.rs`
- Modify: `crates/speechcraft-dsp/src/lib.rs` (`pub mod stream_player;`)
- Test: `crates/speechcraft-dsp/tests/stream_player_tests.rs`

**Interfaces:**
- Produces: `pub struct PlayQueue` (pure, device-free) with `pub fn new(out_rate: u32, channels: usize) -> Self`, `pub fn push(&mut self, pcm24k: &[i16])` (resamples with `player::resample_linear` from 24000 to `out_rate`), `pub fn fill(&mut self, out: &mut [f32])` (writes silence when empty), `pub fn flush(&mut self)`, `pub fn queued_ms(&self) -> u64`. `pub struct StreamPlayer` wrapping a cpal output stream around `Arc<Mutex<PlayQueue>>`: `pub fn open() -> Result<Self, SynthError>`, `pub fn push(&self, pcm24k: &[i16])`, `pub fn flush(&self)`, `pub fn queued_ms(&self) -> u64`.

- [ ] **Step 1: Write the failing tests** (PlayQueue only): 2400 samples at 24 kHz into a 48 kHz stereo queue report `queued_ms() == 100`; `fill` of 9600 floats drains it then the rest is 0.0; `flush` empties at once; pushing during fill keeps order (first samples out first).
- [ ] **Step 2: Run to verify they fail.** `cargo test -p speechcraft-dsp --test stream_player_tests`.
- [ ] **Step 3: Implement.** The cpal callback locks the queue and calls `fill`; f32 output samples, i16 converted by `/ 32768.0`.
- [ ] **Step 4: Run to verify they pass.**
- [ ] **Step 5: Commit.** `feat(dsp): streaming player for live speech`.

### Task 6: Session engine

**Files:**
- Create: `crates/speechcraft-core/src/live/session.rs`, `crates/speechcraft-core/src/live/audio.rs`
- Modify: `crates/speechcraft-core/Cargo.toml` (add `tungstenite = { version = "0.30", features = ["rustls-tls-webpki-roots"] }`), `crates/speechcraft-core/src/speak.rs` (make `api_key` `pub(crate)`)
- Test: `crates/speechcraft-core/tests/live_session_tests.rs`

**Interfaces:**
- Consumes: Tasks 1 to 5.
- Produces:
  - `pub trait AudioIo: Send { fn mic_chunk(&mut self) -> Option<Vec<i16>>; fn play(&mut self, pcm24k: &[i16]); fn flush(&mut self); fn queued_ms(&self) -> u64; }`; `pub struct CpalAudio` (uses `AudioCaptureManager` plus `resample_and_downmix` to 16 kHz, `StreamPlayer`), `pub fn CpalAudio::open() -> Result<CpalAudio, String>`.
  - `#[derive(Deserialize)] pub struct LiveStart { pub app: String, pub system_instruction: String, pub voice: Option<String>, pub model: Option<String>, pub tools: Vec<LiveTool>, pub tool_port: u16, pub allowed_tools: Vec<String>, pub audio_mode: AudioMode, #[serde(skip)] pub endpoint: Option<String> }` (voice default `Algenib`, model default `gemini-4-live`; `endpoint` only for tests).
  - `#[derive(Deserialize, Default)] pub struct LiveUpdate { pub allowed_tools: Option<Vec<String>>, pub audio_mode: Option<AudioMode>, pub note: Option<String> }`
  - `pub struct Manager` with `pub fn start(&self, req: LiveStart, audio: Box<dyn AudioIo>) -> Result<String, StartError>` (`pub enum StartError { Busy { owner: String }, NoKey(String), Connect(String) }`; `start` calls the crate-private seam `fn start_with_key(&self, req: LiveStart, audio: Box<dyn AudioIo>, key: Result<String, String>) -> Result<String, StartError>` with `speak::api_key()`, and with `Ok(String::new())` when `req.endpoint` is set), `pub fn stop(&self)`, `pub fn update(&self, u: LiveUpdate) -> Result<(), String>`, `pub fn talk(&self, down: bool)`, `pub fn gate(&self, external_sound: bool)`, `pub fn events(&self, since: u64) -> (Vec<LiveEvent>, u64)`, `pub fn status(&self) -> Value` (`{"active", "app", "session_id", "audio_mode", "allowed_tools", "seconds"}`); `pub fn manager() -> &'static Manager`.

- [ ] **Step 1: Write the failing tests** against a fake Live server (tungstenite server on `127.0.0.1:0` in a thread, plain `ws://`, `LiveStart.endpoint = Some("ws://127.0.0.1:<p>")`) and a `NullAudio` that yields three silent 1600-sample chunks then `None`, recording `play`/`flush` calls:

```rust
#[test] fn sends_setup_then_audio_and_logs_transcripts() { /* fake: expect first frame has "setup", reply fixture
    setup_complete, then audio_and_transcript; assert NullAudio got play(), events contain a model transcript,
    fake received >= 1 realtimeInput.audio frame */ }
#[test] fn tool_call_is_relayed_and_answered() { /* fake control port as in Task 3; fake server sends fixture tool_call;
    assert fake server then receives toolResponse with the same id and the control port's result */ }
#[test] fn mode_switch_denies_late_play_call() { /* start with allowed {organ_console, midi_play}; update allowed to
    {organ_console}; fake sends a midi_play call; control port sees nothing; toolResponse error == DENIED */ }
#[test] fn interrupted_flushes_playback() { /* fake sends interrupted fixture -> NullAudio.flush called */ }
#[test] fn go_away_reconnects_with_resumption_handle() { /* fake: send resumption_update (handle "H1") then go_away and
    close; the second accepted connection's setup has sessionResumption.handle == "H1"; events contain
    session "resumed"; allowed set unchanged */ }
#[test] fn dead_control_port_ends_the_session() { /* tool_port points at a closed port; tool call -> session ends,
    events contain error then session ended reason "app_gone"; status().active == false */ }
#[test] fn second_start_is_busy_with_owner() { /* start app "organcraft", start app "other" -> StartError::Busy{owner:"organcraft"} */ }
// unit test inside session.rs (#[cfg(test)] mod tests), using the seam below:
#[test] fn missing_key_is_reported_without_the_key() { /* manager().start_with_key(req_without_endpoint, audio,
    Err("no key".into())) -> StartError::NoKey(msg) where msg mentions --set-gemini-key */ }
```

- [ ] **Step 2: Run to verify they fail.** `cargo test -p speechcraft-core --test live_session_tests`.
- [ ] **Step 3: Implement `session.rs`.** One worker thread per session: blocking tungstenite socket with a 20 ms read timeout; loop: drain `mic_chunk` while `gate.should_send(now)` (drop chunks while gated, emit `state gated` on change), send audio; read server frames, `parse_server`, act (play, flush on `Interrupted`, set `gate.model_audio_ends_at(now + queued_ms)` after each play, relay tool calls on a helper thread and send the response from the worker, log events, store resumption handle, on `GoAway` or socket close reconnect with the handle up to 3 times then end). `talk(true)` also flushes playback. `note` in `LiveUpdate` goes as `text_message`. State lives in `Arc<Mutex<Shared>>` read by the HTTP side.
- [ ] **Step 4: Run to verify they pass.** Then the whole crate: `cargo test -p speechcraft-core`. Expected: all pass.
- [ ] **Step 5: Commit.** `feat(live): session engine with gating, relay and resumption`.

### Task 7: HTTP routes and a manual smoke command

**Files:**
- Modify: `crates/speechcraft-mcp/src/serve.rs` (routes, health `endpoints` list), `crates/speechcraft-mcp/src/main.rs` (subcommand `live-try`)
- Test: `crates/speechcraft-mcp/tests/live_routes_tests.rs`
- Docs: `README.md` and `CHANGELOG.md` (append; never remove existing text)

**Interfaces:**
- Consumes: `live::manager()`, `LiveStart`, `LiveUpdate` (Task 6).
- Produces (OrganCraft relies on these exactly):
  - `POST /api/v1/live/start` body `LiveStart` JSON -> 200 `{"success":true,"session_id"}`; 409 `{"success":false,"error","owner"}`; 400 bad body; 503 `{"success":false,"error"}` for NoKey or Connect.
  - `POST /api/v1/live/stop` -> 200 `{"success":true}`
  - `POST /api/v1/live/update` body `LiveUpdate` -> 200 or 409 when no session
  - `POST /api/v1/live/talk` body `{"down": bool}`; `POST /api/v1/live/gate` body `{"external_sound": bool}` -> 200
  - `GET /api/v1/live/events?since=N` -> 200 `{"events": [...], "next": u64, "status": {...}}`
  - `GET /api/v1/live/status` -> 200 status object
  - `pub fn serve_on(listener_port: u16) -> Result<u16, String>` that binds (0 allowed) and serves on a background thread, returning the bound port; `run` uses it.
  - CLI: `speechcraft-mcp live-try [--seconds 30] [--headphones]`: German test persona, no tools, prints transcripts, ends after the time.

- [ ] **Step 1: Write the failing tests** (`serve_on(0)` plus the fake Live server from Task 6 via a `SPEECHCRAFT_LIVE_ENDPOINT` env override read only in debug builds): start returns 200 and a session id; a second start returns 409 with `"owner":"organcraft"`; `events?since=0` returns `next >= 1` and a `session started` event; update with no session returns 409; stop returns 200 and status `active == false`; health lists all six live paths.
- [ ] **Step 2: Run to verify they fail.** `cargo test -p speechcraft-mcp --test live_routes_tests`.
- [ ] **Step 3: Implement the routes** (bodies capped by the existing `MAX_BODY`), `serve_on`, and `live-try`.
- [ ] **Step 4: Run to verify they pass,** then `cargo test --workspace` and `cargo clippy --workspace -- -D warnings`.
- [ ] **Step 5: Manual smoke with Sandra.** Build release, restart her running `speechcraft-mcp --serve`, run `speechcraft-mcp live-try --seconds 30` in speaker mode and once with `--headphones`. Expected: she hears a deep German voice answer within about a second; transcripts print; in speaker mode his own voice does not trigger interruptions.
- [ ] **Step 6: Commit and push.** `feat(live): /api/v1/live routes and live-try`.

## Part B: OrganCraft (repo `D:\Dev\repos\organcraft`)

### Task 8: Voice tool lists and voice prompt

**Files:**
- Create: `crates/organcraft-core/src/voice.rs`
- Modify: `crates/organcraft-core/src/lib.rs` (`pub mod voice;`)
- Test: in `voice.rs` `#[cfg(test)] mod tests`

**Interfaces:**
- Consumes: `bus::catalog()`, `CommandSpec::read_only()`, `CommandSpec::input_schema()`, `chat::tool_name`, `chat::system_prompt_with`, `speech::voice_for`.
- Produces: `#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)] pub enum VoiceMode { Gespraech, AmSpieltisch }`; `pub enum AudioMode { Speaker, Headphones }` (serde lowercase, same wire values as SpeechCraft); `pub const TALK_TOOLS: &[&str]` and `pub const PLAY_EXTRA_TOOLS: &[&str]` (the exact lists from Global Constraints); `pub fn voice_tools() -> Vec<Value>` (every TALK plus PLAY tool as `{"name","command","description","parameters"}`); `pub fn allowed_names(mode: VoiceMode) -> Vec<String>`; `pub fn voice_system_prompt(state: &str, mode: VoiceMode) -> String`; `pub fn mode_note(mode: VoiceMode) -> String`.

- [ ] **Step 1: Write the failing tests:**

```rust
#[test] fn every_voice_tool_exists_in_the_catalog() { /* each id in TALK_TOOLS and PLAY_EXTRA_TOOLS has a CommandSpec */ }
#[test] fn talk_tools_are_all_read_only() { /* spec.read_only() for every TALK_TOOLS id */ }
#[test] fn dangerous_commands_are_never_offered() { for id in ["midi.delete","midi.import","midi.update","music.download",
    "music.refresh","capture.record_start","sampleset.create","llm.select","speech.say","organ.load","engine.gain","key.press"] {
    assert!(voice_tools().iter().all(|t| t["command"] != id)); } }
#[test] fn allowed_names_follow_the_mode() { /* Gespraech has 14 names, none from PLAY_EXTRA_TOOLS; AmSpieltisch has 27 */ }
#[test] fn voice_prompt_is_bach_spoken_and_mode_aware() { let p = voice_system_prompt("x", VoiceMode::AmSpieltisch);
    assert!(p.contains("Kanzleistil"));
    assert!(p.contains("zwei oder drei")); // short spoken turns
    assert!(p.contains("erst nach einem klaren Ja")); assert!(!p.contains('\u{2014}'));
    assert!(!voice_system_prompt("x", VoiceMode::Gespraech).contains("erst nach einem klaren Ja")); }
```

- [ ] **Step 2: Run to verify they fail.** `cargo test -p organcraft-core voice::`.
- [ ] **Step 3: Implement.** The prompt is `chat::system_prompt_with(state, "bach")` plus a German voice addendum covering: speak, never write lists or markup; two or three sentences unless asked for more; deep, calm, unhurried delivery (from `speech::voice_for("bach")` style); stay in early-eighteenth-century German unless asked to switch; say a short word before a slow tool call; in AmSpieltisch: ask before playing or changing anything and act only "erst nach einem klaren Ja"; in Gespraech: he may describe and suggest but changes nothing. `mode_note` returns the one-line German note sent on a mode switch.
- [ ] **Step 4: Run to verify they pass.**
- [ ] **Step 5: Commit.** `feat(voice): Bach voice tool lists and spoken prompt`.

### Task 9: SpeechCraft Live client

**Files:**
- Modify: `crates/organcraft-core/src/voice.rs` (client section)
- Test: same module

**Interfaces:**
- Consumes: Task 7 routes; `speech::SPEECHCRAFT`; Task 8.
- Produces: `pub struct LiveClient { base: String }` with `pub fn new(base: &str) -> Self`, `pub fn available(&self) -> bool` (health within 2 s lists `/api/v1/live/start`), `pub fn start(&self, tool_port: u16, state: &str, mode: VoiceMode, audio: AudioMode) -> Result<String, String>` (returns session id; 409 maps to `"SpeechCraft spricht schon mit <owner>"`), `pub fn stop(&self)`, `pub fn set_mode(&self, mode: VoiceMode) -> Result<(), String>` (sends `allowed_tools` and `note`), `pub fn set_audio(&self, audio: AudioMode) -> Result<(), String>`, `pub fn talk(&self, down: bool)`, `pub fn gate(&self, external_sound: bool)`, `pub fn events(&self, since: u64) -> Result<(Vec<Value>, u64, Value), String>`. Every call uses a 2 s timeout; fire-and-forget calls (`talk`, `gate`, `stop`) ignore errors.

- [ ] **Step 1: Write the failing tests** against a fake HTTP server on `127.0.0.1:0` (std `TcpListener`, canned responses, records request lines and bodies): start posts `tool_port`, `voice == "Algenib"`, `audio_mode == "speaker"`, 27 tools and 14 allowed names for Gespraech; 409 body becomes the "spricht schon mit" error; `set_mode(AmSpieltisch)` posts 27 allowed names and a non-empty note; a server that accepts but never answers makes `events` return Err within 2.5 s; a dead port makes `available()` false within 2.5 s.
- [ ] **Step 2: Run to verify they fail.** `cargo test -p organcraft-core voice::`.
- [ ] **Step 3: Implement** with `ureq` agent configured with 2 s global timeout.
- [ ] **Step 4: Run to verify they pass.**
- [ ] **Step 5: Commit.** `feat(voice): SpeechCraft live client`.

### Task 10: voice.* commands, speech guard and gating hook

**Files:**
- Modify: `crates/organcraft-core/src/bus.rs` (four `CommandSpec`s, execute arms, session field `voice: Option<VoiceSession>`), `crates/organcraft-core/src/voice.rs` (`pub struct VoiceSession { pub id: String, pub mode: VoiceMode, pub audio: AudioMode, pub since: u64, organ_sounding: bool }` and `pub fn VoiceSession::sync_gate(&mut self, client: &LiveClient, sounding: bool)` which calls `gate` only on a change)
- Modify: `docs/CLI_AND_MCP.md`, `HELP.md`, `CHANGELOG.md` (append only)
- Test: `crates/organcraft-core/src/bus.rs` tests and `voice.rs` tests

**Interfaces:**
- Consumes: Tasks 8, 9.
- Produces: catalog commands
  - `voice.status` (read-only): `{"available", "active", "mode", "audio", "session_id"}`
  - `voice.start` params `mode` ("gespraech"|"am_spieltisch", default gespraech), `audio` ("speaker"|"headphones", default speaker), `tool_port` (required in the headless plane; the window fills it)
  - `voice.stop`
  - `voice.mode` params `mode?`, `audio?`
  - While `voice` is Some, `speech.say` returns error `"Johann Sebastian spricht gerade; speech.say ist waehrend des Gespraechs aus."`
- [ ] **Step 1: Write the failing tests:** the four ids exist; none appears in `voice::voice_tools()`; the existing bus test's skip list skips `voice.*` (they reach a local server); `speech.say` with an active voice session (set the field directly in the test) returns the error above; `sync_gate` against the Task 9 fake server posts `{"external_sound":true}` once for two `true` calls in a row and `false` once when it turns off.
- [ ] **Step 2: Run to verify they fail.** `cargo test -p organcraft-core`.
- [ ] **Step 3: Implement.** `voice.start` builds the state text the chat prompt already uses.
- [ ] **Step 4: Run to verify they pass,** then `just ci` (fmt, clippy with source-level denies, tests).
- [ ] **Step 5: Commit.** `feat(voice): voice.* commands and speech guard`.

### Task 11: Chat dock voice panel

**Files:**
- Create: `crates/organcraft-app/src/voice_panel.rs`
- Modify: `crates/organcraft-app/src/chat_dock.rs` (show the panel at the top of `panel` when available), `crates/organcraft-app/src/actions.rs` (actions `VoiceStart`, `VoiceStop`, `VoiceTalk` with `command` set to `voice.start`/`voice.stop`/none; default shortcut for `VoiceTalk`: hold `F9`), `crates/organcraft-app/src/main.rs` (auto-open the control port on `voice.start` when closed, close it on stop if opened for voice; poll `events` every 150 ms while active; call `sync_gate` each frame with `player.status` playing; write the transcript via `chat::append_transcript` with provider `"voice"` and model `"gemini-4-live"`)
- Test: `crates/organcraft-app/src/voice_panel.rs` unit tests for the pure parts

**Interfaces:**
- Consumes: Tasks 9, 10.
- Produces: `pub(crate) struct VoicePanel { lines: Vec<(Role, String)>, state: String, started: Option<Instant> }` with `pub(crate) fn apply(&mut self, events: &[Value])` (merges partial transcripts into the last line of the same role, starts a new line after `final` or a role change; maps state values to `hoert zu`, `spricht`, `denkt`, `wartet (Orgel spielt)`, `wartet (er spricht)`, `verbindet neu`), `pub(crate) fn ui(&mut self, ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin)`.
- UI copy (exact): button `Mit Johann Sebastian sprechen`; switches `Gespräch` / `Am Spieltisch` and `Lautsprecher` / `Kopfhörer`; hold button `Halten zum Sprechen (F9)` shown in Lautsprecher mode only; `Beenden`; unavailable tooltip `SpeechCraft läuft nicht. Starten: speechcraft-mcp --serve`; elapsed time `mm:ss`.

- [ ] **Step 1: Write the failing tests** for `apply`: three partial model pieces then a final make one line; a user line between two model lines makes three lines; state `gated` with reason `external` shows `wartet (Orgel spielt)`; the actions test (existing) passes with the new actions.
- [ ] **Step 2: Run to verify they fail.** `cargo test -p organcraft-app`.
- [ ] **Step 3: Implement** the panel and wiring; colours from `Skin` only (contrast rules), labels with accessible names starting with the visible text.
- [ ] **Step 4: Run to verify they pass,** then `just ci`, then `organcraft --smoke`.
- [ ] **Step 5: Commit and push.** `feat(voice): talk to Johann Sebastian in the chat dock`.

### Task 12: End-to-end with Sandra, handover

**Files:**
- Create: `HANDOVER_2026-12-<dd>_<hhmm>_claude_talk-to-bach.md` (repo root, existing handover format)

- [ ] **Step 1: Release builds** of both apps; restart SpeechCraft serve; open OrganCraft with an organ loaded (Pitea Extended).
- [ ] **Step 2: Run the checks with Sandra and note each result in the handover:** (a) Gespraech, speakers: ask what is loaded, he answers in period German within about a second, nothing changes; (b) switch to Am Spieltisch: "Spielen Sie mir die Toccata vor", he asks, she says "Ja", the demo plays, the mic stays closed while the organ sounds, F9 lets her interrupt; (c) switch to Kopfhoerer: she talks over the music and he answers; (d) switch back to Gespraech mid-piece and ask him to stop: he says he may not in this mode (player keeps playing, she stops it); (e) a session longer than 12 minutes continues after the reconnect; (f) quit OrganCraft mid-session: SpeechCraft's mic light goes off within one tool call or 30 s.
- [ ] **Step 3: Write the handover** (what works, measured first-audio times, anything that fell short) and commit it.

## Self-review notes

- Spec coverage: SpeechCraft generic sessions (Tasks 1 to 7), control-port relay (3, 6), two conversation modes (8, 9, 10, 11), two audio modes with gating and hold-to-talk (2, 6, 10, 11), transcript in dock and on disk (4, 11), key stays in SpeechCraft (6, constraints), voice.* commands (10), speech.say guard (10), error cases (Review Focus, 6, 7, 9), elapsed time (11), manual E2E (7, 12).
- Mid-session instruction update: the spec leaves it to the builder; this plan sends the mode note as a text turn (Task 6 `note`), which works on every Live model.

## Amendment 2026-12-04 (final-review fix wave)

- `player.stop` and `engine.panic` moved from the Am Spieltisch additions into the Gespraech
  set: stopping only makes things quieter, so he may halt the organ in a plain conversation
  too, without asking. Gespraech now offers 16 tools, Am Spieltisch adds 11, 27 in total.
  Every Gespraech tool is read-only except these two (tested in `voice.rs`).
- `/api/v1/live/start` answers at once with 202 `{success, session_id, since}`; the session
  comes up afterwards (`session started` event with `session_id` and `input_device`, or
  `error` plus `session ended`). Clients poll events from `since` and ignore `session`
  events of other sessions. SpeechCraft ends a session (`app_gone`) when nobody polled
  events or status for 15 s.
