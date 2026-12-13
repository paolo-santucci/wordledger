//! The C53 comparison of a draft with the record changed elsewhere. There is no
//! forced save: the owner keeps the draft, takes values or reloads.

use eframe::egui;

use crate::i18n::Catalog;

/// One changed field.
pub struct Difference {
    field: String,
    draft: String,
    current: String,
}

impl Difference {
    pub fn new(
        field: impl Into<String>,
        draft: impl Into<String>,
        current: impl Into<String>,
    ) -> Self {
        Self {
            field: field.into(),
            draft: draft.into(),
            current: current.into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    /// Keep every entry, to be revalidated against the current revision.
    KeepDraft,
    Reload,
    /// Replace the entry of the difference at this index.
    TakeCurrent(usize),
}

pub fn show(
    ui: &mut egui::Ui,
    differences: &[Difference],
    texts: &'static Catalog,
) -> Option<Resolution> {
    let color = ui.visuals().warn_fg_color;
    ui.colored_label(color, format!("⚠ {}", texts.tr("shell.conflict.title")));
    let mut chosen = None;
    egui::Grid::new("conflict").striped(true).show(ui, |ui| {
        ui.weak(texts.tr("shell.conflict.field"));
        ui.weak(texts.tr("shell.conflict.draft"));
        ui.weak(texts.tr("shell.conflict.current"));
        ui.end_row();
        for (index, difference) in differences.iter().enumerate() {
            ui.label(&difference.field);
            ui.label(&difference.draft);
            ui.label(&difference.current);
            let args = [("field", difference.field.as_str())];
            if ui
                .button(texts.tr_args("shell.conflict.take", &args))
                .clicked()
            {
                chosen = Some(Resolution::TakeCurrent(index));
            }
            ui.end_row();
        }
    });
    ui.horizontal(|ui| {
        if ui.button(texts.tr("shell.conflict.keep")).clicked() {
            chosen = Some(Resolution::KeepDraft);
        }
        if ui.button(texts.tr("shell.conflict.reload")).clicked() {
            chosen = Some(Resolution::Reload);
        }
    });
    chosen
}
