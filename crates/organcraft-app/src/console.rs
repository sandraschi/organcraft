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
    pub switches: Vec<(String, bool)>,
    pub enclosures: Vec<(String, f32)>,
    pub keys_down: Vec<Vec<u8>>,
    pub setter_active: bool,
    pub generals_set: Vec<usize>,
    /// Slots still holding a general of the organ definition, with its name there.
    pub general_names: std::collections::BTreeMap<usize, String>,
    /// Filled divisional piston slots (0-based) per manual index.
    pub divisionals_set: std::collections::BTreeMap<usize, Vec<usize>>,
    pub stepper_index: usize,
    pub stepper_count: usize,
    pub can_undo: bool,
    pub can_redo: bool,
    pub reverb_wet: f32,
    pub crescendo: f32,
    pub ir_name: Option<String>,
    pub temperament: String,
    pub a4_hz: f64,
    pub tw_enabled: bool,
    pub tw_drawbars: [u8; 9],
    pub tw_rotary_fast: bool,
    pub tw_perc_on: bool,
    pub tw_perc_third: bool,
    pub tw_drive: f32,
    pub tw_vibrato: String,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Act {
    Stop(usize, bool),
    Coupler(usize, bool),
    Tremulant(usize, bool),
    Switch(usize, bool),
    Enclosure(usize, f32),
    ReverbWet(f32),
    ReverbPreset(&'static str),
    Crescendo(f32),
    ClearIr,
    Tuning(&'static str, f64),
    TwMode(bool),
    TwDrawbar(usize, u8),
    TwRotary(bool),
    TwPerc(bool, bool),
    TwDrive(f32),
    TwVibrato(&'static str),
    AllStops(bool),
    Panic,
    Load(PathBuf),
    ToggleSetter,
    GeneralPiston(usize),
    DivisionalPiston(usize, usize),
    GeneralCancel,
    StepperPrev,
    StepperNext,
    StepperAdd,
    Undo,
    Redo,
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
    if pedal {
        return pedalboard(ui, skin, first, keys, down);
    }
    let end = first.saturating_add(keys);
    let whites: Vec<u8> = (first..end).filter(|n| !is_black(*n)).collect();
    let (kw, kh) = (MANUAL_KEY, 116.0);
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
        p.rect_filled(r, 2.5, if lit(*n) { skin.down } else { skin.white });
        if n % 12 == 0 {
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
        p.rect_filled(*r, 2.0, if lit(*n) { skin.down } else { skin.black });
    }
    hit
}

/// `a` moved a fraction `t` of the way towards `b`.
fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let m = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color32::from_rgb(m(a.r(), b.r()), m(a.g(), b.g()), m(a.b(), b.b()))
}

/// Width of a manual's white key, in points.
const MANUAL_KEY: f32 = 23.0;
/// Pedalboard: spacing of the naturals at the far end, how much closer they sit at the bench
/// (a radiating board), and the depth of the board.
const PEDAL_PITCH: f32 = 31.0;
const PEDAL_RADIATE: f32 = 0.93;
const PEDAL_DEPTH: f32 = 168.0;
/// How far up the board the sharps reach (they sit at the far end, raised above the naturals).
const PEDAL_SHARP_DEPTH: f32 = 0.46;
/// Half widths, as fractions of the spacing: naturals about 40 % of it, the sharps a little
/// narrower, sitting in the gaps.
const PEDAL_NATURAL: f32 = 0.2;
const PEDAL_SHARP: f32 = 0.18;

pub(crate) fn manual_width(first: u8, keys: u8) -> f32 {
    let end = first.saturating_add(keys);
    (first..end).filter(|n| !is_black(*n)).count() as f32 * MANUAL_KEY + 10.0
}

pub(crate) fn pedal_width(first: u8, keys: u8) -> f32 {
    let end = first.saturating_add(keys);
    (first..end).filter(|n| !is_black(*n)).count() as f32 * PEDAL_PITCH + 24.0
}

/// Where a key of the pedalboard lies, seen from the bench: the far end of the board is at the
/// top. `t` runs from 0 at the far end to 1 at the bench.
struct PedalGeometry {
    centre: f32,
    top: f32,
    naturals: usize,
}

impl PedalGeometry {
    fn pitch(&self, t: f32) -> f32 {
        PEDAL_PITCH * (1.0 - (1.0 - PEDAL_RADIATE) * t)
    }
    /// Centre line of natural `i` (or of the gap after it, for `i + 0.5`) at depth `t`.
    fn x(&self, i: f32, t: f32) -> f32 {
        self.centre + (i - (self.naturals as f32 - 1.0) / 2.0) * self.pitch(t)
    }
    fn y(&self, t: f32) -> f32 {
        self.top + t * PEDAL_DEPTH
    }
    /// A key as a four-cornered shape between depths `t0` and `t1`, `half` of a pitch wide.
    fn quad(&self, i: f32, t0: f32, t1: f32, half: f32) -> Vec<Pos2> {
        let (w0, w1) = (self.pitch(t0) * half, self.pitch(t1) * half);
        vec![
            Pos2::new(self.x(i, t0) - w0, self.y(t0)),
            Pos2::new(self.x(i, t0) + w0, self.y(t0)),
            Pos2::new(self.x(i, t1) + w1, self.y(t1)),
            Pos2::new(self.x(i, t1) - w1, self.y(t1)),
        ]
    }
    /// Natural index under `pos`, from the nearest centre line at that depth.
    fn natural_at(&self, pos: Pos2) -> Option<(usize, f32)> {
        let t = (pos.y - self.top) / PEDAL_DEPTH;
        if !(0.0..=1.0).contains(&t) {
            return None;
        }
        let i = (pos.x - self.centre) / self.pitch(t) + (self.naturals as f32 - 1.0) / 2.0;
        let n = i.round();
        (n >= 0.0 && (n as usize) < self.naturals && (i - n).abs() <= 0.5)
            .then_some((n as usize, t))
    }
}

/// A concave radiating pedalboard as the organist sees it from the bench: long wooden naturals
/// with gaps between them, and short raised sharps at the far end, sitting over the gaps.
fn pedalboard(ui: &mut egui::Ui, skin: &Skin, first: u8, keys: u8, down: &[u8]) -> Option<u8> {
    let end = first.saturating_add(keys);
    let whites: Vec<u8> = (first..end).filter(|n| !is_black(*n)).collect();
    let (rect, resp) = ui.allocate_exact_size(
        Vec2::new(pedal_width(first, keys), PEDAL_DEPTH + 22.0),
        Sense::drag(),
    );
    let g = PedalGeometry {
        centre: rect.center().x,
        top: rect.top() + 8.0,
        naturals: whites.len(),
    };
    // Sharps: (key, natural index it follows).
    let sharps: Vec<(u8, usize)> = whites
        .iter()
        .enumerate()
        .filter(|(_, w)| is_black(**w + 1) && **w + 1 < end)
        .map(|(i, w)| (*w + 1, i))
        .collect();
    let pointer = if resp.is_pointer_button_down_on() {
        resp.interact_pointer_pos()
    } else {
        None
    };
    let hit = pointer.and_then(|pos| {
        let t = (pos.y - g.top) / PEDAL_DEPTH;
        let sharp = (0.0..=PEDAL_SHARP_DEPTH).contains(&t).then(|| {
            sharps
                .iter()
                .find(|(_, i)| (pos.x - g.x(*i as f32 + 0.5, t)).abs() <= g.pitch(t) * 0.3)
                .map(|(k, _)| *k)
        });
        sharp
            .flatten()
            .or_else(|| g.natural_at(pos).map(|(i, _)| whites[i]))
    });
    let lit = |n: u8| down.contains(&n) || hit == Some(n);
    let p = ui.painter();
    // The frame of the board, the bench rail at the bottom.
    p.rect_filled(rect, 6.0, skin.bed);
    let rail = Rect::from_min_max(
        Pos2::new(rect.left() + 4.0, g.y(1.0) + 3.0),
        Pos2::new(rect.right() - 4.0, rect.bottom() - 4.0),
    );
    p.rect_filled(rail, 3.0, skin.pedal_sharp);
    let edge = Stroke::new(1.0, skin.pedal_sharp);
    for (i, n) in whites.iter().enumerate() {
        let fill = if lit(*n) { skin.down } else { skin.pedal };
        p.add(egui::Shape::convex_polygon(
            g.quad(i as f32, 0.0, 1.0, PEDAL_NATURAL),
            fill,
            edge,
        ));
        // A lighter strip down the middle: the rounded top of the wooden key.
        p.add(egui::Shape::convex_polygon(
            g.quad(i as f32, 0.01, 0.99, PEDAL_NATURAL * 0.3),
            mix(fill, Color32::WHITE, 0.16),
            Stroke::NONE,
        ));
        if n % 12 == 0 {
            p.text(
                Pos2::new(g.x(i as f32, 0.9), g.y(0.9)),
                Align2::CENTER_CENTER,
                format!("C{}", i32::from(*n) / 12 - 1),
                FontId::proportional(10.0),
                skin.pedal_sharp,
            );
        }
    }
    for (n, i) in &sharps {
        let mid = *i as f32 + 0.5;
        // Shadow cast towards the bench, then the raised block and its lighter top face.
        let shadow: Vec<Pos2> = g
            .quad(mid, 0.02, PEDAL_SHARP_DEPTH, PEDAL_SHARP)
            .into_iter()
            .map(|q| q + Vec2::new(0.0, 5.0))
            .collect();
        p.add(egui::Shape::convex_polygon(
            shadow,
            Color32::from_black_alpha(90),
            Stroke::NONE,
        ));
        let body = if lit(*n) {
            skin.down
        } else {
            mix(skin.pedal_sharp, Color32::BLACK, 0.35)
        };
        let cap = mix(body, skin.pedal, 0.3);
        p.add(egui::Shape::convex_polygon(
            g.quad(mid, 0.02, PEDAL_SHARP_DEPTH, PEDAL_SHARP),
            body,
            Stroke::new(1.5, mix(body, skin.pedal, 0.7)),
        ));
        p.add(egui::Shape::convex_polygon(
            g.quad(mid, 0.05, PEDAL_SHARP_DEPTH - 0.08, PEDAL_SHARP * 0.6),
            cap,
            Stroke::NONE,
        ));
    }
    hit
}

pub(crate) fn console(
    ui: &mut egui::Ui,
    skin: &Skin,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
) -> Option<(usize, u8)> {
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
    console_lower(ui, skin, snap, acts)
}

/// Pistons, tuning/tonewheel strip, and playable keyboards/pedalboard below the stop jamb.
pub(crate) fn console_lower(
    ui: &mut egui::Ui,
    skin: &Skin,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
) -> Option<(usize, u8)> {
    let mut pressed = None;
    piston_rail(ui, skin, snap, acts);
    ui.add_space(6.0);
    tuning_and_tonewheel_bar(ui, skin, snap, acts);
    ui.add_space(10.0);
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
        // The pedalboard sits centred under the manuals, as on a real console.
        let widest = snap
            .manuals
            .iter()
            .filter(|m| !m.1)
            .map(|m| manual_width(m.2, m.3))
            .fold(0.0, f32::max);
        let pressed_here = ui
            .horizontal(|ui| {
                if *is_pedal {
                    ui.add_space(((widest - pedal_width(*first, *keys)) / 2.0).max(0.0));
                }
                keyboard(ui, skin, *first, *keys, *is_pedal, down)
            })
            .inner;
        if let Some(n) = pressed_here {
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
                .add(percent_slider(&mut v))
                .labelled_by(caption.id)
                .changed()
            {
                acts.push(Act::Enclosure(i, v));
            }
        }
        let mut rev = snap.reverb_wet;
        let rev_caption = ui.label(
            egui::RichText::new("Church reverb")
                .color(skin.muted)
                .size(12.0),
        );
        if ui
            .add(percent_slider(&mut rev))
            .labelled_by(rev_caption.id)
            .changed()
        {
            acts.push(Act::ReverbWet(rev));
        }
        if let Some(ir) = &snap.ir_name {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new(format!("IR: {ir}"))
                        .color(skin.accent)
                        .size(11.0),
                );
                if ui.small_button("Clear IR").clicked() {
                    acts.push(Act::ClearIr);
                }
            });
        }
        let mut cresc = snap.crescendo;
        let cresc_caption = ui.label(
            egui::RichText::new("Crescendo")
                .color(skin.muted)
                .size(12.0),
        );
        if ui
            .add(percent_slider(&mut cresc))
            .labelled_by(cresc_caption.id)
            .changed()
        {
            acts.push(Act::Crescendo(cresc));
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

/// Thumb-piston rail between stops and manuals: Set, GC, Generals G1..G10, Stepper, Undo/Redo.
fn piston_rail(ui: &mut egui::Ui, skin: &Skin, snap: &Snapshot, acts: &mut Vec<Act>) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new("PISTONS")
                .color(skin.accent)
                .size(12.0)
                .strong(),
        );
        let mut set_on = snap.setter_active;
        if ui
            .toggle_value(&mut set_on, "Set")
            .on_hover_text("Latch Set, then click G1..G10 to save the current registration")
            .changed()
        {
            acts.push(Act::ToggleSetter);
        }
        if ui
            .button("GC")
            .on_hover_text("General Cancel: clear all stops, couplers and tremulants")
            .clicked()
        {
            acts.push(Act::GeneralCancel);
        }
        ui.separator();
        let general_count = snap
            .generals_set
            .iter()
            .copied()
            .max()
            .map_or(10, |m| (m + 1).max(10))
            .min(64);
        for slot in 0..general_count {
            let filled = snap.generals_set.contains(&slot);
            let label = if filled {
                format!("G{}*", slot + 1)
            } else {
                format!("G{}", slot + 1)
            };
            let btn = ui
                .add_enabled(snap.setter_active || filled, egui::Button::new(label))
                .on_hover_text(if snap.setter_active {
                    format!("Store current registration in General {}", slot + 1)
                } else if let Some(name) = snap.general_names.get(&slot) {
                    format!(
                        "Recall General {}: \"{name}\" from the organ definition",
                        slot + 1
                    )
                } else if filled {
                    format!("Recall General {}", slot + 1)
                } else {
                    format!("General {} (empty; click Set first to store)", slot + 1)
                });
            if btn.clicked() {
                acts.push(Act::GeneralPiston(slot));
            }
        }
        ui.separator();
        let has_steps = snap.stepper_count > 0;
        if ui
            .add_enabled(has_steps, egui::Button::new("Prev"))
            .clicked()
        {
            acts.push(Act::StepperPrev);
        }
        let step_text = if has_steps {
            format!("Step {}/{}", snap.stepper_index + 1, snap.stepper_count)
        } else {
            "Step 0/0".to_owned()
        };
        ui.label(egui::RichText::new(step_text).color(skin.muted).size(12.0));
        if ui
            .add_enabled(has_steps, egui::Button::new("Next"))
            .clicked()
        {
            acts.push(Act::StepperNext);
        }
        if ui
            .button("+Cue")
            .on_hover_text("Append current registration to the stepper")
            .clicked()
        {
            acts.push(Act::StepperAdd);
        }
        ui.separator();
        if ui
            .add_enabled(snap.can_undo, egui::Button::new("Undo"))
            .clicked()
        {
            acts.push(Act::Undo);
        }
        if ui
            .add_enabled(snap.can_redo, egui::Button::new("Redo"))
            .clicked()
        {
            acts.push(Act::Redo);
        }
    });
    if !snap.divisionals_set.is_empty() {
        ui.horizontal_wrapped(|ui| {
            ui.label(
                egui::RichText::new("DIVISIONALS")
                    .color(skin.accent)
                    .size(12.0)
                    .strong(),
            );
            for (&manual, slots) in &snap.divisionals_set {
                let mname = snap.manuals.get(manual).map_or("Manual", |m| m.0.as_str());
                ui.label(egui::RichText::new(mname).color(skin.muted).size(12.0));
                for &slot in slots {
                    let label = format!("{mname} D{}*", slot + 1);
                    if ui
                        .button(label)
                        .on_hover_text(if snap.setter_active {
                            format!("Store {mname} registration in Divisional {}", slot + 1)
                        } else {
                            format!("Recall {mname} Divisional {}", slot + 1)
                        })
                        .clicked()
                    {
                        acts.push(Act::DivisionalPiston(manual, slot));
                    }
                }
            }
        });
    }
}

/// Compact Tuning, Church Reverb preset, and Tonewheel (drawbars + rotary speaker) bar.
pub(crate) fn tuning_and_tonewheel_bar(
    ui: &mut egui::Ui,
    skin: &Skin,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new("TUNING")
                .color(skin.accent)
                .size(12.0)
                .strong(),
        );
        for (id, label) in [
            ("equal", "Equal"),
            ("werckmeister", "Werckmeister"),
            ("vallotti", "Vallotti"),
            ("meantone", "Meantone"),
        ] {
            let active = snap.temperament.eq_ignore_ascii_case(id)
                || (id == "werckmeister" && snap.temperament.contains("werckmeister"))
                || (id == "meantone" && snap.temperament.contains("meantone"));
            if ui.selectable_label(active, label).clicked() {
                acts.push(Act::Tuning(id, snap.a4_hz.max(350.0)));
            }
        }
        ui.separator();
        for hz in [415.0, 440.0, 465.0] {
            let active = (snap.a4_hz - hz).abs() < 0.5;
            let temp = if snap.temperament.contains("werckmeister") {
                "werckmeister"
            } else if snap.temperament.contains("vallotti") {
                "vallotti"
            } else if snap.temperament.contains("meantone") {
                "meantone"
            } else {
                "equal"
            };
            if ui.selectable_label(active, format!("A={hz:.0}")).clicked() {
                acts.push(Act::Tuning(temp, hz));
            }
        }
        ui.separator();
        ui.label(
            egui::RichText::new("ROOM")
                .color(skin.accent)
                .size(12.0)
                .strong(),
        );
        for (id, label) in [
            ("dry", "Dry"),
            ("chapel", "Chapel"),
            ("parish", "Parish"),
            ("cathedral", "Cathedral"),
        ] {
            if ui.button(label).clicked() {
                acts.push(Act::ReverbPreset(id));
            }
        }
        ui.separator();
        let mut tw = snap.tw_enabled;
        if ui.toggle_value(&mut tw, "Tonewheel organ").changed() {
            acts.push(Act::TwMode(tw));
        }
    });
    if snap.tw_enabled {
        const LABELS: [&str; 9] = [
            "16'", "5 1/3'", "8'", "4'", "2 2/3'", "2'", "1 3/5'", "1 1/3'", "1'",
        ];
        ui.horizontal_wrapped(|ui| {
            let mut fast = snap.tw_rotary_fast;
            if ui.toggle_value(&mut fast, "Rotary fast").changed() {
                acts.push(Act::TwRotary(fast));
            }
            let mut p2 = snap.tw_perc_on && !snap.tw_perc_third;
            if ui.toggle_value(&mut p2, "Perc 2nd").changed() {
                acts.push(Act::TwPerc(p2, false));
            }
            let mut p3 = snap.tw_perc_on && snap.tw_perc_third;
            if ui.toggle_value(&mut p3, "Perc 3rd").changed() {
                acts.push(Act::TwPerc(p3, true));
            }
            let vib_lbl = ui.label(egui::RichText::new("Vibrato").color(skin.muted).size(12.0));
            let cur_vib =
                organcraft_core::engine::Vibrato::parse(&snap.tw_vibrato).unwrap_or_default();
            egui::ComboBox::from_id_salt("tw_vibrato")
                .selected_text(cur_vib.label())
                .width(58.0)
                .show_ui(ui, |ui| {
                    for mode in organcraft_core::engine::Vibrato::ALL {
                        if ui.selectable_label(cur_vib == mode, mode.label()).clicked() {
                            acts.push(Act::TwVibrato(mode.as_str()));
                        }
                    }
                })
                .response
                .labelled_by(vib_lbl.id);
            let mut drv = snap.tw_drive;
            let drv_lbl = ui.label(egui::RichText::new("Drive").color(skin.muted).size(12.0));
            if ui
                .add(percent_slider(&mut drv))
                .labelled_by(drv_lbl.id)
                .changed()
            {
                acts.push(Act::TwDrive(drv));
            }
            ui.separator();
            for (i, name) in LABELS.iter().enumerate() {
                let mut pos = snap.tw_drawbars[i];
                let lbl = ui.label(egui::RichText::new(*name).color(skin.muted).size(11.0));
                if ui
                    .add(egui::DragValue::new(&mut pos).range(0..=8))
                    .labelled_by(lbl.id)
                    .changed()
                {
                    acts.push(Act::TwDrawbar(i, pos));
                }
            }
        });
    }
}

/// A 0..1 slider whose value shows as a percentage and can be typed (click the number):
/// numeric entry for the swell, reverb, crescendo, drive and master volume (accessibility).
pub(crate) fn percent_slider(value: &mut f32) -> egui::Slider<'_> {
    percent_slider_in(value, 0.0..=1.0)
}

/// [`percent_slider`] over another range of the same 0..1 scale.
pub(crate) fn percent_slider_in(
    value: &mut f32,
    range: std::ops::RangeInclusive<f32>,
) -> egui::Slider<'_> {
    egui::Slider::new(value, range)
        .show_value(true)
        .custom_formatter(|v, _| format!("{:.0} %", v * 100.0))
        .custom_parser(|s| {
            s.trim()
                .trim_end_matches('%')
                .trim()
                .parse::<f64>()
                .ok()
                .map(|v| v / 100.0)
        })
}

#[cfg(test)]
mod pedal_tests {
    use super::*;

    #[test]
    fn pedalboard_radiates_and_finds_every_natural() {
        let g = PedalGeometry {
            centre: 300.0,
            top: 10.0,
            naturals: 19,
        };
        // Narrower at the bench than at the far end.
        assert!(g.pitch(1.0) < g.pitch(0.0));
        for i in 0..19 {
            for t in [0.6, 0.95] {
                let pos = Pos2::new(g.x(i as f32, t), g.y(t));
                assert_eq!(
                    g.natural_at(pos).map(|h| h.0),
                    Some(i),
                    "natural {i} at {t}"
                );
            }
        }
        assert_eq!(g.natural_at(Pos2::new(300.0, 5.0)), None);
        // A 32-note board (C to G) has 19 naturals and is wider than its manual counterpart
        // per key, as real pedal keys are.
        assert_eq!((36..68u8).filter(|n| !is_black(*n)).count(), 19);
        assert!(pedal_width(36, 32) / 19.0 > MANUAL_KEY);
    }
}
