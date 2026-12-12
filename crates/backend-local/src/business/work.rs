//! Jobs and their lifecycle.

use wl_backend_api::{
    BackendError, CivilDateTime, Execution, IdempotencyKey, JobId, JobPatch, JobQuery, JobRow,
    JobView, Membership, NewJob, OperationId, Outcome, Page, PageRequest, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_jobs(
    backend: &LocalBackend,
    _q: &JobQuery,
    _p: &PageRequest,
) -> Result<Page<JobRow>> {
    runner(backend, OperationId::JobList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn job(backend: &LocalBackend, _id: JobId) -> Result<JobView> {
    runner(backend, OperationId::JobGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_job(
    backend: &LocalBackend,
    _r: &NewJob,
    _key: Option<&IdempotencyKey>,
) -> Result<JobView> {
    runner(backend, OperationId::JobCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_job(
    backend: &LocalBackend,
    _id: JobId,
    _rev: i64,
    _p: &JobPatch,
) -> Result<JobView> {
    runner(backend, OperationId::JobUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn complete_job(
    backend: &LocalBackend,
    _id: JobId,
    _rev: i64,
    _completed_at: CivilDateTime,
) -> Result<JobView> {
    runner(backend, OperationId::JobComplete)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn reopen_job(backend: &LocalBackend, _id: JobId, _rev: i64) -> Result<JobView> {
    runner(backend, OperationId::JobReopen)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn reassign_job(
    backend: &LocalBackend,
    _id: JobId,
    _rev: i64,
    _to: Membership,
) -> Result<JobView> {
    runner(backend, OperationId::JobReassign)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn cancel_job(
    backend: &LocalBackend,
    _id: JobId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<JobView>> {
    runner(backend, OperationId::JobCancel)?;
    Err(BackendError::Unsupported)
}
