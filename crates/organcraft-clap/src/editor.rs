//! What the editor window draws: the organ's stop jambs (drawknobs per division), couplers,
//! tremulants, registrations, swell and master, or the drawbars when no sample set is loaded.
//!
//! Pure egui: it reads a [`View`] and returns [`Action`]s, so it is the same in the plug-in
//! window (`gui.rs`, Windows) and in headless tests. Colours are the app's Baroque Console skin:
//! light text on dark wood, ivory knobs with dark engraving, all at high contrast.

#![forbid(unsafe_code)]

use crate::params::{
    param_def, param_index, GuiMsg, N_PARAMS, PARAM_DRAWBAR_BASE, PARAM_MASTER_VOLUME,
    PARAM_REGISTRATION, PARAM_ROTARY_FAST, PARAM_SWELL, PARAM_TREMULANT, PARAM_TREMULANT_DEPTH,
    PARAM_TREMULANT_RATE, PARAM_VIBRATO, REGISTRATIONS, VIBRATOS,
};
use egui::{
    Color32, CornerRadius, FontId, Margin, Pos2, Rect, RichText, Sense, Stroke, StrokeKind, Ui,
    Vec2,
};

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub const BG: Color32 = rgb(52, 33, 21);
const BAND: Color32 = rgb(33, 21, 14);
const WOOD: Color32 = rgb(66, 43, 27);
const TEXT: Color32 = rgb(243, 232, 205);
const MUTED: Color32 = rgb(196, 174, 138);
const ACCENT: Color32 = rgb(218, 178, 62);
const ERROR: Color32 = rgb(255, 128, 112);
const KNOB_ON: Color32 = rgb(252, 246, 228);
const KNOB_OFF: Color32 = rgb(170, 152, 122);
const KNOB_RING: Color32 = rgb(24, 15, 10);
const KNOB_TEXT: Color32 = rgb(48, 28, 14);
const BED: Color32 = rgb(20, 13, 9);
const CANCEL: Color32 = rgb(128, 38, 28);

/// Logical size the window opens at (before zoom).
pub const BASE_SIZE: (f64, f64) = (1040.0, 680.0);

/// Everything the editor shows, copied from the console and the parameter cache each frame.
#[derive(Debug, Clone, Default)]
pub struct View {
    pub organ_name: Option<String>,
    /// (name, is_pedal, first MIDI note, key count) per manual.
    pub manuals: Vec<(String, bool, u8, u8)>,
    /// (label, manual, drawn) per stop.
    pub stops: Vec<(String, usize, bool)>,
    pub couplers: Vec<(String, bool)>,
    pub tremulants: Vec<(String, bool)>,
    /// (switch index, name, on) for the set's switches that are not a stop's drawknob.
    pub switches: Vec<(usize, String, bool)>,
    pub voices: usize,
    pub params: Vec<f32>,
    pub error: Option<String>,
    /// The set being decoded, if any.
    pub loading: Option<String>,
}

impl View {
    fn param(&self, id: u32) -> f32 {
        param_index(id)
            .and_then(|i| self.params.get(i).copied())
            .or_else(|| param_def(id).map(|d| d.default))
            .unwrap_or(0.0)
    }

    /// A view with every parameter at its default and no organ (the tonewheel voice).
    #[cfg(test)]
    pub fn defaults() -> Self {
        Self {
            params: crate::params::PARAMS.iter().map(|p| p.default).collect(),
            ..Self::default()
        }
    }
}

/// What the user did this frame.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    Stop(usize, bool),
    Coupler(usize, bool),
    Tremulant(usize, bool),
    /// A console switch by its index in the organ definition.
    Switch(usize, bool),
    GeneralCancel,
    /// A parameter edit, to go to the audio thread and on to the host as automation.
    Param(GuiMsg),
    OpenOrgan,
}

/// Editor state that lives across frames.
#[derive(Debug, Default)]
pub struct EditorUi {
    styled: bool,
}

/// egui's own fonts, with Georgia in front when the system has it (as in the app): engraved
/// stop names read better in a serif.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn fonts(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let windir = std::env::var_os("WINDIR").map(std::path::PathBuf::from);
    if let Some(bytes) =
        windir.and_then(|w| std::fs::read(w.join("Fonts").join("georgia.ttf")).ok())
    {
        fonts.font_data.insert(
            "georgia".to_owned(),
            egui::FontData::from_owned(bytes).into(),
        );
        if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
            family.insert(0, "georgia".to_owned());
        }
    }
    ctx.set_fonts(fonts);
}

/// Dark-wood visuals with high-contrast text, as the app's Baroque Console skin.
pub fn style(ctx: &egui::Context) {
    let mut v = egui::Visuals::dark();
    let hairline = MUTED.gamma_multiply(0.45);
    v.panel_fill = BAND;
    v.window_fill = BAND;
    v.extreme_bg_color = BED;
    v.faint_bg_color = BG;
    v.override_text_color = Some(TEXT);
    v.hyperlink_color = ACCENT;
    v.selection.bg_fill = ACCENT.gamma_multiply(0.4);
    v.selection.stroke = Stroke::new(1.0, TEXT);
    v.window_stroke = Stroke::new(1.0, hairline);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, hairline);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, hairline);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, TEXT);
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, ACCENT);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, TEXT);
    v.widgets.active.bg_stroke = Stroke::new(1.5, ACCENT);
    v.widgets.active.fg_stroke = Stroke::new(1.5, TEXT);
    ctx.set_visuals(v);
}

/// Draw the whole editor and return what the user did.
pub fn show(ui: &mut Ui, view: &View, st: &mut EditorUi) -> Vec<Action> {
    if !st.styled {
        style(ui.ctx());
        st.styled = true;
    }
    let mut out = Vec::new();
    // Ctrl+mouse wheel (and pinch) zooms the whole editor.
    let zoom = ui.input(|i| i.zoom_delta());
    if (zoom - 1.0).abs() > 1e-3 {
        let ctx = ui.ctx().clone();
        ctx.set_zoom_factor((ctx.zoom_factor() * zoom).clamp(0.6, 2.5));
    }
    let band = egui::Frame::NONE
        .fill(BAND)
        .inner_margin(Margin::symmetric(16, 10));
    egui::Panel::top("oc-header")
        .frame(band)
        .show(ui, |ui| header(ui, view, &mut out));
    egui::Panel::bottom("oc-footer")
        .frame(band)
        .show(ui, |ui| footer(ui, view, &mut out));
    egui::CentralPanel::default()
        .frame(egui::Frame::NONE.fill(BG).inner_margin(Margin::same(12)))
        .show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    if view.organ_name.is_some() {
                        divisions(ui, view, &mut out);
                    } else {
                        drawbars(ui, view, &mut out);
                    }
                });
        });
    out
}

fn header(ui: &mut Ui, view: &View, out: &mut Vec<Action>) {
    ui.horizontal(|ui| {
        ui.label(
            RichText::new("OrganCraft")
                .size(24.0)
                .strong()
                .color(ACCENT),
        );
        ui.add_space(10.0);
        match &view.organ_name {
            Some(name) => ui.label(RichText::new(name).size(17.0).color(TEXT)),
            // A project's set decoding: the plug-in is silent until it is ready, not the tonewheel.
            None if view.loading.is_some() => ui.label(
                RichText::new("Loading the organ (silent until it is ready)")
                    .size(17.0)
                    .color(TEXT),
            ),
            None => ui.label(
                RichText::new("Tonewheel voice (no sample set loaded)")
                    .size(17.0)
                    .color(TEXT),
            ),
        };
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .button(RichText::new("Open organ...").size(15.0))
                .on_hover_text("Load a GrandOrgue .organ file or .orgue package")
                .clicked()
            {
                out.push(Action::OpenOrgan);
            }
            ui.add_space(12.0);
            ui.label(RichText::new(format!("{} voices", view.voices)).color(MUTED));
            ui.add_space(12.0);
            ui.label(RichText::new("Ctrl+wheel: zoom").color(MUTED));
        });
    });
    if let Some(l) = &view.loading {
        ui.label(RichText::new(format!("Loading {l} ...")).color(MUTED));
    }
    if let Some(e) = &view.error {
        ui.label(RichText::new(e).color(ERROR));
    }
}

/// Manuals top to bottom as on a console (highest manual first, pedal last).
fn manual_order(view: &View) -> Vec<usize> {
    let mut order: Vec<usize> = (0..view.manuals.len())
        .filter(|&m| !view.manuals[m].1)
        .rev()
        .collect();
    order.extend((0..view.manuals.len()).filter(|&m| view.manuals[m].1));
    order
}

/// The MIDI channel (1-based) that plays manual `m`: the nth keyboard is channel n, the pedal 4.
fn channel_of(view: &View, m: usize) -> Option<usize> {
    if view.manuals.get(m)?.1 {
        return Some(4);
    }
    let nth = (0..m).filter(|&i| !view.manuals[i].1).count();
    (nth < 3).then_some(nth + 1)
}

fn division_frame() -> egui::Frame {
    egui::Frame::NONE
        .fill(WOOD)
        .stroke(Stroke::new(1.0, ACCENT.gamma_multiply(0.35)))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(Margin::same(12))
}

fn divisions(ui: &mut Ui, view: &View, out: &mut Vec<Action>) {
    for m in manual_order(view) {
        let stops: Vec<(usize, &(String, usize, bool))> = view
            .stops
            .iter()
            .enumerate()
            .filter(|(_, s)| s.1 == m)
            .collect();
        if stops.is_empty() {
            continue;
        }
        division_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal(|ui| {
                ui.label(
                    RichText::new(&view.manuals[m].0)
                        .size(17.0)
                        .strong()
                        .color(ACCENT),
                );
                if let Some(ch) = channel_of(view, m) {
                    ui.label(RichText::new(format!("MIDI channel {ch}")).color(MUTED));
                }
            });
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = Vec2::new(6.0, 6.0);
                for (i, (label, _, on)) in stops {
                    if drawknob(ui, label, *on) {
                        out.push(Action::Stop(i, !on));
                    }
                }
            });
        });
        ui.add_space(10.0);
    }
    if !view.couplers.is_empty() || !view.tremulants.is_empty() || !view.switches.is_empty() {
        division_frame().show(ui, |ui| {
            ui.set_width(ui.available_width());
            if !view.couplers.is_empty() {
                ui.label(RichText::new("Couplers").size(17.0).strong().color(ACCENT));
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, on)) in view.couplers.iter().enumerate() {
                        if tablet(ui, name, *on, None).clicked() {
                            out.push(Action::Coupler(i, !on));
                        }
                    }
                });
            }
            if !view.tremulants.is_empty() {
                ui.add_space(6.0);
                ui.label(
                    RichText::new("Tremulants")
                        .size(17.0)
                        .strong()
                        .color(ACCENT),
                );
                ui.horizontal_wrapped(|ui| {
                    for (i, (name, on)) in view.tremulants.iter().enumerate() {
                        if tablet(ui, name, *on, None).clicked() {
                            out.push(Action::Tremulant(i, !on));
                        }
                    }
                });
            }
            if !view.switches.is_empty() {
                ui.add_space(6.0);
                ui.label(RichText::new("Switches").size(17.0).strong().color(ACCENT));
                ui.horizontal_wrapped(|ui| {
                    for (i, name, on) in &view.switches {
                        if tablet(ui, name, *on, None).clicked() {
                            out.push(Action::Switch(*i, !on));
                        }
                    }
                });
            }
        });
    }
}

/// "Salicional 8' (bass)" becomes the lines engraved on a drawknob (as in the app).
fn knob_lines(label: &str) -> Vec<String> {
    let (head, tail) = match label.rfind(" (") {
        Some(i) => (
            &label[..i],
            Some(
                label[i + 1..]
                    .trim_matches(|c| c == '(' || c == ')')
                    .to_owned(),
            ),
        ),
        None => (label, None),
    };
    let mut lines = match head.rfind(' ') {
        Some(i) if head[i + 1..].starts_with(|c: char| c.is_ascii_digit()) => {
            vec![head[..i].to_owned(), head[i + 1..].to_owned()]
        }
        _ => vec![head.to_owned()],
    };
    if lines[0].chars().count() > 9 {
        if let Some(i) = lines[0].find(' ') {
            let rest = lines[0][i + 1..].to_owned();
            lines[0].truncate(i);
            lines.insert(1, rest);
        }
    }
    lines.extend(tail);
    lines
}

/// A drawknob: ivory and drawn out when on, sunk and grey when off. Returns `true` on click.
fn drawknob(ui: &mut Ui, label: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(94.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    let p = ui.painter();
    let c = rect.center();
    let r = if on { 41.0 } else { 36.0 };
    p.circle_filled(
        c + Vec2::new(2.0, if on { 5.0 } else { 2.0 }),
        r + 3.0,
        Color32::from_black_alpha(if on { 130 } else { 70 }),
    );
    p.circle_filled(c, r + 3.5, KNOB_RING);
    if on {
        p.circle_stroke(c, r + 3.5, Stroke::new(2.2, ACCENT));
    }
    p.circle_filled(c, r, if on { KNOB_ON } else { KNOB_OFF });
    p.circle_stroke(c, r - 4.0, Stroke::new(0.8, KNOB_TEXT.gamma_multiply(0.35)));
    if resp.hovered() {
        p.circle_stroke(c, r + 5.5, Stroke::new(1.2, ACCENT));
    }
    let lines = knob_lines(label);
    let n = lines.len() as f32;
    for (i, line) in lines.iter().enumerate() {
        let (big, small, gap) = if n > 3.0 {
            (11.5, 10.5, 12.5)
        } else {
            (13.0, 11.5, 14.5)
        };
        let size = if i == 0 { big } else { small };
        let y = (i as f32 - (n - 1.0) / 2.0) * gap;
        // A long single word is set smaller rather than cut off by the rim.
        let max_width = 2.0 * r - 12.0;
        let mut galley = p.layout_no_wrap(line.clone(), FontId::proportional(size), KNOB_TEXT);
        if galley.size().x > max_width {
            let fitted = (size * max_width / galley.size().x).max(7.5);
            galley = p.layout_no_wrap(line.clone(), FontId::proportional(fitted), KNOB_TEXT);
        }
        p.galley(
            c + Vec2::new(0.0, y) - galley.size() / 2.0,
            galley,
            KNOB_TEXT,
        );
    }
    resp.on_hover_text(label).clicked()
}

/// A rocker tablet (couplers, tremulants, registrations): ivory when on.
fn tablet(ui: &mut Ui, label: &str, on: bool, off_fill: Option<Color32>) -> egui::Response {
    let font = FontId::proportional(14.0);
    let text_color = if on { KNOB_TEXT } else { TEXT };
    let galley = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font, text_color);
    let size = Vec2::new((galley.size().x + 28.0).max(84.0), 34.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    let p = ui.painter();
    p.rect_filled(
        rect.translate(Vec2::new(1.5, 2.5)),
        6.0,
        Color32::from_black_alpha(90),
    );
    let fill = if on {
        KNOB_ON
    } else {
        off_fill.unwrap_or(BAND)
    };
    p.rect_filled(rect, 6.0, fill);
    let stroke = if on || resp.hovered() {
        Stroke::new(1.8, ACCENT)
    } else {
        Stroke::new(1.0, MUTED.gamma_multiply(0.6))
    };
    p.rect_stroke(rect, 6.0, stroke, StrokeKind::Inside);
    p.galley(rect.center() - galley.size() / 2.0, galley, text_color);
    resp
}

/// Send a full gesture (begin, value, end) for a click-type edit.
fn click_param(out: &mut Vec<Action>, id: u32, value: f32) {
    out.push(Action::Param(GuiMsg::Begin(id)));
    out.push(Action::Param(GuiMsg::Set(id, value)));
    out.push(Action::Param(GuiMsg::End(id)));
}

fn param_slider(ui: &mut Ui, view: &View, out: &mut Vec<Action>, id: u32, label: &str) {
    let Some(def) = param_def(id) else {
        return;
    };
    let mut v = view.param(id);
    ui.vertical(|ui| {
        let name = ui.label(RichText::new(label).color(MUTED));
        let r = ui
            .horizontal(|ui| {
                let r = ui
                    .add(egui::Slider::new(&mut v, def.min..=def.max).show_value(false))
                    .labelled_by(name.id);
                ui.label(RichText::new(format!("{v:.2}")).color(TEXT).monospace());
                r
            })
            .inner;
        if r.drag_started() {
            out.push(Action::Param(GuiMsg::Begin(id)));
        }
        if r.changed() {
            out.push(Action::Param(GuiMsg::Set(id, v)));
        }
        if r.drag_stopped() {
            out.push(Action::Param(GuiMsg::End(id)));
        }
    });
}

fn footer(ui: &mut Ui, view: &View, out: &mut Vec<Action>) {
    let organ = view.organ_name.is_some();
    if organ {
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Registration").size(15.0).color(MUTED));
            let current = view.param(PARAM_REGISTRATION).round() as usize;
            for (step, name) in REGISTRATIONS.iter().enumerate().skip(1) {
                if tablet(ui, name, current == step, None).clicked() {
                    click_param(out, PARAM_REGISTRATION, step as f32);
                }
            }
            ui.add_space(8.0);
            if tablet(ui, "General Cancel", false, Some(CANCEL))
                .on_hover_text("All stops, couplers and tremulants in")
                .clicked()
            {
                out.push(Action::GeneralCancel);
            }
        });
        ui.add_space(6.0);
    }
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().slider_width = 150.0;
        param_slider(ui, view, out, PARAM_MASTER_VOLUME, "Master");
        ui.add_space(10.0);
        param_slider(ui, view, out, PARAM_SWELL, "Swell");
        ui.add_space(10.0);
        let trem = view.param(PARAM_TREMULANT) >= 0.5;
        ui.vertical(|ui| {
            ui.label(RichText::new("Tremulant").color(MUTED));
            if tablet(ui, if trem { "On" } else { "Off" }, trem, None)
                .on_hover_text("All of the organ's tremulants, and the tonewheel tremolo")
                .clicked()
            {
                click_param(out, PARAM_TREMULANT, if trem { 0.0 } else { 1.0 });
            }
        });
        param_slider(ui, view, out, PARAM_TREMULANT_RATE, "Rate Hz (tonewheel)");
        param_slider(ui, view, out, PARAM_TREMULANT_DEPTH, "Depth (tonewheel)");
        if !organ {
            let fast = view.param(PARAM_ROTARY_FAST) >= 0.5;
            ui.vertical(|ui| {
                ui.label(RichText::new("Rotary").color(MUTED));
                if tablet(ui, if fast { "Fast" } else { "Slow" }, fast, None).clicked() {
                    click_param(out, PARAM_ROTARY_FAST, if fast { 0.0 } else { 1.0 });
                }
            });
        }
    });
}

/// Drawbar colours as on a tonewheel organ: brown sub-octaves, white octaves, black mutations.
fn drawbar_colors(i: usize) -> (Color32, Color32) {
    match i {
        0 | 1 => (rgb(124, 72, 40), TEXT),
        4 | 6 | 7 => (rgb(30, 22, 18), TEXT),
        _ => (rgb(238, 232, 214), KNOB_TEXT),
    }
}

fn drawbars(ui: &mut Ui, view: &View, out: &mut Vec<Action>) {
    division_frame().show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.label(RichText::new("Drawbars").size(17.0).strong().color(ACCENT));
        let note = if view.loading.is_some() {
            "An organ sample set is loading; the tonewheel voice is off meanwhile and the organ \
             plays as soon as it is ready."
        } else {
            "No organ sample set is loaded, so every MIDI channel plays the tonewheel voice. \
             Open a GrandOrgue organ above to play pipes."
        };
        ui.label(RichText::new(note).color(MUTED));
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            for i in 0..9 {
                drawbar(ui, view, out, i);
            }
        });
        ui.add_space(10.0);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("Vibrato / Chorus").color(MUTED));
            let cur = view.param(PARAM_VIBRATO).round().clamp(0.0, 6.0) as usize;
            for (step, name) in VIBRATOS.iter().enumerate() {
                if tablet(ui, name, cur == step, None).clicked() {
                    click_param(out, PARAM_VIBRATO, step as f32);
                }
            }
        });
    });
}

fn drawbar(ui: &mut Ui, view: &View, out: &mut Vec<Action>, i: usize) {
    let id = PARAM_DRAWBAR_BASE + i as u32;
    let pos = view.param(id).round().clamp(0.0, 8.0) as u8;
    let footage = param_def(id)
        .map(|d| d.name.trim_start_matches("Drawbar ").to_owned())
        .unwrap_or_default();
    let step = 22.0;
    let (w, slot_h) = (44.0, 9.0 * step + 4.0);
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, slot_h + 26.0), Sense::click_and_drag());
    resp.widget_info(|| {
        egui::WidgetInfo::slider(true, f64::from(pos), format!("Drawbar {footage}"))
    });
    let p = ui.painter();
    let slot = Rect::from_min_size(rect.min, Vec2::new(w, slot_h));
    p.rect_filled(slot, 5.0, BED);
    for k in 1..=8 {
        let y = slot.top() + 2.0 + k as f32 * step;
        p.line_segment(
            [
                Pos2::new(slot.left() + 2.0, y),
                Pos2::new(slot.left() + 7.0, y),
            ],
            Stroke::new(1.0, MUTED.gamma_multiply(0.5)),
        );
    }
    let (fill, text) = drawbar_colors(i);
    let bar = Rect::from_min_size(
        slot.min + Vec2::new(9.0, 2.0),
        Vec2::new(w - 18.0, step * (f32::from(pos) + 0.7)),
    );
    p.rect_filled(bar, 3.0, fill);
    let tip = Rect::from_min_max(Pos2::new(bar.left() - 3.0, bar.bottom() - 18.0), {
        Pos2::new(bar.right() + 3.0, bar.bottom())
    });
    p.rect_filled(tip, 4.0, fill);
    p.rect_stroke(
        tip,
        4.0,
        Stroke::new(if resp.hovered() { 1.8 } else { 1.0 }, ACCENT),
        StrokeKind::Inside,
    );
    p.text(
        tip.center(),
        egui::Align2::CENTER_CENTER,
        pos.to_string(),
        FontId::proportional(13.0),
        text,
    );
    p.text(
        Pos2::new(rect.center().x, slot.bottom() + 13.0),
        egui::Align2::CENTER_CENTER,
        &footage,
        FontId::proportional(13.0),
        TEXT,
    );
    if resp.drag_started() {
        out.push(Action::Param(GuiMsg::Begin(id)));
    }
    if resp.dragged() || resp.clicked() {
        if let Some(pt) = resp.interact_pointer_pos() {
            let new = ((pt.y - slot.top()) / step).floor().clamp(0.0, 8.0) as u8;
            if new != pos {
                if resp.clicked() {
                    click_param(out, id, f32::from(new));
                } else {
                    out.push(Action::Param(GuiMsg::Set(id, f32::from(new))));
                }
            }
        }
    }
    if resp.drag_stopped() {
        out.push(Action::Param(GuiMsg::End(id)));
    }
}

/// Parameter values from the shared cache (bit patterns of `f32`).
pub fn params_from_bits(bits: &[std::sync::atomic::AtomicU32; N_PARAMS]) -> Vec<f32> {
    bits.iter()
        .map(|b| f32::from_bits(b.load(std::sync::atomic::Ordering::Relaxed)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn knob_lines_split_footage_and_part() {
        assert_eq!(
            knob_lines("Salicional 8' (bass)"),
            vec!["Salicional", "8'", "bass"]
        );
        assert_eq!(knob_lines("Voix Celeste 8'"), vec!["Voix", "Celeste", "8'"]);
    }

    #[test]
    fn manuals_are_listed_top_down_with_pedal_last() {
        let view = View {
            manuals: vec![
                ("Pedal".into(), true, 36, 30),
                ("Great".into(), false, 36, 56),
                ("Swell".into(), false, 36, 56),
            ],
            ..View::defaults()
        };
        assert_eq!(manual_order(&view), vec![2, 1, 0]);
        assert_eq!(channel_of(&view, 1), Some(1));
        assert_eq!(channel_of(&view, 2), Some(2));
        assert_eq!(channel_of(&view, 0), Some(4));
    }

    /// Clicks on the painted knobs, tablets and buttons come back as the right actions.
    #[test]
    fn clicks_become_actions() {
        use egui_kittest::kittest::Queryable;
        use std::cell::RefCell;
        use std::rc::Rc;
        let view = View {
            organ_name: Some("Test Chapel".into()),
            manuals: vec![
                ("Pedal".into(), true, 36, 30),
                ("Great".into(), false, 36, 56),
            ],
            stops: vec![
                ("Subbas 16'".into(), 0, false),
                ("Principal 8'".into(), 1, true),
            ],
            couplers: vec![("Great to Pedal".into(), false)],
            tremulants: vec![("Tremulant".into(), false)],
            ..View::defaults()
        };
        let got = Rc::new(RefCell::new(Vec::new()));
        let sink = Rc::clone(&got);
        let mut st = EditorUi::default();
        let mut h = egui_kittest::Harness::builder()
            .with_size(egui::vec2(1040.0, 680.0))
            .build_ui(move |ui| {
                let actions = show(ui, &view, &mut st);
                sink.borrow_mut().extend(actions);
            });
        h.run();
        h.get_by_label("Subbas 16'").click();
        h.run();
        h.get_by_label("Principal 8'").click();
        h.run();
        h.get_by_label("Great to Pedal").click();
        h.run();
        h.get_by_label("Plenum").click();
        h.run();
        h.get_by_label("General Cancel").click();
        h.run();
        let got = got.borrow();
        assert!(got.contains(&Action::Stop(0, true)), "{got:?}");
        assert!(got.contains(&Action::Stop(1, false)), "{got:?}");
        assert!(got.contains(&Action::Coupler(0, true)), "{got:?}");
        assert!(got.contains(&Action::Param(GuiMsg::Set(PARAM_REGISTRATION, 1.0))));
        assert!(got.contains(&Action::GeneralCancel));
    }

    #[test]
    fn registration_names_follow_the_presets() {
        assert_eq!(
            REGISTRATIONS.len(),
            organcraft_core::arrange::Preset::ALL.len() + 1
        );
    }

    #[cfg(windows)]
    fn golden_wgpu_setup() -> egui_wgpu::WgpuSetup {
        use egui_wgpu::{wgpu, WgpuSetup, WgpuSetupCreateNew};
        use std::sync::Arc;
        let mut setup = WgpuSetupCreateNew::without_display_handle();
        setup
            .instance_descriptor
            .backends
            .remove(wgpu::Backends::BROWSER_WEBGPU);
        setup.native_adapter_selector = Some(Arc::new(|adapters, _surface| {
            let mut list: Vec<_> = adapters.iter().collect();
            list.sort_by_key(|a| {
                let info = a.get_info();
                let dev = match info.device_type {
                    wgpu::DeviceType::DiscreteGpu => 0,
                    wgpu::DeviceType::IntegratedGpu => 1,
                    wgpu::DeviceType::Cpu => 2,
                    _ => 3,
                };
                let backend = match info.backend {
                    wgpu::Backend::Vulkan => 0,
                    wgpu::Backend::Metal => 1,
                    wgpu::Backend::Dx12 => 2,
                    _ => 3,
                };
                (dev, backend)
            });
            list.first()
                .map(|a| (*a).clone())
                .ok_or_else(|| "No wgpu adapter found".to_owned())
        }));
        WgpuSetup::CreateNew(setup)
    }

    /// PNG golden snapshots of the plug-in editor (tonewheel view and synthetic organ view).
    /// Pixels are compared on Windows only (GPU/OS font rendering differs across platforms).
    #[test]
    fn editor_png_goldens() {
        #[cfg(windows)]
        let mut results = egui_kittest::SnapshotResults::new();
        let cases: [(&str, View); 2] = [
            ("editor_tonewheel_dark", View::defaults()),
            (
                "editor_organ_dark",
                View {
                    organ_name: Some("Test Chapel".into()),
                    manuals: vec![
                        ("Pedal".into(), true, 36, 30),
                        ("Great".into(), false, 36, 56),
                    ],
                    stops: vec![
                        ("Subbas 16'".into(), 0, false),
                        ("Principal 8'".into(), 1, true),
                    ],
                    couplers: vec![("Great to Pedal".into(), false)],
                    tremulants: vec![("Tremulant".into(), false)],
                    ..View::defaults()
                },
            ),
        ];
        for (name, view) in cases {
            let mut st = EditorUi::default();
            let builder = egui_kittest::Harness::builder()
                .with_size(egui::vec2(1040.0, 680.0))
                .with_pixels_per_point(1.0);
            #[cfg(windows)]
            let builder = builder.wgpu_setup(golden_wgpu_setup());
            let mut h = builder.build_ui(move |ui| {
                let _ = show(ui, &view, &mut st);
            });
            h.run();
            #[cfg(windows)]
            results.add(h.try_snapshot(name));
            #[cfg(not(windows))]
            let _ = name;
        }
        #[cfg(windows)]
        assert_eq!(
            results.into_result().map_err(|e| e.to_string()),
            Ok(()),
            "editor PNG golden mismatch"
        );
    }
}
