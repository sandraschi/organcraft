//! LLM & AI: which model the chat dock talks to, keys, the connection test, and the Agentic
//! DE Coop card (driving OrganCraft from outside over MCP). Nothing picks a model for you.

use crate::shell::ERROR;
use crate::skins::Skin;
use crate::tasks::Task;
use crate::OrganCraftApp;
use eframe::egui::{self, RichText};
use organcraft_core::llm::{self, KeySource, LlmSettings, Msg, PROVIDERS};

#[derive(Default)]
pub(crate) struct LlmState {
    pub settings: LlmSettings,
    pub models: Vec<String>,
    pub models_task: Option<Task<Vec<String>>>,
    pub models_error: Option<String>,
    pub test_task: Option<Task<(String, f64)>>,
    pub test_result: Option<Result<(String, f64), String>>,
    pub key_input: String,
    pub key_message: Option<String>,
}

impl LlmState {
    pub(crate) fn load() -> Self {
        Self {
            settings: LlmSettings::load(),
            ..Self::default()
        }
    }

    fn save(&mut self) {
        if let Err(e) = self.settings.save() {
            self.key_message = Some(format!("Settings not saved: {e}"));
        }
    }

    pub(crate) fn poll(&mut self) {
        if let Some(r) = self.models_task.as_ref().and_then(Task::poll) {
            self.models_task = None;
            match r {
                Ok(m) => {
                    self.models = m;
                    self.models_error = None;
                }
                Err(e) => self.models_error = Some(e),
            }
        }
        if let Some(r) = self.test_task.as_ref().and_then(Task::poll) {
            self.test_task = None;
            self.test_result = Some(r);
        }
    }

    fn find_models(&mut self, ctx: &egui::Context) {
        let s = self.settings.clone();
        self.models_task = Some(Task::spawn(ctx, move || {
            llm::list_models(&s).map_err(|e| e.to_string())
        }));
    }
}

fn note(ui: &mut egui::Ui, skin: &Skin, text: &str) {
    ui.label(RichText::new(text).color(skin.muted).size(14.0));
}

fn badge(ui: &mut egui::Ui, skin: &Skin, text: &str, good: bool) {
    ui.label(
        RichText::new(format!(" {text} "))
            .color(if good { skin.accent } else { ERROR })
            .size(12.5),
    );
}

pub(crate) fn llm_page(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    ui.label(RichText::new("LLM & AI").color(skin.text).size(26.0));
    note(ui, skin, "The chat on the right (Ctrl+J) talks to the model chosen here. Local models keep everything on this computer.");
    ui.add_space(6.0);
    egui::ScrollArea::vertical().id_salt("llm-page").show(ui, |ui| {
        llm_settings(ui, app, skin);
        ui.add_space(16.0);
        ui.label(RichText::new("Agentic DE Coop (MCP)").color(skin.text).size(20.0));
        note(ui, skin, "Other assistants (Claude Desktop, Cursor, any MCP client) can drive OrganCraft too: every command in this window is an MCP tool, and the bundled skills are MCP resources.");
        crate::pages::agents(ui, app, skin);
    });
}

/// Also shown in Settings > AI and Chat.
pub(crate) fn llm_settings(ui: &mut egui::Ui, app: &mut OrganCraftApp, skin: &Skin) {
    let ctx = ui.ctx().clone();
    let st = &mut app.llm;
    ui.label(RichText::new("Provider").color(skin.text).size(18.0));
    let mut changed_provider = false;
    for p in PROVIDERS {
        ui.horizontal(|ui| {
            if ui.radio(st.settings.provider == p.id, p.label).clicked()
                && st.settings.provider != p.id
            {
                st.settings.provider = p.id.to_owned();
                st.settings.model.clear();
                st.settings.base_url.clear();
                changed_provider = true;
            }
            badge(
                ui,
                skin,
                if p.local { "on this computer" } else { "cloud" },
                p.local,
            );
            match llm::key_source(p) {
                KeySource::NotNeeded => {}
                KeySource::CredentialStore => badge(ui, skin, "key in Credential Manager", true),
                KeySource::Environment => badge(
                    ui,
                    skin,
                    &format!("key from {}", p.key_env.unwrap_or("")),
                    true,
                ),
                KeySource::Missing => badge(ui, skin, "no key", false),
            }
        });
    }
    if changed_provider {
        st.models.clear();
        st.models_error = None;
        st.test_result = None;
        st.save();
    }
    let Some(prov) = llm::provider(&st.settings.provider) else {
        ui.colored_label(ERROR, "Unknown provider in llm.json; pick one above.");
        return;
    };
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Server address").color(skin.muted));
        if ui
            .add(
                egui::TextEdit::singleline(&mut st.settings.base_url)
                    .hint_text(prov.base_url)
                    .desired_width(360.0),
            )
            .labelled_by(caption.id)
            .lost_focus()
        {
            st.save();
        }
    });
    ui.add_space(8.0);
    ui.label(RichText::new("Model").color(skin.text).size(18.0));
    ui.horizontal(|ui| {
        let busy = st.models_task.is_some();
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(if busy { "Asking..." } else { "Find models" }),
            )
            .clicked()
        {
            st.find_models(&ctx);
        }
        let caption = ui.label(RichText::new("Model id").color(skin.muted));
        if ui
            .add(
                egui::TextEdit::singleline(&mut st.settings.model)
                    .hint_text("pick from the list or type an id")
                    .desired_width(320.0),
            )
            .labelled_by(caption.id)
            .lost_focus()
        {
            st.save();
        }
    });
    if let Some(e) = &st.models_error {
        ui.colored_label(ERROR, e);
    }
    if st.settings.model.trim().is_empty() {
        ui.colored_label(
            ERROR,
            "No model chosen: the chat will not send until you pick one.",
        );
    }
    if !st.models.is_empty() {
        let mut pick = None;
        egui::ScrollArea::vertical()
            .id_salt("model-list")
            .max_height(180.0)
            .show(ui, |ui| {
                for m in &st.models {
                    if ui.selectable_label(st.settings.model == *m, m).clicked() {
                        pick = Some(m.clone());
                    }
                }
            });
        if let Some(m) = pick {
            st.settings.model = m;
            st.save();
        }
    }
    ui.horizontal(|ui| {
        let caption = ui.label(RichText::new("Temperature").color(skin.muted));
        if ui
            .add(egui::Slider::new(&mut st.settings.temperature, 0.0..=1.5).fixed_decimals(2))
            .labelled_by(caption.id)
            .drag_stopped()
        {
            st.save();
        }
    });
    if let Some(env) = prov.key_env {
        ui.add_space(8.0);
        ui.label(RichText::new("API key").color(skin.text).size(18.0));
        note(ui, skin, &format!("Kept in Windows Credential Manager, never shown again. {env} in the environment also works."));
        ui.horizontal(|ui| {
            let caption = ui.label(RichText::new("New key").color(skin.muted));
            ui.add(
                egui::TextEdit::singleline(&mut st.key_input)
                    .password(true)
                    .desired_width(320.0),
            )
            .labelled_by(caption.id);
            if ui.button("Save key").clicked() {
                let key = std::mem::take(&mut st.key_input);
                st.key_message = Some(match llm::set_key(prov.id, &key) {
                    Ok(()) if key.trim().is_empty() => {
                        "Nothing to save: the field was empty.".into()
                    }
                    Ok(()) => "Key saved.".into(),
                    Err(e) => e.to_string(),
                });
            }
            if ui.button("Remove saved key").clicked() {
                st.key_message = Some(match llm::set_key(prov.id, "") {
                    Ok(()) => "Saved key removed.".into(),
                    Err(e) => e.to_string(),
                });
            }
        });
        if let Some(m) = &st.key_message {
            note(ui, skin, m);
        }
    }
    if !prov.local {
        ui.add_space(8.0);
        if ui
            .checkbox(
                &mut st.settings.cloud_ok,
                format!(
                    "Send the chat, tool results and the organ's state to {}",
                    prov.label
                ),
            )
            .changed()
        {
            st.save();
        }
        note(
            ui,
            skin,
            "Without this, the chat refuses to send to a cloud provider.",
        );
    }
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        let busy = st.test_task.is_some();
        if ui
            .add_enabled(
                !busy,
                egui::Button::new(if busy {
                    "Testing..."
                } else {
                    "Test connection"
                }),
            )
            .clicked()
        {
            let s = st.settings.clone();
            st.test_result = None;
            st.test_task = Some(Task::spawn(&ctx, move || {
                let t = std::time::Instant::now();
                let mut seq = 0;
                llm::send(
                    &s,
                    "Answer in at most five words.",
                    &[Msg::User {
                        text: "Say hello to the organ.".into(),
                    }],
                    &[],
                    &mut seq,
                )
                .map(|turn| (turn.text, t.elapsed().as_secs_f64()))
                .map_err(|e| e.to_string())
            }));
        }
        match &st.test_result {
            Some(Ok((reply, secs))) => {
                ui.label(RichText::new(format!("{secs:.1} s: {reply}")).color(skin.accent));
            }
            Some(Err(e)) => {
                ui.colored_label(ERROR, e);
            }
            None => {}
        }
    });
}
