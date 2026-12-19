//! The migration wizard (V36, V67, V68, V69): the files, their inventory, the
//! mapping found by the dry run and the staging with its stage and its cancel.
//! The reconciliation and the signoff are in the next view. Nothing here shows
//! a cell: tables, columns, rows and codes are named, and that is all the
//! backend sends.
// <!-- CANON GAP: C34 and V67 ask for a native file chooser; none reaches the
// GUI yet, so the paths of the files are typed (the backend opens them
// read-only and checks access). -->
// <!-- CANON GAP: V68 and C67 map one field per row and let the owner change it;
// the contract maps by the bundled sheet and reports it, so the mapping is shown
// and cannot be edited here. -->
// <!-- CANON GAP: V99 and the C40 needs-review cell link to the source record
// and give a reason per value; the dry run reports only how many cells need
// review, so the count is shown with its words and no link. -->

use eframe::egui;
use wl_backend_api::{
    Inventory, MappingReport, MigrationSkipReason, SourceEncoding, TableDisposition,
};

use super::staging::Run;
use super::worker::StageCell;
use super::{Act, Model};
use crate::features::{Context, Feature};
use crate::forms::flow::failed;
use crate::i18n::Catalog;
use crate::view_model::stage_text;
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::scroll;
use crate::widgets::status::{self, Tone};

/// The most problems listed; the rest is counted.
const LISTED: usize = 200;

/// C54, compact: where the owner is on the way to the signoff.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Source,
    Mapping,
    Stage,
    Signoff,
}

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        self.staging.flush(cx);
        let mut acts = Vec::new();
        ui.heading(texts.tr("migration.title"));
        steps(ui, self.step(), texts);
        let page = egui::ScrollArea::vertical()
            .scroll_source(scroll::SOURCE)
            .id_salt("migration")
            .show(ui, |ui| self.page(ui, texts, &mut acts));
        scroll::unfocusable(ui, page.id);
        if !acts.is_empty() {
            ui.ctx().request_repaint();
        }
        for act in acts {
            self.act(act, cx);
        }
    }

    /// The staged run and its report live beside the active dataset, not in
    /// it: an activation (which invalidates every module) must not hide the
    /// result of the signoff that caused it.
    fn invalidate(&mut self) {}

    /// A staging or a decision whose answer is still to come.
    fn is_saving(&self) -> bool {
        self.staging.is_running() || self.decision.is_sending()
    }
}

impl Model {
    fn step(&self) -> Step {
        if self.staging.is_staged() {
            Step::Signoff
        } else if self.source.mapping().is_some() || !matches!(self.staging.run(), Run::Idle) {
            Step::Stage
        } else if self.source.inventory().is_some() {
            Step::Mapping
        } else {
            Step::Source
        }
    }

    fn page(&mut self, ui: &mut egui::Ui, texts: &'static Catalog, acts: &mut Vec<Act>) {
        super::view_report::outcome(ui, &self.decision, texts);
        let locked = self.is_locked();
        files(ui, &mut self.source, locked, texts, acts);
        if let Some(inventory) = self.source.inventory() {
            inventory_table(ui, inventory, texts);
            check_action(ui, self.source.can_check() && !locked, texts, acts);
        }
        if self.source.is_reading() || self.source.is_checking() {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
        if let Some(failure) = self.source.failure() {
            failed(ui, failure, texts);
        }
        if let Some(mapping) = self.source.mapping() {
            mapping_report(ui, mapping, texts);
        }
        let can_stage = self.staging.can_stage(&self.source);
        stage_actions(ui, can_stage, self.staging.run(), texts, acts);
        super::view_report::reconciliation(ui, &self.staging, &mut self.decision, texts, acts);
    }
}

fn steps(ui: &mut egui::Ui, current: Step, texts: &'static Catalog) {
    let steps = [
        (Step::Source, "migration.step.source"),
        (Step::Mapping, "migration.step.mapping"),
        (Step::Stage, "migration.step.stage"),
        (Step::Signoff, "migration.step.signoff"),
    ];
    ui.horizontal_wrapped(|ui| {
        for (number, (step, name)) in (1..).zip(steps) {
            let text = format!("{number}. {}", texts.tr(name));
            if step == current {
                ui.strong(format!("▶ {text}"));
            } else if step < current {
                ui.label(format!("✔ {text}"));
            } else {
                ui.weak(text);
            }
        }
    });
    ui.separator();
}

/// The files the owner named: typed, listed, removed.
fn files(
    ui: &mut egui::Ui,
    source: &mut super::source::Source,
    locked: bool,
    texts: &'static Catalog,
    acts: &mut Vec<Act>,
) {
    ui.strong(texts.tr("migration.source.heading"));
    ui.weak(texts.tr("migration.source.hint"));
    if source.paths.is_empty() {
        ui.label(texts.tr("migration.source.none"));
    }
    let editable = !locked && !source.is_busy();
    for (index, path) in source.paths.iter().enumerate() {
        ui.horizontal(|ui| {
            ui.label(path);
            let name = texts.tr_args("migration.source.remove", &[("path", path)]);
            if ui.add_enabled(editable, egui::Button::new(name)).clicked() {
                acts.push(Act::Remove(index));
            }
        });
    }
    ui.add_enabled_ui(editable, |ui| {
        let field = Field {
            label: texts.tr("migration.source.path"),
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, field, &mut source.entry, texts);
        let add = egui::Button::new(texts.tr("migration.source.add"));
        if ui.add_enabled(source.can_add(), add).clicked() {
            acts.push(Act::Add);
        }
    });
    ui.add_space(FIELD_GAP);
    let read = egui::Button::new(texts.tr("migration.inventory.read"));
    if ui.add_enabled(source.can_read() && !locked, read).clicked() {
        acts.push(Act::ReadInventory);
    }
    ui.add_space(SECTION_GAP);
}

fn encoding_label(encoding: SourceEncoding) -> &'static str {
    match encoding {
        SourceEncoding::Cp1252 => "migration.encoding.cp1252",
        SourceEncoding::Utf16Le => "migration.encoding.utf16le",
        SourceEncoding::Utf8 => "migration.encoding.utf8",
    }
}

/// V67: what the files are, by name, size, encoding, rows and checksum.
fn inventory_table(ui: &mut egui::Ui, inventory: &Inventory, texts: &'static Catalog) {
    ui.strong(texts.tr("migration.inventory.heading"));
    egui::Grid::new("migration-inventory")
        .striped(true)
        .show(ui, |ui| {
            for head in [
                "migration.column.file",
                "migration.column.encoding",
                "migration.column.rows",
                "migration.column.size",
                "migration.column.sha256",
            ] {
                ui.strong(texts.tr(head));
            }
            ui.end_row();
            for file in &inventory.files {
                ui.label(&file.name);
                ui.label(texts.tr(encoding_label(file.encoding)));
                ui.label(file.rows.to_string());
                ui.label(file.len.to_string());
                ui.label(&file.sha256);
                ui.end_row();
            }
        });
    if !inventory.unknown_files.is_empty() {
        let count = inventory.unknown_files.len() as u64;
        let args = [("n", count.to_string())];
        let line = texts.tr_plural("migration.inventory.unknown", count, &[("n", &args[0].1)]);
        status::label(ui, Tone::Warning, &line);
        for name in &inventory.unknown_files {
            ui.label(name);
        }
    }
    ui.add_space(FIELD_GAP);
}

fn check_action(ui: &mut egui::Ui, enabled: bool, texts: &'static Catalog, acts: &mut Vec<Act>) {
    ui.weak(texts.tr("migration.check.help"));
    let check = egui::Button::new(texts.tr("migration.check.run"));
    if ui.add_enabled(enabled, check).clicked() {
        acts.push(Act::Check);
    }
    ui.add_space(SECTION_GAP);
}

fn skip_label(reason: MigrationSkipReason) -> &'static str {
    match reason {
        MigrationSkipReason::MailCredential => "migration.skip.mail_credential",
        MigrationSkipReason::FtpCredential => "migration.skip.ftp_credential",
        MigrationSkipReason::AccessPolicy => "migration.skip.access_policy",
    }
}

pub(super) fn skip_text(reason: MigrationSkipReason, texts: &'static Catalog) -> &'static str {
    texts.tr(skip_label(reason))
}

fn disposition_text(disposition: TableDisposition, texts: &'static Catalog) -> String {
    match disposition {
        TableDisposition::Mapped => texts.tr("migration.disposition.mapped").to_owned(),
        TableDisposition::PreservedOpaque => texts.tr("migration.disposition.opaque").to_owned(),
        TableDisposition::Excluded(reason) => texts.tr_args(
            "migration.disposition.excluded",
            &[("reason", skip_text(reason, texts))],
        ),
    }
}

/// The words of the code of a row. A code with none is shown as it is: it is a
/// code of the backend, never a cell.
fn code_text(code: &str, texts: &'static Catalog) -> String {
    let context = format!("migration.code.{}", code.to_ascii_lowercase());
    let text = texts.tr(&context);
    if text == context {
        code.to_owned()
    } else {
        text.to_owned()
    }
}

/// V68, V99: what the dry run found, table by table, and what needs review.
fn mapping_report(ui: &mut egui::Ui, mapping: &MappingReport, texts: &'static Catalog) {
    ui.strong(texts.tr("migration.mapping.heading"));
    egui::Grid::new("migration-tables")
        .striped(true)
        .show(ui, |ui| {
            for head in [
                "migration.column.table",
                "migration.column.handling",
                "migration.column.rows",
            ] {
                ui.strong(texts.tr(head));
            }
            ui.end_row();
            for table in &mapping.tables {
                ui.label(&table.source);
                ui.label(disposition_text(table.disposition, texts));
                ui.label(table.rows.to_string());
                ui.end_row();
            }
        });
    needs_review(ui, mapping.needs_review, texts);
    problems(ui, mapping, texts);
    ui.add_space(SECTION_GAP);
}

/// The needs-review cell of V99, as words and a mark beside the colour (C43).
fn needs_review(ui: &mut egui::Ui, cells: u64, texts: &'static Catalog) {
    if cells == 0 {
        ui.label(texts.tr("migration.review.none"));
        return;
    }
    let n = cells.to_string();
    let line = texts.tr_plural("migration.review.cells", cells, &[("n", &n)]);
    status::label(ui, Tone::Warning, &line);
    ui.weak(texts.tr("migration.review.help"));
}

fn problems(ui: &mut egui::Ui, mapping: &MappingReport, texts: &'static Catalog) {
    if mapping.problems.is_empty() {
        ui.label(texts.tr("migration.problems.none"));
        return;
    }
    let total = mapping.problems.len() as u64;
    let n = total.to_string();
    let line = texts.tr_plural("migration.problems.count", total, &[("n", &n)]);
    status::label(ui, Tone::Warning, &line);
    egui::Grid::new("migration-problems")
        .striped(true)
        .show(ui, |ui| {
            for head in [
                "migration.column.row",
                "migration.column.column",
                "migration.column.reason",
            ] {
                ui.strong(texts.tr(head));
            }
            ui.end_row();
            for problem in mapping.problems.iter().take(LISTED) {
                ui.label(problem.row.to_string());
                ui.label(&problem.column);
                ui.label(code_text(&problem.code.0, texts));
                ui.end_row();
            }
        });
    if mapping.problems.len() > LISTED {
        let more = (mapping.problems.len() - LISTED).to_string();
        ui.label(texts.tr_args("migration.problems.truncated", &[("n", &more)]));
    }
    ui.weak(texts.tr("migration.problems.no_values"));
}

/// The staging: its button, its stage and its cancel (C54), and how it ended.
fn stage_actions(
    ui: &mut egui::Ui,
    can_stage: bool,
    run: &Run,
    texts: &'static Catalog,
    acts: &mut Vec<Act>,
) {
    if can_stage {
        ui.weak(texts.tr("migration.stage.help"));
    }
    if can_stage || !matches!(run, Run::Idle) {
        let stage = egui::Button::new(texts.tr("migration.stage.run"));
        if ui.add_enabled(can_stage, stage).clicked() {
            acts.push(Act::Stage);
        }
    }
    match run {
        Run::Idle => {}
        Run::Running {
            cancelling, stages, ..
        } => running(ui, *cancelling, stages, texts, acts),
        Run::Cancelled => {
            status::label(ui, Tone::Warning, texts.tr("migration.stage.cancelled"));
        }
        Run::Failed(failure) => {
            failed(ui, *failure, texts);
            ui.label(texts.tr("migration.stage.retry_hint"));
        }
    }
    ui.add_space(SECTION_GAP);
}

fn running(
    ui: &mut egui::Ui,
    cancelling: bool,
    stages: &StageCell,
    texts: &'static Catalog,
    acts: &mut Vec<Act>,
) {
    ui.spinner();
    ui.label(texts.tr("migration.stage.running"));
    if let Some(stage) = stages.latest() {
        ui.label(stage_text(&stage, texts));
    }
    let cancel = egui::Button::new(texts.tr("migration.stage.cancel"));
    if ui.add_enabled(!cancelling, cancel).clicked() {
        acts.push(Act::CancelStage);
    }
    if cancelling {
        ui.label(texts.tr("migration.stage.cancelling"));
    }
}
