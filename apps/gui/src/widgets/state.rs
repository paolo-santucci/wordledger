//! What a list or a record shows instead of its content (C47, C48, C74). The
//! four cases never share a text.

use eframe::egui;

use super::metrics::{EMPTY_TEXT_WIDTH, SECTION_GAP};
use crate::i18n::Catalog;
use crate::messages::Failure;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Panel {
    Loading,
    /// Busy, denied and unavailable keep their own message.
    Error(Failure),
    NoData,
    /// The search and the filters stay as they are.
    NoMatches,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PanelAction {
    Create,
    Retry,
}

/// `create` is the label of the one action of an empty list.
pub fn show(
    ui: &mut egui::Ui,
    panel: Panel,
    create: Option<&str>,
    texts: &'static Catalog,
) -> Option<PanelAction> {
    ui.vertical_centered(|ui| {
        ui.set_max_width(EMPTY_TEXT_WIDTH);
        ui.add_space(SECTION_GAP);
        match panel {
            Panel::Loading => {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
                None
            }
            Panel::Error(failure) => error(ui, failure, texts),
            Panel::NoData => {
                ui.strong(texts.tr("shell.state.no_data"));
                let clicked = create.is_some_and(|label| ui.button(label).clicked());
                clicked.then_some(PanelAction::Create)
            }
            Panel::NoMatches => {
                ui.strong(texts.tr("shell.state.no_matches"));
                None
            }
        }
    })
    .inner
}

/// The C74 error with its one next action.
pub fn error(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) -> Option<PanelAction> {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
    let retry = ui.button(texts.tr("shell.state.retry")).clicked();
    retry.then_some(PanelAction::Retry)
}
