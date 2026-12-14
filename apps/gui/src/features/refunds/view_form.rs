//! The record form (V26), the allocation of a refund's credit (V112) and their
//! reviews (V66). The commit is off until the plan of the entries is shown.
// <!-- CANON GAP: V26 asks for a finite choice of currency; the contract takes
// free text, as for the method. V61 asks for three amount totals; the UI adds no
// amounts, so only the backend's figures are shown. V66 reads the reference, the
// method and the rate from the entries the token was made for, because
// CashPreview returns none of them. V110 asks for one confirmation; the plan is
// asked first. A refused amount names no row, so its message is shown beside
// every allocation it can apply to. -->

use eframe::egui;
use wl_backend_api::{
    Amount, CashPreview, CreditNoteId, CreditNoteRow, DocumentTarget, FieldId, FinancialPreview,
    SettlementPreview,
};

use super::model::{Allocating, Intent, Model, Recording, refused_amount};
use super::view_record::{Page, allocation};
use crate::forms::cash::{AllocationRow, Entries};
use crate::forms::flow::{self, Flow, Refused, Step, Typed, entry, failed, figure, shown_date};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::amount::{amount, available};
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::picker::Picker;
use crate::widgets::scroll;

/// The shared commit buttons, as the intents of this module.
pub(super) fn commit_buttons<E: Typed>(
    ui: &mut egui::Ui,
    flow: &Flow<E>,
    plan: &'static str,
    accept: &'static str,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let step = flow::commit_buttons(ui, flow, plan, accept, texts);
    intents.extend(step.map(|step| match step {
        Step::Plan => Intent::Plan,
        Step::Commit => Intent::Commit,
    }));
}

/// The failure at the commit bar; a refused amount is already beside its
/// allocation.
fn outcome<E: Typed>(
    ui: &mut egui::Ui,
    flow: &Flow<E>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if let Some(failure) = flow.failure.filter(|found| !refused_amount(*found)) {
        failed(ui, failure, texts);
    }
    if flow.stale {
        match conflict::show(ui, &[], texts) {
            Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
            Some(Resolution::Reload) => intents.push(Intent::Reload),
            _ => {}
        }
    }
}

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let Some(recording) = &mut model.recording else {
        return;
    };
    let reviewing = recording.flow.plan().is_some();
    ui.strong(texts.tr(if reviewing {
        "refunds.review.title"
    } else {
        "refunds.record.title"
    }));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    if reviewing && ui.button(texts.tr("refunds.review.edit")).clicked() {
        intents.push(Intent::Amend);
    }
    let area = egui::ScrollArea::vertical().id_salt("refund-form");
    scroll::show(ui, area, |ui| {
        if reviewing {
            review(ui, recording, &Page { language, texts });
        } else {
            entries(ui, recording, &Page { language, texts }, intents);
        }
        outcome(ui, &recording.flow, texts, intents);
        commit_buttons(
            ui,
            &recording.flow,
            "refunds.review",
            "refunds.record.confirm",
            texts,
            intents,
        );
    });
    let title = texts.tr("refunds.client.choose");
    if let Some(event) = recording.picker.show(ui.ctx(), title, None, texts) {
        intents.push(Intent::Picker(event));
    }
    choose_credit(ui, &mut recording.credits.picker, texts, intents);
}

fn choose_credit(
    ui: &mut egui::Ui,
    picker: &mut Picker<CreditNoteId>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let title = texts.tr("refunds.allocation.choose");
    if let Some(event) = picker.show(ui.ctx(), title, None, texts) {
        intents.push(Intent::CreditPicker(event));
    }
}

/// The allocation of a recorded refund (V112) and its review.
pub fn allocate(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let page = Page {
        language: model.language(),
        texts,
    };
    let Some(allocating) = &mut model.allocating else {
        return;
    };
    let reviewing = allocating.flow.plan().is_some();
    ui.strong(texts.tr("refunds.allocate.title"));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    if reviewing && ui.button(texts.tr("refunds.review.edit")).clicked() {
        intents.push(Intent::Amend);
    }
    let area = egui::ScrollArea::vertical().id_salt("refund-allocation");
    scroll::show(ui, area, |ui| {
        page.field(ui, "refunds.field.code", &allocating.code);
        figure(
            ui,
            texts.tr("refunds.field.unallocated"),
            &amount(&allocating.unallocated, page.language),
        );
        if reviewing {
            allocation_review(ui, allocating, &page);
        } else {
            let Allocating {
                flow,
                currency,
                credits,
                ..
            } = allocating;
            form::error_summary(ui, &flow.errors, texts);
            let net_only = flow.entries.net_only;
            let mut refused = Refused {
                errors: &flow.errors,
                focus: &mut flow.focus,
            };
            let blocks = Blocks {
                cash_currency: currency,
                net_only,
                offered: &credits.offered,
                failure: flow.failure,
                choosable: true,
            };
            editor(
                ui,
                &mut flow.entries.rows,
                blocks,
                &mut refused,
                &page,
                intents,
            );
        }
        let flow = &allocating.flow;
        outcome(ui, flow, texts, intents);
        commit_buttons(
            ui,
            flow,
            "refunds.allocate.review",
            "refunds.allocate.confirm",
            texts,
            intents,
        );
    });
    choose_credit(ui, &mut allocating.credits.picker, texts, intents);
}

fn allocation_review(ui: &mut egui::Ui, allocating: &Allocating, page: &Page) {
    let plan = allocating.flow.plan();
    let Some(FinancialPreview::Settlement(preview)) =
        plan.and_then(|plan| plan.financial.as_deref())
    else {
        return;
    };
    for settlement in &preview.settlements {
        ui.add_space(SECTION_GAP);
        allocation(ui, page, settlement);
    }
    splits(
        ui,
        page,
        &allocating.flow.entries.rows,
        &allocating.credits.offered,
    );
    balances(ui, page, preview);
}

/// The note of an allocation row, when it was offered.
fn note_of<'a>(row: &AllocationRow, offered: &'a [CreditNoteRow]) -> Option<&'a CreditNoteRow> {
    let DocumentTarget::CreditNote(id) = row.document else {
        return None;
    };
    offered.iter().find(|note| note.id.id == id.0)
}

/// FR-53: what the credit note took off the invoice and what it may give back.
fn split(ui: &mut egui::Ui, page: &Page, note: &CreditNoteRow) {
    let invoice = note.invoice.number.as_ref().or(note.invoice.code.as_ref());
    page.field(
        ui,
        "refunds.field.original_invoice",
        invoice.map_or("", String::as_str),
    );
    let shown = |found: Option<&Amount>| {
        found.map_or_else(
            || page.texts.tr("shell.value.unavailable").to_owned(),
            |found| amount(found, page.language),
        )
    };
    for (label, value) in [
        ("refunds.field.reduction", &note.reduction),
        ("refunds.field.refundable", &note.refundable),
        ("refunds.field.unrefunded", &note.unrefunded),
    ] {
        figure(ui, page.texts.tr(label), &shown(value.as_ref()));
    }
}

fn splits(ui: &mut egui::Ui, page: &Page, rows: &[AllocationRow], offered: &[CreditNoteRow]) {
    for row in rows {
        if let Some(note) = note_of(row, offered) {
            ui.add_space(SECTION_GAP);
            ui.strong(&row.name);
            split(ui, page, note);
        }
    }
}

/// What the allocation blocks are drawn from.
struct Blocks<'a> {
    cash_currency: &'a str,
    net_only: bool,
    offered: &'a [CreditNoteRow],
    failure: Option<Failure>,
    choosable: bool,
}

/// One block per credit note, with its split, and the button that adds another.
fn editor(
    ui: &mut egui::Ui,
    rows: &mut [AllocationRow],
    blocks: Blocks,
    refused: &mut Refused,
    page: &Page,
    intents: &mut Vec<Intent>,
) {
    let texts = page.texts;
    let cash_currency = blocks.cash_currency.trim().to_uppercase();
    let over = blocks.failure.filter(|found| refused_amount(*found));
    for (index, row) in rows.iter_mut().enumerate() {
        ui.strong(format!("{} · {}", row.name, row.currency));
        if let Some(note) = note_of(row, blocks.offered) {
            split(ui, page, note);
        }
        let both = row.confirms_cash(&cash_currency, blocks.net_only);
        let label = texts.tr("refunds.field.allocation_amount");
        let id = FieldId::AllocationDocumentAmount;
        let mut field = refused.field(id, label, true, &row.document_amount);
        let wrong = over.filter(|_| !row.document_amount.trim().is_empty());
        if wrong.is_some() && *refused.focus == Some(id) {
            *refused.focus = None;
            field.focus = true;
        }
        form::number(ui, field, &mut row.document_amount, &row.currency, texts);
        // C30, beside the allocation.
        if let Some(failure) = wrong {
            let color = ui.visuals().error_fg_color;
            let rule = failure.detail(texts).unwrap_or(failure.message(texts));
            ui.colored_label(color, format!("⚠ {rule}"));
        }
        if both {
            let label = texts.tr("refunds.field.allocation_cash");
            let id = FieldId::AllocationCashAmount;
            let field = refused.field(id, label, true, &row.cash_amount);
            form::number(ui, field, &mut row.cash_amount, &cash_currency, texts);
        }
        let label = texts.tr("refunds.field.allocation_on");
        let id = FieldId::AllocationEffectiveOn;
        let field = refused.field(id, label, false, &row.effective_on);
        form::date(ui, field, &mut row.effective_on, texts);
        let remove = texts.tr("refunds.allocation.remove");
        if ui.button(format!("{remove} · {}", row.name)).clicked() {
            intents.push(Intent::RemoveAllocation(index));
        }
        ui.add_space(FIELD_GAP);
    }
    let add = egui::Button::new(texts.tr("refunds.allocation.add"));
    if ui.add_enabled(blocks.choosable, add).clicked() {
        intents.push(Intent::AddCredit);
    }
    ui.add_space(FIELD_GAP);
}

/// A field that is optional and never refused on its own.
fn optional(label: &str) -> Field<'_> {
    Field {
        label,
        required: false,
        error: None,
        focus: false,
    }
}

type Pick = fn(&mut Entries) -> &mut String;

fn entries(ui: &mut egui::Ui, recording: &mut Recording, page: &Page, intents: &mut Vec<Intent>) {
    let texts = page.texts;
    let Recording {
        flow,
        client_name,
        credits,
        ..
    } = recording;
    form::error_summary(ui, &flow.errors, texts);
    if flow.entries.client.is_some() {
        form::read_only(ui, texts.tr("refunds.field.client"), client_name);
    }
    let choose = ui.button(texts.tr("refunds.client.choose"));
    if choose.clicked() {
        intents.push(Intent::ChooseClient);
    }
    if flow.focus == Some(FieldId::CashClient) {
        flow.focus = None;
        choose.request_focus();
    }
    if let Some(reason) = flow.error(FieldId::CashClient) {
        form::validation(ui, reason, texts);
    }
    let label = texts.tr("refunds.field.date");
    let on = entry(flow, FieldId::CashDate, label, true);
    form::date(ui, on, &mut flow.entries.on, texts);
    let label = texts.tr("refunds.field.currency");
    let currency = entry(flow, FieldId::CashCurrency, label, true);
    form::text(ui, currency, &mut flow.entries.currency, texts);
    ui.horizontal_wrapped(|ui| {
        for (net_only, name) in [
            (false, "refunds.amounts.gross"),
            (true, "refunds.amounts.net_only"),
        ] {
            let chosen = flow.entries.net_only == net_only;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                flow.entries.net_only = net_only;
            }
        }
    });
    if flow.entries.net_only {
        ui.weak(texts.tr("refunds.net_only.notice"));
    }
    let label = texts.tr("refunds.field.amount");
    let paid = entry(flow, FieldId::CashAmounts, label, true);
    form::number(ui, paid, &mut flow.entries.amount, "", texts);
    let label = texts.tr("refunds.field.rate");
    let rate = entry(flow, FieldId::CashRate, label, false);
    form::number(ui, rate, &mut flow.entries.rate, "", texts);
    ui.weak(texts.tr("refunds.rate.hint"));
    let rate_on = optional(texts.tr("refunds.field.rate_on"));
    form::date(ui, rate_on, &mut flow.entries.rate_on, texts);
    let texts_of: [(FieldId, &str, Pick); 2] = [
        (FieldId::CashMethod, "refunds.field.method", |e| {
            &mut e.method
        }),
        (FieldId::CashReference, "refunds.field.reference", |e| {
            &mut e.reference
        }),
    ];
    for (id, label, pick) in texts_of {
        let field = entry(flow, id, texts.tr(label), false);
        form::text(ui, field, pick(&mut flow.entries), texts);
    }
    let label = texts.tr("refunds.field.notes");
    let notes = entry(flow, FieldId::CashNotes, label, false);
    form::multiline(ui, notes, &mut flow.entries.notes, texts);
    if !flow.entries.net_only {
        fee(ui, flow, texts);
    }
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("refunds.allocations"));
    let failure = flow.failure;
    let Entries {
        client,
        currency,
        net_only,
        allocations,
        ..
    } = &mut flow.entries;
    let blocks = Blocks {
        cash_currency: currency,
        net_only: *net_only,
        offered: &credits.offered,
        failure,
        choosable: client.is_some(),
    };
    let mut refused = Refused {
        errors: &flow.errors,
        focus: &mut flow.focus,
    };
    editor(ui, allocations, blocks, &mut refused, page, intents);
}

/// The bank fee, apart from the amount paid out (FR-28). One refusal covers its
/// five inputs, so it is shown beside the amount.
fn fee(ui: &mut egui::Ui, flow: &mut Flow<Entries>, texts: &'static Catalog) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("refunds.field.fee"));
    let label = texts.tr("refunds.field.fee_amount");
    let amount = entry(flow, FieldId::CashFee, label, false);
    form::number(ui, amount, &mut flow.entries.fee_amount, "", texts);
    ui.weak(texts.tr("refunds.fee.hint"));
    let currency = optional(texts.tr("refunds.field.fee_currency"));
    form::text(ui, currency, &mut flow.entries.fee_currency, texts);
    let on = optional(texts.tr("refunds.field.fee_on"));
    form::date(ui, on, &mut flow.entries.fee_on, texts);
    let rate = optional(texts.tr("refunds.field.fee_rate"));
    form::number(ui, rate, &mut flow.entries.fee_rate, "", texts);
    let rate_on = optional(texts.tr("refunds.field.fee_rate_on"));
    form::date(ui, rate_on, &mut flow.entries.fee_rate_on, texts);
}

/// The refundable credit of each invoice and the refund still free, before and
/// after, as the plan sends them.
fn balances(ui: &mut egui::Ui, page: &Page, preview: &SettlementPreview) {
    let row = |ui: &mut egui::Ui, label: &'static str, value: &Amount| {
        figure(ui, page.texts.tr(label), &amount(value, page.language));
    };
    for change in &preview.balances {
        ui.add_space(SECTION_GAP);
        let name = change.record.number.as_ref();
        let name = name.or(change.record.code.as_ref());
        ui.strong(name.map_or("", String::as_str));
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
}

/// Exactly what the confirmation is bound to.
fn review(ui: &mut egui::Ui, recording: &Recording, page: &Page) {
    let Some(plan) = recording.flow.plan() else {
        return;
    };
    let Some(FinancialPreview::Cash(preview)) = plan.financial.as_deref() else {
        return;
    };
    let preview: &CashPreview = preview;
    let (movement, texts, language) = (&preview.movement, page.texts, page.language);
    let entries = &recording.flow.entries;
    ui.add_space(SECTION_GAP);
    page.field(ui, "refunds.field.client", &recording.client_name);
    page.field(
        ui,
        "refunds.field.date",
        &shown_date(movement.date, language),
    );
    let row = |ui: &mut egui::Ui, label: &'static str, value: &str| {
        figure(ui, texts.tr(label), value);
    };
    let gross = available(&movement.gross, language);
    row(ui, "refunds.field.gross", &gross);
    let fee = preview
        .fee
        .as_ref()
        .map(|fee| amount(&fee.amount, language));
    let no_fee = if entries.net_only {
        "shell.value.unavailable"
    } else {
        "refunds.value.none"
    };
    row(
        ui,
        "refunds.field.fee",
        &fee.unwrap_or_else(|| texts.tr(no_fee).to_owned()),
    );
    row(ui, "refunds.field.net", &available(&movement.net, language));
    let unallocated = amount(&movement.unallocated, language);
    row(ui, "refunds.field.unallocated", &unallocated);
    let base = available(&preview.base_gross, language);
    row(ui, "refunds.field.base_gross", &base);
    for settlement in &preview.settlements.settlements {
        ui.add_space(SECTION_GAP);
        allocation(ui, page, settlement);
    }
    splits(ui, page, &entries.allocations, &recording.credits.offered);
    balances(ui, page, &preview.settlements);
    for (label, typed) in [
        ("refunds.field.rate", &entries.rate),
        ("refunds.field.method", &entries.method),
        ("refunds.field.reference", &entries.reference),
    ] {
        if !typed.trim().is_empty() {
            page.field(ui, label, typed.trim());
        }
    }
    if entries.net_only {
        ui.label(texts.tr("refunds.net_only.notice"));
    }
    ui.label(texts.tr("refunds.review.immutable"));
}
