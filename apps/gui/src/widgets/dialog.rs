//! The C51 confirmation: Cancel has the focus, Escape cancels and Enter never
//! accepts.

use eframe::egui;

use crate::i18n::Catalog;

pub struct Confirmation<'a> {
    pub id: &'static str,
    pub title: &'a str,
    pub consequences: &'a [&'a str],
    pub accept: &'a str,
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
        ui.strong(dialog.title);
        for line in dialog.consequences {
            ui.label(*line);
        }
        ui.horizontal(|ui| {
            let cancel = ui.button(texts.tr("policy.confirm.cancel"));
            if first {
                cancel.request_focus();
            }
            let accept = ui.button(dialog.accept).clicked();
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
