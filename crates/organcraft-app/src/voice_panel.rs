//! The voice panel at the top of the chat dock: a spoken conversation with Johann Sebastian
//! through SpeechCraft. Every call to SpeechCraft runs on the panel's worker threads (each one
//! is bounded at 2 s); the window only reads what the workers send back, so it never waits.
//! `apply` turns SpeechCraft's events into transcript lines and the state line.

use crate::actions;
use crate::shell::ERROR;
use crate::skins::Skin;
use crate::tasks::Task;
use crate::OrganCraftApp;
use eframe::egui::{self, RichText};
use organcraft_core::control::{self, ControlCloser};
use organcraft_core::llm::Msg;
use organcraft_core::voice::{AudioMode, LiveClient, VoiceMode, VoiceSession};
use serde_json::Value;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender, TryRecvError};
use std::time::{Duration, Instant};

/// How often the worker asks SpeechCraft for new events while a conversation runs.
const POLL: Duration = Duration::from_millis(150);
/// How often the panel checks whether SpeechCraft is there while no conversation runs.
const AVAILABILITY_EVERY: Duration = Duration::from_secs(5);
const START_LABEL: &str = "Mit Johann Sebastian sprechen";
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
    Mode(VoiceMode),
    Audio(AudioMode),
}

/// Requests for the worker thread.
enum Cmd {
    Mode(VoiceMode),
    Audio(AudioMode),
    Stop,
}

/// What the worker thread sends back.
enum Reply {
    Started(Result<String, String>),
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
    fn spawn(
        client: LiveClient,
        start: Option<StartArgs>,
        since: u64,
        ctx: &egui::Context,
    ) -> Self {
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
                if let Some(s) = start {
                    let r = client.start(s.port, &s.state, s.mode, s.audio);
                    let ok = r.is_ok();
                    send(Reply::Started(r));
                    if !ok {
                        return;
                    }
                }
                let mut since = since;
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
    /// The state line: hoert zu, spricht, denkt, wartet, verbindet neu.
    pub(crate) state: String,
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
    /// The hold button was held down in the last drawn frame.
    button_held: bool,
    pending: Vec<Intent>,
}

impl Default for VoicePanel {
    fn default() -> Self {
        Self {
            lines: Vec::new(),
            state: String::new(),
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
            pending: Vec::new(),
        }
    }
}

/// The state line's words for a SpeechCraft state, None for a state it does not know.
fn state_text(state: &str, reason: Option<&str>) -> Option<&'static str> {
    Some(match (state, reason) {
        ("listening", _) => "hoert zu",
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
                    if d["event"] == "ended" {
                        self.ended = Some(d["reason"].as_str().unwrap_or("beendet").to_owned());
                    }
                }
                "error" => self.notice = d["message"].as_str().map(str::to_owned),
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
                    if r.clicked() {
                        self.pending.push(Intent::Start);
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
                    ui.add(egui::Label::new(RichText::new(e).color(ERROR)).wrap());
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
        ui.horizontal_wrapped(|ui| {
            if self.audio == AudioMode::Speaker {
                let r = ui.add(
                    egui::Button::new(talk_label())
                        .sense(egui::Sense::click_and_drag())
                        .selected(self.talking),
                );
                self.button_held = r.is_pointer_button_down_on();
                if self.button_held != self.talking {
                    ui.ctx().request_repaint();
                }
            }
            if ui.button("Beenden").clicked() {
                self.pending.push(Intent::Stop);
            }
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
    v.worker = Some(Worker::spawn(client.clone(), Some(args), 0, ctx));
    v.client = Some(client);
    v.busy = Some("Verbinde mit SpeechCraft ...");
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
    if why.is_some() {
        v.notice = why;
    }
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
    let player = app.session.player().status();
    let sounding = player.playing && !player.paused;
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
    if app.chat.open && app.session.voice().is_none() && app.voice.worker.is_none() {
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
            Reply::Started(Ok(id)) => {
                let v = &mut app.voice;
                v.busy = None;
                v.started = Some(Instant::now());
                "hoert zu".clone_into(&mut v.state);
                app.session
                    .set_voice(Some(VoiceSession::new(id, v.mode, v.audio)));
            }
            Reply::Started(Err(e)) => {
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
                app.voice.poll_error = None;
                app.voice.apply(&events);
                if let Some(s) = app.session.voice_mut() {
                    s.since = next;
                }
                if status.get("active").and_then(Value::as_bool) == Some(false)
                    && app.voice.ended.is_none()
                {
                    app.voice.ended = Some("SpeechCraft hat keine laufende Sitzung mehr".into());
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
        if app.session.voice().is_some() {
            stop(app, Some(format!("Gespr\u{e4}ch beendet: {reason}")));
        }
    }
}

/// Follow `voice.start` and `voice.stop` that arrived on the control port.
fn follow(app: &mut OrganCraftApp, ctx: &egui::Context) {
    let busy = app.voice.busy.is_some();
    match app.session.voice() {
        Some(s) if app.voice.worker.is_none() && !busy => {
            let (since, mode, audio) = (s.since, s.mode, s.audio);
            let client = app.session.live_client();
            let v = &mut app.voice;
            v.clear_conversation();
            v.mode = mode;
            v.audio = audio;
            v.started = Some(Instant::now());
            v.worker = Some(Worker::spawn(client.clone(), None, since, ctx));
            v.client = Some(client);
        }
        None if app.voice.started.is_some() && !busy => stop(app, None),
        _ => {}
    }
}

fn check_availability(app: &mut OrganCraftApp, ctx: &egui::Context) {
    let v = &mut app.voice;
    if let Some(r) = v.checking.as_ref().and_then(Task::poll) {
        v.checking = None;
        v.available = Some(r.unwrap_or(false));
        v.checked_at = Some(Instant::now());
    }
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
        assert_eq!(p.state, "hoert zu");
    }

    #[test]
    fn a_session_end_is_noted_with_its_reason() {
        let mut p = VoicePanel::default();
        p.apply(&[json!({ "seq": 4, "kind": "session", "data": { "event": "ended", "reason": "app_gone" } })]);
        assert_eq!(p.ended.as_deref(), Some("app_gone"));
    }
}
