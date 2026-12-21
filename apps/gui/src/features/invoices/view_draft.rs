//! The draft editor (V19): client and currency, the jobs it bills, the ordered
//! components, note and due date. Totals are those of the draft as saved.
// <!-- CANON GAP: V19 names a payment method, a reference and an issue date;
// the draft contract has none (the issue date is entered at review). Lines are
// a checkbox list (C33 asks for a grid with a child editor), dates are typed
// text, and the currency is typed, not chosen from a list (C18). -->

use eframe::egui;
use wl_backend_api::{ComponentKind, ExclusionReason, FieldId, FieldReason};

use super::Model;
use super::editor::Editor;
use super::form::ComponentEntry;
use super::model::Intent;
use super::view::money;
use super::view_record::failed;
use crate::features::catalog::editing;
use crate::i18n::Catalog;
use crate::widgets::conflict::{self, Resolution};
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::picker::Picker;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::{self, Tone};

pub fn exclusion_word(reason: ExclusionReason) -> &'static str {
    match reason {
        ExclusionReason::NotCompleted => "invoices.exclusion.job_not_completed",
        ExclusionReason::Cancelled => "invoices.exclusion.record_cancelled",
        ExclusionReason::AlreadyBilled => "invoices.exclusion.job_already_billed",
        ExclusionReason::LegacyBilled => "invoices.exclusion.job_legacy_billed",
        ExclusionReason::UnknownCurrency => "invoices.exclusion.unknown_currency",
        ExclusionReason::NoAmount => "invoices.exclusion.job_has_no_amount",
        ExclusionReason::ClientMismatch => "invoices.exclusion.client_mismatch",
        ExclusionReason::CurrencyMismatch => "invoices.exclusion.currency_mismatch",
        ExclusionReason::AmountRequired => "invoices.exclusion.amount_required",
    }
}

/// The message naming the components that lower the net amount, by position
/// and label: the backend does not say which one went too far.
pub fn negative_net(
    ui: &mut egui::Ui,
    names: impl Iterator<Item = (usize, String)>,
    texts: &'static Catalog,
) {
    let names: Vec<_> = names
        .map(|(position, label)| format!("{position}. {label}"))
        .collect();
    if names.is_empty() {
        return;
    }
    let text = texts.tr_args(
        "invoices.error.negative_net_components",
        &[("names", &names.join(", "))],
    );
    let color = ui.visuals().error_fg_color;
    ui.colored_label(color, format!("⚠ {text}"));
}

fn field<'a>(label: &'a str, required: bool, error: Option<FieldReason>) -> Field<'a> {
    Field {
        label,
        required,
        error,
        focus: false,
    }
}

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let Some(editor) = &mut model.editor else {
        return;
    };
    let title = match editor.saved {
        Some(_) => "invoices.edit",
        None => "invoices.new",
    };
    ui.strong(texts.tr(title));
    // The bar reads these; the body owns the editor while it is drawn.
    let (dirty, saving) = (editor.draft.is_dirty(), editor.pending.is_some());
    let mut commit = None;
    let body = |ui: &mut egui::Ui| {
        // The record read again after a conflict.
        if let Some(found) = model.record.failure()
            && state::error(ui, found, texts).is_some()
        {
            intents.push(Intent::Retry);
        }
        party(ui, editor, texts, intents);
        jobs(ui, editor, language, texts, intents);
        components(ui, editor, texts, intents);
        let (notes, due_on) = (
            texts.tr("invoices.field.notes"),
            texts.tr("invoices.field.due_on"),
        );
        let errors = (
            editor.draft.error(FieldId::InvoiceNotes),
            editor.draft.error(FieldId::InvoiceDueOn),
        );
        let saved = editor.saved.is_some();
        let value = editor.draft.value_mut();
        form::multiline(ui, field(notes, false, errors.0), &mut value.notes, texts);
        if saved {
            ui.weak(texts.tr("invoices.notes.keep"));
        }
        form::date(ui, field(due_on, false, errors.1), &mut value.due_on, texts);
        messages(ui, editor, texts, intents);
    };
    let bar = |ui: &mut egui::Ui| commit = form::commit_bar(ui, dirty, saving, texts);
    form::editor(ui, egui::Id::new("invoice-draft"), body, bar);
    match commit {
        Some(Commit::Save) => intents.push(Intent::Save),
        Some(Commit::Cancel) => intents.push(Intent::Close),
        None => {}
    }
    picker(ui.ctx(), &mut editor.picker, texts, intents);
}

/// A saved draft keeps its client and currency.
fn party(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let client = texts.tr("invoices.field.client");
    let currency = texts.tr("invoices.field.currency");
    if editor.saved.is_some() {
        form::read_only(ui, client, &editor.client_name);
        form::read_only(ui, currency, &editor.draft.value().currency);
        return;
    }
    if editor.draft.value().client.is_some() {
        form::read_only(ui, client, &editor.client_name);
    }
    if ui.button(texts.tr("invoices.client.choose")).clicked() {
        intents.push(Intent::ChooseClient);
    }
    if let Some(reason) = editor.draft.error(FieldId::InvoiceClient) {
        form::validation(ui, reason, texts);
    }
    let error = editor.draft.error(FieldId::InvoiceCurrency);
    let value = &mut editor.draft.value_mut().currency;
    form::text(ui, field(currency, true, error), value, texts);
}

/// The lines of the saved draft, then the other jobs of the client; an
/// excluded one is listed with its reason (FR-01).
fn jobs(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    language: wl_backend_api::Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("invoices.jobs"));
    let chosen = &editor.draft.value().jobs;
    let choice = |ui: &mut egui::Ui, job, name: &str, intents: &mut Vec<Intent>| {
        let mut on = chosen.contains(&job);
        if ui.checkbox(&mut on, name).changed() {
            intents.push(Intent::ToggleJob(job));
        }
    };
    for line in &editor.lines {
        choice(ui, line.job, &line.name, intents);
    }
    if editor.draft.value().client.is_none() {
        ui.label(texts.tr("invoices.jobs.choose_client"));
    } else if let Some(panel) = editor.jobs.panel() {
        // A saved draft already lists its lines.
        if !(panel == Panel::NoMatches && !editor.lines.is_empty())
            && state::show(ui, panel, None, texts) == Some(PanelAction::Retry)
        {
            intents.push(Intent::RetryJobs);
        }
    }
    for found in editor.jobs.rows() {
        if editor.lines.iter().any(|line| line.job == found.job) {
            continue;
        }
        let figure = money(found.amount.as_ref(), language, texts);
        let name = format!("{} · {figure}", found.code);
        match found.reason {
            None if found.eligible => choice(ui, found.job, &name, intents),
            reason => {
                let reason = reason.map_or("", |reason| texts.tr(exclusion_word(reason)));
                ui.weak(format!("{name} · {reason}"));
            }
        }
    }
    if let Some(failure) = editor.jobs.failure()
        && !editor.jobs.rows().is_empty()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::MoreJobs);
    }
    if editor.jobs.has_more() && ui.button(texts.tr("shell.grid.more")).clicked() {
        intents.push(Intent::MoreJobs);
    }
    if let Some(reason) = editor.draft.error(FieldId::InvoiceJobs) {
        form::validation(ui, reason, texts);
    }
}

fn kind_word(kind: ComponentKind) -> &'static str {
    match kind {
        ComponentKind::Discount => "invoices.component.discount",
        ComponentKind::Markup => "invoices.component.markup",
        ComponentKind::Adjustment => "invoices.component.adjustment",
        ComponentKind::Expense => "invoices.component.expense",
        ComponentKind::Tax => "invoices.component.tax",
    }
}

fn components(
    ui: &mut egui::Ui,
    editor: &mut Editor,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.add_space(SECTION_GAP);
    ui.strong(texts.tr("invoices.components"));
    let entries = &mut editor.draft.value_mut().components;
    for (index, entry) in entries.iter_mut().enumerate() {
        ui.push_id(index, |ui| component(ui, index, entry, texts, intents));
    }
    if ui.button(texts.tr("invoices.component.add")).clicked() {
        intents.push(Intent::AddComponent);
    }
    if let Some(reason) = editor.draft.error(FieldId::InvoiceComponents) {
        form::validation(ui, reason, texts);
    }
}

fn component(
    ui: &mut egui::Ui,
    index: usize,
    entry: &mut ComponentEntry,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    use ComponentKind as K;
    let kinds = [K::Discount, K::Markup, K::Adjustment, K::Expense, K::Tax];
    let kinds = kinds.map(|kind| (kind, texts.tr(kind_word(kind))));
    let mut chosen = Some(entry.kind);
    let kind = texts.tr("invoices.component.kind");
    editing::choice(ui, field(kind, true, None), &mut chosen, &kinds, texts);
    entry.kind = chosen.unwrap_or(entry.kind);
    let label = texts.tr("invoices.component.label");
    form::text(ui, field(label, true, None), &mut entry.label, texts);
    if matches!(entry.kind, K::Discount | K::Markup) {
        ui.checkbox(&mut entry.percent, texts.tr("invoices.component.percent"));
    }
    let suffix = if entry.is_percent() { "%" } else { "" };
    let value = texts.tr("invoices.component.value");
    form::number(
        ui,
        field(value, true, None),
        &mut entry.value,
        suffix,
        texts,
    );
    if matches!(entry.kind, K::Adjustment | K::Expense) {
        ui.checkbox(&mut entry.taxable, texts.tr("invoices.component.taxable"));
    }
    let args = [("position", &*(index + 1).to_string())];
    let remove = texts.tr_args("invoices.component.remove", &args);
    if ui.button(remove).clicked() {
        intents.push(Intent::RemoveComponent(index));
    }
}

/// The failure, the conflict and the saved mark: they scroll with the fields,
/// above the fixed commit bar.
fn messages(
    ui: &mut egui::Ui,
    editor: &Editor,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if let Some(failure) = editor.failure {
        failed(ui, failure, texts);
        if Model::net_refused(Some(failure)) {
            let entries = editor.draft.value().components.iter().zip(1..);
            let lowering = entries.filter(|(entry, _)| entry.lowers_net());
            negative_net(ui, lowering.map(|(e, at)| (at, e.label.clone())), texts);
        }
    }
    if editor.stale {
        match conflict::show(ui, &[], texts) {
            Some(Resolution::KeepDraft) => intents.push(Intent::Keep),
            Some(Resolution::Reload) => intents.push(Intent::Reload),
            _ => {}
        }
    } else if editor.saved.is_some() && !editor.draft.is_dirty() {
        status::label(ui, Tone::Neutral, texts.tr("invoices.draft.saved"));
    }
}

fn picker(
    ctx: &egui::Context,
    picker: &mut Picker<wl_backend_api::ClientId>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let title = texts.tr("invoices.client.choose");
    if let Some(event) = picker.show(ctx, title, None, texts) {
        intents.push(Intent::Picker(event));
    }
}
