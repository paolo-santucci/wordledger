//! Projects, jobs and special statuses as stored.

use wl_backend_api::{
    CatalogQuery, ClientId, ContactId, JobId, JobQuery, ProjectId, ProjectQuery, QuoteId,
    QuoteItemId, Result, ServiceGroupId, ServiceId, SpecialStatusId,
};
use wl_domain::{CivilDateTime, HumanCode, RecordId, UtcTimestamp};

use crate::{
    AuditSeq, StoredPricing,
    query::{Keyset, ListAfter, Listing},
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredProject {
    pub id: ProjectId,
    pub code: HumanCode,
    pub client: ClientId,
    pub name: String,
    pub description: Option<String>,
    pub start_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    pub completed_at: Option<CivilDateTime>,
    pub cancelled_at: Option<UtcTimestamp>,
    pub status: String,
    pub origin_quote: Option<QuoteId>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// The price columns of a job.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StoredJobPricing {
    /// A schema-3 row, which has no pricing mode.
    Legacy {
        quantity: String,
        unit_price_minor: i64,
        amount_minor: i64,
    },
    /// A row written from schema 4, whose `unit_price_minor` is 0.
    Snapshot(Box<StoredPricing>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredJob {
    pub id: JobId,
    pub code: HumanCode,
    pub client: ClientId,
    pub project: Option<ProjectId>,
    pub contact: Option<ContactId>,
    pub name: String,
    pub client_reference: Option<String>,
    pub po_number: Option<String>,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    pub currency: String,
    pub pricing: StoredJobPricing,
    pub assigned_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    pub completed_at: Option<CivilDateTime>,
    pub cancelled_at: Option<UtcTimestamp>,
    pub status: String,
    pub work_notes: Option<String>,
    pub instructions: Option<String>,
    pub origin_quote: Option<QuoteId>,
    pub origin_quote_item: Option<QuoteItemId>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSpecialStatus {
    pub id: SpecialStatusId,
    pub name: String,
    pub colour: String,
    pub applies_to: String,
    pub archived_at: Option<UtcTimestamp>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

/// The record special statuses are assigned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StatusOwner {
    Project(ProjectId),
    Job(JobId),
}

/// A job moved into, out of or between projects.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredMembershipChange {
    pub id: RecordId,
    pub job: JobId,
    pub from: Option<ProjectId>,
    pub to: Option<ProjectId>,
    pub changed_at: UtcTimestamp,
    pub audit_seq: AuditSeq,
}

/// `update_*` writes the whole row, whose revision the caller has advanced.
pub trait WorkTx {
    fn project(&mut self, id: ProjectId) -> Result<Option<StoredProject>>;
    fn list_projects(
        &mut self,
        query: &ProjectQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredProject>>;
    fn insert_project(&mut self, project: &StoredProject) -> Result<()>;
    fn update_project(&mut self, project: &StoredProject) -> Result<()>;
    fn count_projects(&mut self) -> Result<u64>;

    fn job(&mut self, id: JobId) -> Result<Option<StoredJob>>;
    fn list_jobs(
        &mut self,
        query: &JobQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredJob>>;
    /// The jobs of `query` in the order of its sort, search text and date range
    /// applied by the store, after the position `after`, with the count of
    /// every job the query matches. Creation order breaks every tie, ascending.
    fn list_jobs_sorted(
        &mut self,
        query: &JobQuery,
        after: Option<&ListAfter>,
        limit: u16,
    ) -> Result<Listing<StoredJob>>;
    fn insert_job(&mut self, job: &StoredJob) -> Result<()>;
    fn update_job(&mut self, job: &StoredJob) -> Result<()>;
    fn count_jobs(&mut self) -> Result<u64>;
    fn insert_membership_change(&mut self, change: &StoredMembershipChange) -> Result<()>;

    fn special_status(&mut self, id: SpecialStatusId) -> Result<Option<StoredSpecialStatus>>;
    fn list_special_statuses(
        &mut self,
        query: &CatalogQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredSpecialStatus>>;
    fn insert_special_status(&mut self, status: &StoredSpecialStatus) -> Result<()>;
    fn update_special_status(&mut self, status: &StoredSpecialStatus) -> Result<()>;
    fn special_statuses_of(&mut self, owner: StatusOwner) -> Result<Vec<SpecialStatusId>>;
    /// Replaces every special status of `owner`.
    fn replace_special_statuses(
        &mut self,
        owner: StatusOwner,
        statuses: &[SpecialStatusId],
    ) -> Result<()>;
}
