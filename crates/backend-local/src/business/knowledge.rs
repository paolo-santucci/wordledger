//! The knowledgebase over the local profile (FR-69..FR-71).
//!
//! Articles are Markdown files under `Knowledgebase/` of the Business root, named
//! by identity (`Knowledgebase/<id>.md`), so a title change moves no file. The
//! application service owns the rules; this module composes its ports:
//! the article store is the SQLite store, the files are the managed root plus the
//! dataset's content store ([`KbFiles`]), and the Markdown parser is the
//! application's.
//!
//! What a file holds is registered with the article: the content is a blob of
//! the dataset (so it travels in a backup) and the file is a managed `fs_entry`
//! owned by the article. A save never overwrites a file it did not write: the
//! managed root cannot replace a file in place, so the old file is moved beside
//! it, checked against the hash the article stores, and only then dropped.
//!
//! Resolving an external edit is the owner's ([`KnowledgeAdmin`]): `Keep::Disk`
//! adopts the file as it is, and `Keep::App` writes the last saved text back,
//! keeping the external version beside it as `<id>.external-<hash>.md` rather than
//! deleting it. Attaching registers the chosen file as a link without content;
//! the host path stays in the file registry and never reaches an article view.

use std::sync::Arc;

use wl_application::documents::BlobStore;
use wl_application::documents::{BlobRef, BlobTx, RecordKey};
use wl_application::files::{
    FileEntryTx, Filesystem, ManagedFs, Observed, Placement, ProfileSettings, StoredFileEntry,
    StoredLocation,
};
use wl_application::knowledge::{
    ArticleFiles, ArticleRecord, ArticleStore, CmarkParser, KnowledgeService, WriteOutcome,
};
use wl_application::{
    AccessGate, AuditAction, AuditActor, AuditEntry, AuditSubject, BusinessStore, LockKind,
    ProfileLock,
};
use wl_backend_api::{
    ArticleId, ArticleSummary, ArticleView, BackendError, DeleteOutcome, DesktopOutcome, Execution,
    FieldId, Fields, FileEntryId, FileState, Keep, MAX_ARTICLE_BODY_BYTES, OperationId, Outcome,
    Page, PageRequest, RecordKind, Result, SaveArticle, UserChosenPath,
};
use wl_domain::files::RelPath;
use wl_domain::{Clock, IdSource, RecordId};
use wl_persistence::{Sha256Fingerprinter, SqliteBusinessStore};
use wl_platform::{PlatformFilesystem, RandomIdSource};

use super::documents::composed;
use crate::blobs::DatasetBlobs;
use crate::{LocalBackend, SharedClock};

const EXTENSION: &str = ".md";
/// Characters of a hash that name the preserved copy of an external edit.
const PRESERVED_HASH_CHARS: usize = 8;

type Root = <PlatformFilesystem as Filesystem>::Root;

/// The article files: the managed root, the content store and the registry.
struct KbFiles<'a> {
    root: Root,
    blobs: &'a DatasetBlobs,
    store: &'a SqliteBusinessStore,
    clock: &'a SharedClock,
    ids: &'a RandomIdSource,
}

impl KbFiles<'_> {
    /// The article a file belongs to, from its name: `<id>.md`.
    fn owner_of(path: &RelPath) -> Result<RecordId> {
        let name = path.components().last().unwrap_or_default();
        let id = name.strip_suffix(EXTENSION).unwrap_or_default();
        RecordId::parse(id).map_err(|_| BackendError::InvalidValue)
    }

    /// Records `blob` as stored and the file at `path` as present, creating the
    /// registry entry the first time.
    fn register(&self, path: &RelPath, blob: &BlobRef) -> Result<()> {
        let at = self.clock.now();
        let seen = self.root.stat(path)?.map(|stat| Observed {
            len: stat.len,
            mtime_ns: stat.mtime_ns,
        });
        let owner = Self::owner_of(path)?;
        self.store.write(|tx| {
            tx.register_blob(blob, at)?;
            match tx.entry_by_fold_key(&path.fold_key())? {
                Some(mut entry) => {
                    entry.observed = seen;
                    entry.state = FileState::Present;
                    entry.revision += 1;
                    tx.update_file_entry(&entry)
                }
                None => tx.insert_file_entry(&StoredFileEntry {
                    id: FileEntryId(self.ids.next_id()),
                    owner: RecordKey {
                        kind: RecordKind::Article,
                        id: owner,
                    },
                    location: StoredLocation::Managed(path.clone()),
                    current_version: None,
                    state: FileState::Present,
                    include_content: false,
                    protected: false,
                    rendition: None,
                    observed: seen,
                    created_at: at,
                    revision: 0,
                }),
            }
        })
    }

    /// Puts `bytes` at `path`, which holds `known`. The file is moved aside and
    /// checked first, so a write that raced this one is put back, not lost.
    /// `false` when the file is not what was expected.
    fn replace(&self, path: &RelPath, bytes: &[u8], known: &str) -> Result<bool> {
        let aside = beside(path, "previous")?;
        // What a crash between the move and the write left is a copy of known
        // content; anything else is not ours to remove.
        if self.root.stat(&aside)?.is_some() {
            if self.root.hash(&aside)? != known {
                return Err(BackendError::Conflict);
            }
            self.root.delete_permanently(&aside)?;
        }
        match self.root.rename_no_replace(path, &aside) {
            Ok(()) => {}
            Err(BackendError::FileMissing) => return Ok(false),
            Err(other) => return Err(other),
        }
        if self.root.hash(&aside)? != known {
            self.root.rename_no_replace(&aside, path)?;
            return Ok(false);
        }
        match self.root.place(bytes, path, None) {
            Ok(Placement::Placed(_)) => {
                // The old content is the blob of the last save.
                let _ = self.root.delete_permanently(&aside);
                Ok(true)
            }
            other => {
                self.root.rename_no_replace(&aside, path)?;
                other.map(|_| false)
            }
        }
    }

    /// Takes the file as it is on disk as the article's content; the hash.
    fn adopt(&self, path: &RelPath) -> Result<String> {
        let bytes = self.root.read(path)?;
        if bytes.len() > MAX_ARTICLE_BODY_BYTES || std::str::from_utf8(&bytes).is_err() {
            return Err(BackendError::InvalidValue);
        }
        let blob = self.blobs.put(&bytes)?;
        self.register(path, &blob)?;
        Ok(blob.sha256)
    }

    /// Writes the content stored as `sha256` back to `path`. A file that is there
    /// stays beside it, named for its hash, and is never deleted.
    fn restore(&self, path: &RelPath, sha256: &str) -> Result<()> {
        let bytes = self.blobs.get(sha256)?;
        let blob = BlobRef {
            sha256: sha256.to_owned(),
            byte_len: bytes.len() as u64,
        };
        if let Some(disk) = self.hash(path)? {
            let tag = format!("external-{}", &disk[..PRESERVED_HASH_CHARS]);
            let preserved = beside(path, &tag)?;
            match self.root.rename_no_replace(path, &preserved) {
                Ok(()) => {}
                // The same external text was kept by an earlier resolution.
                Err(BackendError::Conflict) if self.root.hash(&preserved)? == disk => {
                    self.root.delete_permanently(path)?;
                }
                Err(other) => return Err(other),
            }
            let placed = self.root.place(&bytes, path, None);
            if !matches!(placed, Ok(Placement::Placed(_))) {
                self.root.rename_no_replace(&preserved, path)?;
                return placed.and(Err(BackendError::Conflict));
            }
        } else if !matches!(self.root.place(&bytes, path, None)?, Placement::Placed(_)) {
            return Err(BackendError::Conflict);
        }
        self.register(path, &blob)
    }
}

/// `<id>.<tag>.md` next to `<id>.md`.
fn beside(path: &RelPath, tag: &str) -> Result<RelPath> {
    let stem = path
        .as_str()
        .strip_suffix(EXTENSION)
        .ok_or(BackendError::InvalidValue)?;
    RelPath::parse(&format!("{stem}.{tag}{EXTENSION}")).map_err(|_| BackendError::InvalidValue)
}

impl ArticleFiles for KbFiles<'_> {
    fn read(&self, path: &RelPath) -> Result<Vec<u8>> {
        self.root.read(path)
    }

    fn hash(&self, path: &RelPath) -> Result<Option<String>> {
        match self.root.stat(path)? {
            Some(_) => self.root.hash(path).map(Some),
            None => Ok(None),
        }
    }

    fn write(&self, path: &RelPath, bytes: &[u8], replacing: Option<&str>) -> Result<WriteOutcome> {
        let on_disk = self.hash(path)?;
        if on_disk.as_deref() != replacing {
            return Ok(WriteOutcome::Changed {
                on_disk_sha256: on_disk,
            });
        }
        let blob = self.blobs.put(bytes)?;
        let placed = match replacing {
            None => matches!(self.root.place(bytes, path, None)?, Placement::Placed(_)),
            Some(known) => self.replace(path, bytes, known)?,
        };
        if !placed {
            return Ok(WriteOutcome::Changed {
                on_disk_sha256: self.hash(path)?,
            });
        }
        if let Err(error) = self.register(path, &blob) {
            if replacing.is_none() {
                let _ = self.root.remove_created(path, &blob.sha256);
            }
            return Err(error);
        }
        Ok(WriteOutcome::Written {
            sha256: blob.sha256,
        })
    }

    fn trash(&self, path: &RelPath) -> Result<()> {
        if !matches!(self.root.trash(path)?, DesktopOutcome::Done) {
            return Ok(());
        }
        self.store
            .write(|tx| match tx.entry_by_fold_key(&path.fold_key())? {
                Some(mut entry) => {
                    entry.state = FileState::Removed;
                    entry.revision += 1;
                    tx.update_file_entry(&entry)
                }
                None => Ok(()),
            })
    }
}

/// What one knowledgebase operation runs over.
struct Parts<'a> {
    service: KnowledgeService<'a, Sha256Fingerprinter>,
    files: &'a KbFiles<'a>,
    store: &'a SqliteBusinessStore,
    external: &'a PlatformFilesystem,
    clock: &'a SharedClock,
    actor: AuditActor,
}

impl Parts<'_> {
    fn audit(&self, operation: OperationId, id: ArticleId) -> AuditEntry {
        AuditEntry {
            subject: Some(AuditSubject {
                kind: RecordKind::Article.code(),
                id: id.0,
            }),
            ..AuditEntry::succeeded(
                self.clock.now(),
                self.actor,
                AuditAction::Business(operation),
            )
        }
    }
}

/// Runs `work` as `operation` for a caller that may run it, with the dataset held
/// shared and the policy held for the whole call.
fn serving<T>(
    backend: &LocalBackend,
    operation: OperationId,
    fields: &[FieldId],
    work: impl FnOnce(&Parts<'_>) -> Result<T>,
) -> Result<T> {
    composed(backend, operation, |_, adapters| {
        let _held = backend.locks()?.acquire(LockKind::DatasetShared)?;
        backend.gate().guarded(operation, fields, |_| {
            let root = backend
                .catalog()
                .business_root()?
                .ok_or(BackendError::BusinessRootUnavailable)?;
            let store = backend.store();
            let clock = SharedClock(Arc::clone(&backend.clock));
            let ids = RandomIdSource;
            let files = KbFiles {
                root: adapters.files.open_root(&root)?,
                blobs: &adapters.blobs,
                store: &store,
                clock: &clock,
                ids: &ids,
            };
            let actor = backend.actor();
            let service = KnowledgeService {
                store: &store,
                files: &files,
                parser: &CmarkParser,
                fingerprinter: &Sha256Fingerprinter,
                clock: &clock,
                ids: &ids,
                actor,
            };
            work(&Parts {
                service,
                files: &files,
                store: &store,
                external: &adapters.files,
                clock: &clock,
                actor,
            })
        })
    })
}

pub(super) fn list_articles(
    backend: &LocalBackend,
    parent: Option<ArticleId>,
    page: &PageRequest,
) -> Result<Page<ArticleSummary>> {
    serving(backend, OperationId::KbList, &[], |kb| {
        kb.service.list(parent, page)
    })
}

pub(super) fn get_article(backend: &LocalBackend, id: ArticleId) -> Result<ArticleView> {
    serving(backend, OperationId::KbGet, &[], |kb| kb.service.get(id))
}

/// `KB_EXTERNAL_EDIT` when the file changed on disk: the contract carries the
/// code only, and both versions are read through `get_article` and the draft.
pub(super) fn save_article(backend: &LocalBackend, request: &SaveArticle) -> Result<ArticleView> {
    serving(backend, OperationId::KbSave, &request.fields(), |kb| {
        kb.service.save(request)?.into_result()
    })
}

pub(super) fn delete_article(
    backend: &LocalBackend,
    id: ArticleId,
    expected_revision: i64,
    execution: Execution,
) -> Result<Outcome<DeleteOutcome>> {
    serving(backend, OperationId::KbDelete, &[], |kb| {
        kb.service.delete(id, expected_revision, execution)
    })
}

pub(super) fn resolve_conflict(
    backend: &LocalBackend,
    id: ArticleId,
    keep: Keep,
    expected_revision: i64,
) -> Result<ArticleView> {
    let operation = OperationId::KbResolveConflict;
    serving(backend, operation, &[], |kb| {
        let stored = ArticleStore::get(kb.store, id)?;
        if stored.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        let file = &stored.record.file;
        let known = &stored.record.content_sha256;
        // Nothing differs: there is nothing to resolve.
        if kb.files.hash(file)?.as_ref() == Some(known) {
            return kb.service.get(id);
        }
        let content_sha256 = match keep {
            Keep::Disk => kb.files.adopt(file)?,
            Keep::App => {
                kb.files.restore(file, known)?;
                known.clone()
            }
        };
        let record = ArticleRecord {
            content_sha256,
            ..stored.record.clone()
        };
        let audit = kb.audit(operation, id);
        kb.store.replace(id, expected_revision, &record, audit)?;
        kb.service.get(id)
    })
}

/// Registers the chosen file as a link without content, then attaches it. If the
/// article refuses the attachment the link is withdrawn.
pub(super) fn attach(
    backend: &LocalBackend,
    id: ArticleId,
    file: &UserChosenPath,
    expected_revision: i64,
) -> Result<ArticleView> {
    serving(backend, OperationId::KbAttach, &[], |kb| {
        let stored = ArticleStore::get(kb.store, id)?;
        if stored.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        let stat = kb
            .external
            .stat_external(file.path())?
            .ok_or(BackendError::FileMissing)?;
        if stat.is_dir {
            return Err(BackendError::InvalidValue);
        }
        let entry = FileEntryId(RandomIdSource.next_id());
        kb.store.write(|tx| {
            tx.insert_file_entry(&StoredFileEntry {
                id: entry,
                owner: RecordKey {
                    kind: RecordKind::Article,
                    id: id.0,
                },
                location: StoredLocation::Linked(file.path().to_path_buf()),
                current_version: None,
                state: FileState::Present,
                include_content: false,
                protected: false,
                rendition: None,
                observed: Some(Observed {
                    len: stat.len,
                    mtime_ns: stat.mtime_ns,
                }),
                created_at: kb.clock.now(),
                revision: 0,
            })
        })?;
        kb.service
            .attach(id, entry, expected_revision)
            .inspect_err(|_| withdraw(kb.store, entry))
    })
}

/// Marks a link that was registered for an attachment that did not happen as
/// removed. The registry keeps the row; a failure here leaves a harmless link.
fn withdraw(store: &SqliteBusinessStore, entry: FileEntryId) {
    let _ = store.write(|tx| match tx.file_entry(entry)? {
        Some(mut found) => {
            found.state = FileState::Removed;
            found.revision += 1;
            tx.update_file_entry(&found)
        }
        None => Ok(()),
    });
}
