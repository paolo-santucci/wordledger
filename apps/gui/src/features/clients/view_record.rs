//! The record of a client (V06) with its contacts (V08) and history (V92).
//! Every value shown is the one the backend returned.

use eframe::egui;
use wl_backend_api::{
    ChannelInput, ClientView, ContactView, HistoryEntryView, HistoryKind, Language, PartyKind,
    input::{ForLanguage, RegionalFormat},
};

use super::Model;
use super::form::localized;
use super::grid::{ContactRows, HistoryRows, contact_columns, history_columns};
use super::model::{Intent, Record, needs_review};
use super::view::{action, coded, failure_line, record_status};
use super::view_form::{KINDS, LOCALES, PERIODS, SCOPES};
use crate::i18n::Catalog;
use crate::widgets::button::{self, ActionRole};
use crate::widgets::form;
use crate::widgets::grid::core_view::{self, CoreAction, CoreSpec};
use crate::widgets::metrics::SECTION_GAP;
use crate::widgets::paged::PagedList;
use crate::widgets::state::{self, Panel, PanelAction};
use crate::widgets::status;

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    language: Language,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let (idle, failure) = (!model.is_busy(), model.failure);
    let Some(record) = &mut model.record else {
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
    actions(ui, idle, client, texts, intents);
    if let Some(failure) = failure {
        failure_line(ui, failure, texts);
    }
    details(ui, record, client, format, texts);
    ui.add_space(SECTION_GAP);
    contacts(ui, idle, record, texts, intents);
    ui.add_space(SECTION_GAP);
    history(ui, idle, record, format, texts, intents);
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
    idle: bool,
    client: &ClientView,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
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
    idle: bool,
    record: &mut Record,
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
    let columns = contact_columns(texts);
    let rows = ContactRows {
        rows: record.contacts.rows(),
        texts,
    };
    let spec = CoreSpec {
        id_salt: "contacts",
        columns: &columns,
        label: texts.tr("clients.contacts.title"),
        has_more: record.contacts.has_more(),
        loading: false,
        texts,
    };
    let actions = core_view::show(ui, &mut record.contacts_grid, &rows, &spec);
    intents.extend(actions.into_iter().map(|action| match action {
        CoreAction::Selected(id) => Intent::SelectContact(id),
        CoreAction::Open(id) => Intent::EditContact(id),
        CoreAction::More => Intent::MoreContacts,
    }));
    let chosen = record.contacts_grid.selected();
    let chosen = chosen.and_then(|id| record.contact_view(id));
    contact_actions(ui, idle, chosen, texts, intents);
}

fn contact_actions(
    ui: &mut egui::Ui,
    idle: bool,
    chosen: Option<&ContactView>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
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
    idle: bool,
    record: &mut Record,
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
    let columns = history_columns(texts);
    let rows = HistoryRows {
        rows: record.history.rows(),
        format,
        texts,
    };
    let spec = CoreSpec {
        id_salt: "history",
        columns: &columns,
        label: texts.tr("clients.history.title"),
        has_more: record.history.has_more(),
        loading: false,
        texts,
    };
    let actions = core_view::show(ui, &mut record.history_grid, &rows, &spec);
    intents.extend(actions.into_iter().map(|action| match action {
        CoreAction::Selected(id) => Intent::SelectEntry(id),
        CoreAction::Open(id) => Intent::EditHistory(id),
        CoreAction::More => Intent::MoreHistory,
    }));
    let chosen = record.history_grid.selected();
    let chosen = chosen.and_then(|id| record.entry_view(id));
    history_actions(ui, idle, chosen, texts, intents);
}

fn history_actions(
    ui: &mut egui::Ui,
    idle: bool,
    chosen: Option<&HistoryEntryView>,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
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
