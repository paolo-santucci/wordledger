//! The action roles of canon 8.2 (C10 to C12): one primary action per view,
//! secondary actions as egui's own button, and destructive actions in the
//! danger roles with a border. The role changes the look only; the label
//! always names the action.

use eframe::egui::{self, Stroke};
use wl_design_system::{ColorRole, STROKE};

use super::palette::color;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionRole {
    /// C11: accent fill, `on_accent` text.
    Primary,
    /// C12: `danger` text on `danger_bg`, with a `danger` border.
    Destructive,
}

/// Adds a button in `role`; disabled buttons keep egui's faded look and stay
/// readable (`disabled_alpha`).
pub fn add(ui: &mut egui::Ui, role: ActionRole, enabled: bool, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let (fill, hover, text_colour, border) = match role {
            ActionRole::Primary => (
                color(ui, ColorRole::Accent),
                color(ui, ColorRole::AccentHover),
                color(ui, ColorRole::OnAccent),
                color(ui, ColorRole::Accent),
            ),
            ActionRole::Destructive => (
                color(ui, ColorRole::DangerBg),
                color(ui, ColorRole::DangerBg),
                color(ui, ColorRole::Danger),
                color(ui, ColorRole::Danger),
            ),
        };
        let widgets = &mut ui.visuals_mut().widgets;
        for (state, fill) in [
            (&mut widgets.inactive, fill),
            (&mut widgets.hovered, hover),
            (&mut widgets.active, hover),
        ] {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            state.fg_stroke = Stroke::new(STROKE, text_colour);
            state.bg_stroke = Stroke::new(STROKE, border);
        }
        ui.add_enabled(enabled, egui::Button::new(text))
    })
    .inner
}

pub fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    add(ui, ActionRole::Primary, true, text)
}
