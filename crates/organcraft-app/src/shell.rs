//! The workstation shell around the pages: menu bar, top bar, tab bar, status bar, the loading
//! line and the dialogs (command palette, keyboard shortcuts, licenses, about).

use crate::actions::{self, Action, ActionInfo, MENUS};
use crate::console::Act;
use crate::skins::{self, Skin, SKINS};
use crate::{help, Dialog, OrganCraftApp, Page, StatusBar};
use eframe::egui::{self, Color32, RichText, Sense, Stroke, Vec2};

pub(crate) const ERROR: Color32 = Color32::from_rgb(240, 96, 96);

/// Larger type than egui's defaults, per the fleet desktop guardrails.
pub(crate) fn bump_type(ctx: &egui::Context) {
    use egui::{FontFamily, FontId, TextStyle};
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(23.0, FontFamily::Proportional),
            ),
            (TextStyle::Body, FontId::new(16.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(16.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(14.0, FontFamily::Monospace),
            ),
            (
                TextStyle::Small,
                FontId::new(12.5, FontFamily::Proportional),
            ),
        ]
        .into();
    });
}

/// While any top menu is open, hovering another title switches to it (craft menu standard).
fn switch_on_hover(ctx: &egui::Context, titles: &[egui::Response]) {
    let is_open =
        |t: &egui::Response| egui::Popup::is_id_open(ctx, egui::Popup::default_response_id(t));
    if !titles.iter().any(is_open) {
        return;
    }
    if let Some(title) = titles
        .iter()
        .find(|t| t.hovered() && !t.clicked() && !is_open(t))
    {
        egui::Popup::open_id(ctx, egui::Popup::default_response_id(title));
    }
}

fn action_button(
    ui: &mut egui::Ui,
    app: &OrganCraftApp,
    a: &ActionInfo,
    pending: &mut Vec<Action>,
) {
    if a.separator_before {
        ui.separator();
    }
    let mut button = egui::Button::new(a.label);
    if let Some(s) = a.shortcut {
        button = button.shortcut_text(ui.ctx().format_shortcut(&s));
    }
    let selected = match a.action {
        Action::ToggleTabBar => app.settings.tab_bar,
        _ => false,
    };
    let (_, _, _, can_undo, can_redo) = app.session.combo_summary();
    let (enabled, why) = match a.action {
        _ if a.needs_organ && !app.organ_loaded() => (false, "Load an organ first."),
        Action::Undo => (can_undo, "No stop change to undo."),
        Action::Redo => (can_redo, "Nothing undone to redo."),
        Action::RestoreCombinations => (
            app.session.has_odf_combinations(),
            "This organ's definition has no combinations of its own.",
        ),
        _ => (true, ""),
    };
    let resp = ui
        .add_enabled(enabled, button.selected(selected))
        .on_disabled_hover_text(why);
    if resp.clicked() {
        pending.push(a.action);
        ui.close();
    }
}

fn menu_items(ui: &mut egui::Ui, app: &mut OrganCraftApp, menu: &str, pending: &mut Vec<Action>) {
    for a in actions::ACTIONS.iter().filter(|a| a.menu == menu) {
        action_button(ui, app, a, pending);
        if a.action == Action::OpenOrgan {
            ui.menu_button("Open Recent", |ui| {
                if app.settings.recent.is_empty() {
                    ui.add_enabled(false, egui::Button::new("No recent organs"));
                }
                for path in app.settings.recent.clone() {
                    let name = path
                        .to_string_lossy()
                        .rsplit(['\\', '/', ':'])
                        .next()
                        .unwrap_or_default()
                        .to_owned();
                    if ui
                        .button(name)
                        .on_hover_text(path.display().to_string())
                        .clicked()
                    {
                        app.begin_load(&path);
                        ui.close();
                    }
                }
                ui.separator();
                if ui.button("Clear Recent Organs").clicked() {
                    app.settings.recent.clear();
                    app.save_settings();
                    ui.close();
                }
            });
        }
    }
    if menu == "View" {
        ui.menu_button("Status Bar", |ui| {
            for (value, label) in [
                (StatusBar::Bottom, "Bottom"),
                (StatusBar::Top, "Top"),
                (StatusBar::Off, "Off"),
            ] {
                if ui.radio(app.settings.status_bar == value, label).clicked() {
                    app.settings.status_bar = value;
                    app.save_settings();
                    ui.close();
                }
            }
        });
        ui.menu_button("Skin", |ui| {
            for (i, s) in SKINS.iter().enumerate() {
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
                    ui.close();
                }
            }
            ui.separator();
            if ui
                .radio(app.settings.follow_system_theme, "Use System Setting")
                .clicked()
            {
                app.settings.follow_system_theme = true;
                app.save_settings();
                ui.close();
            }
        });
    }
}

pub(crate) fn menu_bar(ui: &mut egui::Ui, app: &mut OrganCraftApp, pending: &mut Vec<Action>) {
    egui::Panel::top("menu").show(ui, |ui| {
        egui::MenuBar::new().ui(ui, |ui| {
            let mut titles = Vec::with_capacity(MENUS.len());
            for menu in MENUS {
                titles.push(
                    ui.menu_button(menu, |ui| menu_items(ui, app, menu, pending))
                        .response,
                );
            }
            switch_on_hover(ui.ctx(), &titles);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    RichText::new("Safe Rust (0 unsafe)")
                        .size(12.5)
                        .color(app.skin().muted),
                )
                .on_hover_text("OrganCraft's own code in this window. The C interface of the DAW plug-in needs unsafe code.");
            });
        });
    });
}

/// A painted sun (in a dark skin) or crescent moon (in a light skin). Fonts have no glyphs for
/// these, so they are drawn, never typed.
fn theme_button(ui: &mut egui::Ui, skin: &Skin) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::click());
    let label = if skin.dark {
        "Switch to the light skin"
    } else {
        "Switch to the dark skin"
    };
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, label));
    if ui.is_rect_visible(rect) {
        let v = ui.style().interact(&resp);
        ui.painter().rect(
            rect,
            egui::CornerRadius::same(6),
            v.bg_fill,
            v.bg_stroke,
            egui::StrokeKind::Inside,
        );
        let c = rect.center();
        if skin.dark {
            let sun = Color32::from_rgb(251, 191, 36);
            ui.painter().circle_filled(c, 4.5, sun);
            for i in 0..8 {
                let angle = i as f32 * std::f32::consts::TAU / 8.0;
                let dir = egui::vec2(angle.cos(), angle.sin());
                ui.painter()
                    .line_segment([c + dir * 6.5, c + dir * 9.5], Stroke::new(1.6, sun));
            }
        } else {
            let moon = Color32::from_rgb(51, 65, 85);
            ui.painter().circle_filled(c, 7.0, moon);
            ui.painter()
                .circle_filled(c + egui::vec2(3.2, -2.4), 5.8, v.bg_fill);
        }
    }
    resp.on_hover_text(label).clicked()
}

pub(crate) fn top_bar(ui: &mut egui::Ui, app: &mut OrganCraftApp, pending: &mut Vec<Action>) {
    let skin = *app.skin();
    egui::Panel::top("top").show(ui, |ui| {
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("OrganCraft")
                    .color(skin.accent)
                    .size(24.0)
                    .strong(),
            );
            ui.add_space(12.0);
            if let Some(r) = &app.report {
                ui.label(RichText::new(&r.church_name).color(skin.text).size(16.0));
            }
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if theme_button(ui, &skin) {
                    pending.push(Action::ToggleTheme);
                }
                let zoom = format!("{:.0}%", ui.ctx().zoom_factor() * 100.0);
                if ui
                    .button(zoom)
                    .on_hover_text("Zoom (Ctrl + mouse wheel). Click for 100%.")
                    .clicked()
                {
                    pending.push(Action::ZoomReset);
                }
                ui.add_space(8.0);
                let mut m = app.settings.master;
                let slider = ui.add(crate::console::percent_slider_in(&mut m, 0.02..=1.0));
                let caption = ui.label(RichText::new("Volume").color(skin.muted));
                let slider = slider.labelled_by(caption.id);
                if slider.changed() {
                    app.set_master(m);
                }
                if slider.drag_stopped() {
                    app.save_settings();
                }
            });
        });
        ui.add_space(4.0);
    });
}

pub(crate) fn tab_bar(ui: &mut egui::Ui, app: &mut OrganCraftApp) {
    let skin = *app.skin();
    egui::Panel::left("tabs")
        .resizable(false)
        .exact_size(150.0)
        .show(ui, |ui| {
            ui.add_space(8.0);
            for (page, label, key) in Page::ALL {
                // The fill marks the selected page; the text keeps full contrast.
                let text = RichText::new(label).size(16.0).color(skin.text);
                if ui
                    .add_sized(
                        [ui.available_width(), 34.0],
                        egui::Button::new(text).selected(app.page == page),
                    )
                    .on_hover_text(key)
                    .clicked()
                {
                    app.page = page;
                }
                ui.add_space(2.0);
            }
        });
}

/// A thin progress bar while an organ loads, anywhere it is called.
pub(crate) fn loading_line(ui: &mut egui::Ui, app: &OrganCraftApp, skin: &Skin) {
    let Some(l) = &app.loading else { return };
    let name = l
        .path
        .to_string_lossy()
        .rsplit(['\\', '/', ':'])
        .next()
        .unwrap_or_default()
        .to_owned();
    ui.add(
        egui::ProgressBar::new(l.progress.fraction())
            .fill(skin.accent)
            .desired_height(18.0)
            .text(
                RichText::new(format!(
                    "Loading {name}: {:.0}%  ({:.1} s)",
                    l.progress.fraction() * 100.0,
                    l.started.elapsed().as_secs_f32()
                ))
                .color(skin.knob_text),
            ),
    );
}

pub(crate) fn status_bar(ui: &mut egui::Ui, app: &OrganCraftApp, skin: &Skin) {
    ui.horizontal_wrapped(|ui| {
        if let Some(err) = &app.engine_error {
            ui.colored_label(ERROR, format!("Audio engine failed to start: {err}"));
        }
        if let Some(err) = &app.control_error {
            ui.colored_label(ERROR, err);
        }
        if let Some(l) = &app.loading {
            ui.label(
                RichText::new(format!("Loading {:.0}%", l.progress.fraction() * 100.0))
                    .color(skin.accent)
                    .size(13.0),
            );
            ui.separator();
        }
        if let Some((port, _)) = &app.control {
            ui.label(
                RichText::new(format!("Control port {port} open"))
                    .color(skin.accent)
                    .size(13.0),
            )
            .on_hover_text("Programs on this computer can play and change this console.");
            ui.separator();
        }
        if let Some((text, at)) = &app.midi_notice {
            if at.elapsed() < crate::midi_monitor::NOTICE_FOR {
                ui.label(RichText::new(text).color(skin.accent).size(13.0));
                ui.separator();
            }
        }
        let Some(st) = &app.status else {
            ui.label(
                RichText::new("No audio engine")
                    .color(skin.muted)
                    .size(13.0),
            );
            return;
        };
        let (sound, color) = match st.sound_problem {
            Some(why) => (format!("No sound: {why}"), ERROR),
            None => (
                format!("{} at {} Hz", st.audio_device, st.sample_rate),
                skin.muted,
            ),
        };
        ui.label(RichText::new(sound).color(color).size(13.0));
        ui.separator();
        ui.label(RichText::new(format!("{} voices", st.voices)).size(13.0));
        let (bar, _) = ui.allocate_exact_size(Vec2::new(150.0, 10.0), Sense::hover());
        ui.painter().rect_filled(bar, 3.0, skin.bed);
        let mut lit = bar;
        lit.set_width(bar.width() * app.peak_hold.clamp(0.0, 1.0));
        ui.painter().rect_filled(
            lit,
            3.0,
            if app.peak_hold > 0.9 {
                ERROR
            } else {
                skin.accent
            },
        );
        if st.dropped_messages > 0 {
            ui.colored_label(ERROR, format!("{} dropped messages", st.dropped_messages));
        }
        ui.separator();
        let open = st.midi_ports.iter().filter(|p| p.open).count();
        let active = app.midi_flash.iter().any(|f| *f > 0.5);
        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
        ui.painter().circle_filled(
            dot.center(),
            4.5,
            if active {
                skin.accent
            } else {
                skin.bed.lerp_to_gamma(skin.accent, 0.25)
            },
        );
        ui.label(
            RichText::new(format!(
                "MIDI: {open} of {} inputs open",
                st.midi_ports.len()
            ))
            .size(13.0),
        )
        .on_hover_text("Details on the MIDI page (F4).");
    });
}

/// Everything the palette can do: every action, then every organ in the library.
fn palette_entries(app: &OrganCraftApp) -> Vec<(String, PaletteItem)> {
    let mut out: Vec<(String, PaletteItem)> = actions::ACTIONS
        .iter()
        .filter(|a| !a.needs_organ || app.organ_loaded())
        .map(|a| {
            (
                format!("{}: {}", a.menu, a.label),
                PaletteItem::Action(a.action),
            )
        })
        .collect();
    out.extend(app.library.iter().map(|e| {
        (
            format!("Load organ: {}", e.name),
            PaletteItem::Load(e.path.clone()),
        )
    }));
    out
}

#[derive(Clone)]
enum PaletteItem {
    Action(Action),
    Load(std::path::PathBuf),
}

fn matches(query: &str, text: &str) -> bool {
    let t = text.to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| t.contains(word))
}

fn palette(
    ui: &mut egui::Ui,
    app: &mut OrganCraftApp,
    skin: &Skin,
    pending: &mut Vec<Action>,
    acts: &mut Vec<Act>,
) {
    ui.set_width(560.0);
    ui.label(RichText::new("Command Palette").size(20.0).color(skin.text));
    let edit = ui.add(
        egui::TextEdit::singleline(&mut app.palette_query)
            .hint_text("Type to search actions and organs")
            .desired_width(f32::INFINITY),
    );
    edit.request_focus();
    if edit.changed() {
        app.palette_selected = 0;
    }
    let found: Vec<(String, PaletteItem)> = palette_entries(app)
        .into_iter()
        .filter(|(label, _)| matches(&app.palette_query, label))
        .collect();
    let (down, up, enter) = ui.input_mut(|i| {
        (
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowDown),
            i.consume_key(egui::Modifiers::NONE, egui::Key::ArrowUp),
            i.consume_key(egui::Modifiers::NONE, egui::Key::Enter),
        )
    });
    if down {
        app.palette_selected = (app.palette_selected + 1).min(found.len().saturating_sub(1));
    }
    if up {
        app.palette_selected = app.palette_selected.saturating_sub(1);
    }
    let mut chosen = None;
    egui::ScrollArea::vertical()
        .id_salt("palette")
        .max_height(380.0)
        .show(ui, |ui| {
            for (i, (label, item)) in found.iter().enumerate() {
                let sel = i == app.palette_selected;
                let r = ui.add_sized(
                    [ui.available_width(), 26.0],
                    egui::Button::new(RichText::new(label).size(15.0)).selected(sel),
                );
                if sel && (down || up) {
                    r.scroll_to_me(None);
                }
                if r.clicked() {
                    chosen = Some(item.clone());
                }
            }
            if found.is_empty() {
                ui.label(RichText::new("Nothing matches.").color(skin.muted));
            }
        });
    if enter {
        chosen = found.get(app.palette_selected).map(|f| f.1.clone());
    }
    if let Some(item) = chosen {
        app.dialog = None;
        match item {
            PaletteItem::Action(a) => pending.push(a),
            PaletteItem::Load(p) => acts.push(Act::Load(p)),
        }
    }
}

fn shortcuts(ui: &mut egui::Ui, skin: &Skin) {
    ui.set_width(620.0);
    ui.label(
        RichText::new("Keyboard Shortcuts")
            .size(20.0)
            .color(skin.text),
    );
    egui::ScrollArea::vertical()
        .id_salt("shortcuts")
        .max_height(460.0)
        .show(ui, |ui| {
            egui::Grid::new("shortcut-grid")
                .striped(true)
                .spacing([24.0, 6.0])
                .show(ui, |ui| {
                    for a in actions::ACTIONS.iter().filter(|a| a.shortcut.is_some()) {
                        ui.label(RichText::new(a.menu).color(skin.muted));
                        ui.label(a.label);
                        let keys = a
                            .shortcut
                            .map(|s| ui.ctx().format_shortcut(&s))
                            .unwrap_or_default();
                        let also: Vec<String> = actions::ALIASES
                            .iter()
                            .filter(|(_, act)| *act == a.action)
                            .map(|(s, _)| ui.ctx().format_shortcut(s))
                            .collect();
                        let keys = if also.is_empty() {
                            keys
                        } else {
                            format!("{keys}  or  {}", also.join(", "))
                        };
                        ui.label(RichText::new(keys).monospace().color(skin.accent));
                        ui.end_row();
                    }
                    ui.label(RichText::new("View").color(skin.muted));
                    ui.label("Zoom");
                    ui.label(
                        RichText::new("Ctrl + mouse wheel")
                            .monospace()
                            .color(skin.accent),
                    );
                    ui.end_row();
                    ui.label(RichText::new("Console").color(skin.muted));
                    ui.label("Play a key");
                    ui.label(
                        RichText::new("Click and hold it")
                            .monospace()
                            .color(skin.accent),
                    );
                    ui.end_row();
                });
        });
}

pub(crate) fn dialogs(
    ctx: &egui::Context,
    app: &mut OrganCraftApp,
    skin: &Skin,
    pending: &mut Vec<Action>,
    acts: &mut Vec<Act>,
) {
    let Some(dialog) = app.dialog else { return };
    let response = egui::Modal::new(egui::Id::unique("organcraft-dialog")).show(ctx, |ui| {
        match dialog {
            Dialog::Palette => palette(ui, app, skin, pending, acts),
            Dialog::Shortcuts => shortcuts(ui, skin),
            Dialog::Licenses => {
                ui.set_width(720.0);
                ui.set_max_height(560.0);
                ui.label(
                    RichText::new("Licenses & Notices")
                        .size(20.0)
                        .color(skin.text),
                );
                help::licenses(ui, skin);
            }
            Dialog::About => {
                ui.set_width(460.0);
                help::about(ui, skin);
            }
            Dialog::RestoreCombinations => {
                ui.set_width(460.0);
                ui.label(
                    RichText::new("Restore the organ's own combinations?")
                        .size(20.0)
                        .color(skin.text),
                );
                ui.label(
                    "All saved generals and divisionals of this organ are replaced by those in \
                     its definition. The stepper stays. The saved file is backed up first.",
                );
                ui.add_space(8.0);
                if ui.button("Restore").clicked() {
                    app.dialog = None;
                    app.exec("combo.load_odf", &serde_json::json!({}));
                }
            }
        }
        if dialog != Dialog::Palette {
            ui.add_space(8.0);
            let close = if dialog == Dialog::RestoreCombinations {
                "Cancel"
            } else {
                "Close"
            };
            if ui.button(close).clicked() {
                app.dialog = None;
            }
        }
    });
    if response.should_close() {
        app.dialog = None;
    }
}

/// Contrast of the weakest text a skin draws, for the Appearance settings.
pub(crate) fn weakest_contrast(s: &Skin) -> (f32, &'static str) {
    skins::text_pairs(s)
        .iter()
        .map(|(what, fg, bg)| (skins::contrast(*fg, *bg), *what))
        .fold((21.0, ""), |a, b| if b.0 < a.0 { b } else { a })
}
