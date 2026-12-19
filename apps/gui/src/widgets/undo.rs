//! The undo toast (C49, UI-CANON-0.8 AM-15): after an action the backend can
//! reverse, a non-blocking line names what happened and offers Undo instead of
//! asking first. It closes by itself after `SECONDS`, on Dismiss, or when the
//! owner leaves the record. Ctrl+Z undoes while no text field has the focus.

use eframe::egui;
use wl_design_system::{ColorRole, RADIUS_PANEL, STROKE};

use super::palette::color;
use crate::i18n::Catalog;

/// How long the toast stays, in seconds.
pub const SECONDS: f64 = 8.0;

/// What the toast undoes, with the words that name it.
#[derive(Debug, Clone, PartialEq)]
pub struct Toast<T> {
    pub text: String,
    pub action: T,
    /// The time it was first drawn; it counts from there.
    shown_at: Option<f64>,
}

impl<T> Toast<T> {
    pub fn new(text: String, action: T) -> Self {
        Self {
            text,
            action,
            shown_at: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Event {
    Undo,
    /// Dismissed by the owner or timed out.
    Close,
}

pub fn show<T>(ui: &mut egui::Ui, toast: &mut Toast<T>, texts: &'static Catalog) -> Option<Event> {
    let now = ui.input(|input| input.time);
    let shown_at = *toast.shown_at.get_or_insert(now);
    let left = SECONDS - (now - shown_at);
    if left <= 0.0 {
        return Some(Event::Close);
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(left));
    let by_key = !ui.ctx().wants_keyboard_input()
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::Z));
    let frame = egui::Frame::new()
        .fill(color(ui, ColorRole::InfoBg))
        .stroke(egui::Stroke::new(STROKE, color(ui, ColorRole::Line)))
        .corner_radius(RADIUS_PANEL)
        .inner_margin(egui::Margin::symmetric(12, 6));
    let chosen = frame
        .show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.colored_label(color(ui, ColorRole::Info), &toast.text);
                let undo = ui
                    .button(texts.tr("shell.undo.action"))
                    .on_hover_text(texts.tr("shell.undo.shortcut"))
                    .clicked();
                let close = ui.button(texts.tr("shell.undo.dismiss")).clicked();
                (undo || by_key)
                    .then_some(Event::Undo)
                    .or(close.then_some(Event::Close))
            })
            .inner
        })
        .inner;
    ui.add_space(super::metrics::FIELD_GAP);
    chosen
}
