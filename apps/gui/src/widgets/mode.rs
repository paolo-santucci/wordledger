//! The C81 workflow mode selector: three radio rows with what each allows.

use eframe::egui;
use wl_backend_api::WorkflowMode;

use crate::i18n::Catalog;

const ROWS: [(WorkflowMode, &str, &str); 3] = [
    (
        WorkflowMode::Mixed,
        "shell.mode.mixed",
        "shell.mode.mixed_effect",
    ),
    (
        WorkflowMode::Project,
        "shell.mode.project",
        "shell.mode.project_effect",
    ),
    (
        WorkflowMode::Independent,
        "shell.mode.independent",
        "shell.mode.independent_effect",
    ),
];

/// `true` when the choice changed; applying it is the owner's next step.
pub fn show(ui: &mut egui::Ui, chosen: &mut WorkflowMode, texts: &'static Catalog) -> bool {
    let before = *chosen;
    for (mode, name, effect) in ROWS {
        ui.radio_value(chosen, mode, texts.tr(name));
        ui.indent(name, |ui| ui.label(texts.tr(effect)));
    }
    before != *chosen
}
