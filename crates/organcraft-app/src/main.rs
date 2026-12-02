//! OrganCraft L3: egui desktop shell. Day-one scope: open an organ definition and draw its
//! real console. Nothing here makes sound yet and the window says so.
#![forbid(unsafe_code)]

use eframe::egui;
use organcraft_odf::odf::{parse_odf_file, OrganDef};
use std::collections::BTreeSet;
use std::path::PathBuf;

#[derive(Default)]
struct OrganCraftApp {
    path_input: String,
    organ: Option<OrganDef>,
    error: Option<String>,
    drawn: BTreeSet<String>,
}

impl OrganCraftApp {
    fn open(&mut self) {
        let path = PathBuf::from(self.path_input.trim().trim_matches('"'));
        match parse_odf_file(&path) {
            Ok(org) => {
                self.organ = Some(org);
                self.error = None;
                self.drawn.clear();
            }
            Err(e) => {
                self.organ = None;
                self.error = Some(format!("{}: {e}", path.display()));
            }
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
        egui::Panel::top("top").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.heading("OrganCraft");
                ui.label("Organ definition (.organ):");
                let edit = ui.add(egui::TextEdit::singleline(&mut self.path_input).desired_width(520.0));
                let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if ui.button("Open").clicked() || enter {
                    self.open();
                }
            });
        });
        egui::Panel::bottom("status").show(ui, |ui| {
            ui.label("Audio engine: Planned. This build shows the console only; stops and keys make no sound.");
        });
        egui::CentralPanel::default().show(ui, |ui| {
            if let Some(err) = &self.error {
                ui.colored_label(egui::Color32::from_rgb(200, 40, 40), err);
            }
            let Some(org) = &self.organ else {
                ui.label("No organ loaded. Enter the path of a .organ file and press Open.");
                return;
            };
            ui.heading(&org.church_name);
            ui.label(format!(
                "{} divisions, {} stops, {} tremulants, {} enclosures, {} logical pipes",
                org.manuals.len(),
                org.stop_count(),
                org.tremulants.len(),
                org.enclosures.len(),
                org.logical_pipes
            ));
            ui.separator();
            egui::ScrollArea::vertical().show(ui, |ui| {
                for m in &org.manuals {
                    ui.group(|ui| {
                        ui.strong(format!("{} ({} keys from MIDI {})", m.name, m.keys, m.first_midi_note));
                        ui.horizontal_wrapped(|ui| {
                            for s in &m.stops {
                                let mut on = self.drawn.contains(&s.group);
                                if ui.toggle_value(&mut on, &s.name).changed() {
                                    if on {
                                        self.drawn.insert(s.group.clone());
                                    } else {
                                        self.drawn.remove(&s.group);
                                    }
                                }
                            }
                        });
                    });
                }
                if !org.tremulants.is_empty() || !org.enclosures.is_empty() {
                    ui.group(|ui| {
                        for t in &org.tremulants {
                            ui.label(format!("Tremulant: {}", t.name));
                        }
                        for e in &org.enclosures {
                            ui.label(format!("Enclosure: {}", e.name));
                        }
                    });
                }
            });
        });
    }
}

fn main() -> eframe::Result<()> {
    let mut app = OrganCraftApp::default();
    if let Some(arg) = std::env::args().nth(1) {
        app.path_input = arg;
        app.open();
    }
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([1100.0, 720.0]),
        ..Default::default()
    };
    eframe::run_native("OrganCraft", options, Box::new(move |_cc| Ok(Box::new(app))))
}
