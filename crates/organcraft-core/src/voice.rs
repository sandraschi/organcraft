//! Voice tool lists and the spoken prompt for talking to the Bach persona.
//!
//! SpeechCraft runs the live session; OrganCraft supplies the persona prompt and the tools
//! allowed per mode. Only a small, safe subset of the command catalog is ever offered by voice.

use crate::bus::catalog;
use crate::chat::{system_prompt_with, tool_name};
use crate::speech::voice_for;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// What the voice session may do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VoiceMode {
    /// Talking only: read-only tools.
    Gespraech,
    /// At the console: he may also play and change the registration, after a clear yes.
    AmSpieltisch,
}

/// Where the sound goes; decides whether the microphone is gated while he speaks.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AudioMode {
    Speaker,
    Headphones,
}

/// Read-only tools offered in every mode.
pub const TALK_TOOLS: &[&str] = &[
    "craft.status",
    "organ.console",
    "organ.info",
    "player.status",
    "midi.list",
    "midi.info",
    "demo.list",
    "registration.presets",
    "registration.preview",
    "music.catalogue",
    "organs.catalogue",
    "temperament.table",
    "organcraft.skill_list",
    "organcraft.skill_read",
];

/// Tools added in `AmSpieltisch` mode.
pub const PLAY_EXTRA_TOOLS: &[&str] = &[
    "demo.play",
    "midi.play",
    "player.stop",
    "player.pause",
    "player.tempo",
    "registration.apply",
    "stop.set",
    "stop.set_all",
    "coupler.set",
    "tremulant.set",
    "enclosure.set",
    "key.play",
    "engine.panic",
];

fn ids_for(mode: VoiceMode) -> Vec<&'static str> {
    let mut ids: Vec<&'static str> = TALK_TOOLS.to_vec();
    if mode == VoiceMode::AmSpieltisch {
        ids.extend_from_slice(PLAY_EXTRA_TOOLS);
    }
    ids
}

/// Every voice tool (TALK plus PLAY) as `{name, command, description, parameters}`.
pub fn voice_tools() -> Vec<Value> {
    ids_for(VoiceMode::AmSpieltisch)
        .into_iter()
        .filter_map(|id| catalog().iter().find(|c| c.id == id))
        .map(|c| {
            let note = if c.read_only() {
                "read-only"
            } else {
                "changes something"
            };
            json!({
                "name": tool_name(c.id),
                "command": c.id,
                "description": format!("{} ({note})", c.label),
                "parameters": c.input_schema(),
            })
        })
        .collect()
}

/// Tool names the model may call in `mode`.
pub fn allowed_names(mode: VoiceMode) -> Vec<String> {
    ids_for(mode).into_iter().map(tool_name).collect()
}

/// The persona prompt plus a German addendum for spoken conversation.
pub fn voice_system_prompt(state: &str, mode: VoiceMode) -> String {
    let style = voice_for("bach").style;
    let mut p = system_prompt_with(state, "bach");
    p.push_str("\n\n");
    p.push_str("SPRECHMODUS. Du sprichst jetzt mit dem Nutzer, du schreibst nicht. ");
    p.push_str("Sprich in der Sprache deiner Zeit, im frühen achtzehnten Jahrhundert, also in altem Deutsch im Kanzleistil, ");
    p.push_str("und bleibe dabei, es sei denn, der Nutzer bittet dich, die Sprache zu wechseln. ");
    p.push_str("Sprich niemals Listen, Aufzählungszeichen, Überschriften oder Markup aus; sprich in ganzen Sätzen. ");
    p.push_str("Antworte in zwei oder drei Sätzen, außer der Nutzer verlangt ausdrücklich mehr. ");
    p.push_str(&format!(
        "Deine Stimme ist tief, ruhig und unhastig (Vorgabe: {style}). "
    ));
    p.push_str("Bevor du ein Werkzeug aufrufst, das lange dauert, sage ein kurzes Wort, etwa dass du es gleich tust. ");
    p.push_str(&format!("{}\n", mode_rules(mode)));
    p
}

fn mode_rules(mode: VoiceMode) -> &'static str {
    match mode {
        VoiceMode::Gespraech => {
            "GESPRÄCH. Du darfst mit deinen Werkzeugen nachschlagen (Zustand, Stücke, Registrierungen, Wissen), \
             dann beschreiben, erklären und Vorschläge machen, aber du darfst nichts spielen und nichts ändern; \
             in diesem Modus stehen dir nur Werkzeuge zum Nachschlagen zur Verfügung."
        }
        VoiceMode::AmSpieltisch => {
            "AM SPIELTISCH. Frage, bevor du etwas spielst oder am Spieltisch änderst, \
             und handle erst nach einem klaren Ja des Nutzers. Ohne dieses Ja bleibst du bei Vorschlägen. \
             Anhalten ist davon ausgenommen: Sagt der Nutzer Stopp, oder klingt etwas falsch, \
             halte sofort an (player_stop oder engine_panic), ohne vorher zu fragen."
        }
    }
}

/// One German line sent to the model when the mode is switched.
pub fn mode_note(mode: VoiceMode) -> String {
    match mode {
        VoiceMode::Gespraech => "Der Nutzer hat auf Gespräch umgestellt: Du darfst weiterhin mit deinen Werkzeugen nachschlagen, erklären und vorschlagen, aber nichts spielen und nichts ändern.".to_string(),
        VoiceMode::AmSpieltisch => "Der Nutzer hat auf Am Spieltisch umgestellt: Du darfst spielen und die Registrierung ändern, aber erst nach einem klaren Ja.".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bus::catalog;

    #[test]
    fn every_voice_tool_exists_in_the_catalog() {
        for id in TALK_TOOLS.iter().chain(PLAY_EXTRA_TOOLS) {
            assert!(catalog().iter().any(|c| c.id == *id), "missing {id}");
        }
    }

    #[test]
    fn talk_tools_are_all_read_only() {
        for id in TALK_TOOLS {
            let spec = catalog().iter().find(|c| c.id == *id).unwrap();
            assert!(spec.read_only(), "{id} changes something");
        }
    }

    #[test]
    fn dangerous_commands_are_never_offered() {
        for id in [
            "midi.delete",
            "midi.import",
            "midi.update",
            "music.download",
            "music.refresh",
            "capture.record_start",
            "sampleset.create",
            "llm.select",
            "speech.say",
            "organ.load",
            "engine.gain",
            "key.press",
        ] {
            assert!(
                voice_tools().iter().all(|t| t["command"] != id),
                "{id} offered"
            );
        }
    }

    #[test]
    fn allowed_names_follow_the_mode() {
        let talk = allowed_names(VoiceMode::Gespraech);
        assert_eq!(talk.len(), 14);
        for id in PLAY_EXTRA_TOOLS {
            assert!(!talk.contains(&crate::chat::tool_name(id)));
        }
        assert_eq!(allowed_names(VoiceMode::AmSpieltisch).len(), 27);
        assert_eq!(voice_tools().len(), 27);
    }

    #[test]
    fn voice_prompt_is_bach_spoken_and_mode_aware() {
        let p = voice_system_prompt("x", VoiceMode::AmSpieltisch);
        assert!(p.contains("Kanzleistil"));
        assert!(p.contains("zwei oder drei"));
        assert!(p.contains("erst nach einem klaren Ja"));
        assert!(p.contains("halte sofort an"));
        assert!(!p.contains('\u{2014}'));
        let g = voice_system_prompt("x", VoiceMode::Gespraech);
        assert!(!g.contains("erst nach einem klaren Ja"));
        assert!(g.contains("mit deinen Werkzeugen nachschlagen"));
        assert!(mode_note(VoiceMode::Gespraech).contains("nachschlagen"));
        assert!(!g.contains('\u{2014}'));
        assert!(!mode_note(VoiceMode::Gespraech).contains('\u{2014}'));
    }

    #[test]
    fn modes_use_the_wire_names() {
        assert_eq!(
            serde_json::to_value(VoiceMode::AmSpieltisch).unwrap(),
            "am_spieltisch"
        );
        assert_eq!(
            serde_json::to_value(VoiceMode::Gespraech).unwrap(),
            "gespraech"
        );
        assert_eq!(
            serde_json::to_value(AudioMode::Headphones).unwrap(),
            "headphones"
        );
    }
}
