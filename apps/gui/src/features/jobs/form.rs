//! What the job form types, and the requests it becomes. A new job sends every
//! entry; an edit sends only what changed, so stored text and the stored price
//! snapshot are never rewritten by saving something else.

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date_time};
use wl_backend_api::{
    CivilDateTime, ClientId, Coded, ContactId, FieldError, FieldId, FieldReason, ItemPricing,
    JobId, JobPatch, Language, NewJob, Patch, PriceSource, PricingMode, PricingView, ProjectId,
    RecordId, ServiceGroupId, ServiceId, SpecialStatusId, UnitRatioView, WorkStatus,
};

use super::worker::{Record, Write};
use crate::features::catalog::editing::{Form, Target, refused};
use crate::forms::input::Input;
use crate::forms::pricing_editor::{PricingForm, localized};
use crate::widgets::special_status;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct JobForm {
    pub client: Option<(ClientId, String)>,
    /// Set only for a new job: afterwards it changes by reassignment.
    pub project: Option<(ProjectId, String)>,
    pub contact: Option<(ContactId, String)>,
    pub name: String,
    pub client_reference: String,
    pub po_number: String,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    pub pricing: PricingForm,
    /// The owner asked to replace the stored price of an existing job.
    pub reprice: bool,
    pub assigned_at: String,
    pub deadline_at: String,
    pub work_notes: String,
    pub instructions: String,
    /// The assigned special statuses, sorted.
    pub statuses: Vec<SpecialStatusId>,
    /// The job as it was read; `None` for a new one.
    pub saved: Option<Box<Saved>>,
}

/// Between the identifiers of the statuses in a compared entry.
pub const STATUS_SEPARATOR: &str = ",";

/// What an edit is compared with.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Saved {
    pub form: JobForm,
    pub pricing: PricingView,
    /// The work status as read: the editor shows it, the lifecycle changes it.
    pub status: Coded<WorkStatus>,
}

/// A stored price this version does not reprice on its own: a legacy row or an
/// unknown code, shown read-only as needs review (C43).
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

impl JobForm {
    /// The form of an existing job.
    pub fn of(record: &Record, ratios: &[UnitRatioView], language: Language) -> Self {
        let job = &record.job;
        let format = RegionalFormat::for_language(language);
        let date = |at: Option<CivilDateTime>| {
            at.map(|at| format_date_time(format, at))
                .unwrap_or_default()
        };
        let text = |value: &Option<String>| value.clone().unwrap_or_default();
        let named = |name: &Option<String>| name.clone().unwrap_or_default();
        let mut statuses = job.special_statuses.clone();
        statuses.sort();
        let form = Self {
            statuses,
            client: Some((job.client, record.client.clone())),
            project: job.project.map(|id| (id, named(&record.project))),
            contact: job.contact.map(|id| (id, named(&record.contact))),
            name: job.name.clone(),
            client_reference: text(&job.client_reference),
            po_number: text(&job.po_number),
            service_group: job.service_group,
            service: job.service,
            pricing: pricing_form(&job.pricing, ratios, language),
            reprice: false,
            assigned_at: date(job.assigned_at),
            deadline_at: date(job.deadline_at),
            work_notes: text(&job.work_notes),
            instructions: text(&job.instructions),
            saved: None,
        };
        let saved = Saved {
            form: form.clone(),
            pricing: job.pricing.clone(),
            status: job.status.clone(),
        };
        Self {
            saved: Some(Box::new(saved)),
            ..form
        }
    }

    /// Whether the pricing inputs are what will be sent.
    pub fn prices(&self) -> bool {
        self.saved.is_none() || self.reprice
    }

    fn item_pricing(&self, language: Language) -> Result<ItemPricing, FieldError> {
        self.pricing.pricing(language).map_err(|found| {
            let reason = found
                .first()
                .map_or(FieldReason::Malformed, |refused| refused.reason);
            refused(FieldId::JobPricing, reason)
        })
    }

    fn create(&self, language: Language) -> Result<Write, Vec<FieldError>> {
        let mut errors = Vec::new();
        if self.client.is_none() {
            errors.push(refused(FieldId::JobClient, FieldReason::Required));
        }
        self.require_name(&mut errors);
        let pricing = self
            .item_pricing(language)
            .map_err(|error| errors.push(error));
        let mut input = Input::new(language);
        let assigned_at = input.date_time(FieldId::JobAssignedAt, &self.assigned_at);
        let deadline_at = input.date_time(FieldId::JobDeadlineAt, &self.deadline_at);
        if let Err(dates) = input.finish(()) {
            errors.extend(dates);
        }
        let (Some((client, _)), Ok(pricing), true) = (&self.client, pricing, errors.is_empty())
        else {
            return Err(errors);
        };
        Ok(Write::Create(Box::new(NewJob {
            client: *client,
            project: self.project.as_ref().map(|(id, _)| *id),
            contact: self.contact.as_ref().map(|(id, _)| *id),
            name: self.name.clone(),
            client_reference: present(&self.client_reference),
            po_number: present(&self.po_number),
            service_group: self.service_group,
            service: self.service,
            currency: None,
            pricing,
            assigned_at,
            deadline_at,
            work_notes: present(&self.work_notes),
            instructions: present(&self.instructions),
            special_statuses: self.statuses.clone(),
        })))
    }

    /// Assigns or removes a special status.
    pub fn toggle(&mut self, status: SpecialStatusId) {
        special_status::toggle(&mut self.statuses, status);
    }

    fn require_name(&self, errors: &mut Vec<FieldError>) {
        if self.name.trim().is_empty() {
            errors.push(refused(FieldId::JobName, FieldReason::Required));
        }
    }

    fn update(
        &self,
        saved: &Saved,
        target: Target,
        language: Language,
    ) -> Result<Write, Vec<FieldError>> {
        let old = &saved.form;
        let mut errors = Vec::new();
        self.require_name(&mut errors);
        let replaces =
            self.reprice && (needs_review(&saved.pricing) || self.pricing != old.pricing);
        let pricing = replaces.then(|| self.item_pricing(language));
        let pricing = pricing
            .transpose()
            .map_err(|error| errors.push(error))
            .ok()
            .flatten();
        let mut input = Input::new(language);
        let assigned_at = date_patch(
            &mut input,
            FieldId::JobAssignedAt,
            &self.assigned_at,
            &old.assigned_at,
        );
        let deadline_at = date_patch(
            &mut input,
            FieldId::JobDeadlineAt,
            &self.deadline_at,
            &old.deadline_at,
        );
        if let Err(dates) = input.finish(()) {
            errors.extend(dates);
        }
        if !errors.is_empty() {
            return Err(errors);
        }
        let patch = JobPatch {
            contact: change(
                &self.contact,
                &old.contact,
                self.contact.as_ref().map(|c| c.0),
            ),
            name: (self.name != old.name).then(|| self.name.clone()),
            client_reference: text_patch(&self.client_reference, &old.client_reference),
            po_number: text_patch(&self.po_number, &old.po_number),
            service_group: change(&self.service_group, &old.service_group, self.service_group),
            service: change(&self.service, &old.service, self.service),
            pricing,
            assigned_at,
            deadline_at,
            work_notes: text_patch(&self.work_notes, &old.work_notes),
            instructions: text_patch(&self.instructions, &old.instructions),
            special_statuses: (self.statuses != old.statuses).then(|| self.statuses.clone()),
        };
        Ok(Write::Update(
            JobId(target.id),
            target.revision,
            Box::new(patch),
        ))
    }
}

/// A blank entry is absent; any other is sent exactly as typed.
fn present(text: &str) -> Option<String> {
    Some(text.to_owned()).filter(|text| !text.is_empty())
}

/// Keeps an unchanged value, else sets or clears it.
fn change<T: PartialEq, V>(new: &T, old: &T, value: Option<V>) -> Patch<V> {
    if new == old {
        Patch::Keep
    } else {
        value.map_or(Patch::Clear, Patch::Set)
    }
}

fn text_patch(new: &str, old: &str) -> Patch<String> {
    change(&new, &old, present(new))
}

fn date_patch(input: &mut Input, field: FieldId, new: &str, old: &str) -> Patch<CivilDateTime> {
    if new == old {
        return Patch::Keep;
    }
    input.date_time(field, new).map_or(Patch::Clear, Patch::Set)
}

fn id_text(id: Option<RecordId>) -> String {
    id.map(|id| id.to_string()).unwrap_or_default()
}

impl Form for JobForm {
    type Write = Write;

    fn write(&self, target: Option<Target>, language: Language) -> Result<Write, Vec<FieldError>> {
        match (&self.saved, target) {
            (Some(saved), Some(target)) => self.update(saved, target, language),
            _ => self.create(language),
        }
    }

    /// Creating and editing a job need no confirmation.
    fn confirms(_: &Write) -> bool {
        false
    }

    fn entries(&self) -> Vec<(FieldId, String)> {
        let contact = self.contact.as_ref().map(|(_, name)| name.clone());
        let pricing = &self.pricing;
        let price = format!("{} · {}", pricing.quantity, pricing.rate);
        let statuses: Vec<String> = self.statuses.iter().map(|id| id.0.to_string()).collect();
        vec![
            (FieldId::JobContact, contact.unwrap_or_default()),
            (FieldId::JobName, self.name.clone()),
            (FieldId::JobClientReference, self.client_reference.clone()),
            (FieldId::JobPoNumber, self.po_number.clone()),
            (
                FieldId::JobServiceGroup,
                id_text(self.service_group.map(|id| id.0)),
            ),
            (FieldId::JobService, id_text(self.service.map(|id| id.0))),
            (FieldId::JobPricing, price),
            (FieldId::JobAssignedAt, self.assigned_at.clone()),
            (FieldId::JobDeadlineAt, self.deadline_at.clone()),
            (FieldId::JobWorkNotes, self.work_notes.clone()),
            (FieldId::JobInstructions, self.instructions.clone()),
            (FieldId::JobSpecialStatuses, statuses.join(STATUS_SEPARATOR)),
        ]
    }

    fn take(&mut self, current: &Self, field: FieldId) {
        match field {
            FieldId::JobContact => self.contact.clone_from(&current.contact),
            FieldId::JobName => self.name.clone_from(&current.name),
            FieldId::JobClientReference => {
                self.client_reference.clone_from(&current.client_reference);
            }
            FieldId::JobPoNumber => self.po_number.clone_from(&current.po_number),
            FieldId::JobServiceGroup => self.service_group = current.service_group,
            FieldId::JobService => self.service = current.service,
            FieldId::JobPricing => {
                self.pricing.clone_from(&current.pricing);
                self.reprice = false;
            }
            FieldId::JobAssignedAt => self.assigned_at.clone_from(&current.assigned_at),
            FieldId::JobDeadlineAt => self.deadline_at.clone_from(&current.deadline_at),
            FieldId::JobWorkNotes => self.work_notes.clone_from(&current.work_notes),
            FieldId::JobInstructions => self.instructions.clone_from(&current.instructions),
            FieldId::JobSpecialStatuses => self.statuses.clone_from(&current.statuses),
            _ => {}
        }
    }
}
