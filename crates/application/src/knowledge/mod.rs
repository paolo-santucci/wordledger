//! The knowledgebase (FR-69..FR-71).
//!
//! The ports its use cases need are object-safe, so a service holds them as
//! `&dyn` and the backend composes the concrete stores. The services live in
//! the files below, one owner each.

mod markdown;
mod ports;
mod service;

pub use markdown::{CmarkParser, plain_text};
pub use ports::{
    ArticleFiles, ArticleRecord, ArticleStore, MarkdownParser, StoredArticle, WriteOutcome,
};
pub use service::{ExternalEdit, KnowledgeService, SaveOutcome};

#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod service_tests;
