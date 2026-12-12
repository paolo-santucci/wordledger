//! Service groups, services, units and conversion ratios.

use wl_backend_api::{
    BackendError, CatalogQuery, Execution, IdempotencyKey, NewService, NewServiceGroup, NewUnit,
    NewUnitRatio, OperationId, Outcome, Page, PageRequest, Result, ServiceGroupId,
    ServiceGroupPatch, ServiceGroupView, ServiceId, ServicePatch, ServiceQuery, ServiceView,
    UnitId, UnitPatch, UnitRatioId, UnitRatioPatch, UnitRatioView, UnitView,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_service_groups(
    backend: &LocalBackend,
    _q: &CatalogQuery,
    _p: &PageRequest,
) -> Result<Page<ServiceGroupView>> {
    runner(backend, OperationId::ServiceGroupList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_service_group(
    backend: &LocalBackend,
    _r: &NewServiceGroup,
    _key: Option<&IdempotencyKey>,
) -> Result<ServiceGroupView> {
    runner(backend, OperationId::ServiceGroupCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_service_group(
    backend: &LocalBackend,
    _id: ServiceGroupId,
    _rev: i64,
    _p: &ServiceGroupPatch,
) -> Result<ServiceGroupView> {
    runner(backend, OperationId::ServiceGroupUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_service_group(
    backend: &LocalBackend,
    _id: ServiceGroupId,
    _rev: i64,
) -> Result<ServiceGroupView> {
    runner(backend, OperationId::ServiceGroupArchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn unarchive_service_group(
    backend: &LocalBackend,
    _id: ServiceGroupId,
    _rev: i64,
) -> Result<ServiceGroupView> {
    runner(backend, OperationId::ServiceGroupUnarchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn list_services(
    backend: &LocalBackend,
    _q: &ServiceQuery,
    _p: &PageRequest,
) -> Result<Page<ServiceView>> {
    runner(backend, OperationId::ServiceList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn service(backend: &LocalBackend, _id: ServiceId) -> Result<ServiceView> {
    runner(backend, OperationId::ServiceGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_service(
    backend: &LocalBackend,
    _r: &NewService,
    _key: Option<&IdempotencyKey>,
) -> Result<ServiceView> {
    runner(backend, OperationId::ServiceCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_service(
    backend: &LocalBackend,
    _id: ServiceId,
    _rev: i64,
    _p: &ServicePatch,
) -> Result<ServiceView> {
    runner(backend, OperationId::ServiceUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_service(
    backend: &LocalBackend,
    _id: ServiceId,
    _rev: i64,
) -> Result<ServiceView> {
    runner(backend, OperationId::ServiceArchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn unarchive_service(
    backend: &LocalBackend,
    _id: ServiceId,
    _rev: i64,
) -> Result<ServiceView> {
    runner(backend, OperationId::ServiceUnarchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn list_units(
    backend: &LocalBackend,
    _q: &CatalogQuery,
    _p: &PageRequest,
) -> Result<Page<UnitView>> {
    runner(backend, OperationId::UnitList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_unit(
    backend: &LocalBackend,
    _r: &NewUnit,
    _key: Option<&IdempotencyKey>,
    _ex: Execution,
) -> Result<Outcome<UnitView>> {
    runner(backend, OperationId::UnitCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_unit(
    backend: &LocalBackend,
    _id: UnitId,
    _rev: i64,
    _p: &UnitPatch,
    _ex: Execution,
) -> Result<Outcome<UnitView>> {
    runner(backend, OperationId::UnitUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_unit(
    backend: &LocalBackend,
    _id: UnitId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<UnitView>> {
    runner(backend, OperationId::UnitArchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn unarchive_unit(
    backend: &LocalBackend,
    _id: UnitId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<UnitView>> {
    runner(backend, OperationId::UnitUnarchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn list_ratios(
    backend: &LocalBackend,
    _q: &CatalogQuery,
    _p: &PageRequest,
) -> Result<Page<UnitRatioView>> {
    runner(backend, OperationId::RatioList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_ratio(
    backend: &LocalBackend,
    _r: &NewUnitRatio,
    _key: Option<&IdempotencyKey>,
    _ex: Execution,
) -> Result<Outcome<UnitRatioView>> {
    runner(backend, OperationId::RatioCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_ratio(
    backend: &LocalBackend,
    _id: UnitRatioId,
    _rev: i64,
    _p: &UnitRatioPatch,
    _ex: Execution,
) -> Result<Outcome<UnitRatioView>> {
    runner(backend, OperationId::RatioUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_ratio(
    backend: &LocalBackend,
    _id: UnitRatioId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<UnitRatioView>> {
    runner(backend, OperationId::RatioArchive)?;
    Err(BackendError::Unsupported)
}
