//! The read view of a quote with its items and conversion, and the V74 review.
//! Every amount shown is one the backend stored.
// <!-- CANON GAP: V74 draft jobs are the quote items; the backend has no dry run
// of a conversion, so the review shows the stored quote and the workflow mode. -->

use eframe::egui;
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    CivilDate, Coded, ConversionKind, Language, PricingMode, PricingView, QuoteItemView,
    WorkflowMode,
};

use super::Model;
use super::form::needs_review;
use super::model::{Intent, actions, targets};
use super::view::{amount, status_text};
use super::worker::Record;
use crate::forms::pricing_editor::{localized, source_text};
use crate::i18n::Catalog;
use crate::widgets::form::{self, Field};
use crate::widgets::scroll;
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if ui.button(texts.tr("quotes.back")).clicked() {
        intents.push(Intent::Back);
    }
    if let Some(failure) = model.failure
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Retry);
    }
    if let Some(failure) = model.record.failure() {
        if state::error(ui, failure, texts).is_some() {
            intents.push(Intent::Retry);
        }
        return;
    }
    let area = egui::ScrollArea::vertical().id_salt("quote-record");
    scroll::show(ui, area, |ui| {
        if model.record.value().is_none() {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        } else if model.review.is_some() {
            review(ui, model, texts, intents);
        } else {
            record(ui, model, texts, intents);
        }
    });
}

fn record(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog, intents: &mut Vec<Intent>) {
    let Some(record) = model.record.value() else {
        return;
    };
    let acting = model.is_acting();
    ui.horizontal_wrapped(|ui| {
        for (name, intent) in actions(&record.quote) {
            let button = egui::Button::new(texts.tr(name));
            if ui.add_enabled(!acting, button).clicked() {
                intents.push(intent);
            }
        }
    });
    conversion(ui, record, texts, intents);
    details(ui, record, model.language(), texts);
}

/// The converted state (V16): what was created, and no second conversion.
fn conversion(
    ui: &mut egui::Ui,
    record: &Record,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(conversion) = &record.quote.conversion else {
        return;
    };
    status::label(ui, Tone::Neutral, texts.tr("quotes.converted"));
    let target = match conversion.target.value {
        Some(ConversionKind::Project) => texts.tr("quotes.target.project"),
        Some(ConversionKind::Independent) => texts.tr("quotes.target.independent"),
        None => &conversion.target.code,
    };
    form::read_only(ui, texts.tr("field.quote.target"), target);
    if let Some(project) = &record.project {
        form::read_only(ui, texts.tr("field.job.project"), project);
    }
    let jobs = record.jobs.join(", ");
    form::read_only(ui, texts.tr("quotes.converted.jobs"), &jobs);
    if ui.button(texts.tr("quotes.go_to_jobs")).clicked() {
        intents.push(Intent::OpenJobs);
    }
    ui.separator();
}

fn details(ui: &mut egui::Ui, record: &Record, language: Language, texts: &'static Catalog) {
    let quote = &record.quote;
    let (tone, status) = status_text(&quote.status, texts);
    status::label(ui, tone, &status);
    let none = texts.tr("quotes.value.none");
    let format = RegionalFormat::for_language(language);
    let date = |on: Option<CivilDate>| on.map(|on| format_date(format, on));
    let requested_on = date(quote.requested_on);
    let answered_on = date(quote.answered_on);
    for (label, value) in [
        ("quotes.column.code", Some(quote.code.as_str())),
        ("field.quote.title", Some(quote.title.as_str())),
        ("field.quote.client", Some(record.client.as_str())),
        ("field.quote.contact", record.contact.as_deref()),
        ("field.quote.currency", Some(quote.currency.as_str())),
        ("field.quote.requested_on", requested_on.as_deref()),
        ("field.quote.answered_on", answered_on.as_deref()),
        ("field.quote.notes", quote.notes.as_deref()),
        ("quotes.cloned_from", record.cloned_from.as_deref()),
    ] {
        let value = value.filter(|value| !value.is_empty()).unwrap_or(none);
        form::read_only(ui, texts.tr(label), value);
    }
    items(ui, &quote.items, language, texts);
    total(ui, &quote.total.amount, &quote.currency, language, texts);
}

/// The stored items, read-only.
pub fn items(
    ui: &mut egui::Ui,
    items: &[QuoteItemView],
    language: Language,
    texts: &'static Catalog,
) {
    ui.strong(texts.tr("field.quote.items"));
    for item in items {
        let name = format!("{}. {}", item.position, item.name);
        let price = price_text(&item.pricing, language, texts);
        form::read_only(ui, &name, &price);
        if needs_review(&item.pricing) {
            status::label(ui, Tone::Warning, texts.tr("quotes.pricing_needs_review"));
        }
        if let Some(notes) = &item.notes {
            form::read_only(ui, texts.tr("quotes.item.notes"), notes);
        }
    }
}

/// A price snapshot as stored: mode, quantity, rate, source and total.
pub fn price_text(pricing: &PricingView, language: Language, texts: &'static Catalog) -> String {
    let mode = match pricing.mode.value {
        Some(PricingMode::PerUnit) => texts.tr("pricing.mode.per_unit"),
        Some(PricingMode::Flat) => texts.tr("pricing.mode.flat"),
        Some(PricingMode::Free) => texts.tr("pricing.mode.free"),
        None => &pricing.mode.code,
    };
    let mut parts = vec![mode.to_owned()];
    if let Some(unit) = &pricing.unit {
        let quantity = localized(language, &pricing.quantity);
        parts.push(format!("{quantity} {}", unit.name));
    }
    if let Some(rate) = &pricing.rate {
        let rate = amount(rate, &pricing.currency, language, texts);
        parts.push(format!("{} {rate}", texts.tr("pricing.rate")));
    }
    if let Some(source) = pricing.price_source.value {
        parts.push(texts.tr(source_text(source)).to_owned());
    }
    let total = &pricing.total;
    let total = amount(&total.amount, &total.currency, language, texts);
    parts.push(format!("{} {total}", texts.tr("pricing.total")));
    parts.join(" · ")
}

fn total(
    ui: &mut egui::Ui,
    total: &str,
    currency: &str,
    language: Language,
    texts: &'static Catalog,
) {
    let value = amount(total, currency, language, texts);
    form::read_only(ui, texts.tr("quotes.total"), &value);
}

fn mode_text<'a>(mode: &'a Coded<WorkflowMode>, texts: &'static Catalog) -> &'a str {
    match mode.value.filter(|_| !mode.needs_review) {
        Some(WorkflowMode::Mixed) => texts.tr("shell.mode.mixed"),
        Some(WorkflowMode::Project) => texts.tr("shell.mode.project"),
        Some(WorkflowMode::Independent) => texts.tr("shell.mode.independent"),
        None => &mode.code,
    }
}

/// V74: the exact effect, then Cancel (focused first) and the one action that
/// writes.
fn review(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let language = model.language();
    let acting = model.is_acting();
    let (Some(record), Some(review)) = (model.record.value(), &mut model.review) else {
        return;
    };
    let quote = &record.quote;
    ui.strong(texts.tr("quotes.review.title"));
    ui.label(texts.tr("quotes.review.effect"));
    let subject = format!("{} · {} · {}", quote.code, quote.title, record.client);
    form::read_only(ui, texts.tr("quotes.review.quote"), &subject);
    if let Some(failure) = model.workflow.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Retry);
    }
    let allowed = model.workflow.value().map_or(&[][..], targets);
    let chosen = review.target.filter(|target| allowed.contains(target));
    let chosen = chosen.or_else(|| allowed.first().copied());
    match model.workflow.value() {
        Some(mode) => form::read_only(ui, texts.tr("quotes.review.mode"), mode_text(mode, texts)),
        None if model.workflow.is_loading() => {
            ui.spinner();
            ui.label(texts.tr("shell.state.loading"));
        }
        None => {}
    }
    ui.horizontal_wrapped(|ui| {
        for target in allowed {
            let name = match target {
                ConversionKind::Project => "quotes.target.project",
                ConversionKind::Independent => "quotes.target.independent",
            };
            if ui.radio(chosen == Some(*target), texts.tr(name)).clicked() {
                intents.push(Intent::Target(*target));
            }
        }
    });
    if chosen == Some(ConversionKind::Project) {
        let field = Field {
            label: texts.tr("quotes.review.project_name"),
            required: false,
            error: review.error,
            focus: false,
        };
        form::text(ui, field, &mut review.project_name, texts);
        ui.weak(texts.tr("quotes.review.project_hint"));
    } else if let Some(reason) = review.error {
        form::validation(ui, reason, texts);
    }
    items(ui, &quote.items, language, texts);
    total(ui, &quote.total.amount, &quote.currency, language, texts);
    let existing = texts.tr("quotes.review.existing");
    form::read_only(ui, existing, texts.tr("quotes.value.none"));
    let escape = ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
    ui.horizontal_wrapped(|ui| {
        let cancel = ui.button(texts.tr("quotes.review.cancel"));
        // Once the mode is read: the widgets above no longer move the button.
        if !model.workflow.is_loading() && std::mem::take(&mut review.focus) {
            cancel.request_focus();
        }
        if cancel.clicked() || escape {
            intents.push(Intent::ClosePanel);
        }
        let apply = egui::Button::new(texts.tr("quotes.review.apply"));
        let ready = chosen.is_some() && !acting;
        if ui.add_enabled(ready, apply).clicked() {
            intents.push(Intent::ApplyConvert);
        }
    });
}
