//! OrganCraft L3: the window. A craft workstation shell (menu bar, tab bar, status bar, command
//! palette, Help Center, Settings) around the console. Drawknobs, keyboards and pedalboard are
//! drawn from the loaded organ; every lit key, level and MIDI count is read back from the engine.
//!
//! Every change (stops, couplers, keys) goes through `Session::execute`, the same command
//! catalog the CLI and the MCP server use. With `--control PORT` the window also runs commands
//! that arrive on that port, so an agent's actions show on the console. Organs load on a worker
//! thread so the window stays responsive and shows progress.
#![forbid(unsafe_code)]
// No console window beside the app when it is started from the Start menu.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![deny(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::todo,
    clippy::unimplemented
)]
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod actions;
mod chat_dock;
mod console;
mod export;
mod help;
mod library;
mod llm_page;
mod midi_monitor;
mod music;
mod onboard;
mod organ_page;
mod pages;
mod photo_console;
mod sampleset_page;
mod score;
mod shell;
mod skins;
mod tasks;
mod voice_panel;
mod welcome;

use actions::Action;
use console::{Act, Snapshot};
use eframe::egui::{self, Color32, Pos2, Stroke, Vec2};
use library::LibraryEntry;
use organcraft_core::bus::Session;
use organcraft_core::control::{self, ControlRequest};
use organcraft_core::engine::{self, Engine, EngineStatus, LoadProgress, LoadReport, LoadedOrgan};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use skins::SKINS;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Receiver;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum Page {
    #[default]
    Console,
    Library,
    Midi,
    Music,
    Demo,
    Organs,
    Llm,
    Score,
    Organ,
    SampleSet,
    Settings,
    Help,
}

impl Page {
    pub(crate) const ALL: [(Page, &'static str, &'static str); 12] = [
        (Page::Console, "Console", "F2"),
        (Page::Library, "Library", "F3"),
        (Page::Midi, "MIDI", "F4"),
        (Page::Music, "Music", "F5"),
        (Page::Demo, "Demo", "F6"),
        (Page::Organs, "Find Organs", "F7"),
        (Page::Llm, "LLM & AI", "F8"),
        (Page::Score, "Score", "F9"),
        (Page::Organ, "Organ", "F10"),
        (Page::SampleSet, "Sample Set", "F11"),
        (Page::Settings, "Settings", "Ctrl+,"),
        (Page::Help, "Help Center", "Shift+F1"),
    ];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum StatusBar {
    #[default]
    Bottom,
    Top,
    Off,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Dialog {
    Palette,
    Shortcuts,
    Licenses,
    About,
    /// Asks before `combo.load_odf`.
    RestoreCombinations,
}

/// Saved in `%LOCALAPPDATA%\organcraft\ui.json`. Missing fields take their defaults, so a file
/// written by an older version still loads.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Settings {
    pub skin: usize,
    /// Dark skin to return to from the light one.
    pub last_dark_skin: usize,
    pub follow_system_theme: bool,
    pub master: f32,
    pub zoom: f32,
    pub status_bar: StatusBar,
    pub tab_bar: bool,
    pub last_organ: Option<PathBuf>,
    pub recent: Vec<PathBuf>,
    pub extra_folders: Vec<PathBuf>,
    /// The step-by-step setup has been finished or skipped.
    pub onboarded: bool,
    /// The welcome screen opens at start.
    pub show_welcome: bool,
    /// The sample set ledger last opened on the Sample Set page.
    pub last_ledger: Option<PathBuf>,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            skin: 0,
            last_dark_skin: 0,
            follow_system_theme: false,
            master: 0.25,
            zoom: 1.0,
            status_bar: StatusBar::Bottom,
            tab_bar: true,
            last_organ: None,
            recent: Vec::new(),
            extra_folders: Vec::new(),
            onboarded: false,
            show_welcome: true,
            last_ledger: None,
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("organcraft").join("ui.json"))
}

fn read_settings() -> Settings {
    let mut s: Settings = settings_path()
        .and_then(|p| std::fs::read_to_string(p).ok())
        .and_then(|t| serde_json::from_str(&t).ok())
        .unwrap_or_default();
    s.skin = s.skin.min(SKINS.len() - 1);
    s.last_dark_skin = s.last_dark_skin.min(SKINS.len() - 1);
    s.master = s.master.clamp(0.02, 1.0);
    s.zoom = s.zoom.clamp(0.6, 2.5);
    s
}

/// A `key.play` from the control port: the key is down now and comes up at `release_at`, so
/// the window keeps drawing (and shows the lit key) while the note sounds.
struct HeldNote {
    release_at: Instant,
    manual: usize,
    note: u8,
    held_ms: u64,
    request: ControlRequest,
}

/// An organ being read on a worker thread.
pub(crate) struct Loading {
    pub path: PathBuf,
    pub progress: Arc<LoadProgress>,
    rx: Receiver<Result<LoadedOrgan, String>>,
    pub started: Instant,
}

pub(crate) struct OrganCraftApp {
    pub session: Session,
    pub control: Option<(u16, Receiver<ControlRequest>)>,
    pub control_error: Option<String>,
    held: Vec<HeldNote>,
    /// Keys pressed from the window that come up by themselves (test note).
    timed: Vec<(Instant, usize, u8)>,
    pub engine_error: Option<String>,
    pub report: Option<LoadReport>,
    pub loaded_path: Option<PathBuf>,
    pub error: Option<String>,
    pub status: Option<EngineStatus>,
    pub peak_hold: f32,
    mouse_key: Option<(usize, u8)>,
    setter_active: bool,
    pub settings: Settings,
    applied_skin: Option<usize>,
    applied_zoom: Option<f32>,
    pub library: Vec<LibraryEntry>,
    pub library_filter: String,
    pub path_input: String,
    pub focus_path_input: bool,
    pub folder_input: String,
    /// The tonewheel voice was switched on because no organ was there at start, so the first
    /// key press makes a sound; it goes off again when an organ loads.
    pub tonewheel_auto: bool,
    /// A key of the tonewheel keyboard held with the mouse while no organ is loaded.
    tw_mouse_key: Option<u8>,
    /// A starter organ being downloaded (Welcome and the Library offer them).
    pub starter: Option<onboard::StarterDownload>,
    pub midi_seen: Vec<u64>,
    pub midi_flash: Vec<f32>,
    pub monitor: midi_monitor::Monitor,
    /// A channel route added on the MIDI page and not yet given a destination.
    pub pending_route: Option<(usize, u8)>,
    midi_polled: Option<Instant>,
    /// "MIDI input connected: X", and since when.
    pub midi_notice: Option<(String, Instant)>,
    pub page: Page,
    pub help_tab: usize,
    pub settings_section: usize,
    pub dialog: Option<Dialog>,
    pub palette_query: String,
    pub palette_selected: usize,
    pub loading: Option<Loading>,
    pub inputs: Option<Result<Value, String>>,
    all_stops_after_load: bool,
    /// Path whose load should not be saved as "last organ" (tests, smoke).
    persist: bool,
    pub music: music::MusicState,
    pub score: score::ScoreState,
    pub organ_page: organ_page::OrganPageState,
    pub sampleset: sampleset_page::SampleSetState,
    pub onboard: onboard::Onboard,
    pub welcome_open: bool,
    /// WAV files being written.
    pub exports: Vec<export::Export>,
    pub llm: llm_page::LlmState,
    pub chat: chat_dock::ChatDock,
    pub voice: voice_panel::VoicePanel,
    pub photo_console: photo_console::PhotoConsoleState,
    pub show_photo_console: bool,
    /// Sound outputs for Settings > Audio.
    pub outputs: pages::SoundOutputs,
}

impl OrganCraftApp {
    /// A window with no engine, no library scan and default settings: for tests and `--smoke`.
    fn headless(settings: Settings) -> Self {
        Self {
            // Tests and --smoke never touch the real MIDI library.
            session: Session::new().with_library_dir(
                std::env::temp_dir()
                    .join(format!("organcraft-headless-midi-{}", std::process::id())),
            ),
            control: None,
            control_error: None,
            held: Vec::new(),
            timed: Vec::new(),
            engine_error: None,
            report: None,
            loaded_path: None,
            error: None,
            status: None,
            peak_hold: 0.0,
            mouse_key: None,
            setter_active: false,
            settings,
            applied_skin: None,
            applied_zoom: None,
            library: Vec::new(),
            library_filter: String::new(),
            path_input: String::new(),
            focus_path_input: false,
            folder_input: String::new(),
            tonewheel_auto: false,
            tw_mouse_key: None,
            starter: None,
            midi_seen: Vec::new(),
            midi_flash: Vec::new(),
            monitor: midi_monitor::Monitor::default(),
            pending_route: None,
            midi_polled: None,
            midi_notice: None,
            page: Page::Console,
            help_tab: 0,
            settings_section: 0,
            dialog: None,
            palette_query: String::new(),
            palette_selected: 0,
            loading: None,
            inputs: None,
            all_stops_after_load: false,
            persist: false,
            music: music::MusicState::default(),
            score: score::ScoreState::default(),
            organ_page: organ_page::OrganPageState::default(),
            sampleset: sampleset_page::SampleSetState::default(),
            onboard: onboard::Onboard::default(),
            welcome_open: false,
            exports: Vec::new(),
            llm: llm_page::LlmState::default(),
            chat: chat_dock::ChatDock::default(),
            voice: voice_panel::VoicePanel::default(),
            photo_console: photo_console::PhotoConsoleState::default(),
            show_photo_console: false,
            outputs: pages::SoundOutputs::default(),
        }
    }

    fn new() -> Self {
        let settings = read_settings();
        let mut app = Self::headless(settings);
        app.persist = true;
        app.session = Session::new();
        app.llm = llm_page::LlmState::load();
        app.chat.open = true;
        match Engine::start() {
            Ok(mut e) => {
                e.open_midi();
                e.set_master_gain(app.settings.master);
                app.session = Session::with_engine(e);
            }
            Err(e) => app.engine_error = Some(e.to_string()),
        }
        app.library = library::scan_all(&app.settings.extra_folders);
        if app.library.is_empty() {
            app.page = Page::Library;
        }
        app.welcome_open = app.settings.show_welcome;
        app
    }

    pub(crate) fn skin(&self) -> &'static skins::Skin {
        &SKINS[self.settings.skin.min(SKINS.len() - 1)]
    }

    pub(crate) fn save_settings(&self) {
        if !self.persist {
            return;
        }
        let Some(p) = settings_path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Ok(text) = serde_json::to_string_pretty(&self.settings) {
            let _ = std::fs::write(p, text);
        }
    }

    pub(crate) fn organ_loaded(&self) -> bool {
        self.report.is_some()
    }

    /// A piece can sound: an organ is loaded, or the built-in tonewheel voice is on.
    pub(crate) fn can_play(&self) -> bool {
        self.organ_loaded()
            || self
                .session
                .engine()
                .is_some_and(|e| e.tonewheel_state().enabled)
    }

    /// Run one catalog command for the person at the window. Failures go to the error line.
    pub(crate) fn exec(&mut self, id: &str, params: &Value) -> Option<Value> {
        match self.session.execute(id, params) {
            Ok(v) => Some(v),
            Err(e) => {
                self.error = Some(e.to_string());
                None
            }
        }
    }

    /// Take over what the session knows after an organ was loaded, by the person or an agent.
    fn adopt_loaded_organ(&mut self) {
        let Some((path, report)) = self.session.last_load().cloned() else {
            return;
        };
        self.report = Some(report);
        self.loaded_path = Some(path.clone());
        self.error = None;
        // A freshly loaded organ starts at the engine's gain; keep the window's setting.
        if let Some(e) = self.session.engine() {
            e.set_master_gain(self.settings.master);
        }
        self.settings.recent.retain(|p| p != &path);
        self.settings.recent.insert(0, path.clone());
        self.settings.recent.truncate(8);
        self.settings.last_organ = Some(path);
        self.save_settings();
        if std::mem::take(&mut self.tonewheel_auto) {
            self.exec("tonewheel.mode", &json!({ "on": false }));
        }
        if std::mem::take(&mut self.all_stops_after_load) {
            self.exec("stop.set_all", &json!({ "on": true }));
        }
    }

    /// Start loading an organ on a worker thread. The organ playing now keeps playing until the
    /// new one is ready.
    pub(crate) fn begin_load(&mut self, path: &Path) {
        if self.loading.is_some() {
            self.error = Some("An organ is already loading; wait for it to finish.".to_owned());
            return;
        }
        let Some(rate) = self.session.engine().map(|e| e.sample_rate()) else {
            self.error = Some(match &self.engine_error {
                Some(e) => format!("No audio engine ({e}), so nothing can be loaded."),
                None => "No audio engine, so nothing can be loaded.".to_owned(),
            });
            return;
        };
        if !organcraft_core::source::exists(path) {
            self.error = Some(format!("No such file: {}", path.display()));
            return;
        }
        let progress = Arc::new(LoadProgress::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let (p, worker_path) = (Arc::clone(&progress), path.to_owned());
        let spawned = std::thread::Builder::new()
            .name("organcraft-load".into())
            .spawn(move || {
                let result = engine::load_organ_with_progress(&worker_path, rate, &p)
                    .map_err(|e| e.to_string());
                let _ = tx.send(result);
            });
        match spawned {
            Ok(_) => {
                self.error = None;
                self.loading = Some(Loading {
                    path: path.to_owned(),
                    progress,
                    rx,
                    started: Instant::now(),
                });
            }
            Err(e) => self.error = Some(format!("Could not start loading: {e}")),
        }
    }

    fn poll_load(&mut self, ctx: &egui::Context) {
        // Another sound device or buffer size is a new engine without an organ: load it again.
        if self.loading.is_none() && self.session.last_load().is_none() {
            if let Some(e) = self.session.engine() {
                if let Some(path) = self.loaded_path.take() {
                    e.set_master_gain(self.settings.master);
                    self.report = None;
                    self.begin_load(&path);
                }
            }
        }
        let Some(loading) = &self.loading else { return };
        match loading.rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(50));
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                self.loading = None;
                self.error = Some("Loading stopped without a result.".to_owned());
            }
            Ok(result) => {
                let path = loading.path.clone();
                self.loading = None;
                match result.and_then(|organ| {
                    self.session
                        .install_loaded(path.clone(), organ)
                        .map_err(|e| e.to_string())
                }) {
                    Ok(_) => self.adopt_loaded_organ(),
                    Err(e) => self.error = Some(format!("{}: {e}", path.display())),
                }
            }
        }
    }

    pub(crate) fn start_control(&mut self, port: u16, ctx: egui::Context) {
        match control::listen(port, move || ctx.request_repaint()) {
            Ok((bound, queue)) => {
                self.control = Some((bound, queue));
                self.control_error = None;
            }
            Err(e) => self.control_error = Some(format!("Control port {port} not opened: {e}")),
        }
    }

    /// `ui.state`, `ui.page`, `ui.skin`, `ui.zoom` from the control port.
    fn ui_command(&mut self, ctx: &egui::Context, what: &str, p: &Value) -> Result<Value, String> {
        let text = |k: &str| {
            p.get(k)
                .and_then(Value::as_str)
                .map(|s| s.trim().to_ascii_lowercase())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("missing '{k}'"))
        };
        match what {
            "state" => {}
            "page" if text("page")? == "welcome" => self.welcome_open = true,
            "page" => {
                let want = text("page")?;
                let page = Page::ALL
                    .iter()
                    .find(|(_, label, _)| label.to_ascii_lowercase().starts_with(&want))
                    .ok_or_else(|| {
                        format!("no page '{want}': console, library, midi, music, demo, find, llm, score, organ, sample, settings, help")
                    })?;
                self.page = page.0;
                self.welcome_open = false;
                self.onboard.open = false;
            }
            "skin" => {
                let want = text("skin")?;
                let i = SKINS
                    .iter()
                    .position(|s| s.name.to_ascii_lowercase().starts_with(&want))
                    .ok_or_else(|| format!("no skin '{want}'; ui.state lists them"))?;
                self.settings.follow_system_theme = false;
                self.settings.skin = i;
                self.save_settings();
            }
            "zoom" => {
                let z = p
                    .get("zoom")
                    .and_then(Value::as_f64)
                    .ok_or("missing 'zoom' (a number, 0.6 to 2.5)")?;
                if !(0.6..=2.5).contains(&z) {
                    return Err(format!("zoom {z} is outside 0.6 to 2.5"));
                }
                ctx.set_zoom_factor(z as f32);
            }
            other => return Err(format!("unknown window command ui.{other}")),
        }
        ctx.request_repaint();
        let label = Page::ALL
            .iter()
            .find(|(pg, _, _)| *pg == self.page)
            .map_or("", |p| p.1);
        Ok(json!({
            "page": label,
            "welcome_open": self.welcome_open,
            "skin": self.skin().name,
            "zoom": ctx.zoom_factor(),
            "pages": Page::ALL.iter().map(|p| p.1).collect::<Vec<_>>(),
            "skins": SKINS.iter().map(|s| s.name).collect::<Vec<_>>(),
        }))
    }

    /// Run the commands waiting on the control port, and release notes whose time is up.
    fn serve_control(&mut self, ctx: &egui::Context) {
        let waiting: Vec<ControlRequest> = self
            .control
            .as_ref()
            .map_or_else(Vec::new, |(_, queue)| queue.try_iter().collect());
        for request in waiting {
            if let Some(what) = request.command.strip_prefix("ui.") {
                // Window commands: answered here, not by the session (which has no window).
                if what == "screenshot" {
                    match screenshot_target(&request.params) {
                        Ok(path) => {
                            // egui reads the next drawn frame and calls back with it.
                            ctx.request_screenshot(move |image| {
                                request.answer(save_png(&image, &path));
                            });
                            ctx.request_repaint();
                        }
                        Err(e) => request.answer(Err(e)),
                    }
                } else {
                    let what = what.to_owned();
                    let result = self.ui_command(ctx, &what, &request.params);
                    request.answer(result);
                }
                continue;
            }
            if request.command == "play.render" {
                export::for_agent(self, ctx, request);
                continue;
            }
            if request.command == "key.play" {
                // Press now, answer when the note is released, without stalling the window.
                match self.session.execute("key.press", &request.params) {
                    Ok(pressed) => {
                        let held_ms = request.params["ms"]
                            .as_u64()
                            .unwrap_or(1_000)
                            .clamp(200, 10_000);
                        self.held.push(HeldNote {
                            release_at: Instant::now() + Duration::from_millis(held_ms),
                            manual: pressed["manual"].as_u64().unwrap_or(0) as usize,
                            note: pressed["note"].as_u64().unwrap_or(0) as u8,
                            held_ms,
                            request,
                        });
                    }
                    Err(e) => request.answer(Err(e.to_string())),
                }
                continue;
            }
            let result = self.session.execute(&request.command, &request.params);
            if result.is_ok() {
                match request.command.as_str() {
                    "organ.load" => self.adopt_loaded_organ(),
                    "engine.gain" => {
                        if let Some(g) = request.params["gain"].as_f64() {
                            self.settings.master = g as f32;
                        }
                    }
                    _ => {}
                }
            }
            request.answer(result.map_err(|e| e.to_string()));
        }
        let now = Instant::now();
        let (due, still): (Vec<_>, Vec<_>) = std::mem::take(&mut self.held)
            .into_iter()
            .partition(|h| h.release_at <= now);
        self.held = still;
        for h in due {
            let answer = match self.session.engine() {
                Some(e) => {
                    let st = e.status();
                    e.key(h.manual, h.note, false);
                    Ok(json!({
                        "manual": h.manual, "note": h.note, "held_ms": h.held_ms,
                        "voices_while_held": st.voices, "peak_while_held": st.peak,
                        "silent": st.voices == 0,
                    }))
                }
                None => Err("the audio engine went away while the note was held".to_string()),
            };
            h.request.answer(answer);
        }
        let (due, still): (Vec<_>, Vec<_>) = std::mem::take(&mut self.timed)
            .into_iter()
            .partition(|t| t.0 <= now);
        self.timed = still;
        for (_, manual, note) in due {
            self.exec("key.release", &json!({ "manual": manual, "note": note }));
        }
        if !self.held.is_empty() || !self.timed.is_empty() {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
    }

    pub(crate) fn snapshot(&self) -> Snapshot {
        let (generals_set, stepper_index, stepper_count, can_undo, can_redo) =
            self.session.combo_summary();
        let setter_active = self.setter_active;
        self.session.engine().map_or_else(Snapshot::default, |e| {
            let (temp, a4_hz, _) = e.tuning();
            let tw = e.tonewheel_state();
            let temperament = serde_json::to_value(temp)
                .ok()
                .and_then(|v| v.as_str().map(str::to_owned))
                .unwrap_or_else(|| "equal".to_owned());
            Snapshot {
                stops: e.stops(),
                manuals: e.manuals(),
                couplers: e.couplers(),
                tremulants: e.tremulants(),
                switches: e.switches(),
                enclosures: e.enclosures(),
                keys_down: e.keys_down(),
                setter_active,
                generals_set,
                general_names: self.session.odf_general_names(),
                divisionals_set: self.session.divisional_slots(),
                stepper_index,
                stepper_count,
                can_undo,
                can_redo,
                reverb_wet: e.reverb().0,
                crescendo: e.crescendo(),
                ir_name: e
                    .ir_status()
                    .0
                    .and_then(|p| p.file_name().map(|n| n.to_string_lossy().into_owned())),
                temperament,
                a4_hz,
                tw_enabled: tw.enabled,
                tw_drawbars: tw.drawbars,
                tw_rotary_fast: tw.rotary_fast,
                tw_perc_on: tw.perc_on,
                tw_perc_third: tw.perc_third,
                tw_drive: tw.drive,
                tw_vibrato: tw.vibrato.to_owned(),
            }
        })
    }

    fn apply_appearance(&mut self, ctx: &egui::Context) {
        if self.settings.follow_system_theme {
            let want = match ctx.system_theme() {
                Some(egui::Theme::Light) => skins::first_light(),
                Some(egui::Theme::Dark) => self.settings.last_dark_skin,
                None => self.settings.skin,
            };
            self.settings.skin = want;
        }
        if self.applied_skin != Some(self.settings.skin) {
            let s = self.skin();
            ctx.set_visuals(skins::visuals(s));
            self.applied_skin = Some(self.settings.skin);
        }
        // Ctrl + mouse wheel zoom (craft fleet rule). Ctrl+plus/minus/0 are handled by egui.
        let wheel = ctx.input(|i| i.zoom_delta());
        if (wheel - 1.0).abs() > f32::EPSILON {
            ctx.set_zoom_factor((ctx.zoom_factor() * wheel).clamp(0.6, 2.5));
        }
        if self.applied_zoom.is_none() {
            ctx.set_zoom_factor(self.settings.zoom);
        }
        let zoom = ctx.zoom_factor();
        if self.applied_zoom != Some(zoom) {
            self.applied_zoom = Some(zoom);
            if (self.settings.zoom - zoom).abs() > 0.001 {
                self.settings.zoom = zoom;
                self.save_settings();
            }
        }
    }

    fn refresh_status(&mut self) {
        let Some(st) = self.session.engine().map(Engine::status) else {
            return;
        };
        self.peak_hold = (self.peak_hold * 0.9).max(st.peak);
        self.midi_seen.resize(st.midi_ports.len(), 0);
        self.midi_flash.resize(st.midi_ports.len(), 0.0);
        for (i, p) in st.midi_ports.iter().enumerate() {
            self.midi_flash[i] = if p.messages != self.midi_seen[i] {
                1.0
            } else {
                self.midi_flash[i] * 0.85
            };
            self.midi_seen[i] = p.messages;
        }
        self.status = Some(st);
    }

    pub(crate) fn set_master(&mut self, m: f32) {
        self.settings.master = m.clamp(0.02, 1.0);
        if let Some(e) = self.session.engine() {
            e.set_master_gain(self.settings.master);
        }
    }

    /// Do one action from the menu, the palette or a shortcut.
    pub(crate) fn run(&mut self, action: Action, ctx: &egui::Context) {
        if actions::info(action).is_some_and(|i| i.needs_organ) && !self.organ_loaded() {
            self.error = Some("Load an organ first (Library, F3).".to_owned());
            return;
        }
        match action {
            Action::OpenOrgan => {
                self.page = Page::Library;
                self.focus_path_input = true;
            }
            Action::Rescan => self.library = library::scan_all(&self.settings.extra_folders),
            Action::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Action::Preferences => self.page = Page::Settings,
            Action::ZoomIn => egui::gui_zoom::zoom_in(ctx),
            Action::ZoomOut => egui::gui_zoom::zoom_out(ctx),
            Action::ZoomReset => ctx.set_zoom_factor(1.0),
            Action::ToggleTabBar => {
                self.settings.tab_bar = !self.settings.tab_bar;
                self.save_settings();
            }
            Action::ToggleTheme => {
                if self.skin().dark {
                    self.settings.last_dark_skin = self.settings.skin;
                    self.settings.skin = skins::first_light();
                } else {
                    self.settings.skin = self.settings.last_dark_skin;
                }
                self.settings.follow_system_theme = false;
                self.save_settings();
            }
            Action::DrawAllStops => {
                self.exec("stop.set_all", &json!({ "on": true }));
            }
            Action::RetireAllStops => {
                self.exec("stop.set_all", &json!({ "on": false }));
            }
            Action::CouplersOff => {
                for i in 0..self.snapshot().couplers.len() {
                    self.exec("coupler.set", &json!({ "index": i, "on": false }));
                }
            }
            Action::TremulantsOff => {
                for i in 0..self.snapshot().tremulants.len() {
                    self.exec("tremulant.set", &json!({ "index": i, "on": false }));
                }
            }
            Action::Undo => {
                self.exec("combo.undo", &json!({}));
            }
            Action::Redo => {
                self.exec("combo.redo", &json!({}));
            }
            Action::RestoreCombinations => self.dialog = Some(Dialog::RestoreCombinations),
            Action::Panic => {
                self.timed.clear();
                // The player would press the next keys right away; stop it first.
                self.exec("player.stop", &json!({}));
                self.exec("engine.panic", &json!({}));
            }
            Action::PlayPause => {
                let st = self.session.player().status();
                if st.playing {
                    self.exec("player.pause", &json!({ "paused": !st.paused }));
                } else {
                    self.page = Page::Music;
                }
            }
            Action::StopPlayback => {
                self.exec("player.stop", &json!({}));
            }
            Action::ShowMusic => self.page = Page::Music,
            Action::ShowDemo => self.page = Page::Demo,
            Action::ShowOrgans => self.page = Page::Organs,
            Action::ShowLlm => self.page = Page::Llm,
            Action::ShowScore => self.page = Page::Score,
            Action::ShowOrgan => self.page = Page::Organ,
            Action::ShowSampleSet => self.page = Page::SampleSet,
            Action::ToggleChat => self.chat.open = !self.chat.open,
            Action::BundledSkills => self.show_help("Bundled Skills"),
            Action::TestNote => {
                let snap = self.snapshot();
                let manual = snap.manuals.iter().position(|m| !m.1).unwrap_or(0);
                if self
                    .exec("key.press", &json!({ "manual": manual, "note": 60 }))
                    .is_some()
                {
                    self.timed
                        .push((Instant::now() + Duration::from_secs(1), manual, 60));
                }
            }
            Action::VolumeUp => {
                self.set_master(self.settings.master * 1.25);
                self.save_settings();
            }
            Action::VolumeDown => {
                self.set_master(self.settings.master * 0.8);
                self.save_settings();
            }
            Action::AudioInputs => {
                self.page = Page::Settings;
                self.settings_section = pages::SECTION_AUDIO;
                self.inputs = Some(
                    self.session
                        .execute("capture.inputs", &json!({}))
                        .map_err(|e| e.to_string()),
                );
            }
            Action::CaptureGuide | Action::Usage => self.show_help("Usage (GUI, CLI & MCP)"),
            Action::ShowConsole => self.page = Page::Console,
            Action::ShowLibrary => self.page = Page::Library,
            Action::ShowMidi => self.page = Page::Midi,
            Action::ShowHelpCenter => self.page = Page::Help,
            Action::CommandPalette => {
                self.palette_query.clear();
                self.palette_selected = 0;
                self.dialog = Some(Dialog::Palette);
            }
            Action::KeyboardShortcuts => self.dialog = Some(Dialog::Shortcuts),
            Action::GettingStarted => self.show_help("Get Started"),
            Action::Welcome => self.welcome_open = true,
            Action::Setup => self.onboard.start(),
            Action::Tips => self.show_help("Tips & Tricks"),
            Action::Pitfalls => self.show_help("Pitfalls & Safety"),
            Action::Planned => self.show_help("Planned Extensions"),
            Action::OtherCrafts => self.show_help("Other Crafts"),
            Action::Licenses => self.dialog = Some(Dialog::Licenses),
            Action::About => self.dialog = Some(Dialog::About),
            Action::VoiceStart => voice_panel::start(self, ctx),
            Action::VoiceStop => voice_panel::stop(self, None),
            Action::VoiceTalk => {
                self.error = Some(format!(
                    "Hold {} to talk to Johann Sebastian while a conversation runs in loudspeaker mode.",
                    actions::TALK_KEY.name()
                ));
            }
        }
    }

    fn show_help(&mut self, tab: &str) {
        self.page = Page::Help;
        self.help_tab = help::tab_index(tab);
    }

    /// A command asked for by the assistant. Loading an organ goes to the worker thread so the
    /// window keeps drawing; everything else runs like a click.
    fn chat_exec(&mut self, id: &str, params: &Value) -> Result<Value, String> {
        if id == "organ.load" {
            let path = params["path"]
                .as_str()
                .map(PathBuf::from)
                .ok_or("'path' (string) is required")?;
            self.begin_load(&path);
            return match self.error.take() {
                Some(e) => Err(e),
                None => Ok(
                    json!({ "loading": path, "note": "loads in the background; craft.status shows when it is ready" }),
                ),
            };
        }
        let result = self.session.execute(id, params).map_err(|e| e.to_string());
        if result.is_ok() && id == "engine.gain" {
            if let Some(g) = params["gain"].as_f64() {
                self.settings.master = g as f32;
            }
        }
        result
    }

    /// What the assistant should know about the window right now, kept short.
    fn chat_state(&self) -> String {
        let mut out = Vec::new();
        match &self.report {
            Some(r) => {
                let snap = self.snapshot();
                let drawn: Vec<&str> = snap.stops.iter().filter(|s| s.2).map(|s| s.0.as_str()).take(40).collect();
                out.push(format!("Organ loaded: {} ({} stops, {} manuals).", r.church_name, r.stops, snap.manuals.len()));
                out.push(if drawn.is_empty() { "No stop is drawn.".to_owned() } else { format!("Drawn stops: {}.", drawn.join(", ")) });
            }
            None => out.push("No organ is loaded; organs.catalogue lists sets to download, the Library page loads one.".to_owned()),
        }
        if let Some(l) = &self.loading {
            // The file name only: the full path would send the user's folder names to the model.
            let name = l.path.file_name().map_or_else(
                || l.path.display().to_string(),
                |n| n.to_string_lossy().into_owned(),
            );
            out.push(format!("Loading now: {name}"));
        }
        let p = self.session.player().status();
        if p.playing {
            out.push(format!(
                "Playing: {} at {:.0} of {:.0} s{}.",
                p.title,
                p.position_s,
                p.duration_s,
                if p.paused { " (paused)" } else { "" }
            ));
        }
        out.push(format!("Window page: {:?}.", self.page));
        out.join("\n")
    }

    fn chat_start_turn(&mut self, ctx: &egui::Context) {
        let settings = self.llm.settings.clone();
        let system =
            organcraft_core::chat::system_prompt_with(&self.chat_state(), &settings.persona);
        self.chat.last_prompt.clone_from(&system);
        let msgs = self.chat.msgs.clone();
        let mut seq = self.chat.seq;
        self.chat.error = None;
        let partial = std::sync::Arc::new(std::sync::Mutex::new(String::new()));
        self.chat.partial = std::sync::Arc::clone(&partial);
        let repaint = ctx.clone();
        self.chat.task = Some(tasks::Task::spawn(ctx, move || {
            let tools = organcraft_core::chat::tool_defs();
            organcraft_core::llm::send_stream(
                &settings,
                &system,
                &msgs,
                &tools,
                &mut seq,
                &mut |t| {
                    if let Ok(mut p) = partial.lock() {
                        p.push_str(t);
                    }
                    repaint.request_repaint();
                },
            )
            .map(|t| (t, seq))
            .map_err(|e| e.to_string())
        }));
    }

    fn chat_push(&mut self, m: organcraft_core::llm::Msg) {
        let _ = organcraft_core::chat::append_transcript(
            &self.llm.settings.provider,
            &self.llm.settings.model,
            &m,
        );
        self.chat.msgs.push(m);
    }

    /// One frame of the conversation: send, receive, run tools, ask, continue.
    fn chat_step(&mut self, ctx: &egui::Context) {
        use organcraft_core::chat::{spec_for_tool, CallOutcome, MAX_TOOL_ROUNDS};
        use organcraft_core::llm::Msg;
        if std::mem::take(&mut self.chat.send_requested) && !self.chat.busy() {
            let text = std::mem::take(&mut self.chat.input).trim().to_owned();
            if !text.is_empty() {
                self.chat.rounds = 0;
                self.chat.halted = false;
                self.chat_push(Msg::User { text });
                self.chat_start_turn(ctx);
            }
        }
        if let Some(r) = self.chat.task.as_ref().and_then(tasks::Task::poll) {
            self.chat.task = None;
            match r {
                Ok((turn, seq)) => {
                    self.chat.seq = seq;
                    self.chat.input_tokens = turn.input_tokens.or(self.chat.input_tokens);
                    self.chat.queue.clone_from(&turn.tool_calls);
                    if read_aloud(
                        self.llm.settings.speak_replies,
                        self.session.voice().is_some(),
                        turn.tool_calls.is_empty(),
                        &turn.text,
                    ) {
                        let s = self.llm.settings.clone();
                        let text = turn.text.clone();
                        self.chat.speech_error = None;
                        self.chat.speaking = Some(tasks::Task::spawn(ctx, move || {
                            organcraft_core::speech::say(&s, &text, None).map_err(|e| e.to_string())
                        }));
                    }
                    self.chat_push(Msg::Assistant {
                        text: turn.text,
                        tool_calls: turn.tool_calls,
                    });
                }
                Err(e) => self.chat.error = Some(e),
            }
        }
        let mut ran_any = false;
        while let Some(call) = self.chat.queue.first().cloned() {
            let outcome = match spec_for_tool(&call.name) {
                None => CallOutcome::Unknown,
                Some(spec) if spec.read_only() => match self.chat_exec(spec.id, &call.args) {
                    Ok(v) => CallOutcome::Ran(v),
                    Err(e) => CallOutcome::Failed(e),
                },
                Some(spec) => match self.chat.decision.take() {
                    None => break,
                    Some(false) => CallOutcome::Denied,
                    Some(true) => match self.chat_exec(spec.id, &call.args) {
                        Ok(v) => CallOutcome::Ran(v),
                        Err(e) => CallOutcome::Failed(e),
                    },
                },
            };
            self.chat.queue.remove(0);
            self.chat_push(Msg::Tool {
                call_id: call.id,
                name: call.name,
                content: outcome.content(),
            });
            ran_any = true;
        }
        if ran_any && self.chat.queue.is_empty() && self.chat.task.is_none() && !self.chat.halted {
            self.chat.rounds += 1;
            if self.chat.rounds >= MAX_TOOL_ROUNDS {
                self.chat.halted = true;
            } else {
                self.chat_start_turn(ctx);
            }
        }
        if let Some(r) = self.chat.speaking.as_ref().and_then(tasks::Task::poll) {
            self.chat.speaking = None;
            if let Err(e) = r {
                self.chat.speech_error = Some(e);
            }
        }
        if self.chat.task.is_some() || self.chat.speaking.is_some() {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
    }

    /// Shortcuts pressed this frame, in table order. Escape closes an open dialog first.
    fn shortcuts(&mut self, ctx: &egui::Context) -> Vec<Action> {
        let mut out = Vec::new();
        if self.dialog.is_some() {
            if ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape)) {
                self.dialog = None;
            }
            return out;
        }
        let typing = ctx.egui_wants_keyboard_input();
        ctx.input_mut(|i| {
            for a in actions::ACTIONS {
                if typing && matches!(a.action, Action::Undo | Action::Redo) {
                    continue;
                }
                if let Some(s) = a.shortcut.filter(|_| !a.builtin_shortcut && !a.hold) {
                    if i.consume_shortcut(&s) {
                        out.push(a.action);
                    }
                }
            }
            for (s, action) in actions::ALIASES {
                if typing && *action == Action::Redo {
                    continue;
                }
                if *action != Action::ZoomIn && i.consume_shortcut(s) {
                    out.push(*action);
                }
            }
        });
        out
    }

    /// The whole window, one frame. Separate from `eframe::App::ui` so tests can draw it.
    pub(crate) fn draw(&mut self, ui: &mut egui::Ui) {
        let ctx = ui.ctx().clone();
        self.apply_appearance(&ctx);
        self.serve_control(&ctx);
        self.poll_load(&ctx);
        midi_monitor::poll_ports(self);
        self.refresh_status();
        music::poll(self);
        export::poll(self);
        self.llm.poll();
        self.chat_step(&ctx);
        voice_panel::tick(self, &ctx);
        onboard::tick(self, &ctx);
        if self.music.download.is_some()
            || self.llm.models_task.is_some()
            || self.llm.test_task.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        if self.session.engine().is_some() {
            ctx.request_repaint_after(Duration::from_millis(33));
        }
        // The welcome screen closes with Escape before the console reads it as "stop playing".
        if self.welcome_open
            && ctx.input_mut(|i| i.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.welcome_open = false;
        }
        let mut pending = self.shortcuts(&ctx);
        let skin = *self.skin();

        shell::menu_bar(ui, self, &mut pending);
        shell::top_bar(ui, self, &mut pending);
        match self.settings.status_bar {
            StatusBar::Bottom => {
                egui::Panel::bottom("status").show(ui, |ui| shell::status_bar(ui, self, &skin));
            }
            StatusBar::Top => {
                egui::Panel::top("status").show(ui, |ui| shell::status_bar(ui, self, &skin));
            }
            StatusBar::Off => {}
        }
        music::player_bar(ui, self, &skin);
        if self.settings.tab_bar {
            shell::tab_bar(ui, self);
        }
        if self.chat.open {
            chat_dock::panel(ui, self, &skin);
        }

        let snap = self.snapshot();
        let mut acts: Vec<Act> = Vec::new();
        let mut pressed = None;
        egui::CentralPanel::default().show(ui, |ui| match self.page {
            _ if self.onboard.open => onboard::wizard(ui, self, &skin, &mut acts),
            Page::Console => pressed = self.console_page(ui, &skin, &snap, &mut acts),
            Page::Library => pages::library(ui, self, &skin, &mut acts),
            Page::Midi => pages::midi(ui, self, &skin),
            Page::Music => music::music_page(ui, self, &skin),
            Page::Demo => music::demo_page(ui, self, &skin),
            Page::Organs => music::organs_page(ui, self, &skin),
            Page::Llm => llm_page::llm_page(ui, self, &skin),
            Page::Score => score::score_page(ui, self, &skin),
            Page::Organ => organ_page::organ_page(ui, self, &skin),
            Page::SampleSet => sampleset_page::sampleset_page(ui, self, &skin),
            Page::Settings => pages::settings(ui, self, &skin, &mut pending),
            Page::Help => help::help_center(ui, &skin, &mut self.help_tab),
        });
        shell::dialogs(&ctx, self, &skin, &mut pending, &mut acts);
        welcome::show(self, &ctx, &skin);

        if pressed != self.mouse_key {
            if let Some((m, n)) = self.mouse_key {
                self.exec("key.release", &json!({ "manual": m, "note": n }));
            }
            if let Some((m, n)) = pressed {
                self.exec("key.press", &json!({ "manual": m, "note": n }));
            }
            self.mouse_key = pressed;
        }
        for act in acts {
            match act {
                Act::Load(path) => self.begin_load(&path),
                Act::Stop(i, on) => {
                    self.exec("stop.set", &json!({ "index": i, "on": on }));
                }
                Act::Coupler(i, on) => {
                    self.exec("coupler.set", &json!({ "index": i, "on": on }));
                }
                Act::Tremulant(i, on) => {
                    self.exec("tremulant.set", &json!({ "index": i, "on": on }));
                }
                Act::Switch(i, on) => {
                    self.exec("switch.set", &json!({ "index": i, "on": on }));
                }
                Act::Enclosure(i, v) => {
                    self.exec(
                        "enclosure.set",
                        &json!({ "index": i, "position": f64::from(v).clamp(0.0, 1.0) }),
                    );
                }
                Act::ReverbWet(v) => {
                    self.exec(
                        "organ.reverb",
                        &json!({ "wet": f64::from(v).clamp(0.0, 1.0) }),
                    );
                }
                Act::ReverbPreset(name) => {
                    self.exec("organ.reverb", &json!({ "preset": name }));
                }
                Act::Crescendo(pos) => {
                    self.exec(
                        "combo.crescendo",
                        &json!({ "position": f64::from(pos).clamp(0.0, 1.0) }),
                    );
                }
                Act::ClearIr => {
                    self.exec("organ.ir_clear", &json!({}));
                }
                Act::Tuning(temp, a4_hz) => {
                    self.exec(
                        "organ.tuning",
                        &json!({ "temperament": temp, "a4_hz": a4_hz }),
                    );
                }
                Act::TwMode(on) => {
                    // Switched by hand: an organ loading later leaves it as it is.
                    self.tonewheel_auto = false;
                    self.exec("tonewheel.mode", &json!({ "on": on }));
                }
                Act::TwDrawbar(i, pos) => {
                    self.exec("tonewheel.drawbar", &json!({ "index": i, "position": pos }));
                }
                Act::TwRotary(fast) => {
                    self.exec("tonewheel.rotary", &json!({ "fast": fast }));
                }
                Act::TwPerc(on, third) => {
                    self.exec(
                        "tonewheel.percussion",
                        &json!({ "on": on, "third": third, "fast": true }),
                    );
                }
                Act::TwDrive(d) => {
                    self.exec("tonewheel.drive", &json!({ "drive": f64::from(d) }));
                }
                Act::TwVibrato(mode) => {
                    self.exec("tonewheel.vibrato", &json!({ "mode": mode }));
                }
                Act::AllStops(on) => {
                    self.exec("stop.set_all", &json!({ "on": on }));
                }
                Act::Panic => self.run(Action::Panic, &ctx),
                Act::ToggleSetter => {
                    self.setter_active = !self.setter_active;
                }
                Act::GeneralPiston(slot) => {
                    if self.setter_active {
                        self.exec("combo.store", &json!({ "kind": "general", "slot": slot }));
                        self.setter_active = false;
                    } else {
                        self.exec("combo.recall", &json!({ "kind": "general", "slot": slot }));
                    }
                }
                Act::DivisionalPiston(manual, slot) => {
                    if self.setter_active {
                        self.exec(
                            "combo.store",
                            &json!({ "kind": "divisional", "manual": manual, "slot": slot }),
                        );
                        self.setter_active = false;
                    } else {
                        self.exec(
                            "combo.recall",
                            &json!({ "kind": "divisional", "manual": manual, "slot": slot }),
                        );
                    }
                }
                Act::GeneralCancel => {
                    self.exec("combo.general_cancel", &json!({}));
                }
                Act::StepperPrev => {
                    self.exec("combo.stepper_prev", &json!({}));
                }
                Act::StepperNext => {
                    self.exec("combo.stepper_next", &json!({}));
                }
                Act::StepperAdd => {
                    self.exec("combo.store", &json!({ "kind": "stepper" }));
                }
                Act::Undo => {
                    self.exec("combo.undo", &json!({}));
                }
                Act::Redo => {
                    self.exec("combo.redo", &json!({}));
                }
            }
        }
        for action in pending {
            self.run(action, &ctx);
        }
    }

    fn console_page(
        &mut self,
        ui: &mut egui::Ui,
        skin: &skins::Skin,
        snap: &Snapshot,
        acts: &mut Vec<Act>,
    ) -> Option<(usize, u8)> {
        let area = ui.max_rect().expand(8.0);
        ui.painter().rect_filled(area, 0.0, skin.bg);
        if skin.grain {
            let mut y = area.top();
            let mut k = 0u32;
            while y < area.bottom() {
                let alpha = 10 + ((k * 37) % 23) as u8;
                ui.painter().line_segment(
                    [Pos2::new(area.left(), y), Pos2::new(area.right(), y)],
                    Stroke::new(1.0, Color32::from_black_alpha(alpha)),
                );
                y += 5.0 + ((k * 13) % 7) as f32;
                k += 1;
            }
        }
        ui.add_space(6.0);
        shell::loading_line(ui, self, skin);
        if let Some(err) = &self.error {
            ui.colored_label(shell::ERROR, err);
        }
        let Some(r) = self.report.clone() else {
            let (open_lib, pressed) = empty_console(ui, skin, snap, acts, self.tw_mouse_key);
            if open_lib {
                self.page = Page::Library;
            }
            if snap.tw_enabled && pressed != self.tw_mouse_key {
                if let Some(n) = self.tw_mouse_key {
                    self.exec("tonewheel.key", &json!({ "note": n, "on": false }));
                }
                if let Some(n) = pressed {
                    self.exec("tonewheel.key", &json!({ "note": n, "on": true }));
                }
                self.tw_mouse_key = pressed;
            }
            return None;
        };
        let panel = self.session.engine().and_then(|e| e.odf_panel());
        let has_photo = panel.is_some() && self.loaded_path.is_some();
        if !has_photo {
            self.show_photo_console = false;
        }
        if has_photo {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(&r.church_name)
                        .color(skin.text)
                        .size(30.0),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    let label = if self.show_photo_console {
                        "Drawn console"
                    } else {
                        "Photo console"
                    };
                    if ui.button(label).clicked() {
                        self.show_photo_console = !self.show_photo_console;
                    }
                });
            });
        } else {
            ui.label(
                egui::RichText::new(&r.church_name)
                    .color(skin.text)
                    .size(30.0),
            );
        }
        ui.label(
            egui::RichText::new(format!(
                "{} stops  -  {} pipes  -  {:.0} MB of samples in memory  -  loaded in {:.1} s",
                r.stops, r.pipes_loaded, r.sample_megabytes, r.seconds
            ))
            .color(skin.muted)
            .size(13.5),
        );
        let line = ui.cursor().min;
        ui.painter().line_segment(
            [
                line + Vec2::new(0.0, 3.0),
                line + Vec2::new(ui.available_width(), 3.0),
            ],
            Stroke::new(1.5, skin.accent),
        );
        ui.add_space(10.0);
        if !r.problems.is_empty() || !r.not_applied.is_empty() {
            egui::CollapsingHeader::new(
                egui::RichText::new(format!(
                    "{} notes about this organ",
                    r.problems.len() + r.not_applied.len()
                ))
                .color(skin.muted)
                .size(13.5),
            )
            .id_salt("organ-notes")
            .show(ui, |ui| {
                for note in r.problems.iter().chain(r.not_applied.iter()) {
                    ui.label(egui::RichText::new(note).color(skin.muted).size(13.0));
                }
            });
        }
        ui.add_space(8.0);
        let mut pressed = None;
        let organ_path = self.loaded_path.clone();
        egui::ScrollArea::vertical()
            .id_salt("console")
            .show(ui, |ui| {
                let mut showed_photo = false;
                if self.show_photo_console {
                    if let (Some(p), Some(path)) = (&panel, &organ_path) {
                        let ctx = ui.ctx().clone();
                        photo_console::show(
                            ui,
                            &ctx,
                            skin,
                            p,
                            path,
                            &mut self.photo_console,
                            snap,
                            acts,
                        );
                        ui.add_space(10.0);
                        pressed = console::console_lower(ui, skin, snap, acts);
                        showed_photo = true;
                    }
                }
                if !showed_photo {
                    pressed = console::console(ui, skin, snap, acts);
                }
            });
        pressed
    }
}

impl eframe::App for OrganCraftApp {
    /// Runs before every frame and also while the window is minimized.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        voice_panel::heartbeat(self, ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.draw(ui);
    }
}

/// Whether a chat reply is read aloud: only when the setting is on, the turn is plain text,
/// and no live conversation runs (reading a typed reply aloud would talk over Johann
/// Sebastian; `speech.say` refuses then too, but the chat calls the speech module directly).
fn read_aloud(speak_replies: bool, voice_active: bool, no_tool_calls: bool, text: &str) -> bool {
    speak_replies && !voice_active && no_tool_calls && !text.trim().is_empty()
}

/// `--smoke`: prove the binary starts and its parts are wired, without a window or an audio
/// device. Prints one JSON line; exit code 1 when a check fails.
fn smoke() -> bool {
    let health = Session::new().execute("craft.health", &json!({}));
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"));
    let commands = organcraft_core::bus::catalog().len();
    let unknown: Vec<&str> = actions::ACTIONS
        .iter()
        .filter_map(|a| a.command)
        .filter(|id| organcraft_core::bus::find(id).is_none())
        .collect();
    let tabs: Vec<&str> = help::sections(help::HELP_MD).iter().map(|s| s.0).collect();
    let help_ok = tabs == help::REQUIRED_TABS;
    let ok = health.is_ok() && icon.is_ok() && commands > 0 && unknown.is_empty() && help_ok;
    println!(
        "{}",
        json!({
            "smoke": ok,
            "health": health.map_err(|e| e.to_string()).ok(),
            "icon_decodes": icon.is_ok(),
            "commands": commands,
            "menus": actions::MENUS,
            "actions": actions::ACTIONS.len(),
            "actions_through_catalog": actions::ACTIONS.iter().filter(|a| a.command.is_some()).count(),
            "actions_naming_unknown_commands": unknown,
            "help_tabs": tabs,
            "skins": SKINS.len(),
            "window_opened": false,
        })
    );
    ok
}

/// The window's fonts. A serif face suits a console: the system's Georgia when it is there.
/// The families "semibold" and "bold" are what the craft-biz-ui board draws with; here they
/// are the same faces as the proportional family.
pub(crate) fn font_definitions() -> egui::FontDefinitions {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\georgia.ttf") {
        fonts.font_data.insert(
            "georgia".to_owned(),
            egui::FontData::from_owned(bytes).into(),
        );
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.insert(0, "georgia".to_owned());
        }
    }
    let proportional = fonts
        .families
        .get(&egui::FontFamily::Proportional)
        .cloned()
        .unwrap_or_default();
    for name in ["semibold", "bold"] {
        fonts
            .families
            .insert(egui::FontFamily::Name(name.into()), proportional.clone());
    }
    fonts
}

fn main() -> eframe::Result<()> {
    // Arguments: [organ file] [--all-stops] [--control PORT] [--page NAME] [--welcome] [--smoke]
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (mut organ, mut all_stops, mut control_port, mut i) = (None, false, None, 0);
    let (mut page, mut welcome) = (None, false);
    while i < args.len() {
        match args[i].as_str() {
            "--smoke" => std::process::exit(i32::from(!smoke())),
            "--all-stops" => all_stops = true,
            "--welcome" => welcome = true,
            "--control" => {
                i += 1;
                match args.get(i).and_then(|p| p.parse::<u16>().ok()) {
                    Some(p) => control_port = Some(p),
                    None => {
                        eprintln!(
                            "--control needs a port number, for example --control {}",
                            control::DEFAULT_PORT
                        );
                        std::process::exit(2);
                    }
                }
            }
            "--page" => {
                i += 1;
                let wanted = args.get(i).map(|s| s.to_ascii_lowercase());
                page = Page::ALL
                    .iter()
                    .find(|(_, label, _)| {
                        wanted
                            .as_deref()
                            .is_some_and(|w| label.to_ascii_lowercase().starts_with(w))
                    })
                    .map(|p| p.0);
                if page.is_none() {
                    eprintln!("--page needs one of: console, library, midi, music, demo, find, llm, score, organ, sample, settings, help");
                    std::process::exit(2);
                }
            }
            other if other.starts_with("--") => {
                eprintln!("unknown option {other}");
                std::process::exit(2);
            }
            path => organ = Some(PathBuf::from(path.trim_matches('"'))),
        }
        i += 1;
    }
    let mut app = OrganCraftApp::new();
    app.all_stops_after_load = all_stops;
    if let Some(p) = page {
        // Asking for a page skips the welcome this time (scripts, screenshots).
        app.page = p;
        app.welcome_open = false;
    }
    app.welcome_open |= welcome;
    let mut loading = false;
    if let Some(path) = organ.or_else(|| app.settings.last_organ.clone()) {
        if organcraft_core::source::exists(&path) {
            app.begin_load(&path);
            loading = true;
        }
    }
    if !loading {
        // No organ yet: the built-in tonewheel voice plays, so a key on a MIDI keyboard or on
        // the screen makes a sound from the first minute.
        app.exec("tonewheel.mode", &json!({ "on": true }));
        app.tonewheel_auto = true;
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 860.0])
            .with_min_inner_size([760.0, 480.0])
            .with_title("OrganCraft")
            .with_icon(
                eframe::icon_data::from_png_bytes(include_bytes!("../../../assets/icon.png"))
                    .unwrap_or_default(),
            ),
        ..Default::default()
    };
    eframe::run_native(
        "OrganCraft",
        options,
        Box::new(move |cc| {
            cc.egui_ctx.set_fonts(font_definitions());
            shell::bump_type(&cc.egui_ctx);
            let mut app = app;
            if let Some(port) = control_port {
                app.start_control(port, cc.egui_ctx.clone());
            }
            Ok(Box::new(app))
        }),
    )
}

#[cfg(test)]
mod tests;

/// The PNG path of a `ui.screenshot`: given, ending in .png, new, in an existing folder.
fn screenshot_target(p: &Value) -> Result<PathBuf, String> {
    let path = PathBuf::from(
        p.get("path")
            .and_then(Value::as_str)
            .ok_or("missing 'path' (where to write the PNG)")?,
    );
    if !path
        .extension()
        .is_some_and(|x| x.eq_ignore_ascii_case("png"))
    {
        return Err(format!("{} does not end in .png", path.display()));
    }
    if path.exists() {
        return Err(format!("{} exists; it is not overwritten", path.display()));
    }
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        if !dir.is_dir() {
            return Err(format!("no folder {}", dir.display()));
        }
    }
    Ok(path)
}

/// Empty Console state (no pipe organ loaded): Library button, tonewheel bar and 49-key keyboard.
/// Returns `(open_library_clicked, pressed_tonewheel_key)`.
pub(crate) fn empty_console(
    ui: &mut egui::Ui,
    skin: &skins::Skin,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
    held_key: Option<u8>,
) -> (bool, Option<u8>) {
    ui.add_space(24.0);
    ui.label(
        egui::RichText::new("No organ is loaded.")
            .color(skin.text)
            .size(22.0),
    );
    ui.add_space(8.0);
    let open_library = ui.button("Open the Library (F3)").clicked();
    // The built-in tonewheel voice plays without an organ: its drawbars and a keyboard
    // to click, so the first minute already makes music.
    ui.add_space(16.0);
    if snap.tw_enabled {
        ui.label(
            egui::RichText::new(
                "Meanwhile the built-in tonewheel organ plays: press keys on your MIDI keyboard or click them below.",
            )
            .color(skin.text)
            .size(16.0),
        );
    } else {
        ui.label(
            egui::RichText::new("Switch on the tonewheel organ to play without a pipe organ.")
                .color(skin.muted)
                .size(15.0),
        );
    }
    console::tuning_and_tonewheel_bar(ui, skin, snap, acts);
    let pressed = if snap.tw_enabled {
        ui.add_space(10.0);
        let held: Vec<u8> = held_key.into_iter().collect();
        console::keyboard(ui, skin, 36, 49, false, &held)
    } else {
        None
    };
    (open_library, pressed)
}

/// Write an egui frame as a PNG.
fn save_png(image: &egui::ColorImage, path: &Path) -> Result<Value, String> {
    let [w, h] = image.size;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for c in &image.pixels {
        rgba.extend_from_slice(&c.to_srgba_unmultiplied());
    }
    let img = image::RgbaImage::from_raw(w as u32, h as u32, rgba)
        .ok_or("the captured frame has the wrong size")?;
    img.save_with_format(path, image::ImageFormat::Png)
        .map_err(|e| format!("could not write {}: {e}", path.display()))?;
    Ok(json!({ "path": path, "width": w, "height": h }))
}
