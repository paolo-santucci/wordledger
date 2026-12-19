//! C48: the stage of a running job and the way to cancel it. The stage is
//! text, never an invented percentage.
// UI-CANON-0.7 amendment AM-09 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): one progress row per running job above the module.

use eframe::egui;

use super::JobId;
use super::business::Board;
use crate::i18n::Catalog;
use crate::view_model::stage_text;

/// Draws a row for each running job that has announced a stage and returns the
/// job whose Cancel was pressed.
pub fn show(ui: &mut egui::Ui, board: &Board, texts: &'static Catalog) -> Option<JobId> {
    let mut asked = None;
    for job in board.running() {
        let Some(stage) = job.stages.last() else {
            continue;
        };
        ui.horizontal(|ui| {
            ui.spinner();
            ui.label(stage_text(stage, texts));
            let cancel = egui::Button::new(texts.tr("job.cancel"));
            if ui.add_enabled(!job.cancelling, cancel).clicked() {
                asked = Some(job.id);
            }
        });
    }
    asked
}
