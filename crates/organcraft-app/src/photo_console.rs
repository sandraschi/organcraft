//! Photographic ODF console panel renderer.
//!
//! Renders `[ImageNNN]` background bitmaps and positioned or grid-placed stops, couplers,
//! tremulants, switches, and stepped enclosure pedals declared in a GrandOrgue `.organ` file.

use crate::console::{Act, Snapshot};
use crate::skins::Skin;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use organcraft_core::source::OrganSource;
use organcraft_odf::odf::{ConsolePanel, PanelControl, PanelControlKind};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// Cached GPU textures decoded from the currently loaded organ's console bitmaps.
#[derive(Default)]
pub(crate) struct PhotoConsoleState {
    organ_path: Option<PathBuf>,
    textures: HashMap<String, Option<egui::TextureHandle>>,
}

impl PhotoConsoleState {
    pub(crate) fn clear(&mut self) {
        self.organ_path = None;
        self.textures.clear();
    }

    fn ensure_loaded(&mut self, ctx: &egui::Context, organ_path: &Path, panel: &ConsolePanel) {
        if self.organ_path.as_deref() == Some(organ_path) {
            return;
        }
        self.clear();
        self.organ_path = Some(organ_path.to_owned());

        let mut paths = BTreeSet::new();
        for img in &panel.images {
            paths.insert(img.path.clone());
        }
        for ctrl in &panel.controls {
            if let Some(p) = &ctrl.image_on {
                paths.insert(p.clone());
            }
            if let Some(p) = &ctrl.image_off {
                paths.insert(p.clone());
            }
            for p in &ctrl.bitmaps {
                paths.insert(p.clone());
            }
        }
        if paths.is_empty() {
            return;
        }

        let Ok(mut src) = OrganSource::open(organ_path) else {
            return;
        };
        let limit = ctx.input(|i| i.max_texture_side) as u32;
        for rel in paths {
            let handle = src
                .read(&rel)
                .ok()
                .and_then(|bytes| image::load_from_memory(&bytes).ok())
                .map(|img| {
                    // A picture larger than the graphics card takes would end the program.
                    let img = if img.width().max(img.height()) > limit {
                        img.thumbnail(limit, limit)
                    } else {
                        img
                    };
                    let rgba = img.to_rgba8();
                    let size = [rgba.width() as usize, rgba.height() as usize];
                    let color = egui::ColorImage::from_rgba_unmultiplied(size, rgba.as_raw());
                    ctx.load_texture(format!("photo:{rel}"), color, egui::TextureOptions::LINEAR)
                });
            self.textures.insert(rel, handle);
        }
    }

    fn texture(&self, rel: &str) -> Option<&egui::TextureHandle> {
        self.textures.get(rel).and_then(Option::as_ref)
    }
}

/// Draw the photographic ODF console panel, emitting `Act`s for stop/coupler/tremulant/switch
/// clicks and enclosure drags.
#[allow(clippy::too_many_arguments)]
pub(crate) fn show(
    ui: &mut egui::Ui,
    ctx: &egui::Context,
    skin: &Skin,
    panel: &ConsolePanel,
    organ_path: &Path,
    state: &mut PhotoConsoleState,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
) {
    state.ensure_loaded(ctx, organ_path, panel);

    let pw = panel.width.max(320) as f32;
    let ph = panel.height.max(200) as f32;
    let avail_w = ui.available_width().max(320.0);
    let scale = (avail_w / pw).clamp(0.25, 1.5);
    let (canvas_rect, _) =
        ui.allocate_exact_size(Vec2::new(pw * scale, ph * scale), Sense::hover());

    let p = ui.painter();
    p.rect_filled(canvas_rect, 4.0, skin.band);
    p.rect_stroke(
        canvas_rect,
        4.0,
        Stroke::new(1.0, skin.knob_ring),
        egui::StrokeKind::Inside,
    );

    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    for img in &panel.images {
        if let Some(tex) = state.texture(&img.path) {
            let natural = tex.size_vec2();
            let w = img.width.map_or(natural.x, |v| v as f32) * scale;
            let h = img.height.map_or(natural.y, |v| v as f32) * scale;
            let pos = canvas_rect.min + Vec2::new(img.x as f32 * scale, img.y as f32 * scale);
            p.image(
                tex.id(),
                Rect::from_min_size(pos, Vec2::new(w, h)),
                uv,
                Color32::WHITE,
            );
        }
    }

    for ctrl in &panel.controls {
        draw_control(
            ui,
            skin,
            panel,
            state,
            snap,
            acts,
            canvas_rect,
            pw,
            ph,
            scale,
            ctrl,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_control(
    ui: &mut egui::Ui,
    skin: &Skin,
    panel: &ConsolePanel,
    state: &PhotoConsoleState,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
    canvas_rect: Rect,
    pw: f32,
    ph: f32,
    scale: f32,
    ctrl: &PanelControl,
) {
    let uv = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    match ctrl.kind {
        PanelControlKind::Enclosure => {
            let Some(&(_, val)) = snap.enclosures.get(ctrl.index) else {
                return;
            };
            let tex = if ctrl.bitmaps.is_empty() {
                None
            } else {
                let last = ctrl.bitmaps.len().saturating_sub(1);
                let frame = ((val.clamp(0.0, 1.0) * last as f32).round() as usize).min(last);
                ctrl.bitmaps.get(frame).and_then(|rel| state.texture(rel))
            };
            let (w, h) = tex.map_or((64.0 * scale, 110.0 * scale), |t| {
                let s = t.size_vec2();
                (s.x * scale, s.y * scale)
            });
            let rect = control_rect(canvas_rect, pw, ph, scale, panel, ctrl, w, h);
            let id = ui.make_persistent_id(("photo-enc", ctrl.index));
            let resp = ui.interact(rect, id, Sense::click_and_drag());
            resp.widget_info(|| {
                egui::WidgetInfo::slider(true, f64::from(val * 100.0), ctrl.label.as_str())
            });
            let p = ui.painter();
            if let Some(tex) = tex {
                p.image(tex.id(), rect, uv, Color32::WHITE);
                if resp.hovered() || resp.has_focus() {
                    p.rect_stroke(
                        rect,
                        2.0,
                        Stroke::new(1.5, skin.accent),
                        egui::StrokeKind::Inside,
                    );
                }
            } else {
                p.rect_filled(rect, 3.0, skin.knob_off);
                let fill_h = rect.height() * val.clamp(0.0, 1.0);
                let fill = Rect::from_min_max(Pos2::new(rect.min.x, rect.max.y - fill_h), rect.max);
                p.rect_filled(fill, 3.0, skin.accent.gamma_multiply(0.7));
                p.rect_stroke(
                    rect,
                    3.0,
                    Stroke::new(1.0, skin.knob_ring),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    format!("{}\n{:.0}%", ctrl.label, val * 100.0),
                    FontId::proportional((11.0 * scale).clamp(9.0, 14.0)),
                    skin.knob_text,
                );
            }
            if resp.dragged() || resp.clicked() {
                if let Some(pos) = resp.interact_pointer_pos() {
                    if rect.height() > 1.0 {
                        let v = (1.0 - (pos.y - rect.min.y) / rect.height()).clamp(0.0, 1.0);
                        acts.push(Act::Enclosure(ctrl.index, v));
                    }
                }
            }
            resp.on_hover_text(format!(
                "{}: {:.0}% (drag vertically)",
                ctrl.label,
                val * 100.0
            ));
        }
        PanelControlKind::Stop
        | PanelControlKind::Coupler
        | PanelControlKind::Tremulant
        | PanelControlKind::Switch => {
            let Some(on) = binary_state(snap, ctrl.kind, ctrl.index) else {
                return;
            };
            let tex = if on {
                ctrl.image_on
                    .as_deref()
                    .and_then(|r| state.texture(r))
                    .or_else(|| ctrl.image_off.as_deref().and_then(|r| state.texture(r)))
            } else {
                ctrl.image_off
                    .as_deref()
                    .and_then(|r| state.texture(r))
                    .or_else(|| ctrl.image_on.as_deref().and_then(|r| state.texture(r)))
            };
            let (w, h) = tex.map_or((76.0 * scale, 76.0 * scale), |t| {
                let s = t.size_vec2();
                (s.x * scale, s.y * scale)
            });
            let rect = control_rect(canvas_rect, pw, ph, scale, panel, ctrl, w, h);
            let id = ui.make_persistent_id(("photo-ctrl", ctrl.kind as u8, ctrl.index));
            let resp = ui.interact(rect, id, Sense::click());
            resp.widget_info(|| {
                egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, ctrl.label.as_str())
            });
            let p = ui.painter();
            if let Some(tex) = tex {
                p.image(tex.id(), rect, uv, Color32::WHITE);
                if resp.hovered() || resp.has_focus() {
                    p.rect_stroke(
                        rect,
                        2.0,
                        Stroke::new(1.5, skin.accent),
                        egui::StrokeKind::Inside,
                    );
                }
            } else {
                let bg = if on { skin.knob_on } else { skin.knob_off };
                p.rect_filled(rect, 6.0, bg);
                p.rect_stroke(
                    rect,
                    6.0,
                    Stroke::new(
                        if on || resp.hovered() || resp.has_focus() {
                            1.8
                        } else {
                            1.0
                        },
                        if on || resp.hovered() || resp.has_focus() {
                            skin.accent
                        } else {
                            skin.knob_ring
                        },
                    ),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    rect.center(),
                    Align2::CENTER_CENTER,
                    &ctrl.label,
                    FontId::proportional((11.0 * scale).clamp(8.5, 13.5)),
                    skin.knob_text,
                );
            }
            if resp.clicked() {
                let act = match ctrl.kind {
                    PanelControlKind::Stop => Some(Act::Stop(ctrl.index, !on)),
                    PanelControlKind::Coupler => Some(Act::Coupler(ctrl.index, !on)),
                    PanelControlKind::Tremulant => Some(Act::Tremulant(ctrl.index, !on)),
                    PanelControlKind::Switch => Some(Act::Switch(ctrl.index, !on)),
                    PanelControlKind::Enclosure => None,
                };
                if let Some(act) = act {
                    acts.push(act);
                }
            }
            let state_word = if on { "on" } else { "off" };
            resp.on_hover_text(format!("{} ({state_word})", ctrl.label));
        }
    }
}

fn binary_state(snap: &Snapshot, kind: PanelControlKind, index: usize) -> Option<bool> {
    match kind {
        PanelControlKind::Stop => snap.stops.get(index).map(|s| s.2),
        PanelControlKind::Coupler => snap.couplers.get(index).map(|c| c.1),
        PanelControlKind::Tremulant => snap.tremulants.get(index).map(|t| t.1),
        PanelControlKind::Switch => snap.switches.get(index).map(|s| s.1),
        PanelControlKind::Enclosure => None,
    }
}

#[allow(clippy::too_many_arguments)]
fn control_rect(
    canvas_rect: Rect,
    pw: f32,
    ph: f32,
    scale: f32,
    panel: &ConsolePanel,
    ctrl: &PanelControl,
    w: f32,
    h: f32,
) -> Rect {
    if let (Some(x), Some(y)) = (ctrl.x, ctrl.y) {
        let pos = canvas_rect.min + Vec2::new(x as f32 * scale, y as f32 * scale);
        return Rect::from_min_size(pos, Vec2::new(w, h));
    }
    let col = ctrl.col.unwrap_or(1);
    let row = ctrl.row.unwrap_or(1);
    let (is_right, c_idx) = if col >= 100 {
        (true, (col - 100).saturating_sub(1))
    } else {
        (false, col.saturating_sub(1))
    };
    let r_idx = row.saturating_sub(1);
    let cols = panel.drawstop_cols.max(1) as f32;
    let rows = panel.drawstop_rows.max(1) as f32;
    let jamb_w = (pw * 0.42) * scale;
    let cell_w = jamb_w / cols;
    let cell_h = (ph * 0.86 / rows) * scale;
    let base_x = if is_right {
        canvas_rect.max.x - jamb_w - 12.0 * scale
    } else {
        canvas_rect.min.x + 12.0 * scale
    };
    let x = base_x + c_idx as f32 * cell_w + (cell_w - w) * 0.5;
    let y = canvas_rect.min.y + 16.0 * scale + r_idx as f32 * cell_h + (cell_h - h) * 0.5;
    Rect::from_min_size(Pos2::new(x, y), Vec2::new(w, h))
}
