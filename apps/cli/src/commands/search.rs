//! `search`: the text is typed; the store that runs it owns the escaping
//! (FR-59, FR-61).

use wl_backend_api::{SearchBackend, SearchKind, SearchQuery, SearchText};

use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Search {
    /// Words to find; at most 256 characters and 8 words.
    text: String,
    /// client, project, job, quote, invoice, note or article; repeat for more
    /// than one. Without it, every kind.
    #[arg(long = "kind", value_name = "KIND", value_parser = search_kind)]
    kinds: Vec<SearchKind>,
    /// Also find archived records.
    #[arg(long)]
    include_archived: bool,
    /// Hits to return, 1 to 100; 50 when absent.
    #[arg(long)]
    limit: Option<u16>,
}

#[cfg(test)]
impl Search {
    pub const OPERATIONS: &[wl_backend_api::OperationId] =
        &[wl_backend_api::OperationId::SearchRecords];
}

fn search_kind(text: &str) -> Result<SearchKind, serde_json::Error> {
    serde_json::from_value(text.into())
}

impl Search {
    fn query(self) -> Result<SearchQuery, Failure> {
        Ok(SearchQuery {
            text: SearchText::new(&self.text)?,
            kinds: self.kinds,
            include_archived: self.include_archived,
            limit: self.limit,
        })
    }
}

pub fn run<B: SearchBackend>(backend: &B, search: Search) -> Result<Reply, Failure> {
    Reply::of(&backend.search(&search.query()?)?)
}
