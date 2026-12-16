//! The issue review (V65) and the commit buttons it shares with the void
//! dialog. The commit stays off until the plan of the entries is shown.
// <!-- CANON GAP: V65 lists a remaining creditable amount, which no DTO returns
// (the UI computes none), and a reason, which a draft has not. The PDF choice is
// left out: M4 renders no documents. -->

use eframe::egui;
use wl_backend_api::{CreditIssuePreview, DocumentStatus, FieldId, FinancialPreview};

use super::flow::Flow;
use super::model::{Intent, Model};
use super::view::Page;
use super::view_record::{historical_rate, lines};
use super::worker::Record;
use crate::features::documents;
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::form::{self, Field};
use crate::widgets::scroll;
use crate::widgets::state;

pub(super) fn entry<'a>(flow: &mut Flow, id: FieldId, label: &'a str) -> Field<'a> {
    let focus = flow.focus == Some(id);
    if focus {
        flow.focus = None;
    }
    Field {
        label,
        required: true,
        error: flow.error(id),
        focus,
    }
}

/// The failure and, after a change elsewhere, the two ways on (C53).
pub(super) fn outcome(ui: &mut egui::Ui, flow: &Flow, page: Page, intents: &mut Vec<Intent>) {
    if let Some(failure) = flow.failure {
        page.failed(ui, failure, flow.why.as_ref());
    }
    if flow.stale {
        match conflict::show(ui, &[], page.texts) {
            Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
            Some(Resolution::Reload) => intents.push(Intent::Reload),
            _ => {}
        }
    }
}

/// Show the plan, then commit it: the commit names the action and Enter never
/// accepts it (C51).
pub(super) fn commit_buttons(
    ui: &mut egui::Ui,
    flow: &Flow,
    plan: &'static str,
    accept: &'static str,
    page: Page,
    intents: &mut Vec<Intent>,
) {
    let texts = page.texts;
    let idle = !flow.is_pending() && !flow.stale;
    if flow.is_pending() {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
    }
    let show = egui::Button::new(texts.tr(plan));
    if ui.add_enabled(idle, show).clicked() {
        intents.push(Intent::Plan);
    }
    let accept = egui::Button::new(texts.tr(accept));
    let enabled = idle && flow.plan().is_some();
    let accepted = ui.add_enabled(enabled, accept).clicked();
    if accepted && !ui.input(|input| input.key_pressed(egui::Key::Enter)) {
        intents.push(Intent::Commit);
    }
}

pub fn show(ui: &mut egui::Ui, model: &mut Model, page: Page, intents: &mut Vec<Intent>) {
    let Model {
        operation: Some(operation),
        record,
        ..
    } = model
    else {
        return;
    };
    let texts = page.texts;
    ui.strong(texts.tr("credit_notes.review.title"));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    if record.value().is_some() && ui.button(texts.tr("documents.record.preview")).clicked() {
        intents.push(Intent::Preview);
    }
    let area = egui::ScrollArea::vertical().id_salt("credit-note-review");
    scroll::show(ui, area, |ui| {
        if let Some(failure) = record.failure()
            && state::error(ui, failure, texts).is_some()
        {
            intents.push(Intent::Retry);
        }
        let label = texts.tr("credit_notes.field.issue_on");
        let flow = &mut operation.flow;
        let on = entry(flow, FieldId::CreditNoteIssueOn, label);
        form::date(ui, on, &mut flow.entries.on, texts);
        outcome(ui, flow, page, intents);
        document(ui, flow, page, intents);
        match record.value() {
            None => {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
            }
            Some(record) => subject(ui, record, page),
        }
        if let Some(plan) = flow.plan()
            && let Some(FinancialPreview::CreditIssue(preview)) = plan.financial.as_deref()
        {
            for provisional in &plan.provisional {
                let label = "credit_notes.field.number_provisional";
                page.field(ui, label, &provisional.number);
            }
            split(ui, preview, page);
        }
        commit_buttons(
            ui,
            flow,
            "credit_notes.review.plan",
            "credit_notes.issue",
            page,
            intents,
        );
    });
}

/// The document of the issue: what it is made with, what is known of its
/// stages and, when the validation blocks, the way out (V104, V121, V122).
fn document(ui: &mut egui::Ui, flow: &mut Flow, page: Page, intents: &mut Vec<Intent>) {
    let choices = flow.review.choices.value().map_or(&[][..], Vec::as_slice);
    let rows = documents::stages::review_rows(DocumentStatus::Draft, flow.plan(), choices);
    let mut asked = Vec::new();
    let Flow {
        entries, review, ..
    } = flow;
    let texts = page.texts;
    documents::panel::issue(
        ui,
        &mut entries.document,
        review,
        &rows,
        page.language,
        texts,
        &mut asked,
    );
    intents.extend(asked.into_iter().map(Intent::Document));
}

/// The original invoice and its historical rate.
fn subject(ui: &mut egui::Ui, record: &Record, page: Page) {
    let invoice = &record.invoice;
    let number = invoice.number.as_deref().unwrap_or(&invoice.code);
    page.field(ui, "credit_notes.field.invoice", number);
    page.field(ui, "credit_notes.field.client", &record.client);
    historical_rate(ui, invoice.rate.as_ref(), page);
    lines(ui, &record.view, page);
}

/// What the confirmation is bound to: each part on its own (FR-32).
fn split(ui: &mut egui::Ui, preview: &CreditIssuePreview, page: Page) {
    page.section(ui, "credit_notes.review.effect");
    let totals = &preview.totals;
    page.amount(ui, "credit_notes.field.net", &totals.net);
    page.amount(ui, "credit_notes.field.tax_basis", &totals.tax_basis);
    page.amount(ui, "credit_notes.field.tax_total", &totals.tax_total);
    page.amount(ui, "credit_notes.field.credit_amount", &totals.total);
    page.amount(ui, "credit_notes.field.base_total", &preview.base_total);
    page.amount(ui, "credit_notes.field.reduction", &preview.reduction);
    page.amount(ui, "credit_notes.field.refundable", &preview.refundable);
    let after = &preview.invoice_after.outstanding;
    page.amount(ui, "credit_notes.field.outstanding_after", after);
    ui.label(page.texts.tr("credit_notes.review.no_fx"));
    ui.label(page.texts.tr("credit_notes.review.immutable"));
}
