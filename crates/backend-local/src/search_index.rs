//! The search index of the active dataset, composed for the backend (AD-36).
//!
//! The index is the derived file `<dataset>/derived/search.sqlite`; the stored
//! records it is built from are read through a read-only connection. Knowledgebase
//! text is the saved content of an article: the blob of the dataset named by its
//! hash, never a path of the Business root.

use wl_application::documents::{BlobState, BlobStore};
use wl_application::knowledge::{CmarkParser, MarkdownParser, plain_text};
use wl_application::search::{ArticleText, SearchService};
use wl_application::{DatasetLocation, ProfileCatalog};
use wl_backend_api::{BackendError, OperationId, Result, SearchKind};
use wl_persistence::{SqliteSearchIndex, SqliteSearchSource};

use crate::LocalBackend;
use crate::blobs::DatasetBlobs;

/// The article text of one dataset, from its content store.
pub(crate) struct DatasetArticleText {
    blobs: DatasetBlobs,
    parser: CmarkParser,
}

impl DatasetArticleText {
    pub(crate) fn new(location: &DatasetLocation) -> Self {
        Self {
            blobs: DatasetBlobs::new(location),
            parser: CmarkParser,
        }
    }
}

impl ArticleText for DatasetArticleText {
    /// `Ok(None)`: blob missing, or bytes not UTF-8 (the article is then found
    /// by title). `Err(Storage | BlobIntegrity)`: the read failed, or the stored
    /// hash is not a digest; the rebuild fails and is retried later.
    fn plain_text(&self, content_sha256: &str) -> Result<Option<String>> {
        let bytes = match self.blobs.get(content_sha256) {
            Ok(bytes) => bytes,
            Err(BackendError::InvalidValue) => return Err(BackendError::Storage),
            Err(error) => {
                return match self.blobs.state(content_sha256)? {
                    BlobState::Missing => Ok(None),
                    _ => Err(error),
                };
            }
        };
        let Ok(source) = String::from_utf8(bytes) else {
            return Ok(None);
        };
        Ok(Some(plain_text(&self.parser.parse(&source)?)))
    }
}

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
            source: SqliteSearchSource::new(
                active.location.database(),
                Some(Box::new(DatasetArticleText::new(&active.location))),
            ),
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
    fn fr_04_article_text_comes_only_from_the_content_store() {
        let work = tempfile::tempdir().unwrap();
        let location = DatasetLocation::new(work.path().join("dataset"));
        let blobs = DatasetBlobs::new(&location);
        let articles = DatasetArticleText::new(&location);
        let stored = blobs.put(b"# Title\n\nbody\n").unwrap();
        assert_eq!(
            articles.plain_text(&stored.sha256),
            Ok(Some("Title\nbody".to_owned()))
        );
        let binary = blobs.put(&[0xff, 0xfe]).unwrap();
        assert_eq!(articles.plain_text(&binary.sha256), Ok(None));
        assert_eq!(articles.plain_text(&"0".repeat(64)), Ok(None));
        // What `files/../../../x` would reach.
        std::fs::write(work.path().join("x"), b"outside").unwrap();
        assert_eq!(articles.plain_text("../../x"), Err(BackendError::Storage));
    }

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
