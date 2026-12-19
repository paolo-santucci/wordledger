//! The page of the proposals module and its inbox (V100). Views draw what the
//! model holds and return what was asked for; selecting a row only opens its
//! review (C75), and every state and eligibility is the backend's.
// UI-CANON-0.7 amendment AM-10 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the creation date is the stored UTC text.
// UI-CANON-0.7 amendment AM-10 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the inbox filters by state only.

use eframe::egui;
use wl_backend_api::{
    ExternalInterface, OperationId, PlannedRecord, ProposalState, ProposalView, RecordId,
    UtcTimestamp,
};

use super::Model;
use super::intent::Intent;
use super::review;
use crate::features::Context;
use crate::i18n::Catalog;
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::state::{self, PanelAction};
use crate::widgets::status::Tone;

const STATES: [ProposalState; 6] = [
    ProposalState::Prepared,
    ProposalState::Approved,
    ProposalState::Rejected,
    ProposalState::Executed,
    ProposalState::Stale,
    ProposalState::Expired,
];

pub fn show(model: &Model, ui: &mut egui::Ui, cx: &Context) -> Vec<Intent> {
    let texts = cx.texts;
    let mut intents = Vec::new();
    ui.heading(texts.tr("proposals.title"));
    review::outcome(ui, model, texts, &mut intents);
    if model.selected.is_some() {
        review::show(ui, model, cx.language, texts, &mut intents);
    } else {
        inbox(ui, model, texts, &mut intents);
    }
    if !intents.is_empty() {
        ui.ctx().request_repaint();
    }
    intents
}

fn inbox(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    filter(ui, model.filter, texts, intents);
    if let Some(panel) = model.list.panel() {
        if state::show(ui, panel, None, texts) == Some(PanelAction::Retry) {
            intents.push(Intent::Retry);
        }
        return;
    }
    let columns = [
        Column::text(texts.tr("proposals.column.action"), 220.0),
        Column::text(texts.tr("proposals.column.target"), 160.0),
        Column::text(texts.tr("proposals.column.origin"), 140.0),
        Column::text(texts.tr("proposals.column.created"), 200.0),
        Column::text(texts.tr("proposals.column.state"), 200.0),
    ];
    let rows = model.list.rows();
    let event = grid::show(
        ui,
        "proposals",
        &columns,
        rows.len(),
        model.selected,
        model.list.has_more(),
        |index| row(&rows[index], texts),
        texts,
    );
    // Selecting and Enter alike only open the review.
    match event {
        Some(GridEvent::Select(index) | GridEvent::Open(index)) => {
            intents.push(Intent::Select(index));
        }
        Some(GridEvent::More) => intents.push(Intent::More),
        None => {}
    }
}

fn filter(
    ui: &mut egui::Ui,
    current: Option<ProposalState>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let shown = current.map_or(texts.tr("proposals.filter.all"), |state| {
        state_word(state, texts)
    });
    egui::ComboBox::from_label(texts.tr("proposals.filter.label"))
        .selected_text(shown)
        .show_ui(ui, |ui| {
            let all = ui.selectable_label(current.is_none(), texts.tr("proposals.filter.all"));
            if all.clicked() {
                intents.push(Intent::Filter(None));
            }
            for state in STATES {
                let word = state_word(state, texts);
                if ui.selectable_label(current == Some(state), word).clicked() {
                    intents.push(Intent::Filter(Some(state)));
                }
            }
        });
}

fn row(proposal: &ProposalView, texts: &'static Catalog) -> Row {
    let tone = match proposal.state {
        ProposalState::Stale | ProposalState::Expired => Tone::Warning,
        _ => Tone::Neutral,
    };
    Row::new([
        operation_word(proposal.kind, texts),
        target_words(proposal, texts),
        origin_word(proposal.source, texts).to_owned(),
        moment(proposal.created_at),
    ])
    .status(tone, state_word(proposal.state, texts))
}

/// The one record it changes by name, or how many.
fn target_words(proposal: &ProposalView, texts: &'static Catalog) -> String {
    let [only] = proposal.targets.as_slice() else {
        let count = proposal.targets.len();
        let n = count.to_string();
        return texts.tr_plural("proposals.target.records", count as u64, &[("n", &n)]);
    };
    let name = record_label(only.id, &proposal.preview.affected);
    texts.tr_args(
        "proposals.record.named",
        &[("kind", only.kind.code()), ("name", &name)],
    )
}

/// The code the plan gives the record, or else its identifier.
pub(super) fn record_label(id: RecordId, affected: &[PlannedRecord]) -> String {
    let code = affected
        .iter()
        .find(|record| record.id == id)
        .and_then(|record| record.code.clone());
    code.unwrap_or_else(|| id.to_string())
}

pub(super) fn state_word(state: ProposalState, texts: &'static Catalog) -> &'static str {
    texts.tr(match state {
        ProposalState::Prepared => "proposals.state.prepared",
        ProposalState::Approved => "proposals.state.approved",
        ProposalState::Rejected => "proposals.state.rejected",
        ProposalState::Executed => "proposals.state.executed",
        ProposalState::Stale => "proposals.state.stale",
        ProposalState::Expired => "proposals.state.expired",
    })
}

pub(super) fn origin_word(source: ExternalInterface, texts: &'static Catalog) -> &'static str {
    texts.tr(match source {
        ExternalInterface::Cli => "proposals.origin.cli",
        ExternalInterface::Mcp => "proposals.origin.mcp",
    })
}

/// The words of a target operation; any other is shown by its stable code.
pub(super) fn operation_word(operation: OperationId, texts: &'static Catalog) -> String {
    let context = match operation {
        OperationId::InvoiceIssue => "proposals.operation.invoice_issue",
        OperationId::CreditNoteIssue => "proposals.operation.credit_note_issue",
        OperationId::PaymentRecord => "proposals.operation.payment_record",
        OperationId::RefundRecord => "proposals.operation.refund_record",
        OperationId::PaymentAllocate => "proposals.operation.payment_allocate",
        OperationId::RefundAllocate => "proposals.operation.refund_allocate",
        OperationId::AdjustmentRecord => "proposals.operation.adjustment_record",
        OperationId::PriceUpdate => "proposals.operation.price_update",
        OperationId::PriceCopyToClient => "proposals.operation.price_copy_to_client",
        OperationId::BatchInvoiceCommit => "proposals.operation.batch_invoice_commit",
        OperationId::BatchPaymentCommit => "proposals.operation.batch_payment_commit",
        OperationId::ClientArchive => "proposals.operation.client_archive",
        OperationId::ProjectCancel => "proposals.operation.project_cancel",
        OperationId::JobCancel => "proposals.operation.job_cancel",
        other => return other.code().to_owned(),
    };
    texts.tr(context).to_owned()
}

/// The instant as the backend keeps it: UTC, never converted here.
pub(super) fn moment(at: UtcTimestamp) -> String {
    at.to_rfc3339()
}
