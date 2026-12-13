//! First-run welcome and setup: five short steps (welcome, organs, sound and keyboards, the
//! assistant, a tour of the pages). Shown once, when `ui.json` has no `onboarded` mark; Help >
//! Welcome and Setup brings it back. Skipping is always one click away.

use crate::console::Act;
use crate::music::note;
use crate::skins::Skin;
use crate::{library, OrganCraftApp, Page};
use eframe::egui::{self, RichText};
use organcraft_core::starter;
use serde_json::json;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

pub(crate) const STEPS: [&str; 5] = [
    "Welcome",
    "Your organs",
    "Sound and keyboards",
    "The assistant",
    "A quick tour",
];

/// A starter organ downloading on a worker thread.
pub(crate) struct StarterDownload {
    pub name: &'static str,
    pub done: Arc<AtomicU64>,
    pub total: Arc<AtomicU64>,
    pub cancel: Arc<AtomicBool>,
    rx: mpsc::Receiver<Result<PathBuf, String>>,
}

/// Start downloading starter `id` (one at a time).
pub(crate) fn start_starter(app: &mut OrganCraftApp, id: &str) {
    if app.starter.is_some() {
        return;
    }
    let Some(s) = starter::find(id) else {
        return;
    };
    let (done, total, cancel) = (
        Arc::new(AtomicU64::new(0)),
        Arc::new(AtomicU64::new(0)),
        Arc::new(AtomicBool::new(false)),
    );
    let (tx, rx) = mpsc::channel();
    let (d, t, c) = (Arc::clone(&done), Arc::clone(&total), Arc::clone(&cancel));
    let sid = s.id;
    let spawned = std::thread::Builder::new()
        .name("starter-download".into())
        .spawn(move || {
            let _ = tx.send(starter::install(sid, &d, &t, &c).map_err(|e| e.to_string()));
        });
    if spawned.is_err() {
        app.error = Some("Could not start the download.".into());
        return;
    }
    app.starter = Some(StarterDownload {
        name: s.name,
        done,
        total,
        cancel,
        rx,
    });
}

/// Finish a download: rescan, then load the new organ.
fn poll_starter(app: &mut OrganCraftApp, ctx: &egui::Context) {
    let Some(dl) = &app.starter else {
        return;
    };
    match dl.rx.try_recv() {
        Err(mpsc::TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(250));
        }
        Err(mpsc::TryRecvError::Disconnected) => {
            app.starter = None;
            app.error = Some("The download stopped unexpectedly.".into());
        }
        Ok(Err(e)) => {
            app.starter = None;
            if !e.contains("cancelled") {
                app.error = Some(e);
            }
        }
        Ok(Ok(file)) => {
            app.starter = None;
            app.library = library::scan_all(&app.settings.extra_folders);
            let entry = app
                .library
                .iter()
                .find(|e| {
                    e.path
                        .to_string_lossy()
                        .starts_with(&*file.to_string_lossy())
                })
                .map(|e| e.path.clone());
            app.begin_load(&entry.unwrap_or(file));
        }
    }
}

/// The starter organs with an Install button each, or the download under way.
pub(crate) fn starter_list(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    if let Some(dl) = &app.starter {
        let (done, total) = (
            dl.done.load(Ordering::Relaxed),
            dl.total.load(Ordering::Relaxed),
        );
        ui.horizontal(|ui| {
            ui.spinner();
            let mb = |b: u64| b as f64 / 1_048_576.0;
            let text = if total > 0 {
                format!(
                    "Downloading {}: {:.0} of {:.0} MB",
                    dl.name,
                    mb(done),
                    mb(total)
                )
            } else {
                format!("Downloading {}: {:.0} MB", dl.name, mb(done))
            };
            ui.label(RichText::new(text).size(16.0).color(skin.text));
            if ui.button("Cancel").clicked() {
                dl.cancel.store(true, Ordering::Relaxed);
            }
        });
        if total > 0 {
            ui.add(egui::ProgressBar::new(done as f32 / total as f32).desired_width(420.0));
        }
        return;
    }
    let mut start = None;
    for s in &starter::STARTERS {
        ui.horizontal_wrapped(|ui| {
            match starter::installed(s) {
                Some(_) => {
                    ui.label(RichText::new("Installed").color(skin.accent).strong());
                }
                None => {
                    if ui
                        .button(RichText::new(format!("Install ({} MB)", s.megabytes)).size(15.0))
                        .on_hover_text("Downloads the set from its maker's server into GrandOrgue\\packages and loads it")
                        .clicked()
                    {
                        start = Some(s.id);
                    }
                }
            }
            ui.hyperlink_to(RichText::new(s.name).size(16.0), s.page);
            note(ui, skin, &format!("by {}, {}. {}", s.maker, s.licence, s.about));
        });
    }
    if let Some(id) = start {
        start_starter(app, id);
    }
}

#[derive(Default)]
pub(crate) struct Onboard {
    pub open: bool,
    pub step: usize,
    /// A test note sounding: (manual, note, when to let go).
    test_note: Option<(usize, u8, Instant)>,
}

impl Onboard {
    pub(crate) fn start(&mut self) {
        self.open = true;
        self.step = 0;
    }
}

fn heading(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).size(28.0).color(skin.text));
    ui.add_space(6.0);
}

fn body(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.add(egui::Label::new(RichText::new(text).size(16.0).color(skin.text)).wrap());
    ui.add_space(4.0);
}

fn finish(app: &mut OrganCraftApp) {
    app.onboard.open = false;
    app.settings.onboarded = true;
    app.save_settings();
    app.page = if app.organ_loaded() {
        Page::Console
    } else {
        Page::Library
    };
}

/// Release a test note when its time is up. Called every frame.
pub(crate) fn tick(app: &mut OrganCraftApp, ctx: &egui::Context) {
    if let Some((m, n, at)) = app.onboard.test_note {
        if Instant::now() >= at {
            app.onboard.test_note = None;
            app.exec("key.release", &json!({ "manual": m, "note": n }));
        } else {
            ctx.request_repaint_after(Duration::from_millis(50));
        }
    }
    poll_starter(app, ctx);
}

pub(crate) fn wizard(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin, acts: &mut Vec<Act>) {
    let step = app.onboard.step.min(STEPS.len() - 1);
    egui::ScrollArea::vertical()
        .id_salt("onboard")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.set_max_width(ui.available_width().min(820.0));
            // Where we are, on one short line that never needs wrapping.
            ui.label(
                RichText::new(format!(
                    "Step {} of {}: {}",
                    step + 1,
                    STEPS.len(),
                    STEPS[step]
                ))
                .color(skin.muted),
            );
            ui.separator();
            ui.add_space(8.0);
            match step {
                0 => welcome(ui, skin),
                1 => organs(ui, app, skin, acts),
                2 => sound(ui, app, skin),
                3 => assistant(ui, app, skin),
                _ => tour(ui, skin),
            }
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if step > 0 && ui.button(RichText::new("Back").size(16.0)).clicked() {
                    app.onboard.step = step - 1;
                }
                let next = if step == 0 {
                    "Set up OrganCraft"
                } else if step + 1 == STEPS.len() {
                    "Start playing"
                } else {
                    "Next"
                };
                if ui.button(RichText::new(next).size(16.0).strong()).clicked() {
                    if step + 1 == STEPS.len() {
                        finish(app);
                    } else {
                        app.onboard.step = step + 1;
                    }
                }
                ui.add_space(16.0);
                let skip = if step == 0 {
                    "Skip, I know my way around"
                } else {
                    "Skip the rest"
                };
                if ui
                    .button(skip)
                    .on_hover_text("Help > Welcome and Setup brings this back")
                    .clicked()
                {
                    finish(app);
                }
            });
        });
}

fn welcome(ui: &mut egui::Ui, skin: &Skin) {
    heading(ui, skin, "Welcome to OrganCraft");
    body(
        ui,
        skin,
        "A pipe organ on your computer. OrganCraft plays recorded organs (GrandOrgue sample sets) from a MIDI keyboard, the mouse or a music file, shows the score while it plays, and tells you about the organ in front of you.",
    );
    ui.add_space(6.0);
    for line in [
        "Play real organs recorded pipe by pipe, with drawknobs, keyboards and a pedalboard.",
        "185 free organ scores and a demo programme of famous pieces, each with its registration.",
        "Sheet music with a cursor that follows the playing.",
        "An assistant that knows registration and repertoire, and can play for you when you allow it.",
    ] {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("\u{2022}").color(skin.accent).size(16.0));
            ui.label(RichText::new(line).size(16.0).color(skin.text));
        });
    }
    ui.add_space(8.0);
    note(
        ui,
        skin,
        "Not for piracy: OrganCraft plays sample sets you have the right to use and never decrypts protected commercial sets.",
    );
    body(
        ui,
        skin,
        "Setting up takes about a minute: where your organs are, a sound check, and a look around.",
    );
}

fn organs(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin, acts: &mut Vec<Act>) {
    heading(ui, skin, "Your organs");
    if app.library.is_empty() {
        body(
            ui,
            skin,
            "No organs found yet. Until you add one, the built-in tonewheel voice plays: press a key on your MIDI keyboard or on the Console. OrganCraft plays pipe organs recorded pipe by pipe (GrandOrgue sample sets); these two are free, made by Lars Palo, and install with one click:",
        );
        starter_list(ui, app, skin);
        note(
            ui,
            skin,
            "Other sets: download from the maker's page and put them in %USERPROFILE%\\GrandOrgue\\organs (unpacked) or ...\\packages (.orgue), or in any folder you add below. Find Organs (F7) lists 29 sets, free ones first.",
        );
    } else {
        body(
            ui,
            skin,
            &format!(
                "Found {} organ{}. Load one now (a big set takes a few seconds), or later from the Library (F3).",
                app.library.len(),
                if app.library.len() == 1 { "" } else { "s" }
            ),
        );
        let loaded = app.session.last_load().map(|l| l.0.clone());
        for e in app.library.iter().take(8) {
            ui.horizontal(|ui| {
                let is_loaded = loaded.as_ref() == Some(&e.path);
                if is_loaded {
                    ui.label(RichText::new("Loaded").color(skin.accent).strong());
                } else if ui.button("Load").clicked() {
                    acts.push(Act::Load(e.path.clone()));
                }
                ui.label(RichText::new(&e.name).size(16.0).color(skin.text));
                note(ui, skin, &format!("{} stops", e.stops));
            });
        }
        if app.library.len() > 8 {
            note(
                ui,
                skin,
                &format!("and {} more in the Library.", app.library.len() - 8),
            );
        }
        if let Some(l) = &app.loading {
            ui.horizontal(|ui| {
                ui.spinner();
                note(ui, skin, &format!("Loading {} ...", l.path.display()));
            });
        }
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Organs in another folder?").color(skin.muted));
        ui.add(egui::TextEdit::singleline(&mut app.folder_input).desired_width(360.0))
            .labelled_by(caption.id);
        if ui.button("Add folder").clicked() {
            let d = PathBuf::from(app.folder_input.trim().trim_matches('"'));
            if d.is_dir() {
                app.settings.extra_folders.push(d);
                app.folder_input.clear();
                app.save_settings();
                app.library = library::scan_all(&app.settings.extra_folders);
            } else {
                app.error = Some(format!("Not a folder: {}", d.display()));
            }
        }
        if ui.button("Look again").clicked() {
            app.library = library::scan_all(&app.settings.extra_folders);
        }
    });
    if let Some(e) = &app.error {
        ui.colored_label(crate::shell::ERROR, e);
    }
}

fn sound(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    heading(ui, skin, "Sound and keyboards");
    match &app.status {
        Some(st) => body(
            ui,
            skin,
            &format!(
                "Sound goes to {} at {} Hz, the Windows default output. To use another device, make it the default in Windows.",
                st.audio_device, st.sample_rate
            ),
        ),
        None => {
            ui.colored_label(
                crate::shell::ERROR,
                app.engine_error
                    .clone()
                    .unwrap_or_else(|| "No audio output found.".to_owned()),
            );
        }
    }
    let first_manual = app.session.engine().and_then(|e| {
        organcraft_core::arrange::view(e)
            .manuals
            .iter()
            .position(|m| !m.1)
    });
    ui.horizontal(|ui| {
        let can = app.organ_loaded() && first_manual.is_some() && app.onboard.test_note.is_none();
        if ui
            .add_enabled(can, egui::Button::new("Play a test note"))
            .on_disabled_hover_text("Load an organ in the previous step first.")
            .clicked()
        {
            if let Some(m) = first_manual {
                // A stop must be drawn to hear anything; draw them all if none is.
                let none_drawn = app
                    .session
                    .engine()
                    .is_some_and(|e| e.stops().iter().all(|s| !s.2));
                if none_drawn {
                    app.exec("stop.set_all", &json!({ "on": true }));
                }
                app.exec("key.press", &json!({ "manual": m, "note": 60 }));
                app.onboard.test_note = Some((m, 60, Instant::now() + Duration::from_millis(1200)));
            }
        }
        note(
            ui,
            skin,
            "Middle C on the first manual, a little over a second.",
        );
    });
    ui.add_space(10.0);
    ui.label(
        RichText::new("MIDI keyboards")
            .size(19.0)
            .color(skin.accent),
    );
    let ports = app
        .status
        .as_ref()
        .map(|s| s.midi_ports.clone())
        .unwrap_or_default();
    if ports.is_empty() {
        body(
            ui,
            skin,
            "No MIDI keyboard found. That is fine: click the keys on screen, or play music files. Plug one in and restart OrganCraft to use it.",
        );
    } else {
        for p in &ports {
            ui.horizontal(|ui| {
                let (text, color) = match &p.error {
                    Some(e) => (format!("{}: {e}", p.name), crate::shell::ERROR),
                    None if p.open => (p.name.clone(), skin.text),
                    None => (format!("{} (closed)", p.name), skin.muted),
                };
                ui.colored_label(color, text);
            });
        }
    }
    body(
        ui,
        skin,
        "No set-up needed: a keyboard sending on MIDI channel 1 plays the first manual, channels 2 and 3 the next manuals, channel 4 the pedal. The MIDI page (F4) shows a light for every message.",
    );
}

fn assistant(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    heading(ui, skin, "The assistant");
    body(
        ui,
        skin,
        "The chat on the right (Ctrl+J shows or hides it) answers questions about registration, repertoire and this organ, and can load organs, draw stops and play pieces. Anything that changes the organ asks you first.",
    );
    body(
        ui,
        skin,
        &format!(
            "It uses a language model: now {} with {}. Ollama or LM Studio on this computer are free and private; cloud models need a key, which goes to Windows Credential Manager. Choose in LLM & AI (F8).",
            if app.llm.settings.provider.is_empty() {
                "none chosen"
            } else {
                app.llm.settings.provider.as_str()
            },
            if app.llm.settings.model.is_empty() {
                "no model"
            } else {
                app.llm.settings.model.as_str()
            }
        ),
    );
    body(
        ui,
        skin,
        "Pick a voice in the chat: a plain assistant, Johann Sebastian (in Baroque German), a Saint-Sulpice maitre, a strict teacher, an organ builder or a 1920s theatre organist.",
    );
    if ui
        .checkbox(
            &mut app.llm.settings.speak_replies,
            "Read the answers aloud (needs SpeechCraft or speech-mcp and a Google key)",
        )
        .changed()
    {
        let _ = app.llm.settings.save();
    }
    note(
        ui,
        skin,
        "All of this is optional; OrganCraft plays without it.",
    );
}

fn tour(ui: &mut egui::Ui, skin: &Skin) {
    heading(ui, skin, "A quick tour");
    egui::Grid::new("onboard-tour")
        .num_columns(3)
        .spacing([16.0, 6.0])
        .striped(true)
        .show(ui, |ui| {
            for (page, key, what) in [
                (
                    "Console",
                    "F2",
                    "Stops, keyboards, pedalboard, swell, couplers.",
                ),
                ("Library", "F3", "Your organs; Load one."),
                ("MIDI", "F4", "Keyboards and their activity lights."),
                (
                    "Music",
                    "F5",
                    "Your MIDI library and 185 free scores; Play or Score.",
                ),
                ("Demo", "F6", "Famous pieces, registration included."),
                (
                    "Find Organs",
                    "F7",
                    "Sample sets to download, free ones first.",
                ),
                ("LLM & AI", "F8", "The assistant's model and keys."),
                (
                    "Score",
                    "F9",
                    "Sheet music with a cursor that follows the playing.",
                ),
                (
                    "Organ",
                    "F10",
                    "Photographs, stop list and history of the loaded organ.",
                ),
                ("Settings", "Ctrl+,", "Look, sound, MIDI, folders, agents."),
                ("Help Center", "Shift+F1", "Everything explained."),
            ] {
                ui.label(RichText::new(page).strong().color(skin.text));
                ui.label(RichText::new(key).color(skin.accent));
                ui.label(RichText::new(what).color(skin.text));
                ui.end_row();
            }
        });
    ui.add_space(8.0);
    note(
        ui,
        skin,
        "Handy everywhere: F1 lists every shortcut, Ctrl+K finds any command by name, Ctrl+wheel zooms, Escape stops playing and lets go of every key.",
    );
}
