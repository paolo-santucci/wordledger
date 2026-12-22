//! The page of the proposals module and its inbox (V100). Views draw what the
//! model holds and return what was asked for; a click selects a row, Enter or
//! a double click opens its review (C75), and every state and eligibility is
//! the backend's.
// UI-CANON-0.7 amendment AM-10 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the creation date is the stored UTC text.
// UI-CANON-0.7 amendment AM-10 (awaiting ratification, docs/canon/ui-design-bible.md
// section 22): the inbox filters by state only.

use eframe::egui;
use wl_backend_api::{
    ColumnId, ExternalInterface, OperationId, PlannedRecord, ProposalId, ProposalState,
    ProposalView, RecordId, UtcTimestamp,
};

use super::Model;
use super::intent::Intent;
use super::model::{COLUMNS, column_id};
use super::review;
use crate::features::Context;
use crate::i18n::Catalog;
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows};
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::Tone;

const STATES: [ProposalState; 6] = [
    ProposalState::Prepared,
    ProposalState::Approved,
    ProposalState::Rejected,
    ProposalState::Executed,
    ProposalState::Stale,
    ProposalState::Expired,
];

pub fn show(model: &mut Model, ui: &mut egui::Ui, cx: &Context) -> Vec<Intent> {
    let texts = cx.texts;
    let mut intents = Vec::new();
    review::outcome(ui, model, texts, &mut intents);
    if model.open.is_some() {
        review::show(ui, model, cx.language, texts, &mut intents);
    } else {
        inbox(ui, model, texts, &mut intents);
    }
    if !intents.is_empty() {
        ui.ctx().request_repaint();
    }
    intents
}

/// C47, V42, C48 and C74 stand in place of the grid; a following page that
/// failed is told above the rows, which stay.
fn inbox(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    filter(ui, model.filter, texts, intents);
    if let Some(panel) = model.list.panel() {
        empty(ui, panel, texts, intents);
        return;
    }
    if let Some(failure) = model.list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::More);
    }
    grid(ui, model, texts, intents);
}

fn empty(ui: &mut egui::Ui, panel: Panel, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    if state::show(ui, panel, None, texts) == Some(PanelAction::Retry) {
        intents.push(Intent::Retry);
    }
    if panel != Panel::NoMatches {
        return;
    }
    let clear = |ui: &mut egui::Ui| ui.button(texts.tr("invoices.filter.clear")).clicked();
    if ui.vertical_centered(clear).inner {
        intents.push(Intent::Filter(None));
    }
}

fn grid(ui: &mut egui::Ui, model: &mut Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let columns = COLUMNS.map(|(id, title, _)| ColumnInfo {
        id: column_id(id),
        title: texts.tr(title).to_owned(),
        numeric: false,
    });
    let spec = CoreSpec {
        id_salt: "proposals",
        columns: &columns,
        label: texts.tr("proposals.title"),
        has_more: model.list.has_more(),
        loading: model.paging,
        texts,
    };
    let rows = Rows {
        rows: model.list.rows(),
        texts,
    };
    for action in core_view::show(ui, &mut model.grid.0, &rows, &spec) {
        match action {
            // The core keeps the selection.
            CoreAction::Selected(_) => {}
            CoreAction::Open(id) => intents.push(Intent::Open(id)),
            CoreAction::More => intents.push(Intent::More),
        }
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

/// The loaded proposals as the grid reads them.
struct Rows<'a> {
    rows: &'a [ProposalView],
    texts: &'static Catalog,
}

impl GridRows<ProposalId> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> ProposalId {
        self.rows[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let (proposal, texts) = (&self.rows[index], self.texts);
        match column.as_str() {
            "action" => Cell::text(operation_word(proposal.kind, texts)),
            "target" => Cell::text(target_words(proposal, texts)),
            "origin" => Cell::text(origin_word(proposal.source, texts)),
            "created" => Cell::text(moment(proposal.created_at)),
            _ => Cell::status(
                state_tone(proposal.state),
                state_word(proposal.state, texts),
            ),
        }
    }
}

fn state_tone(state: ProposalState) -> Tone {
    match state {
        ProposalState::Stale | ProposalState::Expired => Tone::Warning,
        _ => Tone::Neutral,
    }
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
