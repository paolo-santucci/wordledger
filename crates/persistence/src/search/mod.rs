//! The derived full-text search index and the reader of the records it is built
//! from (FR-61..FR-64, AD-36).
//!
//! The index lives in `<dataset>/derived/search.sqlite`. It is derived data: it
//! is never copied into a snapshot, an export or an archive, it can be deleted at
//! any time and is rebuilt from the stored records. Attachment contents are never
//! read. User text reaches the index only as a bound parameter, as FTS5 string
//! literals ([`query`]).

mod index;
mod query;
mod source;

pub use index::{DERIVED_DIRECTORY, INDEX_FILE, SqliteSearchIndex};
pub use source::SqliteSearchSource;

#[cfg(test)]
mod search_tests;
