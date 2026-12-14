//! One payment (V140), read-only, and its reversal (on the V111 pattern).
// <!-- CANON GAP: no canon view defines a payment reversal (OQ-25); it is a
// review page as V111, with the date, the reason and the plan. V140 lists the
// allocations in a grid with linked rows and three exchange totals; CashView
// sends no totals, so each allocation is a block of read-only fields (C29) and
// records are named, not linked. It sends no allocation origin or import source.
// The V140 side-by-side groups from 1280 wide are one column here. An
// allocation reversal follows the same pattern from the block of its
// allocation; rates are not told apart as historical or actual. -->

use eframe::egui;
use wl_backend_api::{
    Availability, BackendError, CashView, FieldId, FinancialPreview, LegRole, LegacyPaymentView,
    RateSnapshotView, RateSource, RecordKind, RecordRef, RuleViolation, SettlementPreview,
    SettlementView,
};

use super::form::shown_date;
use super::model::{Intent, Model, Shown};
use super::view::flag_word;
use super::view_allocation::figure;
use super::view_form::{commit_buttons, entry, failed};
use super::worker::Record;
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

/// What every part of the record is drawn with.
pub(super) struct Page {
    pub language: wl_backend_api::Language,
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
        value.map_or_else(|| self.word("payments.value.none"), Clone::clone)
    }

    /// An amount with the document it settles or was paid on.
    fn part(&self, record: &RecordRef, figure: &wl_backend_api::Amount) -> String {
        let name = record.number.as_ref().or(record.code.as_ref());
        let name = name.map_or("", String::as_str);
        format!("{name} · {}", amount(figure, self.language))
    }

    fn flags(&self, ui: &mut egui::Ui, flags: &[wl_backend_api::FinanceFlag]) {
        for flag in flags {
            status::label(ui, Tone::Warning, self.texts.tr(flag_word(*flag)));
        }
    }
}

pub fn show(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    if ui.button(texts.tr("payments.back")).clicked() {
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
    let area = egui::ScrollArea::vertical().id_salt("payment-record");
    scroll::show(ui, area, |ui| match model.record.value() {
        None => {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
        Some(Shown {
            record: Record::Payment(view),
            client,
        }) => {
            // The one action the backend reports: a payment not yet reversed.
            if !view.row.reversed && ui.button(texts.tr("payments.reverse")).clicked() {
                intents.push(Intent::Reverse);
            }
            if !view.row.reversed
                && has_unallocated(view)
                && ui.button(texts.tr("payments.allocate")).clicked()
            {
                intents.push(Intent::Allocate);
            }
            payment(ui, &page, client, view, intents);
        }
        Some(Shown {
            record: Record::Legacy(view),
            client,
        }) => legacy(ui, &page, client, view),
    });
}

/// Whether the text of the unallocated amount is not zero.
fn has_unallocated(view: &CashView) -> bool {
    let digits = view.row.unallocated.amount.bytes();
    digits.into_iter().any(|digit| matches!(digit, b'1'..=b'9'))
}

/// The rate with its direction, date and source (C77).
fn rate_text(page: &Page, rate: &RateSnapshotView) -> String {
    let source = page.texts.tr(match rate.source {
        RateSource::Entered => "payments.rate_source.entered",
        RateSource::Catalogue => "payments.rate_source.catalogue",
    });
    format!(
        "1 {} = {} {} · {} · {source}",
        rate.currency,
        localized(page.language, &rate.rate),
        rate.base_currency,
        page.date(rate.rate_on),
    )
}

fn payment(
    ui: &mut egui::Ui,
    page: &Page,
    client: &str,
    view: &CashView,
    intents: &mut Vec<Intent>,
) {
    let (language, row) = (page.language, &view.row);
    page.field(ui, "payments.field.code", &view.code);
    if row.reversed {
        status::label(ui, Tone::Warning, page.texts.tr("payments.status.reversed"));
    }
    page.flags(ui, &row.flags);
    page.field(ui, "payments.field.client", client);
    page.field(ui, "payments.field.date", &page.date(row.date));
    page.field(
        ui,
        "payments.field.method",
        &page.optional(view.method.as_ref()),
    );
    let reference = page.optional(view.reference.as_ref());
    page.field(ui, "payments.field.reference", &reference);
    page.field(ui, "payments.field.currency", &row.currency);
    page.field(
        ui,
        "payments.field.notes",
        &page.optional(view.notes.as_ref()),
    );

    let net_only = matches!(row.gross, Availability::Unavailable(_));
    page.section(ui, "payments.money");
    page.field(ui, "payments.field.gross", &available(&row.gross, language));
    let fee = view.fee.as_ref().map(|fee| {
        let base = amount(&fee.base, language);
        let on = page.date(fee.fee_on);
        format!("{} · {base} · {on}", amount(&fee.amount, language))
    });
    let no_fee = if net_only {
        "shell.value.unavailable"
    } else {
        "payments.value.none"
    };
    page.field(
        ui,
        "payments.field.fee",
        &fee.unwrap_or_else(|| page.word(no_fee)),
    );
    page.field(ui, "payments.field.net", &available(&row.net, language));
    let unallocated = amount(&row.unallocated, language);
    page.field(ui, "payments.field.unallocated", &unallocated);

    page.section(ui, "payments.exchange");
    if let Some(rate) = &view.rate {
        page.field(ui, "payments.field.rate", &rate_text(page, rate));
    }
    if let Some(rate) = view.fee.as_ref().and_then(|fee| fee.rate.as_ref()) {
        page.field(ui, "payments.field.fee_rate_used", &rate_text(page, rate));
    }
    let base = available(&view.base_gross, language);
    page.field(ui, "payments.field.base_gross", &base);
    if net_only {
        let unavailable = page.word("shell.value.unavailable");
        page.field(ui, "payments.field.realized_fx", &unavailable);
        ui.label(page.texts.tr("payments.net_only.notice"));
    }

    page.section(ui, "payments.allocations");
    if view.settlements.is_empty() {
        ui.label(page.texts.tr("payments.allocations.none"));
    }
    for (index, settlement) in view.settlements.iter().enumerate() {
        allocation(ui, page, settlement);
        if !row.reversed
            && let Some(name) = reversible(settlement)
        {
            let undo = page.texts.tr("payments.allocation.reverse");
            if ui.button(format!("{undo} · {name}")).clicked() {
                intents.push(Intent::ReverseAllocation(index));
            }
            ui.add_space(SECTION_GAP);
        }
    }
    if let Some(reversal) = &view.reversal {
        page.section(ui, "payments.reversal");
        let on = page.date(reversal.effective_on);
        page.field(ui, "payments.field.reversed_on", &on);
        page.field(ui, "payments.field.reason", &reversal.reason);
    }
}

/// The document an allocation settles, with its amount.
fn settled(page: &Page, settlement: &SettlementView) -> String {
    let legs = settlement.legs.iter();
    let target = legs.filter(|leg| leg.role == LegRole::Target);
    let parts: Vec<String> = target
        .map(|leg| page.part(&leg.record, &leg.amount))
        .collect();
    parts.join(", ")
}

/// The invoice of an allocation that is stored and not yet reversed.
fn reversible(settlement: &SettlementView) -> Option<&str> {
    let mut legs = settlement.legs.iter();
    let target =
        legs.find(|leg| leg.role == LegRole::Target && leg.record.kind == RecordKind::Invoice)?;
    let stored = settlement.id.is_some() && settlement.reversal.is_none();
    let name = target
        .record
        .number
        .as_ref()
        .or(target.record.code.as_ref());
    name.filter(|_| stored).map(String::as_str)
}

pub(super) fn allocation(ui: &mut egui::Ui, page: &Page, settlement: &SettlementView) {
    let language = page.language;
    page.field(ui, "payments.field.invoice", &settled(page, settlement));
    let on = page.date(settlement.effective_on);
    page.field(ui, "payments.field.allocated_on", &on);
    for leg in &settlement.legs {
        let label = match leg.role {
            LegRole::Target => "payments.field.historical_base",
            LegRole::Source => "payments.field.settlement_base",
        };
        page.field(ui, label, &available(&leg.effective_share, language));
    }
    let leg = |role| settlement.legs.iter().find(|leg| leg.role == role);
    if let (Some(target), Some(source)) = (leg(LegRole::Target), leg(LegRole::Source))
        && target.amount.currency != source.amount.currency
    {
        let paid = amount(&source.amount, language);
        page.field(ui, "payments.field.cash_part", &paid);
    }
    if let Some(rate) = &settlement.implied_rate {
        // Invoice currency units per unit of the payment currency.
        let currency = |role| leg(role).map(|found| found.amount.currency.as_str());
        let mut shown = localized(language, rate);
        if let (Some(document), Some(cash)) = (currency(LegRole::Target), currency(LegRole::Source))
        {
            shown = format!("{shown} {document}/{cash}");
        }
        page.field(ui, "payments.field.implied_rate", &shown);
    }
    for rate in &settlement.rates {
        page.field(ui, "payments.field.rate", &rate_text(page, rate));
    }
    let difference = gain_or_loss(&settlement.effective_difference, language);
    if settlement.adjustments.is_empty() {
        page.field(ui, "payments.field.realized_fx", &difference);
    } else {
        let before = gain_or_loss(&settlement.posted_difference, language);
        page.field(ui, "payments.field.fx_before", &before);
        page.field(ui, "payments.field.fx_after", &difference);
    }
    page.field(ui, "payments.field.policy", &settlement.policy);
    if let Some(reversal) = &settlement.reversal {
        let value = format!("{} · {}", page.date(reversal.effective_on), reversal.reason);
        page.field(ui, "payments.field.allocation_reversed", &value);
    }
}

/// What a posting or a reversal changes, before and after.
pub(super) fn balances(ui: &mut egui::Ui, page: &Page, preview: &SettlementPreview) {
    let language = page.language;
    let row = |ui: &mut egui::Ui, label: &'static str, value: &wl_backend_api::Amount| {
        figure(ui, page.texts.tr(label), &amount(value, language));
    };
    for change in &preview.balances {
        ui.add_space(SECTION_GAP);
        let name = change
            .record
            .number
            .as_ref()
            .or(change.record.code.as_ref());
        ui.strong(name.map_or("", String::as_str));
        let (before, after) = (&change.before, &change.after);
        row(ui, "payments.field.outstanding_before", &before.outstanding);
        row(ui, "payments.field.outstanding_after", &after.outstanding);
        row(ui, "payments.field.paid_before", &before.paid);
        row(ui, "payments.field.paid_after", &after.paid);
    }
    if let Some(before) = &preview.unallocated_before {
        row(ui, "payments.field.unallocated_before", before);
    }
    if let Some(after) = &preview.unallocated_after {
        row(ui, "payments.field.unallocated_after", after);
    }
    for adjustment in &preview.adjustments {
        row(ui, "payments.field.base_adjustment", &adjustment.base_delta);
        let difference = gain_or_loss(&adjustment.difference_delta, language);
        figure(
            ui,
            page.texts.tr("payments.field.fx_adjustment"),
            &difference,
        );
    }
}

/// The reversal of one allocation (FR-26, on the V111 pattern).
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
    ui.strong(texts.tr("payments.allocation.reversal.title"));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    let area = egui::ScrollArea::vertical().id_salt("allocation-reversal");
    scroll::show(ui, area, |ui| {
        if let Some(found) = undoing.revision.failure()
            && state::error(ui, found, texts).is_some()
        {
            intents.push(Intent::Retry);
        }
        page.field(ui, "payments.field.invoice", &undoing.name);
        let settled = amount(&undoing.amount, page.language);
        page.field(ui, "payments.field.allocated", &settled);
        ui.label(texts.tr("payments.allocation.reversal.consequence"));
        let flow = &mut undoing.flow;
        let label = texts.tr("payments.field.reversed_on");
        let on = entry(flow, FieldId::ReversalEffectiveOn, label, true);
        form::date(ui, on, &mut flow.entries.on, texts);
        let label = texts.tr("payments.field.reason");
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
            balances(ui, &page, preview);
        }
        commit_buttons(
            ui,
            flow,
            "payments.allocation.reversal.review",
            "payments.allocation.reversal.confirm",
            texts,
            intents,
        );
    });
}

fn legacy(ui: &mut egui::Ui, page: &Page, client: &str, view: &LegacyPaymentView) {
    let language = page.language;
    page.field(ui, "payments.field.code", &view.code);
    page.flags(ui, &view.flags);
    page.field(ui, "payments.field.client", client);
    page.field(ui, "payments.field.date", &page.date(view.received_on));
    page.field(ui, "payments.field.currency", &view.currency);
    page.field(
        ui,
        "payments.field.amount",
        &available(&view.amount, language),
    );
    if let Some(fee) = &view.fee {
        page.field(ui, "payments.field.fee", &available(fee, language));
    }
    for found in &view.allocations {
        page.field(
            ui,
            "payments.field.allocated",
            &available(&found.amount, language),
        );
    }
}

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
    ui.strong(texts.tr("payments.reversal.title"));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    let area = egui::ScrollArea::vertical().id_salt("payment-reversal");
    scroll::show(ui, area, |ui| {
        if let Some(found) = record.failure()
            && state::error(ui, found, texts).is_some()
        {
            intents.push(Intent::Retry);
        }
        let view = match record.value() {
            Some(Shown {
                record: Record::Payment(view),
                client,
            }) => {
                page.field(ui, "payments.field.code", &view.code);
                page.field(ui, "payments.field.client", client);
                let gross = available(&view.row.gross, page.language);
                page.field(ui, "payments.field.gross", &gross);
                let net = available(&view.row.net, page.language);
                page.field(ui, "payments.field.net", &net);
                Some(view)
            }
            _ => None,
        };
        ui.label(texts.tr("payments.reversal.consequence"));
        let flow = &mut reversing.flow;
        let label = texts.tr("payments.field.reversed_on");
        let on = entry(flow, FieldId::ReversalEffectiveOn, label, true);
        form::date(ui, on, &mut flow.entries.on, texts);
        let label = texts.tr("payments.field.reason");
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
            page.field(ui, "payments.field.excluded_from", &from);
        }
        commit_buttons(
            ui,
            flow,
            "payments.reversal.review",
            "payments.reversal.confirm",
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
        page.field(ui, "payments.field.invoice", &settled(page, settlement));
    }
}
