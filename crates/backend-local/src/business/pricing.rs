//! Prices, price resolution and item preview.

use wl_backend_api::{
    BackendError, CopyPrices, Execution, IdempotencyKey, ItemPreview, NewPrice, OperationId,
    Outcome, Page, PageRequest, PriceId, PriceKey, PricePatch, PriceQuery, PriceResolution,
    PriceView, PricingView, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_prices(
    backend: &LocalBackend,
    _q: &PriceQuery,
    _p: &PageRequest,
) -> Result<Page<PriceView>> {
    runner(backend, OperationId::PriceList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn price(backend: &LocalBackend, _id: PriceId) -> Result<PriceView> {
    runner(backend, OperationId::PriceGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_price(
    backend: &LocalBackend,
    _r: &NewPrice,
    _key: Option<&IdempotencyKey>,
    _ex: Execution,
) -> Result<Outcome<PriceView>> {
    runner(backend, OperationId::PriceCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_price(
    backend: &LocalBackend,
    _id: PriceId,
    _rev: i64,
    _p: &PricePatch,
    _ex: Execution,
) -> Result<Outcome<PriceView>> {
    runner(backend, OperationId::PriceUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn archive_price(
    backend: &LocalBackend,
    _id: PriceId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<PriceView>> {
    runner(backend, OperationId::PriceArchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn unarchive_price(
    backend: &LocalBackend,
    _id: PriceId,
    _rev: i64,
    _ex: Execution,
) -> Result<Outcome<PriceView>> {
    runner(backend, OperationId::PriceUnarchive)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn copy_prices_to_client(
    backend: &LocalBackend,
    _r: &CopyPrices,
    _key: Option<&IdempotencyKey>,
    _ex: Execution,
) -> Result<Outcome<Vec<PriceView>>> {
    runner(backend, OperationId::PriceCopyToClient)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn resolve_price(backend: &LocalBackend, _r: &PriceKey) -> Result<PriceResolution> {
    runner(backend, OperationId::PriceResolve)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn preview_item(backend: &LocalBackend, _r: &ItemPreview) -> Result<PricingView> {
    runner(backend, OperationId::PricePreviewItem)?;
    Err(BackendError::Unsupported)
}
