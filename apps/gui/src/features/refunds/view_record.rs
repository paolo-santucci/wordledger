//! One refund (V141), read-only, and its reversals (on the V111 pattern).
// <!-- CANON GAP: no canon view defines the reversal of a refund (OQ-25); it is
// a review page as V111. V141 asks for a linked grid and totals; CashView sends
// no totals, so each allocation is a block of read-only fields (C29) and records
// are named, not linked. The side-by-side groups from 1280 wide are one column
// here. -->

use eframe::egui;
use wl_backend_api::{
    Availability, BackendError, CashView, FieldId, FinancialPreview, Language, LegRole,
    RateSnapshotView, RateSource, RecordKind, RecordRef, RuleViolation, SettlementPreview,
    SettlementView,
};

use super::model::{Intent, Model};
use super::view::flag_word;
use super::view_form::commit_buttons;
use super::worker::{Original, Record, is_left};
use crate::forms::flow::{entry, failed, shown_date};
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::amount::{amount, available, gain_or_loss};
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::form::{self, read_only};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::scroll;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

/// What every part of a refund is drawn with.
pub(super) struct Page {
    pub language: Language,
    pub texts: &'static Catalog,
}

impl Page {
    pub(super) fn field(&self, ui: &mut egui::Ui, label: &'static str, value: &str) {
        read_only(ui, self.texts.tr(label), value);
    }

    fn word(&self, word: &'static str) -> String {
        self.texts.tr(word).to_owned()
    }

    fn date(&self, on: wl_backend_api::CivilDate) -> String {
        shown_date(on, self.language)
    }

    fn section(&self, ui: &mut egui::Ui, title: &'static str) {
        ui.add_space(SECTION_GAP);
        ui.strong(self.texts.tr(title));
    }

    fn optional(&self, value: Option<&String>) -> String {
        value.map_or_else(|| self.word("refunds.value.none"), Clone::clone)
    }

    /// An amount with the document it was allocated to.
    fn part(&self, record: &RecordRef, figure: &wl_backend_api::Amount) -> String {
        let name = record.number.as_ref().or(record.code.as_ref());
        let name = name.map_or("", String::as_str);
        format!("{name} · {}", amount(figure, self.language))
    }
}

pub fn show(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    if ui.button(texts.tr("refunds.back")).clicked() {
        intents.push(Intent::Back);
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
    let area = egui::ScrollArea::vertical().id_salt("refund-record");
    scroll::show(ui, area, |ui| match model.record.value() {
        None => {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
        Some(record) => details(ui, &page, record, intents),
    });
}

/// The rate with its direction, date and source (C77).
fn rate_text(page: &Page, rate: &RateSnapshotView) -> String {
    let source = page.texts.tr(match rate.source {
        RateSource::Entered => "refunds.rate_source.entered",
        RateSource::Catalogue => "refunds.rate_source.catalogue",
    });
    format!(
        "1 {} = {} {} · {} · {source}",
        rate.currency,
        localized(page.language, &rate.rate),
        rate.base_currency,
        page.date(rate.rate_on),
    )
}

fn details(ui: &mut egui::Ui, page: &Page, record: &Record, intents: &mut Vec<Intent>) {
    let view = &record.view;
    let row = &view.row;
    // The actions the backend reports: a refund not yet reversed.
    if !row.reversed && ui.button(page.texts.tr("refunds.reverse")).clicked() {
        intents.push(Intent::Reverse);
    }
    if !row.reversed
        && is_left(&row.unallocated.amount)
        && ui.button(page.texts.tr("refunds.allocate")).clicked()
    {
        intents.push(Intent::Allocate);
    }
    page.field(ui, "refunds.field.code", &view.code);
    if row.reversed {
        status::label(ui, Tone::Warning, page.texts.tr("refunds.status.reversed"));
    }
    for flag in &row.flags {
        status::label(ui, Tone::Warning, page.texts.tr(flag_word(*flag)));
    }
    page.field(ui, "refunds.field.client", &record.client);
    page.field(ui, "refunds.field.date", &page.date(row.date));
    let method = page.optional(view.method.as_ref());
    page.field(ui, "refunds.field.method", &method);
    let reference = page.optional(view.reference.as_ref());
    page.field(ui, "refunds.field.reference", &reference);
    page.field(ui, "refunds.field.currency", &row.currency);
    let notes = page.optional(view.notes.as_ref());
    page.field(ui, "refunds.field.notes", &notes);

    money(ui, page, view);

    page.section(ui, "refunds.allocations");
    if view.settlements.is_empty() {
        ui.label(page.texts.tr("refunds.allocations.none"));
    }
    for (index, settlement) in view.settlements.iter().enumerate() {
        ui.add_space(SECTION_GAP);
        allocation(ui, page, settlement);
        if !row.reversed
            && let Some(name) = reversible(page, settlement)
        {
            let undo = page.texts.tr("refunds.allocation.reverse");
            if ui.button(format!("{undo} · {name}")).clicked() {
                intents.push(Intent::ReverseAllocation(index));
            }
        }
    }
    prior_fx(ui, page, &record.originals);
    if let Some(reversal) = &view.reversal {
        page.section(ui, "refunds.reversal");
        let on = page.date(reversal.effective_on);
        page.field(ui, "refunds.field.reversed_on", &on);
        page.field(ui, "refunds.field.reason", &reversal.reason);
    }
}

/// Gross, fee, net outflow and the exchange (C84).
fn money(ui: &mut egui::Ui, page: &Page, view: &CashView) {
    let (language, row) = (page.language, &view.row);
    let net_only = matches!(row.gross, Availability::Unavailable(_));
    page.section(ui, "refunds.money");
    page.field(ui, "refunds.field.gross", &available(&row.gross, language));
    let fee = view.fee.as_ref().map(|fee| {
        let base = amount(&fee.base, language);
        let on = page.date(fee.fee_on);
        format!("{} · {base} · {on}", amount(&fee.amount, language))
    });
    let no_fee = if net_only {
        "shell.value.unavailable"
    } else {
        "refunds.value.none"
    };
    let fee = fee.unwrap_or_else(|| page.word(no_fee));
    page.field(ui, "refunds.field.fee", &fee);
    page.field(ui, "refunds.field.net", &available(&row.net, language));
    let unallocated = amount(&row.unallocated, language);
    page.field(ui, "refunds.field.unallocated", &unallocated);

    page.section(ui, "refunds.exchange");
    if let Some(rate) = &view.rate {
        page.field(ui, "refunds.field.rate", &rate_text(page, rate));
    }
    if let Some(rate) = view.fee.as_ref().and_then(|fee| fee.rate.as_ref()) {
        page.field(ui, "refunds.field.fee_rate_used", &rate_text(page, rate));
    }
    let base = available(&view.base_gross, language);
    page.field(ui, "refunds.field.base_gross", &base);
    if net_only {
        let unavailable = page.word("shell.value.unavailable");
        page.field(ui, "refunds.field.realized_fx", &unavailable);
        ui.label(page.texts.tr("refunds.net_only.notice"));
    }
}

/// What the payments of the original invoices realized, apart from the refund
/// difference (V141, FIN-08).
fn prior_fx(ui: &mut egui::Ui, page: &Page, originals: &[Original]) {
    if originals.is_empty() {
        return;
    }
    page.section(ui, "refunds.prior_fx");
    ui.label(page.texts.tr("refunds.prior_fx.note"));
    for original in originals {
        page.field(ui, "refunds.field.credit_note", &original.credit_note);
        page.field(ui, "refunds.field.original_invoice", &original.invoice);
        if original.payments.is_empty() {
            ui.label(page.texts.tr("refunds.prior_fx.none"));
        }
        for payment in &original.payments {
            let difference = gain_or_loss(&payment.effective_difference, page.language);
            let value = format!("{} · {difference}", page.date(payment.effective_on));
            page.field(ui, "refunds.field.payment_fx", &value);
        }
    }
}

/// The credit note a settlement refunds, with its amount.
fn refunded(page: &Page, settlement: &SettlementView) -> String {
    let legs = settlement.legs.iter();
    let target = legs.filter(|leg| leg.role == LegRole::Target);
    let parts: Vec<String> = target
        .map(|leg| page.part(&leg.record, &leg.amount))
        .collect();
    parts.join(", ")
}

/// The name of an allocation that is stored and not yet reversed.
fn reversible(page: &Page, settlement: &SettlementView) -> Option<String> {
    let stored = settlement.id.is_some() && settlement.reversal.is_none();
    let note = settlement
        .legs
        .iter()
        .any(|leg| leg.role == LegRole::Target && leg.record.kind == RecordKind::CreditNote);
    (stored && note).then(|| refunded(page, settlement))
}

/// One refund allocation: both sides, their base values and the difference.
pub(super) fn allocation(ui: &mut egui::Ui, page: &Page, settlement: &SettlementView) {
    let language = page.language;
    page.field(ui, "refunds.field.credit_note", &refunded(page, settlement));
    let on = page.date(settlement.effective_on);
    page.field(ui, "refunds.field.allocated_on", &on);
    for leg in &settlement.legs {
        let label = match leg.role {
            LegRole::Target => "refunds.field.historical_base",
            LegRole::Source => "refunds.field.settlement_base",
        };
        page.field(ui, label, &available(&leg.effective_share, language));
    }
    let leg = |role| settlement.legs.iter().find(|leg| leg.role == role);
    if let (Some(target), Some(source)) = (leg(LegRole::Target), leg(LegRole::Source))
        && target.amount.currency != source.amount.currency
    {
        let paid = amount(&source.amount, language);
        page.field(ui, "refunds.field.cash_part", &paid);
    }
    if let Some(rate) = &settlement.implied_rate {
        // Credit currency units per unit of the refund currency.
        let currency = |role| leg(role).map(|found| found.amount.currency.as_str());
        let mut shown = localized(language, rate);
        if let (Some(document), Some(cash)) = (currency(LegRole::Target), currency(LegRole::Source))
        {
            shown = format!("{shown} {document}/{cash}");
        }
        page.field(ui, "refunds.field.implied_rate", &shown);
    }
    for rate in &settlement.rates {
        page.field(ui, "refunds.field.rate", &rate_text(page, rate));
    }
    let difference = gain_or_loss(&settlement.effective_difference, language);
    if settlement.adjustments.is_empty() {
        page.field(ui, "refunds.field.realized_fx", &difference);
    } else {
        let before = gain_or_loss(&settlement.posted_difference, language);
        page.field(ui, "refunds.field.fx_before", &before);
        page.field(ui, "refunds.field.fx_after", &difference);
    }
    page.field(ui, "refunds.field.policy", &settlement.policy);
    if let Some(reversal) = &settlement.reversal {
        let value = format!("{} · {}", page.date(reversal.effective_on), reversal.reason);
        page.field(ui, "refunds.field.allocation_reversed", &value);
    }
}

/// What the reversal of an allocation changes.
fn reversal_effect(ui: &mut egui::Ui, page: &Page, preview: &SettlementPreview) {
    let row = |ui: &mut egui::Ui, label: &'static str, value: &wl_backend_api::Amount| {
        page.field(ui, label, &amount(value, page.language));
    };
    for change in &preview.balances {
        let (before, after) = (&change.before, &change.after);
        row(
            ui,
            "refunds.field.refundable_before",
            &before.refundable_credit,
        );
        row(
            ui,
            "refunds.field.refundable_after",
            &after.refundable_credit,
        );
    }
    if let Some(before) = &preview.unallocated_before {
        row(ui, "refunds.field.unallocated_before", before);
    }
    if let Some(after) = &preview.unallocated_after {
        row(ui, "refunds.field.unallocated_after", after);
    }
    for adjustment in &preview.adjustments {
        row(ui, "refunds.field.base_adjustment", &adjustment.base_delta);
        let difference = gain_or_loss(&adjustment.difference_delta, page.language);
        page.field(ui, "refunds.field.fx_adjustment", &difference);
    }
}

/// The reversal of one allocation.
pub fn undo(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let page = Page {
        language: model.language(),
        texts,
    };
    let Some(undoing) = &mut model.undoing else {
        return;
    };
    ui.strong(texts.tr("refunds.allocation.reversal.title"));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    let area = egui::ScrollArea::vertical().id_salt("refund-allocation-reversal");
    scroll::show(ui, area, |ui| {
        if let Some(found) = undoing.revision.failure()
            && state::error(ui, found, texts).is_some()
        {
            intents.push(Intent::Retry);
        }
        page.field(ui, "refunds.field.credit_note", &undoing.name);
        let settled = amount(&undoing.amount, page.language);
        page.field(ui, "refunds.field.allocated", &settled);
        ui.label(texts.tr("refunds.allocation.reversal.consequence"));
        let flow = &mut undoing.flow;
        let label = texts.tr("refunds.field.reversed_on");
        let on = entry(flow, FieldId::ReversalEffectiveOn, label, true);
        form::date(ui, on, &mut flow.entries.on, texts);
        let label = texts.tr("refunds.field.reason");
        let reason = entry(flow, FieldId::ReversalReason, label, true);
        form::multiline(ui, reason, &mut flow.entries.reason, texts);
        if let Some(failure) = flow.failure {
            failed(ui, failure, texts);
        }
        if flow.stale {
            match conflict::show(ui, &[], texts) {
                Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
                Some(Resolution::Reload) => intents.push(Intent::Reload),
                _ => {}
            }
        }
        if let Some(plan) = flow.plan()
            && let Some(FinancialPreview::Settlement(preview)) = plan.financial.as_deref()
        {
            reversal_effect(ui, &page, preview);
        }
        commit_buttons(
            ui,
            flow,
            "refunds.allocation.reversal.review",
            "refunds.allocation.reversal.confirm",
            texts,
            intents,
        );
    });
}

/// The reversal of the refund (FR-27).
pub fn reversal(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let page = Page {
        language: model.language(),
        texts,
    };
    let Model {
        reversing: Some(reversing),
        record,
        ..
    } = model
    else {
        return;
    };
    ui.strong(texts.tr("refunds.reversal.title"));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    let area = egui::ScrollArea::vertical().id_salt("refund-reversal");
    scroll::show(ui, area, |ui| {
        if let Some(found) = record.failure()
            && state::error(ui, found, texts).is_some()
        {
            intents.push(Intent::Retry);
        }
        let view = record.value().map(|found| {
            let view = &found.view;
            page.field(ui, "refunds.field.code", &view.code);
            page.field(ui, "refunds.field.client", &found.client);
            let gross = available(&view.row.gross, page.language);
            page.field(ui, "refunds.field.gross", &gross);
            let net = available(&view.row.net, page.language);
            page.field(ui, "refunds.field.net", &net);
            view
        });
        ui.label(texts.tr("refunds.reversal.consequence"));
        let flow = &mut reversing.flow;
        let label = texts.tr("refunds.field.reversed_on");
        let on = entry(flow, FieldId::ReversalEffectiveOn, label, true);
        form::date(ui, on, &mut flow.entries.on, texts);
        let label = texts.tr("refunds.field.reason");
        let reason = entry(flow, FieldId::ReversalReason, label, true);
        form::multiline(ui, reason, &mut flow.entries.reason, texts);
        if let Some(failure) = flow.failure {
            failed(ui, failure, texts);
            if let Some(view) = view {
                blocking(ui, &page, view, failure);
            }
        }
        if flow.stale {
            match conflict::show(ui, &[], texts) {
                Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
                Some(Resolution::Reload) => intents.push(Intent::Reload),
                _ => {}
            }
        }
        if let Some(plan) = flow.plan()
            && let Some(FinancialPreview::CashReversal(preview)) = plan.financial.as_deref()
        {
            let from = page.date(preview.excluded_from);
            page.field(ui, "refunds.field.excluded_from", &from);
        }
        commit_buttons(
            ui,
            flow,
            "refunds.reversal.review",
            "refunds.reversal.confirm",
            texts,
            intents,
        );
    });
}

/// The allocations that stand in the way of a reversal (FR-27).
fn blocking(ui: &mut egui::Ui, page: &Page, view: &CashView, failure: Failure) {
    if failure != Failure::Backend(BackendError::Rule(RuleViolation::ActiveAllocations)) {
        return;
    }
    let active = view.settlements.iter().filter(|s| s.reversal.is_none());
    for settlement in active {
        page.field(ui, "refunds.field.credit_note", &refunded(page, settlement));
    }
}
