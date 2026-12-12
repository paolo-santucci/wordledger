//! The settings calls, run on the worker thread.

use wl_backend_api::{
    ArchivedFilter, BackendError, BusinessSettingsAdmin, CatalogQuery, NewSpecialStatus, Page,
    PageRequest, SpecialStatusId, SpecialStatusPatch, SpecialStatusView, WorkBackend, WorkflowMode,
    WorkflowView,
};

use crate::forms::pricing_editor::all_rows;
use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Workflow,
    Statuses(ArchivedFilter),
    /// One status again, to compare after a conflict.
    Current(SpecialStatusId),
    SetMode {
        mode: WorkflowMode,
        revision: i64,
    },
    Write(Write),
}

/// A change of one special status at the revision last read.
#[derive(Debug, Clone)]
pub enum Write {
    Create(NewSpecialStatus),
    Update(SpecialStatusId, i64, SpecialStatusPatch),
    Archive(SpecialStatusId, i64),
}

/// What the backend answered.
pub enum Reply {
    Workflow(WorkflowView),
    /// Every status of the filter: there are only a few.
    Statuses(Vec<SpecialStatusView>),
    Current(SpecialStatusView),
    ModeSet,
    Written,
}

/// The part of the work contract these views read.
pub trait Reads {
    fn mode(&self) -> wl_backend_api::Result<WorkflowView>;

    fn statuses(
        &self,
        query: &CatalogQuery,
        page: &PageRequest,
    ) -> wl_backend_api::Result<Page<SpecialStatusView>>;
}

impl<B: WorkBackend> Reads for B {
    fn mode(&self) -> wl_backend_api::Result<WorkflowView> {
        self.workflow()
    }

    fn statuses(
        &self,
        query: &CatalogQuery,
        page: &PageRequest,
    ) -> wl_backend_api::Result<Page<SpecialStatusView>> {
        self.list_special_statuses(query, page)
    }
}

pub fn handle(
    reads: &impl Reads,
    owner: &impl BusinessSettingsAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Workflow => Reply::Workflow(reads.mode()?),
        Request::Statuses(archived) => Reply::Statuses(statuses(reads, archived)?),
        Request::Current(id) => {
            let all = statuses(reads, ArchivedFilter::All)?;
            let found = all.into_iter().find(|status| status.id == id);
            Reply::Current(found.ok_or(BackendError::NotFound)?)
        }
        Request::SetMode { mode, revision } => {
            owner.set_workflow_mode(mode, revision)?;
            Reply::ModeSet
        }
        Request::Write(write) => {
            apply(owner, write)?;
            Reply::Written
        }
    })
}

fn statuses(
    reads: &impl Reads,
    archived: ArchivedFilter,
) -> Result<Vec<SpecialStatusView>, Failure> {
    let query = CatalogQuery { archived };
    all_rows(|page| reads.statuses(&query, page))
}

fn apply(owner: &impl BusinessSettingsAdmin, write: Write) -> wl_backend_api::Result<()> {
    match write {
        Write::Create(new) => owner.define_special_status(&new),
        Write::Update(id, revision, patch) => owner.update_special_status(id, revision, &patch),
        Write::Archive(id, revision) => owner.archive_special_status(id, revision),
    }
    .map(drop)
}
