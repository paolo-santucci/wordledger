//! The C51 confirmation: Cancel has the focus, Escape cancels and Enter never
//! accepts. The buttons follow the Windows order on every platform: the action
//! first, Cancel rightmost (owner decision, 19 December 2026). Cancel is still
//! first in Tab order, as in the startup and backup screens.

use eframe::egui;

use super::button::{self, ActionRole};
use super::palette::{SECTION, styled};
use crate::i18n::Catalog;

pub struct Confirmation<'a> {
    pub id: &'static str,
    pub title: &'a str,
    pub consequences: &'a [&'a str],
    pub accept: &'a str,
    /// Destructive for an action that removes or ends something.
    pub role: ActionRole,
}

/// `focus` is set when the dialog opens and cleared here. `Some(true)`
/// accepts, `Some(false)` cancels.
pub fn show(
    ctx: &egui::Context,
    dialog: &Confirmation,
    focus: &mut bool,
    texts: &'static Catalog,
) -> Option<bool> {
    let first = std::mem::take(focus);
    let modal = egui::Modal::new(egui::Id::new(dialog.id)).show(ctx, |ui| {
        ui.label(styled(ui, dialog.title, SECTION));
        for line in dialog.consequences {
            ui.label(*line);
        }
        ui.add_space(super::metrics::FIELD_GAP);
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let cancel = ui.button(texts.tr("policy.confirm.cancel"));
            if first {
                cancel.request_focus();
            }
            let accept = button::add(ui, dialog.role, true, dialog.accept).clicked();
            let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            let accepted = (accept && !by_enter).then_some(true);
            accepted.or(cancel.clicked().then_some(false))
        })
        .inner
    });
    if first {
        ctx.request_repaint();
    }
    modal
        .inner
        .or_else(|| modal.should_close().then_some(false))
}
