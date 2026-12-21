//! The issue review (V63), the void confirmation (V90) and the discard
//! confirmation. The commit stays off until the plan of the entries is shown.
// <!-- CANON GAP: V90 has no field for the void date and no dry-run step; both
// are required by FR-10 and FR-47. V63 names the previews V104 and V121 to
// V123 (document output), which M4 does not render. -->

use eframe::egui;
use wl_backend_api::{
    Consequence, ConsequenceCode, DocumentStatus, FieldId, FinancialPreview, IssuePreview,
    IssueWarning, Plan,
};

use super::Model;
use super::form::shown_date;
use super::model::Intent;
use super::operation::{Kind, Operation};
use super::view::money;
use super::view_draft::negative_net;
use super::view_record::{self, Page, failed};
use super::worker::{Invoice, Record};
use crate::features::documents;
use crate::forms::flow::action_button;
use crate::i18n::Catalog;
use crate::widgets::button::ActionRole;
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::PICKER_WIDTH;
use crate::widgets::state;

pub fn is_review(model: &Model) -> bool {
    let operation = model.operation.as_ref();
    operation.is_some_and(|operation| matches!(operation.kind, Kind::Issue(_)))
}

fn entry<'a>(operation: &mut Operation, id: FieldId, label: &'a str, required: bool) -> Field<'a> {
    let focus = operation.focus == Some(id);
    if focus {
        operation.focus = None;
    }
    Field {
        label,
        required,
        error: operation.error(id),
        focus,
    }
}

fn date_entry(
    ui: &mut egui::Ui,
    operation: &mut Operation,
    id: FieldId,
    label: &str,
    required: bool,
    pick: impl FnOnce(&mut super::form::Entries) -> &mut String,
    texts: &'static Catalog,
) {
    let field = entry(operation, id, label, required);
    form::date(ui, field, pick(&mut operation.entries), texts);
}

/// The failure in the place it belongs to: a field, or below them all.
fn failure(ui: &mut egui::Ui, operation: &Operation, at: Option<FieldId>, texts: &'static Catalog) {
    if let Some(failure) = operation.failure
        && operation.failure_at == at
    {
        failed(ui, failure, texts);
    }
}

fn conflict_panel(
    ui: &mut egui::Ui,
    operation: &Operation,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if !operation.stale {
        return;
    }
    match conflict::show(ui, &[], texts) {
        Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
        Some(Resolution::Reload) => intents.push(Intent::Reload),
        _ => {}
    }
}

/// What the commit actions need of the operation, read before the body takes
/// the operation to draw its fields.
struct Commit {
    pending: bool,
    /// Nothing is in flight, the record is read and no change is waiting.
    idle: bool,
    planned: bool,
}

impl Commit {
    fn of(operation: &Operation, ready: bool) -> Self {
        let pending = operation.is_pending();
        Self {
            pending,
            idle: ready && !pending && !operation.stale,
            planned: operation.plan().is_some(),
        }
    }

    fn state(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        if self.pending {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
    }

    /// Show the plan, then commit it: the commit names the action and is off
    /// until the plan of these entries is here.
    fn actions(
        &self,
        ui: &mut egui::Ui,
        (accept, role): (&'static str, Option<ActionRole>),
        plan: &'static str,
        texts: &'static Catalog,
    ) -> Option<Intent> {
        let show = egui::Button::new(texts.tr(plan));
        let shown = ui.add_enabled(self.idle, show).clicked();
        let enabled = self.idle && self.planned;
        let accepted = action_button(ui, role, enabled, texts.tr(accept)).clicked();
        // Enter never accepts (C51).
        let accepted = accepted && !ui.input(|input| input.key_pressed(egui::Key::Enter));
        if accepted {
            Some(Intent::Commit)
        } else {
            shown.then_some(Intent::Plan)
        }
    }
}

/// The commit actions of the void dialog: the void is destructive (C12).
fn commit_buttons(
    ui: &mut egui::Ui,
    operation: &Operation,
    ready: bool,
    accept: &'static str,
    plan: &'static str,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let commit = Commit::of(operation, ready);
    commit.state(ui, texts);
    let accept = (accept, Some(ActionRole::Destructive));
    intents.extend(commit.actions(ui, accept, plan, texts));
}

/// The bar of the issue review (C31, AM-13): the state on the left, the plan
/// and the issue, then Cancel rightmost.
fn review_bar(
    ui: &mut egui::Ui,
    commit: &Commit,
    accept: &'static str,
    plan: &'static str,
    texts: &'static Catalog,
) -> Option<Intent> {
    ui.separator();
    ui.horizontal(|ui| {
        commit.state(ui, texts);
        // Laid out left to right, so that Tab follows the reading order, and
        // pushed right by the width the group took in the previous frame.
        let width_id = ui.id().with("review-actions");
        let last = ui
            .data(|data| data.get_temp::<f32>(width_id))
            .unwrap_or(0.0);
        ui.add_space((ui.available_width() - last).max(0.0));
        let group = ui.horizontal(|ui| {
            let chosen = commit.actions(ui, (accept, None), plan, texts);
            let cancel = ui.button(texts.tr("shell.commit.cancel")).clicked();
            chosen.or(cancel.then_some(Intent::Close))
        });
        let width = group.response.rect.width();
        if (width - last).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(width_id, width));
            ui.ctx().request_repaint();
        }
        group.inner
    })
    .inner
}

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let page = Page {
        language: model.language(),
        texts,
    };
    let model_language = page.language;
    let Model {
        operation: Some(operation),
        record,
        ..
    } = model
    else {
        return;
    };
    ui.strong(texts.tr("invoices.review.title"));
    let invoice = match record.value() {
        Some(Record::Invoice(invoice)) => Some(invoice.as_ref()),
        _ => None,
    };
    let commit = Commit::of(operation, invoice.is_some());
    let mut chosen = None;
    let body = |ui: &mut egui::Ui| {
        if let Some(found) = record.failure()
            && state::error(ui, found, texts).is_some()
        {
            intents.push(Intent::Retry);
        }
        let issue_on = texts.tr("invoices.field.issue_on");
        let due_on = texts.tr("invoices.field.due_on");
        let rate_on = texts.tr("invoices.field.rate_on");
        let on = FieldId::InvoiceIssueOn;
        date_entry(ui, operation, on, issue_on, true, |e| &mut e.on, texts);
        let due = FieldId::InvoiceDueOn;
        date_entry(ui, operation, due, due_on, false, |e| &mut e.due_on, texts);
        failure(ui, operation, Some(due), texts);
        ui.weak(texts.tr("invoices.due_on.default"));
        let rate = entry(
            operation,
            FieldId::InvoiceRate,
            texts.tr("invoices.field.rate"),
            false,
        );
        form::number(ui, rate, &mut operation.entries.rate, "", texts);
        failure(ui, operation, Some(FieldId::InvoiceRate), texts);
        ui.weak(texts.tr("invoices.rate.hint"));
        let field = Field {
            label: rate_on,
            required: false,
            error: None,
            focus: false,
        };
        form::date(ui, field, &mut operation.entries.rate_on, texts);
        failure(ui, operation, None, texts);
        if let Some(invoice) = invoice
            && Model::net_refused(operation.failure)
        {
            lowering(ui, invoice, texts);
        }
        conflict_panel(ui, operation, texts, intents);
        document(ui, operation, model_language, texts, intents);
        match invoice {
            None => {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
            }
            Some(invoice) => {
                if let Some(plan) = operation.plan() {
                    issue_plan(ui, &page, invoice, plan);
                }
            }
        }
    };
    let bar = |ui: &mut egui::Ui| {
        chosen = review_bar(ui, &commit, "invoices.issue", "invoices.review.plan", texts);
    };
    form::editor(ui, egui::Id::new("invoice-review"), body, bar);
    intents.extend(chosen);
}

/// The document of the issue: what it is made with, what is known of its
/// stages and, when the validation blocks, the way out (V104, V121, V122).
fn document(
    ui: &mut egui::Ui,
    operation: &mut Operation,
    language: wl_backend_api::Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let mut asked = Vec::new();
    let choices = operation
        .review
        .choices
        .value()
        .map_or(&[][..], Vec::as_slice);
    let rows = documents::stages::review_rows(DocumentStatus::Draft, operation.plan(), choices);
    let Operation {
        entries, review, ..
    } = operation;
    documents::panel::issue(
        ui,
        &mut entries.document,
        review,
        &rows,
        language,
        texts,
        &mut asked,
    );
    intents.extend(asked.into_iter().map(Intent::Document));
}

fn lowering(ui: &mut egui::Ui, invoice: &Invoice, texts: &'static Catalog) {
    let components = invoice.detail.totals.components.iter();
    let lowering = components.filter(|found| found.amount.amount.starts_with('-'));
    let names = lowering.map(|found| (found.position as usize, found.label.clone()));
    negative_net(ui, names, texts);
}

fn consequence_word(code: ConsequenceCode) -> Option<&'static str> {
    Some(match code {
        ConsequenceCode::DocumentIssued => "invoices.consequence.issued",
        ConsequenceCode::DocumentVoided => "invoices.consequence.voided",
        ConsequenceCode::NumberAllocated => "invoices.consequence.number",
        ConsequenceCode::JobsReleased => "invoices.consequence.jobs_released",
        _ => return None,
    })
}

fn consequences(ui: &mut egui::Ui, page: &Page, found: &[Consequence]) {
    for consequence in found {
        if let Some(word) = consequence_word(consequence.code) {
            let count = consequence.count.to_string();
            ui.label(page.texts.tr_args(word, &[("count", &count)]));
        }
    }
}

/// Exactly what the confirmation is bound to, as the backend sent it.
fn issue_plan(ui: &mut egui::Ui, page: &Page, invoice: &Invoice, plan: &Plan) {
    let Some(FinancialPreview::InvoiceIssue(preview)) = plan.financial.as_deref() else {
        return;
    };
    let preview: &IssuePreview = preview;
    page.section(ui, "invoices.review.will");
    page.field(ui, "invoices.field.client", &preview.client_snapshot.name);
    for provisional in &plan.provisional {
        page.field(ui, "invoices.field.number_provisional", &provisional.number);
    }
    let issue_on = shown_date(preview.issue_on, page.language);
    page.field(ui, "invoices.field.issue_on", &issue_on);
    let due_on = shown_date(preview.due_on, page.language);
    page.field(ui, "invoices.field.due_on", &due_on);
    view_record::lines(ui, page, &invoice.detail);
    let base = Some(&preview.base_total);
    view_record::totals(ui, page, &preview.totals, base, preview.rate.as_ref());
    for warning in &preview.warnings {
        let word = match warning {
            IssueWarning::IssueDateBeforeLastNumber => "invoices.warning.backdated",
            IssueWarning::RateDateAfterIssueDate => "invoices.warning.rate_date",
        };
        let color = ui.visuals().warn_fg_color;
        ui.colored_label(color, format!("⚠ {}", page.texts.tr(word)));
    }
    consequences(ui, page, &plan.consequences);
    ui.label(page.texts.tr("invoices.review.immutable"));
}

/// The void confirmation and the discard confirmation, over the record.
pub fn dialogs(
    ctx: &egui::Context,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if let Some(focus) = &mut model.action.discarding {
        let dialog = Confirmation {
            id: "invoice-discard",
            title: texts.tr("invoices.discard.title"),
            consequences: &[texts.tr("invoices.discard.consequence")],
            accept: texts.tr("invoices.discard.confirm"),
            role: ActionRole::Destructive,
        };
        if let Some(accept) = dialog::show(ctx, &dialog, focus, texts) {
            intents.push(Intent::DecideDiscard(accept));
        }
    }
    let page = Page {
        language: model.language(),
        texts,
    };
    let ready = matches!(model.record.value(), Some(Record::Invoice(_)));
    let Some(operation) = &mut model.operation else {
        return;
    };
    let modal = egui::Modal::new(egui::Id::new("invoice-void")).show(ctx, |ui| {
        ui.set_width(PICKER_WIDTH.min(ui.ctx().content_rect().width() * 0.9));
        ui.strong(texts.tr("invoices.void.title"));
        ui.label(texts.tr("invoices.void.consequence"));
        let cancel = ui.button(texts.tr("shell.commit.cancel"));
        if std::mem::take(&mut operation.opening) {
            cancel.request_focus();
        }
        if cancel.clicked() {
            intents.push(Intent::Close);
        }
        let voided_on = texts.tr("invoices.field.voided_on");
        let on = FieldId::DocumentVoidedOn;
        date_entry(ui, operation, on, voided_on, true, |e| &mut e.on, texts);
        let reason = texts.tr("invoices.field.reason");
        let field = entry(operation, FieldId::DocumentVoidReason, reason, true);
        form::multiline(ui, field, &mut operation.entries.reason, texts);
        failure(ui, operation, None, texts);
        conflict_panel(ui, operation, texts, intents);
        if let Some(plan) = operation.plan() {
            void_plan(ui, &page, plan);
        }
        commit_buttons(
            ui,
            operation,
            ready,
            "invoices.void.confirm",
            "invoices.void.plan",
            texts,
            intents,
        );
    });
    if modal.should_close() {
        intents.push(Intent::Close);
    }
}

fn void_plan(ui: &mut egui::Ui, page: &Page, plan: &Plan) {
    let Some(FinancialPreview::InvoiceVoid(preview)) = plan.financial.as_deref() else {
        return;
    };
    let (language, texts) = (page.language, page.texts);
    let turnover = money(Some(&preview.turnover_removed), language, texts);
    page.field(ui, "invoices.field.turnover_removed", &turnover);
    let base = money(Some(&preview.base_removed), language, texts);
    page.field(ui, "invoices.field.base_removed", &base);
    consequences(ui, page, &plan.consequences);
}
