//! Creation of the records an import makes, through the existing use cases.
//!
//! The operation that admitted the import was checked already, so each record
//! is created under the owner's authority and the caller's audit actor, like
//! any step the application takes inside an admitted operation. A row's key
//! makes a repeated call return the first result.

use wl_application::transfer::{ContactDraft, ImportSink, JobDraft};
use wl_application::{crm, work};
use wl_backend_api::{
    ArchivedFilter, BackendError, CivilDateTime, ClientId, ClientQuery, IdempotencyKey,
    ItemPricing, MAX_PAGE_SIZE, NewClient, NewContact, NewJob, PageRequest, PricingMode,
    RateChoice, Result,
};

use super::super::internal_runner;
use crate::LocalBackend;

/// The latest minute of the day a date-only deadline falls on.
const END_OF_DAY: (u8, u8) = (23, 59);

pub(super) struct LocalSink<'a>(&'a LocalBackend);

impl<'a> LocalSink<'a> {
    pub(super) fn new(backend: &'a LocalBackend) -> Self {
        Self(backend)
    }

    /// The one active client with exactly this name. `NOT_FOUND` when there is
    /// none; a name two clients share cannot name one of them.
    fn client_named(&self, name: &str) -> Result<ClientId> {
        let query = ClientQuery {
            kind: None,
            archived: ArchivedFilter::default(),
            search: Some(name.to_owned()),
        };
        let mut request = PageRequest {
            limit: Some(MAX_PAGE_SIZE),
            cursor: None,
        };
        let mut found = None;
        loop {
            let page = crm::list_clients(&internal_runner(self.0)?, &query, &request)?;
            for row in page.rows.iter().filter(|row| row.name == name) {
                if found.replace(row.id).is_some() {
                    return Err(BackendError::InvalidValue);
                }
            }
            match page.next {
                Some(cursor) => request.cursor = Some(cursor),
                None => return found.ok_or(BackendError::NotFound),
            }
        }
    }
}

impl ImportSink for LocalSink<'_> {
    fn create_client(&self, new: &NewClient, key: &IdempotencyKey) -> Result<()> {
        crm::create_client(&internal_runner(self.0)?, new, Some(key)).map(drop)
    }

    fn create_contact(&self, draft: &ContactDraft, key: &IdempotencyKey) -> Result<()> {
        let new = NewContact {
            client: self.client_named(&draft.client_name)?,
            salutation: draft.salutation.clone(),
            name: draft.name.clone(),
            role: draft.role.clone(),
            notes: draft.notes.clone(),
            emails: draft.email.iter().cloned().collect(),
            phones: draft.phone.iter().cloned().collect(),
        };
        crm::create_contact(&internal_runner(self.0)?, &new, Some(key)).map(drop)
    }

    fn create_job(&self, draft: &JobDraft, key: &IdempotencyKey) -> Result<()> {
        let deadline_at = draft
            .deadline
            .map(|day| CivilDateTime::new(day, END_OF_DAY.0, END_OF_DAY.1))
            .transpose()
            .map_err(|_| BackendError::InvalidValue)?;
        let new = NewJob {
            client: self.client_named(&draft.client_name)?,
            project: None,
            contact: None,
            name: draft.name.clone(),
            client_reference: draft.client_reference.clone(),
            po_number: draft.po_number.clone(),
            service_group: None,
            service: None,
            currency: draft.currency.clone(),
            // Pricing is never imported: the job is free until the owner prices it.
            pricing: ItemPricing {
                mode: PricingMode::Free,
                unit: None,
                quantity: None,
                conversion: None,
                rate: RateChoice::Resolve,
            },
            assigned_at: None,
            deadline_at,
            work_notes: draft.work_notes.clone(),
            instructions: draft.instructions.clone(),
            special_statuses: Vec::new(),
        };
        work::create_job(&internal_runner(self.0)?, &new, Some(key)).map(drop)
    }
}
