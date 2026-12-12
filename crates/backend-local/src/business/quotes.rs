//! Quotations and their conversion into work.

use wl_backend_api::{
    BackendError, ConversionTarget, ConversionView, IdempotencyKey, NewQuote, OperationId, Page,
    PageRequest, QuoteDecision, QuoteId, QuotePatch, QuoteQuery, QuoteRow, QuoteView, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_quotes(
    backend: &LocalBackend,
    _q: &QuoteQuery,
    _p: &PageRequest,
) -> Result<Page<QuoteRow>> {
    runner(backend, OperationId::QuoteList)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn quote(backend: &LocalBackend, _id: QuoteId) -> Result<QuoteView> {
    runner(backend, OperationId::QuoteGet)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn create_quote(
    backend: &LocalBackend,
    _r: &NewQuote,
    _key: Option<&IdempotencyKey>,
) -> Result<QuoteView> {
    runner(backend, OperationId::QuoteCreate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn update_quote(
    backend: &LocalBackend,
    _id: QuoteId,
    _rev: i64,
    _p: &QuotePatch,
) -> Result<QuoteView> {
    runner(backend, OperationId::QuoteUpdate)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn decide_quote(
    backend: &LocalBackend,
    _id: QuoteId,
    _rev: i64,
    _d: QuoteDecision,
) -> Result<QuoteView> {
    runner(backend, OperationId::QuoteDecide)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn clone_quote(
    backend: &LocalBackend,
    _id: QuoteId,
    _key: Option<&IdempotencyKey>,
) -> Result<QuoteView> {
    runner(backend, OperationId::QuoteClone)?;
    Err(BackendError::Unsupported)
}

pub(crate) fn convert_quote(
    backend: &LocalBackend,
    _id: QuoteId,
    _rev: i64,
    _to: ConversionTarget,
    _key: Option<&IdempotencyKey>,
) -> Result<ConversionView> {
    runner(backend, OperationId::QuoteConvert)?;
    Err(BackendError::Unsupported)
}
