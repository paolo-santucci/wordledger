//! The record form (V24) and its review (V64). The commit is off until the
//! plan of the entries is shown.
// <!-- CANON GAP: V24 asks for a finite choice of payment method; the contract
// takes free text. V64 reads the reference, the method and the rate from the
// entries the token was made for, because CashPreview returns none of them. -->

use eframe::egui;
use wl_backend_api::{CashPreview, FieldId, FinancialPreview, InvoiceId};

use super::form::{Entries, Flow, Typed, shown_date};
use super::model::{Allocating, Intent, Model, Recording};
use super::view_allocation::{Refused, editor, figure};
use super::view_record::{Page, allocation, balances};
use crate::forms::flow::{self, Step};
pub(super) use crate::forms::flow::{entry, failed};
use crate::i18n::Catalog;
use crate::widgets::amount::{amount, available};
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::SECTION_GAP;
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
        "payments.review.title"
    } else {
        "payments.record.title"
    }));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    if reviewing && ui.button(texts.tr("payments.review.edit")).clicked() {
        intents.push(Intent::Amend);
    }
    let area = egui::ScrollArea::vertical().id_salt("payment-form");
    scroll::show(ui, area, |ui| {
        if reviewing {
            review(ui, recording, language, texts);
        } else {
            entries(ui, recording, texts, intents);
        }
        if let Some(failure) = recording.flow.failure {
            failed(ui, failure, texts);
        }
        if recording.flow.stale {
            match conflict::show(ui, &[], texts) {
                Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
                Some(Resolution::Reload) => intents.push(Intent::Reload),
                _ => {}
            }
        }
        commit_buttons(
            ui,
            &recording.flow,
            "payments.review",
            "payments.record.confirm",
            texts,
            intents,
        );
    });
    let title = texts.tr("payments.client.choose");
    if let Some(event) = recording.picker.show(ui.ctx(), title, None, texts) {
        intents.push(Intent::Picker(event));
    }
    choose_invoice(ui, &mut recording.invoices.picker, texts, intents);
}

fn choose_invoice(
    ui: &mut egui::Ui,
    picker: &mut Picker<InvoiceId>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let title = texts.tr("payments.allocation.choose");
    if let Some(event) = picker.show(ui.ctx(), title, None, texts) {
        intents.push(Intent::InvoicePicker(event));
    }
}

/// The allocation of a recorded payment (V26, V110) and its review.
pub fn allocate(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let Some(allocating) = &mut model.allocating else {
        return;
    };
    let reviewing = allocating.flow.plan().is_some();
    ui.strong(texts.tr("payments.allocate.title"));
    if ui.button(texts.tr("shell.commit.cancel")).clicked() {
        intents.push(Intent::Close);
    }
    if reviewing && ui.button(texts.tr("payments.review.edit")).clicked() {
        intents.push(Intent::Amend);
    }
    let area = egui::ScrollArea::vertical().id_salt("payment-allocation");
    scroll::show(ui, area, |ui| {
        let page = Page { language, texts };
        page.field(ui, "payments.field.code", &allocating.code);
        figure(
            ui,
            texts.tr("payments.field.unallocated"),
            &amount(&allocating.unallocated, language),
        );
        if reviewing {
            allocation_review(ui, allocating, &page);
        } else {
            let Allocating { flow, currency, .. } = allocating;
            form::error_summary(ui, &flow.errors, texts);
            let refused = Refused {
                errors: &flow.errors,
                focus: &mut flow.focus,
            };
            editor(
                ui,
                &mut flow.entries.rows,
                currency,
                refused,
                true,
                texts,
                intents,
            );
        }
        let flow = &allocating.flow;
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
        commit_buttons(
            ui,
            flow,
            "payments.allocate.review",
            "payments.allocate.confirm",
            texts,
            intents,
        );
    });
    choose_invoice(ui, &mut allocating.invoices.picker, texts, intents);
}

fn allocation_review(ui: &mut egui::Ui, allocating: &Allocating, page: &Page) {
    let plan = allocating.flow.plan();
    let Some(FinancialPreview::Settlement(preview)) =
        plan.and_then(|plan| plan.financial.as_deref())
    else {
        return;
    };
    for settlement in &preview.settlements {
        allocation(ui, page, settlement);
    }
    balances(ui, page, preview);
}

type Pick = fn(&mut Entries) -> &mut String;

fn entries(
    ui: &mut egui::Ui,
    recording: &mut Recording,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let flow = &mut recording.flow;
    form::error_summary(ui, &flow.errors, texts);
    if flow.entries.client.is_some() {
        form::read_only(
            ui,
            texts.tr("payments.field.client"),
            &recording.client_name,
        );
    }
    let choose = ui.button(texts.tr("payments.client.choose"));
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
    let on = entry(
        flow,
        FieldId::CashDate,
        texts.tr("payments.field.date"),
        true,
    );
    form::date(ui, on, &mut flow.entries.on, texts);
    let label = texts.tr("payments.field.currency");
    let currency = entry(flow, FieldId::CashCurrency, label, true);
    form::text(ui, currency, &mut flow.entries.currency, texts);
    ui.horizontal_wrapped(|ui| {
        for (net_only, name) in [
            (false, "payments.amounts.gross"),
            (true, "payments.amounts.net_only"),
        ] {
            let chosen = flow.entries.net_only == net_only;
            if ui.radio(chosen, texts.tr(name)).clicked() {
                flow.entries.net_only = net_only;
            }
        }
    });
    if flow.entries.net_only {
        ui.weak(texts.tr("payments.net_only.notice"));
    }
    let label = texts.tr("payments.field.amount");
    let figure = entry(flow, FieldId::CashAmounts, label, true);
    form::number(ui, figure, &mut flow.entries.amount, "", texts);
    let label = texts.tr("payments.field.rate");
    let rate = entry(flow, FieldId::CashRate, label, false);
    form::number(ui, rate, &mut flow.entries.rate, "", texts);
    ui.weak(texts.tr("payments.rate.hint"));
    let field = |label| Field {
        label: texts.tr(label),
        required: false,
        error: None,
        focus: false,
    };
    let rate_on = field("payments.field.rate_on");
    form::date(ui, rate_on, &mut flow.entries.rate_on, texts);
    let texts_of: [(FieldId, &str, Pick); 2] = [
        (FieldId::CashMethod, "payments.field.method", |e| {
            &mut e.method
        }),
        (FieldId::CashReference, "payments.field.reference", |e| {
            &mut e.reference
        }),
    ];
    for (id, label, pick) in texts_of {
        let field = entry(flow, id, texts.tr(label), false);
        form::text(ui, field, pick(&mut flow.entries), texts);
    }
    let label = texts.tr("payments.field.notes");
    let notes = entry(flow, FieldId::CashNotes, label, false);
    form::multiline(ui, notes, &mut flow.entries.notes, texts);
    if !flow.entries.net_only {
        fee(ui, flow, texts);
    }
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("payments.allocations"));
    let Entries {
        client,
        currency,
        allocations,
        ..
    } = &mut flow.entries;
    let refused = Refused {
        errors: &flow.errors,
        focus: &mut flow.focus,
    };
    editor(
        ui,
        allocations,
        currency,
        refused,
        client.is_some(),
        texts,
        intents,
    );
}

/// The bank fee, apart from the amount received (FR-28). One refusal covers its
/// five inputs, so it is shown beside the amount.
fn fee(ui: &mut egui::Ui, flow: &mut Flow<Entries>, texts: &'static Catalog) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("payments.field.fee"));
    let label = texts.tr("payments.field.fee_amount");
    let amount = entry(flow, FieldId::CashFee, label, false);
    form::number(ui, amount, &mut flow.entries.fee_amount, "", texts);
    ui.weak(texts.tr("payments.fee.hint"));
    let field = |label| Field {
        label: texts.tr(label),
        required: false,
        error: None,
        focus: false,
    };
    let currency = field("payments.field.fee_currency");
    form::text(ui, currency, &mut flow.entries.fee_currency, texts);
    let on = field("payments.field.fee_on");
    form::date(ui, on, &mut flow.entries.fee_on, texts);
    let rate = field("payments.field.fee_rate");
    form::number(ui, rate, &mut flow.entries.fee_rate, "", texts);
    let rate_on = field("payments.field.fee_rate_on");
    form::date(ui, rate_on, &mut flow.entries.fee_rate_on, texts);
}

/// Exactly what the confirmation is bound to.
fn review(
    ui: &mut egui::Ui,
    recording: &Recording,
    language: wl_backend_api::Language,
    texts: &'static Catalog,
) {
    let Some(plan) = recording.flow.plan() else {
        return;
    };
    let Some(FinancialPreview::Cash(preview)) = plan.financial.as_deref() else {
        return;
    };
    let preview: &CashPreview = preview;
    let movement = &preview.movement;
    let entries = &recording.flow.entries;
    let field = |ui: &mut egui::Ui, label, value: &str| {
        form::read_only(ui, texts.tr(label), value);
    };
    ui.add_space(SECTION_GAP);
    field(ui, "payments.field.client", &recording.client_name);
    field(
        ui,
        "payments.field.date",
        &shown_date(movement.date, language),
    );
    let row = |ui: &mut egui::Ui, label, value: &str| {
        figure(ui, texts.tr(label), value);
    };
    row(
        ui,
        "payments.field.gross",
        &available(&movement.gross, language),
    );
    let fee = preview
        .fee
        .as_ref()
        .map(|fee| amount(&fee.amount, language));
    let no_fee = if entries.net_only {
        "shell.value.unavailable"
    } else {
        "payments.value.none"
    };
    row(
        ui,
        "payments.field.fee",
        &fee.unwrap_or_else(|| texts.tr(no_fee).to_owned()),
    );
    row(
        ui,
        "payments.field.net",
        &available(&movement.net, language),
    );
    let unallocated = amount(&movement.unallocated, language);
    row(ui, "payments.field.unallocated", &unallocated);
    let base = available(&preview.base_gross, language);
    row(ui, "payments.field.base_gross", &base);
    let page = Page { language, texts };
    for settlement in &preview.settlements.settlements {
        ui.add_space(SECTION_GAP);
        allocation(ui, &page, settlement);
    }
    balances(ui, &page, &preview.settlements);
    for (label, typed) in [
        ("payments.field.rate", &entries.rate),
        ("payments.field.method", &entries.method),
        ("payments.field.reference", &entries.reference),
    ] {
        if !typed.trim().is_empty() {
            field(ui, label, typed.trim());
        }
    }
    if entries.net_only {
        ui.label(texts.tr("payments.net_only.notice"));
    }
    ui.label(texts.tr("payments.review.immutable"));
}
