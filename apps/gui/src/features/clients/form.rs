//! The text of one edited client, contact or history entry, and the requests it
//! becomes. Entries stay as typed; the backend validates their meaning.

use std::collections::HashMap;

use wl_backend_api::{
    Amount, ChannelInput, ClientId, ClientPatch, ClientView, Coded, ContactId, ContactPatch,
    ContactView, FieldError, FieldId, FieldReason, HistoryEntryView, HistoryKind, HistoryPatch,
    InvoicePeriod, Language, Locale, MinimumFee, MinimumFeeScope, NewClient, NewContact,
    NewHistoryEntry, PartyKind, Patch, RecordId,
    input::{ForLanguage, RegionalFormat, format_date, format_decimal},
};

use crate::forms::input::Input;

/// The fields of each form, in reading order.
pub const CLIENT_FIELDS: [FieldId; 21] = [
    FieldId::ClientKind,
    FieldId::ClientName,
    FieldId::ClientCompany,
    FieldId::ClientSalutation,
    FieldId::ClientAddress,
    FieldId::ClientCountry,
    FieldId::ClientVatId,
    FieldId::ClientTaxCode,
    FieldId::ClientWebsite,
    FieldId::ClientApplicationInfo,
    FieldId::ClientEmails,
    FieldId::ClientPhones,
    FieldId::ClientPmContact,
    FieldId::ClientCurrency,
    FieldId::ClientLocale,
    FieldId::ClientPaymentTerms,
    FieldId::ClientMinimumFee,
    FieldId::ClientInvoiceThreshold,
    FieldId::ClientInvoicePeriod,
    FieldId::ClientCategories,
    FieldId::ClientNotes,
];
pub const CONTACT_FIELDS: [FieldId; 6] = [
    FieldId::ContactSalutation,
    FieldId::ContactName,
    FieldId::ContactRole,
    FieldId::ContactEmails,
    FieldId::ContactPhones,
    FieldId::ContactNotes,
];
pub const HISTORY_FIELDS: [FieldId; 5] = [
    FieldId::HistoryKind,
    FieldId::HistoryOccurredOn,
    FieldId::HistoryDueOn,
    FieldId::HistoryDone,
    FieldId::HistoryText,
];

/// The value of a ticked [`FieldId::HistoryDone`].
pub const DONE: &str = "true";

/// Which list of a form a channel belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Channels {
    Email,
    Phone,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Channel {
    pub value: String,
    pub label: String,
    pub primary: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Form {
    texts: HashMap<FieldId, String>,
    /// What the minimum fee applies to; blank means the job.
    pub fee_scope: String,
    pub emails: Vec<Channel>,
    pub phones: Vec<Channel>,
}

impl Form {
    pub fn text(&self, field: FieldId) -> &str {
        self.texts.get(&field).map_or("", String::as_str)
    }

    pub fn text_mut(&mut self, field: FieldId) -> &mut String {
        self.texts.entry(field).or_default()
    }

    pub fn channels(&self, list: Channels) -> &[Channel] {
        match list {
            Channels::Email => &self.emails,
            Channels::Phone => &self.phones,
        }
    }

    pub fn channels_mut(&mut self, list: Channels) -> &mut Vec<Channel> {
        match list {
            Channels::Email => &mut self.emails,
            Channels::Phone => &mut self.phones,
        }
    }

    /// The first channel of a list is its primary one.
    pub fn add_channel(&mut self, list: Channels) {
        let channels = self.channels_mut(list);
        let primary = channels.is_empty();
        channels.push(Channel {
            primary,
            ..Channel::default()
        });
    }

    pub fn set_primary(&mut self, list: Channels, chosen: usize) {
        for (index, channel) in self.channels_mut(list).iter_mut().enumerate() {
            channel.primary = index == chosen;
        }
    }

    pub fn remove_channel(&mut self, list: Channels, index: usize) {
        let channels = self.channels_mut(list);
        if index < channels.len() {
            channels.remove(index);
        }
    }

    fn channel_list(field: FieldId) -> Option<Channels> {
        match field {
            FieldId::ClientEmails | FieldId::ContactEmails => Some(Channels::Email),
            FieldId::ClientPhones | FieldId::ContactPhones => Some(Channels::Phone),
            _ => None,
        }
    }

    /// Whether this field reads the same in both forms.
    pub fn same(&self, other: &Self, field: FieldId) -> bool {
        match Self::channel_list(field) {
            Some(list) => self.channels(list) == other.channels(list),
            None => {
                self.text(field) == other.text(field)
                    && (field != FieldId::ClientMinimumFee || self.fee_scope == other.fee_scope)
            }
        }
    }

    pub fn copy(&mut self, from: &Self, field: FieldId) {
        match Self::channel_list(field) {
            Some(list) => *self.channels_mut(list) = from.channels(list).to_vec(),
            None => {
                *self.text_mut(field) = from.text(field).to_owned();
                if field == FieldId::ClientMinimumFee {
                    self.fee_scope.clone_from(&from.fee_scope);
                }
            }
        }
    }

    /// One line that shows the field in a comparison.
    pub fn summary(&self, field: FieldId) -> String {
        match Self::channel_list(field) {
            Some(list) => {
                let shown = |c: &Channel| {
                    let mark = if c.primary { "★ " } else { "" };
                    format!("{mark}{} {}", c.value, c.label).trim().to_owned()
                };
                let channels: Vec<String> = self.channels(list).iter().map(shown).collect();
                channels.join("; ")
            }
            None => self.text(field).to_owned(),
        }
    }

    pub fn client(view: &ClientView, language: Language) -> Self {
        let format = RegionalFormat::for_language(language);
        let amount = |amount: &Amount| localized(format, &amount.amount);
        let mut form = Self::default();
        let optional = [
            (FieldId::ClientCompany, &view.company),
            (FieldId::ClientSalutation, &view.salutation),
            (FieldId::ClientAddress, &view.address),
            (FieldId::ClientCountry, &view.country),
            (FieldId::ClientWebsite, &view.website),
            (FieldId::ClientApplicationInfo, &view.application_info),
            (FieldId::ClientVatId, &view.vat_id),
            (FieldId::ClientTaxCode, &view.tax_code),
            (FieldId::ClientNotes, &view.notes),
        ];
        for (field, value) in optional {
            form.set(field, value.clone());
        }
        form.set(FieldId::ClientKind, Some(view.kind.code.clone()));
        form.set(FieldId::ClientName, Some(view.name.clone()));
        form.set(FieldId::ClientCurrency, Some(view.currency.clone()));
        form.set(FieldId::ClientCategories, Some(view.categories.join("\n")));
        form.set(FieldId::ClientLocale, code(&view.locale));
        form.set(FieldId::ClientInvoicePeriod, code(&view.invoice_period));
        let terms = view.payment_terms_days.map(|days| days.to_string());
        form.set(FieldId::ClientPaymentTerms, terms);
        let pm = view.pm_contact.map(|contact| contact.0.to_string());
        form.set(FieldId::ClientPmContact, pm);
        let fee = view.minimum_fee.as_ref();
        form.set(
            FieldId::ClientMinimumFee,
            fee.map(|fee| amount(&fee.amount)),
        );
        form.fee_scope = fee.map(|fee| fee.scope.code.clone()).unwrap_or_default();
        let threshold = view.invoice_threshold.as_ref().map(amount);
        form.set(FieldId::ClientInvoiceThreshold, threshold);
        form.emails = channels(&view.emails);
        form.phones = channels(&view.phones);
        form
    }

    pub fn contact(view: &ContactView) -> Self {
        let mut form = Self::default();
        form.set(FieldId::ContactSalutation, view.salutation.clone());
        form.set(FieldId::ContactName, Some(view.name.clone()));
        form.set(FieldId::ContactRole, view.role.clone());
        form.set(FieldId::ContactNotes, view.notes.clone());
        form.emails = channels(&view.emails);
        form.phones = channels(&view.phones);
        form
    }

    pub fn history(view: &HistoryEntryView, language: Language) -> Self {
        let format = RegionalFormat::for_language(language);
        let mut form = Self::default();
        form.set(FieldId::HistoryKind, Some(view.kind.code.clone()));
        let occurred = format_date(format, view.occurred_on);
        form.set(FieldId::HistoryOccurredOn, Some(occurred));
        let due = view.due_on.map(|date| format_date(format, date));
        form.set(FieldId::HistoryDueOn, due);
        form.set(FieldId::HistoryDone, view.done_at.map(|_| DONE.to_owned()));
        form.set(FieldId::HistoryText, Some(view.text.clone()));
        form
    }

    pub fn with(mut self, field: FieldId, value: &str) -> Self {
        self.set(field, Some(value.to_owned()));
        self
    }

    fn set(&mut self, field: FieldId, value: Option<String>) {
        match value {
            Some(value) if !value.is_empty() => {
                self.texts.insert(field, value);
            }
            _ => {
                self.texts.remove(&field);
            }
        }
    }

    /// Typed text that was erased is the same as text never typed.
    pub fn is_same_as(&self, other: &Self, fields: &[FieldId]) -> bool {
        fields.iter().all(|&field| self.same(other, field))
    }

    fn optional(&self, field: FieldId) -> Option<String> {
        let text = self.text(field);
        (!text.is_empty()).then(|| text.to_owned())
    }

    /// Keep for an untouched field, clear for an erased one.
    fn patch(&self, saved: &Self, field: FieldId) -> Patch<String> {
        if self.same(saved, field) {
            return Patch::Keep;
        }
        self.optional(field).map_or(Patch::Clear, Patch::Set)
    }

    fn changed(&self, saved: &Self, field: FieldId) -> Option<String> {
        (!self.same(saved, field)).then(|| self.text(field).to_owned())
    }

    fn changed_channels(&self, saved: &Self, list: Channels) -> Option<Vec<ChannelInput>> {
        (self.channels(list) != saved.channels(list)).then(|| inputs(self.channels(list)))
    }

    fn categories(&self) -> Vec<String> {
        let lines = self.text(FieldId::ClientCategories).lines().map(str::trim);
        let lines = lines.filter(|line| !line.is_empty());
        lines.map(str::to_owned).collect()
    }

    pub fn new_client(&self, language: Language) -> Result<NewClient, Vec<FieldError>> {
        let mut input = Input::new(language);
        let mut money = Money::read(self, &mut input);
        let new = NewClient {
            kind: party_kind(self.text(FieldId::ClientKind)),
            name: self.text(FieldId::ClientName).to_owned(),
            company: self.optional(FieldId::ClientCompany),
            salutation: self.optional(FieldId::ClientSalutation),
            address: self.optional(FieldId::ClientAddress),
            country: self.optional(FieldId::ClientCountry),
            website: self.optional(FieldId::ClientWebsite),
            application_info: self.optional(FieldId::ClientApplicationInfo),
            vat_id: self.optional(FieldId::ClientVatId),
            tax_code: self.optional(FieldId::ClientTaxCode),
            categories: self.categories(),
            notes: self.optional(FieldId::ClientNotes),
            locale: locale(self.text(FieldId::ClientLocale)),
            emails: inputs(&self.emails),
            phones: inputs(&self.phones),
            currency: self.optional(FieldId::ClientCurrency),
            minimum_fee: money.fee.take(),
            invoice_threshold: money.threshold.take(),
            invoice_period: invoice_period(self.text(FieldId::ClientInvoicePeriod)),
            payment_terms_days: money.terms,
        };
        money.finish(input, new)
    }

    pub fn client_patch(
        &self,
        saved: &Self,
        language: Language,
    ) -> Result<ClientPatch, Vec<FieldError>> {
        let mut input = Input::new(language);
        let mut money = Money::read(self, &mut input);
        let changed = |field| !self.same(saved, field);
        let patch = ClientPatch {
            name: self.changed(saved, FieldId::ClientName),
            company: self.patch(saved, FieldId::ClientCompany),
            salutation: self.patch(saved, FieldId::ClientSalutation),
            address: self.patch(saved, FieldId::ClientAddress),
            country: self.patch(saved, FieldId::ClientCountry),
            website: self.patch(saved, FieldId::ClientWebsite),
            application_info: self.patch(saved, FieldId::ClientApplicationInfo),
            vat_id: self.patch(saved, FieldId::ClientVatId),
            tax_code: self.patch(saved, FieldId::ClientTaxCode),
            categories: changed(FieldId::ClientCategories).then(|| self.categories()),
            notes: self.patch(saved, FieldId::ClientNotes),
            locale: keep_or(changed(FieldId::ClientLocale), || {
                locale(self.text(FieldId::ClientLocale))
            }),
            emails: self.changed_channels(saved, Channels::Email),
            phones: self.changed_channels(saved, Channels::Phone),
            pm_contact: keep_or(changed(FieldId::ClientPmContact), || {
                contact_id(self.text(FieldId::ClientPmContact))
            }),
            currency: self.changed(saved, FieldId::ClientCurrency),
            minimum_fee: keep_or(changed(FieldId::ClientMinimumFee), || money.fee.take()),
            invoice_threshold: keep_or(changed(FieldId::ClientInvoiceThreshold), || {
                money.threshold.take()
            }),
            invoice_period: keep_or(changed(FieldId::ClientInvoicePeriod), || {
                invoice_period(self.text(FieldId::ClientInvoicePeriod))
            }),
            payment_terms_days: keep_or(changed(FieldId::ClientPaymentTerms), || money.terms),
        };
        money.finish(input, patch)
    }

    pub fn new_contact(&self, client: ClientId) -> NewContact {
        NewContact {
            client,
            salutation: self.optional(FieldId::ContactSalutation),
            name: self.text(FieldId::ContactName).to_owned(),
            role: self.optional(FieldId::ContactRole),
            notes: self.optional(FieldId::ContactNotes),
            emails: inputs(&self.emails),
            phones: inputs(&self.phones),
        }
    }

    pub fn contact_patch(&self, saved: &Self) -> ContactPatch {
        ContactPatch {
            salutation: self.patch(saved, FieldId::ContactSalutation),
            name: self.changed(saved, FieldId::ContactName),
            role: self.patch(saved, FieldId::ContactRole),
            notes: self.patch(saved, FieldId::ContactNotes),
            emails: self.changed_channels(saved, Channels::Email),
            phones: self.changed_channels(saved, Channels::Phone),
        }
    }

    pub fn new_history(
        &self,
        client: ClientId,
        language: Language,
    ) -> Result<NewHistoryEntry, Vec<FieldError>> {
        let mut input = Input::new(language);
        let occurred = input.date(
            FieldId::HistoryOccurredOn,
            self.text(FieldId::HistoryOccurredOn),
        );
        let due_on = input.date(FieldId::HistoryDueOn, self.text(FieldId::HistoryDueOn));
        let mut errors = input.finish(()).err().unwrap_or_default();
        require_date(self, &mut errors);
        match occurred {
            Some(occurred_on) if errors.is_empty() => Ok(NewHistoryEntry {
                client,
                kind: history_kind(self.text(FieldId::HistoryKind)),
                occurred_on,
                text: self.text(FieldId::HistoryText).to_owned(),
                due_on,
            }),
            _ => Err(errors),
        }
    }

    pub fn history_patch(
        &self,
        saved: &Self,
        language: Language,
    ) -> Result<HistoryPatch, Vec<FieldError>> {
        let mut input = Input::new(language);
        let occurred = input.date(
            FieldId::HistoryOccurredOn,
            self.text(FieldId::HistoryOccurredOn),
        );
        let due = input.date(FieldId::HistoryDueOn, self.text(FieldId::HistoryDueOn));
        let changed = |field| !self.same(saved, field);
        let patch = HistoryPatch {
            occurred_on: occurred.filter(|_| changed(FieldId::HistoryOccurredOn)),
            text: self.changed(saved, FieldId::HistoryText),
            due_on: keep_or(changed(FieldId::HistoryDueOn), || due),
            done: changed(FieldId::HistoryDone).then(|| self.text(FieldId::HistoryDone) == DONE),
        };
        let mut errors = input.finish(()).err().unwrap_or_default();
        require_date(self, &mut errors);
        if errors.is_empty() {
            Ok(patch)
        } else {
            Err(errors)
        }
    }
}

/// A history entry cannot be sent without its date.
fn require_date(form: &Form, errors: &mut Vec<FieldError>) {
    if form.text(FieldId::HistoryOccurredOn).trim().is_empty() {
        errors.push(FieldError {
            field: FieldId::HistoryOccurredOn,
            reason: FieldReason::Required,
        });
    }
}

/// The entries of a client that are numbers.
struct Money {
    fee: Option<MinimumFee>,
    threshold: Option<Amount>,
    terms: Option<u16>,
    errors: Vec<FieldError>,
}

impl Money {
    fn read(form: &Form, input: &mut Input) -> Self {
        let currency = form.text(FieldId::ClientCurrency);
        let mut amount = |field| {
            let amount = input.decimal(field, form.text(field))?;
            Some(Amount {
                currency: currency.to_owned(),
                amount,
            })
        };
        let fee = amount(FieldId::ClientMinimumFee).map(|amount| MinimumFee {
            amount,
            scope: fee_scope(&form.fee_scope),
        });
        let threshold = amount(FieldId::ClientInvoiceThreshold);
        let days = form.text(FieldId::ClientPaymentTerms).trim();
        let terms = days.parse::<u16>().ok();
        let malformed = (!days.is_empty() && terms.is_none()).then_some(FieldError {
            field: FieldId::ClientPaymentTerms,
            reason: FieldReason::Malformed,
        });
        Self {
            fee,
            threshold,
            terms,
            errors: malformed.into_iter().collect(),
        }
    }

    fn finish<R>(self, input: Input, request: R) -> Result<R, Vec<FieldError>> {
        let mut errors = input.finish(()).err().unwrap_or_default();
        errors.extend(self.errors);
        if errors.is_empty() {
            Ok(request)
        } else {
            Err(errors)
        }
    }
}

fn keep_or<T>(changed: bool, value: impl FnOnce() -> Option<T>) -> Patch<T> {
    if !changed {
        return Patch::Keep;
    }
    value().map_or(Patch::Clear, Patch::Set)
}

fn code<T>(coded: &Option<Coded<T>>) -> Option<String> {
    coded.as_ref().map(|coded| coded.code.clone())
}

/// A stored amount in the format it is typed in.
pub fn localized(format: RegionalFormat, canonical: &str) -> String {
    format_decimal(format, canonical).unwrap_or_else(|_| canonical.to_owned())
}

fn channels(stored: &[ChannelInput]) -> Vec<Channel> {
    let channel = |input: &ChannelInput| Channel {
        value: input.value.clone(),
        label: input.label.clone().unwrap_or_default(),
        primary: input.primary,
    };
    stored.iter().map(channel).collect()
}

fn inputs(channels: &[Channel]) -> Vec<ChannelInput> {
    let input = |channel: &Channel| ChannelInput {
        value: channel.value.clone(),
        label: (!channel.label.is_empty()).then(|| channel.label.clone()),
        primary: channel.primary,
    };
    channels.iter().map(input).collect()
}

fn contact_id(text: &str) -> Option<ContactId> {
    RecordId::parse(text).ok().map(ContactId)
}

// The choices offer only known codes; an unknown stored one is never sent back
// because an unchanged field is kept.
fn party_kind(code: &str) -> PartyKind {
    if code == "prospect" {
        PartyKind::Prospect
    } else {
        PartyKind::Client
    }
}

fn history_kind(code: &str) -> HistoryKind {
    if code == "follow_up" {
        HistoryKind::FollowUp
    } else {
        HistoryKind::Note
    }
}

fn fee_scope(code: &str) -> MinimumFeeScope {
    if code == "invoice" {
        MinimumFeeScope::Invoice
    } else {
        MinimumFeeScope::Job
    }
}

fn locale(code: &str) -> Option<Locale> {
    match code {
        "it" => Some(Locale::It),
        "en" => Some(Locale::En),
        _ => None,
    }
}

fn invoice_period(code: &str) -> Option<InvoicePeriod> {
    match code {
        "monthly" => Some(InvoicePeriod::Monthly),
        "quarterly" => Some(InvoicePeriod::Quarterly),
        "yearly" => Some(InvoicePeriod::Yearly),
        _ => None,
    }
}
