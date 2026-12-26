//! Every action the window offers, in one table. The menu bar, the command palette, the
//! keyboard shortcut sheet and the shortcut handler are all generated from `ACTIONS`, so they
//! cannot drift apart. `command` names the catalog command an action runs through
//! (`Session::execute`), and a test checks that each one exists.

use eframe::egui::{Key, KeyboardShortcut, Modifiers};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Action {
    OpenOrgan,
    Rescan,
    Quit,
    Preferences,
    Undo,
    Redo,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    ToggleTabBar,
    ToggleTheme,
    DrawAllStops,
    RetireAllStops,
    CouplersOff,
    TremulantsOff,
    RestoreCombinations,
    Panic,
    TestNote,
    VolumeUp,
    VolumeDown,
    AudioInputs,
    CaptureGuide,
    ShowConsole,
    ShowLibrary,
    ShowMidi,
    ShowMusic,
    ShowDemo,
    ShowOrgans,
    ShowLlm,
    ShowScore,
    ShowOrgan,
    ShowSampleSet,
    ToggleChat,
    VoiceStart,
    VoiceStop,
    VoiceTalk,
    PlayPause,
    StopPlayback,
    BundledSkills,
    ShowHelpCenter,
    CommandPalette,
    KeyboardShortcuts,
    Welcome,
    Setup,
    GettingStarted,
    Usage,
    Tips,
    Pitfalls,
    Planned,
    OtherCrafts,
    Licenses,
    About,
}

pub(crate) struct ActionInfo {
    pub action: Action,
    pub menu: &'static str,
    pub label: &'static str,
    pub shortcut: Option<KeyboardShortcut>,
    /// egui already handles this shortcut itself (zoom); we only show it.
    pub builtin_shortcut: bool,
    /// Catalog command this action runs through, if it changes the organ or the engine.
    pub command: Option<&'static str>,
    /// Needs a loaded organ.
    pub needs_organ: bool,
    /// Draw a separator in the menu before this item.
    pub separator_before: bool,
    /// A key held down, not pressed: the voice panel reads its down and up, so the shortcut
    /// handler leaves it alone.
    pub hold: bool,
}

const fn sc(modifiers: Modifiers, key: Key) -> Option<KeyboardShortcut> {
    Some(KeyboardShortcut::new(modifiers, key))
}

const CTRL: Modifiers = Modifiers::COMMAND;
const CTRL_SHIFT: Modifiers = Modifiers {
    alt: false,
    ctrl: false,
    shift: true,
    mac_cmd: false,
    command: true,
};
const NONE: Modifiers = Modifiers::NONE;
const SHIFT: Modifiers = Modifiers::SHIFT;

/// Held down to talk to Johann Sebastian in loudspeaker mode (F9 opens the Score page).
pub(crate) const TALK_KEY: Key = Key::F12;

const fn a(
    action: Action,
    menu: &'static str,
    label: &'static str,
    shortcut: Option<KeyboardShortcut>,
) -> ActionInfo {
    ActionInfo {
        action,
        menu,
        label,
        shortcut,
        builtin_shortcut: false,
        command: None,
        needs_organ: false,
        separator_before: false,
        hold: false,
    }
}

impl ActionInfo {
    const fn cmd(mut self, id: &'static str) -> Self {
        self.command = Some(id);
        self
    }
    const fn organ(mut self) -> Self {
        self.needs_organ = true;
        self
    }
    const fn sep(mut self) -> Self {
        self.separator_before = true;
        self
    }
    const fn builtin(mut self) -> Self {
        self.builtin_shortcut = true;
        self
    }
    const fn hold(mut self) -> Self {
        self.hold = true;
        self
    }
}

/// Menus in order, left to right: front bookend, the organ's own menus, tail bookend.
pub(crate) const MENUS: [&str; 8] = [
    "File",
    "Edit",
    "View",
    "Registration",
    "Play",
    "Capture",
    "Window",
    "Help",
];

pub(crate) const ACTIONS: &[ActionInfo] = &[
    a(Action::OpenOrgan, "File", "Open Organ...", sc(CTRL, Key::O)).cmd("organ.load"),
    a(Action::Rescan, "File", "Rescan Organ Folders", None),
    a(Action::Quit, "File", "Quit", sc(CTRL, Key::Q)).sep(),
    a(Action::Undo, "Edit", "Undo Stop Change", sc(CTRL, Key::Z))
        .cmd("combo.undo")
        .organ(),
    a(Action::Redo, "Edit", "Redo Stop Change", sc(CTRL, Key::Y))
        .cmd("combo.redo")
        .organ(),
    a(
        Action::Preferences,
        "Edit",
        "Preferences...",
        sc(CTRL, Key::Comma),
    )
    .sep(),
    a(Action::ZoomIn, "View", "Zoom In", sc(CTRL, Key::Plus)).builtin(),
    a(Action::ZoomOut, "View", "Zoom Out", sc(CTRL, Key::Minus)).builtin(),
    a(
        Action::ZoomReset,
        "View",
        "Reset Zoom (100%)",
        sc(CTRL, Key::Num0),
    )
    .builtin(),
    a(
        Action::ToggleTabBar,
        "View",
        "Show Tab Bar",
        sc(CTRL, Key::B),
    )
    .sep(),
    a(
        Action::ToggleTheme,
        "View",
        "Toggle Light / Dark",
        sc(CTRL_SHIFT, Key::L),
    ),
    a(
        Action::DrawAllStops,
        "Registration",
        "Draw All Stops",
        sc(CTRL_SHIFT, Key::A),
    )
    .cmd("stop.set_all")
    .organ(),
    a(
        Action::RetireAllStops,
        "Registration",
        "Retire All Stops",
        sc(CTRL_SHIFT, Key::C),
    )
    .cmd("stop.set_all")
    .organ(),
    a(
        Action::CouplersOff,
        "Registration",
        "All Couplers Off",
        None,
    )
    .cmd("coupler.set")
    .organ()
    .sep(),
    a(
        Action::TremulantsOff,
        "Registration",
        "All Tremulants Off",
        None,
    )
    .cmd("tremulant.set")
    .organ(),
    a(
        Action::RestoreCombinations,
        "Registration",
        "Restore the Organ's Own Combinations...",
        None,
    )
    .cmd("combo.load_odf")
    .organ()
    .sep(),
    a(
        Action::Panic,
        "Play",
        "Panic: Release All Keys",
        sc(NONE, Key::Escape),
    )
    .cmd("engine.panic"),
    a(
        Action::TestNote,
        "Play",
        "Test Note (Middle C, 1 s)",
        sc(CTRL, Key::T),
    )
    .cmd("key.press")
    .organ(),
    a(
        Action::PlayPause,
        "Play",
        "Pause / Resume Playback",
        sc(CTRL, Key::P),
    )
    .cmd("player.pause")
    .sep(),
    a(
        Action::StopPlayback,
        "Play",
        "Stop Playback",
        sc(CTRL, Key::Period),
    )
    .cmd("player.stop"),
    a(
        Action::VolumeUp,
        "Play",
        "Volume Up",
        sc(CTRL, Key::ArrowUp),
    )
    .sep(),
    a(
        Action::VolumeDown,
        "Play",
        "Volume Down",
        sc(CTRL, Key::ArrowDown),
    ),
    a(Action::AudioInputs, "Capture", "Audio Inputs...", None).cmd("capture.inputs"),
    a(
        Action::CaptureGuide,
        "Capture",
        "How to Sample an Organ...",
        None,
    ),
    a(Action::ShowConsole, "Window", "Console", sc(NONE, Key::F2)),
    a(Action::ShowLibrary, "Window", "Library", sc(NONE, Key::F3)),
    a(Action::ShowMidi, "Window", "MIDI", sc(NONE, Key::F4)),
    a(Action::ShowMusic, "Window", "Music", sc(NONE, Key::F5)),
    a(Action::ShowDemo, "Window", "Demo", sc(NONE, Key::F6)),
    a(
        Action::ShowOrgans,
        "Window",
        "Find Organs",
        sc(NONE, Key::F7),
    ),
    a(Action::ShowLlm, "Window", "LLM & AI", sc(NONE, Key::F8)),
    a(Action::ShowScore, "Window", "Score", sc(NONE, Key::F9)),
    a(Action::ShowOrgan, "Window", "Organ", sc(NONE, Key::F10)),
    a(
        Action::ShowSampleSet,
        "Window",
        "Sample Set",
        sc(NONE, Key::F11),
    ),
    a(
        Action::ToggleChat,
        "Window",
        "Chat Sidebar",
        sc(CTRL, Key::J),
    )
    .sep(),
    a(
        Action::VoiceStart,
        "Window",
        "Talk to Johann Sebastian",
        None,
    )
    .cmd("voice.start")
    .sep(),
    a(Action::VoiceStop, "Window", "End Voice Conversation", None).cmd("voice.stop"),
    a(
        Action::VoiceTalk,
        "Window",
        "Hold to Talk",
        sc(NONE, TALK_KEY),
    )
    .hold(),
    a(
        Action::ShowHelpCenter,
        "Window",
        "Help Center",
        sc(SHIFT, Key::F1),
    ),
    a(
        Action::CommandPalette,
        "Help",
        "Command Palette...",
        sc(CTRL, Key::K),
    ),
    a(
        Action::KeyboardShortcuts,
        "Help",
        "Keyboard Shortcuts...",
        sc(NONE, Key::F1),
    ),
    a(Action::Welcome, "Help", "Welcome Screen...", None).sep(),
    a(Action::Setup, "Help", "Setup...", None),
    a(Action::GettingStarted, "Help", "Getting Started...", None),
    a(Action::Usage, "Help", "Usage (GUI, CLI & MCP)...", None),
    a(Action::Tips, "Help", "Tips & Tricks...", None),
    a(
        Action::Pitfalls,
        "Help",
        "Common Pitfalls & Safety...",
        None,
    ),
    a(Action::Planned, "Help", "Planned Extensions...", None),
    a(Action::BundledSkills, "Help", "Bundled Skills...", None),
    a(Action::OtherCrafts, "Help", "Other Crafts...", None),
    a(Action::Licenses, "Help", "Licenses & Notices...", None).sep(),
    a(Action::About, "Help", "About OrganCraft", None),
];

/// Second shortcuts the standard asks for, handled like the first.
pub(crate) const ALIASES: &[(KeyboardShortcut, Action)] = &[
    (
        KeyboardShortcut::new(CTRL_SHIFT, Key::P),
        Action::CommandPalette,
    ),
    (KeyboardShortcut::new(CTRL_SHIFT, Key::Z), Action::Redo),
    (
        KeyboardShortcut::new(CTRL, Key::Slash),
        Action::KeyboardShortcuts,
    ),
    (KeyboardShortcut::new(CTRL, Key::Equals), Action::ZoomIn),
];

pub(crate) fn info(action: Action) -> Option<&'static ActionInfo> {
    ACTIONS.iter().find(|i| i.action == action)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_action_is_in_a_known_menu_once_and_every_menu_has_items() {
        for i in ACTIONS {
            assert!(
                MENUS.contains(&i.menu),
                "{} is in unknown menu {}",
                i.label,
                i.menu
            );
            assert_eq!(
                ACTIONS.iter().filter(|o| o.action == i.action).count(),
                1,
                "{:?} listed twice",
                i.action
            );
        }
        for m in MENUS {
            assert!(
                m == "Edit" || ACTIONS.iter().any(|i| i.menu == m),
                "{m} is empty"
            );
        }
    }

    #[test]
    fn every_command_an_action_names_exists_in_the_catalog() {
        for i in ACTIONS {
            if let Some(id) = i.command {
                assert!(
                    organcraft_core::bus::find(id).is_some(),
                    "{} names {id}, which is not a catalog command",
                    i.label
                );
            }
        }
    }

    #[test]
    fn no_two_actions_share_a_shortcut() {
        let mut all: Vec<KeyboardShortcut> = ACTIONS.iter().filter_map(|i| i.shortcut).collect();
        all.extend(ALIASES.iter().map(|(s, _)| *s));
        for (n, s) in all.iter().enumerate() {
            assert!(
                all.iter().skip(n + 1).all(|o| o != s),
                "shortcut used twice: {s:?}"
            );
        }
    }
}
