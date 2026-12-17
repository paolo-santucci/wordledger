//! The import wizard (V84, V133): the file and its choices, the mapping of its
//! columns, the dry run report and the run. The report names rows, columns and
//! codes; the backend sends nothing else, so nothing else can be shown.
// <!-- CANON GAP: V84 and V133 offer saved scenarios, an encoding, an
// insert/update policy and a duplicate policy; the contract has none of them
// (scenarios create records, a retry skips what is done). -->
// <!-- CANON GAP: C54 shows progress; an import reports no stage or row count,
// so a running import shows a spinner and the cancel action. -->

use eframe::egui;
use wl_backend_api::{ImportRunReport, ImportScenario};

use super::Act;
use super::import::{DATE_ORDERS, FORMATS, Import, Intent, NumberFormat, Run, Stage};
use super::targets::{SCENARIOS, scenario_label};
use super::view::choose;
use crate::forms::flow::failed;
use crate::i18n::Catalog;
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::status::{self, Tone};

/// The most rejected rows listed; the rest is counted.
const LISTED: usize = 200;

pub fn show(ui: &mut egui::Ui, import: &mut Import, texts: &'static Catalog, acts: &mut Vec<Act>) {
    steps(ui, import.stage(), texts);
    let locked = import.is_running();
    let changed = ui
        .add_enabled_ui(!locked, |ui| entries(ui, import, texts))
        .inner;
    if changed {
        import.edited();
    }
    ui.add_space(SECTION_GAP);
    actions(ui, import, texts, acts);
    if import.is_checking() {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    if let Some(failure) = import.dry_failure() {
        failed(ui, failure, texts);
    }
    if let Some(report) = import.report() {
        dry_run_report(ui, report, texts);
    }
    run_state(ui, import, texts, acts);
}

/// C54, compact: the stages in order, the current one marked in words.
fn steps(ui: &mut egui::Ui, current: Stage, texts: &'static Catalog) {
    let stages = [
        (Stage::Source, "transfer.step.source"),
        (Stage::Mapping, "transfer.step.mapping"),
        (Stage::Check, "transfer.step.check"),
        (Stage::Result, "transfer.step.result"),
    ];
    ui.horizontal_wrapped(|ui| {
        for (number, (stage, name)) in (1..).zip(stages) {
            let text = format!("{number}. {}", texts.tr(name));
            if stage == current {
                ui.strong(format!("▶ {text}"));
            } else if stage < current {
                ui.label(format!("✔ {text}"));
            } else {
                ui.weak(text);
            }
        }
    });
    ui.separator();
}

/// Draws every entry; whether one changed.
fn entries(ui: &mut egui::Ui, import: &mut Import, texts: &'static Catalog) -> bool {
    let mut changed = false;
    ui.strong(texts.tr("transfer.step.source"));
    let file = texts.tr("transfer.import.file");
    let field = Field {
        label: file,
        required: true,
        error: None,
        focus: false,
    };
    changed |= form::text(ui, field, &mut import.path, texts).changed();
    ui.weak(texts.tr("transfer.import.file_hint"));
    ui.add_space(FIELD_GAP);
    let label = texts.tr("transfer.format.label");
    if let Some(format) = choose(ui, label, &FORMATS, Some(import.format), texts) {
        import.format = format;
        changed = true;
    }
    if import.format == wl_backend_api::TabularFormat::Xlsx {
        let sheet = Field {
            label: texts.tr("transfer.import.sheet"),
            required: false,
            error: None,
            focus: false,
        };
        changed |= form::text(ui, sheet, &mut import.sheet, texts).changed();
    }
    changed |= scenario(ui, import, texts);
    changed |= formats(ui, import, texts);
    changed | mapping(ui, import, texts)
}

fn scenario(ui: &mut egui::Ui, import: &mut Import, texts: &'static Catalog) -> bool {
    let options: Vec<(ImportScenario, &str)> =
        SCENARIOS.iter().map(|s| (*s, scenario_label(*s))).collect();
    let label = texts.tr("transfer.import.scenario");
    let picked = choose(ui, label, &options, import.scenario, texts);
    import.scenario = picked.or(import.scenario);
    picked.is_some()
}

/// Both are chosen, never guessed: an ambiguous value is refused by the backend.
fn formats(ui: &mut egui::Ui, import: &mut Import, texts: &'static Catalog) -> bool {
    let numbers: Vec<(NumberFormat, &str)> =
        NumberFormat::ALL.iter().map(|n| (*n, n.label())).collect();
    let label = texts.tr("transfer.import.numbers");
    let picked_numbers = choose(ui, label, &numbers, import.numbers, texts);
    import.numbers = picked_numbers.or(import.numbers);
    let label = texts.tr("transfer.import.dates");
    let picked_dates = choose(ui, label, &DATE_ORDERS, import.dates, texts);
    import.dates = picked_dates.or(import.dates);
    picked_numbers.is_some() || picked_dates.is_some()
}

/// C67: one row per field of the scenario, with the column of the file that fills it.
fn mapping(ui: &mut egui::Ui, import: &mut Import, texts: &'static Catalog) -> bool {
    let targets = import.targets();
    if targets.is_empty() {
        return false;
    }
    let mut changed = false;
    ui.add_space(FIELD_GAP);
    ui.strong(texts.tr("transfer.import.mapping"));
    ui.weak(texts.tr("transfer.import.mapping_help"));
    for target in targets {
        let name = texts.tr(target.label);
        let label = texts.tr_args("transfer.mapping.column", &[("field", name)]);
        let field = Field {
            label: &label,
            required: target.required,
            error: None,
            focus: false,
        };
        let column = import.columns.entry(target.code).or_default();
        changed |= form::text(ui, field, column, texts).changed();
    }
    changed
}

fn actions(ui: &mut egui::Ui, import: &Import, texts: &'static Catalog, acts: &mut Vec<Act>) {
    ui.horizontal_wrapped(|ui| {
        let dry = egui::Button::new(texts.tr("transfer.import.dry_run"));
        if ui.add_enabled(import.can_dry_run(), dry).clicked() {
            acts.push(Act::Import(Intent::DryRun));
        }
        let run = egui::Button::new(texts.tr("transfer.import.run"));
        if ui.add_enabled(import.can_run(), run).clicked() {
            acts.push(Act::Import(Intent::Run));
        }
    });
    let nothing_valid = import.report().is_some_and(|report| report.valid == 0);
    if !import.is_complete() {
        ui.label(texts.tr("transfer.import.incomplete"));
    } else if nothing_valid {
        status::label(ui, Tone::Warning, texts.tr("transfer.import.nothing_valid"));
    } else if import.report().is_none() && !import.is_checking() && import.stage() < Stage::Result {
        ui.label(texts.tr("transfer.import.needs_dry_run"));
    }
}

fn count(texts: &'static Catalog, context: &str, n: u64) -> String {
    texts.tr_plural(context, n, &[("n", &n.to_string())])
}

/// The words of the code of a row. A code with none is shown as it is: it is
/// a code of the backend, never a cell.
fn code_text(code: &str, texts: &'static Catalog) -> String {
    let context = format!("transfer.code.{}", code.to_ascii_lowercase());
    let text = texts.tr(&context);
    if text == context {
        code.to_owned()
    } else {
        text.to_owned()
    }
}

fn dry_run_report(ui: &mut egui::Ui, report: &ImportRunReport, texts: &'static Catalog) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("transfer.report.title"));
    ui.label(count(texts, "transfer.report.valid", report.valid));
    rejected_rows(ui, report, texts);
}

fn rejected_rows(ui: &mut egui::Ui, report: &ImportRunReport, texts: &'static Catalog) {
    if report.rejected.is_empty() {
        ui.label(texts.tr("transfer.report.none_rejected"));
        return;
    }
    let total = report.rejected.len() as u64;
    let line = count(texts, "transfer.report.rejected", total);
    status::label(ui, Tone::Warning, &line);
    egui::Grid::new("transfer-rejected")
        .striped(true)
        .show(ui, |ui| {
            for head in [
                "transfer.report.column.row",
                "transfer.report.column.column",
                "transfer.report.column.reason",
            ] {
                ui.strong(texts.tr(head));
            }
            ui.end_row();
            for problem in report.rejected.iter().take(LISTED) {
                ui.label(problem.row.to_string());
                ui.label(&problem.column);
                ui.label(code_text(&problem.code.0, texts));
                ui.end_row();
            }
        });
    if report.rejected.len() > LISTED {
        let more = (report.rejected.len() - LISTED).to_string();
        let args = [("n", more.as_str())];
        ui.label(texts.tr_args("transfer.report.truncated", &args));
    }
    ui.weak(texts.tr("transfer.report.no_values"));
}

fn run_state(ui: &mut egui::Ui, import: &Import, texts: &'static Catalog, acts: &mut Vec<Act>) {
    match &import.run {
        Run::Idle => {}
        Run::Running { cancelling, .. } => {
            ui.add_space(SECTION_GAP);
            ui.spinner();
            ui.label(texts.tr("transfer.run.running"));
            let cancel = egui::Button::new(texts.tr("transfer.run.cancel"));
            if ui.add_enabled(!cancelling, cancel).clicked() {
                acts.push(Act::Import(Intent::Cancel));
            }
            if *cancelling {
                ui.label(texts.tr("transfer.run.cancelling"));
            }
        }
        Run::Done(report) => {
            ui.add_space(SECTION_GAP);
            status::label(ui, Tone::Neutral, texts.tr("transfer.run.done"));
            ui.label(count(texts, "transfer.run.created", report.created));
            ui.label(count(texts, "transfer.run.skipped", report.skipped_done));
            rejected_rows(ui, report, texts);
        }
        Run::Cancelled => {
            ui.add_space(SECTION_GAP);
            status::label(ui, Tone::Warning, texts.tr("transfer.run.cancelled"));
        }
        Run::Failed(failure) => {
            ui.add_space(SECTION_GAP);
            failed(ui, *failure, texts);
            ui.label(texts.tr("transfer.run.retry_hint"));
        }
    }
}
