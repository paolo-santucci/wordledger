//! The search service over in-memory fakes of its two ports (FR-61, FR-62).

use std::sync::Mutex;

use wl_backend_api::{
    BackendError, CancelToken, RecordId, RecordKind, RecordRef, RequestProblem, Result, SearchHit,
    SearchKind, SearchQuery, SearchText,
};

use super::{
    CATCH_UP_LIMIT, INDEX_FORMAT_VERSION, IndexBatch, IndexMeta, IndexState, SearchDocument,
    SearchIndex, SearchService, SearchSource, SourceBatch, SourceChange, SourceCursor,
};

const INSTANCE: &str = "dataset-a";

fn record(n: u8) -> RecordRef {
    RecordRef {
        kind: RecordKind::Client,
        id: RecordId::from_bytes([n; 16]),
        code: None,
        number: None,
    }
}

fn same(a: &RecordRef, b: &RecordRef) -> bool {
    a.kind == b.kind && a.id == b.id
}

fn doc(kind: SearchKind, n: u8, title: &str, archived: bool) -> SearchDocument {
    SearchDocument {
        kind,
        record: record(n),
        title: title.to_owned(),
        body: String::new(),
        archived,
    }
}

#[derive(Default)]
struct IndexInner {
    meta: Option<IndexMeta>,
    building: bool,
    docs: Vec<SearchDocument>,
}

#[derive(Default)]
struct FakeIndex(Mutex<IndexInner>);

impl FakeIndex {
    fn present(instance: &str, watermark: u64) -> Self {
        let meta = IndexMeta {
            format_version: INDEX_FORMAT_VERSION,
            dataset_instance: instance.to_owned(),
            audit_watermark: watermark,
        };
        Self(Mutex::new(IndexInner {
            meta: Some(meta),
            ..IndexInner::default()
        }))
    }

    fn watermark(&self) -> u64 {
        self.0
            .lock()
            .unwrap()
            .meta
            .as_ref()
            .map_or(0, |meta| meta.audit_watermark)
    }
}

impl SearchIndex for FakeIndex {
    fn state(&self) -> Result<IndexState> {
        let inner = self.0.lock().unwrap();
        Ok(match (&inner.meta, inner.building) {
            (None, _) => IndexState::Missing,
            (Some(_), true) => IndexState::Building,
            (Some(meta), false) => IndexState::Present(meta.clone()),
        })
    }

    fn reset(&self, meta: &IndexMeta) -> Result<()> {
        let mut inner = self.0.lock().unwrap();
        inner.docs.clear();
        inner.meta = Some(meta.clone());
        inner.building = true;
        Ok(())
    }

    fn complete(&self) -> Result<()> {
        self.0.lock().unwrap().building = false;
        Ok(())
    }

    fn apply(&self, batch: &IndexBatch) -> Result<()> {
        let mut inner = self.0.lock().unwrap();
        let touched: Vec<&RecordRef> = batch
            .removals
            .iter()
            .chain(batch.upserts.iter().map(|d| &d.record))
            .collect();
        inner
            .docs
            .retain(|d| !touched.iter().any(|r| same(r, &d.record)));
        inner.docs.extend(batch.upserts.iter().cloned());
        if let Some(meta) = inner.meta.as_mut() {
            meta.audit_watermark = batch.audit_watermark;
        }
        Ok(())
    }

    fn query(
        &self,
        text: &SearchText,
        kinds: &[SearchKind],
        include_archived: bool,
        limit: u16,
    ) -> Result<Vec<SearchHit>> {
        let needle = text.as_str().to_lowercase();
        let inner = self.0.lock().unwrap();
        Ok(inner
            .docs
            .iter()
            .filter(|d| d.title.to_lowercase().contains(&needle))
            .filter(|d| kinds.is_empty() || kinds.contains(&d.kind))
            .filter(|d| include_archived || !d.archived)
            .take(usize::from(limit))
            .map(|d| SearchHit {
                kind: d.kind,
                record: d.record.clone(),
                title: d.title.clone(),
                snippet: String::new(),
                archived: d.archived,
            })
            .collect())
    }
}

#[derive(Default)]
struct SourceInner {
    instance: String,
    audit: Vec<SourceChange>,
    docs: Vec<SearchDocument>,
    latest_override: Option<u64>,
}

struct FakeSource(Mutex<SourceInner>);

impl FakeSource {
    fn new(docs: Vec<SearchDocument>) -> Self {
        Self(Mutex::new(SourceInner {
            instance: INSTANCE.to_owned(),
            docs,
            ..SourceInner::default()
        }))
    }

    /// A write: the record's documents become `docs` and the audit trail grows.
    fn write(&self, n: u8, docs: Vec<SearchDocument>) {
        let mut inner = self.0.lock().unwrap();
        let target = record(n);
        inner.docs.retain(|d| !same(&d.record, &target));
        inner.docs.extend(docs);
        let seq = inner.audit.last().map_or(0, |change| change.seq) + 1;
        inner.audit.push(SourceChange {
            seq,
            record: target,
        });
    }

    fn override_latest(&self, seq: u64) {
        self.0.lock().unwrap().latest_override = Some(seq);
    }
}

impl SearchSource for FakeSource {
    fn dataset_instance(&self) -> Result<String> {
        Ok(self.0.lock().unwrap().instance.clone())
    }

    fn latest_audit_seq(&self) -> Result<u64> {
        let inner = self.0.lock().unwrap();
        Ok(inner
            .latest_override
            .unwrap_or_else(|| inner.audit.last().map_or(0, |change| change.seq)))
    }

    fn changes_after(&self, after: u64, limit: u32) -> Result<Vec<SourceChange>> {
        let inner = self.0.lock().unwrap();
        Ok(inner
            .audit
            .iter()
            .filter(|change| change.seq > after)
            .take(limit as usize)
            .cloned()
            .collect())
    }

    fn documents_of(&self, target: &RecordRef) -> Result<Vec<SearchDocument>> {
        let inner = self.0.lock().unwrap();
        Ok(inner
            .docs
            .iter()
            .filter(|d| same(&d.record, target))
            .cloned()
            .collect())
    }

    /// Two documents a page, so that a rebuild takes several calls.
    fn scan(&self, cursor: Option<&SourceCursor>, _limit: u32) -> Result<SourceBatch> {
        let inner = self.0.lock().unwrap();
        let start: usize = cursor.map_or(0, |c| c.0.parse().unwrap());
        let end = (start + 2).min(inner.docs.len());
        Ok(SourceBatch {
            documents: inner.docs[start..end].to_vec(),
            next: (end < inner.docs.len()).then(|| SourceCursor(end.to_string())),
        })
    }
}

fn query(text: &str) -> SearchQuery {
    SearchQuery {
        text: SearchText::new(text).unwrap(),
        kinds: vec![],
        include_archived: false,
        limit: None,
    }
}

const ALL: [SearchKind; 3] = [SearchKind::Client, SearchKind::Invoice, SearchKind::Note];

fn titles(hits: &[SearchHit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.title.as_str()).collect()
}

fn catalogue() -> FakeSource {
    FakeSource::new(vec![
        doc(SearchKind::Client, 1, "Acme Srl", false),
        doc(SearchKind::Client, 2, "Acme Old", true),
        doc(SearchKind::Client, 3, "Borsa", false),
        doc(SearchKind::Invoice, 4, "Acme invoice", false),
        doc(SearchKind::Note, 5, "Acme note", false),
    ])
}

#[test]
fn fr_other_01_rebuild_missing_index() {
    let (index, source) = (FakeIndex::default(), catalogue());
    let service = SearchService::new(&index, &source);

    let refused = service.search(&query("acme"), &ALL);
    assert!(matches!(refused, Err(BackendError::SearchIndexRebuilding)));
    assert!(service.needs_rebuild().unwrap());

    let report = service.rebuild(&CancelToken::default()).unwrap();
    assert_eq!(report.documents, 5);
    assert!(!service.needs_rebuild().unwrap());
    let first = service.search(&query("acme"), &ALL).unwrap();
    assert_eq!(first.hits.len(), 3);

    // Rebuilding again gives the same hits.
    service.rebuild(&CancelToken::default()).unwrap();
    let again = service.search(&query("acme"), &ALL).unwrap();
    assert_eq!(first, again);
}

#[test]
fn fr_other_01_rebuild_foreign_instance_and_format() {
    let source = catalogue();
    let foreign = FakeIndex::present("another", 0);
    assert!(matches!(
        SearchService::new(&foreign, &source).search(&query("acme"), &ALL),
        Err(BackendError::SearchIndexRebuilding)
    ));

    let old_format = FakeIndex::present(INSTANCE, 0);
    old_format
        .0
        .lock()
        .unwrap()
        .meta
        .as_mut()
        .unwrap()
        .format_version += 1;
    assert!(
        SearchService::new(&old_format, &source)
            .needs_rebuild()
            .unwrap()
    );

    let service = SearchService::new(&foreign, &source);
    service.rebuild(&CancelToken::default()).unwrap();
    assert!(service.search(&query("acme"), &ALL).is_ok());
}

#[test]
fn an_index_ahead_of_the_dataset_or_far_behind_is_rebuilt() {
    let source = catalogue();
    source.write(1, vec![doc(SearchKind::Client, 1, "Acme Srl", false)]);
    let ahead = FakeIndex::present(INSTANCE, 50);
    assert!(SearchService::new(&ahead, &source).needs_rebuild().unwrap());

    source.override_latest(CATCH_UP_LIMIT + 10);
    let behind = FakeIndex::present(INSTANCE, 0);
    assert!(
        SearchService::new(&behind, &source)
            .needs_rebuild()
            .unwrap()
    );
}

#[test]
fn fr_other_01_cancelled_rebuild_stays_unsearchable() {
    let (index, source) = (FakeIndex::default(), catalogue());
    let service = SearchService::new(&index, &source);
    let cancel = CancelToken::default();
    cancel.cancel();
    assert!(matches!(
        service.rebuild(&cancel),
        Err(BackendError::Cancelled)
    ));
    assert!(matches!(index.state().unwrap(), IndexState::Building));
    assert!(matches!(
        service.search(&query("acme"), &ALL),
        Err(BackendError::SearchIndexRebuilding)
    ));
}

#[test]
fn fr_other_01_catch_up_after_writes() {
    let (index, source) = (FakeIndex::default(), catalogue());
    let service = SearchService::new(&index, &source);
    service.rebuild(&CancelToken::default()).unwrap();

    source.write(6, vec![doc(SearchKind::Client, 6, "Zeta Spa", false)]);
    source.write(3, vec![doc(SearchKind::Client, 3, "Borsa Zeta", false)]);
    source.write(1, vec![]);
    let found = service.search(&query("zeta"), &ALL).unwrap();
    assert_eq!(titles(&found.hits), ["Zeta Spa", "Borsa Zeta"]);
    assert_eq!(index.watermark(), 3);
    // The record that lost every document is gone.
    let acme = service.search(&query("acme"), &ALL).unwrap();
    assert!(!acme.hits.iter().any(|hit| hit.title == "Acme Srl"));
}

#[test]
fn the_watermark_advances_over_changes_that_name_no_document() {
    let (index, source) = (FakeIndex::default(), catalogue());
    let service = SearchService::new(&index, &source);
    service.rebuild(&CancelToken::default()).unwrap();
    source.override_latest(7);
    service.catch_up().unwrap();
    assert_eq!(index.watermark(), 7);
}

#[test]
fn fr_other_01_archived() {
    let (index, source) = (FakeIndex::default(), catalogue());
    let service = SearchService::new(&index, &source);
    service.rebuild(&CancelToken::default()).unwrap();

    let without = service.search(&query("old"), &ALL).unwrap();
    assert!(without.hits.is_empty());
    let mut with = query("old");
    with.include_archived = true;
    let with = service.search(&with, &ALL).unwrap();
    assert_eq!(titles(&with.hits), ["Acme Old"]);
    assert!(with.hits[0].archived);
}

#[test]
fn kinds_the_caller_is_not_offered_are_dropped_without_a_trace() {
    let (index, source) = (FakeIndex::default(), catalogue());
    let service = SearchService::new(&index, &source);
    service.rebuild(&CancelToken::default()).unwrap();

    let offered = [SearchKind::Client];
    let hits = service.search(&query("acme"), &offered).unwrap();
    assert_eq!(titles(&hits.hits), ["Acme Srl"]);
    assert!(!hits.truncated);

    // Asking for a kind that is not offered is the same as asking for nothing.
    let mut asking = query("acme");
    asking.kinds = vec![SearchKind::Invoice];
    let none = service.search(&asking, &offered).unwrap();
    assert!(none.hits.is_empty() && !none.truncated);

    // Nothing offered answers before the index is even looked at.
    let empty = FakeIndex::default();
    let nothing = SearchService::new(&empty, &source)
        .search(&query("acme"), &[])
        .unwrap();
    assert!(nothing.hits.is_empty() && !nothing.truncated);
}

#[test]
fn the_limit_bounds_the_hits_and_sets_truncated() {
    let docs = (1..=5)
        .map(|n| doc(SearchKind::Client, n, "Acme", false))
        .collect();
    let (index, source) = (FakeIndex::default(), FakeSource::new(docs));
    let service = SearchService::new(&index, &source);
    service.rebuild(&CancelToken::default()).unwrap();

    let mut limited = query("acme");
    limited.limit = Some(2);
    let page = service.search(&limited, &ALL).unwrap();
    assert_eq!((page.hits.len(), page.truncated), (2, true));

    limited.limit = Some(5);
    let page = service.search(&limited, &ALL).unwrap();
    assert_eq!((page.hits.len(), page.truncated), (5, false));

    limited.limit = Some(101);
    assert!(matches!(
        service.search(&limited, &ALL),
        Err(BackendError::InvalidRequest(RequestProblem::PageSize))
    ));
    limited.limit = Some(0);
    assert!(service.search(&limited, &ALL).is_err());
}
