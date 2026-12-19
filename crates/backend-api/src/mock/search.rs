//! The search operations of the mock. The mock indexes nothing: a method
//! answers what a test queued, else `UNSUPPORTED`, once the query's limit is
//! judged as every backend judges it.

use super::*;

impl SearchBackend for MockBackend {
    fn search(&self, q: &SearchQuery) -> Result<SearchResults> {
        q.limit()?;
        self.scripted("search", &(q,))
    }
}

impl SearchAdmin for MockBackend {
    fn rebuild_search_index(
        &self,
        cancel: &CancelToken,
        _progress: &dyn ProgressSink,
    ) -> Result<RebuildReport> {
        self.scripted("rebuild_search_index", &(cancel,))
    }
}
