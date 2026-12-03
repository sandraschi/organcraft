//! The Score page (F9): the piece as sheet music on paper, with a cursor that follows the
//! player and lights the notes now sounding.
//!
//! The core engraves the score to SVG (acorde); here it is drawn with resvg, one line of music
//! at a time and only the lines in view, at the screen's pixel density.

use crate::music::{note, play_entry};
use crate::skins::Skin;
use crate::tasks::Task;
use crate::{OrganCraftApp, Page};
use eframe::egui::{self, Color32, Pos2, Rect, RichText, Stroke, Vec2};
use organcraft_core::sheet::{Engraving, Sheet};
use resvg::{tiny_skia, usvg};
use serde_json::json;
use std::collections::HashMap;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

/// Paper stays light in every skin: black notes on cream read best.
const PAPER: Color32 = Color32::from_rgb(253, 250, 240);
const INK_LIGHT: Color32 = Color32::from_rgb(90, 80, 60);
/// Cursor and the notes now sounding: deep amber, 4.0:1 on the paper, in every skin.
const CURSOR: Color32 = Color32::from_rgb(196, 96, 0);

/// What the page shows.
pub(crate) struct Source {
    pub title: String,
    pub bytes: Arc<Vec<u8>>,
    /// Library entry, when opened from the library (then it can be played from here).
    pub entry: Option<u64>,
    /// The player start this score belongs to, when it is the piece playing.
    pub plays: Option<u64>,
}

struct Built {
    sheet: Sheet,
    engraving: Engraving,
    tree: usvg::Tree,
    width: f32,
    size: f32,
    source: u64,
}

pub(crate) struct ScoreState {
    source: Option<Source>,
    /// Counts sources, so a finished engraving of an older one is dropped.
    source_id: u64,
    task: Option<(Task<Built>, f32, f32, u64)>,
    built: Option<Built>,
    tiles: HashMap<usize, egui::TextureHandle>,
    /// Pixels per engraving unit the tiles were drawn at.
    tile_scale: f32,
    /// Space between staff lines, in points.
    pub size: f32,
    pub follow: bool,
    error: Option<String>,
    /// Last position read from the player, when, and the tempo then.
    clock: Option<(f64, Instant)>,
    shown_row: Option<usize>,
    /// The player start last looked at.
    seen_plays: Option<u64>,
    /// Width, size and source of an engraving that failed.
    failed: Option<(f32, f32, u64)>,
}

impl Default for ScoreState {
    fn default() -> Self {
        Self {
            source: None,
            source_id: 0,
            task: None,
            built: None,
            tiles: HashMap::new(),
            tile_scale: 0.0,
            size: 7.0,
            follow: true,
            error: None,
            clock: None,
            shown_row: None,
            seen_plays: None,
            failed: None,
        }
    }
}

fn fonts() -> Arc<usvg::fontdb::Database> {
    static DB: OnceLock<Arc<usvg::fontdb::Database>> = OnceLock::new();
    Arc::clone(DB.get_or_init(|| {
        let mut db = usvg::fontdb::Database::new();
        db.load_system_fonts();
        Arc::new(db)
    }))
}

fn build(bytes: &[u8], title: &str, width: f32, size: f32, source: u64) -> Result<Built, String> {
    let sheet = Sheet::from_midi(bytes, title).map_err(|e| e.to_string())?;
    let engraving = sheet.engrave(width, size).map_err(|e| e.to_string())?;
    let opts = usvg::Options {
        fontdb: fonts(),
        ..Default::default()
    };
    let tree = usvg::Tree::from_str(&engraving.svg, &opts).map_err(|e| e.to_string())?;
    Ok(Built {
        sheet,
        engraving,
        tree,
        width,
        size,
        source,
    })
}

fn set_source(app: &mut OrganCraftApp, source: Source) {
    let s = &mut app.score;
    s.source_id += 1;
    s.source = Some(source);
    s.built = None;
    s.task = None;
    s.tiles.clear();
    s.error = None;
    s.shown_row = None;
}

/// Show a library entry as a score.
pub(crate) fn open_entry(app: &mut OrganCraftApp, id: u64) {
    let read = app.session.library().and_then(|l| {
        let title = l.get(id).map(|e| e.title.clone()).unwrap_or_default();
        l.read(id).map(|b| (title, b))
    });
    match read {
        Ok((title, bytes)) => {
            set_source(
                app,
                Source {
                    title,
                    bytes: Arc::new(bytes),
                    entry: Some(id),
                    plays: None,
                },
            );
            app.page = Page::Score;
        }
        Err(e) => app.error = Some(e.to_string()),
    }
}

/// Follow the player: a newly started piece replaces the score shown.
fn follow_player(app: &mut OrganCraftApp) {
    let Some((plays, title, bytes)) = app.session.now_playing() else {
        return;
    };
    // Only a new start of the player counts: a score opened by hand while something plays
    // stays on the page.
    if app.score.seen_plays == Some(plays) {
        return;
    }
    app.score.seen_plays = Some(plays);
    let same_piece = app
        .score
        .source
        .as_ref()
        .is_some_and(|s| Arc::ptr_eq(&s.bytes, &bytes) || *s.bytes == *bytes);
    if same_piece {
        if let Some(s) = app.score.source.as_mut() {
            s.plays = Some(plays);
        }
        app.score.shown_row = None;
    } else if app.session.player().status().playing {
        let title = title.to_owned();
        set_source(
            app,
            Source {
                title,
                bytes,
                entry: None,
                plays: Some(plays),
            },
        );
    }
}

fn poll(app: &mut OrganCraftApp) {
    let Some((task, w, s, id)) = &app.score.task else {
        return;
    };
    let key = (*w, *s, *id);
    let Some(result) = task.poll() else {
        return;
    };
    app.score.task = None;
    match result {
        Ok(b) if b.source == app.score.source_id => {
            app.score.built = Some(b);
            app.score.tiles.clear();
            app.score.error = None;
            app.score.failed = None;
        }
        Ok(_) => {}
        Err(e) => {
            app.score.error = Some(e);
            app.score.failed = Some(key);
        }
    }
}

/// Engrave again when the page width or the size changed enough to matter.
fn want_engraving(app: &mut OrganCraftApp, ctx: &egui::Context, width: f32, settled: bool) {
    let Some(src) = &app.score.source else {
        return;
    };
    let id = app.score.source_id;
    let size = app.score.size;
    let fits = |w: f32, s: f32, sid: u64| sid == id && (w - width).abs() < 40.0 && s == size;
    if app
        .score
        .built
        .as_ref()
        .is_some_and(|b| fits(b.width, b.size, b.source))
    {
        return;
    }
    if app.score.task.as_ref().is_some_and(|t| fits(t.1, t.2, t.3)) || !settled {
        return;
    }
    // What failed is not tried again every frame; a new width, size or piece is.
    if app.score.failed.is_some_and(|f| fits(f.0, f.1, f.2)) {
        return;
    }
    let bytes = Arc::clone(&src.bytes);
    let title = src.title.clone();
    let task = Task::spawn(ctx, move || build(&bytes, &title, width, size, id));
    app.score.task = Some((task, width, size, id));
}

/// One line of music as a texture, `scale` pixels per engraving unit.
fn tile(
    ctx: &egui::Context,
    tree: &usvg::Tree,
    width: f32,
    top: f32,
    bottom: f32,
    scale: f32,
    row: usize,
) -> Option<egui::TextureHandle> {
    let w = (width * scale).ceil() as u32;
    let h = ((bottom - top) * scale).ceil().max(1.0) as u32;
    let mut pm = tiny_skia::Pixmap::new(w.max(1), h)?;
    pm.fill(tiny_skia::Color::from_rgba8(
        PAPER.r(),
        PAPER.g(),
        PAPER.b(),
        255,
    ));
    let t = tiny_skia::Transform::from_scale(scale, scale).pre_translate(0.0, -top);
    resvg::render(tree, t, &mut pm.as_mut());
    let img = egui::ColorImage::from_rgba_premultiplied([w as usize, h as usize], pm.data());
    Some(ctx.load_texture(
        format!("score-line-{row}"),
        img,
        egui::TextureOptions::LINEAR,
    ))
}

fn controls(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) -> bool {
    let st = app.session.player().status();
    let mine = app.score.source.as_ref().and_then(|s| s.plays).is_some()
        && app.session.now_playing().map(|n| n.0)
            == app.score.source.as_ref().and_then(|s| s.plays);
    let mut settled = true;
    ui.horizontal_wrapped(|ui| {
        let entry = app.score.source.as_ref().and_then(|s| s.entry);
        let can_play = entry.is_some() && app.organ_loaded();
        let r = ui
            .add_enabled(can_play, egui::Button::new(RichText::new("Play").strong()))
            .on_disabled_hover_text(if entry.is_none() {
                "Open the piece from Music (F5) to play it from here."
            } else {
                "Load an organ first (F3)."
            });
        if r.clicked() {
            if let Some(id) = entry {
                play_entry(app, id);
            }
        }
        if st.playing && mine {
            let label = if st.paused { "Resume" } else { "Pause" };
            if ui.button(label).clicked() {
                app.exec("player.pause", &json!({ "paused": !st.paused }));
            }
            if ui.button("Stop").clicked() {
                app.exec("player.stop", &json!({}));
            }
            let mut tempo = st.tempo;
            let caption = ui.label(RichText::new("Speed").color(skin.muted));
            let r = ui
                .add(
                    egui::Slider::new(&mut tempo, 0.25..=3.0)
                        .fixed_decimals(2)
                        .suffix("x"),
                )
                .labelled_by(caption.id);
            if r.changed() {
                app.exec("player.tempo", &json!({ "tempo": tempo }));
            }
        }
        ui.add_space(12.0);
        let caption = ui.label(RichText::new("Size").color(skin.muted));
        let r = ui
            .add(egui::Slider::new(&mut app.score.size, 5.0..=12.0).fixed_decimals(1))
            .labelled_by(caption.id)
            .on_hover_text("Space between the staff lines");
        settled = !r.dragged();
        ui.checkbox(&mut app.score.follow, "Follow the music")
            .on_hover_text("Scroll so the line being played stays in view");
    });
    settled
}

pub(crate) fn score_page(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    follow_player(app);
    poll(app);
    let title = app
        .score
        .source
        .as_ref()
        .map_or_else(|| "Score".to_owned(), |s| format!("Score: {}", s.title));
    ui.label(RichText::new(title).size(26.0).color(skin.text));
    let settled = controls(ui, app, skin);
    if app.score.source.is_none() {
        note(
            ui,
            skin,
            "Open a piece with Score on its card in Music (F5), or play one: the piece playing shows here, with a cursor that follows it.",
        );
        return;
    }
    if let Some(b) = &app.score.built {
        let e = &b.engraving;
        note(
            ui,
            skin,
            &format!(
                "{} bars on {} lines, staves: {}. Read from a MIDI file, so the notation is the engraver's reading of the performance; {} of {} bars line up note for note with the cursor.",
                b.sheet.bar_count(),
                e.rows.len(),
                b.sheet
                    .staves
                    .iter()
                    .map(|s| organcraft_core::sheet::STAFF_NAMES[*s])
                    .collect::<Vec<_>>()
                    .join(", "),
                e.bars_matched,
                e.bars_with_notes
            ),
        );
    }
    if let Some(err) = &app.score.error {
        ui.colored_label(crate::shell::ERROR, format!("Could not engrave: {err}"));
    }
    if app.score.task.is_some() {
        ui.horizontal(|ui| {
            ui.spinner();
            note(ui, skin, "Engraving...");
        });
    }
    ui.add_space(4.0);
    let width = (ui.available_width() - 18.0).max(300.0);
    want_engraving(app, ui.ctx(), width, settled);
    let ctx = ui.ctx().clone();
    let ppp = ctx.pixels_per_point();

    // Where the player is, smoothed between its 50 ms reports.
    let st = app.session.player().status();
    let mine = st.playing
        && app.score.source.as_ref().and_then(|s| s.plays).is_some()
        && app.session.now_playing().map(|n| n.0)
            == app.score.source.as_ref().and_then(|s| s.plays);
    let seconds = if mine {
        let now = Instant::now();
        let clock = match app.score.clock {
            Some((pos, at)) if pos == st.position_s => (pos, at),
            _ => (st.position_s, now),
        };
        app.score.clock = Some(clock);
        let ahead = if st.paused {
            0.0
        } else {
            now.duration_since(clock.1).as_secs_f64() * f64::from(st.tempo)
        };
        ctx.request_repaint();
        Some(clock.0 + ahead.min(0.1 * f64::from(st.tempo.max(1.0))))
    } else {
        app.score.clock = None;
        None
    };

    let Some(b) = app.score.built.as_ref() else {
        return;
    };
    let e = &b.engraving;
    let display_w = width;
    let k = display_w / e.width.max(1.0);
    let scale = k * ppp;
    if (scale - app.score.tile_scale).abs() > 1e-3 {
        app.score.tiles.clear();
        app.score.tile_scale = scale;
    }
    let cursor = seconds.and_then(|s| e.cursor(b.sheet.tick_at(s)));
    let follow = app.score.follow;
    let mut keep: Vec<usize> = Vec::new();
    let tiles = &mut app.score.tiles;
    let shown_row = &mut app.score.shown_row;
    egui::ScrollArea::vertical()
        .id_salt("score-scroll")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            let (rect, _) =
                ui.allocate_exact_size(Vec2::new(display_w, e.height * k), egui::Sense::hover());
            let p = ui.painter_at(rect);
            p.rect_filled(rect, 4.0, PAPER);
            let clip = ui.clip_rect();
            for (r, row) in e.rows.iter().enumerate() {
                let band = Rect::from_min_max(
                    Pos2::new(rect.left(), rect.top() + row.band_top * k),
                    Pos2::new(rect.right(), rect.top() + row.band_bottom * k),
                );
                if follow && cursor.is_some_and(|c| c.row == r) && *shown_row != Some(r) {
                    *shown_row = Some(r);
                    ui.scroll_to_rect(band, Some(egui::Align::Center));
                }
                if !band.intersects(clip.expand(band.height())) {
                    continue;
                }
                keep.push(r);
                if let std::collections::hash_map::Entry::Vacant(slot) = tiles.entry(r) {
                    if let Some(t) = tile(
                        &ctx,
                        &b.tree,
                        e.width,
                        row.band_top,
                        row.band_bottom,
                        scale,
                        r,
                    ) {
                        slot.insert(t);
                    }
                }
                if let Some(t) = tiles.get(&r) {
                    p.image(
                        t.id(),
                        band,
                        Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0)),
                        Color32::WHITE,
                    );
                }
            }
            if let Some(c) = cursor {
                let row = &e.rows[c.row];
                let sp = e.staff_space;
                let at = |x: f32, y: f32| Pos2::new(rect.left() + x * k, rect.top() + y * k);
                for bx in &e.columns[c.column].boxes {
                    let r = Rect::from_min_size(at(bx[0], bx[1]), Vec2::new(bx[2], bx[3]) * k);
                    p.rect(
                        r.expand(2.5),
                        3.0,
                        Color32::from_rgba_unmultiplied(235, 140, 0, 90),
                        Stroke::new(1.5, CURSOR),
                        egui::StrokeKind::Outside,
                    );
                }
                p.line_segment(
                    [
                        at(c.x, row.notes_top - sp * 1.5),
                        at(c.x, row.notes_bottom + sp * 1.5),
                    ],
                    Stroke::new(2.5, CURSOR),
                );
            }
            if e.rows.is_empty() {
                p.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    "Nothing to show",
                    egui::FontId::proportional(16.0),
                    INK_LIGHT,
                );
            }
        });
    // Lines far out of view give their textures back.
    tiles.retain(|r, _| keep.contains(r));
}
