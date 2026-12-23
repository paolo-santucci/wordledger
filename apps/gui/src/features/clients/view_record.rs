//! The record of a client (V06) with its contacts (V08) and history (V92).
//! Every value shown is the one the backend returned.

use eframe::egui;
use wl_backend_api::{
    ChannelInput, ClientView, ContactView, HistoryEntryView, HistoryKind, Language, PartyKind,
    input::{ForLanguage, RegionalFormat, format_date},
};

use super::Model;
use super::form::localized;
use super::model::{Intent, Record, needs_review};
use super::view::{action, coded, failure_line, record_status};
use super::view_form::{HISTORY_KINDS, KINDS, LOCALES, PERIODS, SCOPES};
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form;
use crate::widgets::grid::{self, Column, GridEvent, Row};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::paged::PagedList;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status::{self, Tone};

pub fn show(
    ui: &mut egui::Ui,
    model: &Model,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(record) = &model.record else {
        return;
    };
    if ui.button(texts.tr("clients.action.back")).clicked() {
        intents.push(Intent::CloseRecord);
    }
    let Some(client) = record.client.value() else {
        let failure = record.client.failure();
        let panel = failure.map_or(Panel::Loading, Panel::Error);
        if state::show(ui, panel, None, texts) == Some(PanelAction::Retry) {
            intents.push(Intent::Reload);
        }
        return;
    };
    let format = RegionalFormat::for_language(language);
    heading(ui, client, texts);
    actions(ui, model, client, texts, intents);
    details(ui, record, client, format, texts);
    ui.add_space(SECTION_GAP);
    contacts(ui, model, record, texts, intents);
    ui.add_space(SECTION_GAP);
    history(ui, model, record, format, texts, intents);
}

fn heading(ui: &mut egui::Ui, client: &ClientView, texts: &'static Catalog) {
    ui.strong(format!("{} · {}", client.code, client.name));
    ui.label(coded(&client.kind, &KINDS, texts));
    let archived = client.archived_at.is_some();
    let (tone, text) = record_status(archived, needs_review(client), texts);
    status::label(ui, tone, text);
}

/// An action that archives, drawn in the destructive role (C12, FR-27).
fn archiving(ui: &mut egui::Ui, enabled: bool, label: &str) -> bool {
    button::add(ui, ActionRole::Destructive, enabled, label).clicked()
}

fn actions(
    ui: &mut egui::Ui,
    model: &Model,
    client: &ClientView,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let idle = !model.is_busy();
    let readable = !needs_review(client);
    ui.horizontal_wrapped(|ui| {
        if action(ui, readable, texts.tr("clients.action.edit")) {
            intents.push(Intent::EditClient);
        }
        if client.kind.value == Some(PartyKind::Prospect)
            && action(ui, idle, texts.tr("clients.action.review_conversion"))
        {
            intents.push(Intent::AskConvert);
        }
        let (label, intent) = match client.archived_at {
            None => ("clients.action.archive_client", Intent::ArchiveClient),
            Some(_) => ("clients.action.unarchive_client", Intent::UnarchiveClient),
        };
        let clicked = if matches!(intent, Intent::ArchiveClient) {
            archiving(ui, idle, texts.tr(label))
        } else {
            action(ui, idle, texts.tr(label))
        };
        if clicked {
            intents.push(intent);
        }
        if !idle {
            ui.spinner();
        }
    });
    if let Some(failure) = model.failure {
        failure_line(ui, failure, texts);
    }
}

fn details(
    ui: &mut egui::Ui,
    record: &Record,
    client: &ClientView,
    format: RegionalFormat,
    texts: &'static Catalog,
) {
    let absent = texts.tr("clients.value.none");
    let text = |value: &Option<String>| value.clone().unwrap_or_else(|| absent.to_owned());
    let pm = client.pm_contact.map(|id| {
        let contact = record.contact_view(id);
        contact.map_or_else(|| id.0.to_string(), |contact| contact.name.clone())
    });
    let identity = [
        ("field.client.company", text(&client.company)),
        ("field.client.salutation", text(&client.salutation)),
        ("field.client.address", text(&client.address)),
        ("field.client.country", text(&client.country)),
        ("field.client.vat_id", text(&client.vat_id)),
        ("field.client.tax_code", text(&client.tax_code)),
        ("field.client.website", text(&client.website)),
        (
            "field.client.application_info",
            text(&client.application_info),
        ),
        ("field.client.emails", channels(&client.emails, absent)),
        ("field.client.phones", channels(&client.phones, absent)),
        ("field.client.pm_contact", text(&pm)),
    ];
    let amount = |amount: &wl_backend_api::Amount| {
        format!("{} {}", localized(format, &amount.amount), amount.currency)
    };
    let fee = client.minimum_fee.as_ref().map(|fee| {
        let scope = coded(&fee.scope, &SCOPES, texts);
        format!("{} · {scope}", amount(&fee.amount))
    });
    let locale = client.locale.as_ref();
    let locale = locale.map(|locale| coded(locale, &LOCALES, texts));
    let period = client.invoice_period.as_ref();
    let period = period.map(|period| coded(period, &PERIODS, texts));
    let terms = client.payment_terms_days.map(|days| days.to_string());
    let categories = (!client.categories.is_empty()).then(|| client.categories.join(", "));
    let business = [
        ("field.client.currency", client.currency.clone()),
        ("field.client.locale", text(&locale)),
        ("field.client.payment_terms", text(&terms)),
        ("field.client.minimum_fee", text(&fee)),
        (
            "field.client.invoice_threshold",
            text(&client.invoice_threshold.as_ref().map(amount)),
        ),
        ("field.client.invoice_period", text(&period)),
        ("field.client.categories", text(&categories)),
        ("field.client.notes", text(&client.notes)),
    ];
    let group = |ui: &mut egui::Ui, values: &[(&str, String)]| {
        for (label, value) in values {
            form::read_only(ui, texts.tr(label), value);
        }
    };
    form::columns(ui, |ui| group(ui, &identity), |ui| group(ui, &business));
}

/// The channels in order; the primary one is marked.
fn channels(channels: &[ChannelInput], absent: &str) -> String {
    if channels.is_empty() {
        return absent.to_owned();
    }
    let line = |channel: &ChannelInput| {
        let mark = if channel.primary { "★ " } else { "" };
        let label = channel.label.as_deref().unwrap_or_default();
        format!("{mark}{} {label}", channel.value)
            .trim_end()
            .to_owned()
    };
    let lines: Vec<String> = channels.iter().map(line).collect();
    lines.join("\n")
}

fn primary(channels: &[ChannelInput]) -> String {
    let primary = channels.iter().find(|channel| channel.primary);
    primary
        .map(|channel| channel.value.clone())
        .unwrap_or_default()
}

/// The loading, empty or failed state of a related list, else `false`.
fn panel<T>(
    ui: &mut egui::Ui,
    list: &PagedList<T>,
    more: Intent,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) -> bool {
    if let Some(panel) = list.panel() {
        if state::show(ui, panel, None, texts) == Some(PanelAction::Retry) {
            intents.push(Intent::Reload);
        }
        return true;
    }
    if let Some(failure) = list.failure()
        && state::error(ui, failure, texts).is_some()
    {
        intents.push(more);
    }
    false
}

fn contacts(
    ui: &mut egui::Ui,
    model: &Model,
    record: &Record,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.heading(texts.tr("clients.contacts.title"));
    if ui.button(texts.tr("clients.action.new_contact")).clicked() {
        intents.push(Intent::NewContact);
    }
    if panel(ui, &record.contacts, Intent::MoreContacts, texts, intents) {
        return;
    }
    let rows = record.contacts.rows();
    let columns = [
        Column::text(texts.tr("field.contact.name"), 200.0),
        Column::text(texts.tr("field.contact.role"), 140.0),
        Column::text(texts.tr("field.contact.emails"), 200.0),
        Column::text(texts.tr("field.contact.phones"), 140.0),
        Column::text(texts.tr("clients.column.status"), 130.0),
    ];
    let selected = rows.iter().position(|row| Some(row.id) == record.contact);
    let row = |index: usize| contact_row(&rows[index], texts);
    let has_more = record.contacts.has_more();
    let event = grid::show(
        ui,
        "contacts",
        &columns,
        rows.len(),
        selected,
        has_more,
        row,
        texts,
    );
    intents.extend(event.map(|event| match event {
        GridEvent::Select(index) => Intent::SelectContact(rows[index].id),
        GridEvent::Open(index) => Intent::EditContact(rows[index].id),
        GridEvent::More => Intent::MoreContacts,
    }));
    let chosen = selected.map(|index| &rows[index]);
    contact_actions(ui, model, chosen, texts, intents);
}

fn contact_row(contact: &ContactView, texts: &'static Catalog) -> Row {
    let (tone, status) = record_status(contact.archived_at.is_some(), false, texts);
    Row::new([
        contact.name.clone(),
        contact.role.clone().unwrap_or_default(),
        primary(&contact.emails),
        primary(&contact.phones),
    ])
    .status(tone, status)
}

fn contact_actions(
    ui: &mut egui::Ui,
    model: &Model,
    chosen: Option<&ContactView>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let idle = !model.is_busy();
    let archived = chosen.is_some_and(|contact| contact.archived_at.is_some());
    ui.horizontal_wrapped(|ui| {
        let edit = action(
            ui,
            chosen.is_some(),
            texts.tr("clients.action.edit_contact"),
        );
        let label = if archived {
            "clients.action.unarchive_contact"
        } else {
            "clients.action.archive_contact"
        };
        let enabled = chosen.is_some() && idle;
        let change = if archived {
            action(ui, enabled, texts.tr(label))
        } else {
            archiving(ui, enabled, texts.tr(label))
        };
        if let Some(contact) = chosen {
            if edit {
                intents.push(Intent::EditContact(contact.id));
            }
            if change && archived {
                intents.push(Intent::UnarchiveContact(contact.id));
            } else if change {
                intents.push(Intent::ArchiveContact(contact.id));
            }
        }
    });
}

fn history(
    ui: &mut egui::Ui,
    model: &Model,
    record: &Record,
    format: RegionalFormat,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.heading(texts.tr("clients.history.title"));
    ui.horizontal_wrapped(|ui| {
        if ui
            .button(texts.tr("clients.action.new_follow_up"))
            .clicked()
        {
            intents.push(Intent::NewHistory(HistoryKind::FollowUp));
        }
        if ui.button(texts.tr("clients.action.new_note")).clicked() {
            intents.push(Intent::NewHistory(HistoryKind::Note));
        }
    });
    if panel(ui, &record.history, Intent::MoreHistory, texts, intents) {
        return;
    }
    let rows = record.history.rows();
    let columns = [
        Column::text(texts.tr("field.history.occurred_on"), 110.0),
        Column::text(texts.tr("field.history.kind"), 100.0),
        Column::text(texts.tr("field.history.text"), 260.0),
        Column::text(texts.tr("field.history.due_on"), 110.0),
        Column::text(texts.tr("clients.column.status"), 130.0),
    ];
    let selected = rows.iter().position(|row| Some(row.id) == record.entry);
    let row = |index: usize| history_row(&rows[index], format, texts);
    let has_more = record.history.has_more();
    let event = grid::show(
        ui,
        "history",
        &columns,
        rows.len(),
        selected,
        has_more,
        row,
        texts,
    );
    intents.extend(event.map(|event| match event {
        GridEvent::Select(index) => Intent::SelectEntry(rows[index].id),
        GridEvent::Open(index) => Intent::EditHistory(rows[index].id),
        GridEvent::More => Intent::MoreHistory,
    }));
    let chosen = selected.map(|index| &rows[index]);
    history_actions(ui, model, chosen, texts, intents);
}

fn history_row(entry: &HistoryEntryView, format: RegionalFormat, texts: &'static Catalog) -> Row {
    let date = |date| format_date(format, date);
    let follow_up = entry.kind.value == Some(HistoryKind::FollowUp);
    let (tone, status) = if !follow_up {
        (Tone::Neutral, "")
    } else if entry.done_at.is_some() {
        (Tone::Success, texts.tr("clients.status.done"))
    } else {
        (Tone::Warning, texts.tr("clients.status.open"))
    };
    let first_line = entry.text.lines().next().unwrap_or_default();
    let row = Row::new([
        date(entry.occurred_on),
        coded(&entry.kind, &HISTORY_KINDS, texts),
        first_line.to_owned(),
        entry.due_on.map(date).unwrap_or_default(),
    ]);
    if status.is_empty() {
        row
    } else {
        row.status(tone, status)
    }
}

fn history_actions(
    ui: &mut egui::Ui,
    model: &Model,
    chosen: Option<&HistoryEntryView>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let idle = !model.is_busy();
    let follow_up = chosen.filter(|entry| entry.kind.value == Some(HistoryKind::FollowUp));
    let done = follow_up.is_some_and(|entry| entry.done_at.is_some());
    ui.horizontal_wrapped(|ui| {
        let readable = chosen.is_some_and(|entry| !entry.kind.needs_review);
        let edit = action(ui, readable, texts.tr("clients.action.edit_entry"));
        let label = if done {
            "clients.action.reopen"
        } else {
            "clients.action.done"
        };
        let toggle = action(ui, follow_up.is_some() && idle, texts.tr(label));
        if let Some(entry) = chosen {
            if edit {
                intents.push(Intent::EditHistory(entry.id));
            }
            if toggle {
                intents.push(Intent::ToggleDone(entry.id));
            }
        }
    });
}
