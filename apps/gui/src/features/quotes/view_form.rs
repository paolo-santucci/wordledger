//! The quote form (V16, V61) and the item form (V17, V62). The item returns to
//! the same quote draft; only the quote is saved.
// <!-- CANON GAP: V16 lists sent, estimated-start and deadline dates, request and
// answer texts, tax and discount lines; M3 stores the requested and answered
// dates and one note. V16 money of a changed item is computed when it is saved.
// V17 has no search for services in the M3 contract, so they are finite
// choices. C33 reordering is not offered. -->

use std::cell::RefCell;

use eframe::egui;
use wl_backend_api::{FieldError, FieldId, FieldReason, OpenQuoteStatus, QuoteStatus, ServiceId};

use super::Model;
use super::form::{ItemForm, QuoteForm, needs_review};
use super::model::{Intent, Pick};
use super::view::amount;
use super::view_record::price_text;
use super::worker::Refs;
use crate::features::catalog::editing;
use crate::forms::pricing_editor::Entry;
use crate::i18n::Catalog;
use crate::widgets::button;
use crate::widgets::form::{self, Field};
use crate::widgets::state;
use crate::widgets::status::{self, Tone};

/// The errors of the form and the one field that takes the focus.
struct Marks {
    errors: Vec<FieldError>,
    focus: Option<FieldId>,
}

impl Marks {
    fn field<'a>(&self, label: &'a str, id: FieldId, required: bool) -> Field<'a> {
        Field {
            label,
            required,
            error: self.error(id),
            focus: self.focus == Some(id),
        }
    }

    fn error(&self, id: FieldId) -> Option<FieldReason> {
        let found = self.errors.iter().find(|error| error.field == id);
        found.map(|error| error.reason)
    }
}

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let take = model.edit.take_focus();
    let Some(open) = &model.edit.open else {
        return;
    };
    let errors = open.draft.errors().to_vec();
    let existing = open.target.is_some();
    let initial = if existing {
        FieldId::QuoteTitle
    } else {
        FieldId::QuoteClient
    };
    let first = errors.first().map_or(initial, |error| error.field);
    let marks = Marks {
        errors,
        focus: take.then_some(first),
    };
    let title = if existing {
        "quotes.form.edit"
    } else {
        "quotes.form.new"
    };
    let state = RefCell::new((&mut *model, &mut *intents));
    form::editor(
        ui,
        egui::Id::new("quote-form"),
        |ui| {
            let mut shared = state.borrow_mut();
            let (model, intents) = &mut *shared;
            ui.strong(texts.tr(title));
            form::error_summary(ui, &marks.errors, texts);
            if let Some(failure) = model.refs.failure()
                && state::error(ui, failure, texts).is_some()
            {
                intents.push(Intent::Retry);
            }
            // The failure and the comparison scroll with the fields (C31, C53).
            let resolution = model.edit.messages(ui, |_, value| value, texts);
            intents.extend(resolution.map(Intent::Editor));
            header(ui, model, &marks, texts, intents);
            items(ui, model, &marks, texts, intents);
        },
        |ui| {
            let mut shared = state.borrow_mut();
            let (model, intents) = &mut *shared;
            intents.extend(model.edit.bar(ui, texts).map(Intent::Editor));
        },
    );
}

/// A C19 field: the chosen name and the actions that change it.
fn picked(
    ui: &mut egui::Ui,
    field: Field,
    name: Option<&str>,
    (choose, pick): (&str, Pick),
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let label = if field.required {
        texts.tr_args("shell.field.required", &[("label", field.label)])
    } else {
        field.label.to_owned()
    };
    form::read_only(ui, &label, name.unwrap_or(texts.tr("quotes.value.none")));
    let button = ui.button(texts.tr(choose));
    if field.focus {
        button.request_focus();
    }
    if button.clicked() {
        intents.push(Intent::Choose(pick));
    }
    if let Some(reason) = field.error {
        form::validation(ui, reason, texts);
    }
}

/// Client, contact, title, currency, status, dates and notes.
fn header(
    ui: &mut egui::Ui,
    model: &mut Model,
    marks: &Marks,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(open) = &mut model.edit.open else {
        return;
    };
    let value = open.draft.value_mut();
    let new = value.saved.is_none();
    let client = value.client.as_ref().map(|(_, name)| name.as_str());
    let field = marks.field(texts.tr("field.quote.client"), FieldId::QuoteClient, true);
    if new {
        let choose = ("quotes.choose_client", Pick::Client);
        picked(ui, field, client, choose, texts, intents);
    } else {
        form::read_only(ui, field.label, client.unwrap_or_default());
    }
    if value.client.is_none() {
        ui.weak(texts.tr("quotes.choose_client_first"));
    } else {
        let contact = value.contact.as_ref().map(|(_, name)| name.as_str());
        let label = texts.tr("field.quote.contact");
        let field = marks.field(label, FieldId::QuoteContact, false);
        let choose = ("quotes.choose_contact", Pick::Contact);
        picked(ui, field, contact, choose, texts, intents);
        if value.contact.is_some() && ui.button(texts.tr("quotes.clear_contact")).clicked() {
            intents.push(Intent::ClearContact);
        }
    }
    let label = texts.tr("field.quote.title");
    let field = marks.field(label, FieldId::QuoteTitle, true);
    form::text(ui, field, &mut value.title, texts);
    let label = texts.tr("field.quote.currency");
    match &value.saved {
        Some(saved) => form::read_only(ui, label, &saved.currency),
        None => {
            let field = marks.field(label, FieldId::QuoteCurrency, false);
            form::text(ui, field, &mut value.currency, texts);
            ui.weak(texts.tr("quotes.currency_hint"));
        }
    }
    status_choice(ui, value, marks, texts);
    for (label, id, text) in [
        (
            "field.quote.requested_on",
            FieldId::QuoteRequestedOn,
            &mut value.requested_on,
        ),
        (
            "field.quote.answered_on",
            FieldId::QuoteAnsweredOn,
            &mut value.answered_on,
        ),
    ] {
        form::date(ui, marks.field(texts.tr(label), id, false), text, texts);
    }
    let label = texts.tr("field.quote.notes");
    let field = marks.field(label, FieldId::QuoteNotes, false);
    form::multiline(ui, field, &mut value.notes, texts);
}

/// The open statuses of an existing quote. Accepting and rejecting are actions
/// of the record; an accepted quote can only go back to Received.
fn status_choice(ui: &mut egui::Ui, value: &mut QuoteForm, marks: &Marks, texts: &'static Catalog) {
    let Some(saved) = &value.saved else {
        return;
    };
    if saved.status.value.is_none() || saved.status.needs_review {
        return;
    }
    let accepted = saved.status.value == Some(QuoteStatus::Accepted);
    let keep = saved.form.status.is_none();
    ui.label(texts.tr("field.quote.status"));
    ui.horizontal_wrapped(|ui| {
        if keep {
            ui.radio_value(&mut value.status, None, texts.tr("quotes.status.keep"));
        }
        for (status, name) in [
            (OpenQuoteStatus::Unknown, "quotes.status.unknown"),
            (OpenQuoteStatus::Received, "quotes.status.received"),
            (OpenQuoteStatus::Corrected, "quotes.status.corrected"),
        ] {
            if !accepted || status == OpenQuoteStatus::Received {
                ui.radio_value(&mut value.status, Some(status), texts.tr(name));
            }
        }
    });
    if let Some(reason) = marks.error(FieldId::QuoteStatus) {
        form::validation(ui, reason, texts);
    }
}

/// C33: the draft lines, their actions and the total of the stored quote.
fn items(
    ui: &mut egui::Ui,
    model: &Model,
    marks: &Marks,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(open) = &model.edit.open else {
        return;
    };
    let value = open.draft.value();
    let language = model.language();
    let editable = value.items_editable();
    ui.separator();
    ui.strong(texts.tr("field.quote.items"));
    if let Some(reason) = marks.error(FieldId::QuoteItems) {
        form::validation(ui, reason, texts);
    }
    if !editable {
        ui.label(texts.tr("quotes.items.locked"));
    }
    for (index, item) in value.items.iter().enumerate() {
        let name = format!("{}. {}", index + 1, item.name);
        let price = match &item.saved {
            Some(saved) if !item.replaces_price() => price_text(&saved.view, language, texts),
            _ => texts.tr("quotes.item.priced_on_save").to_owned(),
        };
        form::read_only(ui, &name, &price);
        if editable {
            item_actions(ui, index, item, texts, intents);
        }
    }
    if editable {
        if value.client.is_none() {
            ui.weak(texts.tr("quotes.choose_client_first"));
        } else if ui.button(texts.tr("quotes.item.add")).clicked() {
            intents.push(Intent::AddItem);
        }
    }
    if let Some(saved) = &value.saved {
        let total = amount(&saved.total, &saved.currency, language, texts);
        form::read_only(ui, texts.tr("quotes.saved_total"), &total);
    }
}

fn item_actions(
    ui: &mut egui::Ui,
    index: usize,
    item: &ItemForm,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let args = [("name", item.name.as_str())];
    ui.horizontal_wrapped(|ui| {
        let edit = texts.tr_args("quotes.item.edit", &args);
        if ui.button(edit).clicked() {
            intents.push(Intent::EditItem(index));
        }
        let remove = texts.tr_args("quotes.item.remove", &args);
        if ui.button(remove).clicked() {
            intents.push(Intent::RemoveItem(index));
        }
    });
}

/// V17, V62: one line of the draft, with the pricing of a job.
pub fn item(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let currency = model.currency().unwrap_or_default().to_owned();
    let language = model.language();
    let dirty = model.is_dirty();
    let empty = Refs::default();
    let refs = model.refs.value().map_or(&empty, |refs| refs);
    let Some(editor) = &mut model.item else {
        return;
    };
    let focus = std::mem::take(&mut editor.focus);
    let refused_name = editor.errors.name;
    let refused_price = !editor.errors.pricing.is_empty();
    let value = &mut editor.form;
    let title = if editor.index.is_some() {
        "quotes.item.title_edit"
    } else {
        "quotes.item.title_new"
    };
    // Behind a modal dialog Ctrl+S does nothing and stays unconsumed (FR-30).
    let shortcut = !form::modal_open(ui)
        && ui.input_mut(|input| input.consume_key(egui::Modifiers::COMMAND, egui::Key::S));
    let (reprice, bar) = form::editor(
        ui,
        egui::Id::new("quote-item"),
        |ui| {
            let mut reprice = false;
            ui.strong(texts.tr(title));
            let field = Field {
                label: texts.tr("quotes.item.name"),
                required: true,
                error: refused_name,
                focus: focus && (refused_name.is_some() || !refused_price),
            };
            form::text(ui, field, &mut value.name, texts);
            services(ui, value, refs, texts);
            if value.prices() {
                // What was refused is read again, so that a correction clears it.
                let refused = value.pricing.pricing(language).err();
                let refused = refused.filter(|_| refused_price).unwrap_or_default();
                let entry = Entry {
                    refused: &refused,
                    focus: focus && refused_name.is_none(),
                    currency: &currency,
                    language,
                };
                model.pricing.show(ui, &mut value.pricing, entry, texts);
            } else if let Some(saved) = &value.saved {
                let price = price_text(&saved.view, language, texts);
                form::read_only(ui, texts.tr("field.job.pricing"), &price);
                if needs_review(&saved.view) {
                    status::label(ui, Tone::Warning, texts.tr("quotes.pricing_needs_review"));
                }
                reprice = ui.button(texts.tr("quotes.item.reprice")).clicked();
            }
            let field = Field {
                label: texts.tr("quotes.item.notes"),
                required: false,
                error: None,
                focus: false,
            };
            form::multiline(ui, field, &mut value.notes, texts);
            reprice
        },
        |ui| item_bar(ui, dirty, shortcut, texts),
    );
    intents.extend(reprice.then_some(Intent::Reprice));
    intents.extend(bar);
}

/// The actions of the item editor in the fixed bar (C31): Apply, also Ctrl+S,
/// then Cancel rightmost. They are laid out left to right, so that Tab follows
/// the reading order, and pushed right by the width the pair took in the
/// previous frame.
fn item_bar(
    ui: &mut egui::Ui,
    dirty: bool,
    shortcut: bool,
    texts: &'static Catalog,
) -> Option<Intent> {
    ui.separator();
    let chosen = ui.horizontal(|ui| {
        if dirty {
            ui.label(texts.tr("shell.commit.dirty"));
        }
        let width_id = ui.id().with("item-actions");
        let last = ui
            .data(|data| data.get_temp::<f32>(width_id))
            .unwrap_or(0.0);
        ui.add_space((ui.available_width() - last).max(0.0));
        let actions = ui.horizontal(|ui| {
            let apply = texts.tr("quotes.item.apply");
            let apply = button::add(ui, button::ActionRole::Primary, true, apply);
            let cancel = ui.button(texts.tr("quotes.item.cancel")).clicked();
            let cancel = cancel.then_some(Intent::CancelItem);
            apply.clicked().then_some(Intent::ApplyItem).or(cancel)
        });
        let width = actions.response.rect.width();
        if (width - last).abs() > 0.5 {
            ui.data_mut(|data| data.insert_temp(width_id, width));
            ui.ctx().request_repaint();
        }
        actions.inner
    });
    chosen.inner.or(shortcut.then_some(Intent::ApplyItem))
}

/// C18: the active groups and services, and the one already chosen.
fn services(ui: &mut egui::Ui, value: &mut ItemForm, refs: &Refs, texts: &'static Catalog) {
    let field = |label| Field {
        label,
        required: false,
        error: None,
        focus: false,
    };
    let groups: Vec<_> = refs
        .groups
        .iter()
        .filter(|group| group.archived_at.is_none() || Some(group.id) == value.service_group)
        .map(|group| (group.id, group.name.as_str()))
        .collect();
    let label = field(texts.tr("field.job.service_group"));
    let before = value.service_group;
    editing::choice(ui, label, &mut value.service_group, &groups, texts);
    let chosen_group = value.service_group;
    let in_group = |id: ServiceId| {
        let found = refs.services.iter().find(|service| service.id == id);
        found.is_some_and(|service| chosen_group.is_none_or(|group| service.group == group))
    };
    // Only a new choice of group drops the service; stored values stay.
    if chosen_group != before && value.service.is_some_and(|id| !in_group(id)) {
        value.service = None;
    }
    let services: Vec<_> = refs
        .services
        .iter()
        .filter(|service| service.archived_at.is_none() || Some(service.id) == value.service)
        .filter(|service| in_group(service.id) || Some(service.id) == value.service)
        .map(|service| (service.id, service.name.as_str()))
        .collect();
    let label = field(texts.tr("field.job.service"));
    editing::choice(ui, label, &mut value.service, &services, texts);
}
