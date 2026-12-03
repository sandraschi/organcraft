//! Headless tests of the window with `egui_kittest`: controls are found by their accessible
//! names and clicked, and the harness fails any control that has no name. No PNG is compared.

use super::*;
use crate::console::{console, knob_lines};
use egui_kittest::kittest::{By, Queryable};
use egui_kittest::Harness;

/// A small two-manual organ with pedal, one coupler, one tremulant and one enclosure.
fn demo() -> Snapshot {
    Snapshot {
        stops: vec![
            ("Subbas 16".into(), 0, false),
            ("Principal 8".into(), 1, true),
            ("Voix Celeste 8 (treble)".into(), 2, false),
        ],
        manuals: vec![
            ("Pedal".into(), true, 36, 30),
            ("Great".into(), false, 36, 56),
            ("Swell".into(), false, 36, 56),
        ],
        couplers: vec![("II/I".into(), false)],
        tremulants: vec![("Tremulant".into(), false)],
        enclosures: vec![("Swell".into(), 1.0)],
        keys_down: vec![vec![36], vec![60, 64], vec![]],
    }
}

fn console_harness(skin: usize) -> Harness<'static, Vec<Act>> {
    let snap = demo();
    Harness::builder()
        .with_size(Vec2::new(1500.0, 900.0))
        .build_ui_state(
            move |ui, acts: &mut Vec<Act>| {
                console(ui, &SKINS[skin], &snap, acts);
            },
            Vec::new(),
        )
}

#[test]
fn console_draws_in_every_skin_with_named_knobs_and_keyboards() {
    for skin in 0..SKINS.len() {
        let mut h = console_harness(skin);
        h.run();
        for label in ["Subbas 16", "Principal 8", "Voix Celeste 8 (treble)"] {
            h.get_by_label(label);
        }
        h.get_by_label("GREAT");
        h.get_by_label("Pedal  -  MIDI channel 4");
        h.get_by_label("Great  -  MIDI channel 1");
        h.get_by_label("Swell  -  MIDI channel 2");
        assert!(h.state().is_empty(), "drawing alone must not act");
    }
}

#[test]
fn clicking_knobs_and_buttons_asks_for_the_matching_action() {
    let mut h = console_harness(0);
    h.run();
    h.get_by_label("Subbas 16").click();
    h.run();
    h.get_by_label("Principal 8").click();
    h.run();
    h.get_by_label("Coupler II/I").click();
    h.run();
    h.get_by_label("Clear").click();
    h.run();
    h.get_by_label("Panic").click();
    h.run();
    assert_eq!(
        h.state(),
        &vec![
            Act::Stop(0, true),
            Act::Stop(1, false),
            Act::Coupler(0, true),
            Act::AllStops(false),
            Act::Panic,
        ]
    );
}

#[test]
fn knob_faces_split_long_names_and_footages() {
    assert_eq!(knob_lines("Principal 8"), ["Principal", "8"]);
    assert_eq!(
        knob_lines("Voix Celeste 8 (treble)"),
        ["Voix", "Celeste", "8", "treble"]
    );
    assert_eq!(knob_lines("Tutti"), ["Tutti"]);
}

#[test]
fn smoke_check_passes() {
    assert!(smoke());
}

fn app_harness() -> Harness<'static, OrganCraftApp> {
    Harness::builder()
        .with_size(Vec2::new(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut OrganCraftApp| app.draw(ui),
            OrganCraftApp::headless(Settings::default()),
        )
}

#[test]
fn the_window_has_the_eight_craft_menus_and_every_page_draws() {
    let mut h = app_harness();
    h.run();
    for menu in actions::MENUS {
        h.get_by_label(menu);
    }
    for (page, label, _) in Page::ALL {
        h.state_mut().page = page;
        h.run();
        // The tab bar names every page; the page itself drew without a missing-name failure.
        assert!(
            h.query_all_by_label(label).next().is_some(),
            "{label} not shown"
        );
    }
    h.state_mut().page = Page::Settings;
    for i in 0..pages::SECTIONS.len() {
        h.state_mut().settings_section = i;
        h.run();
    }
}

#[test]
fn the_help_menu_has_the_standard_items() {
    let mut h = app_harness();
    h.run();
    h.get_by_label("Help").click();
    h.run();
    for item in [
        "Command Palette...",
        "Keyboard Shortcuts...",
        "Getting Started...",
        "Usage (GUI, CLI & MCP)...",
        "Tips & Tricks...",
        "Common Pitfalls & Safety...",
        "Planned Extensions...",
        "Licenses & Notices...",
        "About OrganCraft",
    ] {
        // Items with a shortcut are named with it, for example "Command Palette... Ctrl+K".
        assert!(
            h.query_all(By::new().label_contains(item)).next().is_some(),
            "Help menu has no {item}"
        );
    }
    h.query_all(By::new().label_contains("Licenses & Notices..."))
        .next()
        .unwrap()
        .click();
    // The 500-row notices grid needs several layout passes to settle.
    h.run_steps(10);
    assert_eq!(h.state().dialog, Some(Dialog::Licenses));
    h.get_by_label(
        "| wavicle | 0.2.0 | MPL-2.0 |"
            .split('|')
            .nth(1)
            .unwrap()
            .trim(),
    );
}

#[test]
fn shortcuts_switch_pages_and_toggle_the_tab_bar() {
    let mut h = app_harness();
    h.run();
    h.key_press(egui::Key::F3);
    h.run();
    assert_eq!(h.state().page, Page::Library);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::Comma);
    h.run();
    assert_eq!(h.state().page, Page::Settings);
    h.key_press(egui::Key::F1);
    h.run();
    assert_eq!(h.state().dialog, Some(Dialog::Shortcuts));
    h.key_press(egui::Key::Escape);
    h.run();
    assert_eq!(h.state().dialog, None);
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::B);
    h.run();
    assert!(!h.state().settings.tab_bar);
}

#[test]
fn the_command_palette_finds_and_runs_an_action() {
    let mut h = app_harness();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::K);
    h.run();
    assert_eq!(h.state().dialog, Some(Dialog::Palette));
    h.state_mut().palette_query = "window midi".to_owned();
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    h.run();
    assert_eq!(h.state().dialog, None);
    assert_eq!(h.state().page, Page::Midi);
}

#[test]
fn organ_actions_refuse_without_an_organ() {
    let mut h = app_harness();
    h.run();
    h.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::T);
    h.run();
    assert!(h
        .state()
        .error
        .as_deref()
        .is_some_and(|e| e.contains("Load an organ")));
}

#[test]
fn old_settings_files_still_load() {
    let old: Settings =
        serde_json::from_str(r#"{"skin": 2, "master": 0.4, "last_organ": "C:\\x.organ"}"#).unwrap();
    assert_eq!(old.skin, 2);
    assert!(old.tab_bar);
    assert_eq!(old.status_bar, StatusBar::Bottom);
}

/// Fonts have no glyphs for symbols such as check marks, arrows or suns; they draw as empty
/// boxes. Source and help text stay ASCII plus Latin-1 letters and a few safe signs.
#[test]
fn no_glyphs_outside_the_safe_set() {
    let files = [
        ("main.rs", include_str!("main.rs")),
        ("actions.rs", include_str!("actions.rs")),
        ("console.rs", include_str!("console.rs")),
        ("help.rs", include_str!("help.rs")),
        ("library.rs", include_str!("library.rs")),
        ("pages.rs", include_str!("pages.rs")),
        ("shell.rs", include_str!("shell.rs")),
        ("skins.rs", include_str!("skins.rs")),
        ("HELP.md", help::HELP_MD),
        ("THIRD_PARTY.md", help::THIRD_PARTY_MD),
    ];
    let safe = |c: char| {
        c.is_ascii()
            || matches!(c, '\u{00B0}' | '\u{00D7}' | '\u{00B7}' | '\u{2026}')
            || ('\u{00C0}'..='\u{00FF}').contains(&c)
    };
    for (name, text) in files {
        for (n, line) in text.lines().enumerate() {
            if let Some(c) = line.chars().find(|c| !safe(*c)) {
                panic!("{name}:{}: {c:?} (U+{:04X}) has no glyph", n + 1, c as u32);
            }
        }
    }
}

/// Renders views to PNG files for looking at them by eye. Run with
/// `ORGANCRAFT_SHOT_DIR=<folder> cargo test -p organcraft-app shots -- --ignored`.
#[test]
#[ignore = "writes PNG files; needs a GPU adapter"]
fn shots() {
    let Some(dir) = std::env::var_os("ORGANCRAFT_SHOT_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    for (n, skin) in SKINS.iter().enumerate() {
        let snap = demo();
        let mut h = Harness::builder()
            .with_size(Vec2::new(1500.0, 760.0))
            .wgpu()
            .build_ui_state(
                move |ui, acts: &mut Vec<Act>| {
                    console(ui, skin, &snap, acts);
                },
                Vec::new(),
            );
        h.run();
        let img = h.render().expect("render");
        img.save(dir.join(format!("console_skin{n}.png")))
            .expect("save");
    }
}

#[test]
fn the_welcome_walks_through_its_steps_and_finishes_once() {
    let mut app = OrganCraftApp::headless(Settings::default());
    app.onboard.start();
    let mut h = Harness::builder()
        .with_size(Vec2::new(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut OrganCraftApp| {
                let skin = *app.skin();
                let mut acts = Vec::new();
                crate::onboard::wizard(ui, app, &skin, &mut acts);
            },
            app,
        );
    h.run();
    h.get_by_label("Welcome to OrganCraft");
    h.get_by_label("Set up OrganCraft").click();
    h.run();
    h.get_by_label("Your organs");
    h.get_by_label("Next").click();
    h.run();
    h.get_by_label("Sound and keyboards");
    h.get_by_label("Next").click();
    h.run();
    h.get_by_label("The assistant");
    h.get_by_label("Back").click();
    h.run();
    h.get_by_label("Sound and keyboards");
    h.get_by_label("Next").click();
    h.run();
    h.get_by_label("Next").click();
    h.run();
    h.get_by_label("A quick tour");
    assert!(!h.state().settings.onboarded);
    h.get_by_label("Start playing").click();
    h.run();
    assert!(!h.state().onboard.open);
    assert!(h.state().settings.onboarded);
    assert_eq!(
        h.state().page,
        Page::Library,
        "no organ loaded: the Library comes next"
    );
}
