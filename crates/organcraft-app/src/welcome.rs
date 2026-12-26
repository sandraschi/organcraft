//! The welcome screen, on the craft 3-3-1 pattern: one line that says what OrganCraft is, three
//! cards that each do one thing, three pills that report what was found just now.
//!
//! It opens at start until its checkbox is cleared; Help > Welcome Screen brings it back. The
//! step-by-step setup (`onboard.rs`) is behind the second card and Help > Setup.

use crate::skins::Skin;
use crate::{OrganCraftApp, Page};
use eframe::egui::{self, Color32, Pos2, RichText, Stroke, Vec2};
use serde_json::json;

/// The piece the third card plays: built in, so nothing is downloaded.
const FIRST_PIECE: &str = "air_bwv1068";
const WIDTH: f32 = 780.0;
/// Below this the three cards stand under each other.
const NARROW: f32 = 600.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pick {
    Console,
    Organs,
    Piece,
    Help,
    Close,
}

/// What a pill says, and whether the thing is there.
type Pill = (String, bool);

fn plural(n: usize, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

/// Sound, MIDI and organs, from the state of this moment.
fn readiness(app: &OrganCraftApp) -> [Pill; 3] {
    let status = app.status.as_ref();
    let sound = match status {
        Some(s) => match s.sound_problem {
            Some(_) => ("Sound: stopped, see the status bar".to_owned(), false),
            None => (format!("Sound: {}", s.audio_device), true),
        },
        None => ("Sound: no output found".to_owned(), false),
    };
    let open = status.map_or(0, |s| s.midi_ports.iter().filter(|p| p.open).count());
    let midi = if open > 0 {
        (format!("MIDI: {} open", plural(open, "input")), true)
    } else {
        (
            "MIDI: no keyboard found, the mouse works too".to_owned(),
            false,
        )
    };
    let organs = if app.library.is_empty() {
        ("Organs: none installed yet".to_owned(), false)
    } else {
        (
            format!("Organs: {} found", plural(app.library.len(), "organ")),
            true,
        )
    };
    [sound, midi, organs]
}

/// Draw the screen when it is open and do what was picked.
pub(crate) fn show(app: &mut OrganCraftApp, ctx: &egui::Context, skin: &Skin) {
    if !app.welcome_open {
        return;
    }
    let mut pick = None;
    let mut on_startup = app.settings.show_welcome;
    let screen = ctx.content_rect();
    let width = WIDTH.min(screen.width() - 80.0);
    let modal = egui::Modal::new(egui::Id::unique("welcome"))
        .backdrop_color(Color32::from_black_alpha(if skin.dark { 170 } else { 110 }))
        .frame(
            egui::Frame::new()
                .corner_radius(10.0)
                .fill(skin.bg)
                .stroke(Stroke::new(1.2, skin.accent))
                .inner_margin(egui::Margin::same(24)),
        )
        .show(ctx, |ui| {
            ui.set_width(width);
            egui::ScrollArea::vertical()
                .max_height(screen.height() - 90.0)
                // As tall as its content where the window allows it, not as the first frame.
                .min_scrolled_height(screen.height() - 90.0)
                .show(ui, |ui| {
                    identity(ui, skin);
                    ui.add_space(16.0);
                    cards(ui, app, skin, width, &mut pick);
                    ui.add_space(16.0);
                    ui.horizontal_wrapped(|ui| {
                        for (text, there) in readiness(app) {
                            pill(ui, skin, &text, there);
                        }
                    });
                    ui.add_space(12.0);
                    ui.separator();
                    ui.horizontal_wrapped(|ui| {
                        ui.checkbox(&mut on_startup, "Show this welcome screen on startup");
                        ui.add_space(12.0);
                        if ui.button("Help").clicked() {
                            pick = Some(Pick::Help);
                        }
                        if ui
                            .button(RichText::new("Enter OrganCraft").strong())
                            .clicked()
                        {
                            pick = Some(Pick::Close);
                        }
                    });
                });
        });
    if modal.should_close() {
        pick = pick.or(Some(Pick::Close));
    }
    if on_startup != app.settings.show_welcome {
        app.settings.show_welcome = on_startup;
        app.save_settings();
    }
    if let Some(pick) = pick {
        app.welcome_open = false;
        act(app, pick);
    }
}

fn act(app: &mut OrganCraftApp, pick: Pick) {
    match pick {
        Pick::Close => {}
        Pick::Help => app.page = Page::Help,
        Pick::Console => app.page = Page::Console,
        Pick::Organs => {
            app.page = Page::Library;
            if app.library.is_empty() {
                app.onboard.start();
                app.onboard.step = 1;
            }
        }
        Pick::Piece => {
            app.page = Page::Console;
            if let Some(v) = app.exec("melody.play", &json!({ "id": FIRST_PIECE })) {
                app.music.last_play = Some(v);
            }
        }
    }
}

fn identity(ui: &mut egui::Ui, skin: &Skin) {
    ui.horizontal(|ui| {
        emblem(ui, skin);
        ui.add_space(12.0);
        ui.vertical(|ui| {
            ui.label(
                RichText::new(format!("OrganCraft {}", env!("CARGO_PKG_VERSION")))
                    .size(26.0)
                    .color(skin.text),
            );
            ui.label(
                RichText::new(
                    "A pipe organ on your computer: play recorded organs from a MIDI keyboard, the mouse or a music file.",
                )
                .size(15.0)
                .color(skin.muted),
            );
        });
    });
}

fn cards(ui: &mut egui::Ui, app: &OrganCraftApp, skin: &Skin, width: f32, pick: &mut Option<Pick>) {
    let none = app.library.is_empty();
    let cards = [
        (
            "Play the organ",
            if none {
                "Click the keys or play a MIDI keyboard. Without a pipe organ you hear the built-in tonewheel organ."
            } else {
                "Draw stops, click the keys or play a MIDI keyboard."
            },
            "Open the console",
            Pick::Console,
        ),
        (
            if none { "Get a pipe organ" } else { "Choose an organ" },
            if none {
                "Two free recorded organs install with one click (643 MB and 1 GB), or add your own GrandOrgue sample set."
            } else {
                "Load one of the organs found on this computer. A large one takes several GB of memory."
            },
            if none { "Set up organs" } else { "Open the library" },
            Pick::Organs,
        ),
        (
            "Hear a piece",
            "Bach's Air, played by the organ you have now. 185 free organ scores are on the Music page (each is downloaded when you first play it).",
            "Play Bach's Air",
            Pick::Piece,
        ),
    ];
    let mut draw = |ui: &mut egui::Ui, (title, text, button, on_click)| {
        egui::Frame::group(ui.style())
            .fill(skin.band)
            .stroke(Stroke::new(1.0, skin.muted))
            .inner_margin(egui::Margin::same(12))
            .show(ui, |ui| {
                ui.with_layout(egui::Layout::top_down(egui::Align::LEFT), |ui| {
                    ui.set_min_width(ui.available_width());
                    if width >= NARROW {
                        ui.set_min_height(165.0);
                    }
                    ui.label(RichText::new(title).size(18.0).strong().color(skin.text));
                    ui.add_space(4.0);
                    ui.label(RichText::new(text).size(14.0).color(skin.text));
                    ui.add_space(8.0);
                    if ui.button(RichText::new(button).size(15.0)).clicked() {
                        *pick = Some(on_click);
                    }
                });
            });
    };
    if width >= NARROW {
        ui.columns(3, |cols| {
            for (col, card) in cols.iter_mut().zip(cards) {
                draw(col, card);
            }
        });
    } else {
        for card in cards {
            draw(ui, card);
            ui.add_space(6.0);
        }
    }
}

fn pill(ui: &mut egui::Ui, skin: &Skin, text: &str, there: bool) {
    egui::Frame::new()
        .fill(skin.band)
        .stroke(Stroke::new(
            1.5,
            if there { skin.accent } else { skin.error },
        ))
        .corner_radius(10.0)
        .inner_margin(egui::Margin::symmetric(10, 4))
        .show(ui, |ui| {
            let color = if there { skin.text } else { skin.error };
            ui.label(RichText::new(text).size(13.0).color(color));
        });
}

/// Seven organ pipes, the tallest in the middle, drawn as shapes.
fn emblem(ui: &mut egui::Ui, skin: &Skin) {
    let (rect, _) = ui.allocate_exact_size(Vec2::splat(64.0), egui::Sense::hover());
    let p = ui.painter_at(rect);
    p.rect_filled(rect, 10.0, skin.band);
    let inner = rect.shrink(9.0);
    let step = inner.width() / 7.0;
    for (i, h) in [0.55f32, 0.7, 0.85, 1.0, 0.85, 0.7, 0.55]
        .into_iter()
        .enumerate()
    {
        let x = inner.left() + step * i as f32;
        let pipe = egui::Rect::from_min_max(
            Pos2::new(x + 0.8, inner.bottom() - inner.height() * h),
            Pos2::new(x + step - 0.8, inner.bottom()),
        );
        p.rect_filled(pipe, 1.5, skin.accent);
        // The mouth of the pipe.
        let y = inner.bottom() - 10.0;
        p.line_segment(
            [
                Pos2::new(pipe.left() + 1.0, y),
                Pos2::new(pipe.right() - 1.0, y),
            ],
            Stroke::new(2.0, skin.band),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::app_harness;
    use crate::{Settings, SKINS};
    use eframe::egui::Key;
    use egui_kittest::kittest::Queryable;
    use egui_kittest::Harness;

    fn opened() -> Harness<'static, OrganCraftApp> {
        let mut h = app_harness();
        h.state_mut().welcome_open = true;
        h.run();
        h
    }

    #[test]
    fn it_says_what_is_missing_and_leads_to_the_organs() {
        let mut h = opened();
        for text in [
            "Sound: no output found",
            "MIDI: no keyboard found, the mouse works too",
            "Organs: none installed yet",
        ] {
            h.get_by_label(text);
        }
        h.get_by_label("Set up organs").click();
        h.run();
        assert!(!h.state().welcome_open);
        assert!(h.state().onboard.open);
        h.get_by_label("Your organs");
    }

    #[test]
    fn the_piece_card_says_why_it_cannot_play() {
        let mut h = opened();
        h.get_by_label("Play Bach's Air").click();
        h.run();
        assert!(!h.state().welcome_open);
        assert!(h.state().error.is_some(), "no engine here");
    }

    #[test]
    fn escape_closes_it_and_the_checkbox_is_remembered() {
        let mut h = opened();
        h.get_by_label("Show this welcome screen on startup")
            .click();
        h.run();
        assert!(h.state().welcome_open, "the checkbox does not close it");
        assert!(!h.state().settings.show_welcome);
        h.key_press(Key::Escape);
        h.run();
        assert!(!h.state().welcome_open);
        let old: Settings = serde_json::from_str("{}").unwrap();
        assert!(old.show_welcome, "shown until it is switched off");
    }

    #[test]
    fn every_button_can_be_reached_in_a_small_window() {
        let mut app = OrganCraftApp::headless(Settings::default());
        app.welcome_open = true;
        let mut h = Harness::builder()
            .with_size(Vec2::new(500.0, 360.0))
            .build_ui_state(|ui, app: &mut OrganCraftApp| app.draw(ui), app);
        h.run();
        h.get_by_label("Enter OrganCraft").scroll_to_me();
        h.run();
        let button = h.get_by_label("Enter OrganCraft").rect();
        assert!(h.ctx.content_rect().contains_rect(button), "{button:?}");
        h.get_by_label("Enter OrganCraft").click();
        h.run();
        assert!(!h.state().welcome_open);
    }

    #[test]
    fn its_text_is_readable_in_every_skin() {
        for s in SKINS {
            for (text, ground) in [
                (s.text, s.bg),
                (s.muted, s.bg),
                (s.text, s.band),
                (s.error, s.band),
            ] {
                let c = crate::skins::contrast(text, ground);
                assert!(c >= 4.5, "{}: {c}", s.name);
            }
        }
    }
}
