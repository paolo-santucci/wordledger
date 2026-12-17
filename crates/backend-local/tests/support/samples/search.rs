//! Global search. The index is built by the owner, so the success is a query
//! over a ready index; the rebuild itself is the graphical interface's.

use wl_backend_api::{
    CancelToken, OperationStage, ProgressSink, SearchAdmin, SearchQuery, SearchText,
};

use super::*;

struct Silent;

impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

fn query(limit: Option<u16>) -> SearchQuery {
    SearchQuery {
        text: SearchText::new("synthetic").expect("a search text"),
        kinds: Vec::new(),
        include_archived: false,
        limit,
    }
}

pub(super) fn search(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::SearchRecords => {
            world.client();
            let rebuilt = world
                .gui
                .rebuild_search_index(&CancelToken::default(), &Silent);
            rebuilt.expect("the owner rebuilds the index");
            both(
                external(|b| b.search(&query(None)).map(drop)),
                external(|b| b.search(&query(Some(0))).map(drop)),
                BackendError::InvalidRequest(RequestProblem::PageSize),
            )
        }
        _ => unreachable!("{op:?} is not a search operation"),
    }
}
