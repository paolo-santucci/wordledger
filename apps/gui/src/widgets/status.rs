//! A status as words with a mark; the colour never carries it alone (C43):
//! each tone has its own mark, so a status reads the same in grey scale.

use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    /// Verified, complete or settled (canon `success`).
    Success,
    Warning,
    Danger,
}

impl Tone {
    /// The mark drawn before the words. Every mark is in a bundled font.
    pub const fn mark(self) -> &'static str {
        match self {
            Self::Neutral => "\u{25CF}",
            Self::Success => "\u{2713}",
            Self::Warning => "\u{26A0}",
            Self::Danger => "\u{2716}",
        }
    }
}

pub fn label(ui: &mut egui::Ui, tone: Tone, text: &str) -> egui::Response {
    let visuals = ui.visuals();
    let color = match tone {
        Tone::Neutral => visuals.text_color(),
        Tone::Success => super::palette::color(ui, wl_design_system::ColorRole::Success),
        Tone::Warning => visuals.warn_fg_color,
        Tone::Danger => visuals.error_fg_color,
    };
    ui.colored_label(color, format!("{} {text}", tone.mark()))
}
