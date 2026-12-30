//! The Library, MIDI and Settings pages.

use crate::actions::Action;
use crate::console::Act;
use crate::midi_monitor;
use crate::shell::{self, ERROR};
use crate::skins::{Skin, SKINS};
use crate::{library, OrganCraftApp, Settings, StatusBar};
use eframe::egui::{self, RichText, Sense, Vec2};
use organcraft_core::engine::{AudioDeviceInfo, Engine};
use std::path::PathBuf;

fn heading(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).color(skin.text).size(26.0));
    ui.add_space(6.0);
}

fn note(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).color(skin.muted).size(14.0));
}

pub(crate) fn library(
    ui: &mut egui::Ui,
    app: &mut OrganCraftApp,
    skin: &Skin,
    acts: &mut Vec<Act>,
) {
    heading(ui, skin, "Library");
    shell::loading_line(ui, app, skin);
    if let Some(err) = &app.error {
        ui.colored_label(ERROR, err);
    }
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Open a file").color(skin.muted));
        let edit = ui
            .add(
                egui::TextEdit::singleline(&mut app.path_input)
                    .hint_text(r"C:\...\Organ.organ  or  C:\...\Set.orgue")
                    .desired_width(520.0),
            )
            .labelled_by(caption.id);
        if std::mem::take(&mut app.focus_path_input) {
            edit.request_focus();
        }
        let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
        if (ui.button("Load").clicked() || enter) && !app.path_input.trim().is_empty() {
            acts.push(Act::Load(PathBuf::from(
                app.path_input.trim().trim_matches('"'),
            )));
        }
    });
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Search").color(skin.muted));
        ui.add(
            egui::TextEdit::singleline(&mut app.library_filter)
                .hint_text("organ name")
                .desired_width(320.0),
        )
        .labelled_by(caption.id);
        if ui.button("Rescan folders").clicked() {
            app.library = library::scan_all(&app.settings.extra_folders);
        }
        note(ui, skin, &format!("{} organs found", app.library.len()));
    });
    ui.separator();
    if app.library.is_empty() {
        note(
            ui,
            skin,
            r"No organs found. Until you add one, the built-in tonewheel voice plays. Install a free starter organ here, or put sets under GrandOrgue\organs or GrandOrgue\packages in your user folder, or add a folder in Settings > Library.",
        );
        ui.add_space(6.0);
        crate::onboard::starter_list(ui, app, skin);
        return;
    }
    let filter = app.library_filter.to_lowercase();
    let loading = app.loading.is_some();
    egui::ScrollArea::vertical()
        .id_salt("library")
        .show(ui, |ui| {
            for entry in app
                .library
                .iter()
                .filter(|e| filter.is_empty() || e.name.to_lowercase().contains(&filter))
            {
                let current = app.loaded_path.as_deref() == Some(entry.path.as_path());
                egui::Frame::group(ui.style())
                    .stroke(egui::Stroke::new(
                        if current { 2.0 } else { 1.0 },
                        if current {
                            skin.accent
                        } else {
                            skin.muted.gamma_multiply(0.45)
                        },
                    ))
                    .show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.label(RichText::new(&entry.name).size(18.0).color(skin.text));
                                note(
                                    ui,
                                    skin,
                                    &format!(
                                        "{} stops{}",
                                        entry.stops,
                                        if current { "  -  playing now" } else { "" }
                                    ),
                                );
                                ui.label(
                                    RichText::new(entry.path.display().to_string())
                                        .size(12.5)
                                        .color(skin.muted),
                                );
                            });
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let label = if current { "Reload" } else { "Load" };
                                    if ui
                                        .add_enabled(!loading, egui::Button::new(label))
                                        .on_disabled_hover_text("Another organ is loading.")
                                        .clicked()
                                    {
                                        acts.push(Act::Load(entry.path.clone()));
                                    }
                                },
                            );
                        });
                    });
                ui.add_space(4.0);
            }
        });
}

/// Channel plan of the zero-config MIDI map, as the engine implements it.
fn channel_plan(ui: &mut egui::Ui, app: &OrganCraftApp, skin: &Skin) {
    let snap = app.snapshot();
    egui::Grid::new("channel-plan")
        .striped(true)
        .spacing([24.0, 6.0])
        .show(ui, |ui| {
            ui.label(RichText::new("MIDI channel").color(skin.accent));
            ui.label(RichText::new("Plays").color(skin.accent));
            ui.end_row();
            let keyboards: Vec<&str> = snap
                .manuals
                .iter()
                .filter(|m| !m.1)
                .map(|m| m.0.as_str())
                .collect();
            for ch in 1..=3usize {
                ui.label(ch.to_string());
                ui.label(match keyboards.get(ch - 1) {
                    Some(name) => format!("{name} (keyboard {ch})"),
                    None if snap.manuals.is_empty() => format!("keyboard {ch}"),
                    None => format!("nothing: this organ has no keyboard {ch}"),
                });
                ui.end_row();
            }
            ui.label("4");
            ui.label(
                snap.manuals
                    .iter()
                    .find(|m| m.1)
                    .map_or("the pedal".to_owned(), |m| format!("{} (pedal)", m.0)),
            );
            ui.end_row();
            ui.label("any, controller 11 or 7");
            ui.label("swell enclosures");
            ui.end_row();
        });
}

fn ports(ui: &mut egui::Ui, app: &OrganCraftApp, skin: &Skin) {
    let Some(st) = &app.status else {
        note(ui, skin, "No audio engine, so no MIDI inputs are open.");
        return;
    };
    if st.midi_ports.is_empty() {
        note(
            ui,
            skin,
            "No MIDI inputs found. Plug in a keyboard: it is picked up within a few seconds.",
        );
        return;
    }
    egui::Grid::new("midi-ports")
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for h in ["", "Input", "State", "Messages"] {
                ui.label(RichText::new(h).color(skin.accent));
            }
            ui.end_row();
            for (i, p) in st.midi_ports.iter().enumerate() {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                let flash = app.midi_flash.get(i).copied().unwrap_or(0.0);
                let colour = if p.error.is_some() {
                    ERROR
                } else {
                    skin.bed.lerp_to_gamma(skin.accent, 0.25 + 0.75 * flash)
                };
                ui.painter().circle_filled(dot.center(), 5.5, colour);
                ui.label(&p.name);
                match &p.error {
                    None if p.open => ui.label("open"),
                    None => ui.label("closed"),
                    Some(e) => ui.colored_label(ERROR, e),
                };
                ui.label(p.messages.to_string());
                ui.end_row();
            }
        });
}

pub(crate) fn midi(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    egui::ScrollArea::vertical()
        .id_salt("midi-page")
        .show(ui, |ui| midi_body(ui, app, skin));
}

/// The sound outputs, asked for once on a worker: Windows takes about half a second to answer.
#[derive(Default)]
pub(crate) struct SoundOutputs {
    task: Option<crate::tasks::Task<Vec<AudioDeviceInfo>>>,
    list: Option<Vec<AudioDeviceInfo>>,
}

impl SoundOutputs {
    fn poll(&mut self, ctx: &egui::Context) {
        if self.list.is_some() {
            return;
        }
        let task = self
            .task
            .get_or_insert_with(|| crate::tasks::Task::spawn(ctx, || Ok(Engine::audio_devices())));
        if let Some(answer) = task.poll() {
            self.list = Some(answer.unwrap_or_default());
            self.task = None;
        }
    }
}

fn midi_body(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    heading(ui, skin, "MIDI");
    ui.horizontal_wrapped(|ui| {
        note(
            ui,
            skin,
            "Every MIDI input is opened at start, and a device plugged in or out is noticed within a few seconds.",
        );
        if ui.button("Rescan MIDI inputs").clicked() {
            app.exec("midi.rescan", &serde_json::json!({}));
        }
    });
    ui.add_space(8.0);
    ports(ui, app, skin);
    ui.add_space(14.0);
    midi_monitor::routing_section(ui, app, skin);
    ui.label(RichText::new("Channel plan").color(skin.text).size(18.0));
    channel_plan(ui, app, skin);
    ui.add_space(14.0);
    ui.label(
        RichText::new("MIDI Learn and CC bindings")
            .color(skin.text)
            .size(18.0),
    );
    let (midi_map, learning) = app
        .session
        .engine()
        .map(|e| e.midi_map())
        .unwrap_or_default();
    let bindings = &midi_map.bindings;
    // One expression pedal per swell box: a Learn button for every enclosure of the organ.
    let boxes: Vec<String> = app
        .session
        .engine()
        .map(|e| e.enclosures().into_iter().map(|(n, _)| n).collect())
        .unwrap_or_default();
    let target_name = |t: &organcraft_core::midi_map::MidiTarget| -> String {
        use organcraft_core::midi_map::MidiTarget as T;
        match t {
            T::Enclosure { index } => boxes.get(*index).map_or_else(
                || format!("swell box {}", index + 1),
                |n| format!("swell box {n}"),
            ),
            T::Stop { index } => format!("stop {}", index + 1),
            T::Coupler { index } => format!("coupler {}", index + 1),
            T::Tremulant { index } => format!("tremulant {}", index + 1),
            T::ReverbWet => "the reverb".to_owned(),
            T::GeneralCancel => "General Cancel".to_owned(),
        }
    };
    if let Some(target) = &learning {
        note(
            ui,
            skin,
            &format!(
                "Move the pedal or knob now: the next MIDI controller is bound to {}.",
                target_name(target)
            ),
        );
    }
    if boxes.is_empty() {
        note(
            ui,
            skin,
            "Load an organ with swell boxes to give each box its own expression pedal.",
        );
    }
    ui.horizontal_wrapped(|ui| {
        for (i, name) in boxes.iter().enumerate() {
            if ui
                .button(format!("Learn {name}"))
                .on_hover_text("Bind the next MIDI controller you move to this swell box")
                .clicked()
            {
                app.exec(
                    "midi.learn",
                    &serde_json::json!({ "kind": "enclosure", "index": i }),
                );
            }
        }
        if ui.button("Learn Reverb").clicked() {
            app.exec("midi.learn", &serde_json::json!({ "kind": "reverb" }));
        }
        if ui.button("Learn GC").clicked() {
            app.exec(
                "midi.learn",
                &serde_json::json!({ "kind": "general_cancel" }),
            );
        }
        if learning.is_some() && ui.button("Cancel Learn").clicked() {
            app.exec("midi.learn", &serde_json::json!({ "cancel": true }));
        }
        if !bindings.is_empty() && ui.button("Clear bindings").clicked() {
            app.exec("midi.map_clear", &serde_json::json!({}));
        }
    });
    if bindings.is_empty() {
        note(
            ui,
            skin,
            "No custom CC bindings yet: CC 7 and CC 11 move all swell boxes together. Once any box \
             has its own pedal, CC 7 and 11 move only the boxes bound to them.",
        );
    } else {
        for b in bindings {
            let ch = b.channel.map_or_else(
                || "any channel".to_owned(),
                |c| format!("channel {}", c + 1),
            );
            note(
                ui,
                skin,
                &format!("CC {} on {ch} moves {}", b.cc, target_name(&b.target)),
            );
        }
    }
    ui.add_space(14.0);
    midi_output_section(ui, app, skin);
    ui.add_space(14.0);
    midi_monitor::monitor(ui, app, skin);
}

fn midi_output_section(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.label(
        RichText::new("MIDI Output (console feedback)")
            .color(skin.text)
            .size(18.0),
    );
    note(
        ui,
        skin,
        "Send stop, coupler, tremulant, switch, swell, and General Cancel state to a hardware console or illuminated controller.",
    );
    let (connected, channel, sent) = app
        .session
        .engine()
        .map_or((None, 1u8, 0u64), |e| e.midi_output_status());
    let outputs = organcraft_core::midi_out::list_outputs();
    ui.horizontal_wrapped(|ui| {
        let port_lbl = ui.label(RichText::new("Output port").color(skin.muted));
        let selected = connected.as_deref().unwrap_or("Off");
        egui::ComboBox::from_id_salt("midi_output_port")
            .selected_text(selected)
            .show_ui(ui, |ui| {
                if ui.selectable_label(connected.is_none(), "Off").clicked() {
                    app.exec(
                        "midi.output_set",
                        &serde_json::json!({ "port": "", "channel": channel }),
                    );
                }
                for name in &outputs {
                    let is_cur = connected.as_deref() == Some(name.as_str());
                    if ui.selectable_label(is_cur, name).clicked() {
                        app.exec(
                            "midi.output_set",
                            &serde_json::json!({ "port": name, "channel": channel }),
                        );
                    }
                }
            })
            .response
            .labelled_by(port_lbl.id);
        let ch_lbl = ui.label(RichText::new("Channel").color(skin.muted));
        let mut ch = channel;
        if ui
            .add(egui::DragValue::new(&mut ch).range(1..=16))
            .labelled_by(ch_lbl.id)
            .changed()
        {
            app.exec(
                "midi.output_set",
                &serde_json::json!({
                    "port": connected.as_deref().unwrap_or(""),
                    "channel": ch,
                }),
            );
        }
        note(ui, skin, &format!("{sent} feedback messages sent"));
    });
}

/// Pure view of the MIDI ports, per-input channel routing, and CC bindings sections for tests
/// and golden snapshots (same widgets as [`midi`], without requiring a live audio engine).
#[cfg(test)]
pub(crate) fn midi_ports_and_bindings_view(
    ui: &mut egui::Ui,
    skin: &Skin,
    port_names: &[String],
    routes: &organcraft_core::midi_input::InputRoutes,
    manuals: &[String],
    boxes: &[String],
    bindings: &[organcraft_core::midi_map::MidiBinding],
) {
    heading(ui, skin, "MIDI");
    note(
        ui,
        skin,
        "Every MIDI input is opened at start, and a device plugged in or out is noticed within a few seconds.",
    );
    ui.add_space(8.0);
    egui::Grid::new("midi-ports-view")
        .striped(true)
        .spacing([18.0, 6.0])
        .show(ui, |ui| {
            for h in ["", "Input", "State", "Messages"] {
                ui.label(RichText::new(h).color(skin.accent));
            }
            ui.end_row();
            for name in port_names {
                let (dot, _) = ui.allocate_exact_size(Vec2::splat(12.0), Sense::hover());
                ui.painter().circle_filled(
                    dot.center(),
                    5.5,
                    skin.bed.lerp_to_gamma(skin.accent, 0.25),
                );
                ui.label(name);
                ui.label("open");
                ui.label("0");
                ui.end_row();
            }
        });
    ui.add_space(14.0);
    let mut adding = None;
    let _ = midi_monitor::routing(ui, skin, port_names, routes, manuals, &mut adding);
    ui.add_space(14.0);
    ui.label(
        RichText::new("MIDI Learn and CC bindings")
            .color(skin.text)
            .size(18.0),
    );
    let target_name = |t: &organcraft_core::midi_map::MidiTarget| -> String {
        use organcraft_core::midi_map::MidiTarget as T;
        match t {
            T::Enclosure { index } => boxes.get(*index).map_or_else(
                || format!("swell box {}", index + 1),
                |n| format!("swell box {n}"),
            ),
            T::Stop { index } => format!("stop {}", index + 1),
            T::Coupler { index } => format!("coupler {}", index + 1),
            T::Tremulant { index } => format!("tremulant {}", index + 1),
            T::ReverbWet => "the reverb".to_owned(),
            T::GeneralCancel => "General Cancel".to_owned(),
        }
    };
    for b in bindings {
        let ch = b.channel.map_or_else(
            || "any channel".to_owned(),
            |c| format!("channel {}", c + 1),
        );
        note(
            ui,
            skin,
            &format!("CC {} on {ch} moves {}", b.cc, target_name(&b.target)),
        );
    }
}

pub(crate) const SECTIONS: [&str; 7] = [
    "Appearance",
    "Audio",
    "MIDI",
    "Library",
    "Agents and MCP",
    "AI and Chat",
    "Reset",
];
pub(crate) const SECTION_AUDIO: usize = 1;

pub(crate) fn settings(
    ui: &mut egui::Ui,
    app: &mut OrganCraftApp,
    skin: &Skin,
    pending: &mut Vec<Action>,
) {
    heading(ui, skin, "Settings");
    egui::Panel::left("settings-sections")
        .resizable(false)
        .exact_size(190.0)
        .show(ui, |ui| {
            for (i, name) in SECTIONS.iter().enumerate() {
                if ui
                    .add_sized(
                        [ui.available_width(), 30.0],
                        egui::Button::new(*name).selected(app.settings_section == i),
                    )
                    .clicked()
                {
                    app.settings_section = i;
                }
            }
        });
    egui::CentralPanel::default().show(ui, |ui| {
        egui::ScrollArea::vertical()
            .id_salt("settings-body")
            .show(ui, |ui| {
                ui.add_space(4.0);
                match app.settings_section {
                    0 => appearance(ui, app, skin, pending),
                    1 => audio(ui, app, skin),
                    2 => {
                        ports(ui, app, skin);
                        ui.add_space(12.0);
                        channel_plan(ui, app, skin);
                    }
                    3 => folders(ui, app, skin),
                    4 => agents(ui, app, skin),
                    5 => crate::llm_page::llm_settings(ui, app, skin),
                    _ => reset(ui, app, skin),
                }
            });
    });
}

fn appearance(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin, pending: &mut Vec<Action>) {
    ui.label(RichText::new("Skin").color(skin.text).size(18.0));
    for (i, s) in SKINS.iter().enumerate() {
        let (ratio, weakest) = shell::weakest_contrast(s);
        ui.horizontal(|ui| {
            if ui
                .radio(
                    app.settings.skin == i && !app.settings.follow_system_theme,
                    s.name,
                )
                .clicked()
            {
                app.settings.skin = i;
                if s.dark {
                    app.settings.last_dark_skin = i;
                }
                app.settings.follow_system_theme = false;
                app.save_settings();
            }
            note(
                ui,
                skin,
                &format!("weakest text contrast {ratio:.1}:1 ({weakest})"),
            );
        });
    }
    if ui
        .checkbox(
            &mut app.settings.follow_system_theme,
            "Follow the system light or dark setting",
        )
        .changed()
    {
        app.save_settings();
    }
    ui.add_space(10.0);
    ui.label(RichText::new("Zoom").color(skin.text).size(18.0));
    ui.horizontal(|ui| {
        let mut z = ui.ctx().zoom_factor();
        let caption = ui.label(RichText::new("Size").color(skin.muted));
        if ui
            .add(egui::Slider::new(&mut z, 0.6..=2.5).fixed_decimals(2))
            .labelled_by(caption.id)
            .changed()
        {
            ui.ctx().set_zoom_factor(z);
        }
        if ui.button("100%").clicked() {
            pending.push(Action::ZoomReset);
        }
        note(ui, skin, "Also Ctrl + mouse wheel.");
    });
    ui.add_space(10.0);
    ui.label(RichText::new("Layout").color(skin.text).size(18.0));
    if ui
        .checkbox(&mut app.settings.tab_bar, "Show the tab bar (Ctrl+B)")
        .changed()
    {
        app.save_settings();
    }
    ui.horizontal(|ui| {
        note(ui, skin, "Status bar:");
        for (value, label) in [
            (StatusBar::Bottom, "Bottom"),
            (StatusBar::Top, "Top"),
            (StatusBar::Off, "Off"),
        ] {
            if ui.radio(app.settings.status_bar == value, label).clicked() {
                app.settings.status_bar = value;
                app.save_settings();
            }
        }
    });
}

fn audio(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.label(RichText::new("Output").color(skin.text).size(18.0));
    match &app.status {
        Some(st) => {
            note(
                ui,
                skin,
                &format!(
                    "{}, {} Hz, {} channels. {} voices sounding.",
                    st.audio_device, st.sample_rate, st.channels, st.voices
                ),
            );
        }
        None => {
            ui.colored_label(
                ERROR,
                app.engine_error
                    .clone()
                    .unwrap_or_else(|| "No audio engine.".to_owned()),
            );
        }
    }
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Buffer size").color(skin.muted));
        for frames in [128u32, 256, 512, 1024] {
            if ui.button(format!("{frames} frames")).clicked() {
                app.exec(
                    "audio.configure",
                    &serde_json::json!({ "buffer_frames": frames }),
                );
            }
        }
    });
    ui.add_space(4.0);
    let current_cap = app.session.engine().map_or(2048, |e| e.max_voices());
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Polyphony cap").color(skin.muted));
        for cap in [128usize, 256, 512, 1024, 2048] {
            if ui
                .selectable_label(current_cap == cap, format!("{cap} voices"))
                .clicked()
            {
                app.exec(
                    "engine.polyphony",
                    &serde_json::json!({ "max_voices": cap }),
                );
            }
        }
    });
    ui.add_space(4.0);
    let wind_depth = app.session.engine().map_or(0.0, |e| e.wind_depth());
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Wind supply").color(skin.muted));
        for (label, d) in [
            ("Steady (0%)", 0.0f32),
            ("Classic (50%)", 0.5),
            ("Baroque (100%)", 1.0),
        ] {
            if ui
                .selectable_label((wind_depth - d).abs() < 0.05, label)
                .clicked()
            {
                app.exec("engine.wind", &serde_json::json!({ "depth": f64::from(d) }));
            }
        }
    });
    if let Some(routes) = app.session.engine().map(|e| e.audio_routing()) {
        if !routes.is_empty() {
            ui.add_space(4.0);
            let ch_note = app.status.as_ref().map_or(2, |s| s.channels);
            ui.label(
                RichText::new(format!(
                    "Multi-output routing (device: {ch_note} ch; pairs above device channels fold down to 1-2)"
                ))
                .color(skin.muted)
                .size(12.5),
            );
            for (group, name, pair) in routes {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&name).color(skin.text));
                    for (p, lbl) in [(0u8, "Ch 1-2"), (1, "Ch 3-4"), (2, "Ch 5-6"), (3, "Ch 7-8")] {
                        if ui.selectable_label(pair == p, lbl).clicked() {
                            app.exec(
                                "audio.route_set",
                                &serde_json::json!({ "group": group, "pair": p }),
                            );
                        }
                    }
                });
            }
        }
    }
    ui.add_space(4.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Output device").color(skin.muted));
        app.outputs.poll(ui.ctx());
        if app.outputs.list.is_none() {
            ui.label(RichText::new("Looking for sound devices...").color(skin.muted));
        }
        for dev in app.outputs.list.clone().unwrap_or_default() {
            let label = if dev.is_default {
                format!("{} (default)", dev.name)
            } else {
                dev.name.clone()
            };
            if ui.button(label).clicked() {
                app.exec(
                    "audio.configure",
                    &serde_json::json!({ "device": dev.name }),
                );
            }
        }
        if app.outputs.list.is_some() && ui.button("Look again").clicked() {
            app.outputs = SoundOutputs::default();
        }
    });
    ui.horizontal(|ui| {
        let mut m = app.settings.master;
        let caption = ui.label(RichText::new("Master volume").color(skin.muted));
        let r = ui
            .add(egui::Slider::new(&mut m, 0.02..=1.0).fixed_decimals(2))
            .labelled_by(caption.id);
        if r.changed() {
            app.set_master(m);
        }
        if r.drag_stopped() {
            app.save_settings();
        }
    });
    ui.add_space(12.0);
    ui.label(
        RichText::new("Inputs for recording")
            .color(skin.text)
            .size(18.0),
    );
    if ui.button("List audio inputs").clicked() {
        app.inputs = Some(
            app.session
                .execute("capture.inputs", &serde_json::json!({}))
                .map_err(|e| e.to_string()),
        );
    }
    match &app.inputs {
        None => {}
        Some(Err(e)) => {
            ui.colored_label(ERROR, e);
        }
        Some(Ok(list)) => {
            for d in list.as_array().into_iter().flatten() {
                note(
                    ui,
                    skin,
                    &format!(
                        "{}{}: {} Hz, {} channels",
                        d["name"].as_str().unwrap_or("?"),
                        if d["is_default"].as_bool() == Some(true) {
                            " (default)"
                        } else {
                            ""
                        },
                        d["sample_rate"],
                        d["channels"]
                    ),
                );
            }
        }
    }
}

fn folders(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.label(
        RichText::new("Folders scanned for organs")
            .color(skin.text)
            .size(18.0),
    );
    for d in library::library_dirs() {
        note(ui, skin, &d.display().to_string());
    }
    let mut remove = None;
    for (i, d) in app.settings.extra_folders.iter().enumerate() {
        ui.horizontal(|ui| {
            let missing = if d.is_dir() { "" } else { "  (not found)" };
            ui.label(format!("{}{missing}", d.display()));
            if ui.small_button("Remove").clicked() {
                remove = Some(i);
            }
        });
    }
    if let Some(i) = remove {
        app.settings.extra_folders.remove(i);
        app.save_settings();
        app.library = library::scan_all(&app.settings.extra_folders);
    }
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Add a folder").color(skin.muted));
        ui.add(egui::TextEdit::singleline(&mut app.folder_input).desired_width(420.0))
            .labelled_by(caption.id);
        if ui.button("Add").clicked() {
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
    });
    note(ui, skin, &format!("{} organs found.", app.library.len()));
}

fn copy_row(ui: &mut egui::Ui, skin: &Skin, label: &str, text: &str) {
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new(label).color(skin.muted));
        ui.label(RichText::new(text).monospace());
        if ui.small_button("Copy").clicked() {
            ui.ctx().copy_text(text.to_owned());
        }
    });
}

pub(crate) fn agents(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.label(RichText::new("Agents and MCP").color(skin.text).size(18.0));
    note(
        ui,
        skin,
        "Every action in this window is also a command for scripts and AI agents (organcraft-mcp).",
    );
    let exe = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("organcraft-mcp.exe")))
        .map_or("organcraft-mcp.exe".to_owned(), |p| p.display().to_string());
    let home = organcraft_core::starter::home().unwrap_or_default();
    let server = format!(
        "\"{exe}\" mcp --automation-read-root \"{}\" --automation-write-root \"{}\"",
        home.join("GrandOrgue").display(),
        home.join("Music").display()
    );
    note(
        ui,
        skin,
        "An agent reads files only in the two folders named here and writes only in the second. Put in your own; both must exist.",
    );
    copy_row(ui, skin, "Headless server:", &server);
    copy_row(
        ui,
        skin,
        "Drive this window:",
        &format!(
            "{server} --connect {}",
            organcraft_core::control::DEFAULT_PORT
        ),
    );
    ui.add_space(8.0);
    match &app.control {
        Some((port, _)) => {
            ui.label(
                RichText::new(format!(
                    "Control port {port} is open. Programs on this computer can play and change this console."
                ))
                .color(skin.accent),
            );
        }
        None => {
            note(ui, skin, "The control port is closed.");
            if ui
                .button(format!(
                    "Open control port {}",
                    organcraft_core::control::DEFAULT_PORT
                ))
                .clicked()
            {
                let ctx = ui.ctx().clone();
                app.start_control(organcraft_core::control::DEFAULT_PORT, ctx);
            }
        }
    }
}

fn reset(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.label(RichText::new("Reset").color(skin.text).size(18.0));
    note(
        ui,
        skin,
        "Puts skin, zoom, volume, layout, recent organs and added folders back to their defaults. Organs and recordings are not touched.",
    );
    if ui.button("Reset all settings").clicked() {
        app.settings = Settings::default();
        app.set_master(app.settings.master);
        ui.ctx().set_zoom_factor(1.0);
        app.save_settings();
        app.library = library::scan_all(&[]);
    }
}
