//! The canon colour roles (ui-design-bible 2.2) the window uses so far: the
//! keyboard focus stroke and the warning and danger text of every status.
//! Light and dark are complete themes; a role is never derived by inverting.
// <!-- CANON GAP: the canon asks for typed `ColorRole` names behind the whole
// theme; only these roles are wired, the other surfaces keep the egui defaults.
// Recorded for TASK-111. -->

use eframe::egui::{self, Color32};

/// A role with its value in each theme.
#[derive(Debug, Clone, Copy)]
pub struct Role {
    pub light: Color32,
    pub dark: Color32,
}

impl Role {
    pub const fn hex(light: u32, dark: u32) -> Self {
        Self {
            light: rgb(light),
            dark: rgb(dark),
        }
    }

    pub const fn of(self, dark_mode: bool) -> Color32 {
        if dark_mode { self.dark } else { self.light }
    }
}

const fn rgb(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const FOCUS: Role = Role::hex(0x176B73, 0x83D5D4);
pub const WARNING: Role = Role::hex(0x87530D, 0xF1C477);
pub const DANGER: Role = Role::hex(0xA82A3C, 0xFFA2AE);

/// The width of the focus outline, in logical points.
pub const FOCUS_WIDTH: f32 = 2.0;

pub fn focus(dark_mode: bool) -> Color32 {
    FOCUS.of(dark_mode)
}

/// Makes the status text of both themes the canon roles, so that every
/// `warn_fg_color` and `error_fg_color` of the views meets 4.5:1.
pub fn install(ctx: &egui::Context) {
    for (theme, dark) in [(egui::Theme::Light, false), (egui::Theme::Dark, true)] {
        ctx.style_mut_of(theme, |style| {
            style.visuals.warn_fg_color = WARNING.of(dark);
            style.visuals.error_fg_color = DANGER.of(dark);
        });
    }
}

/// Draws the outline round the control that has the keyboard focus: an
/// independent 2 pt stroke, offset outside the control so that it stays
/// visible over hover, selection and error states (canon 2.2). It follows the
/// part of the control that is on screen, never its clipped-away remainder.
pub fn paint_focus(ctx: &egui::Context) {
    let Some(id) = ctx.memory(|memory| memory.focused()) else {
        return;
    };
    let Some(response) = ctx.read_response(id) else {
        return;
    };
    let shown = response.interact_rect;
    if !shown.is_positive() {
        return;
    }
    let layer = egui::LayerId::new(egui::Order::Foreground, egui::Id::new("focus-outline"));
    let stroke = egui::Stroke::new(FOCUS_WIDTH, focus(ctx.style().visuals.dark_mode));
    ctx.layer_painter(layer).rect_stroke(
        shown.expand(FOCUS_WIDTH / 2.0),
        2.0,
        stroke,
        egui::StrokeKind::Middle,
    );
}
