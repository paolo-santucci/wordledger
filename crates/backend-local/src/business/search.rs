//! Global search over the local profile (FR-61..FR-64, AD-36).
//!
//! A search is caught up from the audit trail by the application service before
//! it answers, so a committed write is found at the next search. A missing or
//! far-behind index answers `SEARCH_INDEX_REBUILDING`; only the owner's
//! interface rebuilds it, as a job.

use wl_application::AccessGate;
use wl_backend_api::{
    CancelToken, OperationId, RebuildReport, Result, SearchKind, SearchQuery, SearchResults,
};

use crate::search_index::{DatasetSearch, offered_kinds};
use crate::{Caller, LocalBackend};

pub(super) fn search(backend: &LocalBackend, q: &SearchQuery) -> Result<SearchResults> {
    backend.precheck(OperationId::SearchRecords)?;
    q.limit()?;
    let offered = offered(backend)?;
    backend
        .gate()
        .guarded(OperationId::SearchRecords, &[], |_| {
            DatasetSearch::open(backend)?.service().search(q, &offered)
        })
}

pub(super) fn rebuild_search_index(
    backend: &LocalBackend,
    cancel: &CancelToken,
) -> Result<RebuildReport> {
    backend.precheck(OperationId::SearchRebuild)?;
    backend
        .gate()
        .guarded(OperationId::SearchRebuild, &[], |_| {
            DatasetSearch::open(backend)?.service().rebuild(cancel)
        })
}

/// The kinds of hit this caller is offered: the owner every one, an external
/// interface those whose list operation the policy offers it right now.
fn offered(backend: &LocalBackend) -> Result<Vec<SearchKind>> {
    match backend.caller {
        Caller::Gui | Caller::Diagnostics => Ok(offered_kinds(OperationId::ALL)),
        Caller::External(interface) => Ok(offered_kinds(&backend.offered(interface)?)),
    }
}
