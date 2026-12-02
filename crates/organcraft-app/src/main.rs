//! OrganCraft L3: egui desktop console. Open an organ definition, pull stops, play from any
//! MIDI input or the on-screen keys. Everything shown is read back from the engine.
#![forbid(unsafe_code)]

use eframe::egui;
use organcraft_core::engine::{Engine, EngineStatus, LoadReport};
use std::path::PathBuf;
use std::time::Duration;

struct OrganCraftApp {
    path_input: String,
    engine: Option<Engine>,
    engine_error: Option<String>,
    report: Option<LoadReport>,
    error: Option<String>,
    status: Option<EngineStatus>,
    peak_hold: f32,
    mouse_key: Option<(usize, u8)>,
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
        Self { path_input: String::new(), engine, engine_error, report: None, error: None, status: None, peak_hold: 0.0, mouse_key: None }
    }

    fn open(&mut self) {
        let path = PathBuf::from(self.path_input.trim().trim_matches('"'));
        let Some(engine) = self.engine.as_mut() else {
            self.error = Some("No audio engine, so nothing can be loaded.".to_owned());
            return;
        };
        match engine.load(&path) {
            Ok(r) => {
                self.report = Some(r);
                self.error = None;
            }
            Err(e) => self.error = Some(format!("{}: {e}", path.display())),
        }
    }

    fn console(&mut self, ui: &mut egui::Ui) {
        let Some(engine) = &self.engine else { return };
        let stops = engine.stops();
        let manuals = engine.manuals();
        ui.horizontal(|ui| {
            if ui.button("All stops").clicked() {
                engine.set_all_stops(true);
            }
            if ui.button("Clear").clicked() {
                engine.set_all_stops(false);
            }
            if ui.button("Panic").clicked() {
                engine.panic();
            }
            for (i, (name, on)) in engine.couplers().into_iter().enumerate() {
                let mut v = on;
                if ui.toggle_value(&mut v, format!("Coupler {name}")).changed() {
                    engine.set_coupler(i, v);
                }
            }
            for (i, (name, on)) in engine.tremulants().into_iter().enumerate() {
                let mut v = on;
                if ui.toggle_value(&mut v, name).changed() {
                    engine.set_tremulant(i, v);
                }
            }
            for (i, (name, pos)) in engine.enclosures().into_iter().enumerate() {
                let mut v = pos;
                if ui.add(egui::Slider::new(&mut v, 0.0..=1.0).text(format!("Swell {name}"))).changed() {
                    engine.set_enclosure(i, v);
                }
            }
        });
        let mut pressed: Option<(usize, u8)> = None;
        for (mi, (name, is_pedal, first, keys)) in manuals.iter().enumerate() {
            ui.group(|ui| {
                let channel = if *is_pedal { 4 } else { manuals.iter().take(mi).filter(|m| !m.1).count() + 1 };
                ui.strong(format!("{name}: {keys} keys from MIDI {first}, plays on MIDI channel {channel}"));
                ui.horizontal_wrapped(|ui| {
                    for (i, (label, _, drawn)) in stops.iter().enumerate().filter(|(_, s)| s.1 == mi) {
                        let mut on = *drawn;
                        if ui.toggle_value(&mut on, label).changed() {
                            engine.set_stop(i, on);
                        }
                    }
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 1.0;
                    for k in 0..*keys {
                        let note = first.saturating_add(k);
                        let black = matches!(note % 12, 1 | 3 | 6 | 8 | 10);
                        let size = egui::vec2(13.0, if black { 34.0 } else { 52.0 });
                        let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::drag());
                        let down = resp.is_pointer_button_down_on();
                        let fill = match (down, black) {
                            (true, _) => egui::Color32::from_rgb(220, 160, 40),
                            (false, true) => egui::Color32::from_gray(95),
                            (false, false) => egui::Color32::from_gray(235),
                        };
                        ui.painter().rect_filled(rect, 2.0, fill);
                        if down {
                            pressed = Some((mi, note));
                        }
                    }
                });
            });
        }
        if pressed != self.mouse_key {
            if let Some((m, n)) = self.mouse_key {
                engine.key(m, n, false);
            }
            if let Some((m, n)) = pressed {
                engine.key(m, n, true);
            }
            self.mouse_key = pressed;
        }
    }
}

impl eframe::App for OrganCraftApp {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        // Ctrl + mouse wheel zoom (craft fleet rule).
        let zoom = ctx.input(|i| i.zoom_delta());
        if (zoom - 1.0).abs() > f32::EPSILON {
            ctx.set_zoom_factor((ctx.zoom_factor() * zoom).clamp(0.5, 3.0));
        }
        if let Some(e) = &self.engine {
            let st = e.status();
            self.peak_hold = (self.peak_hold * 0.92).max(st.peak);
            self.status = Some(st);
        }
        ctx.request_repaint_after(Duration::from_millis(50));

        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("OrganCraft");
                ui.label("Organ definition (.organ):");
                let edit = ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(520.0));
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Load").clicked() || enter {
                    self.open();
                }
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            if let Some(err) = &self.engine_error {
                ui.colored_label(egui::Color32::from_rgb(220, 60, 60), format!("Audio engine failed to start: {err}"));
            }
            if let Some(st) = &self.status {
                ui.horizontal(|ui| {
                    ui.label(format!("Audio: {} at {} Hz", st.audio_device, st.sample_rate));
                    ui.separator();
                    ui.label(format!("Voices: {}", st.voices));
                    ui.add(egui::ProgressBar::new(self.peak_hold.min(1.0)).desired_width(160.0).text(format!("level {:.2}", self.peak_hold)));
                    if st.dropped_messages > 0 {
                        ui.colored_label(egui::Color32::from_rgb(220, 60, 60), format!("{} dropped messages", st.dropped_messages));
                    }
                });
                ui.horizontal_wrapped(|ui| {
                    ui.label("MIDI inputs:");
                    if st.midi_ports.is_empty() {
                        ui.label("none found");
                    }
                    for p in &st.midi_ports {
                        match &p.error {
                            None => ui.label(format!("{} ({} msgs)", p.name, p.messages)),
                            Some(e) => ui.colored_label(egui::Color32::from_rgb(220, 60, 60), format!("{}: {e}", p.name)),
                        };
                    }
                });
            }
        });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(err) = &self.error {
                ui.colored_label(egui::Color32::from_rgb(220, 60, 60), err);
            }
            let Some(r) = self.report.clone() else {
                ui.label("No organ loaded. Enter the path of a .organ file and press Load.");
                return;
            };
            ui.heading(&r.church_name);
            ui.label(format!(
                "{} stops, {} pipes loaded ({} silent), {} sample files, {:.0} MB, loaded in {:.1} s",
                r.stops, r.pipes_loaded, r.pipes_silent, r.sample_files, r.sample_megabytes, r.seconds
            ));
            for line in r.problems.iter().chain(r.not_applied.iter()) {
                ui.colored_label(egui::Color32::from_rgb(210, 150, 40), format!("Note: {line}"));
            }
            ui.separator();
            egui::ScrollArea::both().show(ui, |ui| self.console(ui));
        });
    }
}

fn main() -> eframe::Result<()> {
    let mut app = OrganCraftApp::new();
    if let Some(arg) = std::env::args().nth(1) {
        app.path_input = arg;
        app.open();
        // `organcraft <file.organ> --all-stops` starts with every stop drawn.
        if std::env::args().any(|a| a == "--all-stops") {
            if let Some(e) = &app.engine {
                e.set_all_stops(true);
            }
        }
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1200.0, 760.0]),
        ..Default::default()
    };
    eframe::run_native("OrganCraft", options, Box::new(move |_cc| Ok(Box::new(app))))
}
