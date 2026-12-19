//! The review of one proposal (V101, V102) and the outcome of a decision
//! (V135). The stored plan stands beside a fresh one; every figure is the one
//! the backend sent, and each button is on only when the backend review allows
//! it. Enter never decides (C51).
// UI-CANON-0.7 amendment AM-10 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): a record that cannot be opened is explained in words.
// UI-CANON-0.7 amendment AM-10 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): batch commit proposals list consequences; item tables stay in the
// batch module.

use eframe::egui;
use wl_backend_api::{
    Amount, Availability, Consequence, ConsequenceCode, FinancialPreview, Language, Plan,
    ProposalResult, ProposalReview, ProposalState, ProposalView, StaleReason,
};

use super::model::Verdict;
use super::view::{moment, operation_word, origin_word, record_label, state_word};
use super::{Intent, Model};
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::messages::{Failure, reason_text};
use crate::widgets::amount::{amount, available};
use crate::widgets::form::read_only;
use crate::widgets::metrics::{SECTION_GAP, TWO_COLUMNS};
use crate::widgets::scroll;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

/// What the owner may do with the open review: the backend's answer and the
/// state of the proposal, as the model decides it too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Allowed {
    pub approve: bool,
    pub execute: bool,
    pub reject: bool,
}

pub(super) fn allowed(review: &ProposalReview) -> Allowed {
    let state = review.proposal.state;
    Allowed {
        approve: review.executable && state == ProposalState::Prepared,
        execute: review.executable && state == ProposalState::Approved,
        reject: matches!(state, ProposalState::Prepared | ProposalState::Approved),
    }
}

pub fn show(
    ui: &mut egui::Ui,
    model: &Model,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.horizontal(|ui| {
        if ui.button(texts.tr("proposals.review.back")).clicked() {
            intents.push(Intent::Retry);
        }
        ui.strong(texts.tr("proposals.review.title"));
    });
    if let Some(failure) = model.review_failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Retry);
    }
    let Some(review) = model.review() else {
        if model.review_failure().is_none() {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
        return;
    };
    let area = egui::ScrollArea::vertical().id_salt("proposal-review");
    scroll::show(ui, area, |ui| {
        facts(ui, &review.proposal, texts);
        targets(ui, &review.proposal, texts);
        plans(ui, review, language, texts);
        actions(ui, review, model.is_deciding(), texts, intents);
    });
}

fn field(ui: &mut egui::Ui, label: &'static str, value: &str, texts: &'static Catalog) {
    read_only(ui, texts.tr(label), value);
}

fn facts(ui: &mut egui::Ui, proposal: &ProposalView, texts: &'static Catalog) {
    field(ui, "proposals.field.id", &proposal.id.0.to_string(), texts);
    field(
        ui,
        "proposals.field.action",
        &operation_word(proposal.kind, texts),
        texts,
    );
    field(
        ui,
        "proposals.field.origin",
        origin_word(proposal.source, texts),
        texts,
    );
    status::label(
        ui,
        state_tone(proposal.state),
        state_word(proposal.state, texts),
    );
    if let Some(reason) = proposal.reason {
        field(
            ui,
            "proposals.field.reason",
            stale_word(reason, texts),
            texts,
        );
    }
    if inert(proposal.state) {
        ui.label(texts.tr("proposals.review.inert"));
    }
    field(
        ui,
        "proposals.field.revision",
        &proposal.revision.to_string(),
        texts,
    );
    field(
        ui,
        "proposals.field.created",
        &moment(proposal.created_at),
        texts,
    );
    field(
        ui,
        "proposals.field.expires",
        &moment(proposal.expires_at),
        texts,
    );
    if let Some(at) = proposal.reviewed_at {
        field(ui, "proposals.field.reviewed", &moment(at), texts);
    }
    if let Some(at) = proposal.executed_at {
        field(ui, "proposals.field.executed", &moment(at), texts);
    }
    if let Some(code) = &proposal.last_failure {
        let words = reason_text(&code.0, true, texts);
        field(ui, "proposals.field.last_failure", &words, texts);
    }
}

fn targets(ui: &mut egui::Ui, proposal: &ProposalView, texts: &'static Catalog) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("proposals.section.targets"));
    for target in &proposal.targets {
        let name = record_label(target.id, &proposal.preview.affected);
        let revision = target.revision.to_string();
        let line = texts.tr_args(
            "proposals.record.line",
            &[
                ("kind", target.kind.code()),
                ("name", &name),
                ("revision", &revision),
            ],
        );
        ui.label(line);
    }
}

/// C76: the plan stored when it was prepared beside the plan of now; stacked
/// when the window is narrow.
fn plans(ui: &mut egui::Ui, review: &ProposalReview, language: Language, texts: &'static Catalog) {
    let stored = |ui: &mut egui::Ui| {
        ui.add_space(SECTION_GAP);
        ui.strong(texts.tr("proposals.section.stored"));
        readout(ui, &review.proposal.preview, language, texts);
    };
    let current = |ui: &mut egui::Ui| {
        ui.add_space(SECTION_GAP);
        ui.strong(texts.tr("proposals.section.current"));
        match &review.current {
            Ok(plan) => readout(ui, plan, language, texts),
            Err(code) => {
                let reason = reason_text(&code.0, true, texts);
                let line = texts.tr_args("proposals.plan.unavailable", &[("reason", &reason)]);
                status::label(ui, Tone::Warning, &line);
            }
        }
    };
    if ui.available_width() >= TWO_COLUMNS {
        ui.columns(2, |columns| {
            stored(&mut columns[0]);
            current(&mut columns[1]);
        });
    } else {
        stored(ui);
        current(ui);
    }
}

/// The figures, legal numbers and consequences of one plan.
fn readout(ui: &mut egui::Ui, plan: &Plan, language: Language, texts: &'static Catalog) {
    for (label, shown) in figures(plan, language) {
        field(ui, label, &shown, texts);
    }
    for provisional in &plan.provisional {
        field(ui, "proposals.figure.number", &provisional.number, texts);
    }
    if !plan.consequences.is_empty() {
        ui.strong(texts.tr("proposals.section.consequences"));
    }
    for consequence in &plan.consequences {
        ui.label(consequence_line(consequence, texts));
    }
}

fn consequence_line(found: &Consequence, texts: &'static Catalog) -> String {
    format!("{}: {}", consequence_word(found.code, texts), found.count)
}

/// The labelled amounts of a financial plan, exactly as the backend sent them.
fn figures(plan: &Plan, language: Language) -> Vec<(&'static str, String)> {
    let known = |figure: &Amount| amount(figure, language);
    let maybe = |figure: &Availability<Amount>| available(figure, language);
    match plan.financial.as_deref() {
        Some(FinancialPreview::InvoiceIssue(issue)) => vec![
            ("proposals.figure.net", known(&issue.totals.net)),
            ("proposals.figure.tax", known(&issue.totals.tax_total)),
            ("proposals.figure.total", known(&issue.totals.total)),
            ("proposals.figure.base_total", known(&issue.base_total)),
        ],
        Some(FinancialPreview::CreditIssue(credit)) => vec![
            ("proposals.figure.total", known(&credit.totals.total)),
            ("proposals.figure.base_total", known(&credit.base_total)),
            ("proposals.figure.reduction", known(&credit.reduction)),
            ("proposals.figure.refundable", known(&credit.refundable)),
        ],
        Some(FinancialPreview::InvoiceVoid(void) | FinancialPreview::CreditVoid(void)) => vec![
            (
                "proposals.figure.turnover_removed",
                known(&void.turnover_removed),
            ),
            ("proposals.figure.base_removed", known(&void.base_removed)),
        ],
        Some(FinancialPreview::Cash(cash)) => {
            let mut shown = vec![
                ("proposals.figure.gross", maybe(&cash.movement.gross)),
                ("proposals.figure.net", maybe(&cash.movement.net)),
                ("proposals.figure.base_gross", maybe(&cash.base_gross)),
            ];
            if let Some(fee) = &cash.fee {
                shown.push(("proposals.figure.fee", known(&fee.amount)));
            }
            shown
        }
        Some(FinancialPreview::CashReversal(reversal)) => vec![
            ("proposals.figure.gross", maybe(&reversal.movement.gross)),
            ("proposals.figure.net", maybe(&reversal.movement.net)),
        ],
        Some(FinancialPreview::Settlement(settlement)) => {
            let before = settlement.unallocated_before.as_ref();
            let after = settlement.unallocated_after.as_ref();
            let mut shown = Vec::new();
            shown.extend(before.map(|b| ("proposals.figure.unallocated_before", known(b))));
            shown.extend(after.map(|a| ("proposals.figure.unallocated_after", known(a))));
            shown
        }
        Some(FinancialPreview::Rate(rate)) => {
            let text = format!(
                "{}/{} {}",
                rate.rate.currency,
                rate.rate.base_currency,
                localized(language, &rate.rate.rate)
            );
            vec![("proposals.figure.rate", text)]
        }
        Some(FinancialPreview::InvoiceBatch(_) | FinancialPreview::PaymentBatch(_)) | None => {
            Vec::new()
        }
    }
}

/// Approve, execute and reject: Tab reaches them in this order, and the ones the
/// backend does not allow are off.
fn actions(
    ui: &mut egui::Ui,
    review: &ProposalReview,
    deciding: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.add_space(SECTION_GAP);
    ui.label(texts.tr("proposals.review.immutable"));
    let allowed = allowed(review);
    let open = matches!(
        review.proposal.state,
        ProposalState::Prepared | ProposalState::Approved
    );
    if open && !review.executable {
        status::label(
            ui,
            Tone::Warning,
            texts.tr("proposals.review.not_executable"),
        );
    }
    if deciding {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    ui.horizontal(|ui| {
        let buttons = [
            ("proposals.action.approve", allowed.approve, Intent::Approve),
            ("proposals.action.execute", allowed.execute, Intent::Execute),
            ("proposals.action.reject", allowed.reject, Intent::Reject),
        ];
        for (label, enabled, intent) in buttons {
            let button = egui::Button::new(texts.tr(label));
            let clicked = ui.add_enabled(enabled && !deciding, button).clicked();
            let by_enter = ui.input(|input| input.key_pressed(egui::Key::Enter));
            if clicked && !by_enter {
                intents.push(intent);
            }
        }
    });
}

/// The outcome of the last decision, over whichever page is open (V135, V102).
pub fn outcome(
    ui: &mut egui::Ui,
    model: &Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(judged) = &model.verdict else {
        return;
    };
    ui.group(|ui| {
        let id = judged.id.0.to_string();
        ui.strong(texts.tr_args("proposals.outcome.about", &[("id", &id)]));
        verdict(ui, &judged.verdict, texts);
        if ui.button(texts.tr("proposals.action.dismiss")).clicked() {
            intents.push(Intent::Dismiss);
        }
    });
}

fn verdict(ui: &mut egui::Ui, verdict: &Verdict, texts: &'static Catalog) {
    match verdict {
        Verdict::Approved => {
            status::label(ui, Tone::Neutral, texts.tr("proposals.outcome.approved"));
        }
        Verdict::Rejected => {
            status::label(ui, Tone::Neutral, texts.tr("proposals.outcome.rejected"));
        }
        Verdict::Executed(result) => {
            status::label(ui, Tone::Success, texts.tr("proposals.outcome.executed"));
            executed(ui, result, texts);
        }
        Verdict::Stale(reason) => {
            status::label(ui, Tone::Warning, texts.tr("proposals.outcome.stale"));
            ui.label(stale_word(*reason, texts));
            ui.label(texts.tr("proposals.outcome.stale_next"));
        }
        Verdict::Expired => {
            status::label(ui, Tone::Warning, texts.tr("proposals.outcome.expired"));
            ui.label(texts.tr("proposals.outcome.stale_next"));
        }
        Verdict::Failed(code) => {
            status::label(ui, Tone::Danger, texts.tr("proposals.outcome.failed"));
            ui.label(reason_text(&code.0, true, texts));
        }
        Verdict::Refused(failure) => refused(ui, *failure, texts),
    }
    if verdict.can_retry() {
        ui.label(texts.tr("proposals.outcome.retry"));
    }
}

fn refused(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

/// C90: what ran, which records it touched and the audit entry that holds it.
fn executed(ui: &mut egui::Ui, result: &ProposalResult, texts: &'static Catalog) {
    ui.strong(texts.tr("proposals.section.result"));
    for record in &result.records {
        let name = record
            .number
            .clone()
            .or_else(|| record.code.clone())
            .unwrap_or_else(|| record.id.to_string());
        let line = texts.tr_args(
            "proposals.record.named",
            &[("kind", record.kind.code()), ("name", &name)],
        );
        ui.label(line);
    }
    for code in &result.consequences {
        ui.label(consequence_word(*code, texts));
    }
    field(
        ui,
        "proposals.field.audit",
        &result.audit_event.0.to_string(),
        texts,
    );
}

fn state_tone(state: ProposalState) -> Tone {
    match state {
        ProposalState::Stale | ProposalState::Expired => Tone::Warning,
        _ => Tone::Neutral,
    }
}

/// A stale or expired proposal cannot run again.
fn inert(state: ProposalState) -> bool {
    matches!(
        state,
        ProposalState::Rejected
            | ProposalState::Executed
            | ProposalState::Stale
            | ProposalState::Expired
    )
}

pub(super) fn stale_word(reason: StaleReason, texts: &'static Catalog) -> &'static str {
    texts.tr(match reason {
        StaleReason::RevisionChanged => "proposals.stale.revision_changed",
        StaleReason::PlanChanged => "proposals.stale.plan_changed",
        StaleReason::SourceRevoked => "proposals.stale.source_revoked",
        StaleReason::PolicyChanged => "proposals.stale.policy_changed",
        StaleReason::DatasetReplaced => "proposals.stale.dataset_replaced",
    })
}

fn consequence_word(code: ConsequenceCode, texts: &'static Catalog) -> &'static str {
    use ConsequenceCode as C;
    texts.tr(match code {
        C::RecordArchived => "proposals.consequence.record_archived",
        C::RecordUnarchived => "proposals.consequence.record_unarchived",
        C::RecordCancelled => "proposals.consequence.record_cancelled",
        C::RecordCreated => "proposals.consequence.record_created",
        C::ValueChanged => "proposals.consequence.value_changed",
        C::OpenItemsReferencing => "proposals.consequence.open_items_referencing",
        C::NumberAllocated => "proposals.consequence.number_allocated",
        C::DocumentIssued => "proposals.consequence.document_issued",
        C::DocumentVoided => "proposals.consequence.document_voided",
        C::JobsReserved => "proposals.consequence.jobs_reserved",
        C::JobsReleased => "proposals.consequence.jobs_released",
        C::BalanceChanged => "proposals.consequence.balance_changed",
        C::SharesAdjusted => "proposals.consequence.shares_adjusted",
        C::DraftsCreated => "proposals.consequence.drafts_created",
        C::MovementRecorded => "proposals.consequence.movement_recorded",
        C::MovementReversed => "proposals.consequence.movement_reversed",
        C::RateSuperseded => "proposals.consequence.rate_superseded",
        C::DocumentRendered => "proposals.consequence.document_rendered",
        C::FilesCopied => "proposals.consequence.files_copied",
        C::FilesMoved => "proposals.consequence.files_moved",
        C::FilesLinked => "proposals.consequence.files_linked",
        C::FoldersRenamed => "proposals.consequence.folders_renamed",
        C::FilesTrashed => "proposals.consequence.files_trashed",
        C::FilesDeletedPermanently => "proposals.consequence.files_deleted_permanently",
        C::ProposalPrepared => "proposals.consequence.proposal_prepared",
        C::ProposalExecuted => "proposals.consequence.proposal_executed",
        C::TimeApplied => "proposals.consequence.time_applied",
        C::DatasetStaged => "proposals.consequence.dataset_staged",
    })
}
