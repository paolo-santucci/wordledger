//! A status as words with a dot; the colour never carries it alone (C43).

use eframe::egui;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    Neutral,
    Warning,
    Danger,
}

pub fn label(ui: &mut egui::Ui, tone: Tone, text: &str) -> egui::Response {
    let visuals = ui.visuals();
    let color = match tone {
        Tone::Neutral => visuals.text_color(),
        Tone::Warning => visuals.warn_fg_color,
        Tone::Danger => visuals.error_fg_color,
    };
    let mark = if tone == Tone::Neutral { "●" } else { "⚠" };
    ui.colored_label(color, format!("{mark} {text}"))
}
