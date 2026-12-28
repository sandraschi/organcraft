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
        ..Snapshot::default()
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
fn a_general_from_the_organ_definition_says_its_name_on_hover() {
    let mut snap = demo();
    snap.generals_set = vec![0];
    snap.general_names.insert(0, "Full Organ".into());
    let mut h = Harness::builder()
        .with_size(Vec2::new(1500.0, 900.0))
        .build_ui_state(
            move |ui, acts: &mut Vec<Act>| {
                console(ui, &SKINS[0], &snap, acts);
            },
            Vec::new(),
        );
    h.run();
    h.get_by_label("G1*").hover();
    h.run_steps(30);
    h.get_by_label("Recall General 1: \"Full Organ\" from the organ definition");
}

#[test]
fn generals_above_ten_and_divisional_pistons_emit_actions() {
    let mut snap = demo();
    snap.generals_set = vec![0, 11];
    snap.divisionals_set.insert(1, vec![0, 2]);
    let mut h = Harness::builder()
        .with_size(Vec2::new(1500.0, 900.0))
        .build_ui_state(
            move |ui, acts: &mut Vec<Act>| {
                console(ui, &SKINS[0], &snap, acts);
            },
            Vec::new(),
        );
    h.run();
    h.get_by_label("G12*").click();
    h.run();
    h.get_by_label("Great D1*").click();
    h.run();
    assert_eq!(
        h.state(),
        &vec![Act::GeneralPiston(11), Act::DivisionalPiston(1, 0)]
    );
}

#[test]
fn restoring_the_organs_combinations_asks_first() {
    let mut h = app_harness();
    h.state_mut().dialog = Some(Dialog::RestoreCombinations);
    h.run();
    h.get_by_label("Cancel").click();
    h.run();
    assert_eq!(h.state().dialog, None);
    assert!(h.state().error.is_none(), "cancel runs nothing");

    h.state_mut().dialog = Some(Dialog::RestoreCombinations);
    h.run();
    h.get_by_label("Restore").click();
    h.run();
    assert_eq!(h.state().dialog, None);
    // No organ here, so the command it ran says so.
    let error = h.state().error.clone().unwrap_or_default();
    assert!(error.contains("organ.load"), "{error}");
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

pub(crate) fn app_harness() -> Harness<'static, OrganCraftApp> {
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
fn the_sample_set_page_shows_the_ledger_as_a_board_and_runs_commands() {
    let dir = std::env::temp_dir().join(format!("organcraft-setpage-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ledger = dir.join("set.json");
    let _ = std::fs::remove_file(&ledger);
    let mut s = Session::new();
    s.execute(
        "sampleset.create",
        &json!({ "ledger": ledger, "organ": "Test church" }),
    )
    .unwrap();
    s.execute(
        "sampleset.add",
        &json!({ "ledger": ledger, "rank": "Principal 8'", "first_note": 36, "last_note": 67 }),
    )
    .unwrap();
    let settings = Settings {
        last_ledger: Some(ledger.clone()),
        ..Settings::default()
    };
    let mut h = Harness::builder()
        .with_size(Vec2::new(1400.0, 900.0))
        .build_ui_state(
            |ui, app: &mut OrganCraftApp| app.draw(ui),
            OrganCraftApp::headless(settings),
        );
    h.state_mut().page = Page::SampleSet;
    h.run_steps(4);
    // The board paints its columns and cards; it records where it drew each one.
    use craft_kanban::kanban;
    for stage in organcraft_capture::ledger::Stage::ALL {
        assert!(
            kanban::cell_rect(&h.ctx, "sampleset-board", stage.id(), "").is_some(),
            "no {} column",
            stage.title()
        );
    }
    assert!(kanban::card_rect(&h.ctx, "sampleset-board", "b1").is_some());
    // Plan a second block through the form: it goes through sampleset.add.
    for (field, text) in [
        ("Rank", "Gedackt 8'"),
        ("First note", "36"),
        ("Last note", "59"),
    ] {
        let by = || {
            By::new()
                .label(field)
                .role(egui::accesskit::Role::TextInput)
        };
        h.get(by()).focus();
        h.run();
        h.get(by()).type_text(text);
        h.run();
    }
    h.get_by_label("Add block").click();
    h.run_steps(3);
    let back = organcraft_capture::ledger::Ledger::load(&ledger).unwrap();
    assert_eq!(back.blocks.len(), 2, "{:?}", h.state().sampleset.message());
    assert_eq!(back.blocks[1].rank, "Gedackt 8'");
    let _ = std::fs::remove_dir_all(&dir);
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
        "Welcome Screen...",
        "Setup...",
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

/// Nothing here may start a real conversation: SpeechCraft may be running on this machine.
#[test]
fn the_voice_panel_draws_with_named_controls_and_the_talk_key_is_not_a_press_action() {
    let mut h = app_harness();
    h.state_mut().chat.open = true;
    h.run();
    for label in [
        "Talk with Johann Sebastian",
        "Talk only",
        "At the console",
        "Loudspeaker",
        "Headphones",
    ] {
        h.get_by_label(label);
    }
    h.key_press(egui::Key::F12);
    h.run();
    assert!(h.state().error.is_none(), "{:?}", h.state().error);
    assert!(h.state().session.voice().is_none());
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
        ("sampleset_page.rs", include_str!("sampleset_page.rs")),
        ("shell.rs", include_str!("shell.rs")),
        ("skins.rs", include_str!("skins.rs")),
        ("voice_panel.rs", include_str!("voice_panel.rs")),
        ("welcome.rs", include_str!("welcome.rs")),
        ("export.rs", include_str!("export.rs")),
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
    // The Sample Set page with an invented ledger, blocks in every stage.
    use organcraft_capture::ledger::{Ledger, Stage, Verdict};
    let ledger_path = dir.join("shot_sampleset.json");
    let mut l = Ledger::new("Mock church (invented example)");
    for (rank, div, first, last) in [
        ("Principal 8'", "Hauptwerk", 36, 96),
        ("Octave 4'", "Hauptwerk", 36, 96),
        ("Gedackt 8'", "Positiv", 36, 96),
        ("Trompete 8'", "Hauptwerk", 36, 96),
        ("Subbass 16'", "Pedal", 36, 65),
        ("Mixtur IV", "Hauptwerk", 36, 96),
        ("Vox humana 8'", "Positiv", 36, 96),
    ] {
        l.add_block(rank, div, first, last).unwrap();
    }
    for id in 1..=5 {
        l.log_take(id, &format!("takes/b{id}_a.wav")).unwrap();
    }
    l.judge(4, 0, Verdict::Retake, "tram at note 52").unwrap();
    l.move_to(1, Stage::Edited).unwrap();
    l.move_to(1, Stage::Reviewed).unwrap();
    l.move_to(1, Stage::InOdf).unwrap();
    l.move_to(2, Stage::Edited).unwrap();
    l.move_to(2, Stage::Reviewed).unwrap();
    l.move_to(3, Stage::Edited).unwrap();
    l.save(&ledger_path).unwrap();
    let settings = Settings {
        last_ledger: Some(ledger_path.clone()),
        ..Settings::default()
    };
    let mut h = Harness::builder()
        .with_size(Vec2::new(1600.0, 900.0))
        .wgpu()
        .build_ui_state(
            |ui, app: &mut OrganCraftApp| app.draw(ui),
            OrganCraftApp::headless(settings),
        );
    h.state_mut().page = Page::SampleSet;
    h.run_steps(4);
    let img = h.render().expect("render");
    img.save(dir.join("sampleset.png")).expect("save");
    let _ = std::fs::remove_file(&ledger_path);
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

#[test]
fn chat_replies_are_not_read_aloud_during_a_voice_conversation() {
    assert!(read_aloud(true, false, true, "Gern."));
    assert!(
        !read_aloud(true, true, true, "Gern."),
        "a typed reply must not talk over Johann Sebastian"
    );
    assert!(!read_aloud(false, false, true, "Gern."));
    assert!(!read_aloud(true, false, false, "Gern."));
    assert!(!read_aloud(true, false, true, "  "));
}

#[test]
fn the_midi_page_has_a_monitor_that_pauses_and_clears_its_own_view() {
    let mut h = app_harness();
    h.state_mut().page = Page::Midi;
    let row = |reading: &str| midi_monitor::Row {
        port: "Keys".into(),
        channel: "1".into(),
        event: "Note On".into(),
        data: "60 90".into(),
        reading: reading.into(),
    };
    h.state_mut()
        .monitor
        .take(vec![row("first played"), row("then played")], 2);
    h.run();
    assert_eq!(h.state().monitor.rows[0].reading, "then played");
    h.get_by_label("then played");
    h.get_by_label("Pause").click();
    h.run();
    assert!(h.state().monitor.paused);
    h.get_by_label("Resume");
    h.get_by_label("Clear").click();
    h.run();
    assert!(h.query_by_label("then played").is_none());
}

#[test]
fn an_added_channel_route_changes_nothing_until_it_has_a_destination() {
    use organcraft_core::midi_input::{InputRoutes, Route};
    let mut routes = InputRoutes::default();
    routes.set("Keys", Some(2), Route::Manual("Swell".into()));
    let mut h = Harness::builder()
        .with_size(Vec2::new(900.0, 600.0))
        .build_ui_state(
            move |ui, state: &mut (Option<(usize, u8)>, Vec<midi_monitor::Pick>)| {
                let picks = midi_monitor::routing(
                    ui,
                    &SKINS[0],
                    &["Keys".to_owned()],
                    &routes,
                    &["Great".to_owned(), "Swell".to_owned()],
                    &mut state.0,
                );
                state.1.extend(picks);
            },
            (None, Vec::new()),
        );
    h.run();
    h.get_by_label("Channel 3 goes to");
    h.get_by_label("Add channel route").click();
    h.run();
    h.get_by_label("New route: channel");
    assert_eq!(h.state().0, Some((0, 1)));
    assert!(h.state().1.is_empty());
}

#[test]
fn the_status_bar_says_which_midi_input_came_or_went() {
    let text = midi_monitor::notice(&["New Keys".into()], &["Old Pedals".into()]).unwrap();
    assert_eq!(
        text,
        "MIDI input connected: New Keys; MIDI input disconnected: Old Pedals"
    );
    let mut h = app_harness();
    h.state_mut().midi_notice = Some((text.clone(), Instant::now()));
    h.run();
    h.get_by_label(&text);
}

#[cfg(windows)]
fn golden_wgpu_setup() -> eframe::egui_wgpu::WgpuSetup {
    use eframe::egui_wgpu::{wgpu, WgpuSetup, WgpuSetupCreateNew};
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

fn skin_golden_harness(
    size: Vec2,
    skin_idx: usize,
    draw: impl FnMut(&mut egui::Ui, &skins::Skin) + 'static,
) -> Harness<'static, ()> {
    let mut draw = draw;
    let skin = &SKINS[skin_idx];
    let builder = Harness::builder()
        .with_size(size)
        .with_pixels_per_point(1.0);
    #[cfg(windows)]
    let builder = builder.wgpu_setup(golden_wgpu_setup());
    builder.build_ui(move |ui| {
        ui.ctx().set_visuals(skins::visuals(skin));
        egui::Frame::NONE
            .fill(skin.bg)
            .inner_margin(12.0)
            .show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                draw(ui, skin);
            });
    })
}

/// PNG parity goldens: Console with a loaded organ (`demo()`), dark and light skins.
/// Pixels are compared on Windows only (GPU drivers and font rasterisers differ across OSes).
#[test]
fn console_demo_png_goldens() {
    #[cfg(windows)]
    let mut results = egui_kittest::SnapshotResults::new();
    let skins = [("dark", 0usize), ("light", skins::first_light())];
    for (tag, idx) in skins {
        let snap = demo();
        let mut h = skin_golden_harness(Vec2::new(1500.0, 900.0), idx, move |ui, skin| {
            let mut acts = Vec::new();
            console(ui, skin, &snap, &mut acts);
        });
        h.run();
        #[cfg(windows)]
        results.add(h.try_snapshot(format!("console_demo_{tag}")));
        #[cfg(not(windows))]
        let _ = tag;
    }
    #[cfg(windows)]
    assert_eq!(
        results.into_result().map_err(|e| e.to_string()),
        Ok(()),
        "console_demo PNG golden mismatch"
    );
}

/// PNG parity goldens: Empty Console (no organ loaded, tonewheel voice active), dark and light.
#[test]
fn console_empty_png_goldens() {
    #[cfg(windows)]
    let mut results = egui_kittest::SnapshotResults::new();
    let skins = [("dark", 0usize), ("light", skins::first_light())];
    for (tag, idx) in skins {
        let snap = Snapshot {
            tw_enabled: true,
            tw_drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
            tw_vibrato: "c3".into(),
            ..Snapshot::default()
        };
        let mut h = skin_golden_harness(Vec2::new(1280.0, 620.0), idx, move |ui, skin| {
            let mut acts = Vec::new();
            let _ = empty_console(ui, skin, &snap, &mut acts, Some(60));
        });
        h.run();
        #[cfg(windows)]
        results.add(h.try_snapshot(format!("console_empty_{tag}")));
        #[cfg(not(windows))]
        let _ = tag;
    }
    #[cfg(windows)]
    assert_eq!(
        results.into_result().map_err(|e| e.to_string()),
        Ok(()),
        "console_empty PNG golden mismatch"
    );
}

/// PNG parity goldens: MIDI ports, per-input channel routing, and CC bindings, dark and light.
#[test]
fn midi_bindings_png_goldens() {
    use organcraft_core::midi_input::{InputRoutes, Route};
    use organcraft_core::midi_map::{MidiBinding, MidiTarget};

    #[cfg(windows)]
    let mut results = egui_kittest::SnapshotResults::new();
    let skins = [("dark", 0usize), ("light", skins::first_light())];
    for (tag, idx) in skins {
        let ports = vec!["Keystation 61".to_owned(), "Pedalboard USB".to_owned()];
        let mut routes = InputRoutes::default();
        routes.set("Keystation 61", Some(0), Route::Manual("Great".into()));
        routes.set("Pedalboard USB", Some(3), Route::Manual("Pedal".into()));
        let manuals = vec!["Great".to_owned(), "Swell".to_owned(), "Pedal".to_owned()];
        let boxes = vec!["Swell".to_owned()];
        let bindings = vec![
            MidiBinding {
                channel: None,
                cc: 11,
                target: MidiTarget::Enclosure { index: 0 },
            },
            MidiBinding {
                channel: Some(0),
                cc: 7,
                target: MidiTarget::ReverbWet,
            },
        ];
        let mut h = skin_golden_harness(Vec2::new(960.0, 680.0), idx, move |ui, skin| {
            pages::midi_ports_and_bindings_view(
                ui, skin, &ports, &routes, &manuals, &boxes, &bindings,
            );
        });
        h.run();
        #[cfg(windows)]
        results.add(h.try_snapshot(format!("midi_bindings_{tag}")));
        #[cfg(not(windows))]
        let _ = tag;
    }
    #[cfg(windows)]
    assert_eq!(
        results.into_result().map_err(|e| e.to_string()),
        Ok(()),
        "midi_bindings PNG golden mismatch"
    );
}
