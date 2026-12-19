//! The C53 comparison of a draft with the record changed elsewhere. There is no
//! forced save: the owner keeps the draft, takes values or reloads.

use eframe::egui;

use crate::i18n::Catalog;

/// One changed field.
#[derive(Debug, Clone, PartialEq, Eq)]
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

/// The conflict of one open record: the revision it was found against, once
/// the record has been read again, and what differs from the draft. Each open
/// record holds its own, so another record is never put in conflict (C53, V73).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Conflict {
    current_revision: Option<i64>,
    differences: Vec<Difference>,
}

impl Conflict {
    /// The record as read again: what to compare and the revision a kept draft
    /// is revalidated against.
    pub fn compared(&mut self, revision: i64, differences: Vec<Difference>) {
        self.current_revision = Some(revision);
        self.differences = differences;
    }

    pub fn current_revision(&self) -> Option<i64> {
        self.current_revision
    }

    pub fn differences(&self) -> &[Difference] {
        &self.differences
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
    show_titled(
        ui,
        texts.tr("shell.conflict.title"),
        "conflict",
        differences,
        texts,
    )
}

/// The comparison of one named open record; its grid id is its own.
pub fn show_record(
    ui: &mut egui::Ui,
    record: &str,
    differences: &[Difference],
    texts: &'static Catalog,
) -> Option<Resolution> {
    let title = texts.tr_args("shell.conflict.title_record", &[("record", record)]);
    show_titled(ui, &title, ("conflict", record), differences, texts)
}

fn show_titled(
    ui: &mut egui::Ui,
    title: &str,
    grid_id: impl std::hash::Hash,
    differences: &[Difference],
    texts: &'static Catalog,
) -> Option<Resolution> {
    let color = ui.visuals().warn_fg_color;
    ui.colored_label(color, format!("⚠ {title}"));
    let mut chosen = None;
    egui::Grid::new(grid_id).striped(true).show(ui, |ui| {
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
