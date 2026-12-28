//! The Organ page (F10): the loaded organ's photographs, facts, stop list and the history its
//! sample set tells, all read from the set itself (`organ_info` in the core).

use crate::music::note;
use crate::skins::Skin;
use crate::tasks::Task;
use crate::OrganCraftApp;
use eframe::egui::{self, RichText, Vec2};
use organcraft_core::arrange::{self, Family};
use organcraft_core::organ_info::{self, OrganInfo};
use std::path::PathBuf;

/// Pictures are scaled down to this many pixels on their long side.
const MAX_PIXELS: u32 = 1600;

struct Loaded {
    info: OrganInfo,
    /// Decoded pictures, same order as `info.pictures` (None: could not be decoded).
    images: Vec<Option<egui::ColorImage>>,
}

#[derive(Default)]
pub(crate) struct OrganPageState {
    spec: Option<PathBuf>,
    task: Option<Task<Loaded>>,
    loaded: Option<Loaded>,
    textures: Vec<Option<egui::TextureHandle>>,
    selected: usize,
    error: Option<String>,
}

fn load(spec: PathBuf) -> Result<Loaded, String> {
    let info = organ_info::read(&spec).map_err(|e| e.to_string())?;
    let images = info
        .pictures
        .iter()
        .map(|p| {
            let bytes = organ_info::picture(&spec, &p.name).ok()?;
            let img = image::load_from_memory(&bytes).ok()?;
            let img = if img.width().max(img.height()) > MAX_PIXELS {
                img.resize(
                    MAX_PIXELS,
                    MAX_PIXELS,
                    image::imageops::FilterType::Triangle,
                )
            } else {
                img
            };
            let rgba = img.to_rgba8();
            Some(egui::ColorImage::from_rgba_unmultiplied(
                [rgba.width() as usize, rgba.height() as usize],
                rgba.as_raw(),
            ))
        })
        .collect();
    Ok(Loaded { info, images })
}

/// Pitch as organists write it: 8', 2 2/3', 1 3/5'.
pub(crate) fn feet(f: f32) -> String {
    let whole = f.trunc();
    let frac = f - whole;
    let part = [
        (1.0 / 3.0, "1/3"),
        (2.0 / 3.0, "2/3"),
        (0.6, "3/5"),
        (0.5, "1/2"),
        (1.0 / 7.0, "1/7"),
        (0.2, "1/5"),
        (0.8, "4/5"),
        (0.25, "1/4"),
        (0.75, "3/4"),
    ]
    .iter()
    .find(|(v, _)| (frac - v).abs() < 0.02)
    .map(|(_, s)| *s);
    match (whole as u32, part) {
        (_, _) if frac.abs() < 0.02 => format!("{}'", whole as u32),
        (0, Some(p)) => format!("{p}'"),
        (w, Some(p)) => format!("{w} {p}'"),
        _ => format!("{f:.2}'"),
    }
}

fn family_name(f: Family) -> &'static str {
    match f {
        Family::Principal => "Principal",
        Family::Flute => "Flute",
        Family::String => "String",
        Family::Celeste => "Celeste",
        Family::Mutation => "Mutation",
        Family::Mixture => "Mixture",
        Family::Reed => "Reed",
        Family::VoxHumana => "Vox humana",
        Family::Unknown => "-",
    }
}

fn facts(ui: &mut egui::Ui, skin: &Skin, info: &OrganInfo) {
    egui::Grid::new("organ-facts")
        .num_columns(2)
        .spacing([14.0, 6.0])
        .show(ui, |ui| {
            for (label, value) in [
                ("Builder", &info.builder),
                ("Built", &info.built),
                ("Place", &info.address),
                ("Recorded", &info.recorded),
                ("Notes", &info.comments),
            ] {
                if value.is_empty() {
                    continue;
                }
                ui.label(RichText::new(label).color(skin.muted));
                ui.add(egui::Label::new(RichText::new(value).color(skin.text)).wrap());
                ui.end_row();
            }
        });
}

fn stops(ui: &mut egui::Ui, app: &OrganCraftApp, skin: &Skin) {
    let Some(engine) = app.session.engine() else {
        return;
    };
    let view = arrange::view(engine);
    if view.stops.is_empty() {
        return;
    }
    ui.label(
        RichText::new(format!("Stops ({})", view.stops.len()))
            .size(19.0)
            .color(skin.accent),
    );
    // Top division first, pedal last, as a stop list is printed.
    let mut order: Vec<usize> = (0..view.manuals.len()).collect();
    order.sort_by_key(|m| (view.manuals[*m].1, std::cmp::Reverse(*m)));
    for m in order {
        let mine: Vec<&(String, usize, bool)> = view.stops.iter().filter(|s| s.1 == m).collect();
        if mine.is_empty() {
            continue;
        }
        ui.add_space(6.0);
        ui.label(
            RichText::new(&view.manuals[m].0)
                .strong()
                .size(16.0)
                .color(skin.text),
        );
        egui::Grid::new(format!("stops-{m}"))
            .num_columns(3)
            .striped(true)
            .spacing([18.0, 3.0])
            .show(ui, |ui| {
                for (label, _, on) in mine {
                    let name = if *on {
                        RichText::new(label).color(skin.accent).strong()
                    } else {
                        RichText::new(label).color(skin.text)
                    };
                    ui.label(name);
                    ui.label(
                        RichText::new(arrange::footage(label).map(feet).unwrap_or_default())
                            .color(skin.text),
                    );
                    ui.label(RichText::new(family_name(arrange::family(label))).color(skin.muted));
                    ui.end_row();
                }
            });
    }
    note(
        ui,
        skin,
        "Drawn stops are in gold. Family and pitch are read from the stop names.",
    );
}

pub(crate) fn organ_page(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let spec = app.session.last_load().map(|l| l.0.clone());
    if spec != app.organ_page.spec {
        let st = &mut app.organ_page;
        st.spec.clone_from(&spec);
        st.loaded = None;
        st.textures.clear();
        st.selected = 0;
        st.error = None;
        st.task = spec.map(|s| Task::spawn(ui.ctx(), move || load(s)));
    }
    if let Some(r) = app.organ_page.task.as_ref().and_then(Task::poll) {
        app.organ_page.task = None;
        match r {
            Ok(l) => app.organ_page.loaded = Some(l),
            Err(e) => app.organ_page.error = Some(e),
        }
    }
    if app.organ_page.spec.is_none() {
        ui.label(RichText::new("Organ").size(26.0).color(skin.text));
        note(
            ui,
            skin,
            "Load an organ (Library, F3): its pictures, stop list and history show here.",
        );
        return;
    }
    if let Some(e) = &app.organ_page.error {
        ui.colored_label(crate::shell::ERROR, e);
        return;
    }
    if app.organ_page.loaded.is_none() {
        ui.horizontal(|ui| {
            ui.spinner();
            note(ui, skin, "Reading the organ's pictures and notes...");
        });
        return;
    }
    // Textures on first show.
    let ctx = ui.ctx().clone();
    let st = &mut app.organ_page;
    if let Some(l) = &mut st.loaded {
        if st.textures.is_empty() && !l.images.is_empty() {
            st.textures = l
                .images
                .iter_mut()
                .enumerate()
                .map(|(i, img)| {
                    img.take().map(|im| {
                        ctx.load_texture(
                            format!("organ-picture-{i}"),
                            im,
                            egui::TextureOptions::LINEAR,
                        )
                    })
                })
                .collect();
        }
    }
    let Some(l) = app.organ_page.loaded.as_ref() else {
        return;
    };
    let info = l.info.clone();
    let textures = app.organ_page.textures.clone();
    let mut selected = app
        .organ_page
        .selected
        .min(textures.len().saturating_sub(1));
    egui::ScrollArea::vertical()
        .id_salt("organ-page")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            ui.label(RichText::new(&info.name).size(26.0).color(skin.text));
            let wide = ui.available_width() >= 700.0;
            let picture_w = if wide {
                (ui.available_width() * 0.5).min(620.0)
            } else {
                ui.available_width()
            };
            let pictures = |ui: &mut egui::Ui, selected: &mut usize| {
                ui.vertical(|ui| {
                    ui.set_width(picture_w);
                    if let Some(Some(t)) = textures.get(*selected) {
                        let size = t.size_vec2();
                        let scale = (picture_w / size.x).min(460.0 / size.y).min(1.0);
                        ui.add(egui::Image::new((t.id(), size * scale)).corner_radius(4.0));
                        if let Some(p) = info.pictures.get(*selected) {
                            note(ui, skin, &p.caption);
                        }
                    } else if info.pictures.is_empty() {
                        note(ui, skin, "This sample set comes without pictures.");
                    }
                    ui.horizontal_wrapped(|ui| {
                        for (i, t) in textures.iter().enumerate() {
                            let Some(t) = t else { continue };
                            let size = t.size_vec2();
                            let thumb = size * (72.0 / size.y);
                            let caption = info.pictures.get(i).map_or("", |p| p.caption.as_str());
                            let r = ui
                                .add(
                                    egui::Image::new((t.id(), thumb))
                                        .corner_radius(3.0)
                                        .sense(egui::Sense::click()),
                                )
                                .on_hover_text(caption);
                            if i == *selected {
                                ui.painter().rect_stroke(
                                    r.rect.expand(2.0),
                                    3.0,
                                    egui::Stroke::new(2.0, skin.accent),
                                    egui::StrokeKind::Outside,
                                );
                            }
                            if r.clicked() {
                                *selected = i;
                            }
                        }
                    });
                });
            };
            if wide {
                ui.horizontal_top(|ui| {
                    pictures(ui, &mut selected);
                    ui.add_space(18.0);
                    ui.vertical(|ui| {
                        facts(ui, skin, &info);
                        ui.add_space(10.0);
                        stops(ui, app, skin);
                    });
                });
            } else {
                pictures(ui, &mut selected);
                ui.add_space(8.0);
                facts(ui, skin, &info);
                ui.add_space(10.0);
                stops(ui, app, skin);
            }
            if !info.history.is_empty() {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("About this organ")
                        .size(19.0)
                        .color(skin.accent),
                );
                if let Some(page) = &info.info_page {
                    note(
                        ui,
                        skin,
                        &format!("From the sample set's own notes ({page})."),
                    );
                }
                ui.add_space(4.0);
                for p in &info.history {
                    if p.heading {
                        ui.label(RichText::new(&p.text).size(17.0).strong().color(skin.text));
                    } else {
                        ui.add(
                            egui::Label::new(RichText::new(&p.text).size(15.0).color(skin.text))
                                .wrap(),
                        );
                    }
                    ui.add_space(4.0);
                }
            }
            voicing_section(ui, app, skin);
            ui.add_space(Vec2::splat(12.0).y);
        });
    app.organ_page.selected = selected;
}

fn voicing_section(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let list = app
        .session
        .engine()
        .map(|e| e.voicing_list())
        .unwrap_or_default();
    if list.is_empty() {
        return;
    }
    ui.add_space(12.0);
    egui::CollapsingHeader::new(
        RichText::new("Voicing (per stop)")
            .size(18.0)
            .color(skin.accent),
    )
    .default_open(false)
    .show(ui, |ui| {
        ui.horizontal(|ui| {
            note(
                ui,
                skin,
                "Live gain (dB), fine tuning (cents), stereo pan, and high-shelf brightness (dB) per stop. Saved automatically per organ.",
            );
            if ui.button("Reset all").clicked() {
                app.exec("voicing.reset", &serde_json::json!({}));
            }
        });
        ui.add_space(6.0);
        egui::Grid::new("organ-voicing-grid")
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for h in ["Stop", "Gain (dB)", "Tuning (ct)", "Pan", "Bright (dB)", ""] {
                    ui.label(RichText::new(h).color(skin.accent));
                }
                ui.end_row();
                for (idx, _group, label, v) in list {
                    ui.label(RichText::new(&label).color(skin.text));
                    let mut g = v.gain_db;
                    let mut t = v.tuning_cents;
                    let mut p = v.pan;
                    let mut b = v.brightness_db;
                    let g_ch = ui
                        .add(
                            egui::DragValue::new(&mut g)
                                .range(-24.0..=12.0)
                                .speed(0.2)
                                .suffix(" dB"),
                        )
                        .changed();
                    let t_ch = ui
                        .add(
                            egui::DragValue::new(&mut t)
                                .range(-100.0..=100.0)
                                .speed(0.5)
                                .suffix(" ct"),
                        )
                        .changed();
                    let p_ch = ui
                        .add(egui::DragValue::new(&mut p).range(-1.0..=1.0).speed(0.02))
                        .changed();
                    let b_ch = ui
                        .add(
                            egui::DragValue::new(&mut b)
                                .range(-12.0..=12.0)
                                .speed(0.2)
                                .suffix(" dB"),
                        )
                        .changed();
                    if g_ch || t_ch || p_ch || b_ch {
                        app.exec(
                            "voicing.set",
                            &serde_json::json!({
                                "index": idx,
                                "gain_db": f64::from(g),
                                "tuning_cents": f64::from(t),
                                "pan": f64::from(p),
                                "brightness_db": f64::from(b),
                            }),
                        );
                    }
                    if ui
                        .add_enabled(!v.is_neutral(), egui::Button::new("Reset"))
                        .clicked()
                    {
                        app.exec("voicing.reset", &serde_json::json!({ "index": idx }));
                    }
                    ui.end_row();
                }
            });
    });

    rank_load_section(ui, skin, app);
}

fn rank_load_section(ui: &mut egui::Ui, skin: &Skin, app: &mut OrganCraftApp) {
    let ranks = app
        .session
        .engine()
        .map(|e| e.rank_load_status())
        .unwrap_or_default();
    if ranks.is_empty() {
        return;
    }
    let organ_id = app
        .report
        .as_ref()
        .map(|r| {
            if r.church_name.is_empty() {
                r.path
                    .file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("organ")
                    .to_owned()
            } else {
                r.church_name.clone()
            }
        })
        .unwrap_or_else(|| "organ".to_owned());
    let excluded = organcraft_core::engine::load_rank_exclusions(&organ_id);
    let pending = ranks
        .iter()
        .any(|(_, _, group, _, loaded, _)| *loaded == excluded.contains(group));
    ui.add_space(12.0);
    egui::CollapsingHeader::new(
        RichText::new("Selective rank loading (RAM)")
            .size(18.0)
            .color(skin.accent),
    )
    .default_open(false)
    .show(ui, |ui| {
        ui.horizontal(|ui| {
            note(
                ui,
                skin,
                "Uncheck stops to skip decoding their samples on the next load and save RAM.",
            );
            if pending {
                if let Some(path) = app.loaded_path.clone() {
                    if ui.button("Reload organ now").clicked() {
                        app.begin_load(&path);
                    }
                }
            }
        });
        ui.add_space(6.0);
        egui::Grid::new("organ-rank-load-grid")
            .striped(true)
            .spacing([12.0, 4.0])
            .show(ui, |ui| {
                for h in ["Load", "Manual", "Stop", "In RAM"] {
                    ui.label(RichText::new(h).color(skin.accent));
                }
                ui.end_row();
                for (idx, manual, group, label, loaded, pipes) in ranks {
                    let mut want = !excluded.contains(&group);
                    if ui.checkbox(&mut want, "").changed() {
                        app.exec(
                            "ranks.set",
                            &serde_json::json!({ "index": idx, "load": want }),
                        );
                    }
                    ui.label(RichText::new(&manual).color(skin.muted));
                    ui.label(RichText::new(&label).color(skin.text));
                    let status = if loaded {
                        format!("{pipes} pipes")
                    } else {
                        "skipped".to_owned()
                    };
                    ui.label(RichText::new(status).color(skin.muted));
                    ui.end_row();
                }
            });
    });
}

#[cfg(test)]
mod tests {
    use super::feet;

    #[test]
    fn pitches_read_as_organists_write_them() {
        assert_eq!(feet(8.0), "8'");
        assert_eq!(feet(16.0), "16'");
        assert_eq!(feet(2.0 + 2.0 / 3.0), "2 2/3'");
        assert_eq!(feet(1.6), "1 3/5'");
        assert_eq!(feet(1.0 + 1.0 / 3.0), "1 1/3'");
    }
}
