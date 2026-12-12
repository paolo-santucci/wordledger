//! Workflow mode and special statuses.

use wl_backend_api::{
    BackendError, CatalogQuery, NewSpecialStatus, OperationId, Page, PageRequest, Result,
    SpecialStatusId, SpecialStatusPatch, SpecialStatusView, WorkflowMode, WorkflowView,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn workflow(backend: &LocalBackend) -> Result<WorkflowView> {
    runner(backend, OperationId::WorkflowGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn list_special_statuses(
    backend: &LocalBackend,
    _q: &CatalogQuery,
    _p: &PageRequest,
) -> Result<Page<SpecialStatusView>> {
    runner(backend, OperationId::SpecialStatusList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn set_workflow_mode(
    backend: &LocalBackend,
    _mode: WorkflowMode,
    _rev: i64,
) -> Result<WorkflowView> {
    runner(backend, OperationId::WorkflowSet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn define_special_status(
    backend: &LocalBackend,
    _r: &NewSpecialStatus,
) -> Result<SpecialStatusView> {
    runner(backend, OperationId::SpecialStatusDefine)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_special_status(
    backend: &LocalBackend,
    _id: SpecialStatusId,
    _rev: i64,
    _p: &SpecialStatusPatch,
) -> Result<SpecialStatusView> {
    runner(backend, OperationId::SpecialStatusUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_special_status(
    backend: &LocalBackend,
    _id: SpecialStatusId,
    _rev: i64,
) -> Result<SpecialStatusView> {
    runner(backend, OperationId::SpecialStatusArchive)?;
    Err(BackendError::Unsupported)
}
