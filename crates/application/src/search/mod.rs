//! Global search (FR-61..FR-64).
//!
//! The ports its use cases need are object-safe, so a service holds them as
//! `&dyn` and the backend composes the concrete stores. The services live in
//! the files below, one owner each.

mod ports;
mod service;

pub use ports::{
    ArticleText, IndexBatch, IndexMeta, IndexState, SearchDocument, SearchIndex, SearchSource,
    SourceBatch, SourceChange, SourceCursor,
};
pub use service::{CATCH_UP_LIMIT, CATCH_UP_PAGE, INDEX_FORMAT_VERSION, SCAN_PAGE, SearchService};

#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod service_tests;
