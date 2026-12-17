//! The knowledgebase repository of schema 7 through the application port only
//! (FR-69, FR-70): hierarchy, folded sibling titles, revision-checked writes,
//! attachments, subtree deletion and keyset paging of the children.

use std::fs;

use wl_application::{
    Activation, AuditAction, AuditActor, AuditEntry, AuditSubject, DatasetFiles, DatasetLocation,
    DatasetOrigin, NewDatasetInfo, ProfileCatalog,
    knowledge::{ArticleRecord, ArticleStore},
};
use wl_backend_api::{
    ArticleId, BackendError, FileEntryId, OperationId, PageRequest, RecordKind, Result,
};
use wl_domain::files::RelPath;
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn numbered(n: u32) -> RecordId {
    RecordId::from_bytes((u128::from(n) + 1).to_be_bytes())
}

fn at(second: u8) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(&format!("2027-03-01T10:00:{second:02}.000Z")).unwrap()
}

struct Profile {
    root: tempfile::TempDir,
    store: SqliteBusinessStore,
}

impl Profile {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = DatasetLocation::new(root.path().join("datasets").join(id(1).to_string()));
        fs::create_dir_all(location.directory()).unwrap();
        let info = NewDatasetInfo {
            lineage_id: id(200),
            synthetic: true,
            created_at: at(0),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Gui,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location,
                lineage_id: id(200),
                synthetic: true,
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: at(0),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        Self { root, store }
    }

    /// A direct connection with foreign keys on, for what the port cannot do.
    fn database(&self) -> rusqlite::Connection {
        let path = self
            .root
            .path()
            .join("datasets")
            .join(id(1).to_string())
            .join("business.sqlite");
        let connection = rusqlite::Connection::open(path).unwrap();
        connection
            .execute_batch("PRAGMA foreign_keys = ON")
            .unwrap();
        connection
    }

    fn count(&self, table: &str) -> i64 {
        self.database()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    /// Registers a managed file entry and the blob it holds.
    fn file(&self, n: u32, rel_path: &str) -> FileEntryId {
        let entry = numbered(n);
        let sha = format!("{n:064x}");
        let connection = self.database();
        connection
            .execute(
                "INSERT OR IGNORE INTO blob(sha256, byte_len, created_at)
                    VALUES (?1, 10, '2027-03-01T10:00:00.000Z')",
                [&sha],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO fs_entry(id, owner_kind, owner_id, mode, rel_path, fold_key, state,
                    include_content, protected, created_at)
                 VALUES (?1, 'kb_article', ?2, 'managed', ?3, ?4, 'present', 0, 0,
                    '2027-03-01T10:00:00.000Z')",
                rusqlite::params![
                    entry.to_string(),
                    id(9).to_string(),
                    rel_path,
                    rel_path.to_lowercase()
                ],
            )
            .unwrap();
        FileEntryId(entry)
    }
}

fn audit(article: RecordId) -> AuditEntry {
    AuditEntry {
        subject: Some(AuditSubject {
            kind: RecordKind::Article.code(),
            id: article,
        }),
        ..AuditEntry::succeeded(
            at(1),
            AuditActor::Cli,
            AuditAction::Business(OperationId::KbSave),
        )
    }
}

fn record(
    profile: &Profile,
    n: u32,
    parent: Option<ArticleId>,
    title: &str,
) -> (ArticleId, ArticleRecord) {
    let path = format!("Knowledgebase/article-{n}.md");
    profile.file(n, &path);
    let record = ArticleRecord {
        parent,
        title: title.to_owned(),
        title_fold: title.to_lowercase(),
        file: RelPath::parse(&path).unwrap(),
        content_sha256: format!("{n:064x}"),
    };
    (ArticleId(numbered(n)), record)
}

fn insert(
    profile: &Profile,
    n: u32,
    parent: Option<ArticleId>,
    title: &str,
) -> (ArticleId, ArticleRecord) {
    let (article, record) = record(profile, n, parent, title);
    profile
        .store
        .insert(article, &record, audit(article.0))
        .unwrap();
    (article, record)
}

fn first_page() -> PageRequest {
    PageRequest {
        limit: None,
        cursor: None,
    }
}

#[test]
fn fr_other_03_repo() {
    let profile = Profile::new();
    let audit_before = profile.count("audit_event");

    let (root, root_record) = insert(&profile, 1, None, "Handbook");
    let (child, child_record) = insert(&profile, 2, Some(root), "Invoicing");
    assert_eq!(profile.count("audit_event"), audit_before + 2);

    let stored = profile.store.get(root).unwrap();
    assert_eq!(stored.record, root_record);
    assert_eq!(stored.revision, 0);
    assert_eq!(stored.sort_order, 0);
    assert!(stored.attachments.is_empty());
    assert_eq!(profile.store.get(child).unwrap().record, child_record);
    assert_eq!(profile.store.ancestors(child).unwrap(), vec![root]);
    assert_eq!(profile.store.ancestors(root).unwrap(), Vec::new());

    // An attachment is an existing file entry of the registry.
    let attachment = profile.file(50, "Knowledgebase/attachments/a.pdf");
    let attached = profile
        .store
        .attach(child, 0, attachment, audit(child.0))
        .unwrap();
    assert_eq!(attached.attachments, vec![attachment]);
    assert_eq!(attached.revision, 1);
    assert_eq!(profile.count("kb_attachment"), 1);

    // A sibling title clash, folded, at the top and below an article.
    let (clash, clash_record) = record(&profile, 3, None, "HANDBOOK");
    let clash_record = ArticleRecord {
        title_fold: "handbook".into(),
        ..clash_record
    };
    let audit_rows = profile.count("audit_event");
    assert_eq!(
        profile.store.insert(clash, &clash_record, audit(clash.0)),
        Err(BackendError::KbTitleTaken)
    );
    let (below, below_record) = record(&profile, 4, Some(root), "INVOICING");
    let below_record = ArticleRecord {
        title_fold: "invoicing".into(),
        ..below_record
    };
    assert_eq!(
        profile.store.insert(below, &below_record, audit(below.0)),
        Err(BackendError::KbTitleTaken)
    );
    assert_eq!(
        profile.count("audit_event"),
        audit_rows,
        "refusals leave no audit"
    );
    assert_eq!(profile.count("kb_article"), 2);
    assert_eq!(
        profile.store.sibling(Some(root), "invoicing").unwrap(),
        Some(child)
    );
    assert_eq!(profile.store.sibling(None, "invoicing").unwrap(), None);

    // A stale revision is REVISION_CONFLICT and changes nothing.
    let renamed = ArticleRecord {
        title: "Billing".into(),
        title_fold: "billing".into(),
        ..child_record.clone()
    };
    let stale: Result<_> = profile.store.replace(child, 0, &renamed, audit(child.0));
    assert_eq!(stale, Err(BackendError::Conflict));
    assert_eq!(profile.store.get(child).unwrap().record, child_record);
    let replaced = profile
        .store
        .replace(child, 1, &renamed, audit(child.0))
        .unwrap();
    assert_eq!(replaced.revision, 2);
    assert_eq!(replaced.record, renamed);
    assert_eq!(replaced.attachments, vec![attachment]);

    // The schema refuses to orphan a child.
    let orphaning = profile
        .database()
        .execute("DELETE FROM kb_article WHERE id = ?1", [root.0.to_string()]);
    assert!(orphaning.is_err());
    assert_eq!(profile.count("kb_article"), 2);
}

#[test]
fn children_are_listed_in_sort_order_and_keyset_paged_at_100() {
    let profile = Profile::new();
    let (parent, _) = insert(&profile, 1, None, "Parent");
    for n in 0..101_u32 {
        insert(&profile, 10 + n, Some(parent), &format!("Child {n:03}"));
    }
    let first = profile.store.children(Some(parent), &first_page()).unwrap();
    assert_eq!(first.rows.len(), 100);
    assert_eq!(first.rows[0].record.title, "Child 000");
    assert_eq!(first.rows[99].record.title, "Child 099");
    let sort: Vec<i64> = first.rows.iter().map(|row| row.sort_order).collect();
    assert!(sort.windows(2).all(|pair| pair[0] < pair[1]));
    let cursor = first.next.expect("a second page");

    let second = profile
        .store
        .children(
            Some(parent),
            &PageRequest {
                limit: None,
                cursor: Some(cursor),
            },
        )
        .unwrap();
    assert_eq!(second.rows.len(), 1);
    assert_eq!(second.rows[0].record.title, "Child 100");
    assert!(second.next.is_none());

    let top = profile.store.children(None, &first_page()).unwrap();
    assert_eq!(top.rows.len(), 1);
    assert_eq!(top.rows[0].id, parent);
}

#[test]
fn delete_subtree_removes_the_branch_and_its_attachments() {
    let profile = Profile::new();
    let (root, _) = insert(&profile, 1, None, "Root");
    let (child, _) = insert(&profile, 2, Some(root), "Child");
    let (grandchild, _) = insert(&profile, 3, Some(child), "Grandchild");
    let (sibling, _) = insert(&profile, 4, None, "Other");
    let file = profile.file(60, "Knowledgebase/attachments/b.pdf");
    profile
        .store
        .attach(grandchild, 0, file, audit(grandchild.0))
        .unwrap();
    let audit_rows = profile.count("audit_event");

    assert_eq!(
        profile.store.delete_subtree(root, 7, audit(root.0)),
        Err(BackendError::Conflict)
    );
    assert_eq!(profile.count("kb_article"), 4);

    let removed = profile
        .store
        .delete_subtree(root, 0, audit(root.0))
        .unwrap();
    let ids: Vec<ArticleId> = removed.iter().map(|article| article.id).collect();
    assert_eq!(ids, vec![root, child, grandchild]);
    assert_eq!(removed[2].attachments, vec![file]);
    assert_eq!(profile.count("kb_article"), 1);
    assert_eq!(profile.count("kb_attachment"), 0);
    assert_eq!(profile.count("audit_event"), audit_rows + 1);
    assert_eq!(profile.store.get(root), Err(BackendError::NotFound));
    assert!(profile.store.get(sibling).is_ok());
    // The registry rows stay: the files are not the repository's to forget.
    assert_eq!(profile.count("fs_entry"), 5);
}

#[test]
fn attach_is_idempotent_and_needs_a_registered_entry() {
    let profile = Profile::new();
    let (article, _) = insert(&profile, 1, None, "Handbook");
    let file = profile.file(70, "Knowledgebase/attachments/c.pdf");
    profile
        .store
        .attach(article, 0, file, audit(article.0))
        .unwrap();
    let again = profile
        .store
        .attach(article, 1, file, audit(article.0))
        .unwrap();
    assert_eq!(again.attachments, vec![file]);
    assert_eq!(
        again.revision, 1,
        "an attachment already there changes nothing"
    );
    assert_eq!(profile.count("kb_attachment"), 1);

    let unknown = FileEntryId(id(99));
    assert_eq!(
        profile.store.attach(article, 1, unknown, audit(article.0)),
        Err(BackendError::NotFound)
    );
    assert_eq!(
        profile.store.get(ArticleId(id(98))),
        Err(BackendError::NotFound)
    );
}

#[test]
fn a_move_below_a_new_parent_is_checked_against_that_parents_children() {
    let profile = Profile::new();
    let (a, _) = insert(&profile, 1, None, "A");
    let (b, _) = insert(&profile, 2, None, "B");
    insert(&profile, 3, Some(a), "Same");
    let (moving, moving_record) = insert(&profile, 4, Some(b), "same");
    let into_a = ArticleRecord {
        parent: Some(a),
        ..moving_record.clone()
    };
    assert_eq!(
        profile.store.replace(moving, 0, &into_a, audit(moving.0)),
        Err(BackendError::KbTitleTaken)
    );
    // Saving an article under its own title is not a clash with itself.
    let same = profile
        .store
        .replace(moving, 0, &moving_record, audit(moving.0))
        .unwrap();
    assert_eq!(same.revision, 1);
    assert_eq!(profile.store.ancestors(moving).unwrap(), vec![b]);
}
