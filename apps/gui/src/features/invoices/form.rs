//! What the owner types for a draft, an issue and a void, and how it is read.
//! The entries are kept as typed; the backend applies every rule.

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date};
use wl_backend_api::{
    CivilDate, ClientId, ComponentInput, ComponentKind, ComponentKindView, ComponentValue,
    FieldError, FieldId, FieldReason, IdempotencyKey, InvoiceDetail, InvoiceDraftPatch,
    IssueInvoice, JobId, Language, NewInvoiceDraft, Patch, RateInput, VoidDocument,
};

use crate::features::documents::Options;
use crate::forms::input::Input;
pub use crate::forms::key::new_key;
use crate::forms::pricing_editor::localized;

fn refused(field: FieldId, reason: FieldReason) -> FieldError {
    FieldError { field, reason }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComponentEntry {
    pub kind: ComponentKind,
    pub label: String,
    pub value: String,
    /// Read for discounts and markups only.
    pub percent: bool,
    /// Read for adjustments and expenses only.
    pub taxable: bool,
}

impl Default for ComponentEntry {
    fn default() -> Self {
        Self {
            kind: ComponentKind::Discount,
            label: String::new(),
            value: String::new(),
            percent: true,
            taxable: false,
        }
    }
}

impl ComponentEntry {
    /// Taxes are a percentage, adjustments and expenses a fixed amount.
    pub fn is_percent(&self) -> bool {
        match self.kind {
            ComponentKind::Tax => true,
            ComponentKind::Adjustment | ComponentKind::Expense => false,
            ComponentKind::Discount | ComponentKind::Markup => self.percent,
        }
    }

    /// Whether the entry takes something off the net amount.
    pub fn lowers_net(&self) -> bool {
        match self.kind {
            ComponentKind::Discount => true,
            ComponentKind::Adjustment => self.value.trim_start().starts_with('-'),
            _ => false,
        }
    }

    fn read(&self, input: &mut Input) -> Option<ComponentInput> {
        let value = input.decimal(FieldId::InvoiceComponents, &self.value)?;
        Some(ComponentInput {
            kind: self.kind,
            label: self.label.trim().to_owned(),
            value: if self.is_percent() {
                ComponentValue::Percent(value)
            } else {
                ComponentValue::Fixed(value)
            },
            taxable: matches!(
                self.kind,
                ComponentKind::Adjustment | ComponentKind::Expense
            ) && self.taxable,
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DraftForm {
    pub client: Option<ClientId>,
    pub currency: String,
    pub jobs: Vec<JobId>,
    pub components: Vec<ComponentEntry>,
    pub notes: String,
    pub due_on: String,
}

impl DraftForm {
    /// The stored draft. The minimum fee is derived and never entered. The
    /// record sends no note, so the entry starts empty.
    pub fn of(detail: &InvoiceDetail, language: Language) -> Self {
        let components = detail.totals.components.iter().filter_map(|found| {
            let kind = match found.kind {
                ComponentKindView::Discount => ComponentKind::Discount,
                ComponentKindView::Markup => ComponentKind::Markup,
                ComponentKindView::Adjustment => ComponentKind::Adjustment,
                ComponentKindView::Expense => ComponentKind::Expense,
                ComponentKindView::Tax => ComponentKind::Tax,
                ComponentKindView::MinimumFee => return None,
            };
            let fixed = found.fixed.as_ref().map(|fixed| &fixed.amount);
            let value = found.percent.as_ref().or(fixed);
            Some(ComponentEntry {
                kind,
                label: found.label.clone(),
                value: value.map_or_else(String::new, |value| localized(language, value)),
                percent: found.percent.is_some(),
                taxable: found.taxable,
            })
        });
        let due_on = detail.due_on.map(|on| shown_date(on, language));
        Self {
            client: Some(detail.client),
            currency: detail.currency.clone(),
            jobs: detail.lines.iter().map(|line| line.job).collect(),
            components: components.collect(),
            notes: String::new(),
            due_on: due_on.unwrap_or_default(),
        }
    }

    fn components(&self, input: &mut Input) -> Vec<ComponentInput> {
        let read = self.components.iter().map(|entry| entry.read(input));
        read.flatten().collect()
    }

    /// The values that must be present before anything is sent.
    fn missing(&self) -> Vec<FieldError> {
        let blank = |entry: &ComponentEntry| entry.value.trim().is_empty();
        let required = [
            (self.client.is_none(), FieldId::InvoiceClient),
            (self.currency.trim().is_empty(), FieldId::InvoiceCurrency),
            (
                self.components.iter().any(blank),
                FieldId::InvoiceComponents,
            ),
        ];
        let required = required.into_iter().filter(|(missing, _)| *missing);
        required
            .map(|(_, field)| refused(field, FieldReason::Required))
            .collect()
    }

    pub fn create(&self, language: Language) -> Result<NewInvoiceDraft, Vec<FieldError>> {
        let mut errors = self.missing();
        if self.jobs.is_empty() {
            errors.push(refused(FieldId::InvoiceJobs, FieldReason::Required));
        }
        let Some(client) = self.client.filter(|_| errors.is_empty()) else {
            return Err(errors);
        };
        let mut input = Input::new(language);
        let components = self.components(&mut input);
        let due_on = input.date(FieldId::InvoiceDueOn, &self.due_on);
        input.finish(NewInvoiceDraft {
            client,
            currency: self.currency.trim().to_uppercase(),
            jobs: self.jobs.clone(),
            components,
            notes: Some(self.notes.clone()).filter(|notes| !notes.trim().is_empty()),
            due_on,
        })
    }

    /// What changed since `saved`. An empty note keeps the stored one.
    pub fn patch(
        &self,
        saved: &Self,
        language: Language,
    ) -> Result<InvoiceDraftPatch, Vec<FieldError>> {
        let errors = self.missing();
        if !errors.is_empty() {
            return Err(errors);
        }
        let not_in = |other: &[JobId], jobs: &[JobId]| {
            let found = jobs.iter().filter(|job| !other.contains(job));
            found.copied().collect::<Vec<_>>()
        };
        let mut input = Input::new(language);
        let components = (self.components != saved.components).then(|| self.components(&mut input));
        let due_on = if self.due_on == saved.due_on {
            Patch::Keep
        } else {
            let entered = input.date(FieldId::InvoiceDueOn, &self.due_on);
            entered.map_or(Patch::Clear, Patch::Set)
        };
        let notes = if self.notes.trim().is_empty() {
            Patch::Keep
        } else {
            Patch::Set(self.notes.clone())
        };
        input.finish(InvoiceDraftPatch {
            add_jobs: not_in(&saved.jobs, &self.jobs),
            remove_jobs: not_in(&self.jobs, &saved.jobs),
            components,
            notes,
            due_on,
        })
    }
}

pub fn shown_date(on: CivilDate, language: Language) -> String {
    format_date(RegionalFormat::for_language(language), on)
}

/// The entries of an issue review or of a void confirmation.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Entries {
    /// The issue date or the void date.
    pub on: String,
    pub due_on: String,
    pub rate: String,
    pub rate_on: String,
    pub reason: String,
    /// What the document of an issue is made with.
    pub document: Options,
}

impl Entries {
    /// A rate without its own date is that of the issue date.
    pub fn issue(&self, language: Language) -> Result<IssueInvoice, Vec<FieldError>> {
        let mut input = Input::new(language);
        let issue_on = input.date(FieldId::InvoiceIssueOn, &self.on);
        let due_on = input.date(FieldId::InvoiceDueOn, &self.due_on);
        let rate = input.decimal(FieldId::InvoiceRate, &self.rate);
        let rate_on = input.date(FieldId::InvoiceRate, &self.rate_on);
        input.finish(())?;
        let issue_on = issue_on
            .ok_or_else(|| vec![refused(FieldId::InvoiceIssueOn, FieldReason::Required)])?;
        Ok(IssueInvoice {
            document: self.document.request(),
            issue_on,
            due_on,
            rate: rate.map(|rate| RateInput {
                rate,
                rate_on: rate_on.unwrap_or(issue_on),
                catalogue_rate: None,
            }),
        })
    }

    pub fn void(&self, language: Language) -> Result<VoidDocument, Vec<FieldError>> {
        let mut input = Input::new(language);
        let voided_on = input.date(FieldId::DocumentVoidedOn, &self.on);
        input.finish(())?;
        let reason = self.reason.trim();
        let mut errors = Vec::new();
        if voided_on.is_none() {
            errors.push(refused(FieldId::DocumentVoidedOn, FieldReason::Required));
        }
        if reason.is_empty() {
            errors.push(refused(FieldId::DocumentVoidReason, FieldReason::Required));
        }
        match voided_on {
            Some(voided_on) if errors.is_empty() => Ok(VoidDocument {
                voided_on,
                reason: reason.to_owned(),
            }),
            _ => Err(errors),
        }
    }
}
