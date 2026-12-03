//! The Sample Set page (F11): the sample set ledger as a board. Each card is a block (a rank over
//! a range of notes) and each column a stage, from Planned to In the ODF. The board itself is the
//! kanban of craft-biz-ui; it changes nothing on its own. Every change (a move, a take, a
//! verdict, a new block) runs a `sampleset.*` catalog command, the same ones the CLI and MCP
//! server use, and the board's drop rule is the ledger's own `check_move`, so the window cannot
//! allow a move the command would refuse.

use crate::music::note;
use crate::shell::ERROR;
use crate::skins::Skin;
use crate::OrganCraftApp;
use craft_biz_ui::kanban::{Board, Card, Column, Event};
use craft_biz_ui::Tone;
use eframe::egui::{self, RichText};
use organcraft_capture::ledger::{check_move, Block, Ledger, Stage, Verdict};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Default)]
pub(crate) struct SampleSetState {
    path_input: String,
    organ_input: String,
    ledger_path: Option<PathBuf>,
    ledger: Option<Ledger>,
    selected: Option<u32>,
    message: Option<(bool, String)>,
    fonts_ready: bool,
    /// The last ledger has been offered once; an emptied path field stays empty.
    restored: bool,
    rank: String,
    division: String,
    first: String,
    last: String,
    take_file: String,
    reason: String,
}

/// What the person asked for this frame; run after drawing, when the app can be borrowed.
enum Intent {
    Open(PathBuf),
    Create(PathBuf, String),
    Command(&'static str, Value),
    Message(bool, String),
}

fn tone(stage: Stage) -> Tone {
    match stage {
        Stage::Planned => Tone::Neutral,
        Stage::Recorded => Tone::Info,
        Stage::NeedsRetake => Tone::Danger,
        Stage::Edited => Tone::Violet,
        Stage::Reviewed => Tone::Teal,
        Stage::InOdf => Tone::Ok,
    }
}

/// MIDI note as a name with octave, middle C = C4.
pub(crate) fn note_name(n: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!("{}{}", NAMES[usize::from(n % 12)], i32::from(n / 12) - 1)
}

fn card_id(id: u32) -> String {
    format!("b{id}")
}

fn block_of<'a>(ledger: &'a Ledger, card: &str) -> Option<&'a Block> {
    let id: u32 = card.strip_prefix('b')?.parse().ok()?;
    ledger.blocks.iter().find(|b| b.id == id)
}

pub(crate) fn cards(ledger: &Ledger) -> Vec<Card> {
    ledger
        .blocks
        .iter()
        .map(|b| {
            let rejected = b.takes.len() - b.usable_takes();
            let mut meta = vec![
                format!("{} to {}", note_name(b.first_note), note_name(b.last_note)),
                format!("{} take(s)", b.takes.len()),
            ];
            if rejected > 0 {
                meta.push(format!("{rejected} rejected"));
            }
            Card {
                id: card_id(b.id),
                column: b.stage.id().to_string(),
                key: format!("B{}", b.id),
                title: if b.division.is_empty() {
                    b.rank.clone()
                } else {
                    format!("{} ({})", b.rank, b.division)
                },
                accent: tone(b.stage),
                badge: b
                    .retake_reason()
                    .filter(|_| b.stage == Stage::NeedsRetake)
                    .map(|r| (r.to_string(), Tone::Danger)),
                meta,
                done: b.stage == Stage::InOdf,
                ..Card::default()
            }
        })
        .collect()
}

pub(crate) fn columns() -> Vec<Column> {
    Stage::ALL
        .into_iter()
        .map(|s| Column::new(s.id(), s.title(), tone(s)))
        .collect()
}

/// The board draws with the font families "semibold" and "bold"; make sure they exist before
/// the first board is drawn (the window sets them at start, a test harness does not).
fn fonts_ready(ui: &egui::Ui, state: &mut SampleSetState) -> bool {
    if !state.fonts_ready {
        ui.ctx().set_fonts(crate::font_definitions());
        ui.ctx().request_repaint();
        state.fonts_ready = true;
        return false;
    }
    true
}

pub(crate) fn sampleset_page(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let mut intents = Vec::new();
    {
        let st = &mut app.sampleset;
        if !st.restored {
            st.restored = true;
            if let Some(p) = &app.settings.last_ledger {
                st.path_input = p.display().to_string();
                if st.ledger.is_none() && p.is_file() {
                    intents.push(Intent::Open(p.clone()));
                }
            }
        }
        ui.label(RichText::new("Sample Set").color(skin.text).size(26.0));
        note(
            ui,
            skin,
            "Your own sample set, block by block: a rank over a range of notes. Drag a card to the next stage; a move that skips a stage is refused with the reason. The Needs retake column is what the next visit to the organ has to record.",
        );
        ui.add_space(6.0);
        open_bar(ui, skin, st, &mut intents);
        if let Some((error, text)) = &st.message {
            ui.label(
                RichText::new(text)
                    .color(if *error { ERROR } else { skin.muted })
                    .size(14.0),
            );
        }
        ui.add_space(6.0);
        if st.ledger.is_some() && fonts_ready(ui, st) {
            board(ui, skin, st, &mut intents);
        }
    }
    run(app, intents);
}

fn open_bar(ui: &mut egui::Ui, skin: &Skin, st: &mut SampleSetState, intents: &mut Vec<Intent>) {
    ui.horizontal_wrapped(|ui| {
        let caption = ui.label(RichText::new("Ledger file").color(skin.text));
        ui.add(
            egui::TextEdit::singleline(&mut st.path_input)
                .hint_text(r"D:\Samples\MyOrgan\sampleset.json")
                .desired_width(420.0),
        )
        .labelled_by(caption.id);
        let path = PathBuf::from(st.path_input.trim());
        if ui.button("Open").clicked() {
            intents.push(Intent::Open(path.clone()));
        }
        let caption = ui.label(RichText::new("Organ").color(skin.text));
        ui.add(
            egui::TextEdit::singleline(&mut st.organ_input)
                .hint_text("St. Michael, Vienna")
                .desired_width(200.0),
        )
        .labelled_by(caption.id);
        if ui.button("New ledger").clicked() {
            intents.push(Intent::Create(path, st.organ_input.trim().to_string()));
        }
    });
}

fn board(ui: &mut egui::Ui, skin: &Skin, st: &mut SampleSetState, intents: &mut Vec<Intent>) {
    let (Some(ledger), Some(path)) = (st.ledger.clone(), st.ledger_path.clone()) else {
        return;
    };
    let lp = path.display().to_string();
    let counts: Vec<String> = ledger
        .counts()
        .into_iter()
        .filter(|(_, n)| *n > 0)
        .map(|(s, n)| format!("{} {n}", s.title()))
        .collect();
    ui.label(
        RichText::new(format!(
            "{}: {} block(s). {}",
            ledger.organ,
            ledger.blocks.len(),
            counts.join(", ")
        ))
        .color(skin.text)
        .size(16.0),
    );
    let base = path.parent().map(PathBuf::from).unwrap_or_default();
    let missing = ledger.missing_files(&base);
    if !missing.is_empty() {
        ui.label(
            RichText::new(format!(
                "{} take file(s) are missing on disk, for example {} (block {})",
                missing.len(),
                missing[0].1,
                missing[0].0
            ))
            .color(ERROR),
        );
    }
    let cols = columns();
    let cards = cards(&ledger);
    let rule_ledger = ledger.clone();
    let rule = move |card: &Card, to: &str| -> Result<(), String> {
        let block = block_of(&rule_ledger, &card.id).ok_or("unknown block")?;
        let stage = Stage::parse(to).ok_or("unknown stage")?;
        check_move(block, stage)
    };
    let selected = st.selected.map(card_id);
    let events = egui::ScrollArea::horizontal()
        .id_salt("sampleset-board-scroll")
        .max_height(ui.available_height() * 0.6)
        .show(ui, |ui| {
            Board::new("sampleset-board", &cols, &cards)
                .rule(&rule)
                .selected(selected.as_deref())
                .column_width(230.0)
                .add_buttons(false)
                .show(ui)
        })
        .inner;
    for ev in events {
        match ev {
            Event::Moved { card, to, .. } => {
                if let Some(b) = block_of(&ledger, &card) {
                    intents.push(Intent::Command(
                        "sampleset.move",
                        json!({ "ledger": lp, "block": b.id, "stage": to }),
                    ));
                }
            }
            Event::Refused { reason, .. } => intents.push(Intent::Message(true, reason)),
            Event::Select(card) | Event::Open(card) => {
                st.selected = block_of(&ledger, &card).map(|b| b.id);
            }
            Event::Add { .. } | Event::Undo => {}
        }
    }
    ui.add_space(8.0);
    egui::ScrollArea::vertical()
        .id_salt("sampleset-details")
        .show(ui, |ui| {
            ui.columns(2, |cols| {
                detail(&mut cols[0], skin, st, &ledger, &lp, intents);
                add_block(&mut cols[1], skin, st, &lp, intents);
                next_visit(&mut cols[1], skin, &ledger);
            });
        });
}

fn detail(
    ui: &mut egui::Ui,
    skin: &Skin,
    st: &mut SampleSetState,
    ledger: &Ledger,
    lp: &str,
    intents: &mut Vec<Intent>,
) {
    let Some(b) = st
        .selected
        .and_then(|id| ledger.blocks.iter().find(|b| b.id == id))
    else {
        note(ui, skin, "Click a card to see its takes and log a new one.");
        return;
    };
    ui.label(
        RichText::new(format!(
            "B{} {} {}, {} to {} ({})",
            b.id,
            b.rank,
            b.division,
            note_name(b.first_note),
            note_name(b.last_note),
            b.stage.title()
        ))
        .color(skin.text)
        .size(18.0),
    );
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Reason for a retake").color(skin.text));
        ui.add(
            egui::TextEdit::singleline(&mut st.reason)
                .hint_text("tram at note 48")
                .desired_width(220.0),
        )
        .labelled_by(caption.id);
    });
    egui::Grid::new("sampleset-takes")
        .num_columns(4)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for (i, t) in b.takes.iter().enumerate() {
                ui.label(RichText::new(&t.file).color(skin.text));
                let verdict = match t.verdict {
                    None => "not judged".to_string(),
                    Some(Verdict::Ok) => "ok".to_string(),
                    Some(Verdict::Retake) if t.reason.is_empty() => "retake".to_string(),
                    Some(Verdict::Retake) => format!("retake: {}", t.reason),
                };
                ui.label(RichText::new(verdict).color(skin.muted));
                if ui
                    .button("Accept")
                    .on_hover_text(format!("Accept take {i}"))
                    .clicked()
                {
                    intents.push(Intent::Command(
                        "sampleset.judge",
                        json!({ "ledger": lp, "block": b.id, "take": i, "verdict": "ok" }),
                    ));
                }
                if ui
                    .button("Retake")
                    .on_hover_text(format!("Mark take {i} for a retake, with the reason above"))
                    .clicked()
                {
                    intents.push(Intent::Command(
                        "sampleset.judge",
                        json!({ "ledger": lp, "block": b.id, "take": i, "verdict": "retake", "reason": st.reason.trim() }),
                    ));
                    // A reason belongs to one take; the next one starts empty.
                    st.reason.clear();
                }
                ui.end_row();
            }
        });
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Take file").color(skin.text));
        ui.add(
            egui::TextEdit::singleline(&mut st.take_file)
                .hint_text(r"D:\Samples\MyOrgan\takes\principal8_a.wav")
                .desired_width(320.0),
        )
        .labelled_by(caption.id);
        if ui.button("Log take").clicked() {
            intents.push(Intent::Command(
                "sampleset.take",
                json!({ "ledger": lp, "block": b.id, "file": st.take_file.trim() }),
            ));
        }
    });
    if b.takes.is_empty() && ui.button("Remove block").clicked() {
        intents.push(Intent::Command(
            "sampleset.remove",
            json!({ "ledger": lp, "block": b.id }),
        ));
    }
}

fn add_block(
    ui: &mut egui::Ui,
    skin: &Skin,
    st: &mut SampleSetState,
    lp: &str,
    intents: &mut Vec<Intent>,
) {
    ui.label(RichText::new("Plan a block").color(skin.text).size(18.0));
    egui::Grid::new("sampleset-add")
        .num_columns(2)
        .spacing([10.0, 4.0])
        .show(ui, |ui| {
            for (label, hint, field) in [
                ("Rank", "Principal 8'", &mut st.rank),
                ("Division", "Hauptwerk", &mut st.division),
                ("First note", "36", &mut st.first),
                ("Last note", "96", &mut st.last),
            ] {
                let caption = ui.label(RichText::new(label).color(skin.text));
                ui.add(
                    egui::TextEdit::singleline(field)
                        .hint_text(hint)
                        .desired_width(160.0),
                )
                .labelled_by(caption.id);
                ui.end_row();
            }
        });
    if ui.button("Add block").clicked() {
        match (st.first.trim().parse::<u8>(), st.last.trim().parse::<u8>()) {
            (Ok(first), Ok(last)) => intents.push(Intent::Command(
                "sampleset.add",
                json!({ "ledger": lp, "rank": st.rank.trim(), "division": st.division.trim(), "first_note": first, "last_note": last }),
            )),
            _ => intents.push(Intent::Message(
                true,
                "first and last note are MIDI numbers, 0 to 127 (36 is C2, 60 is middle C)".into(),
            )),
        }
    }
}

fn next_visit(ui: &mut egui::Ui, skin: &Skin, ledger: &Ledger) {
    ui.add_space(10.0);
    ui.label(RichText::new("Next visit").color(skin.text).size(18.0));
    match ledger.todo(6_000, 8_000, 1) {
        Ok(todo) if todo.is_empty() => note(ui, skin, "Nothing left to record."),
        Ok(todo) => {
            let secs: u64 = todo.iter().map(|t| t.plan.total_ms()).sum::<u64>() / 1000;
            note(
                ui,
                skin,
                &format!(
                    "{} block(s), about {} min of recording at 6 s hold and 8 s tail. Retakes first.",
                    todo.len(),
                    secs.div_ceil(60)
                ),
            );
            for t in todo.iter().take(12) {
                let why = if t.reason.is_empty() {
                    String::new()
                } else {
                    format!(": {}", t.reason)
                };
                ui.label(
                    RichText::new(format!(
                        "B{} {} {}, {} to {}{why}",
                        t.block,
                        t.rank,
                        t.division,
                        note_name(t.plan.first_note),
                        note_name(t.plan.last_note)
                    ))
                    .color(skin.text),
                );
            }
        }
        Err(e) => {
            ui.label(RichText::new(e.to_string()).color(ERROR));
        }
    }
}

fn run(app: &mut OrganCraftApp, intents: Vec<Intent>) {
    for intent in intents {
        match intent {
            Intent::Open(path) => open(app, path),
            Intent::Create(path, organ) => {
                match app.session.execute(
                    "sampleset.create",
                    &json!({ "ledger": path, "organ": organ }),
                ) {
                    Ok(_) => open(app, path),
                    Err(e) => app.sampleset.message = Some((true, e.to_string())),
                }
            }
            Intent::Command(id, params) => {
                match app.session.execute(id, &params) {
                    Ok(_) => app.sampleset.message = None,
                    Err(e) => app.sampleset.message = Some((true, e.to_string())),
                }
                if let Some(path) = app.sampleset.ledger_path.clone() {
                    reload(app, &path);
                }
            }
            Intent::Message(error, text) => app.sampleset.message = Some((error, text)),
        }
    }
}

fn reload(app: &mut OrganCraftApp, path: &std::path::Path) {
    match Ledger::load(path) {
        Ok(l) => {
            let st = &mut app.sampleset;
            if st.selected.is_some_and(|id| l.block(id).is_err()) {
                st.selected = None;
            }
            st.ledger = Some(l);
        }
        Err(e) => app.sampleset.message = Some((true, e.to_string())),
    }
}

fn open(app: &mut OrganCraftApp, path: PathBuf) {
    // The sampleset commands take absolute paths only; a relative one would open here and
    // then refuse every change.
    if !path.is_absolute() {
        app.sampleset.message = Some((
            true,
            format!(
                "{} is not a full path; type it with the drive, e.g. D:\\Samples\\MyOrgan\\set.json",
                path.display()
            ),
        ));
        return;
    }
    match Ledger::load(&path) {
        Ok(l) => {
            let st = &mut app.sampleset;
            st.message = Some((false, format!("Opened {}", path.display())));
            st.path_input = path.display().to_string();
            st.selected = None;
            st.ledger = Some(l);
            st.ledger_path = Some(path.clone());
            if app.settings.last_ledger.as_ref() != Some(&path) {
                app.settings.last_ledger = Some(path);
                app.save_settings();
            }
        }
        Err(e) => app.sampleset.message = Some((true, e.to_string())),
    }
}

impl SampleSetState {
    /// The line under the open bar (an error or a confirmation), for tests.
    #[cfg(test)]
    pub(crate) fn message(&self) -> Option<&str> {
        self.message.as_ref().map(|(_, m)| m.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names_and_cards_follow_the_ledger() {
        assert_eq!(note_name(60), "C4");
        assert_eq!(note_name(36), "C2");
        assert_eq!(note_name(70), "A#4");
        let mut l = Ledger::new("Test");
        l.add_block("Principal 8'", "HW", 36, 67).unwrap();
        l.log_take(1, "a.wav").unwrap();
        l.judge(1, 0, Verdict::Retake, "tram").unwrap();
        let c = cards(&l);
        assert_eq!(c[0].column, "needs_retake");
        assert_eq!(c[0].badge, Some(("tram".to_string(), Tone::Danger)));
        assert_eq!(c[0].title, "Principal 8' (HW)");
        assert_eq!(columns().len(), Stage::ALL.len());
        assert_eq!(block_of(&l, "b1").map(|b| b.id), Some(1));
        assert!(block_of(&l, "x1").is_none());
    }
}
