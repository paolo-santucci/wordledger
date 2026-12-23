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
/// readable (`disabled_alpha`). The role restyles the visuals in place: a
/// child `Ui` would give the button another id than a neutral one and keep a
/// wrapped row from wrapping.
pub fn add(ui: &mut egui::Ui, role: ActionRole, enabled: bool, text: &str) -> egui::Response {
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
    let neutral = ui.visuals().widgets.clone();
    let widgets = &mut ui.visuals_mut().widgets;
    // egui draws a focused button as `active`: its stroke stays the theme's
    // focus outline.
    let focus = widgets.active.bg_stroke;
    for (state, fill, border) in [
        (&mut widgets.inactive, fill, Stroke::new(STROKE, border)),
        (&mut widgets.hovered, hover, Stroke::new(STROKE, border)),
        (&mut widgets.active, hover, focus),
    ] {
        state.weak_bg_fill = fill;
        state.bg_fill = fill;
        state.fg_stroke = Stroke::new(STROKE, text_colour);
        state.bg_stroke = border;
    }
    let response = ui.add_enabled(enabled, egui::Button::new(text));
    ui.visuals_mut().widgets = neutral;
    response
}

pub fn primary(ui: &mut egui::Ui, text: &str) -> egui::Response {
    add(ui, ActionRole::Primary, true, text)
}
