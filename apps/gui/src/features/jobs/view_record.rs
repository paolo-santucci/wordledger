//! The read view of a job (V02), its completion and the membership review
//! (V109).

use eframe::egui;
use wl_backend_api::{JobView, Membership, PricingMode, PricingView, WorkStatus};

use super::Model;
use super::form::needs_review;
use super::model::{Intent, Panel, Pick, membership_of};
use super::view::{status_text, when};
use super::worker::Record;
use crate::forms::pricing_editor::{localized, source_text};
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form::{self, Field};
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    if ui.button(texts.tr("jobs.back")).clicked() {
        intents.push(Intent::Back);
    }
    if let Some(failure) = model.failure
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(Intent::Retry);
    }
    // Without the references the assigned statuses have no names.
    if let Some(failure) = model.refs.failure()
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
    let Some(record) = model.record.value() else {
        ui.spinner();
        ui.label(texts.tr("shell.state.loading"));
        return;
    };
    let acting = model.is_acting();
    match &mut model.panel {
        Some(Panel::Complete { at, error, focus }) => {
            completion(ui, (at, *error, focus), acting, texts, intents);
        }
        Some(Panel::Reassign { to, project, focus }) => {
            let proposed = (*to, project.as_str(), std::mem::take(focus));
            reassignment(ui, record, proposed, model.failure, acting, texts, intents);
        }
        Some(Panel::Cancel { .. }) | None => actions(ui, &record.job, acting, texts, intents),
    }
    details(ui, model, record, texts);
}

/// The actions the status allows; an unknown status is never rewritten.
fn actions(
    ui: &mut egui::Ui,
    job: &JobView,
    acting: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let status = job.status.value.filter(|_| !job.status.needs_review);
    if status == Some(WorkStatus::Cancelled) {
        return;
    }
    let mut offered = vec![("jobs.edit", Intent::Edit)];
    match status {
        Some(WorkStatus::Open) => offered.push(("jobs.complete", Intent::AskComplete)),
        Some(WorkStatus::Completed) => offered.push(("jobs.reopen", Intent::Reopen)),
        _ => {}
    }
    offered.push(("jobs.reassign", Intent::AskReassign));
    if status.is_some() {
        offered.push(("jobs.cancel_job", Intent::AskCancel));
    }
    ui.horizontal_wrapped(|ui| {
        for (name, intent) in offered {
            // Cancelling ends the job: C12 (FR-27).
            let clicked = if matches!(intent, Intent::AskCancel) {
                button::add(ui, ActionRole::Destructive, !acting, texts.tr(name))
            } else {
                ui.add_enabled(!acting, egui::Button::new(texts.tr(name)))
            };
            if clicked.clicked() {
                intents.push(intent);
            }
        }
    });
}

fn completion(
    ui: &mut egui::Ui,
    (at, error, focus): (&mut String, Option<wl_backend_api::FieldReason>, &mut bool),
    acting: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let field = Field {
        label: texts.tr("field.job.completed_at"),
        required: true,
        error,
        focus: false,
    };
    form::date_time(ui, field, at, texts);
    ui.horizontal_wrapped(|ui| {
        let cancel = ui.button(texts.tr("policy.confirm.cancel"));
        if std::mem::take(focus) {
            cancel.request_focus();
        }
        if cancel.clicked() {
            intents.push(Intent::ClosePanel);
        }
        let apply = egui::Button::new(texts.tr("jobs.complete_apply"));
        if ui.add_enabled(!acting, apply).clicked() {
            intents.push(Intent::ApplyComplete);
        }
    });
    ui.separator();
}

/// V109: current and proposed membership, the folder effect and what refused
/// the change.
fn reassignment(
    ui: &mut egui::Ui,
    record: &Record,
    (to, project, focus): (Membership, &str, bool),
    refused: Option<crate::messages::Failure>,
    acting: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.strong(texts.tr("jobs.reassign.title"));
    let independent = texts.tr("jobs.reassign_independent");
    let current = record.project.as_deref().unwrap_or(independent);
    form::read_only(ui, texts.tr("jobs.reassign.current"), current);
    let proposed = match to {
        Membership::Independent => independent,
        Membership::Project(_) => project,
    };
    form::read_only(ui, texts.tr("jobs.reassign.proposed"), proposed);
    ui.horizontal_wrapped(|ui| {
        let chosen = to == Membership::Independent;
        if ui.radio(chosen, independent).clicked() {
            intents.push(Intent::ProposeIndependent);
        }
        if ui.button(texts.tr("jobs.choose_project")).clicked() {
            intents.push(Intent::Choose(Pick::Move));
        }
    });
    let folder = texts.tr("jobs.reassign.folder");
    form::read_only(ui, folder, texts.tr("jobs.reassign.folder_none"));
    if let Some(detail) = refused.and_then(|failure| failure.detail(texts)) {
        status::label(ui, Tone::Danger, detail);
    }
    ui.horizontal_wrapped(|ui| {
        let cancel = ui.button(texts.tr("policy.confirm.cancel"));
        if focus {
            cancel.request_focus();
        }
        if cancel.clicked() {
            intents.push(Intent::ClosePanel);
        }
        let changed = to != membership_of(record);
        let apply = egui::Button::new(texts.tr("jobs.reassign_apply"));
        if ui.add_enabled(changed && !acting, apply).clicked() {
            intents.push(Intent::ApplyReassign);
        }
    });
    ui.separator();
}

fn details(ui: &mut egui::Ui, model: &Model, record: &Record, texts: &'static Catalog) {
    let job = &record.job;
    let language = model.language();
    let (tone, status) = status_text(&job.status, texts);
    status::label(ui, tone, &status);
    let none = texts.tr("jobs.value.none");
    let service_group = model.refs.value().and_then(|refs| {
        let found = refs.groups.iter().find(|g| Some(g.id) == job.service_group);
        found.map(|group| group.name.as_str())
    });
    let service = model.refs.value().and_then(|refs| {
        let found = refs.services.iter().find(|s| Some(s.id) == job.service);
        found.map(|service| service.name.as_str())
    });
    let row = |ui: &mut egui::Ui, label: &'static str, value: Option<&str>| {
        let value = value.filter(|value| !value.is_empty()).unwrap_or(none);
        form::read_only(ui, texts.tr(label), value);
    };
    row(ui, "jobs.column.code", Some(&job.code));
    row(ui, "field.job.client", Some(&record.client));
    row(ui, "field.job.project", record.project.as_deref());
    row(ui, "field.job.contact", record.contact.as_deref());
    row(
        ui,
        "field.job.client_reference",
        job.client_reference.as_deref(),
    );
    row(ui, "field.job.po_number", job.po_number.as_deref());
    row(ui, "field.job.name", Some(&job.name));
    row(ui, "field.job.service_group", service_group);
    row(ui, "field.job.service", service);
    stored_pricing(ui, &job.pricing, model, texts);
    let assigned: Vec<String> = job
        .special_statuses
        .iter()
        .map(|&id| match model.refs.value() {
            Some(refs) => refs.status_name(id, texts),
            None => texts.tr("shell.state.loading").to_owned(),
        })
        .collect();
    row(ui, "field.job.special_statuses", Some(&assigned.join("\n")));
    for (label, at) in [
        ("field.job.assigned_at", job.assigned_at),
        ("field.job.deadline_at", job.deadline_at),
        ("field.job.completed_at", job.completed_at),
    ] {
        row(ui, label, Some(&when(at, language)));
    }
    row(ui, "field.job.work_notes", job.work_notes.as_deref());
    row(ui, "field.job.instructions", job.instructions.as_deref());
}

/// The price snapshot as stored; nothing is computed or repriced.
pub fn stored_pricing(
    ui: &mut egui::Ui,
    pricing: &PricingView,
    model: &Model,
    texts: &'static Catalog,
) {
    let language = model.language();
    if needs_review(pricing) {
        status::label(ui, Tone::Warning, texts.tr("jobs.pricing_needs_review"));
    }
    let mode = match pricing.mode.value {
        Some(PricingMode::PerUnit) => texts.tr("pricing.mode.per_unit"),
        Some(PricingMode::Flat) => texts.tr("pricing.mode.flat"),
        Some(PricingMode::Free) => texts.tr("pricing.mode.free"),
        None => &pricing.mode.code,
    };
    let mode = Some(mode).filter(|mode| !mode.is_empty());
    let mode = mode.unwrap_or(texts.tr("shell.value.unavailable"));
    form::read_only(ui, texts.tr("field.job.pricing"), mode);
    if let Some(unit) = &pricing.unit {
        let quantity = localized(language, &pricing.quantity);
        let value = format!("{quantity} {}", unit.name);
        form::read_only(ui, texts.tr("pricing.quantity"), &value);
    }
    let currency = &pricing.currency;
    if let Some(rate) = &pricing.rate {
        let value = format!("{} {currency}", localized(language, rate));
        form::read_only(ui, texts.tr("pricing.rate"), &value);
    }
    if let Some(source) = pricing.price_source.value {
        ui.label(texts.tr(source_text(source)));
    }
    if let Some(minimum) = &pricing.minimum_fee_applied {
        let amount = localized(language, &minimum.amount);
        let label = texts.tr("pricing.minimum_fee");
        form::derived_amount(ui, label, Some(&amount), &minimum.currency, texts);
    }
    let total = localized(language, &pricing.total.amount);
    let label = texts.tr("pricing.total");
    form::derived_amount(ui, label, Some(&total), &pricing.total.currency, texts);
}
