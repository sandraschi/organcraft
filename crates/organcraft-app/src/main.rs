//! OrganCraft L3: the console window. Drawknobs, keyboards and pedalboard are drawn from the
//! loaded organ; every lit key, level and MIDI count is read back from the engine.
#![forbid(unsafe_code)]

use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, Vec2};
use organcraft_core::engine::{Engine, EngineStatus, LoadReport};
use std::path::{Path, PathBuf};
use std::time::Duration;

#[derive(Clone, Copy)]
struct Skin {
    name: &'static str,
    dark: bool,
    bg: Color32,
    band: Color32,
    text: Color32,
    muted: Color32,
    accent: Color32,
    knob_on: Color32,
    knob_off: Color32,
    knob_ring: Color32,
    knob_text: Color32,
    white: Color32,
    black: Color32,
    down: Color32,
    pedal: Color32,
    pedal_sharp: Color32,
    bed: Color32,
    grain: bool,
}

const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

const SKINS: [Skin; 3] = [
    Skin {
        name: "Baroque Console",
        dark: true,
        bg: rgb(52, 33, 21),
        band: rgb(33, 21, 14),
        text: rgb(243, 232, 205),
        muted: rgb(196, 174, 138),
        accent: rgb(218, 178, 62),
        knob_on: rgb(252, 246, 228),
        knob_off: rgb(170, 152, 122),
        knob_ring: rgb(24, 15, 10),
        knob_text: rgb(48, 28, 14),
        white: rgb(246, 239, 220),
        black: rgb(26, 18, 14),
        down: rgb(226, 170, 48),
        pedal: rgb(168, 124, 78),
        pedal_sharp: rgb(58, 38, 24),
        bed: rgb(20, 13, 9),
        grain: true,
    },
    Skin {
        name: "Dark",
        dark: true,
        bg: rgb(24, 26, 31),
        band: rgb(16, 17, 21),
        text: rgb(238, 240, 244),
        muted: rgb(170, 176, 188),
        accent: rgb(96, 176, 255),
        knob_on: rgb(236, 240, 248),
        knob_off: rgb(96, 102, 116),
        knob_ring: rgb(8, 9, 12),
        knob_text: rgb(14, 16, 22),
        white: rgb(236, 238, 242),
        black: rgb(18, 19, 23),
        down: rgb(96, 176, 255),
        pedal: rgb(150, 156, 170),
        pedal_sharp: rgb(48, 52, 62),
        bed: rgb(8, 9, 12),
        grain: false,
    },
    Skin {
        name: "Light",
        dark: false,
        bg: rgb(244, 242, 236),
        band: rgb(228, 225, 216),
        text: rgb(18, 18, 18),
        muted: rgb(62, 58, 50),
        accent: rgb(150, 84, 0),
        knob_on: rgb(255, 255, 255),
        knob_off: rgb(196, 192, 182),
        knob_ring: rgb(40, 36, 30),
        knob_text: rgb(10, 10, 10),
        white: rgb(255, 255, 255),
        black: rgb(24, 24, 24),
        down: rgb(214, 132, 20),
        pedal: rgb(186, 150, 104),
        pedal_sharp: rgb(70, 50, 30),
        bed: rgb(60, 56, 50),
        grain: false,
    },
];

/// Everything the console draws, read from the engine once per frame.
#[derive(Default)]
struct Snapshot {
    stops: Vec<(String, usize, bool)>,
    manuals: Vec<(String, bool, u8, u8)>,
    couplers: Vec<(String, bool)>,
    tremulants: Vec<(String, bool)>,
    enclosures: Vec<(String, f32)>,
    keys_down: Vec<Vec<u8>>,
}

enum Act {
    Stop(usize, bool),
    Coupler(usize, bool),
    Tremulant(usize, bool),
    Enclosure(usize, f32),
    AllStops(bool),
    Panic,
    Load(PathBuf),
}

struct LibraryEntry {
    path: PathBuf,
    name: String,
    stops: usize,
}

fn library_dirs() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    [
        "GrandOrgue/organs",
        "OneDrive/Dokumente/GrandOrgue/Organs",
        "OneDrive/Documents/GrandOrgue/Organs",
        "Documents/GrandOrgue/Organs",
        "OrganCraft/organs",
    ]
    .iter()
    .map(|d| home.join(d))
    .filter(|d| d.is_dir())
    .collect()
}

fn scan(dir: &Path, depth: u8, out: &mut Vec<LibraryEntry>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            scan(&p, depth - 1, out);
        } else if p
            .extension()
            .is_some_and(|x| x.eq_ignore_ascii_case("organ"))
        {
            if let Ok(def) = organcraft_odf::odf::parse_odf_file(&p) {
                let name = if def.church_name.is_empty() {
                    p.file_stem()
                        .map(|s| s.to_string_lossy().into_owned())
                        .unwrap_or_default()
                } else {
                    def.church_name.clone()
                };
                out.push(LibraryEntry {
                    path: p,
                    name,
                    stops: def.stop_count(),
                });
            }
        }
    }
}

fn settings_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join("organcraft").join("ui.json"))
}

struct OrganCraftApp {
    engine: Option<Engine>,
    engine_error: Option<String>,
    report: Option<LoadReport>,
    loaded_path: Option<PathBuf>,
    error: Option<String>,
    status: Option<EngineStatus>,
    peak_hold: f32,
    mouse_key: Option<(usize, u8)>,
    skin: usize,
    applied_skin: Option<usize>,
    master: f32,
    library: Vec<LibraryEntry>,
    path_input: String,
    midi_seen: Vec<u64>,
    midi_flash: Vec<f32>,
}

impl OrganCraftApp {
    fn new() -> Self {
        let (engine, engine_error) = match Engine::start() {
            Ok(mut e) => {
                e.open_midi();
                (Some(e), None)
            }
            Err(e) => (None, Some(e.to_string())),
        };
        let mut library = Vec::new();
        for d in library_dirs() {
            scan(&d, 3, &mut library);
        }
        library.sort_by_key(|a| a.name.to_lowercase());
        let saved: serde_json::Value = settings_path()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .and_then(|t| serde_json::from_str(&t).ok())
            .unwrap_or_default();
        let mut app = Self {
            engine,
            engine_error,
            report: None,
            loaded_path: None,
            error: None,
            status: None,
            peak_hold: 0.0,
            mouse_key: None,
            skin: saved["skin"]
                .as_u64()
                .map_or(0, |s| (s as usize).min(SKINS.len() - 1)),
            applied_skin: None,
            master: saved["master"]
                .as_f64()
                .map_or(0.25, |m| (m as f32).clamp(0.02, 1.0)),
            library,
            path_input: String::new(),
            midi_seen: Vec::new(),
            midi_flash: Vec::new(),
        };
        if let Some(e) = &app.engine {
            e.set_master_gain(app.master);
        }
        if let Some(last) = saved["last_organ"]
            .as_str()
            .map(PathBuf::from)
            .filter(|p| p.is_file())
        {
            app.load(&last);
        }
        app
    }

    fn save_settings(&self) {
        let Some(p) = settings_path() else { return };
        if let Some(dir) = p.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let v = serde_json::json!({ "skin": self.skin, "master": self.master, "last_organ": self.loaded_path });
        let _ = std::fs::write(p, serde_json::to_string_pretty(&v).unwrap_or_default());
    }

    fn load(&mut self, path: &Path) {
        let Some(engine) = self.engine.as_mut() else {
            self.error = Some("No audio engine, so nothing can be loaded.".to_owned());
            return;
        };
        match engine.load(path) {
            Ok(r) => {
                self.report = Some(r);
                self.loaded_path = Some(path.to_owned());
                self.error = None;
                self.save_settings();
            }
            Err(e) => self.error = Some(format!("{}: {e}", path.display())),
        }
    }

    fn snapshot(&self) -> Snapshot {
        self.engine
            .as_ref()
            .map_or_else(Snapshot::default, |e| Snapshot {
                stops: e.stops(),
                manuals: e.manuals(),
                couplers: e.couplers(),
                tremulants: e.tremulants(),
                enclosures: e.enclosures(),
                keys_down: e.keys_down(),
            })
    }

    fn apply_skin(&mut self, ctx: &egui::Context) {
        if self.applied_skin == Some(self.skin) {
            return;
        }
        let s = &SKINS[self.skin];
        let mut v = if s.dark {
            egui::Visuals::dark()
        } else {
            egui::Visuals::light()
        };
        v.panel_fill = s.band;
        v.window_fill = s.band;
        v.override_text_color = Some(s.text);
        v.selection.bg_fill = s.accent.gamma_multiply(0.55);
        v.hyperlink_color = s.accent;
        ctx.set_visuals(v);
        self.applied_skin = Some(self.skin);
    }
}

/// "Salicional 8' (bass)" becomes the lines engraved on a drawknob.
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

fn drawknob(ui: &mut egui::Ui, skin: &Skin, label: &str, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::splat(94.0), Sense::click());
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
        p.text(
            c + Vec2::new(0.0, y),
            Align2::CENTER_CENTER,
            line,
            FontId::proportional(size),
            skin.knob_text,
        );
    }
    resp.clicked()
}

fn is_black(note: u8) -> bool {
    matches!(note % 12, 1 | 3 | 6 | 8 | 10)
}

/// Draw one keyboard and return the key under a pressed pointer, if any.
fn keyboard(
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

fn console(
    ui: &mut egui::Ui,
    skin: &Skin,
    snap: &Snapshot,
    acts: &mut Vec<Act>,
) -> Option<(usize, u8)> {
    let mut pressed = None;
    ui.horizontal_top(|ui| {
        for (mi, (name, _, _, _)) in snap.manuals.iter().enumerate().rev() {
            let mine: Vec<(usize, &(String, usize, bool))> = snap
                .stops
                .iter()
                .enumerate()
                .filter(|(_, s)| s.1 == mi)
                .collect();
            if mine.is_empty() {
                continue;
            }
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
            ui.add_space(18.0);
        }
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
                ui.label(
                    egui::RichText::new(format!("Swell {name}"))
                        .color(skin.muted)
                        .size(12.0),
                );
                if ui
                    .add(egui::Slider::new(&mut v, 0.0..=1.0).show_value(false))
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
    });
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

impl eframe::App for OrganCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Ctrl + mouse wheel zoom (craft fleet rule).
        let zoom = ctx.input(|i| i.zoom_delta());
        if (zoom - 1.0).abs() > f32::EPSILON {
            ctx.set_zoom_factor((ctx.zoom_factor() * zoom).clamp(0.5, 3.0));
        }
        self.apply_skin(&ctx);
        let skin = SKINS[self.skin];
        if let Some(e) = &self.engine {
            let st = e.status();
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
        ctx.request_repaint_after(Duration::from_millis(33));
        let snap = self.snapshot();
        let mut acts: Vec<Act> = Vec::new();

        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("OrganCraft")
                        .color(skin.accent)
                        .size(24.0)
                        .strong(),
                );
                ui.add_space(16.0);
                ui.label(egui::RichText::new("Skin").color(skin.muted));
                let before = self.skin;
                egui::ComboBox::from_id_salt("skin")
                    .selected_text(skin.name)
                    .show_ui(ui, |ui| {
                        for (i, s) in SKINS.iter().enumerate() {
                            ui.selectable_value(&mut self.skin, i, s.name);
                        }
                    });
                ui.add_space(16.0);
                ui.label(egui::RichText::new("Volume").color(skin.muted));
                let mut m = self.master;
                if ui
                    .add(egui::Slider::new(&mut m, 0.02..=1.0).show_value(false))
                    .changed()
                {
                    self.master = m;
                    if let Some(e) = &self.engine {
                        e.set_master_gain(m);
                    }
                }
                if before != self.skin || ui.input(|i| i.pointer.any_released()) {
                    self.save_settings();
                }
            });
            ui.add_space(4.0);
        });

        egui::Panel::bottom("status").show(ui, |ui| {
            if let Some(err) = &self.engine_error {
                ui.colored_label(
                    rgb(230, 70, 70),
                    format!("Audio engine failed to start: {err}"),
                );
            }
            if let Some(st) = &self.status {
                ui.horizontal_wrapped(|ui| {
                    ui.label(
                        egui::RichText::new(format!(
                            "{} at {} Hz",
                            st.audio_device, st.sample_rate
                        ))
                        .color(skin.muted)
                        .size(12.0),
                    );
                    ui.separator();
                    ui.label(egui::RichText::new(format!("{} voices", st.voices)).size(12.0));
                    let (bar, _) = ui.allocate_exact_size(Vec2::new(170.0, 10.0), Sense::hover());
                    ui.painter().rect_filled(bar, 3.0, skin.bed);
                    let mut lit = bar;
                    lit.set_width(bar.width() * self.peak_hold.clamp(0.0, 1.0));
                    ui.painter().rect_filled(
                        lit,
                        3.0,
                        if self.peak_hold > 0.9 {
                            rgb(230, 70, 70)
                        } else {
                            skin.accent
                        },
                    );
                    if st.dropped_messages > 0 {
                        ui.colored_label(
                            rgb(230, 70, 70),
                            format!("{} dropped messages", st.dropped_messages),
                        );
                    }
                    ui.separator();
                    ui.label(egui::RichText::new("MIDI").color(skin.muted).size(12.0));
                    if st.midi_ports.is_empty() {
                        ui.label(egui::RichText::new("no inputs found").size(12.0));
                    }
                    for (i, p) in st.midi_ports.iter().enumerate() {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(10.0), Sense::hover());
                        let flash = self.midi_flash.get(i).copied().unwrap_or(0.0);
                        let colour = if p.error.is_some() {
                            rgb(230, 70, 70)
                        } else {
                            skin.bed.lerp_to_gamma(skin.accent, 0.25 + 0.75 * flash)
                        };
                        ui.painter().circle_filled(dot.center(), 4.5, colour);
                        let text = match &p.error {
                            None => format!("{} ({})", p.name, p.messages),
                            Some(e) => format!("{}: {e}", p.name),
                        };
                        ui.label(egui::RichText::new(text).size(12.0));
                    }
                });
            }
        });

        egui::Panel::left("library").show(ui, |ui| {
            ui.set_width(250.0);
            ui.add_space(6.0);
            ui.label(
                egui::RichText::new("LIBRARY")
                    .color(skin.accent)
                    .size(13.0)
                    .strong(),
            );
            ui.add_space(4.0);
            if self.library.is_empty() {
                ui.label(
                    egui::RichText::new(
                        "No organs found in the GrandOrgue or OrganCraft organ folders.",
                    )
                    .color(skin.muted)
                    .size(12.0),
                );
            }
            egui::ScrollArea::vertical()
                .max_height(ui.available_height() - 70.0)
                .show(ui, |ui| {
                    for entry in &self.library {
                        let current = self.loaded_path.as_deref() == Some(entry.path.as_path());
                        let title = egui::RichText::new(&entry.name)
                            .size(14.0)
                            .color(if current { skin.accent } else { skin.text });
                        if ui
                            .add(
                                egui::Button::new(title)
                                    .wrap()
                                    .min_size(Vec2::new(236.0, 30.0))
                                    .selected(current),
                            )
                            .clicked()
                        {
                            acts.push(Act::Load(entry.path.clone()));
                        }
                        ui.label(
                            egui::RichText::new(format!("{} stops", entry.stops))
                                .color(skin.muted)
                                .size(11.0),
                        );
                        ui.add_space(6.0);
                    }
                });
            ui.separator();
            ui.label(
                egui::RichText::new("Open another .organ file")
                    .color(skin.muted)
                    .size(11.0),
            );
            ui.horizontal(|ui| {
                let edit =
                    ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(170.0));
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Load").clicked() || enter {
                    acts.push(Act::Load(PathBuf::from(
                        self.path_input.trim().trim_matches('"'),
                    )));
                }
            });
        });

        let mut pressed = None;
        egui::CentralPanel::default().show(ui, |ui| {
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
            if let Some(err) = &self.error {
                ui.colored_label(rgb(240, 90, 90), err);
            }
            let Some(r) = self.report.clone() else {
                ui.add_space(40.0);
                ui.label(
                    egui::RichText::new("Choose an organ from the library.")
                        .color(skin.text)
                        .size(20.0),
                );
                return;
            };
            ui.label(
                egui::RichText::new(&r.church_name)
                    .color(skin.text)
                    .size(30.0),
            );
            ui.label(
                egui::RichText::new(format!(
                    "{} stops  -  {} pipes  -  {:.0} MB of samples  -  loaded in {:.1} s",
                    r.stops, r.pipes_loaded, r.sample_megabytes, r.seconds
                ))
                .color(skin.muted)
                .size(12.5),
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
            for note in r.problems.iter().chain(r.not_applied.iter()) {
                ui.label(
                    egui::RichText::new(format!("Note: {note}"))
                        .color(skin.muted)
                        .italics()
                        .size(11.5),
                );
            }
            ui.add_space(8.0);
            egui::ScrollArea::both().show(ui, |ui| pressed = console(ui, &skin, &snap, &mut acts));
        });

        if pressed != self.mouse_key {
            if let Some(e) = &self.engine {
                if let Some((m, n)) = self.mouse_key {
                    e.key(m, n, false);
                }
                if let Some((m, n)) = pressed {
                    e.key(m, n, true);
                }
            }
            self.mouse_key = pressed;
        }
        for act in acts {
            if let Act::Load(path) = &act {
                self.load(path);
                continue;
            }
            let Some(e) = &self.engine else { continue };
            match act {
                Act::Stop(i, on) => e.set_stop(i, on),
                Act::Coupler(i, on) => e.set_coupler(i, on),
                Act::Tremulant(i, on) => e.set_tremulant(i, on),
                Act::Enclosure(i, v) => e.set_enclosure(i, v),
                Act::AllStops(on) => e.set_all_stops(on),
                Act::Panic => e.panic(),
                Act::Load(_) => {}
            }
        }
    }
}

fn main() -> eframe::Result<()> {
    let mut app = OrganCraftApp::new();
    if let Some(arg) = std::env::args().skip(1).find(|a| !a.starts_with("--")) {
        app.load(Path::new(arg.trim_matches('"')));
    }
    // `--all-stops` starts with every stop drawn.
    if std::env::args().any(|a| a == "--all-stops") {
        if let Some(e) = &app.engine {
            e.set_all_stops(true);
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_inner_size([1360.0, 820.0])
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
            // A serif face suits a console. Use the system's Georgia when it is there.
            if let Ok(bytes) = std::fs::read(r"C:\Windows\Fonts\georgia.ttf") {
                let mut fonts = egui::FontDefinitions::default();
                fonts.font_data.insert(
                    "georgia".to_owned(),
                    egui::FontData::from_owned(bytes).into(),
                );
                if let Some(family) = fonts.families.get_mut(&egui::FontFamily::Proportional) {
                    family.insert(0, "georgia".to_owned());
                }
                cc.egui_ctx.set_fonts(fonts);
            }
            Ok(Box::new(app))
        }),
    )
}
