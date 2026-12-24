//! The MIDI page's monitor and per-input channel routing, and the hot-plug poll.

use crate::skins::Skin;
use crate::OrganCraftApp;
use eframe::egui::{self, RichText};
use organcraft_core::midi_input::{self, InputRoutes, Route};
use std::time::{Duration, Instant};

/// How many messages the monitor shows.
const ROWS: usize = 32;
/// The monitor reads the log at most ten times a second.
const MONITOR_EVERY: Duration = Duration::from_millis(100);
/// How often the system is asked for its MIDI inputs.
const PORTS_EVERY: Duration = Duration::from_secs(2);
/// How long "connected" and "disconnected" stay in the status bar.
pub(crate) const NOTICE_FOR: Duration = Duration::from_secs(5);

/// One line of the monitor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Row {
    pub port: String,
    pub channel: String,
    pub event: String,
    pub data: String,
    pub reading: String,
}

/// What the monitor shows. Pause and Clear change only this, never the engine's log.
#[derive(Debug, Default)]
pub(crate) struct Monitor {
    /// Newest first.
    pub rows: Vec<Row>,
    pub paused: bool,
    /// The newest `seq` already taken.
    seen: u64,
    polled: Option<Instant>,
}

impl Monitor {
    /// Add messages that are oldest first, keeping the newest [`ROWS`].
    pub(crate) fn take(&mut self, new: Vec<Row>, last_seq: u64) {
        self.seen = last_seq;
        for row in new {
            self.rows.insert(0, row);
        }
        self.rows.truncate(ROWS);
    }

    fn refresh(&mut self, engine: &organcraft_core::engine::Engine) {
        if self.paused || self.polled.is_some_and(|t| t.elapsed() < MONITOR_EVERY) {
            return;
        }
        self.polled = Some(Instant::now());
        let (mut events, last_seq) = engine.midi_log_since(self.seen);
        if last_seq < self.seen {
            // A new engine (another audio device) counts from the start again.
            events = engine.midi_log_since(0).0;
        }
        let skip = events.len().saturating_sub(ROWS);
        let rows = events
            .iter()
            .skip(skip)
            .map(|m| {
                let kind = midi_input::describe(m.bytes());
                Row {
                    port: m.port_name.to_string(),
                    channel: kind.channel().map_or_else(String::new, |c| c.to_string()),
                    event: kind.label().to_owned(),
                    data: m
                        .bytes()
                        .iter()
                        .skip(1)
                        .map(ToString::to_string)
                        .collect::<Vec<_>>()
                        .join(" "),
                    reading: engine.midi_reading(&m.port_name, m.bytes()),
                }
            })
            .collect();
        self.take(rows, last_seq);
    }
}

/// The "Monitor" section.
pub(crate) fn monitor(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    if let Some(e) = app.session.engine() {
        app.monitor.refresh(e);
    }
    let m = &mut app.monitor;
    ui.horizontal(|ui| {
        ui.label(RichText::new("Monitor").color(skin.text).size(18.0));
        let pause = if m.paused { "Resume" } else { "Pause" };
        if ui.button(pause).clicked() {
            m.paused = !m.paused;
        }
        if ui.button("Clear").clicked() {
            m.rows.clear();
        }
    });
    if m.rows.is_empty() {
        ui.label(
            RichText::new("Nothing to show. Play a key or move a controller on a MIDI input.")
                .color(skin.muted)
                .size(14.0),
        );
        return;
    }
    egui::Grid::new("midi-monitor")
        .striped(true)
        .spacing([18.0, 4.0])
        .show(ui, |ui| {
            for h in ["Port", "Channel", "Event", "Data", "Reading"] {
                ui.label(RichText::new(h).color(skin.accent));
            }
            ui.end_row();
            for r in &m.rows {
                for cell in [&r.port, &r.channel, &r.event, &r.data, &r.reading] {
                    ui.label(cell);
                }
                ui.end_row();
            }
        });
}

/// A routing the person picked: `midi.route` parameters.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Pick {
    pub port: String,
    /// 1 to 16.
    pub channel: u8,
    pub to: String,
}

fn route_text(route: &Route, manuals: &[String]) -> String {
    match route {
        Route::Plan => "Plan".to_owned(),
        Route::Ignore => "Ignore".to_owned(),
        Route::Manual(name)
            if !manuals.is_empty() && !manuals.iter().any(|m| m.eq_ignore_ascii_case(name)) =>
        {
            format!("{name} (not on this organ)")
        }
        Route::Manual(name) => name.clone(),
    }
}

/// The destination combo box; the new value when the person chose another one.
fn destination(
    ui: &mut egui::Ui,
    id: (usize, u8),
    current: &Route,
    manuals: &[String],
    caption: egui::Id,
) -> Option<String> {
    let mut picked = None;
    egui::ComboBox::from_id_salt(("midi-route", id))
        .selected_text(route_text(current, manuals))
        .show_ui(ui, |ui| {
            let mut options = vec![Route::Plan, Route::Ignore];
            options.extend(manuals.iter().cloned().map(Route::Manual));
            for option in options {
                if ui
                    .selectable_label(option == *current, route_text(&option, manuals))
                    .clicked()
                    && option != *current
                {
                    picked = Some(match option {
                        Route::Plan => "plan".to_owned(),
                        Route::Ignore => "ignore".to_owned(),
                        Route::Manual(name) => name,
                    });
                }
            }
        })
        .response
        .labelled_by(caption);
    picked
}

/// Under each input: a row per channel that does not follow the plan, and a button to add
/// one. `pending` is the (port index, channel) of a row added but not yet given a
/// destination.
pub(crate) fn routing(
    ui: &mut egui::Ui,
    skin: &Skin,
    ports: &[String],
    routes: &InputRoutes,
    manuals: &[String],
    pending: &mut Option<(usize, u8)>,
) -> Vec<Pick> {
    let mut picks = Vec::new();
    for (i, port) in ports.iter().enumerate() {
        let of = routes.of(port);
        ui.horizontal(|ui| {
            ui.label(port);
            if ui.button("Add channel route").clicked() {
                *pending = (1u8..=16)
                    .find(|c| of[usize::from(c - 1)] == Route::Plan)
                    .map(|c| (i, c));
            }
        });
        for (c, route) in (1u8..=16).zip(&of) {
            if *route == Route::Plan {
                continue;
            }
            ui.horizontal(|ui| {
                let caption =
                    ui.label(RichText::new(format!("Channel {c} goes to")).color(skin.muted));
                if let Some(to) = destination(ui, (i, c), route, manuals, caption.id) {
                    picks.push(Pick {
                        port: port.clone(),
                        channel: c,
                        to,
                    });
                }
            });
        }
        let Some((p, mut channel)) = *pending else {
            continue;
        };
        if p != i {
            continue;
        }
        ui.horizontal(|ui| {
            let caption = ui.label(RichText::new("New route: channel").color(skin.muted));
            egui::ComboBox::from_id_salt(("midi-route-channel", i))
                .selected_text(channel.to_string())
                .show_ui(ui, |ui| {
                    for c in 1u8..=16 {
                        if of[usize::from(c - 1)] == Route::Plan {
                            ui.selectable_value(&mut channel, c, c.to_string());
                        }
                    }
                })
                .response
                .labelled_by(caption.id);
            *pending = Some((i, channel));
            let goes = ui.label(RichText::new("goes to").color(skin.muted));
            // Choosing a destination creates the route; until then nothing changes.
            if let Some(to) = destination(ui, (i, 0), &Route::Plan, manuals, goes.id) {
                picks.push(Pick {
                    port: port.clone(),
                    channel,
                    to,
                });
                *pending = None;
            }
        });
    }
    picks
}

/// The routing section of the MIDI page.
pub(crate) fn routing_section(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let Some(e) = app.session.engine() else {
        return;
    };
    let ports = e.midi_port_names();
    if ports.is_empty() {
        return;
    }
    let routes = e.midi_routes();
    let manuals: Vec<String> = e.manuals().into_iter().map(|m| m.0).collect();
    ui.label(
        RichText::new("Channel routing per input")
            .color(skin.text)
            .size(18.0),
    );
    let picks = routing(ui, skin, &ports, &routes, &manuals, &mut app.pending_route);
    for p in picks {
        app.exec(
            "midi.route",
            &serde_json::json!({ "port": p.port, "channel": p.channel, "to": p.to }),
        );
    }
    ui.add_space(14.0);
}

/// The status bar line for inputs that came or went.
pub(crate) fn notice(added: &[String], removed: &[String]) -> Option<String> {
    let mut parts = Vec::new();
    if !added.is_empty() {
        parts.push(format!("MIDI input connected: {}", added.join(", ")));
    }
    if !removed.is_empty() {
        parts.push(format!("MIDI input disconnected: {}", removed.join(", ")));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

/// Every two seconds: rescan when the system's MIDI inputs changed, and say what did.
pub(crate) fn poll_ports(app: &mut OrganCraftApp) {
    if app.midi_polled.is_some_and(|t| t.elapsed() < PORTS_EVERY) {
        return;
    }
    app.midi_polled = Some(Instant::now());
    let Some(e) = app.session.engine_mut() else {
        return;
    };
    let before = e.midi_port_names();
    if !e.poll_midi_ports() {
        return;
    }
    let (added, removed) = midi_input::port_changes(&before, &e.midi_port_names());
    // Port numbers moved: a half-made route would land on another input.
    app.pending_route = None;
    if let Some(text) = notice(&added, &removed) {
        app.midi_notice = Some((text, Instant::now()));
    }
}
