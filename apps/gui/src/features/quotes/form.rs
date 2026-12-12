//! The quote draft (V16, V61) and the draft of one of its items (V17, V62).
//! Items live in the quote draft until the quote is saved.

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    CivilDate, ClientId, Coded, ContactId, FieldError, FieldId, FieldReason, ItemPricing, Language,
    NewQuote, OpenQuoteStatus, Patch, PriceSource, PricingMode, PricingView, QuoteItemId,
    QuoteItemInput, QuoteItemView, QuotePatch, QuoteStatus, ServiceGroupId, ServiceId,
    UnitRatioView,
};

use super::worker::{Record, Write};
use crate::features::catalog::editing::{Form, Target, refused};
use crate::forms::input::Input;
use crate::forms::pricing_editor::{PricingForm, Refused, localized};

/// The stored price of an item and the inputs that stand for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredPrice {
    pub view: PricingView,
    form: PricingForm,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ItemForm {
    /// Absent for a new item.
    pub id: Option<QuoteItemId>,
    pub name: String,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    pub pricing: PricingForm,
    /// The owner asked to replace the stored price.
    pub reprice: bool,
    pub notes: String,
    pub saved: Option<Box<StoredPrice>>,
}

/// A stored price this version does not reprice on its own.
pub fn needs_review(pricing: &PricingView) -> bool {
    pricing.mode.value.is_none()
        || pricing.mode.needs_review
        || pricing.price_source.needs_review
        || matches!(pricing.price_source.value, None | Some(PriceSource::Legacy))
}

/// The inputs that stand for a stored price, with its agreed rate.
fn pricing_form(view: &PricingView, ratios: &[UnitRatioView], language: Language) -> PricingForm {
    let shown = |text: &str| localized(language, text);
    let mode = view.mode.value.unwrap_or(PricingMode::PerUnit);
    let unit = view.unit.as_ref().map(|unit| unit.id);
    let converted = view.conversion.as_ref().and_then(|conversion| {
        let found = ratios.iter().find(|ratio| {
            ratio.from == conversion.source_unit.id
                && Some(ratio.to) == unit
                && ratio.ratio == conversion.ratio
        })?;
        Some((found.id, shown(&conversion.source_quantity)))
    });
    let rate = match mode {
        PricingMode::PerUnit => view.rate.as_deref(),
        PricingMode::Flat => Some(view.rate.as_deref().unwrap_or(&view.total.amount)),
        PricingMode::Free => None,
    };
    let (ratio, source_quantity) =
        converted.map_or((None, String::new()), |(id, quantity)| (Some(id), quantity));
    PricingForm {
        mode,
        unit,
        quantity: shown(&view.quantity),
        ratio,
        source_quantity,
        manual: rate.is_some(),
        rate: rate.map(shown).unwrap_or_default(),
    }
}

/// Why an item cannot be kept in the draft.
#[derive(Debug, Default)]
pub struct ItemErrors {
    pub name: Option<FieldReason>,
    pub pricing: Vec<Refused>,
}

impl ItemForm {
    fn of(item: &QuoteItemView, ratios: &[UnitRatioView], language: Language) -> Self {
        let form = pricing_form(&item.pricing, ratios, language);
        Self {
            id: Some(item.id),
            name: item.name.clone(),
            service_group: item.service_group,
            service: item.service,
            pricing: form.clone(),
            reprice: false,
            notes: item.notes.clone().unwrap_or_default(),
            saved: Some(Box::new(StoredPrice {
                view: item.pricing.clone(),
                form,
            })),
        }
    }

    /// Whether the pricing inputs are what will be sent.
    pub fn prices(&self) -> bool {
        self.saved.is_none() || self.reprice
    }

    /// Whether the save computes a new price for this item.
    pub fn replaces_price(&self) -> bool {
        self.saved.as_ref().is_none_or(|saved| {
            self.reprice && (needs_review(&saved.view) || self.pricing != saved.form)
        })
    }

    /// What is missing or unreadable.
    pub fn check(&self, language: Language) -> Result<(), ItemErrors> {
        let name = self.name.trim().is_empty().then_some(FieldReason::Required);
        let pricing = if self.replaces_price() {
            self.pricing.pricing(language).err().unwrap_or_default()
        } else {
            Vec::new()
        };
        if name.is_none() && pricing.is_empty() {
            Ok(())
        } else {
            Err(ItemErrors { name, pricing })
        }
    }

    fn input(&self, language: Language) -> Result<QuoteItemInput, FieldError> {
        let pricing: Option<ItemPricing> = self
            .replaces_price()
            .then(|| self.pricing.pricing(language))
            .transpose()
            .map_err(|found| {
                let reason = found
                    .first()
                    .map_or(FieldReason::Malformed, |refused| refused.reason);
                refused(FieldId::QuoteItems, reason)
            })?;
        Ok(QuoteItemInput {
            id: self.id,
            name: self.name.clone(),
            service_group: self.service_group,
            service: self.service,
            pricing,
            notes: present(&self.notes),
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct QuoteForm {
    /// Fixed once the quote exists.
    pub client: Option<(ClientId, String)>,
    pub contact: Option<(ContactId, String)>,
    pub title: String,
    /// Typed only for a new quote; blank takes the currency of the client.
    pub currency: String,
    /// The open status; absent keeps a decided one.
    pub status: Option<OpenQuoteStatus>,
    pub requested_on: String,
    pub answered_on: String,
    pub notes: String,
    pub items: Vec<ItemForm>,
    /// The quote as it was read; `None` for a new one.
    pub saved: Option<Box<Saved>>,
}

/// What an edit is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub form: QuoteForm,
    pub status: Coded<QuoteStatus>,
    pub currency: String,
    /// The total of the backend for the stored items.
    pub total: String,
}

fn open_status(status: &Coded<QuoteStatus>) -> Option<OpenQuoteStatus> {
    match status.value.filter(|_| !status.needs_review)? {
        QuoteStatus::Unknown => Some(OpenQuoteStatus::Unknown),
        QuoteStatus::Received => Some(OpenQuoteStatus::Received),
        QuoteStatus::Corrected => Some(OpenQuoteStatus::Corrected),
        QuoteStatus::Accepted | QuoteStatus::Rejected => None,
    }
}

impl QuoteForm {
    /// The form of an existing quote.
    pub fn of(record: &Record, ratios: &[UnitRatioView], language: Language) -> Self {
        let quote = &record.quote;
        let format = RegionalFormat::for_language(language);
        let date = |on: Option<CivilDate>| on.map(|on| format_date(format, on)).unwrap_or_default();
        let contact_name = record.contact.clone().unwrap_or_default();
        let form = Self {
            client: Some((quote.client, record.client.clone())),
            contact: quote.contact.map(|id| (id, contact_name)),
            title: quote.title.clone(),
            currency: String::new(),
            status: open_status(&quote.status),
            requested_on: date(quote.requested_on),
            answered_on: date(quote.answered_on),
            notes: quote.notes.clone().unwrap_or_default(),
            items: quote
                .items
                .iter()
                .map(|item| ItemForm::of(item, ratios, language))
                .collect(),
            saved: None,
        };
        let saved = Saved {
            form: form.clone(),
            status: quote.status.clone(),
            currency: quote.currency.clone(),
            total: quote.total.amount.clone(),
        };
        Self {
            saved: Some(Box::new(saved)),
            ..form
        }
    }

    /// Items change only while the stored status is open.
    pub fn items_editable(&self) -> bool {
        self.saved
            .as_ref()
            .is_none_or(|saved| open_status(&saved.status).is_some())
    }

    /// The currency typed for a new quote.
    pub fn typed_currency(&self) -> Option<&str> {
        Some(self.currency.trim()).filter(|code| !code.is_empty())
    }

    fn require_title(&self, errors: &mut Vec<FieldError>) {
        if self.title.trim().is_empty() {
            errors.push(refused(FieldId::QuoteTitle, FieldReason::Required));
        }
    }

    fn inputs(&self, language: Language, errors: &mut Vec<FieldError>) -> Vec<QuoteItemInput> {
        let inputs = self.items.iter().map(|item| item.input(language));
        inputs
            .filter_map(|input| input.map_err(|error| errors.push(error)).ok())
            .collect()
    }

    fn create(&self, language: Language) -> Result<Write, Vec<FieldError>> {
        let mut errors = Vec::new();
        if self.client.is_none() {
            errors.push(refused(FieldId::QuoteClient, FieldReason::Required));
        }
        self.require_title(&mut errors);
        let mut input = Input::new(language);
        let requested_on = input.date(FieldId::QuoteRequestedOn, &self.requested_on);
        let answered_on = input.date(FieldId::QuoteAnsweredOn, &self.answered_on);
        if let Err(dates) = input.finish(()) {
            errors.extend(dates);
        }
        let items = self.inputs(language, &mut errors);
        let (Some((client, _)), true) = (&self.client, errors.is_empty()) else {
            return Err(errors);
        };
        Ok(Write::Create(Box::new(NewQuote {
            client: *client,
            contact: self.contact.as_ref().map(|(id, _)| *id),
            title: self.title.clone(),
            currency: self.typed_currency().map(str::to_owned),
            requested_on,
            answered_on,
            notes: present(&self.notes),
            items,
        })))
    }

    fn update(
        &self,
        saved: &Saved,
        target: Target,
        language: Language,
    ) -> Result<Write, Vec<FieldError>> {
        let old = &saved.form;
        let mut errors = Vec::new();
        self.require_title(&mut errors);
        let mut input = Input::new(language);
        let requested_on = date_patch(
            &mut input,
            FieldId::QuoteRequestedOn,
            &self.requested_on,
            &old.requested_on,
        );
        let answered_on = date_patch(
            &mut input,
            FieldId::QuoteAnsweredOn,
            &self.answered_on,
            &old.answered_on,
        );
        if let Err(dates) = input.finish(()) {
            errors.extend(dates);
        }
        let changed = self.items_editable() && self.items != old.items;
        let items = changed.then(|| self.inputs(language, &mut errors));
        if !errors.is_empty() {
            return Err(errors);
        }
        let contact = if self.contact == old.contact {
            Patch::Keep
        } else {
            let id = self.contact.as_ref().map(|(id, _)| *id);
            id.map_or(Patch::Clear, Patch::Set)
        };
        let notes = if self.notes == old.notes {
            Patch::Keep
        } else {
            present(&self.notes).map_or(Patch::Clear, Patch::Set)
        };
        let patch = QuotePatch {
            contact,
            title: (self.title != old.title).then(|| self.title.clone()),
            status: self.status.filter(|_| self.status != old.status),
            requested_on,
            answered_on,
            notes,
            items,
        };
        Ok(Write::Update(
            wl_backend_api::QuoteId(target.id),
            target.revision,
            Box::new(patch),
        ))
    }
}

/// A blank entry is absent; any other is sent exactly as typed.
fn present(text: &str) -> Option<String> {
    Some(text.to_owned()).filter(|text| !text.is_empty())
}

fn date_patch(input: &mut Input, field: FieldId, new: &str, old: &str) -> Patch<CivilDate> {
    if new == old {
        return Patch::Keep;
    }
    input.date(field, new).map_or(Patch::Clear, Patch::Set)
}

impl Form for QuoteForm {
    type Write = Write;

    fn write(&self, target: Option<Target>, language: Language) -> Result<Write, Vec<FieldError>> {
        match (&self.saved, target) {
            (Some(saved), Some(target)) => self.update(saved, target, language),
            _ => self.create(language),
        }
    }

    /// Saving a draft needs no confirmation; converting has its own review.
    fn confirms(_: &Write) -> bool {
        false
    }

    fn entries(&self) -> Vec<(FieldId, String)> {
        let contact = self.contact.as_ref().map(|(_, name)| name.clone());
        let status = self.status.map(|status| format!("{status:?}"));
        let items: Vec<_> = self
            .items
            .iter()
            .map(|item| format!("{} · {}", item.name, item.pricing.rate))
            .collect();
        vec![
            (FieldId::QuoteContact, contact.unwrap_or_default()),
            (FieldId::QuoteTitle, self.title.clone()),
            (FieldId::QuoteStatus, status.unwrap_or_default()),
            (FieldId::QuoteRequestedOn, self.requested_on.clone()),
            (FieldId::QuoteAnsweredOn, self.answered_on.clone()),
            (FieldId::QuoteNotes, self.notes.clone()),
            (FieldId::QuoteItems, items.join("; ")),
        ]
    }

    fn take(&mut self, current: &Self, field: FieldId) {
        match field {
            FieldId::QuoteContact => self.contact.clone_from(&current.contact),
            FieldId::QuoteTitle => self.title.clone_from(&current.title),
            FieldId::QuoteStatus => self.status = current.status,
            FieldId::QuoteRequestedOn => self.requested_on.clone_from(&current.requested_on),
            FieldId::QuoteAnsweredOn => self.answered_on.clone_from(&current.answered_on),
            FieldId::QuoteNotes => self.notes.clone_from(&current.notes),
            FieldId::QuoteItems => self.items.clone_from(&current.items),
            _ => {}
        }
    }
}
