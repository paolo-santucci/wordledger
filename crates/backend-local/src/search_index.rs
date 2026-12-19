//! The search index of the active dataset, composed for the backend (AD-36).
//!
//! The index is the derived file `<dataset>/derived/search.sqlite`; the stored
//! records it is built from are read through a read-only connection. Knowledgebase
//! text is read through an `ArticleText` port that the knowledgebase composition
//! supplies; until it does, an article is found by its title.

use wl_application::ProfileCatalog;
use wl_application::search::SearchService;
use wl_backend_api::{BackendError, OperationId, Result, SearchKind};
use wl_persistence::{SqliteSearchIndex, SqliteSearchSource};

use crate::LocalBackend;

/// The index and the source of one dataset.
pub(crate) struct DatasetSearch {
    index: SqliteSearchIndex,
    source: SqliteSearchSource,
}

impl DatasetSearch {
    pub(crate) fn open(backend: &LocalBackend) -> Result<Self> {
        let active = backend
            .catalog()
            .active()?
            .ok_or(BackendError::DatasetNotInitialized)?;
        Ok(Self {
            index: SqliteSearchIndex::for_dataset(&active.location),
            source: SqliteSearchSource::new(active.location.database(), None),
        })
    }

    pub(crate) fn service(&self) -> SearchService<'_> {
        SearchService::new(&self.index, &self.source)
    }
}

const EVERY_KIND: [SearchKind; 7] = [
    SearchKind::Client,
    SearchKind::Project,
    SearchKind::Job,
    SearchKind::Quote,
    SearchKind::Invoice,
    SearchKind::Note,
    SearchKind::Article,
];

/// The list operations a caller must be offered to see hits of `kind`. A note
/// belongs to a client or to a job, so it needs both lists.
fn required_lists(kind: SearchKind) -> &'static [OperationId] {
    match kind {
        SearchKind::Client => &[OperationId::ClientList],
        SearchKind::Project => &[OperationId::ProjectList],
        SearchKind::Job => &[OperationId::JobList],
        SearchKind::Quote => &[OperationId::QuoteList],
        SearchKind::Invoice => &[OperationId::InvoiceList],
        SearchKind::Note => &[OperationId::ClientList, OperationId::JobList],
        SearchKind::Article => &[OperationId::KbList],
    }
}

/// The kinds of hit a caller offered `operations` may see.
pub(crate) fn offered_kinds(operations: &[OperationId]) -> Vec<SearchKind> {
    EVERY_KIND
        .into_iter()
        .filter(|kind| {
            required_lists(*kind)
                .iter()
                .all(|list| operations.contains(list))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fr_other_01_a_kind_needs_its_list_operation() {
        let without_quotes: Vec<OperationId> = OperationId::ALL
            .iter()
            .copied()
            .filter(|op| *op != OperationId::QuoteList)
            .collect();
        let offered = offered_kinds(&without_quotes);
        assert!(!offered.contains(&SearchKind::Quote));
        assert_eq!(offered.len(), EVERY_KIND.len() - 1);
        assert_eq!(offered_kinds(OperationId::ALL), EVERY_KIND.to_vec());
        assert!(offered_kinds(&[]).is_empty());
    }

    #[test]
    fn a_note_needs_both_the_client_and_the_job_list() {
        let only_clients = offered_kinds(&[OperationId::ClientList]);
        assert_eq!(only_clients, vec![SearchKind::Client]);
        let both = offered_kinds(&[OperationId::ClientList, OperationId::JobList]);
        assert!(both.contains(&SearchKind::Note));
    }
}
