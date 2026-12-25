//! The reconciliation of a staged run (V77, V107) and the signoff. Counts and
//! totals are exact numbers by table and by currency; a difference is a
//! discrepancy the backend named, and while one exists Accept stays off (C60).
// UI-CANON-0.7 amendment AM-11 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): each row says whether the backend listed a discrepancy; no difference
// or reason is computed here.
// UI-CANON-0.7 amendment AM-11 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): totals are posted minor units shown as integers.
// UI-CANON-0.7 amendment AM-11 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the confirmation names the retained prior dataset in words.

use eframe::egui;
use wl_backend_api::{BackendError, Discrepancy, ReconciliationReport, ReviewReason};

use super::Act;
use super::signoff::{Choice, Decision, Outcome};
use super::staging::Staging;
use super::view::skip_text;
use crate::forms::flow::failed;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::status::{self, Tone};

/// How a run that was decided and left nothing to sign shows at the top.
pub fn outcome(ui: &mut egui::Ui, decision: &Decision, texts: &'static Catalog) {
    let context = match decision.outcome() {
        Some(Outcome::Rejected) => "migration.done.rejected",
        Some(Outcome::Abandoned) => "migration.done.abandoned",
        Some(Outcome::Activated(_)) | None => return,
    };
    status::label(ui, Tone::Neutral, texts.tr(context));
    ui.add_space(SECTION_GAP);
}

pub fn reconciliation(
    ui: &mut egui::Ui,
    staging: &Staging,
    decision: &mut Decision,
    texts: &'static Catalog,
    acts: &mut Vec<Act>,
) {
    let Some(report) = staging.report() else {
        return;
    };
    ui.strong(texts.tr("migration.reconcile.heading"));
    ui.label(texts.tr_args(
        "migration.reconcile.hash",
        &[("hash", &report.report_sha256)],
    ));
    counts(ui, report, texts);
    totals(ui, report, texts);
    discrepancies(ui, report, texts);
    skipped(ui, report, texts);
    review(ui, report, texts);
    ui.add_space(SECTION_GAP);
    signoff(ui, staging, decision, texts, acts);
}

fn verdict(differs: bool, texts: &'static Catalog) -> &'static str {
    texts.tr(if differs {
        "migration.verdict.differs"
    } else {
        "migration.verdict.matches"
    })
}

fn counts(ui: &mut egui::Ui, report: &ReconciliationReport, texts: &'static Catalog) {
    ui.add_space(FIELD_GAP);
    ui.strong(texts.tr("migration.counts.heading"));
    egui::Grid::new("migration-counts")
        .striped(true)
        .show(ui, |ui| {
            heads(ui, "migration.column.table", texts);
            ui.end_row();
            for line in &report.counts {
                let differs = report.discrepancies.iter().any(
                    |found| matches!(found, Discrepancy::Count { table, .. } if *table == line.table),
                );
                ui.label(&line.table);
                ui.label(line.source.to_string());
                ui.label(line.staged.to_string());
                ui.label(verdict(differs, texts));
                ui.end_row();
            }
        });
}

fn totals(ui: &mut egui::Ui, report: &ReconciliationReport, texts: &'static Catalog) {
    ui.add_space(FIELD_GAP);
    ui.strong(texts.tr("migration.totals.heading"));
    egui::Grid::new("migration-totals")
        .striped(true)
        .show(ui, |ui| {
            heads(ui, "migration.column.currency", texts);
            ui.end_row();
            for line in &report.totals {
                let differs = report.discrepancies.iter().any(
                    |found| matches!(found, Discrepancy::Total { currency, .. } if *currency == line.currency),
                );
                ui.label(&line.currency);
                ui.label(line.source_minor.to_string());
                ui.label(line.staged_minor.to_string());
                ui.label(verdict(differs, texts));
                ui.end_row();
            }
        });
}

fn heads(ui: &mut egui::Ui, first: &'static str, texts: &'static Catalog) {
    for head in [
        first,
        "migration.column.source",
        "migration.column.staged",
        "migration.column.result",
    ] {
        ui.strong(texts.tr(head));
    }
}

fn discrepancies(ui: &mut egui::Ui, report: &ReconciliationReport, texts: &'static Catalog) {
    ui.add_space(FIELD_GAP);
    if report.discrepancies.is_empty() {
        ui.label(texts.tr("migration.discrepancies.none"));
        return;
    }
    let total = report.discrepancies.len() as u64;
    let n = total.to_string();
    let heading = texts.tr_plural("migration.discrepancies.heading", total, &[("n", &n)]);
    status::label(ui, Tone::Danger, &heading);
    for found in &report.discrepancies {
        ui.label(discrepancy_text(found, texts));
    }
    ui.weak(texts.tr("migration.discrepancies.blocked"));
}

fn discrepancy_text(found: &Discrepancy, texts: &'static Catalog) -> String {
    match found {
        Discrepancy::Count {
            table,
            source,
            staged,
        } => texts.tr_args(
            "migration.discrepancy.count",
            &[
                ("table", table),
                ("source", &source.to_string()),
                ("staged", &staged.to_string()),
            ],
        ),
        Discrepancy::Total {
            currency,
            source_minor,
            staged_minor,
        } => texts.tr_args(
            "migration.discrepancy.total",
            &[
                ("currency", currency),
                ("source", &source_minor.to_string()),
                ("staged", &staged_minor.to_string()),
            ],
        ),
    }
}

/// What was left out, by table and reason, and how many rows: never a row.
fn skipped(ui: &mut egui::Ui, report: &ReconciliationReport, texts: &'static Catalog) {
    ui.add_space(FIELD_GAP);
    ui.strong(texts.tr("migration.skipped.heading"));
    if report.skipped.is_empty() {
        ui.label(texts.tr("migration.skipped.none"));
        return;
    }
    for line in &report.skipped {
        let args = [
            ("table", line.table.as_str()),
            ("reason", skip_text(line.reason, texts)),
            ("count", &line.count.to_string()),
        ];
        ui.label(texts.tr_args("migration.skipped.line", &args));
    }
}

/// What was loaded with a doubt, by table and reason, and how many rows.
fn review(ui: &mut egui::Ui, report: &ReconciliationReport, texts: &'static Catalog) {
    ui.add_space(FIELD_GAP);
    ui.strong(texts.tr("migration.doubt.heading"));
    if report.review.is_empty() {
        ui.label(texts.tr("migration.doubt.none"));
        return;
    }
    ui.label(texts.tr("migration.doubt.help"));
    for line in &report.review {
        let count = line.count.to_string();
        let args = [
            ("table", line.table.as_str()),
            ("reason", texts.tr(review_label(line.reason))),
            ("n", &count),
        ];
        ui.label(texts.tr_plural("migration.doubt.line", line.count, &args));
    }
}

fn review_label(reason: ReviewReason) -> &'static str {
    match reason {
        ReviewReason::Incomplete => "migration.doubt.incomplete",
        ReviewReason::MissingReference => "migration.doubt.missing_reference",
        ReviewReason::UnknownCode => "migration.doubt.unknown_code",
        ReviewReason::UnreadableValue => "migration.doubt.unreadable_value",
        ReviewReason::UnplacedColumn => "migration.doubt.unplaced_column",
        ReviewReason::UnknownAmount => "migration.doubt.unknown_amount",
        ReviewReason::MissingRate => "migration.doubt.missing_rate",
        ReviewReason::ConflictingRate => "migration.doubt.conflicting_rate",
        ReviewReason::TotalAdjusted => "migration.doubt.total_adjusted",
        ReviewReason::MissingDueDate => "migration.doubt.missing_due_date",
        ReviewReason::UnknownVoidDate => "migration.doubt.unknown_void_date",
        ReviewReason::LinkNotLoaded => "migration.doubt.link_not_loaded",
        ReviewReason::PaidWithoutPayment => "migration.doubt.paid_without_payment",
        ReviewReason::SupersededPrice => "migration.doubt.superseded_price",
        ReviewReason::CreditNotLoaded => "migration.doubt.credit_not_loaded",
    }
}

fn signoff(
    ui: &mut egui::Ui,
    staging: &Staging,
    decision: &mut Decision,
    texts: &'static Catalog,
    acts: &mut Vec<Act>,
) {
    ui.strong(texts.tr("migration.signoff.heading"));
    if let Some(Outcome::Activated(report)) = decision.outcome() {
        activated(ui, report, texts);
        return;
    }
    ui.label(texts.tr("migration.signoff.help"));
    let sending = decision.is_sending();
    ui.add_enabled_ui(!sending, |ui| {
        let phrase = texts.tr("migration.signoff.phrase");
        let label = texts.tr_args("migration.signoff.confirm", &[("phrase", phrase)]);
        let field = Field {
            label: &label,
            required: false,
            error: None,
            focus: false,
        };
        form::text(ui, field, &mut decision.typed, texts);
    });
    decisions(ui, staging, decision, texts, acts);
    if sending {
        ui.spinner();
        ui.label(texts.tr("migration.signoff.sending"));
    }
    if let Some(failure) = decision.failure() {
        failed(ui, failure, texts);
        if failure == Failure::Backend(BackendError::MigrationReportStale) {
            ui.label(texts.tr("migration.signoff.stale_hint"));
        }
    }
}

/// Accept names the activation; Reject and Abandon leave the active dataset as it is.
fn decisions(
    ui: &mut egui::Ui,
    staging: &Staging,
    decision: &Decision,
    texts: &'static Catalog,
    acts: &mut Vec<Act>,
) {
    ui.horizontal_wrapped(|ui| {
        let choices = [
            (
                Choice::Accept,
                "migration.signoff.accept",
                decision.can_accept(staging, texts),
            ),
            (
                Choice::Reject,
                "migration.signoff.reject",
                decision.can_decide(staging),
            ),
            (
                Choice::Abandon,
                "migration.signoff.abandon",
                decision.can_decide(staging),
            ),
        ];
        for (choice, name, enabled) in choices {
            let button = egui::Button::new(texts.tr(name));
            if ui.add_enabled(enabled, button).clicked() {
                acts.push(Act::Decide(choice));
            }
        }
    });
    if staging
        .report()
        .is_some_and(ReconciliationReport::has_discrepancies)
    {
        status::label(ui, Tone::Warning, texts.tr("migration.signoff.blocked"));
    }
}

fn activated(
    ui: &mut egui::Ui,
    report: &wl_backend_api::ActivationReport,
    texts: &'static Catalog,
) {
    status::label(ui, Tone::Success, texts.tr("migration.done.activated"));
    let line = match &report.retained_previous {
        Some(name) => texts.tr_args("migration.done.previous", &[("name", name)]),
        None => texts.tr("migration.done.previous_none").to_owned(),
    };
    ui.label(line);
    if report.pre_operation.is_some() {
        ui.label(texts.tr("migration.done.backup"));
    }
}
