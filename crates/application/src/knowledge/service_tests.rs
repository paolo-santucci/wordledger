//! The knowledgebase service against in-memory ports (FR-69..FR-71).

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

use wl_backend_api::{
    ArticleBlock, ArticleId, BackendError, Execution, FileEntryId, OperationId, Outcome, Page,
    PageRequest, PlanToken, Result, RuleViolation, SaveArticle, Serialize,
};
use wl_domain::files::RelPath;
use wl_domain::{FixedClock, IdSource, RecordId, UtcTimestamp};

use super::*;
use crate::{AuditActor, AuditEntry, Fingerprinter};

fn rid(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn digest(bytes: &[u8]) -> String {
    let hash = bytes.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}").repeat(4)
}

struct TextDigest;

impl Fingerprinter for TextDigest {
    fn of<T: Serialize + ?Sized>(&self, value: &T) -> Result<String> {
        Ok(digest(serde_json::to_string(value).unwrap().as_bytes()))
    }
}

/// Ids 1, 2, 3 in order.
struct Ids(AtomicU8);

impl IdSource for Ids {
    fn next_id(&self) -> RecordId {
        rid(self.0.fetch_add(1, Ordering::SeqCst) + 1)
    }
}

#[derive(Default)]
struct Files {
    blobs: Mutex<BTreeMap<String, Vec<u8>>>,
    writes: Mutex<usize>,
    trashed: Mutex<Vec<String>>,
}

impl Files {
    fn text(&self, path: &RelPath) -> Option<String> {
        let blobs = self.blobs.lock().unwrap();
        blobs
            .get(path.as_str())
            .map(|bytes| String::from_utf8(bytes.clone()).unwrap())
    }

    /// What an editor outside the app does.
    fn edit_outside(&self, path: &RelPath, text: &str) {
        self.blobs
            .lock()
            .unwrap()
            .insert(path.as_str().to_owned(), text.as_bytes().to_vec());
    }
}

impl ArticleFiles for Files {
    fn read(&self, path: &RelPath) -> Result<Vec<u8>> {
        let blobs = self.blobs.lock().unwrap();
        blobs
            .get(path.as_str())
            .cloned()
            .ok_or(BackendError::FileMissing)
    }

    fn hash(&self, path: &RelPath) -> Result<Option<String>> {
        let blobs = self.blobs.lock().unwrap();
        Ok(blobs.get(path.as_str()).map(|bytes| digest(bytes)))
    }

    fn write(&self, path: &RelPath, bytes: &[u8], replacing: Option<&str>) -> Result<WriteOutcome> {
        let mut blobs = self.blobs.lock().unwrap();
        let on_disk = blobs.get(path.as_str()).map(|current| digest(current));
        if on_disk.as_deref() != replacing {
            return Ok(WriteOutcome::Changed {
                on_disk_sha256: on_disk,
            });
        }
        blobs.insert(path.as_str().to_owned(), bytes.to_vec());
        *self.writes.lock().unwrap() += 1;
        Ok(WriteOutcome::Written {
            sha256: digest(bytes),
        })
    }

    fn trash(&self, path: &RelPath) -> Result<()> {
        self.blobs.lock().unwrap().remove(path.as_str());
        self.trashed.lock().unwrap().push(path.as_str().to_owned());
        Ok(())
    }
}

#[derive(Default)]
struct Store {
    rows: Mutex<Vec<StoredArticle>>,
    audits: Mutex<Vec<AuditEntry>>,
}

impl Store {
    fn sibling_of(&self, parent: Option<ArticleId>, fold: &str) -> Option<ArticleId> {
        let rows = self.rows.lock().unwrap();
        rows.iter()
            .find(|row| row.record.parent == parent && row.record.title_fold == fold)
            .map(|row| row.id)
    }
}

impl ArticleStore for Store {
    fn children(&self, parent: Option<ArticleId>, _: &PageRequest) -> Result<Page<StoredArticle>> {
        let rows = self.rows.lock().unwrap();
        Ok(Page {
            rows: rows
                .iter()
                .filter(|row| row.record.parent == parent)
                .cloned()
                .collect(),
            next: None,
            total: None,
        })
    }

    fn get(&self, id: ArticleId) -> Result<StoredArticle> {
        let rows = self.rows.lock().unwrap();
        rows.iter()
            .find(|row| row.id == id)
            .cloned()
            .ok_or(BackendError::NotFound)
    }

    fn sibling(&self, parent: Option<ArticleId>, title_fold: &str) -> Result<Option<ArticleId>> {
        Ok(self.sibling_of(parent, title_fold))
    }

    fn ancestors(&self, id: ArticleId) -> Result<Vec<ArticleId>> {
        let mut chain = Vec::new();
        let mut at = self.get(id)?.record.parent;
        while let Some(parent) = at {
            chain.push(parent);
            at = self.get(parent)?.record.parent;
        }
        Ok(chain)
    }

    fn insert(
        &self,
        id: ArticleId,
        record: &ArticleRecord,
        audit: AuditEntry,
    ) -> Result<StoredArticle> {
        if self.sibling_of(record.parent, &record.title_fold).is_some() {
            return Err(BackendError::KbTitleTaken);
        }
        let stored = StoredArticle {
            id,
            revision: 0,
            record: record.clone(),
            sort_order: 0,
            attachments: Vec::new(),
        };
        self.rows.lock().unwrap().push(stored.clone());
        self.audits.lock().unwrap().push(audit);
        Ok(stored)
    }

    fn replace(
        &self,
        id: ArticleId,
        expected_revision: i64,
        record: &ArticleRecord,
        audit: AuditEntry,
    ) -> Result<StoredArticle> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|row| row.id == id)
            .ok_or(BackendError::NotFound)?;
        if row.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        row.revision += 1;
        row.record = record.clone();
        self.audits.lock().unwrap().push(audit);
        Ok(row.clone())
    }

    fn delete_subtree(
        &self,
        id: ArticleId,
        expected_revision: i64,
        audit: AuditEntry,
    ) -> Result<Vec<StoredArticle>> {
        if self.get(id)?.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        let mut gone = vec![id];
        let mut rows = self.rows.lock().unwrap();
        loop {
            let more: Vec<_> = rows
                .iter()
                .filter(|row| row.record.parent.is_some_and(|p| gone.contains(&p)))
                .map(|row| row.id)
                .filter(|child| !gone.contains(child))
                .collect();
            if more.is_empty() {
                break;
            }
            gone.extend(more);
        }
        let (removed, kept) = rows.drain(..).partition(|row| gone.contains(&row.id));
        *rows = kept;
        self.audits.lock().unwrap().push(audit);
        Ok(removed)
    }

    fn attach(
        &self,
        id: ArticleId,
        expected_revision: i64,
        file: FileEntryId,
        audit: AuditEntry,
    ) -> Result<StoredArticle> {
        let mut rows = self.rows.lock().unwrap();
        let row = rows
            .iter_mut()
            .find(|row| row.id == id)
            .ok_or(BackendError::NotFound)?;
        if row.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        row.revision += 1;
        row.attachments.push(file);
        self.audits.lock().unwrap().push(audit);
        Ok(row.clone())
    }
}

struct World {
    store: Store,
    files: Files,
    clock: FixedClock,
    ids: Ids,
}

impl World {
    fn new() -> Self {
        Self {
            store: Store::default(),
            files: Files::default(),
            clock: FixedClock::new(
                UtcTimestamp::parse_rfc3339("2026-12-16T10:00:00.000Z").unwrap(),
            ),
            ids: Ids(AtomicU8::new(0)),
        }
    }

    fn service(&self) -> KnowledgeService<'_, TextDigest> {
        KnowledgeService {
            store: &self.store,
            files: &self.files,
            parser: &CmarkParser,
            fingerprinter: &TextDigest,
            clock: &self.clock,
            ids: &self.ids,
            actor: AuditActor::Gui,
        }
    }

    fn create(&self, parent: Option<ArticleId>, title: &str, body: &str) -> ArticleId {
        let request = SaveArticle {
            id: None,
            expected_revision: None,
            parent,
            title: title.into(),
            body: body.into(),
        };
        match self.service().save(&request).unwrap() {
            SaveOutcome::Saved(view) => view.id,
            other => panic!("expected a save, got {other:?}"),
        }
    }
}

fn update(
    id: ArticleId,
    revision: i64,
    parent: Option<ArticleId>,
    title: &str,
    body: &str,
) -> SaveArticle {
    SaveArticle {
        id: Some(id),
        expected_revision: Some(revision),
        parent,
        title: title.into(),
        body: body.into(),
    }
}

#[test]
fn fr_other_03_external_edit() {
    let world = World::new();
    let id = world.create(None, "Guide", "version one");
    let file = world.store.get(id).unwrap().record.file;
    world.files.edit_outside(&file, "edited elsewhere");
    let writes_before = *world.files.writes.lock().unwrap();

    let outcome = world
        .service()
        .save(&update(id, 0, None, "Guide", "version two"))
        .unwrap();

    assert_eq!(
        outcome,
        SaveOutcome::ExternalEdit(ExternalEdit {
            id,
            disk_text: Some("edited elsewhere".into()),
            app_text: "version two".into(),
        })
    );
    assert_eq!(outcome.into_result(), Err(BackendError::KbExternalEdit));
    assert_eq!(world.files.text(&file).as_deref(), Some("edited elsewhere"));
    assert_eq!(*world.files.writes.lock().unwrap(), writes_before);
    assert_eq!(world.files.blobs.lock().unwrap().len(), 1);
    assert_eq!(world.store.get(id).unwrap().revision, 0);
}

#[test]
fn a_changed_file_is_flagged_when_read_and_listed() {
    let world = World::new();
    let id = world.create(None, "Guide", "one");
    let file = world.store.get(id).unwrap().record.file;
    assert!(!world.service().get(id).unwrap().external_edit);

    world.files.edit_outside(&file, "# Edited");
    let view = world.service().get(id).unwrap();
    assert!(view.external_edit);
    assert_eq!(view.source, "# Edited");
    let listed = world.service().list(None, &PageRequest::default()).unwrap();
    assert!(listed.rows[0].external_edit);
}

#[test]
fn a_save_writes_the_file_and_returns_typed_blocks() {
    let world = World::new();
    let id = world.create(None, "Guide", "one");
    let outcome = world
        .service()
        .save(&update(id, 0, None, " Guide ", "# Heading"))
        .unwrap();

    let SaveOutcome::Saved(view) = outcome else {
        panic!("expected a save");
    };
    assert_eq!(view.revision, 1);
    assert_eq!(view.title, "Guide");
    assert_eq!(
        view.blocks,
        vec![ArticleBlock::Heading {
            level: 1,
            text: "Heading".into()
        }]
    );
    let file = world.store.get(id).unwrap().record.file;
    assert_eq!(world.files.text(&file).as_deref(), Some("# Heading"));
    assert_eq!(file.as_str(), format!("Knowledgebase/{}.md", id.0));
    assert_eq!(world.store.audits.lock().unwrap().len(), 2);
}

#[test]
fn a_stale_revision_writes_nothing() {
    let world = World::new();
    let id = world.create(None, "Guide", "one");
    let writes = *world.files.writes.lock().unwrap();
    let refused = world.service().save(&update(id, 7, None, "Guide", "two"));
    assert_eq!(refused, Err(BackendError::Conflict));
    assert_eq!(*world.files.writes.lock().unwrap(), writes);
}

#[test]
fn fr_other_03_cycle() {
    let world = World::new();
    let a = world.create(None, "A", "");
    let b = world.create(Some(a), "B", "");
    let c = world.create(Some(b), "C", "");

    for parent in [b, c, a] {
        let refused = world.service().save(&update(a, 0, Some(parent), "A", ""));
        assert_eq!(
            refused,
            Err(BackendError::Rule(RuleViolation::HierarchyCycle)),
            "parent {parent:?}"
        );
    }
    assert_eq!(world.store.get(a).unwrap().record.parent, None);
}

#[test]
fn fr_other_03_title_taken() {
    let world = World::new();
    world.create(None, "Guide", "");
    let taken = SaveArticle {
        id: None,
        expected_revision: None,
        parent: None,
        title: "guide".into(),
        body: String::new(),
    };
    assert_eq!(
        world.service().save(&taken),
        Err(BackendError::KbTitleTaken)
    );
    assert_eq!(world.files.blobs.lock().unwrap().len(), 1);

    let parent = world.create(None, "Other", "");
    let elsewhere = SaveArticle {
        parent: Some(parent),
        ..taken
    };
    assert!(world.service().save(&elsewhere).is_ok());
}

#[test]
fn an_article_keeps_its_own_title_on_save() {
    let world = World::new();
    let id = world.create(None, "Guide", "one");
    let saved = world.service().save(&update(id, 0, None, "GUIDE", "two"));
    assert!(matches!(saved, Ok(SaveOutcome::Saved(_))));
}

#[test]
fn deleting_is_a_plan_then_a_confirmed_removal_of_the_subtree() {
    let world = World::new();
    let a = world.create(None, "A", "a");
    world.create(Some(a), "B", "b");
    let service = world.service();

    assert_eq!(
        service.delete(a, 0, Execution::Unconfirmed),
        Err(BackendError::ConfirmationRequired)
    );
    let Outcome::Planned(plan) = service.delete(a, 0, Execution::DryRun).unwrap() else {
        panic!("expected a plan");
    };
    assert_eq!(plan.operation, OperationId::KbDelete);
    assert_eq!(plan.affected.len(), 2);
    assert_eq!(world.store.rows.lock().unwrap().len(), 2);
    assert!(world.files.trashed.lock().unwrap().is_empty());

    let stale = service.delete(a, 0, Execution::Confirm(PlanToken("0".repeat(64))));
    assert_eq!(stale, Err(BackendError::PlanStale));

    let done = service
        .delete(a, 0, Execution::Confirm(plan.token))
        .unwrap();
    let Outcome::Applied(outcome) = done else {
        panic!("expected a deletion");
    };
    assert_eq!(outcome.removed, 2);
    assert!(world.store.rows.lock().unwrap().is_empty());
    assert_eq!(world.files.trashed.lock().unwrap().len(), 2);
}

#[test]
fn a_plan_is_stale_once_the_subtree_changed() {
    let world = World::new();
    let a = world.create(None, "A", "a");
    let service = world.service();
    let Outcome::Planned(plan) = service.delete(a, 0, Execution::DryRun).unwrap() else {
        panic!("expected a plan");
    };
    world.create(Some(a), "B", "b");
    let confirmed = service.delete(a, 0, Execution::Confirm(plan.token));
    assert_eq!(confirmed, Err(BackendError::PlanStale));
    assert_eq!(world.store.rows.lock().unwrap().len(), 2);
}

#[test]
fn an_attachment_is_a_registered_file_entry() {
    let world = World::new();
    let id = world.create(None, "A", "a");
    let file = FileEntryId(rid(40));
    let view = world.service().attach(id, file, 0).unwrap();
    assert_eq!(view.attachments, vec![file]);
    assert_eq!(view.revision, 1);
}
