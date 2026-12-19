//! The ports of global search. The index is derived data: it can be deleted
//! and rebuilt from the stored records, so nothing here is ever the only copy
//! of a fact. No user text reaches the index syntax: the index owns the
//! escaping of the query it is given.

use wl_backend_api::{RecordRef, Result, SearchHit, SearchKind, SearchText};

/// What the index stores for one searchable text of a record. A record may have
/// several (a client and its notes); attachment contents are never one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SearchDocument {
    pub kind: SearchKind,
    pub record: RecordRef,
    /// Shown with the hit, and searched. A `Note` is the exception: its title
    /// is the label of the record it belongs to, and only its body is searched.
    pub title: String,
    pub body: String,
    /// The record is archived: it is found only when the query asks for it.
    pub archived: bool,
}

/// What an index says about itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexMeta {
    pub format_version: u32,
    /// The dataset the index was built from; another one means a rebuild.
    pub dataset_instance: String,
    /// The last audit entry the index has seen.
    pub audit_watermark: u64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IndexState {
    /// No file, or a file that is not an index of this format: rebuild it.
    Missing,
    /// A rebuild started and did not finish: the documents are incomplete, so
    /// nothing may be searched until `complete` runs.
    Building,
    Present(IndexMeta),
}

/// Changes that become visible together with the new watermark, or not at all.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexBatch {
    /// Replace every document of these records' kinds and identities.
    pub upserts: Vec<SearchDocument>,
    /// Drop every document of these records.
    pub removals: Vec<RecordRef>,
    pub audit_watermark: u64,
}

/// The derived full-text index.
pub trait SearchIndex: Send + Sync {
    fn state(&self) -> Result<IndexState>;
    /// Empties the index and records `meta`; the start of a rebuild. The state
    /// is `Building` until `complete`.
    fn reset(&self, meta: &IndexMeta) -> Result<()>;
    /// Marks a rebuilt index as searchable.
    fn complete(&self) -> Result<()>;
    fn apply(&self, batch: &IndexBatch) -> Result<()>;
    /// At most `limit` hits, best first, among `kinds` (all of them when
    /// empty). The text is escaped by the index, never interpreted.
    fn query(
        &self,
        text: &SearchText,
        kinds: &[SearchKind],
        include_archived: bool,
        limit: u16,
    ) -> Result<Vec<SearchHit>>;
}

/// A record whose text may have changed, as the audit trail names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceChange {
    pub seq: u64,
    pub record: RecordRef,
}

/// Where a scan of every searchable record stopped. Opaque to the service.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceCursor(pub String);

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceBatch {
    pub documents: Vec<SearchDocument>,
    /// `None` once the scan is complete.
    pub next: Option<SourceCursor>,
}

/// The plain text of a knowledgebase article, from the content hash of the file
/// last saved. The article files are managed files, so the composition that owns
/// them supplies this; Markdown is reduced to text there.
pub trait ArticleText: Send + Sync {
    /// `None` when the file is missing: the article is then found by title only.
    fn plain_text(&self, content_sha256: &str) -> Result<Option<String>>;
}

/// Reads the authoritative records the index is derived from.
pub trait SearchSource: Send + Sync {
    /// Identifies this dataset; an index built for another one is rebuilt.
    fn dataset_instance(&self) -> Result<String>;
    fn latest_audit_seq(&self) -> Result<u64>;
    /// The records named by audit entries after `after`, oldest first, at most
    /// `limit`.
    fn changes_after(&self, after: u64, limit: u32) -> Result<Vec<SourceChange>>;
    /// The documents of one record as it is now; none when it is gone.
    fn documents_of(&self, record: &RecordRef) -> Result<Vec<SearchDocument>>;
    /// Every searchable document, in pages, for a rebuild.
    fn scan(&self, cursor: Option<&SourceCursor>, limit: u32) -> Result<SourceBatch>;
}
