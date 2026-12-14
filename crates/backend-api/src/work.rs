//! Projects, jobs, special statuses and the workflow mode: requests, views and
//! the [`WorkBackend`] and [`BusinessSettingsAdmin`] contracts of SP-spec 5.1.6
//! and 5.1.7.

use serde::{Deserialize, Serialize};
use wl_domain::{CivilDateTime, UtcTimestamp, WorkStatus, WorkflowMode};

use crate::{
    Amount, CatalogQuery, ClientId, Coded, ContactId, Execution, FieldId, Fields, IdempotencyKey,
    ItemPricing, JobBilling, JobId, JobQuery, Outcome, Page, PageRequest, Patch, PricingView,
    ProjectId, ProjectQuery, QuoteId, QuoteItemId, Result, ServiceGroupId, ServiceId,
    SpecialStatusId, reported,
};

/// The colour a special status is shown with, next to its name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StatusColour {
    Amber,
    Blue,
    Green,
    Red,
    Violet,
    Grey,
}

/// The records a special status can be assigned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AppliesTo {
    Jobs,
    Projects,
    Both,
}

/// The workflow mode and the records it was chosen over.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct WorkflowView {
    pub mode: Coded<WorkflowMode>,
    pub revision: i64,
    pub projects: u64,
    pub jobs: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewSpecialStatus {
    pub name: String,
    pub colour: StatusColour,
    pub applies_to: AppliesTo,
}

impl Fields for NewSpecialStatus {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            name: _,
            colour: _,
            applies_to: _,
        } = self;
        vec![
            FieldId::SpecialStatusName,
            FieldId::SpecialStatusColour,
            FieldId::SpecialStatusAppliesTo,
        ]
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpecialStatusPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub colour: Option<StatusColour>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub applies_to: Option<AppliesTo>,
}

impl Fields for SpecialStatusPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            name,
            colour,
            applies_to,
        } = self;
        reported(
            &[],
            &[
                (name.is_some(), FieldId::SpecialStatusName),
                (colour.is_some(), FieldId::SpecialStatusColour),
                (applies_to.is_some(), FieldId::SpecialStatusAppliesTo),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SpecialStatusView {
    pub id: SpecialStatusId,
    pub name: String,
    pub colour: Coded<StatusColour>,
    pub applies_to: Coded<AppliesTo>,
    pub archived_at: Option<UtcTimestamp>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewProject {
    pub client: ClientId,
    pub name: String,
    pub description: Option<String>,
    pub start_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    #[serde(default)]
    pub special_statuses: Vec<SpecialStatusId>,
}

impl Fields for NewProject {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            name: _,
            description,
            start_at,
            deadline_at,
            special_statuses,
        } = self;
        reported(
            &[FieldId::ProjectClient, FieldId::ProjectName],
            &[
                (description.is_some(), FieldId::ProjectDescription),
                (start_at.is_some(), FieldId::ProjectStartAt),
                (deadline_at.is_some(), FieldId::ProjectDeadlineAt),
                (
                    !special_statuses.is_empty(),
                    FieldId::ProjectSpecialStatuses,
                ),
            ],
        )
    }
}

/// A project never moves to another client. Completion, reopening and
/// cancelling are operations of their own.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectPatch {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub description: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub start_at: Patch<CivilDateTime>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub deadline_at: Patch<CivilDateTime>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special_statuses: Option<Vec<SpecialStatusId>>,
}

impl Fields for ProjectPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            name,
            description,
            start_at,
            deadline_at,
            special_statuses,
        } = self;
        reported(
            &[],
            &[
                (name.is_some(), FieldId::ProjectName),
                (!description.is_keep(), FieldId::ProjectDescription),
                (!start_at.is_keep(), FieldId::ProjectStartAt),
                (!deadline_at.is_keep(), FieldId::ProjectDeadlineAt),
                (special_statuses.is_some(), FieldId::ProjectSpecialStatuses),
            ],
        )
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectView {
    pub id: ProjectId,
    pub code: String,
    pub client: ClientId,
    pub name: String,
    pub description: Option<String>,
    pub start_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    pub completed_at: Option<CivilDateTime>,
    pub cancelled_at: Option<UtcTimestamp>,
    pub status: Coded<WorkStatus>,
    pub special_statuses: Vec<SpecialStatusId>,
    pub origin_quote: Option<QuoteId>,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProjectRow {
    pub id: ProjectId,
    pub code: String,
    pub name: String,
    pub client: ClientId,
    pub deadline_at: Option<CivilDateTime>,
    pub status: Coded<WorkStatus>,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NewJob {
    pub client: ClientId,
    pub project: Option<ProjectId>,
    pub contact: Option<ContactId>,
    pub name: String,
    pub client_reference: Option<String>,
    pub po_number: Option<String>,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    /// Absent takes the currency of the client.
    pub currency: Option<String>,
    pub pricing: ItemPricing,
    pub assigned_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    pub work_notes: Option<String>,
    pub instructions: Option<String>,
    #[serde(default)]
    pub special_statuses: Vec<SpecialStatusId>,
}

impl Fields for NewJob {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            client: _,
            project,
            contact,
            name: _,
            client_reference,
            po_number,
            service_group,
            service,
            currency,
            pricing: _,
            assigned_at,
            deadline_at,
            work_notes,
            instructions,
            special_statuses,
        } = self;
        reported(
            &[FieldId::JobClient, FieldId::JobName, FieldId::JobPricing],
            &[
                (project.is_some(), FieldId::JobProject),
                (contact.is_some(), FieldId::JobContact),
                (client_reference.is_some(), FieldId::JobClientReference),
                (po_number.is_some(), FieldId::JobPoNumber),
                (service_group.is_some(), FieldId::JobServiceGroup),
                (service.is_some(), FieldId::JobService),
                (currency.is_some(), FieldId::JobCurrency),
                (assigned_at.is_some(), FieldId::JobAssignedAt),
                (deadline_at.is_some(), FieldId::JobDeadlineAt),
                (work_notes.is_some(), FieldId::JobWorkNotes),
                (instructions.is_some(), FieldId::JobInstructions),
                (!special_statuses.is_empty(), FieldId::JobSpecialStatuses),
            ],
        )
    }
}

/// The client and currency of a job are fixed, and its project changes by
/// reassignment. Absent `pricing` keeps the stored snapshot unchanged.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobPatch {
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub contact: Patch<ContactId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub client_reference: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub po_number: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub service_group: Patch<ServiceGroupId>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub service: Patch<ServiceId>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pricing: Option<ItemPricing>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub assigned_at: Patch<CivilDateTime>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub deadline_at: Patch<CivilDateTime>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub work_notes: Patch<String>,
    #[serde(default, skip_serializing_if = "Patch::is_keep")]
    pub instructions: Patch<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub special_statuses: Option<Vec<SpecialStatusId>>,
}

impl Fields for JobPatch {
    fn fields(&self) -> Vec<FieldId> {
        let Self {
            contact,
            name,
            client_reference,
            po_number,
            service_group,
            service,
            pricing,
            assigned_at,
            deadline_at,
            work_notes,
            instructions,
            special_statuses,
        } = self;
        reported(
            &[],
            &[
                (!contact.is_keep(), FieldId::JobContact),
                (name.is_some(), FieldId::JobName),
                (!client_reference.is_keep(), FieldId::JobClientReference),
                (!po_number.is_keep(), FieldId::JobPoNumber),
                (!service_group.is_keep(), FieldId::JobServiceGroup),
                (!service.is_keep(), FieldId::JobService),
                (pricing.is_some(), FieldId::JobPricing),
                (!assigned_at.is_keep(), FieldId::JobAssignedAt),
                (!deadline_at.is_keep(), FieldId::JobDeadlineAt),
                (!work_notes.is_keep(), FieldId::JobWorkNotes),
                (!instructions.is_keep(), FieldId::JobInstructions),
                (special_statuses.is_some(), FieldId::JobSpecialStatuses),
            ],
        )
    }
}

/// The quote item a job was converted from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct JobOrigin {
    pub quote: QuoteId,
    pub item: QuoteItemId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JobView {
    pub id: JobId,
    pub code: String,
    pub client: ClientId,
    pub project: Option<ProjectId>,
    pub contact: Option<ContactId>,
    pub name: String,
    pub client_reference: Option<String>,
    pub po_number: Option<String>,
    pub service_group: Option<ServiceGroupId>,
    pub service: Option<ServiceId>,
    pub pricing: PricingView,
    pub assigned_at: Option<CivilDateTime>,
    pub deadline_at: Option<CivilDateTime>,
    pub completed_at: Option<CivilDateTime>,
    pub cancelled_at: Option<UtcTimestamp>,
    pub status: Coded<WorkStatus>,
    pub work_notes: Option<String>,
    pub instructions: Option<String>,
    pub special_statuses: Vec<SpecialStatusId>,
    pub origin: Option<JobOrigin>,
    pub billing: JobBilling,
    pub created_at: UtcTimestamp,
    pub revision: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct JobRow {
    pub id: JobId,
    pub code: String,
    pub name: String,
    pub client: ClientId,
    pub project: Option<ProjectId>,
    pub deadline_at: Option<CivilDateTime>,
    pub status: Coded<WorkStatus>,
    pub total: Amount,
    pub billing: JobBilling,
    pub revision: i64,
}

/// Where a reassigned job belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Membership {
    Project(ProjectId),
    Independent,
}

/// The workflow mode, projects and jobs. `rev` is the revision the caller last
/// read.
pub trait WorkBackend {
    /// `OperationId::WorkflowGet`
    fn workflow(&self) -> Result<WorkflowView>;
    /// `OperationId::SpecialStatusList`
    fn list_special_statuses(
        &self,
        q: &CatalogQuery,
        p: &PageRequest,
    ) -> Result<Page<SpecialStatusView>>;

    /// `OperationId::ProjectList`
    fn list_projects(&self, q: &ProjectQuery, p: &PageRequest) -> Result<Page<ProjectRow>>;
    /// `OperationId::ProjectGet`
    fn project(&self, id: ProjectId) -> Result<ProjectView>;
    /// `OperationId::ProjectCreate`
    fn create_project(&self, r: &NewProject, key: Option<&IdempotencyKey>) -> Result<ProjectView>;
    /// `OperationId::ProjectUpdate`
    fn update_project(&self, id: ProjectId, rev: i64, p: &ProjectPatch) -> Result<ProjectView>;
    /// `OperationId::ProjectComplete`
    fn complete_project(
        &self,
        id: ProjectId,
        rev: i64,
        completed_at: CivilDateTime,
    ) -> Result<ProjectView>;
    /// `OperationId::ProjectReopen`
    fn reopen_project(&self, id: ProjectId, rev: i64) -> Result<ProjectView>;
    /// `OperationId::ProjectCancel`
    fn cancel_project(
        &self,
        id: ProjectId,
        rev: i64,
        ex: Execution,
    ) -> Result<Outcome<ProjectView>>;

    /// `OperationId::JobList`
    fn list_jobs(&self, q: &JobQuery, p: &PageRequest) -> Result<Page<JobRow>>;
    /// `OperationId::JobGet`
    fn job(&self, id: JobId) -> Result<JobView>;
    /// `OperationId::JobCreate`
    fn create_job(&self, r: &NewJob, key: Option<&IdempotencyKey>) -> Result<JobView>;
    /// `OperationId::JobUpdate`
    fn update_job(&self, id: JobId, rev: i64, p: &JobPatch) -> Result<JobView>;
    /// `OperationId::JobComplete`
    fn complete_job(&self, id: JobId, rev: i64, completed_at: CivilDateTime) -> Result<JobView>;
    /// `OperationId::JobReopen`
    fn reopen_job(&self, id: JobId, rev: i64) -> Result<JobView>;
    /// `OperationId::JobReassign`
    fn reassign_job(&self, id: JobId, rev: i64, to: Membership) -> Result<JobView>;
    /// `OperationId::JobCancel`
    fn cancel_job(&self, id: JobId, rev: i64, ex: Execution) -> Result<Outcome<JobView>>;
}

/// Business settings only the graphical interface changes; not part of the
/// external contract.
pub trait BusinessSettingsAdmin {
    /// `OperationId::WorkflowSet`
    fn set_workflow_mode(&self, mode: WorkflowMode, rev: i64) -> Result<WorkflowView>;
    /// `OperationId::SpecialStatusDefine`
    fn define_special_status(&self, r: &NewSpecialStatus) -> Result<SpecialStatusView>;
    /// `OperationId::SpecialStatusUpdate`
    fn update_special_status(
        &self,
        id: SpecialStatusId,
        rev: i64,
        p: &SpecialStatusPatch,
    ) -> Result<SpecialStatusView>;
    /// `OperationId::SpecialStatusArchive`
    fn archive_special_status(&self, id: SpecialStatusId, rev: i64) -> Result<SpecialStatusView>;
}
