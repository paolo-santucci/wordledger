//! The ports of the knowledgebase. A stored path is relative to the Business
//! root and is a `RelPath`: no other path crosses a port.

use wl_backend_api::{ArticleBlock, ArticleId, FileEntryId, Page, PageRequest, Result};
use wl_domain::files::RelPath;

use crate::AuditEntry;

/// What a save replaces in an article.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArticleRecord {
    pub parent: Option<ArticleId>,
    pub title: String,
    /// The folded title that is unique among siblings.
    pub title_fold: String,
    /// The Markdown file under `Knowledgebase/`.
    pub file: RelPath,
    /// The SHA-256 of the file as last saved, lowercase hex.
    pub content_sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredArticle {
    pub id: ArticleId,
    pub revision: i64,
    pub record: ArticleRecord,
    pub sort_order: i64,
    pub attachments: Vec<FileEntryId>,
}

/// Article persistence. Writes are revision-checked (`REVISION_CONFLICT`) and
/// commit with their audit row.
pub trait ArticleStore: Send + Sync {
    /// The children of `parent`, or the top of the tree, in sort order.
    fn children(
        &self,
        parent: Option<ArticleId>,
        page: &PageRequest,
    ) -> Result<Page<StoredArticle>>;
    /// `NOT_FOUND` if there is no such article.
    fn get(&self, id: ArticleId) -> Result<StoredArticle>;
    /// The sibling of `parent` with this folded title, if any.
    fn sibling(&self, parent: Option<ArticleId>, title_fold: &str) -> Result<Option<ArticleId>>;
    /// The ancestors of `id`, nearest first; the service refuses a cycle.
    fn ancestors(&self, id: ArticleId) -> Result<Vec<ArticleId>>;
    /// `KB_TITLE_TAKEN` when a sibling has the folded title.
    fn insert(
        &self,
        id: ArticleId,
        record: &ArticleRecord,
        audit: AuditEntry,
    ) -> Result<StoredArticle>;
    fn replace(
        &self,
        id: ArticleId,
        expected_revision: i64,
        record: &ArticleRecord,
        audit: AuditEntry,
    ) -> Result<StoredArticle>;
    /// Removes the article and every article below it; returns what was removed.
    fn delete_subtree(
        &self,
        id: ArticleId,
        expected_revision: i64,
        audit: AuditEntry,
    ) -> Result<Vec<StoredArticle>>;
    /// Registers an existing file entry as an attachment.
    fn attach(
        &self,
        id: ArticleId,
        expected_revision: i64,
        file: FileEntryId,
        audit: AuditEntry,
    ) -> Result<StoredArticle>;
}

/// What writing an article file did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WriteOutcome {
    Written {
        sha256: String,
    },
    /// The file is not what the caller expected; nothing was written.
    Changed {
        on_disk_sha256: Option<String>,
    },
}

/// The article files of the Business root, through the managed filesystem.
pub trait ArticleFiles: Send + Sync {
    /// `FILE_MISSING` when nothing is there.
    fn read(&self, path: &RelPath) -> Result<Vec<u8>>;
    /// The SHA-256 of the file, lowercase hex; `None` when nothing is there.
    fn hash(&self, path: &RelPath) -> Result<Option<String>>;
    /// Writes `bytes` only if the file still hashes to `replacing`, or does not
    /// exist when that is `None`. A link is never followed.
    fn write(&self, path: &RelPath, bytes: &[u8], replacing: Option<&str>) -> Result<WriteOutcome>;
    /// Moves the file to the trash; an unavailable trash deletes nothing.
    fn trash(&self, path: &RelPath) -> Result<()>;
}

/// Turns Markdown into typed blocks. Raw HTML becomes text and no link is
/// opened.
pub trait MarkdownParser: Send + Sync {
    fn parse(&self, source: &str) -> Result<Vec<ArticleBlock>>;
}
