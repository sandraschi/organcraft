//! Music (MIDI library, Mutopia catalogue, import), Demo, Find Organs, and the player bar.
//! Playback and every change go through catalog commands; downloads run on a worker thread.

use crate::shell::ERROR;
use crate::skins::Skin;
use crate::tasks::Task;
use crate::OrganCraftApp;
use eframe::egui::{self, RichText};
use organcraft_core::arrange::Preset;
use organcraft_core::catalogue::{self, Demo, MutopiaPiece, OrganCatalogue};
use organcraft_core::midilib::{EntryUpdate, MidiEntry, UNKNOWN_LICENCE};
use serde_json::{json, Value};
use std::path::PathBuf;

/// Optional local Bach MIDI depot (set `ORGANCRAFT_BACH_DEPOT` or place a sibling `../grandorgue-mcp/midi_depot`).
fn bach_depot_dir() -> Option<PathBuf> {
    if let Some(p) = std::env::var_os("ORGANCRAFT_BACH_DEPOT") {
        let pb = PathBuf::from(p);
        if pb.is_dir() {
            return Some(pb);
        }
    }
    let sibling = PathBuf::from("../grandorgue-mcp/midi_depot");
    sibling.is_dir().then_some(sibling)
}

pub(crate) enum After {
    Keep,
    Play,
    Demo(String),
}

pub(crate) struct Download {
    task: Task<Vec<u8>>,
    piece: MutopiaPiece,
    after: After,
}

pub(crate) struct MusicState {
    pub tab: usize,
    pub lib_query: String,
    pub mut_query: String,
    pub import_path: String,
    pub import_composer: String,
    pub editing: Option<(u64, EntryUpdate)>,
    pub confirm_delete: Option<u64>,
    pub download: Option<Download>,
    pub message: Option<String>,
    pub preset: String,
    pub tempo: f32,
    pub last_play: Option<Value>,
    pub organs_query: String,
    pub organs_kind: Option<&'static str>,
    pub organs: Option<Result<OrganCatalogue, String>>,
    /// Where Save as WAV writes.
    pub export_dir: PathBuf,
}

impl Default for MusicState {
    fn default() -> Self {
        Self {
            tab: 0,
            lib_query: String::new(),
            mut_query: String::new(),
            import_path: String::new(),
            import_composer: String::new(),
            editing: None,
            confirm_delete: None,
            download: None,
            message: None,
            preset: "keep".into(),
            tempo: 1.0,
            last_play: None,
            organs_query: String::new(),
            organs_kind: None,
            organs: None,
            export_dir: crate::export::default_dir(),
        }
    }
}

fn heading(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).color(skin.text).size(26.0));
    ui.add_space(4.0);
}

pub(crate) fn note(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).color(skin.muted).size(14.0));
}

fn minutes(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

fn card<R>(
    ui: &mut egui::Ui,
    skin: &Skin,
    strong: bool,
    add: impl FnOnce(&mut egui::Ui) -> R,
) -> R {
    egui::Frame::group(ui.style())
        .stroke(egui::Stroke::new(
            if strong { 2.0 } else { 1.0 },
            if strong {
                skin.accent
            } else {
                skin.muted.gamma_multiply(0.45)
            },
        ))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
        .inner
}

/// Start a Mutopia download unless one is running.
pub(crate) fn start_download(
    app: &mut OrganCraftApp,
    ctx: &egui::Context,
    piece: MutopiaPiece,
    after: After,
) {
    if app.music.download.is_some() {
        app.music.message = Some("A download is already running.".into());
        return;
    }
    let url = piece.midi_url.clone();
    app.music.message = Some(format!(
        "Downloading {} from the Mutopia Project...",
        piece.title
    ));
    app.music.download = Some(Download {
        task: Task::spawn(ctx, move || {
            organcraft_core::net::get_bytes(&url).map_err(|e| e.to_string())
        }),
        piece,
        after,
    });
}

/// Called every frame: finish a download and do what was asked after it.
pub(crate) fn poll(app: &mut OrganCraftApp) {
    let Some(result) = app.music.download.as_ref().and_then(|d| d.task.poll()) else {
        return;
    };
    let Some(d) = app.music.download.take() else {
        return;
    };
    let added = result.and_then(|bytes| {
        app.session
            .library()
            .and_then(|lib| lib.add_mutopia_bytes(&d.piece, &bytes))
            .map_err(|e| e.to_string())
    });
    match added {
        Err(e) => app.music.message = Some(format!("Download of {} failed: {e}", d.piece.title)),
        Ok(entries) => {
            app.music.message = Some(format!(
                "{} is in your library ({} file{}, {}).",
                d.piece.title,
                entries.len(),
                if entries.len() == 1 { "" } else { "s" },
                d.piece.licence
            ));
            match d.after {
                After::Keep => {}
                After::Play => {
                    if let Some(first) = entries.first() {
                        play_entry(app, first.id);
                    }
                }
                After::Demo(id) => play_demo_now(app, &id),
            }
        }
    }
}

pub(crate) fn play_entry(app: &mut OrganCraftApp, id: u64) {
    if !app.can_play() {
        app.error = Some("Load an organ first (Library, F3).".into());
        return;
    }
    let preset = app.music.preset.clone();
    let tempo = app.music.tempo;
    if let Some(v) = app.exec(
        "midi.play",
        &json!({ "id": id, "preset": preset, "tempo": tempo }),
    ) {
        app.music.last_play = Some(v);
    }
}

fn play_demo_now(app: &mut OrganCraftApp, id: &str) {
    if let Some(v) = app.exec("demo.play", &json!({ "id": id })) {
        app.music.last_play = Some(v);
    }
}

/// Play a demo: straight away when its MIDI is in the library, after a download otherwise.
pub(crate) fn play_demo(app: &mut OrganCraftApp, ctx: &egui::Context, demo: &Demo) {
    if !app.can_play() {
        app.error = Some("Load an organ first (Library, F3).".into());
        return;
    }
    let have = app
        .session
        .library()
        .map(|l| {
            l.entries()
                .iter()
                .any(|e| e.mutopia_id == Some(demo.mutopia_id))
        })
        .unwrap_or(false);
    if have {
        play_demo_now(app, &demo.id);
        return;
    }
    let piece = app
        .session
        .mutopia()
        .ok()
        .and_then(|all| all.iter().find(|p| p.id == demo.mutopia_id).cloned());
    match piece {
        Some(p) => start_download(app, ctx, p, After::Demo(demo.id.clone())),
        None => {
            app.error = Some(format!(
                "Mutopia piece {} is missing from the catalogue.",
                demo.mutopia_id
            ))
        }
    }
}

fn controls_row(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Registration").color(skin.muted));
        egui::ComboBox::from_id_salt("play-preset")
            .selected_text(
                Preset::from_id(&app.music.preset).map_or("Keep my stops", Preset::label),
            )
            .show_ui(ui, |ui| {
                ui.selectable_value(&mut app.music.preset, "keep".to_owned(), "Keep my stops");
                for p in Preset::ALL {
                    ui.selectable_value(&mut app.music.preset, p.id().to_owned(), p.label());
                }
            })
            .response
            .labelled_by(caption.id);
        ui.add_space(12.0);
        let caption = ui.label(RichText::new("Tempo").color(skin.muted));
        ui.add(
            egui::Slider::new(&mut app.music.tempo, 0.25..=3.0)
                .fixed_decimals(2)
                .suffix("x"),
        )
        .labelled_by(caption.id);
    });
}

fn status_lines(ui: &mut egui::Ui, app: &OrganCraftApp, skin: &Skin) {
    if let Some(m) = &app.music.message {
        note(ui, skin, m);
    }
    if let Some(e) = &app.error {
        ui.colored_label(ERROR, e);
    }
}

/// The arrangement of the piece that is playing: which voice went where, which stops.
fn arrangement(ui: &mut egui::Ui, skin: &Skin, v: &Value) {
    egui::CollapsingHeader::new(RichText::new("How it was arranged").color(skin.muted))
        .id_salt("arrangement")
        .show(ui, |ui| {
            for voice in v["voices"].as_array().into_iter().flatten() {
                note(
                    ui,
                    skin,
                    &format!(
                        "voice {}: {} notes, range {}-{} -> {}",
                        voice["name"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or("(unnamed)"),
                        voice["notes"],
                        voice["lowest"],
                        voice["highest"],
                        voice["manual"].as_str().unwrap_or("?")
                    ),
                );
            }
            let stops: Vec<String> = v["registration"]["stops"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|s| {
                    format!(
                        "{} ({})",
                        s["label"].as_str().unwrap_or("?"),
                        s["manual"].as_str().unwrap_or("?")
                    )
                })
                .collect();
            if stops.is_empty() {
                note(ui, skin, "Registration: kept as it was.");
            } else {
                note(ui, skin, &format!("Registration: {}", stops.join(", ")));
            }
        });
}

pub(crate) fn music_page(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    heading(ui, skin, "Music");
    ui.horizontal(|ui| {
        for (i, name) in ["My library", "Free scores (Mutopia)", "Import"]
            .iter()
            .enumerate()
        {
            if ui
                .selectable_label(app.music.tab == i, RichText::new(*name).size(16.0))
                .clicked()
            {
                app.music.tab = i;
            }
        }
    });
    ui.separator();
    controls_row(ui, app, skin);
    status_lines(ui, app, skin);
    if let Some(v) = app.music.last_play.clone() {
        arrangement(ui, skin, &v);
    }
    ui.add_space(4.0);
    match app.music.tab {
        0 => library_tab(ui, app, skin),
        1 => mutopia_tab(ui, app, skin),
        _ => import_tab(ui, app, skin),
    }
}

fn library_tab(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Search").color(skin.muted));
        ui.add(
            egui::TextEdit::singleline(&mut app.music.lib_query)
                .hint_text("title, composer, licence")
                .desired_width(320.0),
        )
        .labelled_by(caption.id);
    });
    let (entries, folder): (Vec<MidiEntry>, String) = match app.session.library() {
        Ok(lib) => (
            lib.search(&app.music.lib_query)
                .into_iter()
                .cloned()
                .collect(),
            lib.dir().display().to_string(),
        ),
        Err(e) => {
            ui.colored_label(ERROR, format!("The MIDI library could not be opened: {e}"));
            return;
        }
    };
    note(ui, skin, &format!("{} pieces in {folder}", entries.len()));
    if entries.is_empty() {
        note(
            ui,
            skin,
            "Empty. Download free organ music from the Mutopia tab, or import your own .mid files.",
        );
        return;
    }
    let organ = app.can_play();
    let mut play = None;
    let mut save_wav = None;
    let mut score = None;
    let mut save = None;
    let mut delete = None;
    egui::ScrollArea::vertical()
        .id_salt("midi-library")
        .show(ui, |ui| {
            for e in &entries {
                card(ui, skin, false, |ui| {
                    if let Some((id, edit)) =
                        app.music.editing.as_mut().filter(|(id, _)| *id == e.id)
                    {
                        for (label, field) in [
                            ("Title", &mut edit.title),
                            ("Composer", &mut edit.composer),
                            ("Licence", &mut edit.licence),
                            ("Notes", &mut edit.notes),
                        ] {
                            ui.horizontal(|ui| {
                                let caption = ui.label(RichText::new(label).color(skin.muted));
                                let text = field.get_or_insert_with(String::new);
                                ui.add(egui::TextEdit::singleline(text).desired_width(420.0))
                                    .labelled_by(caption.id);
                            });
                        }
                        ui.horizontal(|ui| {
                            if ui.button("Save").clicked() {
                                save = Some(*id);
                            }
                            if ui.button("Cancel").clicked() {
                                save = Some(u64::MAX);
                            }
                        });
                        return;
                    }
                    egui::Sides::new().shrink_left().wrap().show(
                        ui,
                        |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&e.title).size(17.0).color(skin.text));
                                note(
                                    ui,
                                    skin,
                                    &format!(
                                        "{}  -  {}  -  {} voice{}  -  {}",
                                        if e.composer.is_empty() {
                                            "composer unknown"
                                        } else {
                                            &e.composer
                                        },
                                        minutes(e.seconds),
                                        e.voices,
                                        if e.voices == 1 { "" } else { "s" },
                                        e.licence
                                    ),
                                );
                                if !e.notes.is_empty() {
                                    note(ui, skin, &e.notes);
                                }
                            });
                        },
                        |ui| {
                            if app.music.confirm_delete == Some(e.id) {
                                if ui
                                    .button(RichText::new("Yes, delete").color(ERROR))
                                    .clicked()
                                {
                                    delete = Some(e.id);
                                }
                                if ui.button("Keep").clicked() {
                                    app.music.confirm_delete = None;
                                }
                                return;
                            }
                            if ui.button("Delete").clicked() {
                                app.music.confirm_delete = Some(e.id);
                            }
                            if ui.button("Edit").clicked() {
                                app.music.editing = Some((
                                    e.id,
                                    EntryUpdate {
                                        title: Some(e.title.clone()),
                                        composer: Some(e.composer.clone()),
                                        licence: Some(e.licence.clone()),
                                        notes: Some(e.notes.clone()),
                                    },
                                ));
                            }
                            if ui
                                .button("Score")
                                .on_hover_text("Show it as sheet music (F9)")
                                .clicked()
                            {
                                score = Some(e.id);
                            }
                            if ui
                                .button("Save as WAV")
                                .on_hover_text(format!(
                                    "Write it as a sound file into {}, played by the organ as it is set now",
                                    app.music.export_dir.display()
                                ))
                                .clicked()
                            {
                                save_wav = Some((e.id, e.title.clone()));
                            }
                            if ui
                                .add_enabled(
                                    organ,
                                    egui::Button::new(RichText::new("Play").strong()),
                                )
                                .on_disabled_hover_text("Load an organ first (F3).")
                                .clicked()
                            {
                                play = Some(e.id);
                            }
                        },
                    );
                });
                ui.add_space(3.0);
            }
        });
    if let Some(id) = save {
        if let Some((eid, upd)) = app.music.editing.take() {
            if id == eid {
                let p = json!({ "id": eid, "title": upd.title, "composer": upd.composer, "licence": upd.licence, "notes": upd.notes });
                app.exec("midi.update", &p);
            }
        }
    }
    if let Some(id) = delete {
        app.music.confirm_delete = None;
        app.exec("midi.delete", &json!({ "id": id }));
    }
    if let Some(id) = play {
        play_entry(app, id);
    }
    if let Some((id, title)) = save_wav {
        crate::export::save_entry(app, ui.ctx(), id, &title);
    }
    if let Some(id) = score {
        crate::score::open_entry(app, id);
    }
}

fn mutopia_tab(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    note(
        ui,
        skin,
        "The Mutopia Project publishes free sheet music with MIDI. Every organ piece there is Public Domain or Creative Commons.",
    );
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Search").color(skin.muted));
        ui.add(
            egui::TextEdit::singleline(&mut app.music.mut_query)
                .hint_text("bach fugue, widor, bwv 565, baroque")
                .desired_width(360.0),
        )
        .labelled_by(caption.id);
    });
    let query = app.music.mut_query.clone();
    let (pieces, total): (Vec<MutopiaPiece>, usize) = match app.session.mutopia() {
        Ok(all) => (
            catalogue::search(all, &query)
                .into_iter()
                .take(120)
                .cloned()
                .collect(),
            all.len(),
        ),
        Err(e) => {
            ui.colored_label(ERROR, e.to_string());
            return;
        }
    };
    let have: Vec<u32> = app
        .session
        .library()
        .map(|l| l.entries().iter().filter_map(|e| e.mutopia_id).collect())
        .unwrap_or_default();
    note(
        ui,
        skin,
        &format!("{} of {total} organ pieces shown", pieces.len()),
    );
    let busy = app.music.download.is_some();
    let organ = app.can_play();
    let mut wanted: Option<(MutopiaPiece, bool)> = None;
    egui::ScrollArea::vertical().id_salt("mutopia").show(ui, |ui| {
        for p in &pieces {
            card(ui, skin, false, |ui| {
                egui::Sides::new().shrink_left().wrap().show(ui, |ui| {
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&p.title).size(16.5).color(skin.text));
                        note(
                            ui,
                            skin,
                            &format!(
                                "{}{}  -  {}  -  {}{}",
                                p.composer,
                                if p.opus.trim().is_empty() { String::new() } else { format!(", {}", p.opus) },
                                p.style,
                                p.licence,
                                if p.zipped { "  -  several movements" } else { "" }
                            ),
                        );
                    });
                }, |ui| {
                        ui.hyperlink_to("Score and details", p.info_url());
                        if have.contains(&p.id) {
                            note(ui, skin, "in your library");
                        } else {
                            if ui.add_enabled(!busy, egui::Button::new("Download")).clicked() {
                                wanted = Some((p.clone(), false));
                            }
                            if ui
                                .add_enabled(!busy && organ, egui::Button::new(RichText::new("Download and play").strong()))
                                .on_disabled_hover_text("Load an organ first (F3), and wait for a running download.")
                                .clicked()
                            {
                                wanted = Some((p.clone(), true));
                            }
                        }
                }
                );
            });
            ui.add_space(3.0);
        }
    });
    if let Some((piece, play)) = wanted {
        let ctx = ui.ctx().clone();
        start_download(
            app,
            &ctx,
            piece,
            if play { After::Play } else { After::Keep },
        );
    }
}

fn import_tab(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    note(
        ui,
        skin,
        "Add a .mid file or a whole folder. Files that do not parse are skipped and listed. Imported files are recorded as 'unknown (personal use only)' unless you know their licence.",
    );
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("File or folder").color(skin.muted));
        ui.add(
            egui::TextEdit::singleline(&mut app.music.import_path)
                .hint_text(r"C:\...\music  or  C:\...\piece.mid")
                .desired_width(460.0),
        )
        .labelled_by(caption.id);
    });
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Composer (optional)").color(skin.muted));
        ui.add(egui::TextEdit::singleline(&mut app.music.import_composer).desired_width(240.0))
            .labelled_by(caption.id);
        if ui.button("Import").clicked() {
            let path = PathBuf::from(app.music.import_path.trim().trim_matches('"'));
            let composer = app.music.import_composer.trim().to_owned();
            import(app, &path, &composer);
        }
    });
    if let Some(depot) = bach_depot_dir() {
        ui.add_space(10.0);
        card(ui, skin, false, |ui| {
            ui.label(
                RichText::new("The Bach collection from grandorgue-mcp")
                    .color(skin.text)
                    .size(16.0),
            );
            note(ui, skin, &format!("{}: about 200 files (fugues, preludes, inventions, chorales, Brandenburgs, Goldberg Variations). The sequencers' licences are unknown, so they are for personal use.", depot.display()));
            if ui.button("Import the Bach collection").clicked() {
                import(app, &depot, "J. S. Bach");
            }
        });
    }
}

fn import(app: &mut OrganCraftApp, path: &std::path::Path, composer: &str) {
    if let Some(v) = app.exec(
        "midi.import",
        &json!({ "path": path, "composer": composer, "licence": UNKNOWN_LICENCE }),
    ) {
        let skipped = v["skipped"].as_array().map_or(0, Vec::len);
        app.music.message = Some(format!(
            "Imported {} file(s); {} skipped{}",
            v["added"],
            skipped,
            if skipped > 0 {
                " (see the list in the command result)"
            } else {
                ""
            }
        ));
        app.music.tab = 0;
    }
}

pub(crate) fn demo_page(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    heading(ui, skin, "Demo");
    note(
        ui,
        skin,
        "Famous organ music, each piece with a registration chosen for it. The first play downloads the free score's MIDI from the Mutopia Project.",
    );
    if !app.can_play() {
        ui.colored_label(
            ERROR,
            "Load an organ first (Library, F3), or switch on the built-in tonewheel organ on the Console.",
        );
    }
    status_lines(ui, app, skin);
    if let Some(v) = app.music.last_play.clone() {
        arrangement(ui, skin, &v);
    }
    let demos = match catalogue::demos() {
        Ok(d) => d,
        Err(e) => {
            ui.colored_label(ERROR, e.to_string());
            return;
        }
    };
    let playing_title = app.session.player().status();
    let busy = app.music.download.is_some();
    let organ = app.can_play();
    let mut chosen: Option<Demo> = None;
    egui::ScrollArea::vertical().id_salt("demo").show(ui, |ui| {
        for (group, title) in [
            ("baroque", "Baroque: Bach and the North Germans"),
            ("french", "French: from Grigny to the cathedral toccata"),
            ("romantic", "Romantic"),
            ("festive", "Festive"),
        ] {
            ui.add_space(8.0);
            ui.label(RichText::new(title).color(skin.accent).size(19.0));
            for d in demos.iter().filter(|d| d.group == group) {
                let now = playing_title.playing && playing_title.title.ends_with(&d.title);
                card(ui, skin, now, |ui| {
                    egui::Sides::new().shrink_left().wrap().show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(format!("{}  -  {}", d.composer, d.title)).size(17.0).color(skin.text));
                            note(ui, skin, &d.blurb);
                            note(
                                ui,
                                skin,
                                &format!(
                                    "Registration: {}{}",
                                    Preset::from_id(&d.preset).map_or("?", Preset::label),
                                    if now { "  -  playing now" } else { "" }
                                ),
                            );
                        });
                    }, |ui| {
                            if ui
                                .add_enabled(organ && !busy, egui::Button::new(RichText::new("Play").strong().size(16.0)))
                                .on_disabled_hover_text("Load an organ first, and wait for a running download.")
                                .clicked()
                            {
                                chosen = Some(d.clone());
                            }
                    }
                    );
                });
                ui.add_space(3.0);
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Tonewheel").color(skin.accent).size(19.0));
        note(
            ui,
            skin,
            "Built-in tonewheel organ demos (no sample set needed). Each button sets a classic drawbar, vibrato/chorus, percussion and rotary registration and plays a built-in Bach theme.",
        );
        let mut chosen_tw: Option<&'static str> = None;
        for (preset_id, title, details) in [
            (
                "ballad",
                "Ballad - Air (BWV 1068)",
                "Drawbars 888000000, Chorus C3, Rotary slow",
            ),
            (
                "full",
                "Full - Toccata in D minor (BWV 565)",
                "Drawbars 888888888, Rotary fast",
            ),
            (
                "jazz",
                "Jazz - Brandenburg No. 3 (BWV 1048)",
                "Drawbars 008000000, Percussion 3rd fast",
            ),
            (
                "gospel",
                "Gospel - Jesu, Joy of Man's Desiring (BWV 147)",
                "Drawbars 800000008, Vibrato V3",
            ),
        ] {
            card(ui, skin, false, |ui| {
                egui::Sides::new().shrink_left().wrap().show(
                    ui,
                    |ui| {
                        ui.vertical(|ui| {
                            ui.label(RichText::new(title).size(17.0).color(skin.text));
                            note(ui, skin, details);
                        });
                    },
                    |ui| {
                        if ui
                            .button(RichText::new("Play").strong().size(16.0))
                            .clicked()
                        {
                            chosen_tw = Some(preset_id);
                        }
                    },
                );
            });
            ui.add_space(3.0);
        }
        if let Some(preset_id) = chosen_tw {
            app.tonewheel_auto = false;
            if let Some(v) = app.exec("tonewheel.demo", &json!({ "preset": preset_id })) {
                app.music.last_play = Some(v);
            }
        }
        ui.add_space(8.0);
        ui.label(RichText::new("Theatre organ and tonewheel organ").color(skin.accent).size(19.0));
        card(ui, skin, false, |ui| {
            note(ui, skin, "Theatre organ: load a theatre set (the free Barton from the South African Virtual Pipe Organ Project is in Find Organs) and play your own MIDI from the Music page. Second touch, traps and percussion are planned.");
            note(ui, skin, "Tonewheel organ: the built-in voice needs no samples. Switch it on in the Console (Tonewheel organ), pull the drawbars, and play your own MIDI from the Music page; percussion, scanner vibrato/chorus (V1-V3, C1-C3), drive, a rotary speaker, and the Tonewheel demo programme above are built in.");
        });
    });
    if let Some(d) = chosen {
        let ctx = ui.ctx().clone();
        play_demo(app, &ctx, &d);
    }
}

pub(crate) fn organs_page(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    heading(ui, skin, "Find Organs");
    if app.music.organs.is_none() {
        app.music.organs = Some(catalogue::organ_catalogue().map_err(|e| e.to_string()));
    }
    let cat = match &app.music.organs {
        Some(Ok(c)) => c.clone(),
        Some(Err(e)) => {
            ui.colored_label(ERROR, e);
            return;
        }
        None => return,
    };
    note(ui, skin, &cat.policy);
    ui.horizontal_wrapped(|ui| {
        let caption = ui.label(RichText::new("Search").color(skin.muted));
        ui.add(
            egui::TextEdit::singleline(&mut app.music.organs_query)
                .hint_text("swedish, theatre, cavaillé, carillon")
                .desired_width(320.0),
        )
        .labelled_by(caption.id);
        for (kind, label) in [
            (None, "All"),
            (Some("free"), "Free"),
            (Some("demo"), "Demo versions"),
            (Some("commercial_odf"), "Paid (ODF only)"),
        ] {
            if ui
                .selectable_label(app.music.organs_kind == kind, label)
                .clicked()
            {
                app.music.organs_kind = kind;
            }
        }
    });
    let found = catalogue::search_organs(&cat, &app.music.organs_query, app.music.organs_kind);
    note(
        ui,
        skin,
        &format!(
            "{} of {} entries. Source: {}",
            found.len(),
            cat.sets.len(),
            cat.source
        ),
    );
    ui.separator();
    egui::ScrollArea::vertical()
        .id_salt("organ-catalogue")
        .show(ui, |ui| {
            for s in found {
                card(ui, skin, s.tested, |ui| {
                    egui::Sides::new().shrink_left().wrap().show(
                        ui,
                        |ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&s.name).size(17.0).color(skin.text));
                                let size = match (s.manuals, s.stops) {
                                    (0, 0) => String::new(),
                                    (m, 0) => format!(
                                        "  -  {m} manual(s){}",
                                        if s.pedal { " and pedal" } else { "" }
                                    ),
                                    (m, st) => format!(
                                        "  -  {m} manual(s){}, {st} stops",
                                        if s.pedal { " and pedal" } else { "" }
                                    ),
                                };
                                let kind = match s.kind.as_str() {
                                    "free" => "free",
                                    "demo" => "free demo",
                                    _ => "paid samples, free ODF",
                                };
                                note(
                                    ui,
                                    skin,
                                    &format!(
                                        "{}  -  {kind}  -  {}  -  {}{size}",
                                        s.maker,
                                        s.format.replace('_', " "),
                                        s.kind_of_organ
                                    ),
                                );
                                note(ui, skin, &s.notes);
                                if s.tested {
                                    ui.label(
                                        RichText::new("Tested with OrganCraft").color(skin.accent),
                                    );
                                }
                            });
                        },
                        |ui| {
                            if ui.button("Open the maker's page").clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(&s.url));
                            }
                        },
                    );
                });
                ui.add_space(3.0);
            }
        });
}

/// Player bar: shown while something plays or is paused.
pub(crate) fn player_bar(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let st = app.session.player().status();
    if !st.playing {
        return;
    }
    egui::Panel::bottom("player").show(ui, |ui| {
        ui.add_space(3.0);
        ui.horizontal(|ui| {
            let pause_label = if st.paused { "Resume" } else { "Pause" };
            if ui.button(pause_label).clicked() {
                app.exec("player.pause", &json!({ "paused": !st.paused }));
            }
            if ui.button("Stop").clicked() {
                app.exec("player.stop", &json!({}));
            }
            ui.label(RichText::new(&st.title).color(skin.text).strong());
            let frac = if st.duration_s > 0.0 {
                (st.position_s / st.duration_s) as f32
            } else {
                0.0
            };
            ui.add(
                egui::ProgressBar::new(frac.clamp(0.0, 1.0))
                    .desired_width(260.0)
                    .text(format!(
                        "{} / {}",
                        minutes(st.position_s),
                        minutes(st.duration_s)
                    )),
            );
            let mut tempo = st.tempo;
            let caption = ui.label(RichText::new("Tempo").color(skin.muted));
            let r = ui
                .add(
                    egui::Slider::new(&mut tempo, 0.25..=3.0)
                        .fixed_decimals(2)
                        .suffix("x"),
                )
                .labelled_by(caption.id);
            if r.changed() {
                app.exec("player.tempo", &json!({ "tempo": tempo }));
            }
            note(ui, skin, &format!("{} keys held", st.keys_held));
        });
        ui.add_space(3.0);
    });
}
