//! Global search over the business records (FR-59..FR-63).
//!
//! The query is typed text, never SQL or full-text syntax: the store that runs
//! it owns the escaping. [`SearchAdmin`] is the graphical interface's alone, so
//! the `search.rebuild` operation is hidden from the command line and MCP.

use serde::{Deserialize, Serialize};

use crate::{
    BackendError, CancelToken, ProgressSink, RecordRef, RequestProblem, Result, SearchText,
};

/// Hits returned when a query names no limit.
pub const DEFAULT_SEARCH_LIMIT: u16 = 50;
/// Most hits one query returns.
pub const MAX_SEARCH_LIMIT: u16 = 100;
/// Longest snippet of a hit, in characters.
pub const MAX_SNIPPET_CHARS: usize = 200;

/// What kind of record a hit is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchKind {
    Client,
    Project,
    Job,
    Quote,
    Invoice,
    Note,
    Article,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SearchQuery {
    pub text: SearchText,
    /// Empty means every kind the interface is offered.
    #[serde(default)]
    pub kinds: Vec<SearchKind>,
    #[serde(default)]
    pub include_archived: bool,
    /// 1..=100; 50 when absent.
    #[serde(default)]
    pub limit: Option<u16>,
}

impl SearchQuery {
    /// The number of hits to return.
    pub fn limit(&self) -> Result<u16> {
        match self.limit.unwrap_or(DEFAULT_SEARCH_LIMIT) {
            limit @ 1..=MAX_SEARCH_LIMIT => Ok(limit),
            _ => Err(BackendError::InvalidRequest(RequestProblem::PageSize)),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchHit {
    pub kind: SearchKind,
    pub record: RecordRef,
    pub title: String,
    /// Plain text of at most [`MAX_SNIPPET_CHARS`] characters.
    pub snippet: String,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SearchResults {
    pub hits: Vec<SearchHit>,
    /// More records matched than the limit let through.
    pub truncated: bool,
}

/// `OperationId::SearchRecords`: part of the external contract once the
/// backend composes it.
pub trait SearchBackend {
    /// `SEARCH_INDEX_REBUILDING` while the index is missing or far behind.
    fn search(&self, q: &SearchQuery) -> Result<SearchResults>;
}

/// What a rebuild of the search index did.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RebuildReport {
    pub documents: u64,
}

/// Search maintenance only the graphical interface runs.
pub trait SearchAdmin {
    /// `OperationId::SearchRebuild`
    fn rebuild_search_index(
        &self,
        cancel: &CancelToken,
        progress: &dyn ProgressSink,
    ) -> Result<RebuildReport>;
}
