//! One credit note (V142): the frozen facts, the split, the historical rate,
//! the refund allocations and the void dialog. Nothing here writes: each action
//! is an intent.
// <!-- CANON GAP: V142 says there is no void action, while FR-33 and the M4
// plan put it on this view; it is offered here as a destructive action. V142
// also lists a refunded total and refund FX totals, which no DTO returns (the
// UI adds nothing up: each allocation shows its own), a reason of issue, "Open
// original" (M4 renders no documents) and "Record refund" (TASK-35). The
// allocation grid is read-only fields and linked records are text. The view is
// one column at every width, not the two side-by-side groups from 1280. -->

use eframe::egui;
use wl_backend_api::{
    CreditNoteView, DocumentStatus, FieldId, FinancialPreview, LegRole, RateSnapshotView,
    SettlementView, VoidPreview,
};

use super::model::{Intent, Model, Operation};
use super::view::{Page, status_word};
use super::view_review::{commit_buttons, entry, outcome};
use super::worker::Record;
use crate::features::documents;
use crate::forms::flow::action_button;
use crate::forms::pricing_editor::localized;
use crate::widgets::amount::{available, gain_or_loss};
use crate::widgets::button::ActionRole;
use crate::widgets::form;
use crate::widgets::metrics::PICKER_WIDTH;
use crate::widgets::scroll;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

pub fn show(ui: &mut egui::Ui, model: &mut Model, page: Page, intents: &mut Vec<Intent>) {
    let texts = page.texts;
    if ui.button(texts.tr("credit_notes.back")).clicked() {
        intents.push(Intent::Back);
    }
    if let Some(failure) = model.record.failure() {
        if state::error(ui, failure, texts).is_some() {
            intents.push(Intent::Retry);
        }
    } else {
        let area = egui::ScrollArea::vertical().id_salt("credit-note-record");
        scroll::show(ui, area, |ui| match model.record.value() {
            None => {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
            }
            Some(record) => {
                details(ui, record, page, intents);
                let issued = model.issued.as_ref();
                if let Some((_, evidence)) = issued.filter(|(id, _)| id.0 == record.view.row.id.id)
                {
                    documents::panel::result(ui, evidence, texts);
                }
            }
        });
    }
    if let Some(operation) = &mut model.operation {
        void_dialog(ui.ctx(), operation, page, intents);
    }
}

/// The rate the credit takes from its invoice.
pub(super) fn historical_rate(ui: &mut egui::Ui, rate: Option<&RateSnapshotView>, page: Page) {
    if let Some(rate) = rate {
        let value = rate_text(rate, page);
        page.field(ui, "credit_notes.field.rate", &value);
    }
}

fn rate_text(rate: &RateSnapshotView, page: Page) -> String {
    format!(
        "1 {} = {} {} · {}",
        rate.currency,
        localized(page.language, &rate.rate),
        rate.base_currency,
        page.date(Some(rate.rate_on)),
    )
}

pub(super) fn lines(ui: &mut egui::Ui, view: &CreditNoteView, page: Page) {
    if view.lines.is_empty() {
        return;
    }
    page.section(ui, "credit_notes.lines");
    for line in &view.lines {
        let value = page.money(&line.amount);
        form::read_only(ui, &line.description, &value);
    }
}

fn details(ui: &mut egui::Ui, record: &Record, page: Page, intents: &mut Vec<Intent>) {
    let (view, row, invoice) = (&record.view, &record.view.row, &record.invoice);
    let texts = page.texts;
    let tone = match row.status {
        DocumentStatus::Void => Tone::Warning,
        _ => Tone::Neutral,
    };
    status::label(ui, tone, texts.tr(status_word(row.status)));
    if row.status == DocumentStatus::Issued {
        let blocked = !view.void_blockers.is_empty();
        let void = action_button(
            ui,
            Some(ActionRole::Destructive),
            !blocked,
            texts.tr("credit_notes.void"),
        );
        if void.clicked() {
            intents.push(Intent::Void);
        }
        if blocked {
            status::label(ui, Tone::Warning, texts.tr("credit_notes.void.blocked"));
        }
    }
    if view.original.is_some() && ui.button(texts.tr("documents.record.archive")).clicked() {
        intents.push(Intent::Archive);
    }
    // Offered while the backend reports credit still to refund.
    // <!-- CANON GAP: V142 names no "Record refund" action; FR-34 starts from
    // the refundable credit shown here. -->
    let open = row.unrefunded.as_ref();
    if row.status == DocumentStatus::Issued
        && open.is_some_and(|open| crate::features::refunds::worker::is_left(&open.amount))
        && ui.button(texts.tr("refunds.from_credit_note")).clicked()
    {
        intents.push(Intent::RecordRefund);
    }
    let number = view.number.as_deref();
    let number = number.unwrap_or_else(|| texts.tr("credit_notes.value.not_numbered"));
    page.field(ui, "credit_notes.field.number", number);
    page.field(ui, "credit_notes.field.code", &view.code);
    page.field(ui, "credit_notes.field.client", &record.client);
    page.field(ui, "credit_notes.field.issue_on", &page.date(row.issue_on));
    page.field(ui, "credit_notes.field.currency", &invoice.currency);
    let original = invoice.number.as_deref().unwrap_or(&invoice.code);
    page.field(ui, "credit_notes.field.invoice", original);
    if let Some(void) = &view.void {
        let on = page.date(Some(void.voided_on));
        page.field(ui, "credit_notes.field.voided_on", &on);
        page.field(ui, "credit_notes.field.reason", &void.reason);
    }

    page.section(ui, "credit_notes.amounts");
    page.amount(ui, "credit_notes.field.net", &view.totals.net);
    page.amount(ui, "credit_notes.field.tax_basis", &view.totals.tax_basis);
    page.amount(ui, "credit_notes.field.tax_total", &view.totals.tax_total);
    page.amount(ui, "credit_notes.field.credit_amount", &view.totals.total);
    page.optional(ui, "credit_notes.field.reduction", row.reduction.as_ref());
    page.optional(ui, "credit_notes.field.refundable", row.refundable.as_ref());
    let label = "credit_notes.field.remaining_refundable";
    page.optional(ui, label, row.unrefunded.as_ref());
    page.optional(
        ui,
        "credit_notes.field.base_total",
        view.base_total.as_ref(),
    );
    historical_rate(ui, view.rate.as_ref(), page);
    lines(ui, view, page);

    page.section(ui, "credit_notes.refunds");
    if record.refunds.is_empty() {
        ui.label(texts.tr("credit_notes.refunds.none"));
    }
    for settlement in &record.refunds {
        allocation(ui, settlement, page);
    }
    ui.label(texts.tr("credit_notes.review.no_fx"));
    if !record.payment_fx.is_empty() {
        page.section(ui, "credit_notes.payment_fx");
        for settlement in &record.payment_fx {
            let on = page.date(Some(settlement.effective_on));
            let value = gain_or_loss(&settlement.effective_difference, page.language);
            form::read_only(ui, &on, &value);
        }
    }
    page.field(ui, "credit_notes.field.policy", &view.totals.calc_policy);
    ui.label(texts.tr("credit_notes.document.unavailable"));
}

/// One refund allocation: both native amounts, its rates and what it realized.
fn allocation(ui: &mut egui::Ui, found: &SettlementView, page: Page) {
    // The leg that is not the credit note names the refund.
    let paid = found.legs.iter().find(|leg| leg.role != LegRole::Target);
    let refund = paid.and_then(|leg| leg.record.number.as_deref().or(leg.record.code.as_deref()));
    let refund = refund.unwrap_or_default();
    let on = page.date(Some(found.effective_on));
    ui.strong(format!("{refund} · {on}"));
    for leg in &found.legs {
        let (amount, base) = match leg.role {
            LegRole::Target => (
                "credit_notes.field.credit_side",
                "credit_notes.field.historical_base",
            ),
            _ => (
                "credit_notes.field.refund_side",
                "credit_notes.field.refund_base",
            ),
        };
        page.amount(ui, amount, &leg.amount);
        let share = available(&leg.effective_share, page.language);
        page.field(ui, base, &share);
    }
    if let Some(implied) = &found.implied_rate {
        let implied = localized(page.language, implied);
        page.field(ui, "credit_notes.field.implied_rate", &implied);
    }
    for rate in &found.rates {
        let value = rate_text(rate, page);
        page.field(ui, "credit_notes.field.applied_rate", &value);
    }
    let value = gain_or_loss(&found.effective_difference, page.language);
    page.field(ui, "credit_notes.field.realized_fx", &value);
}

/// The void confirmation (C51): date and reason, the plan, then the commit.
fn void_dialog(
    ctx: &egui::Context,
    operation: &mut Operation,
    page: Page,
    intents: &mut Vec<Intent>,
) {
    let texts = page.texts;
    let modal = egui::Modal::new(egui::Id::new("credit-note-void")).show(ctx, |ui| {
        ui.set_width(PICKER_WIDTH.min(ui.ctx().content_rect().width() * 0.9));
        ui.strong(texts.tr("credit_notes.void.title"));
        ui.label(texts.tr("credit_notes.void.consequence"));
        let cancel = ui.button(texts.tr("shell.commit.cancel"));
        if std::mem::take(&mut operation.opening) {
            cancel.request_focus();
        }
        if cancel.clicked() {
            intents.push(Intent::Close);
        }
        let flow = &mut operation.flow;
        let label = texts.tr("credit_notes.field.voided_on");
        let on = entry(flow, FieldId::DocumentVoidedOn, label);
        form::date(ui, on, &mut flow.entries.on, texts);
        let label = texts.tr("credit_notes.field.reason");
        let reason = entry(flow, FieldId::DocumentVoidReason, label);
        form::multiline(ui, reason, &mut flow.entries.reason, texts);
        outcome(ui, flow, page, intents);
        if let Some(plan) = flow.plan()
            && let Some(FinancialPreview::CreditVoid(preview)) = plan.financial.as_deref()
        {
            removed(ui, preview, page);
        }
        commit_buttons(
            ui,
            flow,
            "credit_notes.void.plan",
            "credit_notes.void.confirm",
            page,
            intents,
        );
    });
    if modal.should_close() {
        intents.push(Intent::Close);
    }
}

fn removed(ui: &mut egui::Ui, preview: &VoidPreview, page: Page) {
    let label = "credit_notes.field.turnover_removed";
    page.amount(ui, label, &preview.turnover_removed);
    page.amount(ui, "credit_notes.field.base_removed", &preview.base_removed);
}
