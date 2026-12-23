//! The view of one invoice (V20): the frozen facts, lines, totals, rate,
//! balance, settlements and linked documents, with the actions its status
//! allows. Nothing here writes: each action is an intent.
// <!-- CANON GAP: V20 names "Preview document" as primary action; it opens the
// documents module, as does the archived original. Linked records are
// shown as text, not as links. The V20 line grid and settlement breakdown are
// read-only fields (C29): the shared grid selects and opens rows. -->

use eframe::egui;
use wl_backend_api::{
    Amount, DifferenceKind, DocumentStatus, FinanceFlag, InvoiceDetail, InvoiceTotalsView,
    Language, LegacyInvoiceView, RateSnapshotView, RateSource, RecordKind, RecordRef,
    SettlementKindView, SettlementView,
};

use super::Model;
use super::model::Intent;
use super::view::{date, flag_word, money, state_text, status_word};
use super::view_draft::exclusion_word;
use super::worker::{Invoice, Record};
use crate::features::documents;
use crate::forms::flow::action_button;
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::amount::{amount, available, gain_or_loss};
use crate::widgets::button::ActionRole;
use crate::widgets::form::read_only;
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::scroll;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

/// The C74 words of a failure where the next action is another control.
pub(super) fn failed(ui: &mut egui::Ui, failure: Failure, texts: &'static Catalog) {
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {}", failure.message(texts)));
    if let Some(detail) = failure.detail(texts) {
        ui.label(detail);
    }
}

/// What every part of the record is drawn with.
pub(super) struct Page {
    pub language: Language,
    pub texts: &'static Catalog,
}

impl Page {
    pub(super) fn field(&self, ui: &mut egui::Ui, label: &'static str, value: &str) {
        read_only(ui, self.texts.tr(label), value);
    }

    pub(super) fn amount(&self, ui: &mut egui::Ui, label: &'static str, figure: &Amount) {
        self.field(ui, label, &amount(figure, self.language));
    }

    pub(super) fn section(&self, ui: &mut egui::Ui, title: &'static str) {
        ui.add_space(SECTION_GAP);
        ui.strong(self.texts.tr(title));
    }

    fn number(&self, text: &str) -> String {
        localized(self.language, text)
    }

    fn flags(&self, ui: &mut egui::Ui, flags: &[FinanceFlag]) {
        for flag in flags {
            status::label(ui, Tone::Warning, self.texts.tr(flag_word(*flag)));
        }
    }
}

pub fn show(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    if ui.button(texts.tr("invoices.back")).clicked() {
        intents.push(Intent::Back);
    }
    if let Some(failure) = model.action.failure {
        failed(ui, failure, texts);
    }
    if let Some(failure) = model.record.failure() {
        if state::error(ui, failure, texts).is_some() {
            intents.push(Intent::Retry);
        }
        return;
    }
    let page = Page {
        language: model.language(),
        texts,
    };
    let client = model.shown.as_ref().map_or("", |shown| &shown.client);
    let area = egui::ScrollArea::vertical().id_salt("invoice-record");
    scroll::show(ui, area, |ui| match model.record.value() {
        None => {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
        Some(Record::Invoice(invoice)) => {
            let busy = model.action.pending.is_some();
            actions(ui, &page, invoice, busy, intents);
            let issued = model.issued.as_ref();
            if let Some((_, evidence)) = issued.filter(|(id, _)| *id == invoice.detail.id) {
                documents::panel::result(ui, evidence, texts);
            }
            record(ui, &page, client, invoice);
        }
        Some(Record::Legacy(invoice)) => legacy(ui, &page, client, invoice),
    });
}

fn record(ui: &mut egui::Ui, page: &Page, client: &str, invoice: &Invoice) {
    let (texts, detail) = (page.texts, &invoice.detail);
    let (tone, state) = state_text(detail.status, detail.settlement, detail.overdue, &[], texts);
    status::label(ui, tone, &state);
    page.flags(ui, &detail.flags);
    excluded(ui, page, invoice);
    header(ui, page, client, detail);
    lines(ui, page, detail);
    let (base, rate) = (detail.base_total.as_ref(), detail.rate.as_ref());
    totals(ui, page, &detail.totals, base, rate);
    balance(ui, page, detail);
    settlements(ui, page, invoice);
    linked(ui, page, detail);
}

/// What the status allows (V20). The backend still decides.
fn actions(
    ui: &mut egui::Ui,
    page: &Page,
    invoice: &Invoice,
    busy: bool,
    intents: &mut Vec<Intent>,
) {
    let detail = &invoice.detail;
    let offered: &[(&str, Intent)] = match detail.status {
        DocumentStatus::Draft => &[
            ("invoices.review", Intent::Review),
            ("invoices.edit", Intent::Edit),
            ("invoices.discard", Intent::Discard),
        ],
        DocumentStatus::Issued => &[("invoices.void", Intent::Void)],
        DocumentStatus::Void => &[("invoices.correct", Intent::Correct)],
    };
    let blocked = detail.status == DocumentStatus::Issued && !detail.void_blockers.is_empty();
    ui.horizontal_wrapped(|ui| {
        for (name, intent) in offered {
            // Discarding a draft and voiding an invoice end it (C12).
            let role =
                matches!(intent, Intent::Discard | Intent::Void).then_some(ActionRole::Destructive);
            let enabled = !busy && !blocked;
            if action_button(ui, role, enabled, page.texts.tr(name)).clicked() {
                intents.push(*intent);
            }
        }
        // V20: the preview of a draft, and the archive of an issued original.
        let documents: &[(&str, Intent, bool)] = &[
            (
                "documents.record.preview",
                Intent::Preview,
                detail.status == DocumentStatus::Draft,
            ),
            (
                "documents.record.archive",
                Intent::Archive,
                detail.original.is_some(),
            ),
        ];
        for (name, intent, offered) in documents {
            let button = egui::Button::new(page.texts.tr(name));
            if *offered && ui.add_enabled(!busy, button).clicked() {
                intents.push(*intent);
            }
        }
        if busy {
            ui.spinner();
        }
    });
    if blocked {
        let reason = page.texts.tr("invoices.void.blocked");
        status::label(ui, Tone::Warning, reason);
        let blockers = blocker_labels(invoice, page).join("; ");
        page.field(ui, "invoices.field.blockers", &blockers);
    }
}

/// The jobs a correction draft could not take over (FR-11).
fn excluded(ui: &mut egui::Ui, page: &Page, invoice: &Invoice) {
    if invoice.excluded.is_empty() {
        return;
    }
    page.section(ui, "invoices.excluded_jobs");
    for (code, reason) in &invoice.excluded {
        let reason = page.texts.tr(exclusion_word(*reason));
        status::label(ui, Tone::Warning, &format!("{code} · {reason}"));
    }
}

fn header(ui: &mut egui::Ui, page: &Page, client: &str, detail: &InvoiceDetail) {
    let (language, texts) = (page.language, page.texts);
    let number = detail.number.as_deref();
    let number = number.unwrap_or_else(|| texts.tr("invoices.value.not_numbered"));
    page.field(ui, "invoices.field.number", number);
    page.field(ui, "invoices.field.code", &detail.code);
    // An issued invoice keeps the name it was issued with.
    let snapshot = detail.client_snapshot.as_ref();
    let client = snapshot.map_or(client, |snapshot| &snapshot.name);
    page.field(ui, "invoices.field.client", client);
    let issue_on = date(detail.issue_on, language, texts);
    page.field(ui, "invoices.field.issue_on", &issue_on);
    let due_on = date(detail.due_on, language, texts);
    page.field(ui, "invoices.field.due_on", &due_on);
    page.field(ui, "invoices.field.currency", &detail.currency);
}

pub(super) fn lines(ui: &mut egui::Ui, page: &Page, detail: &InvoiceDetail) {
    page.section(ui, "invoices.lines");
    for line in &detail.lines {
        let name = format!(
            "{}. {} ({})",
            line.position, line.description, line.job_code
        );
        let mut quantity = page.number(&line.quantity);
        if let Some(unit) = &line.unit {
            quantity = format!("{quantity} {unit}");
        }
        if let Some(rate) = &line.rate {
            quantity = format!("{quantity} × {}", page.number(rate));
        }
        let value = format!("{quantity} · {}", amount(&line.amount, page.language));
        read_only(ui, &name, &value);
        page.amount(ui, "invoices.field.credited", &line.credited);
    }
}

pub(super) fn totals(
    ui: &mut egui::Ui,
    page: &Page,
    totals: &InvoiceTotalsView,
    base_total: Option<&Amount>,
    rate: Option<&RateSnapshotView>,
) {
    let (language, texts) = (page.language, page.texts);
    page.section(ui, "invoices.totals");
    page.amount(ui, "invoices.field.lines_total", &totals.lines_total);
    for component in &totals.components {
        let label = match &component.percent {
            Some(percent) => format!("{} ({}%)", component.label, page.number(percent)),
            None => component.label.clone(),
        };
        read_only(ui, &label, &amount(&component.amount, language));
    }
    page.amount(ui, "invoices.field.net", &totals.net);
    page.amount(ui, "invoices.field.tax_total", &totals.tax_total);
    page.amount(ui, "invoices.field.total", &totals.total);
    let base = money(base_total, language, texts);
    page.field(ui, "invoices.field.base_total", &base);
    if let Some(rate) = rate {
        let source = texts.tr(match rate.source {
            RateSource::Entered => "invoices.rate_source.entered",
            RateSource::Catalogue => "invoices.rate_source.catalogue",
        });
        let value = format!(
            "1 {} = {} {} · {} · {source}",
            rate.currency,
            page.number(&rate.rate),
            rate.base_currency,
            date(Some(rate.rate_on), language, texts),
        );
        page.field(ui, "invoices.field.rate", &value);
    }
}

/// Only an issued invoice has a balance.
fn balance(ui: &mut egui::Ui, page: &Page, detail: &InvoiceDetail) {
    let Some(balance) = &detail.balance else {
        return;
    };
    page.section(ui, "invoices.balance");
    let as_of = date(Some(balance.as_of), page.language, page.texts);
    page.field(ui, "invoices.field.as_of", &as_of);
    for (label, figure) in [
        ("invoices.field.paid", &balance.paid),
        ("invoices.field.credited", &balance.credited_reduction),
        ("invoices.field.adjusted", &balance.adjusted),
        ("invoices.field.outstanding", &balance.outstanding),
        ("invoices.field.refundable", &balance.refundable_credit),
        (
            "invoices.field.base_remaining",
            &balance.historical_base_remaining,
        ),
    ] {
        page.amount(ui, label, figure);
    }
}

fn kind_word(kind: SettlementKindView) -> &'static str {
    match kind {
        SettlementKindView::PaymentAllocation => "invoices.settlement_kind.payment_allocation",
        SettlementKindView::RefundAllocation => "invoices.settlement_kind.refund_allocation",
        SettlementKindView::CreditReduction => "invoices.settlement_kind.credit_reduction",
        SettlementKindView::WriteOff => "invoices.settlement_kind.write_off",
        SettlementKindView::Rounding => "invoices.settlement_kind.rounding",
        SettlementKindView::LegacyPhantom => "invoices.settlement_kind.legacy_phantom",
    }
}

/// Where each part of the balance came from, with its exchange difference.
fn settlements(ui: &mut egui::Ui, page: &Page, invoice: &Invoice) {
    page.section(ui, "invoices.settlements");
    if invoice.settlements.is_empty() {
        ui.label(page.texts.tr("invoices.value.none"));
    }
    for settlement in &invoice.settlements {
        self::settlement(ui, page, &invoice.detail, settlement);
    }
}

fn settlement(ui: &mut egui::Ui, page: &Page, detail: &InvoiceDetail, found: &SettlementView) {
    let (language, texts) = (page.language, page.texts);
    let on = date(Some(found.effective_on), language, texts);
    let name = format!("{on} · {}", texts.tr(kind_word(found.kind)));
    let here = found.legs.iter().filter(|leg| leg.record.id == detail.id.0);
    let shares: Vec<String> = here.map(|leg| amount(&leg.amount, language)).collect();
    read_only(ui, &name, &shares.join(", "));
    match found.difference_kind {
        DifferenceKind::RealizedFx => {
            let value = gain_or_loss(&found.effective_difference, language);
            page.field(ui, "invoices.field.realized_fx", &value);
        }
        DifferenceKind::RoundingResidual => {
            let value = available(&found.effective_difference, language);
            page.field(ui, "invoices.field.rounding_residual", &value);
        }
        DifferenceKind::NoDifference => {}
    }
    if let Some(reason) = &found.reason {
        page.field(ui, "invoices.field.reason", reason);
    }
    if let Some(reversal) = &found.reversal {
        let on = date(Some(reversal.effective_on), language, texts);
        let value = format!("{on} · {}", reversal.reason);
        page.field(ui, "invoices.field.reversed", &value);
    }
}

/// What names each record that blocks voiding (FR-19): a document by its
/// number or code, a settlement by its kind, its date and the code of the other
/// leg where it has one. A settlement whose view was not read gets the generic
/// word, never nothing.
pub(super) fn blocker_labels(invoice: &Invoice, page: &Page) -> Vec<String> {
    let blockers = &invoice.detail.void_blockers;
    blockers
        .iter()
        .map(|record| match record.kind {
            RecordKind::Settlement => settlement_label(invoice, page, record),
            _ => named_one(record).unwrap_or_else(|| page.texts.tr(GENERIC_SETTLEMENT).to_owned()),
        })
        .collect()
}

const GENERIC_SETTLEMENT: &str = "invoices.settlement_kind.unknown";

fn settlement_label(invoice: &Invoice, page: &Page, record: &RecordRef) -> String {
    let (language, texts) = (page.language, page.texts);
    let view = |found: &&SettlementView| found.id.is_some_and(|id| id.0 == record.id);
    let Some(found) = invoice.settlements.iter().find(view) else {
        return texts.tr(GENERIC_SETTLEMENT).to_owned();
    };
    let on = date(Some(found.effective_on), language, texts);
    let other = found
        .legs
        .iter()
        .find(|leg| leg.record.id != invoice.detail.id.0);
    let code = other.and_then(|leg| named_one(&leg.record));
    let parts = [
        Some(texts.tr(kind_word(found.kind)).to_owned()),
        Some(on),
        code,
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(", ")
}

fn named_one(record: &RecordRef) -> Option<String> {
    let name = record.number.as_deref().or(record.code.as_deref());
    name.map(str::to_owned)
}

fn named(records: &[RecordRef]) -> String {
    let names = records
        .iter()
        .filter_map(|record| record.number.as_deref().or(record.code.as_deref()));
    names.collect::<Vec<_>>().join(", ")
}

fn linked(ui: &mut egui::Ui, page: &Page, detail: &InvoiceDetail) {
    for (label, records) in [
        ("invoices.field.credit_notes", &detail.credit_notes[..]),
        ("invoices.field.corrects", detail.corrects.as_slice()),
        ("invoices.field.corrected_by", &detail.corrected_by[..]),
    ] {
        if !records.is_empty() {
            page.field(ui, label, &named(records));
        }
    }
    if let Some(void) = &detail.void {
        let on = date(Some(void.voided_on), page.language, page.texts);
        page.field(ui, "invoices.field.voided_on", &on);
        page.field(ui, "invoices.field.reason", &void.reason);
    }
}

/// A schema-3 record: shown as stored, never offered for a change (FR-50).
fn legacy(ui: &mut egui::Ui, page: &Page, client: &str, invoice: &LegacyInvoiceView) {
    let (language, texts) = (page.language, page.texts);
    status::label(ui, Tone::Neutral, texts.tr("invoices.legacy"));
    // The stored status; a code outside its set is shown as written.
    let stored = invoice.status.code.as_str();
    let status = match stored {
        _ if invoice.status.needs_review => None,
        "draft" => Some(status_word(DocumentStatus::Draft)),
        "issued" => Some(status_word(DocumentStatus::Issued)),
        "paid" => Some("invoices.settlement.settled"),
        "void" => Some(status_word(DocumentStatus::Void)),
        _ => None,
    };
    match status {
        Some(word) => page.field(ui, "invoices.field.status", texts.tr(word)),
        None => {
            let text = texts.tr_args("invoices.status.needs_review", &[("code", stored)]);
            status::label(ui, Tone::Warning, &text);
        }
    }
    page.flags(ui, &invoice.flags);
    page.field(ui, "invoices.field.code", &invoice.code);
    page.field(ui, "invoices.field.client", client);
    let issue_on = date(Some(invoice.issue_on), language, texts);
    page.field(ui, "invoices.field.issue_on", &issue_on);
    page.field(ui, "invoices.field.currency", &invoice.currency);
    let total = available(&invoice.total, language);
    page.field(ui, "invoices.field.total", &total);
    let base = available(&invoice.base_total, language);
    page.field(ui, "invoices.field.base_total", &base);
    let rate = invoice.fx_rate.as_deref().map(|rate| page.number(rate));
    let rate = rate.unwrap_or_else(|| texts.tr("shell.value.unavailable").to_owned());
    page.field(ui, "invoices.field.rate", &rate);
    page.section(ui, "invoices.lines");
    for line in &invoice.lines {
        let name = format!("{}. {}", line.position, line.description);
        let value = format!(
            "{} × {}",
            page.number(&line.quantity),
            available(&line.unit_price, language)
        );
        read_only(ui, &name, &value);
    }
    page.section(ui, "invoices.settlements");
    if invoice.allocations.is_empty() {
        ui.label(texts.tr("invoices.value.none"));
    }
    for allocation in &invoice.allocations {
        let paid = available(&allocation.amount, language);
        page.field(ui, "invoices.field.paid", &paid);
        let base = available(&allocation.base_amount, language);
        page.field(ui, "invoices.field.base_paid", &base);
    }
}
