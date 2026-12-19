//! The search requests, run on the worker thread. The text goes to the backend
//! as typed: the store that runs it owns the escaping, and the interface never
//! builds a query of its own. `SearchAdmin` (the index rebuild) is the owner's
//! side of the records and has no request here.

use crate::messages::Failure;
use wl_backend_api::{SearchAdmin, SearchBackend, SearchQuery, SearchResults};

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Search(SearchQuery),
}

/// What the backend answered.
#[derive(Debug)]
pub enum Reply {
    Results(SearchResults),
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    match request {
        Request::Search(_) => true,
    }
}

pub fn handle(
    backend: &impl SearchBackend,
    _: &impl SearchAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    match request {
        Request::Search(query) => backend
            .search(&query)
            .map(Reply::Results)
            .map_err(Failure::from),
    }
}
