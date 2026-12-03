//! The chat dock on the right (Ctrl+J). The model runs on a worker thread; tools run here on
//! the window's own session, read-only ones at once, others only after "Allow once".
//! The step logic lives in `OrganCraftApp::chat_step` (main.rs), which owns the session.

use crate::shell::ERROR;
use crate::skins::Skin;
use crate::tasks::Task;
use crate::OrganCraftApp;
use eframe::egui::{self, RichText};
use organcraft_core::chat;
use organcraft_core::llm::{self, Msg, ToolCall, Turn};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub(crate) struct ChatDock {
    pub open: bool,
    pub input: String,
    pub msgs: Vec<Msg>,
    pub task: Option<Task<(Turn, u64)>>,
    /// Tool calls of the last model turn still to be resolved, in order.
    pub queue: Vec<ToolCall>,
    pub rounds: u32,
    pub seq: u64,
    pub halted: bool,
    pub error: Option<String>,
    pub show_tools: bool,
    pub show_prompt: bool,
    pub last_prompt: String,
    pub input_tokens: Option<u64>,
    /// The user pressed Send this frame.
    pub send_requested: bool,
    /// The user's answer to the confirm card for `queue[0]`.
    pub decision: Option<bool>,
    /// Text of the reply being streamed right now.
    pub partial: Arc<Mutex<String>>,
    /// A reply being read aloud (SpeechCraft, or speech-mcp as fallback).
    pub speaking: Option<Task<serde_json::Value>>,
    pub speech_error: Option<String>,
}

pub(crate) fn partial_text(p: &Arc<Mutex<String>>) -> String {
    p.lock().map(|s| s.clone()).unwrap_or_default()
}

impl ChatDock {
    pub(crate) fn busy(&self) -> bool {
        self.task.is_some() || !self.queue.is_empty()
    }

    pub(crate) fn clear(&mut self) {
        *self = Self {
            open: self.open,
            show_tools: self.show_tools,
            ..Self::default()
        };
    }
}

fn bubble(ui: &mut egui::Ui, skin: &Skin, who: &str, text: &str, mine: bool) {
    egui::Frame::group(ui.style())
        .fill(if mine {
            skin.accent.gamma_multiply(0.12)
        } else {
            skin.band
        })
        .stroke(egui::Stroke::new(1.0, skin.muted.gamma_multiply(0.35)))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(who).color(skin.accent).size(12.5));
            ui.add(egui::Label::new(RichText::new(text).color(skin.text).size(14.5)).wrap());
        });
    ui.add_space(4.0);
}

pub(crate) fn panel(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    egui::Panel::right("chat_dock")
        .default_size(360.0)
        .min_size(280.0)
        .max_size(480.0)
        .resizable(true)
        .show(ui, |ui| {
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            ui.add_space(4.0);
            // The panel is taken out of the app while it draws, since it also reads the app.
            let mut voice = std::mem::take(&mut app.voice);
            voice.ui(ui, app, skin);
            app.voice = voice;
            let ctx = ui.ctx().clone();
            crate::voice_panel::run_pending(app, &ctx);
            header(ui, app, skin);
            ui.separator();
            let input_height = 96.0;
            let list_height = (ui.available_height() - input_height).max(120.0);
            egui::ScrollArea::vertical()
                .id_salt("chat-messages")
                .max_height(list_height)
                .stick_to_bottom(true)
                .show(ui, |ui| messages(ui, app, skin));
            ui.separator();
            input(ui, app, skin);
        });
}

fn header(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let s = &app.llm.settings;
    let prov = llm::provider(&s.provider);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("Assistant").color(skin.text).size(18.0));
        let pill = format!(
            "{} / {}",
            prov.map_or(s.provider.as_str(), |p| p.label),
            if s.model.is_empty() {
                "no model"
            } else {
                &s.model
            }
        );
        if ui
            .button(RichText::new(pill).size(12.5))
            .on_hover_text("Choose provider and model (LLM & AI, F8)")
            .clicked()
        {
            app.page = crate::Page::Llm;
        }
    });
    ui.horizontal_wrapped(|ui| {
        let current = chat::persona(&app.llm.settings.persona);
        let caption = ui.label(RichText::new("Voice").color(skin.muted).size(12.5));
        let mut chosen = None;
        egui::ComboBox::from_id_salt("chat-persona")
            .selected_text(current.label)
            .width((ui.available_width() - 70.0).clamp(120.0, 220.0))
            .show_ui(ui, |ui| {
                for p in chat::PERSONAS {
                    if ui.selectable_label(p.id == current.id, p.label).clicked() {
                        chosen = Some(p.id);
                    }
                }
            })
            .response
            .labelled_by(caption.id);
        if let Some(id) = chosen {
            app.llm.settings.persona = id.to_owned();
            let _ = app.llm.settings.save();
        }
    });
    ui.horizontal_wrapped(|ui| {
        let mut picked = None;
        ui.menu_button("Prompts", |ui| {
            for (label, text) in chat::PROMPTS {
                if ui.button(*label).on_hover_text(*text).clicked() {
                    picked = Some(*text);
                    ui.close();
                }
            }
        });
        if let Some(t) = picked {
            app.chat.input = t.to_owned();
        }
        let used = app.chat.input_tokens.unwrap_or(0) as f32;
        let window = llm::OLLAMA_NUM_CTX as f32;
        // A plain meter: egui's progress bar draws a round blob over the text when nearly empty.
        let (rect, meter) = ui.allocate_exact_size(egui::vec2(110.0, 20.0), egui::Sense::hover());
        let frac = (used / window).clamp(0.0, 1.0);
        let v = ui.visuals();
        let p = ui.painter();
        p.rect_filled(rect, 4.0, v.extreme_bg_color);
        if frac > 0.0 {
            let mut fill = rect;
            fill.set_width((rect.width() * frac).max(3.0));
            p.rect_filled(fill, 4.0, v.selection.bg_fill.gamma_multiply(0.55));
        }
        p.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            format!("{:.0}k of {:.0}k", used / 1000.0, window / 1000.0),
            egui::FontId::proportional(12.0),
            v.text_color(),
        );
        meter.on_hover_text("Context used by the last request (tokens).");
        if ui
            .toggle_value(&mut app.llm.settings.speak_replies, "Read aloud")
            .on_hover_text("Speak replies in the persona's own voice (Gemini 3.8 Flash TTS) through SpeechCraft, or speech-mcp if SpeechCraft is not running. Johann Sebastian speaks deep and slow.")
            .changed()
        {
            let _ = app.llm.settings.save();
        }
        if app.chat.speaking.is_some() && ui.button("Hush").clicked() {
            let s = app.llm.settings.clone();
            std::thread::spawn(move || organcraft_core::speech::stop(&s));
        }
        ui.toggle_value(&mut app.chat.show_prompt, "View prompt");
        ui.toggle_value(&mut app.chat.show_tools, "Tools");
        if ui.button("Clear").clicked() {
            app.chat.clear();
        }
    });
    if app.chat.show_prompt {
        egui::ScrollArea::vertical()
            .id_salt("chat-prompt")
            .max_height(160.0)
            .show(ui, |ui| {
                let text = if app.chat.last_prompt.is_empty() {
                    "The prompt is built when you send the first message."
                } else {
                    &app.chat.last_prompt
                };
                ui.add(
                    egui::Label::new(RichText::new(text).monospace().size(11.5).color(skin.muted))
                        .wrap(),
                );
            });
    }
    if let Some(p) = prov.filter(|p| !p.local) {
        if !app.llm.settings.cloud_ok {
            egui::Frame::group(ui.style()).show(ui, |ui| {
                ui.colored_label(ERROR, format!("{} is a cloud service.", p.label));
                ui.label("Your messages, tool results and the organ's state would be sent there.");
                if ui.button(format!("Allow sending to {}", p.label)).clicked() {
                    app.llm.settings.cloud_ok = true;
                    let _ = app.llm.settings.save();
                }
            });
        }
    }
}

fn messages(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    if app.chat.msgs.is_empty() {
        for hint in [
            "Ask about registration, repertoire or this organ.",
            "Try: \"Play the Toccata in D minor\", \"Which stops would suit a Bach trio?\", \"What free French organs can I download?\"",
            "Read-only tools run at once; anything that changes the organ asks you first.",
        ] {
            ui.label(RichText::new(hint).color(skin.muted).size(13.5));
            ui.add_space(4.0);
        }
    }
    for m in &app.chat.msgs {
        match m {
            Msg::User { text } => bubble(ui, skin, "You", text, true),
            Msg::Assistant { text, tool_calls } => {
                if !text.trim().is_empty() {
                    bubble(ui, skin, "Assistant", text, false);
                }
                for c in tool_calls {
                    if app.chat.show_tools {
                        ui.label(
                            RichText::new(format!("tool: {} {}", c.name, c.args))
                                .monospace()
                                .size(11.5)
                                .color(skin.muted),
                        );
                    } else {
                        ui.label(
                            RichText::new(format!("used {}", c.name))
                                .size(12.0)
                                .color(skin.muted),
                        );
                    }
                }
            }
            Msg::Tool { name, content, .. } => {
                if app.chat.show_tools {
                    let short: String = content.chars().take(400).collect();
                    ui.label(
                        RichText::new(format!("result {name}: {short}"))
                            .monospace()
                            .size(11.0)
                            .color(skin.muted),
                    );
                } else if content == chat::DENIED {
                    ui.label(
                        RichText::new(format!("you declined {name}"))
                            .size(12.0)
                            .color(ERROR),
                    );
                }
            }
        }
    }
    if let Some(call) = app.chat.queue.first().cloned() {
        if let Some(spec) = chat::spec_for_tool(&call.name).filter(|s| !s.read_only()) {
            egui::Frame::group(ui.style())
                .stroke(egui::Stroke::new(2.0, skin.accent))
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(
                        RichText::new("The assistant wants to:")
                            .color(skin.text)
                            .strong(),
                    );
                    ui.label(RichText::new(spec.label).color(skin.text));
                    ui.label(
                        RichText::new(format!("{} {}", spec.id, call.args))
                            .monospace()
                            .size(12.0)
                            .color(skin.muted),
                    );
                    ui.horizontal(|ui| {
                        if ui.button(RichText::new("Allow once").strong()).clicked() {
                            app.chat.decision = Some(true);
                        }
                        if ui.button("Deny").clicked() {
                            app.chat.decision = Some(false);
                        }
                    });
                });
        }
    }
    if app.chat.task.is_some() {
        let so_far = partial_text(&app.chat.partial);
        if !so_far.trim().is_empty() {
            bubble(ui, skin, "Assistant", &so_far, false);
        }
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(
                RichText::new(if so_far.is_empty() {
                    "thinking..."
                } else {
                    "writing..."
                })
                .color(skin.muted),
            );
        });
    }
    if app.chat.halted {
        ui.label(
            RichText::new(format!(
                "Stopped after {} rounds of tool calls. Ask again to continue.",
                chat::MAX_TOOL_ROUNDS
            ))
            .color(skin.muted),
        );
    }
    if let Some(e) = &app.chat.error {
        ui.colored_label(ERROR, e);
    }
    if let Some(e) = &app.chat.speech_error {
        ui.colored_label(ERROR, format!("Read aloud: {e}"));
    }
}

fn input(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let busy = app.chat.busy();
    let caption = ui.label(
        RichText::new("Message (Enter sends, Shift+Enter new line)")
            .color(skin.muted)
            .size(12.0),
    );
    let r = ui
        .add_enabled(
            !busy,
            egui::TextEdit::multiline(&mut app.chat.input)
                .desired_rows(2)
                .desired_width(f32::INFINITY)
                .hint_text("Ask the organ assistant"),
        )
        .labelled_by(caption.id);
    let enter =
        r.has_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter) && !i.modifiers.shift);
    ui.horizontal(|ui| {
        if (ui.add_enabled(!busy, egui::Button::new("Send")).clicked() || enter)
            && !app.chat.input.trim().is_empty()
        {
            if enter {
                // The Enter that sent the message also inserted a newline.
                let t = app.chat.input.trim_end_matches('\n').to_owned();
                app.chat.input = t;
            }
            app.chat.send_requested = true;
        }
        if busy && ui.button("Stop").clicked() {
            app.chat.task = None;
            // Every tool call needs a result, or the next request is rejected by the server.
            for c in std::mem::take(&mut app.chat.queue) {
                app.chat.msgs.push(Msg::Tool {
                    call_id: c.id,
                    name: c.name,
                    content: chat::DENIED.into(),
                });
            }
            app.chat.halted = true;
            app.chat.error = Some("Stopped.".into());
        }
    });
}
