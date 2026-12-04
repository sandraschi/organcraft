//! Skins: the colours of the console and of every panel around it.

use eframe::egui::Color32;

#[derive(Clone, Copy)]
pub(crate) struct Skin {
    pub name: &'static str,
    pub dark: bool,
    pub bg: Color32,
    pub band: Color32,
    pub text: Color32,
    pub muted: Color32,
    pub accent: Color32,
    /// Error and warning text; at least 4.5:1 on the panel band.
    pub error: Color32,
    pub knob_on: Color32,
    pub knob_off: Color32,
    pub knob_ring: Color32,
    pub knob_text: Color32,
    pub white: Color32,
    pub black: Color32,
    pub down: Color32,
    pub pedal: Color32,
    pub pedal_sharp: Color32,
    pub bed: Color32,
    pub grain: bool,
}

pub(crate) const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub(crate) const SKINS: [Skin; 3] = [
    Skin {
        name: "Baroque Console",
        dark: true,
        bg: rgb(52, 33, 21),
        band: rgb(33, 21, 14),
        text: rgb(243, 232, 205),
        muted: rgb(196, 174, 138),
        accent: rgb(218, 178, 62),
        error: rgb(255, 128, 112),
        knob_on: rgb(252, 246, 228),
        knob_off: rgb(170, 152, 122),
        knob_ring: rgb(24, 15, 10),
        knob_text: rgb(48, 28, 14),
        white: rgb(246, 239, 220),
        black: rgb(26, 18, 14),
        down: rgb(226, 170, 48),
        pedal: rgb(168, 124, 78),
        pedal_sharp: rgb(58, 38, 24),
        bed: rgb(20, 13, 9),
        grain: true,
    },
    Skin {
        name: "Dark",
        dark: true,
        bg: rgb(24, 26, 31),
        band: rgb(16, 17, 21),
        text: rgb(238, 240, 244),
        muted: rgb(170, 176, 188),
        accent: rgb(96, 176, 255),
        error: rgb(255, 122, 122),
        knob_on: rgb(236, 240, 248),
        knob_off: rgb(150, 156, 170),
        knob_ring: rgb(8, 9, 12),
        knob_text: rgb(14, 16, 22),
        white: rgb(236, 238, 242),
        black: rgb(18, 19, 23),
        down: rgb(96, 176, 255),
        pedal: rgb(150, 156, 170),
        pedal_sharp: rgb(48, 52, 62),
        bed: rgb(8, 9, 12),
        grain: false,
    },
    Skin {
        name: "Light",
        dark: false,
        bg: rgb(244, 242, 236),
        band: rgb(228, 225, 216),
        text: rgb(18, 18, 18),
        muted: rgb(62, 58, 50),
        accent: rgb(150, 84, 0),
        error: rgb(170, 24, 24),
        knob_on: rgb(255, 255, 255),
        knob_off: rgb(196, 192, 182),
        knob_ring: rgb(40, 36, 30),
        knob_text: rgb(10, 10, 10),
        white: rgb(255, 255, 255),
        black: rgb(24, 24, 24),
        down: rgb(214, 132, 20),
        pedal: rgb(186, 150, 104),
        pedal_sharp: rgb(70, 50, 30),
        bed: rgb(60, 56, 50),
        grain: false,
    },
];

/// Index of the first light skin, used by the sun and moon button.
pub(crate) fn first_light() -> usize {
    SKINS.iter().position(|s| !s.dark).unwrap_or(0)
}

/// egui visuals for a skin: panel and window fills from the skin, 1 px hairlines between
/// panels and around inputs, accent on hover, and the skin's text colour everywhere.
pub(crate) fn visuals(s: &Skin) -> eframe::egui::Visuals {
    use eframe::egui::{Stroke, Visuals};
    let mut v = if s.dark {
        Visuals::dark()
    } else {
        Visuals::light()
    };
    let hairline = s.muted.gamma_multiply(0.45);
    v.panel_fill = s.band;
    v.window_fill = s.band;
    v.extreme_bg_color = if s.dark { s.bed } else { rgb(255, 255, 255) };
    v.faint_bg_color = s.bg;
    v.override_text_color = Some(s.text);
    v.hyperlink_color = s.accent;
    // Selected tabs and buttons: a fill weak enough that the normal text keeps its contrast.
    v.selection.bg_fill = s.accent.gamma_multiply(if s.dark { 0.4 } else { 0.35 });
    v.selection.stroke = Stroke::new(1.0, s.text);
    v.window_stroke = Stroke::new(1.0, hairline);
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, hairline);
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, s.text);
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, hairline);
    v.widgets.inactive.fg_stroke = Stroke::new(1.0, s.text);
    v.widgets.hovered.bg_stroke = Stroke::new(1.5, s.accent);
    v.widgets.hovered.fg_stroke = Stroke::new(1.5, s.text);
    v.widgets.active.bg_stroke = Stroke::new(1.5, s.accent);
    v.widgets.active.fg_stroke = Stroke::new(1.5, s.text);
    if !s.dark {
        // Slider rails and checkbox wells use this fill; egui's light default is too pale to see.
        v.widgets.inactive.bg_fill = RAIL_LIGHT;
    }
    v
}

/// Rail colour for light skins, at least 3:1 against the panel (WCAG non-text contrast).
pub(crate) const RAIL_LIGHT: Color32 = rgb(120, 114, 102);

/// Relative luminance per WCAG 2.x.
fn luminance(c: Color32) -> f32 {
    let lin = |u: u8| {
        let x = f32::from(u) / 255.0;
        if x <= 0.039_28 {
            x / 12.92
        } else {
            ((x + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
}

/// WCAG contrast ratio between two colours, 1.0 to 21.0.
pub(crate) fn contrast(a: Color32, b: Color32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// Every pair of text and background a skin actually draws, with a name for reports.
pub(crate) fn text_pairs(s: &Skin) -> [(&'static str, Color32, Color32); 8] {
    [
        ("text on panel", s.text, s.band),
        ("text on console", s.text, s.bg),
        ("secondary text on panel", s.muted, s.band),
        ("secondary text on console", s.muted, s.bg),
        ("drawn knob label", s.knob_text, s.knob_on),
        ("retired knob label", s.knob_text, s.knob_off),
        ("accent on panel", s.accent, s.band),
        ("error on panel", s.error, s.band),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_skin_meets_wcag_aa_for_every_text_it_draws() {
        let mut failures = Vec::new();
        for s in &SKINS {
            for (what, fg, bg) in text_pairs(s) {
                let ratio = contrast(fg, bg);
                if ratio < 4.5 {
                    failures.push(format!("{}: {what} is {ratio:.2}:1", s.name));
                }
            }
        }
        assert!(failures.is_empty(), "below 4.5:1: {failures:?}");
    }

    #[test]
    fn contrast_matches_known_values() {
        assert!((contrast(rgb(0, 0, 0), rgb(255, 255, 255)) - 21.0).abs() < 0.01);
        assert!((contrast(rgb(119, 119, 119), rgb(255, 255, 255)) - 4.48).abs() < 0.02);
        assert!(!SKINS[first_light()].dark);
        for s in SKINS.iter().filter(|s| !s.dark) {
            assert!(contrast(RAIL_LIGHT, s.band) >= 3.0, "{} rail", s.name);
        }
    }
}
