//! The voice panel at the top of the chat dock: a spoken conversation with Johann Sebastian
//! through SpeechCraft. Every call to SpeechCraft runs on the panel's worker threads (each one
//! is bounded at 2 s); the window only reads what the workers send back, so it never waits.
//! `apply` turns SpeechCraft's events into transcript lines and the state line.

use crate::actions;
use crate::skins::Skin;
use crate::tasks::Task;
use crate::OrganCraftApp;
use eframe::egui::{self, RichText};
use organcraft_core::control::{self, ControlCloser};
use organcraft_core::llm::Msg;
use organcraft_core::voice::{self, AudioMode, LiveClient, Started, VoiceMode, VoiceSession};
use serde_json::Value;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

/// How often the worker asks SpeechCraft for new events while a conversation runs.
const POLL: Duration = Duration::from_millis(150);
/// How often the panel checks whether SpeechCraft is there while no conversation runs.
const AVAILABILITY_EVERY: Duration = Duration::from_secs(5);
/// The worker stops polling once the window has not run for this long, so SpeechCraft's
/// 15 s lease ends the conversation of a hung window.
const HEARTBEAT_LIMIT_MS: u64 = 10_000;
/// The scope of the Beenden button: the same id while connecting and once the session is up,
/// so keyboard focus stays on it.
const STOP_SCOPE: &str = "organcraft-voice-stop";
/// Shown when SpeechCraft reconnected without a resumption handle.
const CONTEXT_LOST: &str =
    "Verbindung erneuert, das bisherige Gespr\u{e4}ch ist ihm nicht mehr bekannt.";
const START_LABEL: &str = "Mit Johann Sebastian sprechen";
const CLEANUP_LABEL: &str = "Laufendes Gespr\u{e4}ch beenden";
const CONNECTING: &str = "Verbinde ...";
const LISTENING: &str = "h\u{f6}rt zu";
const UNAVAILABLE: &str = "SpeechCraft l\u{e4}uft nicht. Starten: speechcraft-mcp --serve";
/// Transcript file entries of the spoken conversation carry this provider and model.
const TRANSCRIPT_PROVIDER: &str = "voice";
const TRANSCRIPT_MODEL: &str = "gemini-4-live";

/// Who said a transcript line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    User,
    Model,
}

/// What the person asked for in the panel this frame; run after the panel is drawn.
enum Intent {
    Start,
    Stop,
    /// End a conversation of ours that SpeechCraft may still run after a failed start.
    Cleanup,
    Mode(VoiceMode),
    Audio(AudioMode),
}

/// A panel button that should take keyboard focus when it is next drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Focus {
    Start,
    Stop,
}

/// Milliseconds on a clock the window and the worker share.
fn clock_ms() -> u64 {
    static EPOCH: OnceLock<Instant> = OnceLock::new();
    u64::try_from(EPOCH.get_or_init(Instant::now).elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// True while the window's last heartbeat (`beat_ms`) is recent enough at `now_ms` for the
/// worker to keep polling, which keeps SpeechCraft's lease alive.
fn window_alive(now_ms: u64, beat_ms: u64) -> bool {
    now_ms.saturating_sub(beat_ms) <= HEARTBEAT_LIMIT_MS
}

/// A panel button may take keyboard focus when nothing has it, or when the panel button that
/// just went away (`vanished`) had it; focus she put elsewhere stays there.
fn may_take_focus(focused: Option<egui::Id>, vanished: Option<egui::Id>) -> bool {
    focused.is_none() || focused == vanished
}

/// Requests for the worker thread.
enum Cmd {
    Mode(VoiceMode),
    Audio(AudioMode),
    Stop,
}

/// What the worker thread sends back.
enum Reply {
    Started(Result<Started, String>),
    Mode(Result<VoiceMode, String>),
    Audio(Result<AudioMode, String>),
    Events(Result<(Vec<Value>, u64, Value), String>),
    Stopped,
}

struct StartArgs {
    port: u16,
    state: String,
    mode: VoiceMode,
    audio: AudioMode,
}

/// The threads that talk to SpeechCraft for one conversation: one starts it, polls its events
/// and switches modes in order; one sends push-to-talk presses so they never wait for a poll.
struct Worker {
    cmd: Sender<Cmd>,
    replies: Receiver<Reply>,
    talk: Sender<bool>,
}

impl Worker {
    /// `start`: begin a new conversation first; None follows one that already runs.
    /// `heartbeat` is the window's last frame time (`clock_ms`); polling pauses while it is
    /// stale (see `window_alive`).
    fn spawn(
        client: LiveClient,
        start: Option<StartArgs>,
        since: u64,
        heartbeat: Arc<AtomicU64>,
        ctx: &egui::Context,
    ) -> Self {
        heartbeat.store(clock_ms(), Ordering::Relaxed);
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (reply_tx, reply_rx) = mpsc::channel();
        let (talk_tx, talk_rx) = mpsc::channel::<bool>();
        let talker = client.clone();
        let _ = std::thread::Builder::new()
            .name("organcraft-voice-talk".into())
            .spawn(move || {
                for down in talk_rx {
                    talker.talk(down);
                }
            });
        let ctx = ctx.clone();
        // If the thread does not start, the reply channel closes and the panel says so.
        let _ = std::thread::Builder::new()
            .name("organcraft-voice".into())
            .spawn(move || {
                let send = |r: Reply| {
                    let _ = reply_tx.send(r);
                    ctx.request_repaint();
                };
                let mut since = since;
                if let Some(s) = start {
                    let r = client.start(s.port, &s.state, s.mode, s.audio);
                    match &r {
                        // Poll from the start's cursor: nothing of an earlier session.
                        Ok(started) => since = started.since,
                        Err(_) => {
                            send(Reply::Started(r));
                            return;
                        }
                    }
                    send(Reply::Started(r));
                }
                loop {
                    match cmd_rx.recv_timeout(POLL) {
                        // The window went away: end the conversation too.
                        Ok(Cmd::Stop) | Err(RecvTimeoutError::Disconnected) => {
                            client.stop();
                            send(Reply::Stopped);
                            return;
                        }
                        Ok(Cmd::Mode(m)) => send(Reply::Mode(client.set_mode(m).map(|()| m))),
                        Ok(Cmd::Audio(a)) => send(Reply::Audio(client.set_audio(a).map(|()| a))),
                        Err(RecvTimeoutError::Timeout) => {
                            // A hung window must not be kept alive by this thread.
                            if !window_alive(clock_ms(), heartbeat.load(Ordering::Relaxed)) {
                                continue;
                            }
                            let r = client.events(since);
                            if let Ok((_, next, _)) = &r {
                                since = *next;
                            }
                            send(Reply::Events(r));
                        }
                    }
                }
            });
        Self {
            cmd: cmd_tx,
            replies: reply_rx,
            talk: talk_tx,
        }
    }
}

/// The voice panel's state. Lives in `OrganCraftApp::voice`.
pub(crate) struct VoicePanel {
    /// The live transcript, both sides, oldest first.
    pub(crate) lines: Vec<(Role, String)>,
    /// The state line: hört zu, spricht, denkt, wartet, verbindet neu.
    pub(crate) state: String,
    /// The session this panel follows; `session` events of any other session are ignored.
    session_id: Option<String>,
    /// SpeechCraft accepted the start but has not reported `session started` yet.
    connecting: bool,
    /// `session started` arrived in the last `apply`.
    just_started: bool,
    /// The microphone SpeechCraft uses, from `session started`.
    input_device: Option<String>,
    /// The last error event's text, for the end message.
    last_error: Option<String>,
    /// A failed start may have left a conversation of ours running: offer to end it.
    offer_cleanup: bool,
    cleaning: Option<Task<bool>>,
    /// When the running conversation began.
    pub(crate) started: Option<Instant>,
    /// Lines still growing (no `final` yet), one flag per entry of `lines`.
    open: Vec<bool>,
    /// Finished lines not yet written to the transcript file.
    finals: Vec<(Role, String)>,
    /// SpeechCraft reported the end of the session, with its reason.
    ended: Option<String>,
    /// The last tool Johann Sebastian used, and how it went.
    last_tool: Option<String>,
    /// The last error or end reason, shown until the next start.
    notice: Option<String>,
    /// The last poll failed; cleared by the next poll that gets an answer.
    poll_error: Option<String>,
    /// Mode and audio mode chosen in the switches; the running conversation's once it runs.
    mode: VoiceMode,
    audio: AudioMode,
    /// Waiting for SpeechCraft (starting, ending, switching): the switches are locked.
    busy: Option<&'static str>,
    worker: Option<Worker>,
    client: Option<LiveClient>,
    /// SpeechCraft answered the last availability check.
    available: Option<bool>,
    checking: Option<Task<bool>>,
    checked_at: Option<Instant>,
    /// The control port was opened only for this conversation and is closed at its end.
    port_for_voice: Option<ControlCloser>,
    /// Push to talk is down, as last sent to SpeechCraft.
    talking: bool,
    /// The hold button was held down (pointer, or Space/Enter while focused) in the last
    /// drawn frame.
    button_held: bool,
    /// The window's last frame time (`clock_ms`), read by the worker.
    heartbeat: Arc<AtomicU64>,
    /// A button to give keyboard focus when it is next drawn.
    focus: Option<Focus>,
    /// The start and Beenden buttons' ids, as last drawn.
    start_id: Option<egui::Id>,
    stop_id: Option<egui::Id>,
    pending: Vec<Intent>,
}

impl Default for VoicePanel {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            state: String::new(),
            session_id: None,
            connecting: false,
            just_started: false,
            input_device: None,
            last_error: None,
            offer_cleanup: false,
            cleaning: None,
            started: None,
            open: Vec::new(),
            finals: Vec::new(),
            ended: None,
            last_tool: None,
            notice: None,
            poll_error: None,
            mode: VoiceMode::Gespraech,
            audio: AudioMode::Speaker,
            busy: None,
            worker: None,
            client: None,
            available: None,
            checking: None,
            checked_at: None,
            port_for_voice: None,
            talking: false,
            button_held: false,
            heartbeat: Arc::new(AtomicU64::new(0)),
            focus: None,
            start_id: None,
            stop_id: None,
            pending: Vec::new(),
        }
    }
}

/// The state line's words for a SpeechCraft state, None for a state it does not know.
fn state_text(state: &str, reason: Option<&str>) -> Option<&'static str> {
    Some(match (state, reason) {
        ("listening", _) => LISTENING,
        ("speaking", _) => "spricht",
        ("thinking", _) => "denkt",
        ("gated", Some("external")) => "wartet (Orgel spielt)",
        ("gated", _) => "wartet (er spricht)",
        ("reconnecting", _) => "verbindet neu",
        _ => return None,
    })
}

fn tool_text(d: &Value) -> String {
    let what = d["command"]
        .as_str()
        .or_else(|| d["name"].as_str())
        .unwrap_or("?");
    let how = match d["outcome"].as_str().unwrap_or_default() {
        "done" => "erledigt",
        "denied" => "in diesem Modus nicht erlaubt",
        "unknown" => "unbekannt",
        "app_gone" => "OrganCraft antwortete nicht",
        other => other,
    };
    format!("Werkzeug {what}: {how}")
}

/// Why the conversation ended, in German. For a failed start (`mic`, `speaker`, `connect`)
/// the error SpeechCraft sent says it best.
fn end_text(reason: &str, last_error: Option<&str>) -> String {
    match reason {
        "app_gone" => "OrganCraft war nicht erreichbar".to_owned(),
        "connection_lost" => "Verbindung zu Gemini verloren".to_owned(),
        "stopped" => "beendet".to_owned(),
        "no_key" => "Kein Gemini-Schl\u{fc}ssel in SpeechCraft (speechcraft-mcp --set-gemini-key)"
            .to_owned(),
        "mic" => last_error.map_or_else(
            || "Mikrofon \u{f6}ffnet nicht. Mikrofon w\u{e4}hlen: SPEECHCRAFT_LIVE_MIC".to_owned(),
            str::to_owned,
        ),
        "speaker" | "connect" => last_error.map_or_else(|| reason.to_owned(), str::to_owned),
        other => other.to_owned(),
    }
}

/// Elapsed time as `mm:ss` (minutes keep counting past 59).
fn mm_ss(d: Duration) -> String {
    let s = d.as_secs();
    format!("{:02}:{:02}", s / 60, s % 60)
}

impl VoicePanel {
    /// Take in SpeechCraft events (`{seq, kind, data}`): transcript pieces grow the last open
    /// line of the same speaker, a `final` closes it; state, tool, session and error events
    /// update the state line, the tool line, the end reason and the notice.
    pub(crate) fn apply(&mut self, events: &[Value]) {
        for e in events {
            let d = &e["data"];
            match e["kind"].as_str().unwrap_or_default() {
                "transcript" => {
                    let role = if d["role"] == "user" {
                        Role::User
                    } else {
                        Role::Model
                    };
                    let text = d["text"].as_str().unwrap_or_default();
                    if d["final"].as_bool().unwrap_or(false) {
                        self.finish(role, text);
                    } else {
                        self.grow(role, text);
                    }
                }
                "state" => {
                    if let Some(s) = state_text(
                        d["state"].as_str().unwrap_or_default(),
                        d["reason"].as_str(),
                    ) {
                        s.clone_into(&mut self.state);
                    }
                }
                "tool" => self.last_tool = Some(tool_text(d)),
                "session" => {
                    // Events of an earlier or another session are not ours.
                    if let (Some(theirs), Some(ours)) =
                        (d["session_id"].as_str(), self.session_id.as_deref())
                    {
                        if theirs != ours {
                            continue;
                        }
                    }
                    match d["event"].as_str() {
                        Some("ended") => {
                            self.ended = Some(d["reason"].as_str().unwrap_or("stopped").to_owned());
                        }
                        Some("started") => {
                            self.just_started = true;
                            self.input_device = d["input_device"].as_str().map(str::to_owned);
                        }
                        // SpeechCraft had to open a fresh session: he forgot what was said.
                        Some("resumed") if d["reason"] == "no_handle" => {
                            self.notice = Some(CONTEXT_LOST.to_owned());
                        }
                        _ => {}
                    }
                }
                "error" => {
                    self.notice = d["message"].as_str().map(str::to_owned);
                    self.last_error.clone_from(&self.notice);
                }
                _ => {}
            }
        }
    }

    fn grow(&mut self, role: Role, piece: &str) {
        match self.lines.last_mut() {
            Some((r, text)) if *r == role && self.open.last() == Some(&true) => {
                text.push_str(piece);
            }
            _ => {
                self.lines.push((role, piece.to_owned()));
                self.open.push(true);
            }
        }
    }

    /// The final text of a turn replaces every open line it grew in, even when the other
    /// side's words came in between.
    fn finish(&mut self, role: Role, text: &str) {
        let open: Vec<usize> = (0..self.lines.len())
            .filter(|&i| self.open[i] && self.lines[i].0 == role)
            .collect();
        let text = if text.trim().is_empty() {
            open.iter().map(|&i| self.lines[i].1.as_str()).collect()
        } else {
            text.to_owned()
        };
        match open.split_first() {
            Some((&first, rest)) => {
                self.lines[first].1.clone_from(&text);
                self.open[first] = false;
                for &i in rest.iter().rev() {
                    self.lines.remove(i);
                    self.open.remove(i);
                }
            }
            None => {
                self.lines.push((role, text.clone()));
                self.open.push(false);
            }
        }
        if !text.trim().is_empty() {
            self.finals.push((role, text));
        }
    }

    fn clear_conversation(&mut self) {
        self.lines.clear();
        self.open.clear();
        self.state.clear();
        self.ended = None;
        self.last_tool = None;
        self.notice = None;
        self.poll_error = None;
        self.session_id = None;
        self.connecting = false;
        self.just_started = false;
        self.input_device = None;
        self.last_error = None;
        self.offer_cleanup = false;
    }

    /// The panel itself, drawn at the top of the chat dock. Clicks become intents that
    /// `run_pending` carries out once the panel is back in the app.
    pub(crate) fn ui(&mut self, ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
        let active = app.session.voice().is_some();
        egui::Frame::group(ui.style())
            .fill(skin.band)
            .stroke(egui::Stroke::new(1.0, skin.accent))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                if !active {
                    let can = self.available == Some(true) && self.busy.is_none();
                    let r =
                        ui.add_enabled(can, egui::Button::new(RichText::new(START_LABEL).strong()));
                    let r = match self.available {
                        Some(true) => r,
                        Some(false) => r.on_disabled_hover_text(UNAVAILABLE),
                        None => {
                            r.on_disabled_hover_text("Pr\u{fc}fe, ob SpeechCraft l\u{e4}uft ...")
                        }
                    };
                    self.start_id = Some(r.id);
                    if self.focus == Some(Focus::Start) {
                        let focused = ui.ctx().memory(|m| m.focused());
                        if !may_take_focus(focused, self.stop_id) {
                            self.focus = None;
                        } else if can {
                            r.request_focus();
                            self.focus = None;
                        }
                    }
                    if r.clicked() {
                        self.pending.push(Intent::Start);
                    }
                    if self.offer_cleanup
                        && ui
                            .add_enabled(self.cleaning.is_none(), egui::Button::new(CLEANUP_LABEL))
                            .clicked()
                    {
                        self.pending.push(Intent::Cleanup);
                    }
                }
                ui.add_enabled_ui(self.busy.is_none(), |ui| self.switches(ui, active));
                if let Some(b) = self.busy {
                    ui.horizontal(|ui| {
                        ui.spinner();
                        ui.label(RichText::new(b).color(skin.text));
                    });
                }
                if active {
                    self.session_ui(ui, skin);
                }
                if let Some(e) = self.poll_error.as_ref().or(self.notice.as_ref()) {
                    let r = ui.add(egui::Label::new(RichText::new(e).color(skin.error)).wrap());
                    announce(ui, r.id);
                }
            });
        ui.add_space(4.0);
    }

    fn switches(&mut self, ui: &mut egui::Ui, active: bool) {
        ui.horizontal_wrapped(|ui| {
            let mut mode = self.mode;
            ui.selectable_value(&mut mode, VoiceMode::Gespraech, "Gespr\u{e4}ch");
            ui.selectable_value(&mut mode, VoiceMode::AmSpieltisch, "Am Spieltisch");
            ui.separator();
            let mut audio = self.audio;
            ui.selectable_value(&mut audio, AudioMode::Speaker, "Lautsprecher");
            ui.selectable_value(&mut audio, AudioMode::Headphones, "Kopfh\u{f6}rer");
            if mode != self.mode {
                if active {
                    self.pending.push(Intent::Mode(mode));
                } else {
                    self.mode = mode;
                }
            }
            if audio != self.audio {
                if active {
                    self.pending.push(Intent::Audio(audio));
                } else {
                    self.audio = audio;
                }
            }
        });
    }

    fn session_ui(&mut self, ui: &mut egui::Ui, skin: &Skin) {
        if self.connecting {
            // Until SpeechCraft reports the session started, only ending it makes sense.
            self.stop_button(ui);
            return;
        }
        ui.horizontal_wrapped(|ui| {
            let state = if self.state.is_empty() {
                "ist verbunden"
            } else {
                self.state.as_str()
            };
            let r = ui.label(RichText::new(format!("Johann Sebastian {state}")).color(skin.text));
            announce(ui, r.id);
            if let Some(t) = self.started {
                ui.label(
                    RichText::new(mm_ss(t.elapsed()))
                        .monospace()
                        .color(skin.muted),
                );
            }
        });
        if let Some(mic) = &self.input_device {
            let r = ui.label(
                RichText::new(format!("Mikrofon: {mic}"))
                    .color(skin.muted)
                    .size(12.0),
            );
            announce(ui, r.id);
        }
        ui.horizontal_wrapped(|ui| {
            if self.audio == AudioMode::Speaker {
                let r = ui.add(
                    egui::Button::new(talk_label())
                        .sense(egui::Sense::click_and_drag())
                        .selected(self.talking),
                );
                // Space or Enter held while it has focus works like the talk key.
                let keys = r.has_focus()
                    && ui.input(|i| i.key_down(egui::Key::Space) || i.key_down(egui::Key::Enter));
                self.button_held = r.is_pointer_button_down_on() || keys;
                if self.button_held != self.talking {
                    ui.ctx().request_repaint();
                }
            }
            self.stop_button(ui);
        });
        egui::ScrollArea::vertical()
            .id_salt("voice-transcript")
            .max_height(200.0)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                for ((role, text), open) in self.lines.iter().zip(&self.open) {
                    let (who, color) = match role {
                        Role::Model => ("Johann Sebastian", skin.accent),
                        Role::User => ("Sie", skin.muted),
                    };
                    ui.label(RichText::new(who).color(color).size(12.5));
                    let body = RichText::new(text).color(skin.text).size(14.0);
                    let body = if *open { body.italics() } else { body };
                    ui.add(egui::Label::new(body).wrap());
                    ui.add_space(2.0);
                }
            });
        if let Some(t) = &self.last_tool {
            ui.label(RichText::new(t).color(skin.muted).size(12.0));
        }
    }
}

impl VoicePanel {
    /// Beenden, under one id whether connecting or running; takes focus when a conversation
    /// starts.
    fn stop_button(&mut self, ui: &mut egui::Ui) {
        let r = ui
            .scope_builder(
                egui::UiBuilder::new().scope_id(egui::Id::unique(STOP_SCOPE)),
                |ui| ui.button("Beenden"),
            )
            .inner;
        self.stop_id = Some(r.id);
        if self.focus == Some(Focus::Stop) {
            if may_take_focus(ui.ctx().memory(|m| m.focused()), self.start_id) {
                r.request_focus();
            }
            self.focus = None;
        }
        if r.clicked() {
            self.pending.push(Intent::Stop);
        }
    }
}

/// Screen readers read changes of this widget out (an ARIA live region).
fn announce(ui: &egui::Ui, id: egui::Id) {
    ui.ctx().accesskit_node_builder(id, |node| {
        node.set_live(egui::accesskit::Live::Polite);
    });
}

/// The hold button's text names its key, taken from the actions table.
fn talk_label() -> String {
    let key = actions::info(actions::Action::VoiceTalk)
        .and_then(|i| i.shortcut)
        .map_or_else(String::new, |s| format!(" ({})", s.logical_key.name()));
    format!("Halten zum Sprechen{key}")
}

/// Run what the panel asked for this frame.
pub(crate) fn run_pending(app: &mut OrganCraftApp, ctx: &egui::Context) {
    for intent in std::mem::take(&mut app.voice.pending) {
        match intent {
            Intent::Start => start(app, ctx),
            Intent::Stop => stop(app, None),
            Intent::Cleanup => {
                let client = app.session.live_client();
                app.voice.cleaning = Some(Task::spawn(ctx, move || client.stop_if_ours()));
            }
            Intent::Mode(m) => send(app, Cmd::Mode(m)),
            Intent::Audio(a) => send(app, Cmd::Audio(a)),
        }
    }
}

fn send(app: &mut OrganCraftApp, cmd: Cmd) {
    if let Some(w) = &app.voice.worker {
        if w.cmd.send(cmd).is_ok() {
            app.voice.busy = Some("Wechsle ...");
        }
    }
}

/// Start a conversation: open the control port if it is closed, then let the worker send
/// `live/start` with the window's state text.
pub(crate) fn start(app: &mut OrganCraftApp, ctx: &egui::Context) {
    app.chat.open = true;
    if app.voice.worker.is_some() || app.voice.busy.is_some() || app.session.voice().is_some() {
        return;
    }
    let state = app.chat_state();
    let port = match &app.control {
        Some((p, _)) => *p,
        None => {
            let wake = ctx.clone();
            match control::listen_closable(0, move || wake.request_repaint()) {
                Ok((p, queue, closer)) => {
                    app.control = Some((p, queue));
                    app.control_error = None;
                    app.voice.port_for_voice = Some(closer);
                    p
                }
                Err(e) => {
                    app.voice.notice = Some(format!(
                        "Der Steuerport lie\u{df} sich nicht \u{f6}ffnen: {e}"
                    ));
                    return;
                }
            }
        }
    };
    let client = app.session.live_client();
    let v = &mut app.voice;
    v.clear_conversation();
    let args = StartArgs {
        port,
        state,
        mode: v.mode,
        audio: v.audio,
    };
    v.worker = Some(Worker::spawn(
        client.clone(),
        Some(args),
        0,
        Arc::clone(&v.heartbeat),
        ctx,
    ));
    v.client = Some(client);
    v.busy = Some(CONNECTING);
}

/// End the conversation here at once (so `speech.say` works again) and let the worker tell
/// SpeechCraft. `why` is shown in the panel.
pub(crate) fn stop(app: &mut OrganCraftApp, why: Option<String>) {
    let v = &mut app.voice;
    if let Some(w) = &v.worker {
        if w.cmd.send(Cmd::Stop).is_ok() {
            v.busy = Some("Beende ...");
        }
    }
    v.started = None;
    v.talking = false;
    v.state.clear();
    v.session_id = None;
    v.connecting = false;
    if v.busy == Some(CONNECTING) {
        v.busy = None;
    }
    if why.is_some() {
        v.notice = why;
    }
    v.focus = Some(Focus::Start);
    app.session.set_voice(None);
    close_voice_port(app);
}

fn close_voice_port(app: &mut OrganCraftApp) {
    if let Some(closer) = app.voice.port_for_voice.take() {
        app.control = None;
        // Closing wakes the listener with a local connection; keep that off the window thread.
        let _ = std::thread::Builder::new()
            .name("organcraft-control-close".into())
            .spawn(move || closer.close());
    }
}

/// One frame of the voice panel's work, drawn or not: take in worker replies, follow
/// sessions started or ended elsewhere, keep the mic gate and push to talk in step, write
/// finished lines to the transcript, and check whether SpeechCraft is there.
pub(crate) fn tick(app: &mut OrganCraftApp, ctx: &egui::Context) {
    receive(app);
    follow(app, ctx);
    if let Some(r) = app.voice.cleaning.as_ref().and_then(Task::poll) {
        let v = &mut app.voice;
        v.cleaning = None;
        v.offer_cleanup = false;
        v.notice = Some(match r {
            Ok(true) => "Das laufende Gespr\u{e4}ch wurde beendet.".to_owned(),
            Ok(false) => {
                "SpeechCraft f\u{fc}hrt kein Gespr\u{e4}ch f\u{fc}r OrganCraft.".to_owned()
            }
            Err(e) => e,
        });
    }
    // The organ sounds while the player plays or any voice still rings (held keys, key.play,
    // release tails after engine.panic): the mic gate stays closed then.
    let player = app.session.player().status();
    let ringing = app.session.engine().is_some_and(|e| e.voices() > 0);
    let sounding = (player.playing && !player.paused) || ringing;
    if let (Some(client), Some(v)) = (app.voice.client.as_ref(), app.session.voice_mut()) {
        v.sync_gate(client, sounding);
    }
    // The button sets this again in every frame it is drawn and held.
    let held = std::mem::take(&mut app.voice.button_held);
    let key_down = ctx.input(|i| i.key_down(actions::TALK_KEY));
    let want = app.session.voice().is_some()
        && app.voice.audio == AudioMode::Speaker
        && (key_down || held);
    if want != app.voice.talking {
        if let Some(w) = &app.voice.worker {
            let _ = w.talk.send(want);
        }
        app.voice.talking = want;
    }
    for (role, text) in std::mem::take(&mut app.voice.finals) {
        let msg = match role {
            Role::User => Msg::User { text },
            Role::Model => Msg::Assistant {
                text,
                tool_calls: Vec::new(),
            },
        };
        let _ =
            organcraft_core::chat::append_transcript(TRANSCRIPT_PROVIDER, TRANSCRIPT_MODEL, &msg);
    }
    // Checked whether or not the dock is open: `voice.status` answers from this check.
    if app.session.voice().is_none() && app.voice.worker.is_none() {
        check_availability(app, ctx);
    }
    if app.voice.started.is_some() {
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

fn receive(app: &mut OrganCraftApp) {
    let Some(w) = app.voice.worker.as_ref() else {
        return;
    };
    let mut replies = Vec::new();
    let mut gone = false;
    loop {
        match w.replies.try_recv() {
            Ok(r) => replies.push(r),
            Err(TryRecvError::Empty) => break,
            Err(TryRecvError::Disconnected) => {
                gone = true;
                break;
            }
        }
    }
    for r in replies {
        match r {
            Reply::Started(Ok(started)) => {
                // Accepted; the session is up once its `started` event arrives.
                let v = &mut app.voice;
                v.session_id = Some(started.id.clone());
                v.connecting = true;
                v.focus = Some(Focus::Stop);
                let mut s = VoiceSession::new(started.id, v.mode, v.audio);
                s.since = started.since;
                app.session.set_voice(Some(s));
            }
            Reply::Started(Err(e)) => {
                app.voice.offer_cleanup = voice::offers_cleanup(&e);
                app.voice.notice = Some(e);
                app.voice.busy = None;
                app.voice.worker = None;
                close_voice_port(app);
            }
            Reply::Mode(r) => {
                app.voice.busy = None;
                match r {
                    Ok(m) => {
                        app.voice.mode = m;
                        if let Some(s) = app.session.voice_mut() {
                            s.mode = m;
                        }
                    }
                    Err(e) => app.voice.notice = Some(e),
                }
            }
            Reply::Audio(r) => {
                app.voice.busy = None;
                match r {
                    Ok(a) => {
                        app.voice.audio = a;
                        if let Some(s) = app.session.voice_mut() {
                            s.audio = a;
                        }
                    }
                    Err(e) => app.voice.notice = Some(e),
                }
            }
            Reply::Events(Ok((events, next, status))) => {
                // SpeechCraft answered: `voice.status` need not ask it again for a while.
                app.session.set_voice_available(true, Instant::now());
                app.voice.poll_error = None;
                app.voice.apply(&events);
                if let Some(s) = app.session.voice_mut() {
                    s.since = next;
                }
                let v = &mut app.voice;
                if std::mem::take(&mut v.just_started) && v.connecting {
                    v.connecting = false;
                    if v.busy == Some(CONNECTING) {
                        v.busy = None;
                    }
                    v.started = Some(Instant::now());
                    LISTENING.clone_into(&mut v.state);
                }
                if v.ended.is_none() && v.session_id.is_some() && !ours_running(&status, v) {
                    v.ended = Some("SpeechCraft hat keine laufende Sitzung mehr".into());
                }
            }
            Reply::Events(Err(e)) => app.voice.poll_error = Some(e),
            Reply::Stopped => {
                app.voice.worker = None;
                app.voice.busy = None;
            }
        }
    }
    if gone && app.voice.worker.is_some() {
        app.voice.worker = None;
        app.voice.busy = None;
        if app.session.voice().is_some() || app.voice.started.is_some() {
            stop(
                app,
                Some("Die Verbindung zu SpeechCraft ist abgerissen.".into()),
            );
        }
    }
    if let Some(reason) = app.voice.ended.take() {
        if app.voice.session_id.is_some() {
            let text = end_text(&reason, app.voice.last_error.as_deref());
            let why = if app.voice.connecting {
                text
            } else {
                format!("Gespr\u{e4}ch beendet: {text}")
            };
            stop(app, Some(why));
        }
    }
}

/// SpeechCraft's status still shows this panel's session (active, same id when it has one).
fn ours_running(status: &Value, v: &VoicePanel) -> bool {
    if status.get("active").and_then(Value::as_bool) != Some(true) {
        return false;
    }
    match (status["session_id"].as_str(), v.session_id.as_deref()) {
        (Some(theirs), Some(ours)) => theirs == ours,
        _ => true,
    }
}

/// Follow `voice.start` and `voice.stop` that arrived on the control port.
fn follow(app: &mut OrganCraftApp, ctx: &egui::Context) {
    let busy = app.voice.busy.is_some();
    match app.session.voice() {
        Some(s) if app.voice.worker.is_none() && !busy => {
            let (since, mode, audio, id) = (s.since, s.mode, s.audio, s.id.clone());
            let client = app.session.live_client();
            let v = &mut app.voice;
            v.clear_conversation();
            v.mode = mode;
            v.audio = audio;
            // Started elsewhere (voice.start): up once its `started` event arrives.
            v.session_id = Some(id);
            v.connecting = true;
            v.busy = Some(CONNECTING);
            v.worker = Some(Worker::spawn(
                client.clone(),
                None,
                since,
                Arc::clone(&v.heartbeat),
                ctx,
            ));
            v.client = Some(client);
        }
        // Ended elsewhere (voice.stop), also while still connecting.
        None if app.voice.session_id.is_some() => stop(app, None),
        _ => {}
    }
}

/// Stamp the window's heartbeat while a conversation runs. Called from `eframe::App::logic`,
/// which runs before every frame and, every second, while the window is minimized; a window
/// stuck in a frame stops stamping, the worker stops polling and SpeechCraft's lease ends
/// the conversation.
pub(crate) fn heartbeat(app: &OrganCraftApp, ctx: &egui::Context) {
    if app.voice.worker.is_some() {
        app.voice.heartbeat.store(clock_ms(), Ordering::Relaxed);
        ctx.request_repaint_after(Duration::from_secs(1));
    }
}

fn check_availability(app: &mut OrganCraftApp, ctx: &egui::Context) {
    let v = &mut app.voice;
    if let Some(r) = v.checking.as_ref().and_then(Task::poll) {
        v.checking = None;
        let ok = r.unwrap_or(false);
        v.available = Some(ok);
        let now = Instant::now();
        v.checked_at = Some(now);
        app.session.set_voice_available(ok, now);
    }
    let v = &mut app.voice;
    if v.checking.is_none()
        && v.checked_at
            .is_none_or(|t| t.elapsed() >= AVAILABILITY_EVERY)
    {
        let client = app.session.live_client();
        v.checking = Some(Task::spawn(ctx, move || Ok(client.available())));
    }
    ctx.request_repaint_after(AVAILABILITY_EVERY);
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn said(role: &str, text: &str, last: bool) -> Value {
        json!({ "seq": 1, "kind": "transcript", "data": { "role": role, "text": text, "final": last } })
    }

    #[test]
    fn partial_pieces_and_their_final_make_one_line() {
        let mut p = VoicePanel::default();
        p.apply(&[
            said("model", "Mein ", false),
            said("model", "lieber ", false),
            said("model", "Herr", false),
        ]);
        assert_eq!(p.lines.len(), 1);
        p.apply(&[said("model", "Mein lieber Herr.", true)]);
        assert_eq!(p.lines, vec![(Role::Model, "Mein lieber Herr.".to_owned())]);
        assert_eq!(
            p.finals.len(),
            1,
            "the finished line goes to the transcript once"
        );
    }

    #[test]
    fn a_user_line_between_two_model_lines_makes_three_lines() {
        let mut p = VoicePanel::default();
        p.apply(&[
            said("model", "Guten ", false),
            said("model", "Guten Tag.", true),
            said("user", "Spielen ", false),
            said("user", "Spielen Sie etwas.", true),
            said("model", "Gern.", false),
        ]);
        let roles: Vec<Role> = p.lines.iter().map(|l| l.0).collect();
        assert_eq!(roles, vec![Role::Model, Role::User, Role::Model]);
    }

    #[test]
    fn a_final_replaces_pieces_split_by_the_other_side() {
        let mut p = VoicePanel::default();
        p.apply(&[
            said("model", "Wohl", false),
            said("user", "Ja", false),
            said("model", "an.", false),
            said("model", "Wohlan.", true),
        ]);
        assert_eq!(
            p.lines,
            vec![
                (Role::Model, "Wohlan.".to_owned()),
                (Role::User, "Ja".to_owned())
            ]
        );
    }

    #[test]
    fn state_events_set_the_state_line() {
        let mut p = VoicePanel::default();
        p.apply(&[json!({ "seq": 2, "kind": "state", "data": { "state": "gated", "reason": "external" } })]);
        assert_eq!(p.state, "wartet (Orgel spielt)");
        p.apply(&[json!({ "seq": 3, "kind": "state", "data": { "state": "listening" } })]);
        assert_eq!(p.state, "h\u{f6}rt zu");
    }

    #[test]
    fn state_words_carry_their_umlauts() {
        assert_eq!(state_text("listening", None), Some("h\u{f6}rt zu"));
        assert!(!state_text("listening", None).unwrap().contains("oe"));
    }

    #[test]
    fn another_sessions_end_is_ignored() {
        let mut p = VoicePanel {
            session_id: Some("new".into()),
            ..VoicePanel::default()
        };
        p.apply(&[json!({ "seq": 5, "kind": "session", "data": { "event": "ended", "reason": "stopped", "session_id": "old" } })]);
        assert!(p.ended.is_none(), "the earlier session's end is not ours");
        p.apply(&[json!({ "seq": 6, "kind": "session", "data": { "event": "started", "session_id": "new", "input_device": "Microphone (NVIDIA Broadcast)" } })]);
        assert!(p.just_started);
        assert_eq!(
            p.input_device.as_deref(),
            Some("Microphone (NVIDIA Broadcast)")
        );
        p.apply(&[json!({ "seq": 7, "kind": "session", "data": { "event": "ended", "reason": "stopped", "session_id": "new" } })]);
        assert_eq!(p.ended.as_deref(), Some("stopped"));
    }

    #[test]
    fn end_reasons_read_as_german() {
        assert_eq!(
            end_text("app_gone", None),
            "OrganCraft war nicht erreichbar"
        );
        assert_eq!(
            end_text("connection_lost", None),
            "Verbindung zu Gemini verloren"
        );
        assert_eq!(end_text("stopped", None), "beendet");
        assert!(end_text("no_key", None).contains("--set-gemini-key"));
        let mic = "Mikrofon X \u{f6}ffnet nicht (von anderer App belegt?).";
        assert_eq!(end_text("mic", Some(mic)), mic);
        assert!(end_text("mic", None).contains("SPEECHCRAFT_LIVE_MIC"));
        assert_eq!(end_text("weird", None), "weird");
    }

    #[test]
    fn a_status_for_another_session_is_not_ours() {
        let p = VoicePanel {
            session_id: Some("s2".into()),
            ..VoicePanel::default()
        };
        assert!(ours_running(
            &json!({"active": true, "session_id": "s2"}),
            &p
        ));
        assert!(!ours_running(
            &json!({"active": true, "session_id": "s1"}),
            &p
        ));
        assert!(!ours_running(&json!({"active": false}), &p));
    }

    #[test]
    fn a_reconnect_without_a_handle_says_he_lost_the_thread() {
        let mut p = VoicePanel {
            session_id: Some("s1".into()),
            ..VoicePanel::default()
        };
        p.apply(&[json!({ "seq": 8, "kind": "session", "data": { "event": "resumed", "session_id": "s1" } })]);
        assert!(
            p.notice.is_none(),
            "a resumed conversation keeps its context"
        );
        p.apply(&[json!({ "seq": 9, "kind": "session", "data": { "event": "resumed", "reason": "no_handle", "session_id": "s1" } })]);
        let n = p.notice.as_deref().unwrap_or_default();
        assert!(
            n.contains("Gespr\u{e4}ch ist ihm nicht mehr bekannt"),
            "{n}"
        );
    }

    #[test]
    fn polling_stops_when_the_window_has_not_run_for_ten_seconds() {
        assert!(window_alive(20_000, 19_000));
        assert!(window_alive(20_000, 20_000));
        assert!(!window_alive(20_000, 9_000));
        assert!(
            window_alive(5, 10),
            "a beat stamped after the clock reading counts"
        );
    }

    #[test]
    fn panel_focus_moves_only_when_she_is_not_working_elsewhere() {
        let gone = egui::Id::unique("start");
        assert!(may_take_focus(None, Some(gone)));
        assert!(may_take_focus(Some(gone), Some(gone)));
        assert!(!may_take_focus(
            Some(egui::Id::unique("chat input")),
            Some(gone)
        ));
    }

    // ---- the drawn panel, headless ----

    use crate::Settings;
    use egui::accesskit::Live;
    use egui_kittest::kittest::{NodeT, Queryable};
    use egui_kittest::Harness;

    fn panel_harness(app: OrganCraftApp) -> Harness<'static, OrganCraftApp> {
        Harness::builder()
            .with_size(egui::Vec2::new(420.0, 600.0))
            .build_ui_state(
                |ui, app: &mut OrganCraftApp| {
                    let skin = *app.skin();
                    let mut v = std::mem::take(&mut app.voice);
                    v.ui(ui, app, &skin);
                    app.voice = v;
                },
                app,
            )
    }

    /// A worker whose replies the test sends; its command channel stays open.
    fn fake_worker(app: &mut OrganCraftApp) -> (Sender<Reply>, Receiver<Cmd>) {
        let (cmd_tx, cmd_rx) = mpsc::channel();
        let (reply_tx, reply_rx) = mpsc::channel();
        let (talk_tx, _talk_rx) = mpsc::channel();
        app.voice.worker = Some(Worker {
            cmd: cmd_tx,
            replies: reply_rx,
            talk: talk_tx,
        });
        (reply_tx, cmd_rx)
    }

    #[test]
    fn focus_follows_the_conversation_and_notices_are_announced() {
        let mut app = OrganCraftApp::headless(Settings::default());
        app.voice.available = Some(true);
        let mut h = panel_harness(app);
        h.run();
        h.get_by_label(START_LABEL).focus();
        h.run();
        // She starts: SpeechCraft accepts, then reports the session up.
        let (replies, _cmds) = fake_worker(h.state_mut());
        replies
            .send(Reply::Started(Ok(Started {
                id: "s1".into(),
                since: 0,
            })))
            .unwrap();
        receive(h.state_mut());
        h.run();
        assert!(
            h.get_by_label("Beenden").accesskit_node().is_focused(),
            "focus goes to Beenden while connecting"
        );
        let up = json!({ "seq": 1, "kind": "session", "data": { "event": "started", "session_id": "s1", "input_device": "Mic X" } });
        replies
            .send(Reply::Events(Ok((
                vec![up],
                1,
                json!({ "active": true, "session_id": "s1" }),
            ))))
            .unwrap();
        receive(h.state_mut());
        h.run();
        assert!(
            h.get_by_label("Beenden").accesskit_node().is_focused(),
            "Beenden keeps focus once the session is up"
        );
        assert_eq!(
            h.get_by_label("Mikrofon: Mic X").accesskit_node().live(),
            Live::Polite
        );
        // The hold button works by keyboard while it has focus.
        h.get_by_label(&talk_label()).focus();
        h.run();
        h.key_down(egui::Key::Space);
        // `tick` (not run here) would send the press; until then the panel keeps repainting.
        h.run_steps(2);
        assert!(h.state().voice.button_held, "Space held acts like F12");
        h.key_up(egui::Key::Space);
        h.run();
        assert!(!h.state().voice.button_held);
        // It ends: the end notice is announced and focus returns to the start button.
        h.get_by_label("Beenden").focus();
        h.run();
        stop(h.state_mut(), Some("Gespr\u{e4}ch beendet: beendet".into()));
        replies.send(Reply::Stopped).unwrap();
        receive(h.state_mut());
        h.run();
        h.run();
        assert_eq!(
            h.get_by_label("Gespr\u{e4}ch beendet: beendet")
                .accesskit_node()
                .live(),
            Live::Polite
        );
        assert!(
            h.get_by_label(START_LABEL).accesskit_node().is_focused(),
            "focus returns to the start button"
        );
    }

    #[test]
    fn a_session_end_is_noted_with_its_reason() {
        let mut p = VoicePanel::default();
        p.apply(&[json!({ "seq": 4, "kind": "session", "data": { "event": "ended", "reason": "app_gone" } })]);
        assert_eq!(p.ended.as_deref(), Some("app_gone"));
    }
}
