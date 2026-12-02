//! The console itself: drawknobs, aids, keyboards and pedalboard, drawn from a snapshot of
//! the engine. Drawing never changes anything; clicks come back as `Act` values.

use crate::skins::Skin;
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use std::path::PathBuf;

/// Everything the console draws, read from the engine once per frame.
#[derive(Default, Clone)]
pub(crate) struct Snapshot {
    pub stops: Vec<(String, usize, bool)>,
    pub manuals: Vec<(String, bool, u8, u8)>,
    pub couplers: Vec<(String, bool)>,
    pub tremulants: Vec<(String, bool)>,
    pub enclosures: Vec<(String, f32)>,
    pub keys_down: Vec<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Act {
    Stop(usize, bool),
    Coupler(usize, bool),
    Tremulant(usize, bool),
    Enclosure(usize, f32),
    AllStops(bool),
    Panic,
    Load(PathBuf),
}

/// "Salicional 8' (bass)" becomes the lines engraved on a drawknob.
pub(crate) fn knob_lines(label: &str) -> Vec<String> {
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
    // A long two-word name ("Voix Celeste") does not fit across the knob face: break it.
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

pub(crate) fn drawknob(ui: &mut egui::Ui, skin: &Skin, label: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(94.0), Sense::click());
    // The knob is painted by hand, so tell screen readers (and tests) what it is.
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, on, label));
    let p = ui.painter();
    let c = rect.center();
    let r = if on { 41.0 } else { 36.0 };
    p.circle_filled(
        c + Vec2::new(2.0, if on { 5.0 } else { 2.0 }),
        r + 3.0,
        Color32::from_black_alpha(if on { 130 } else { 70 }),
    );
    p.circle_filled(c, r + 3.5, skin.knob_ring);
    if on {
        p.circle_stroke(c, r + 3.5, Stroke::new(2.2, skin.accent));
    }
    p.circle_filled(c, r, if on { skin.knob_on } else { skin.knob_off });
    p.circle_stroke(
        c,
        r - 4.0,
        Stroke::new(0.8, skin.knob_text.gamma_multiply(0.35)),
    );
    if resp.hovered() {
        p.circle_stroke(c, r + 5.5, Stroke::new(1.2, skin.accent));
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
        // A long single word ("Gedacktpommer") is set smaller rather than cut off by the rim.
        let max_width = 2.0 * r - 12.0;
        let mut galley = p.layout_no_wrap(line.clone(), FontId::proportional(size), skin.knob_text);
        if galley.size().x > max_width {
            let fitted = (size * max_width / galley.size().x).max(7.5);
            galley = p.layout_no_wrap(line.clone(), FontId::proportional(fitted), skin.knob_text);
        }
        p.galley(
            c + Vec2::new(0.0, y) - galley.size() / 2.0,
            galley,
            skin.knob_text,
        );
    }
    resp.clicked()
}

pub(crate) fn is_black(note: u8) -> bool {
    matches!(note % 12, 1 | 3 | 6 | 8 | 10)
}

/// Draw one keyboard and return the key under a pressed pointer, if any.
pub(crate) fn keyboard(
    ui: &mut egui::Ui,
    skin: &Skin,
    first: u8,
    keys: u8,
    pedal: bool,
    down: &[u8],
) -> Option<u8> {
    let end = first.saturating_add(keys);
    let whites: Vec<u8> = (first..end).filter(|n| !is_black(*n)).collect();
    let (kw, kh) = if pedal { (27.0, 78.0) } else { (23.0, 116.0) };
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(whites.len() as f32 * kw + 10.0, kh + 10.0),
        Sense::drag(),
    );
    let p = ui.painter();
    p.rect_filled(rect, 5.0, skin.bed);
    let (x0, y0) = (rect.left() + 5.0, rect.top() + 5.0);
    let blacks: Vec<(u8, Rect)> = whites
        .iter()
        .enumerate()
        .filter(|(_, w)| is_black(**w + 1) && **w + 1 < end)
        .map(|(i, w)| {
            (
                *w + 1,
                Rect::from_min_size(
                    Pos2::new(x0 + (i as f32 + 1.0) * kw - kw * 0.3, y0),
                    Vec2::new(kw * 0.6, kh * 0.62),
                ),
            )
        })
        .collect();
    let pointer = if resp.is_pointer_button_down_on() {
        resp.interact_pointer_pos()
    } else {
        None
    };
    let hit = pointer.and_then(|pos| {
        blacks
            .iter()
            .find(|(_, r)| r.contains(pos))
            .map(|(n, _)| *n)
            .or_else(|| {
                let i = ((pos.x - x0) / kw).floor();
                (i >= 0.0 && (i as usize) < whites.len() && pos.y >= y0).then(|| whites[i as usize])
            })
    });
    let lit = |n: u8| down.contains(&n) || hit == Some(n);
    for (i, n) in whites.iter().enumerate() {
        let r = Rect::from_min_size(
            Pos2::new(x0 + i as f32 * kw + 1.0, y0),
            Vec2::new(kw - 2.0, kh),
        );
        let base = if pedal { skin.pedal } else { skin.white };
        p.rect_filled(r, 2.5, if lit(*n) { skin.down } else { base });
        if !pedal && n % 12 == 0 {
            p.text(
                r.center_bottom() - Vec2::new(0.0, 9.0),
                Align2::CENTER_CENTER,
                format!("C{}", i32::from(*n) / 12 - 1),
                FontId::proportional(9.0),
                skin.knob_text.gamma_multiply(0.55),
            );
        }
    }
    for (n, r) in &blacks {
        p.rect_filled(
            *r,
            2.0,
            if lit(*n) {
                skin.down
            } else if pedal {
                skin.pedal_sharp
            } else {
                skin.black
            },
        );
    }
    hit
}

pub(crate) fn console(
    ui: &mut egui::Ui,
    skin: &Skin,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
) -> Option<(usize, u8)> {
    let mut pressed = None;
    // Divisions are packed into rows by their real width, so a large organ wraps onto a new row
    // instead of hiding a division off to the side or squeezing one into a narrow column.
    const KNOB: f32 = 98.0;
    const GAP: f32 = 18.0;
    const AIDS_WIDTH: f32 = 220.0;
    let divisions: Vec<Division> = snap
        .manuals
        .iter()
        .enumerate()
        .rev()
        .map(|(mi, m)| {
            let mine = snap
                .stops
                .iter()
                .enumerate()
                .filter(|(_, s)| s.1 == mi)
                .collect::<Vec<_>>();
            (mi, &m.0, mine)
        })
        .filter(|(_, _, mine)| !mine.is_empty())
        .collect();
    // None stands for the aids block (couplers, tremulants, swell, buttons).
    let mut blocks: Vec<(Option<usize>, f32)> = divisions
        .iter()
        .enumerate()
        .map(|(n, (_, _, mine))| (Some(n), mine.len().min(5) as f32 * KNOB + GAP))
        .collect();
    blocks.push((None, AIDS_WIDTH));
    let available = ui.available_width().max(KNOB + GAP);
    let mut rows: Vec<Vec<Option<usize>>> = vec![Vec::new()];
    let mut used = 0.0;
    for (block, width) in blocks {
        if used + width > available && rows.last().is_some_and(|r| !r.is_empty()) {
            rows.push(Vec::new());
            used = 0.0;
        }
        if let Some(row) = rows.last_mut() {
            row.push(block);
        }
        used += width;
    }
    for row in rows {
        ui.horizontal_top(|ui| {
            for block in row {
                match block {
                    Some(n) => {
                        let (_, name, mine) = &divisions[n];
                        division(ui, skin, name, mine, acts);
                        ui.add_space(GAP);
                    }
                    None => aids(ui, skin, snap, acts),
                }
            }
        });
        ui.add_space(10.0);
    }
    ui.add_space(14.0);
    let keyboards = snap.manuals.iter().filter(|m| !m.1).count();
    for (mi, (name, is_pedal, first, keys)) in snap.manuals.iter().enumerate().rev() {
        let channel = if *is_pedal {
            4
        } else {
            snap.manuals.iter().take(mi).filter(|m| !m.1).count() + 1
        };
        let _ = keyboards;
        ui.label(
            egui::RichText::new(format!("{name}  -  MIDI channel {channel}"))
                .color(skin.muted)
                .size(12.0),
        );
        let empty = Vec::new();
        let down = snap.keys_down.get(mi).unwrap_or(&empty);
        if let Some(n) = keyboard(ui, skin, *first, *keys, *is_pedal, down) {
            pressed = Some((mi, n));
        }
        ui.add_space(8.0);
    }
    pressed
}

/// A stop and its position in the snapshot.
type StopRef<'a> = (usize, &'a (String, usize, bool));
/// Manual index, name and the stops it holds.
type Division<'a> = (usize, &'a String, Vec<StopRef<'a>>);

/// One division: its name and its drawknobs, five to a row.
fn division(ui: &mut egui::Ui, skin: &Skin, name: &str, mine: &[StopRef], acts: &mut Vec<Act>) {
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new(name.to_uppercase())
                .color(skin.accent)
                .size(13.0)
                .strong(),
        );
        for row in mine.chunks(5) {
            ui.horizontal(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                for (i, (label, _, drawn)) in row {
                    if drawknob(ui, skin, label, *drawn) {
                        acts.push(Act::Stop(*i, !*drawn));
                    }
                }
            });
        }
    });
}

/// Couplers, tremulants, swell enclosures and the registration buttons.
fn aids(ui: &mut egui::Ui, skin: &Skin, snap: &Snapshot, acts: &mut Vec<Act>) {
    ui.vertical(|ui| {
        ui.label(
            egui::RichText::new("AIDS")
                .color(skin.accent)
                .size(13.0)
                .strong(),
        );
        for (i, (name, on)) in snap.couplers.iter().enumerate() {
            let mut v = *on;
            if ui.toggle_value(&mut v, format!("Coupler {name}")).changed() {
                acts.push(Act::Coupler(i, v));
            }
        }
        for (i, (name, on)) in snap.tremulants.iter().enumerate() {
            let mut v = *on;
            if ui.toggle_value(&mut v, name).changed() {
                acts.push(Act::Tremulant(i, v));
            }
        }
        for (i, (name, pos)) in snap.enclosures.iter().enumerate() {
            let mut v = *pos;
            let caption = ui.label(
                egui::RichText::new(format!("Swell {name}"))
                    .color(skin.muted)
                    .size(12.0),
            );
            if ui
                .add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false))
                .labelled_by(caption.id)
                .changed()
            {
                acts.push(Act::Enclosure(i, v));
            }
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if ui.button("All stops").clicked() {
                acts.push(Act::AllStops(true));
            }
            if ui.button("Clear").clicked() {
                acts.push(Act::AllStops(false));
            }
        });
        if ui.button("Panic").clicked() {
            acts.push(Act::Panic);
        }
    });
}
