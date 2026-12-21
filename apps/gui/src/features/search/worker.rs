//! The search requests, run on the worker thread. The text goes to the backend
//! as typed: the store that runs it owns the escaping, and the interface never
//! builds a query of its own. The one request of `SearchAdmin`, the owner's
//! side of the records, rebuilds the index a query found missing.

use crate::messages::Failure;
use wl_backend_api::{
    CancelToken, OperationStage, ProgressSink, RebuildReport, SearchAdmin, SearchBackend,
    SearchQuery, SearchResults,
};

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Search(SearchQuery),
    Rebuild,
}

/// What the backend answered.
#[derive(Debug)]
pub enum Reply {
    Results(SearchResults),
    Rebuilt(
        #[allow(dead_code, reason = "the view shows no count; the tests read it")] RebuildReport,
    ),
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    match request {
        Request::Search(_) => true,
        Request::Rebuild => false,
    }
}

/// The build has no total, so there is no progress to show (C48).
struct NoProgress;

impl ProgressSink for NoProgress {
    fn stage(&self, _: OperationStage) {}
}

/// `cancel` is the token of the job: closing the window stops a build.
pub fn handle(
    backend: &impl SearchBackend,
    admin: &impl SearchAdmin,
    request: Request,
    cancel: &CancelToken,
) -> Result<Reply, Failure> {
    let reply = match request {
        Request::Search(query) => backend.search(&query).map(Reply::Results),
        Request::Rebuild => admin
            .rebuild_search_index(cancel, &NoProgress)
            .map(Reply::Rebuilt),
    };
    reply.map_err(Failure::from)
}
