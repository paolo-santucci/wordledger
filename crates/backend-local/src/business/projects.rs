//! Projects and their lifecycle.

use wl_backend_api::{
    BackendError, CivilDateTime, Execution, IdempotencyKey, NewProject, OperationId, Outcome, Page,
    PageRequest, ProjectId, ProjectPatch, ProjectQuery, ProjectRow, ProjectView, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_projects(
    backend: &LocalBackend,
    _q: &ProjectQuery,
    _p: &PageRequest,
) -> Result<Page<ProjectRow>> {
    runner(backend, OperationId::ProjectList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn project(backend: &LocalBackend, _id: ProjectId) -> Result<ProjectView> {
    runner(backend, OperationId::ProjectGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_project(
    backend: &LocalBackend,
    _r: &NewProject,
    _key: Option<&IdempotencyKey>,
) -> Result<ProjectView> {
    runner(backend, OperationId::ProjectCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_project(
    backend: &LocalBackend,
    _id: ProjectId,
    _rev: i64,
    _p: &ProjectPatch,
) -> Result<ProjectView> {
    runner(backend, OperationId::ProjectUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn complete_project(
    backend: &LocalBackend,
    _id: ProjectId,
    _rev: i64,
    _completed_at: CivilDateTime,
) -> Result<ProjectView> {
    runner(backend, OperationId::ProjectComplete)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn reopen_project(
    backend: &LocalBackend,
    _id: ProjectId,
    _rev: i64,
) -> Result<ProjectView> {
    runner(backend, OperationId::ProjectReopen)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn cancel_project(
    backend: &LocalBackend,
    _id: ProjectId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<ProjectView>> {
    runner(backend, OperationId::ProjectCancel)?;
    Err(BackendError::Unsupported)
}
