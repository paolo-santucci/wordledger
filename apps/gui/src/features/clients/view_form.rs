//! The forms of a client (V07, V57), a contact (V09, V58) and a history entry
//! (V94, basic form), with the C53 comparison of a record changed elsewhere.
// <!-- CANON GAP: V07/V57 name country, currency, category and split address
// fields as catalogue choices; the contract has free text and no catalogue. -->

use eframe::egui;
use wl_backend_api::{BackendError, FieldId, RuleViolation};

use super::Model;
use super::form::{Channels, DONE, Form};
use super::model::{Editor, Intent, Record, Target};
use super::view::{action, failure_line};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::widgets::conflict::{self, Difference};
use crate::widgets::form::{self, Commit, Field};

pub const KINDS: [(&str, &str); 2] = [
    ("client", "clients.kind.client"),
    ("prospect", "clients.kind.prospect"),
];
pub const LOCALES: [(&str, &str); 3] = [
    ("", "clients.value.none"),
    ("it", "clients.locale.it"),
    ("en", "clients.locale.en"),
];
pub const SCOPES: [(&str, &str); 2] = [
    ("job", "clients.fee_scope.job"),
    ("invoice", "clients.fee_scope.invoice"),
];
pub const PERIODS: [(&str, &str); 4] = [
    ("", "clients.value.none"),
    ("monthly", "clients.period.monthly"),
    ("quarterly", "clients.period.quarterly"),
    ("yearly", "clients.period.yearly"),
];
pub const HISTORY_KINDS: [(&str, &str); 2] = [
    ("note", "clients.history_kind.note"),
    ("follow_up", "clients.history_kind.follow_up"),
];

/// One form on screen: its editor and what every field needs.
struct Sheet<'a> {
    editor: &'a mut Editor,
    record: Option<&'a Record>,
    texts: &'static Catalog,
}

impl Sheet<'_> {
    fn label(&self, field: FieldId) -> &'static str {
        field_name(field, self.texts)
    }

    fn state<'l>(&self, field: FieldId, label: &'l str, focus: bool) -> Field<'l> {
        Field {
            label,
            required: matches!(
                field,
                FieldId::ClientName | FieldId::ContactName | FieldId::HistoryText
            ) || field == FieldId::HistoryOccurredOn,
            error: self.editor.draft.error(field),
            focus,
        }
    }

    /// Focus is asked for once.
    fn take_focus(&mut self, field: FieldId) -> bool {
        let focus = self.editor.focus == Some(field);
        if focus {
            self.editor.focus = None;
        }
        focus
    }

    fn input(
        &mut self,
        ui: &mut egui::Ui,
        field: FieldId,
        add: impl FnOnce(&mut egui::Ui, Field, &mut String, &'static Catalog) -> egui::Response,
    ) {
        let label = self.label(field);
        let focus = self.take_focus(field);
        let state = self.state(field, label, focus);
        let value = self.editor.draft.value_mut().text_mut(field);
        add(ui, state, value, self.texts);
    }

    fn texts_of(&mut self, ui: &mut egui::Ui, fields: &[FieldId]) {
        for &field in fields {
            self.input(ui, field, form::text);
        }
    }

    fn amount(&mut self, ui: &mut egui::Ui, field: FieldId, suffix: &str) {
        self.input(ui, field, |ui, state, value, texts| {
            form::number(ui, state, value, suffix, texts)
        });
    }

    fn choice(&mut self, ui: &mut egui::Ui, field: FieldId, options: &[(&str, &str)]) {
        let label = self.label(field);
        let focus = self.take_focus(field);
        let error = self.editor.draft.error(field);
        let value = self.editor.draft.value_mut().text_mut(field);
        radios(ui, label, value, options, focus, self.texts);
        if let Some(reason) = error {
            form::validation(ui, reason, self.texts);
        }
    }

    fn channels(&mut self, ui: &mut egui::Ui, field: FieldId, list: Channels) {
        let name = self.label(field);
        let texts = self.texts;
        ui.strong(name);
        let focus = self.take_focus(field);
        let count = self.editor.draft.value().channels(list).len();
        let mut chosen = None;
        for index in 0..count {
            let number = (index + 1).to_string();
            let args = [("field", name), ("n", number.as_str())];
            let channel = &mut self.editor.draft.value_mut().channels_mut(list)[index];
            ui.push_id((field.code(), index), |ui| {
                let plain = |label| Field {
                    label,
                    required: false,
                    error: None,
                    focus: false,
                };
                let value = texts.tr_args("clients.channel.value", &args);
                let state = Field {
                    focus: focus && index == 0,
                    ..plain(&value)
                };
                form::text(ui, state, &mut channel.value, texts);
                let label = texts.tr_args("clients.channel.label", &args);
                form::text(ui, plain(&label), &mut channel.label, texts);
                ui.horizontal_wrapped(|ui| {
                    let primary = texts.tr_args("clients.channel.primary", &args);
                    if ui.radio(channel.primary, primary).clicked() {
                        chosen = Some(Intent::SetPrimary(list, index));
                    }
                    let remove = texts.tr_args("clients.channel.remove", &args);
                    if ui.button(remove).clicked() {
                        chosen = Some(Intent::RemoveChannel(list, index));
                    }
                });
            });
        }
        let add = match list {
            Channels::Email => "clients.action.add_email",
            Channels::Phone => "clients.action.add_phone",
        };
        if ui.button(texts.tr(add)).clicked() {
            chosen = Some(Intent::AddChannel(list));
        }
        if let Some(reason) = self.editor.draft.error(field) {
            form::validation(ui, reason, texts);
        }
        let value = self.editor.draft.value_mut();
        match chosen {
            Some(Intent::SetPrimary(list, index)) => value.set_primary(list, index),
            Some(Intent::RemoveChannel(list, index)) => value.remove_channel(list, index),
            Some(Intent::AddChannel(list)) => value.add_channel(list),
            _ => {}
        }
        // The refusal of a list without a primary has no field of its own.
        let unmarked = !value.channels(list).is_empty()
            && !value.channels(list).iter().any(|channel| channel.primary);
        let refused = BackendError::Rule(RuleViolation::PrimaryChannelRequired);
        if unmarked && self.editor.draft.failure() == Some(refused) {
            failure_line(ui, Failure::from(refused), texts);
        }
    }

    fn client(&mut self, ui: &mut egui::Ui, intents: &mut Vec<Intent>) {
        use FieldId as F;
        let currency = self.editor.draft.value().text(F::ClientCurrency).to_owned();
        let identity = |sheet: &mut Self, ui: &mut egui::Ui, intents: &mut Vec<Intent>| {
            if sheet.editor.target.is_new() {
                sheet.choice(ui, F::ClientKind, &KINDS);
            }
            sheet.texts_of(ui, &[F::ClientName, F::ClientCompany, F::ClientSalutation]);
            sheet.input(ui, F::ClientAddress, form::multiline);
            sheet.texts_of(
                ui,
                &[
                    F::ClientCountry,
                    F::ClientVatId,
                    F::ClientTaxCode,
                    F::ClientWebsite,
                ],
            );
            sheet.input(ui, F::ClientApplicationInfo, form::multiline);
            sheet.channels(ui, F::ClientEmails, Channels::Email);
            sheet.channels(ui, F::ClientPhones, Channels::Phone);
            if !sheet.editor.target.is_new() {
                sheet.pm_contact(ui, intents);
            }
        };
        let business = |sheet: &mut Self, ui: &mut egui::Ui| {
            sheet.input(ui, F::ClientCurrency, form::text);
            sheet.choice(ui, F::ClientLocale, &LOCALES);
            let days = sheet.texts.tr("clients.unit.days");
            sheet.amount(ui, F::ClientPaymentTerms, days);
            sheet.amount(ui, F::ClientMinimumFee, &currency);
            let scope = sheet.texts.tr("clients.fee_scope");
            let value = &mut sheet.editor.draft.value_mut().fee_scope;
            radios(ui, scope, value, &SCOPES, false, sheet.texts);
            sheet.amount(ui, F::ClientInvoiceThreshold, &currency);
            sheet.choice(ui, F::ClientInvoicePeriod, &PERIODS);
            sheet.input(ui, F::ClientCategories, form::multiline);
            ui.weak(sheet.texts.tr("clients.categories.hint"));
            sheet.input(ui, F::ClientNotes, form::multiline);
        };
        if ui.available_width() >= crate::widgets::metrics::TWO_COLUMNS {
            ui.columns(2, |columns| {
                identity(self, &mut columns[0], intents);
                business(self, &mut columns[1]);
            });
        } else {
            identity(self, ui, intents);
            business(self, ui);
        }
    }

    fn pm_contact(&mut self, ui: &mut egui::Ui, intents: &mut Vec<Intent>) {
        let field = FieldId::ClientPmContact;
        let id = self.editor.draft.value().text(field);
        let name = match &self.editor.pm_name {
            Some(name) => name.as_str(),
            None if id.is_empty() => self.texts.tr("clients.value.none"),
            None => id,
        };
        form::read_only(ui, self.label(field), name);
        ui.horizontal_wrapped(|ui| {
            if ui
                .button(self.texts.tr("clients.action.choose_pm"))
                .clicked()
            {
                intents.push(Intent::ChoosePm);
            }
            let chosen = !id.is_empty();
            if action(ui, chosen, self.texts.tr("clients.action.clear_pm")) {
                intents.push(Intent::ClearPm);
            }
        });
        if let Some(reason) = self.editor.draft.error(field) {
            form::validation(ui, reason, self.texts);
        }
    }

    /// The client is the open one: a contact never moves to another.
    fn scope(&self, ui: &mut egui::Ui, field: FieldId) {
        if let Some(client) = self.record.and_then(|record| record.client.value()) {
            let shown = format!("{} · {}", client.code, client.name);
            form::read_only(ui, self.label(field), &shown);
        }
    }

    fn contact(&mut self, ui: &mut egui::Ui) {
        use FieldId as F;
        self.scope(ui, F::ContactClient);
        self.texts_of(ui, &[F::ContactSalutation, F::ContactName, F::ContactRole]);
        self.channels(ui, F::ContactEmails, Channels::Email);
        self.channels(ui, F::ContactPhones, Channels::Phone);
        self.input(ui, F::ContactNotes, form::multiline);
    }

    fn history(&mut self, ui: &mut egui::Ui) {
        use FieldId as F;
        self.scope(ui, F::HistoryClient);
        let new = self.editor.target.is_new();
        let follow_up = self.editor.draft.value().text(F::HistoryKind) == "follow_up";
        if new {
            self.choice(ui, F::HistoryKind, &HISTORY_KINDS);
        }
        self.input(ui, F::HistoryOccurredOn, form::date);
        if follow_up {
            self.input(ui, F::HistoryDueOn, form::date);
        }
        if follow_up && !new {
            let label = self.label(F::HistoryDone);
            let value = self.editor.draft.value_mut().text_mut(F::HistoryDone);
            let mut done = value == DONE;
            if ui.checkbox(&mut done, label).changed() {
                *value = if done { DONE } else { "" }.to_owned();
            }
        }
        self.input(ui, F::HistoryText, form::multiline);
    }

    /// A value of the comparison in words.
    fn shown(&self, form: &Form, field: FieldId) -> String {
        let text = form.text(field);
        let options: &[(&str, &str)] = match field {
            FieldId::ClientKind => &KINDS,
            FieldId::ClientLocale => &LOCALES,
            FieldId::ClientInvoicePeriod => &PERIODS,
            FieldId::HistoryKind => &HISTORY_KINDS,
            FieldId::ClientPmContact => {
                let record = self.record.into_iter();
                let mut contacts = record.flat_map(|record| record.contacts.rows());
                let found = contacts.find(|contact| contact.id.0.to_string() == text);
                return found.map_or_else(|| text.to_owned(), |contact| contact.name.clone());
            }
            FieldId::ClientMinimumFee if !text.is_empty() => {
                let scope = SCOPES.iter().find(|(code, _)| *code == form.fee_scope);
                let scope = scope.map_or("", |(_, name)| self.texts.tr(name));
                return format!("{text} {scope}");
            }
            _ => return form.summary(field),
        };
        let found = options.iter().find(|(code, _)| *code == text);
        found.map_or_else(
            || text.to_owned(),
            |(_, name)| self.texts.tr(name).to_owned(),
        )
    }

    fn conflict(&mut self, ui: &mut egui::Ui, intents: &mut Vec<Intent>) {
        let Some(conflict) = &self.editor.conflict else {
            return;
        };
        let Some((current, _)) = &conflict.current else {
            match conflict.failure {
                Some(failure) => failure_line(ui, failure, self.texts),
                None => {
                    ui.spinner();
                }
            }
            return;
        };
        let draft = self.editor.draft.value();
        let differences: Vec<Difference> = self
            .editor
            .differing()
            .into_iter()
            .map(|field| {
                Difference::new(
                    self.label(field),
                    self.shown(draft, field),
                    self.shown(current, field),
                )
            })
            .collect();
        let resolution = conflict::show(ui, &differences, self.texts);
        intents.extend(resolution.map(Intent::Resolve));
    }
}

fn field_name(field: FieldId, texts: &'static Catalog) -> &'static str {
    // An unknown context would be returned as it is, borrowed from here.
    match field {
        FieldId::ClientKind => texts.tr("field.client.kind"),
        FieldId::ClientName => texts.tr("field.client.name"),
        FieldId::ClientCompany => texts.tr("field.client.company"),
        FieldId::ClientSalutation => texts.tr("field.client.salutation"),
        FieldId::ClientAddress => texts.tr("field.client.address"),
        FieldId::ClientCountry => texts.tr("field.client.country"),
        FieldId::ClientWebsite => texts.tr("field.client.website"),
        FieldId::ClientApplicationInfo => texts.tr("field.client.application_info"),
        FieldId::ClientVatId => texts.tr("field.client.vat_id"),
        FieldId::ClientTaxCode => texts.tr("field.client.tax_code"),
        FieldId::ClientCategories => texts.tr("field.client.categories"),
        FieldId::ClientNotes => texts.tr("field.client.notes"),
        FieldId::ClientLocale => texts.tr("field.client.locale"),
        FieldId::ClientEmails => texts.tr("field.client.emails"),
        FieldId::ClientPhones => texts.tr("field.client.phones"),
        FieldId::ClientPmContact => texts.tr("field.client.pm_contact"),
        FieldId::ClientCurrency => texts.tr("field.client.currency"),
        FieldId::ClientMinimumFee => texts.tr("field.client.minimum_fee"),
        FieldId::ClientInvoiceThreshold => texts.tr("field.client.invoice_threshold"),
        FieldId::ClientInvoicePeriod => texts.tr("field.client.invoice_period"),
        FieldId::ClientPaymentTerms => texts.tr("field.client.payment_terms"),
        FieldId::ContactClient => texts.tr("field.contact.client"),
        FieldId::ContactSalutation => texts.tr("field.contact.salutation"),
        FieldId::ContactName => texts.tr("field.contact.name"),
        FieldId::ContactRole => texts.tr("field.contact.role"),
        FieldId::ContactNotes => texts.tr("field.contact.notes"),
        FieldId::ContactEmails => texts.tr("field.contact.emails"),
        FieldId::ContactPhones => texts.tr("field.contact.phones"),
        FieldId::HistoryClient => texts.tr("field.history.client"),
        FieldId::HistoryKind => texts.tr("field.history.kind"),
        FieldId::HistoryOccurredOn => texts.tr("field.history.occurred_on"),
        FieldId::HistoryText => texts.tr("field.history.text"),
        FieldId::HistoryDueOn => texts.tr("field.history.due_on"),
        FieldId::HistoryDone => texts.tr("field.history.done"),
        _ => "",
    }
}

/// A finite choice (C18) as radio buttons whose names hold option and group (C16).
fn radios(
    ui: &mut egui::Ui,
    group: &str,
    value: &mut String,
    options: &[(&str, &str)],
    focus: bool,
    texts: &'static Catalog,
) {
    form::caption(ui, group);
    ui.horizontal_wrapped(|ui| {
        for (index, &(code, name)) in options.iter().enumerate() {
            // A blank entry also stands for the first scope.
            let selected = value == code || (value.is_empty() && index == 0);
            let response = form::radio(ui, selected, texts.tr(name), group, texts);
            if focus && index == 0 {
                response.request_focus();
            }
            if response.clicked() {
                *value = code.to_owned();
            }
        }
    });
}

fn title(target: Target) -> &'static str {
    match target {
        Target::NewClient => "clients.form.new_client",
        Target::Client { .. } => "clients.form.edit_client",
        Target::NewContact { .. } => "clients.form.new_contact",
        Target::Contact { .. } => "clients.form.edit_contact",
        Target::NewEntry { .. } => "clients.form.new_entry",
        Target::Entry { .. } => "clients.form.edit_entry",
    }
}

pub fn show(
    ui: &mut egui::Ui,
    model: &mut Model,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(editor) = &mut model.editor else {
        return;
    };
    let mut sheet = Sheet {
        editor,
        record: model.record.as_ref(),
        texts,
    };
    let target = sheet.editor.target;
    let dirty = sheet.editor.is_dirty();
    let saving = sheet.editor.draft.is_saving();
    let body = |ui: &mut egui::Ui| {
        ui.strong(texts.tr(title(target)));
        sheet.conflict(ui, intents);
        let draft = &sheet.editor.draft;
        form::error_summary(ui, draft.errors(), texts);
        // Field refusals are shown beside their fields.
        if let Some(error) = draft.failure()
            && !matches!(error, BackendError::Validation(_))
        {
            failure_line(ui, Failure::from(error), texts);
        }
        match target {
            Target::NewClient | Target::Client { .. } => sheet.client(ui, intents),
            Target::NewContact { .. } | Target::Contact { .. } => sheet.contact(ui),
            Target::NewEntry { .. } | Target::Entry { .. } => sheet.history(ui),
        }
    };
    let bar = |ui: &mut egui::Ui| form::commit_bar(ui, dirty, saving, texts);
    let id = egui::Id::new("clients-editor");
    let ((), commit) = form::editor(ui, id, body, bar);
    let chosen = commit.map(|commit| match commit {
        Commit::Save => Intent::Save,
        Commit::Cancel => Intent::Cancel,
    });
    intents.extend(chosen);
}
