//! The search service: it keeps the derived index in step with the dataset and
//! answers queries from it (FR-61..FR-64, AD-36).
//!
//! The index is never the source of truth. A missing, unfinished, foreign or
//! far-behind index is not repaired inside a query: the query answers
//! `SEARCH_INDEX_REBUILDING` and the composition runs [`SearchService::rebuild`] as an
//! executor job. Writes the index has not seen yet are caught up from the audit
//! trail before every query. No user text is interpreted here: the index owns
//! the escaping of the text it is given.

use std::collections::HashSet;

use wl_backend_api::{
    BackendError, CancelToken, RebuildReport, RecordRef, Result, SearchHit, SearchKind,
    SearchQuery, SearchResults,
};

use super::{IndexBatch, IndexMeta, IndexState, SearchIndex, SearchSource};

/// The format of the documents the index holds. A different stored value means
/// a rebuild.
pub const INDEX_FORMAT_VERSION: u32 = 2;
/// Audit entries read and applied at a time.
pub const CATCH_UP_PAGE: u32 = 500;
/// More audit entries than this behind the dataset: a rebuild is cheaper than
/// replaying them, and the query waits for it.
pub const CATCH_UP_LIMIT: u64 = 20_000;
/// Documents read and applied at a time during a rebuild.
pub const SCAN_PAGE: u32 = 500;

pub struct SearchService<'a> {
    index: &'a dyn SearchIndex,
    source: &'a dyn SearchSource,
}

impl<'a> SearchService<'a> {
    pub fn new(index: &'a dyn SearchIndex, source: &'a dyn SearchSource) -> Self {
        Self { index, source }
    }

    /// Hits for the query among the kinds the caller is offered. A kind that is
    /// not offered leaves no trace: it is neither a hit nor part of `truncated`.
    pub fn search(&self, query: &SearchQuery, offered: &[SearchKind]) -> Result<SearchResults> {
        let limit = query.limit()?;
        let kinds = permitted_kinds(&query.kinds, offered);
        if kinds.is_empty() {
            return Ok(SearchResults {
                hits: Vec::new(),
                truncated: false,
            });
        }
        self.catch_up()?;
        let mut hits: Vec<SearchHit> =
            self.index
                .query(&query.text, &kinds, query.include_archived, limit + 1)?;
        let truncated = hits.len() > usize::from(limit);
        hits.truncate(usize::from(limit));
        Ok(SearchResults { hits, truncated })
    }

    /// Whether the index must be rebuilt before it can answer.
    pub fn needs_rebuild(&self) -> Result<bool> {
        match self.ready() {
            Ok(_) => Ok(false),
            Err(BackendError::SearchIndexRebuilding) => Ok(true),
            Err(other) => Err(other),
        }
    }

    /// Applies the writes the index has not seen, from the audit trail.
    /// `SEARCH_INDEX_REBUILDING` when the index cannot be caught up.
    pub fn catch_up(&self) -> Result<()> {
        let (meta, latest) = self.ready()?;
        let mut watermark = meta.audit_watermark;
        while watermark < latest {
            let changes = self.source.changes_after(watermark, CATCH_UP_PAGE)?;
            let page_is_full = changes.len() >= CATCH_UP_PAGE as usize;
            let reached = changes.last().map_or(0, |change| change.seq);
            let next = if page_is_full {
                reached
            } else {
                latest.max(reached)
            };
            if next <= watermark {
                return Err(BackendError::Storage);
            }
            let batch = self.batch_for(&changes, next)?;
            self.index.apply(&batch)?;
            watermark = next;
        }
        Ok(())
    }

    /// Rebuilds the index from the stored records. Cancelling leaves the index
    /// unfinished, so it is not searched until a rebuild completes.
    pub fn rebuild(&self, cancel: &CancelToken) -> Result<RebuildReport> {
        let watermark = self.source.latest_audit_seq()?;
        self.index.reset(&IndexMeta {
            format_version: INDEX_FORMAT_VERSION,
            dataset_instance: self.source.dataset_instance()?,
            audit_watermark: watermark,
        })?;
        let (mut cursor, mut documents) = (None, 0_u64);
        loop {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            let page = self.source.scan(cursor.as_ref(), SCAN_PAGE)?;
            documents += page.documents.len() as u64;
            self.index.apply(&IndexBatch {
                upserts: page.documents,
                removals: Vec::new(),
                audit_watermark: watermark,
            })?;
            cursor = page.next;
            if cursor.is_none() {
                break;
            }
        }
        self.index.complete()?;
        // What was written while the scan ran.
        self.catch_up()?;
        Ok(RebuildReport { documents })
    }

    /// The index's meta and the dataset's latest audit entry, when the index can
    /// be caught up to it.
    fn ready(&self) -> Result<(IndexMeta, u64)> {
        let IndexState::Present(meta) = self.index.state()? else {
            return Err(BackendError::SearchIndexRebuilding);
        };
        let latest = self.source.latest_audit_seq()?;
        let current = meta.format_version == INDEX_FORMAT_VERSION
            && meta.dataset_instance == self.source.dataset_instance()?
            && meta.audit_watermark <= latest
            && latest - meta.audit_watermark <= CATCH_UP_LIMIT;
        if current {
            Ok((meta, latest))
        } else {
            Err(BackendError::SearchIndexRebuilding)
        }
    }

    /// One batch for the records the changes name, each once, in the order they
    /// first appear: replaced by their documents as they are now, or removed.
    fn batch_for(
        &self,
        changes: &[super::SourceChange],
        audit_watermark: u64,
    ) -> Result<IndexBatch> {
        let mut seen = HashSet::new();
        let mut batch = IndexBatch {
            upserts: Vec::new(),
            removals: Vec::new(),
            audit_watermark,
        };
        for change in changes {
            if !seen.insert(identity(&change.record)) {
                continue;
            }
            let documents = self.source.documents_of(&change.record)?;
            if documents.is_empty() {
                batch.removals.push(change.record.clone());
            } else {
                batch.upserts.extend(documents);
            }
        }
        Ok(batch)
    }
}

fn identity(record: &RecordRef) -> (&'static str, String) {
    (record.kind.code(), record.id.to_string())
}

/// The requested kinds the caller is offered; every offered kind when none is
/// requested.
fn permitted_kinds(requested: &[SearchKind], offered: &[SearchKind]) -> Vec<SearchKind> {
    if requested.is_empty() {
        return offered.to_vec();
    }
    requested
        .iter()
        .copied()
        .filter(|kind| offered.contains(kind))
        .collect()
}
