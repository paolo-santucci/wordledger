//! Association, removal, deletion, backup inclusion, restoring and opening of
//! files.

use std::path::Path;

use wl_backend_api::{
    Associate, AssociateMode, AssociateResult, BackendError, ConflictResolution, Consequence,
    ConsequenceCode, DeleteReport, DesktopAction, DesktopOutcome, DesktopUnavailable, Execution,
    FileConflictView, FileEntryId, FileEntryRow, FileEntryView, FileOwnership, FileQuery,
    FileState, FileVersionView, OperationId, Outcome, Page, PlannedRecord, RecordKind, Result,
    UserChosenPath, UserConfirmed,
};
use wl_domain::{IdSource, UtcTimestamp, files::RelPath};

use super::folders::{self, Done, FilePorts, exposed, record_key, record_ref, require_idle};
use super::{
    FileEntryTx, Filesystem, IncidentResolution, IncidentTx, ManagedFs, Observed, Placement,
    StoredFileEntry, StoredFileVersion, StoredLocation, StoredSubject,
};
use crate::documents::{BlobRef, BlobTx, RecordKey};
use crate::query::{Keyset, decode_row_cursor, encode_row_cursor};
use crate::runner::{PlanBody, UseCase};
use crate::{AccessGate, AuditSubject, BusinessStore, BusinessTx, Fingerprinter, ProfileLock};

const MAX_SOURCES: usize = 100;
const MAX_KEEP_BOTH: u32 = 10_000;
const MEDIA_TYPES: [(&str, &str); 8] = [
    ("pdf", "application/pdf"),
    ("png", "image/png"),
    ("jpg", "image/jpeg"),
    ("jpeg", "image/jpeg"),
    ("txt", "text/plain"),
    ("csv", "text/csv"),
    (
        "docx",
        "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
    ),
    ("odt", "application/vnd.oasis.opendocument.text"),
];

pub(super) fn subject(id: FileEntryId) -> AuditSubject {
    AuditSubject {
        kind: RecordKind::FileEntry.code(),
        id: id.0,
    }
}

fn file_name(location: &StoredLocation) -> String {
    match location {
        StoredLocation::Managed(path) => path.components().last().unwrap_or_default().to_owned(),
        StoredLocation::Linked(path) => path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned(),
    }
}

fn media_type(name: &str) -> &'static str {
    let extension = Path::new(name)
        .extension()
        .and_then(|extension| extension.to_str())
        .unwrap_or_default();
    MEDIA_TYPES
        .iter()
        .find(|(known, _)| extension.eq_ignore_ascii_case(known))
        .map_or("application/octet-stream", |(_, media)| media)
}

pub(super) fn observed<R: ManagedFs>(root: &R, path: &RelPath) -> Result<Option<Observed>> {
    Ok(root.stat(path)?.map(|stat| Observed {
        len: stat.len,
        mtime_ns: stat.mtime_ns,
    }))
}

fn ownership(entry: &StoredFileEntry) -> FileOwnership {
    match &entry.location {
        _ if entry.protected => FileOwnership::Protected,
        StoredLocation::Managed(_) => FileOwnership::Managed,
        StoredLocation::Linked(_) if entry.include_content => FileOwnership::LinkedWithContent,
        StoredLocation::Linked(_) => FileOwnership::Linked,
    }
}

fn row(tx: &mut impl BusinessTx, entry: &StoredFileEntry) -> Result<FileEntryRow> {
    Ok(FileEntryRow {
        id: entry.id,
        record: record_ref(entry.owner),
        mode: entry.location.mode(),
        state: entry.state,
        ownership: ownership(entry),
        name: file_name(&entry.location),
        relative_path: folders::managed_path(&entry.location).map(|p| p.as_str().to_owned()),
        revision: exposed(tx, entry.revision)?,
    })
}

pub(super) fn view(
    tx: &mut (impl BusinessTx + FileEntryTx),
    entry: &StoredFileEntry,
) -> Result<FileEntryView> {
    let versions = tx.file_versions(entry.id)?;
    Ok(FileEntryView {
        row: row(tx, entry)?,
        versions: versions
            .into_iter()
            .map(|version| FileVersionView {
                sha256: version.blob.sha256,
                byte_len: version.blob.byte_len,
                captured_at: version.captured_at,
            })
            .collect(),
        protected: entry.protected,
        include_content: entry.include_content,
        external_path_display: match &entry.location {
            StoredLocation::Linked(path) => Some(path.display().to_string()),
            StoredLocation::Managed(_) => None,
        },
    })
}

/// The captured version the entry stands at.
pub(super) fn current_version(
    tx: &mut impl FileEntryTx,
    entry: &StoredFileEntry,
) -> Result<Option<StoredFileVersion>> {
    let Some(current) = entry.current_version else {
        return Ok(None);
    };
    let versions = tx.file_versions(entry.id)?;
    Ok(versions.into_iter().find(|version| version.id == current))
}

/// A new version of `entry` holding `blob`, which becomes its current one. The
/// caller stores it, and the entry, in the order the store requires.
pub(super) fn next_version(
    tx: &mut impl BlobTx,
    ids: &dyn IdSource,
    entry: &mut StoredFileEntry,
    blob: BlobRef,
    at: UtcTimestamp,
) -> Result<StoredFileVersion> {
    tx.register_blob(&blob, at)?;
    let name = file_name(&entry.location);
    let version = StoredFileVersion {
        id: ids.next_id(),
        blob,
        media_type: media_type(&name).to_owned(),
        original_name: name,
        captured_at: at,
    };
    entry.current_version = Some(version.id);
    Ok(version)
}

/// Records `blob` as the entry's content unless it already is. The entry is
/// still to be updated.
pub(super) fn capture(
    tx: &mut (impl BlobTx + FileEntryTx),
    ids: &dyn IdSource,
    entry: &mut StoredFileEntry,
    blob: BlobRef,
    at: UtcTimestamp,
) -> Result<()> {
    if current_version(tx, entry)?.is_some_and(|version| version.blob == blob) {
        return Ok(());
    }
    let version = next_version(tx, ids, entry, blob, at)?;
    tx.insert_file_version(entry, &version)
}

/// Stores a new entry, and its first version if it has content.
pub(super) fn insert(
    tx: &mut (impl BlobTx + FileEntryTx),
    ids: &dyn IdSource,
    mut entry: StoredFileEntry,
    content: Option<BlobRef>,
) -> Result<StoredFileEntry> {
    let at = entry.created_at;
    let version = content
        .map(|blob| next_version(tx, ids, &mut entry, blob, at))
        .transpose()?;
    tx.insert_file_entry(&entry)?;
    if let Some(version) = &version {
        tx.insert_file_version(&entry, version)?;
    }
    Ok(entry)
}

pub(super) fn new_entry(
    id: FileEntryId,
    owner: RecordKey,
    location: StoredLocation,
    observed: Option<Observed>,
    at: UtcTimestamp,
) -> StoredFileEntry {
    StoredFileEntry {
        id,
        owner,
        location,
        current_version: None,
        state: FileState::Present,
        include_content: false,
        protected: false,
        rendition: None,
        observed,
        created_at: at,
        revision: 0,
    }
}

/// The entry, not removed, still at the revision the caller saw.
pub(super) fn current(
    tx: &mut (impl BusinessTx + FileEntryTx),
    id: FileEntryId,
    expected_revision: i64,
) -> Result<StoredFileEntry> {
    let entry = tx.file_entry(id)?.ok_or(BackendError::NotFound)?;
    if entry.state == FileState::Removed {
        return Err(BackendError::NotFound);
    }
    if exposed(tx, entry.revision)? != expected_revision {
        return Err(BackendError::Conflict);
    }
    Ok(entry)
}

pub(super) fn store(tx: &mut impl FileEntryTx, mut entry: StoredFileEntry) -> Result<()> {
    entry.revision += 1;
    tx.update_file_entry(&entry)
}

/// A chosen file and the name it would have under the root.
struct Source<'a> {
    chosen: &'a UserChosenPath,
    name: RelPath,
}

fn sources<'a, Fs: Filesystem>(
    filesystem: &Fs,
    chosen: &'a [UserChosenPath],
) -> Result<Vec<Source<'a>>> {
    if chosen.is_empty() || chosen.len() > MAX_SOURCES {
        return Err(BackendError::InvalidValue);
    }
    chosen
        .iter()
        .map(|chosen| {
            let name = chosen.path().file_name().and_then(|name| name.to_str());
            let name = folders::parse_path(name.ok_or(BackendError::InvalidValue)?)?;
            let stat = filesystem.stat_external(chosen.path())?;
            if stat.ok_or(BackendError::FileMissing)?.is_dir {
                return Err(BackendError::InvalidValue);
            }
            Ok(Source { chosen, name })
        })
        .collect()
}

/// Associates files with a record, all of them or, on any conflict, none.
pub fn associate<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    request: &Associate,
) -> Result<AssociateResult>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    if request.include_content && request.mode != AssociateMode::Link {
        return Err(BackendError::InvalidValue);
    }
    let owner = record_key(&request.record);
    runner.read(OperationId::FilesAssociate, |tx, _| {
        require_idle(tx)?;
        folders::folder_owner(tx, owner).map(drop)
    })?;
    let sources = sources(ports.filesystem, &request.sources)?;
    match request.mode {
        AssociateMode::Link => link(runner, ports, owner, &sources, request.include_content),
        AssociateMode::Copy | AssociateMode::Move => {
            manage(runner, ports, owner, &sources, request)
        }
    }
}

fn link<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    owner: RecordKey,
    sources: &[Source<'_>],
    include_content: bool,
) -> Result<AssociateResult>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let mut read = Vec::with_capacity(sources.len());
    for source in sources {
        let path = source.chosen.path();
        let stat = ports.filesystem.stat_external(path)?;
        let stat = stat.ok_or(BackendError::FileMissing)?;
        let content = include_content
            .then(|| ports.blobs.put(&ports.filesystem.read_external(path)?))
            .transpose()?;
        let seen = Observed {
            len: stat.len,
            mtime_ns: stat.mtime_ns,
        };
        read.push((path.to_path_buf(), seen, content));
    }
    let done = runner.write(OperationId::FilesAssociate, &[], |tx, ctx| {
        require_idle(tx)?;
        let mut applied = Vec::new();
        let mut changed = Vec::new();
        for (path, seen, content) in &read {
            let id = FileEntryId(ctx.ids.next_id());
            let location = StoredLocation::Linked(path.clone());
            let mut entry = new_entry(id, owner, location, Some(*seen), ctx.now);
            entry.include_content = include_content;
            let entry = insert(tx, ctx.ids, entry, content.clone())?;
            applied.push(view(tx, &entry)?);
            changed.push(subject(id));
        }
        Ok(Done::new(applied, folders::subject_of(owner)).with(changed))
    })?;
    Ok(AssociateResult {
        applied: done.value,
        conflicts: Vec::new(),
    })
}

/// One source and where it goes.
struct Planned<'a> {
    source: &'a Source<'a>,
    target: RelPath,
    /// Whether what is at the target goes to the trash first.
    replace: bool,
}

/// `name (n).ext` for the first `n` from 2 that is free.
fn numbered(name: &str, number: u32) -> String {
    match name.rsplit_once('.') {
        Some((stem, extension)) if !stem.is_empty() => format!("{stem} ({number}).{extension}"),
        _ => format!("{name} ({number})"),
    }
}

/// Where each source would go, and the conflicts that wait for a choice.
fn placements<'a, R: ManagedFs>(
    tx: &mut impl FileEntryTx,
    root: &R,
    directory: &RelPath,
    sources: &'a [Source<'a>],
    on_conflict: Option<ConflictResolution>,
) -> Result<(Vec<Planned<'a>>, Vec<FileConflictView>)> {
    let mut planned: Vec<Planned<'a>> = Vec::new();
    let mut conflicts = Vec::new();
    for source in sources {
        let mut target = directory.join(&source.name);
        let in_batch = |planned: &[Planned], path: &RelPath| {
            planned
                .iter()
                .any(|one| one.target.fold_key() == path.fold_key())
        };
        let taken = tx.entry_by_fold_key(&target.fold_key())?;
        let on_disk = root.stat(&target)?;
        let mut replace = false;
        if taken.is_some() || on_disk.is_some() || in_batch(&planned, &target) {
            match on_conflict {
                None => {
                    conflicts.push(FileConflictView {
                        source_name: source.name.as_str().to_owned(),
                        target: target.as_str().to_owned(),
                    });
                    continue;
                }
                Some(ConflictResolution::Skip) => continue,
                Some(ConflictResolution::KeepBoth) => {
                    let mut number = 2;
                    while tx.entry_by_fold_key(&target.fold_key())?.is_some()
                        || root.stat(&target)?.is_some()
                        || in_batch(&planned, &target)
                    {
                        if number > MAX_KEEP_BOTH {
                            return Err(BackendError::Conflict);
                        }
                        let name = folders::parse_path(&numbered(source.name.as_str(), number))?;
                        target = directory.join(&name);
                        number += 1;
                    }
                }
                Some(ConflictResolution::ReplaceMovingExistingToTrash) => {
                    if taken.is_some_and(|entry| entry.protected) {
                        return Err(BackendError::FileProtected);
                    }
                    if on_disk.is_some_and(|stat| stat.is_dir) || in_batch(&planned, &target) {
                        return Err(BackendError::InvalidValue);
                    }
                    replace = true;
                }
            }
        }
        planned.push(Planned {
            source,
            target,
            replace,
        });
    }
    Ok((planned, conflicts))
}

/// Trashes what is at `path`; nothing is ever deleted instead.
fn trash_existing<R: ManagedFs>(root: &R, path: &RelPath) -> Result<()> {
    if root.stat(path)?.is_none() {
        return Ok(());
    }
    match root.trash(path)? {
        DesktopOutcome::Done => Ok(()),
        DesktopOutcome::Unavailable(_) => Err(BackendError::PermanentDeleteNotConfirmed),
    }
}

/// A file published under the root, with its captured content.
struct Published {
    path: RelPath,
    content: BlobRef,
    replaced: bool,
}

/// Publishes every planned file. On a failure the copies are taken back; files
/// already moved are returned, so that they can still be recorded.
fn publish<R: ManagedFs>(
    root: &R,
    plan: &[Planned<'_>],
    contents: Vec<(Vec<u8>, BlobRef)>,
    mode: AssociateMode,
) -> (Vec<Published>, Option<Result<FileConflictView>>) {
    let mut published: Vec<Published> = Vec::new();
    for (one, (bytes, content)) in plan.iter().zip(contents) {
        let trashed = if one.replace {
            trash_existing(root, &one.target)
        } else {
            Ok(())
        };
        let placement = trashed.and_then(|()| match mode {
            AssociateMode::Move => root.move_in(one.source.chosen, &one.target, None),
            _ => root.place(&bytes, &one.target, None),
        });
        let failure = match placement {
            Ok(Placement::Placed(path)) => {
                published.push(Published {
                    path,
                    content,
                    replaced: one.replace,
                });
                continue;
            }
            Ok(Placement::Skipped) => continue,
            Ok(Placement::Conflict) => Ok(FileConflictView {
                source_name: one.source.name.as_str().to_owned(),
                target: one.target.as_str().to_owned(),
            }),
            Err(cause) => Err(cause),
        };
        if mode != AssociateMode::Move {
            take_back(root, &published);
            published.clear();
        }
        return (published, Some(failure));
    }
    (published, None)
}

/// Removes the copies just made. Best effort: a leftover is reported by the
/// next rescan as a new file.
fn take_back<R: ManagedFs>(root: &R, published: &[Published]) {
    for one in published {
        let _ = root.remove_created(&one.path, &one.content.sha256);
    }
}

fn manage<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    owner: RecordKey,
    sources: &[Source<'_>],
    request: &Associate,
) -> Result<AssociateResult>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let folder = folders::ensure(runner, ports, request.record.clone())?;
    let mut directory = folders::parse_path(
        folder
            .relative_path
            .as_deref()
            .ok_or(BackendError::PathOutsideRoot)?,
    )?;
    if let Some(subfolder) = &request.subfolder {
        directory = directory.join(&folders::parse_path(subfolder)?);
    }
    let (_, root) = ports.require_root()?;
    let (plan, conflicts) = runner.read(OperationId::FilesAssociate, |tx, _| {
        placements(tx, &root, &directory, sources, request.on_conflict)
    })?;
    let refused = |conflicts| {
        Ok(AssociateResult {
            applied: Vec::new(),
            conflicts,
        })
    };
    if !conflicts.is_empty() {
        return refused(conflicts);
    }
    let contents = plan
        .iter()
        .map(|one| {
            let bytes = ports.filesystem.read_external(one.source.chosen.path())?;
            let blob = ports.blobs.put(&bytes)?;
            Ok((bytes, blob))
        })
        .collect::<Result<Vec<_>>>()?;
    let (published, failure) = publish(&root, &plan, contents, request.mode);
    let applied = if published.is_empty() {
        Vec::new()
    } else {
        record(runner, &root, owner, &published).inspect_err(|_| {
            if request.mode != AssociateMode::Move {
                take_back(&root, &published);
            }
        })?
    };
    match failure {
        Some(Err(cause)) => Err(cause),
        Some(Ok(conflict)) => refused(vec![conflict]),
        None => Ok(AssociateResult {
            applied,
            conflicts: Vec::new(),
        }),
    }
}

fn record<S, L, G, F, R>(
    runner: &UseCase<S, L, G, F>,
    root: &R,
    owner: RecordKey,
    published: &[Published],
) -> Result<Vec<FileEntryView>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    R: ManagedFs,
{
    let done = runner.write(OperationId::FilesAssociate, &[], |tx, ctx| {
        require_idle(tx)?;
        let mut applied = Vec::new();
        let mut changed = Vec::new();
        for one in published {
            if one.replaced
                && let Some(mut old) = tx.entry_by_fold_key(&one.path.fold_key())?
            {
                old.state = FileState::Removed;
                changed.push(subject(old.id));
                store(tx, old)?;
            }
            let id = FileEntryId(ctx.ids.next_id());
            let location = StoredLocation::Managed(one.path.clone());
            let seen = observed(root, &one.path)?;
            let entry = new_entry(id, owner, location, seen, ctx.now);
            let entry = insert(tx, ctx.ids, entry, Some(one.content.clone()))?;
            applied.push(view(tx, &entry)?);
            changed.push(subject(id));
        }
        Ok(Done::new(applied, folders::subject_of(owner)).with(changed))
    })?;
    Ok(done.value)
}

pub fn list<S, L, G, F>(
    runner: &UseCase<S, L, G, F>,
    query: &FileQuery,
) -> Result<Page<FileEntryRow>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    let op = OperationId::FilesList;
    let limit = query.page.limit()?;
    let after = query
        .page
        .cursor
        .as_ref()
        .map(|cursor| decode_row_cursor(op, cursor, |_| Ok(None)))
        .transpose()?;
    runner.read(op, |tx, _| {
        let mut entries = tx.list_file_entries(query, after.as_ref(), limit + 1)?;
        let more = entries.len() > usize::from(limit);
        entries.truncate(usize::from(limit));
        let next = entries
            .last()
            .filter(|_| more)
            .map(|last| {
                let keyset = Keyset {
                    key: last.created_at.to_rfc3339(),
                    id: last.id.0,
                };
                encode_row_cursor(op, &keyset)
            })
            .transpose()?;
        let rows = entries
            .iter()
            .map(|entry| row(tx, entry))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

pub fn get<S, L, G, F>(runner: &UseCase<S, L, G, F>, id: FileEntryId) -> Result<FileEntryView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    runner.read(OperationId::FileGet, |tx, _| {
        let entry = tx.file_entry(id)?.ok_or(BackendError::NotFound)?;
        view(tx, &entry)
    })
}

/// Forgets an entry without touching any file.
pub fn remove_reference<S, L, G, F>(
    runner: &UseCase<S, L, G, F>,
    id: FileEntryId,
    expected_revision: i64,
) -> Result<()>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    runner.write(OperationId::FileRemoveReference, &[], |tx, _| {
        require_idle(tx)?;
        let mut entry = current(tx, id, expected_revision)?;
        if entry.protected {
            return Err(BackendError::FileProtected);
        }
        entry.state = FileState::Removed;
        store(tx, entry)?;
        Ok(Done::new((), subject(id)))
    })?;
    Ok(())
}

/// Moves a managed file to the OS trash. Without a trash it is deleted only
/// with `permanent`.
pub fn delete<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    id: FileEntryId,
    expected_revision: i64,
    permanent: Option<UserConfirmed>,
    execution: Execution,
) -> Result<Outcome<DeleteReport>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let deletable = |tx: &mut S::Tx<'_>| {
        require_idle(tx)?;
        let entry = current(tx, id, expected_revision)?;
        if entry.protected {
            return Err(BackendError::FileProtected);
        }
        Ok(entry)
    };
    let outcome = runner.sensitive(
        OperationId::FileDelete,
        &[],
        execution,
        &(id, expected_revision),
        |tx, _| {
            let entry = deletable(tx)?;
            if !folders::is_managed(&entry.location) {
                return Err(BackendError::InvalidValue);
            }
            Ok(PlanBody {
                affected: vec![PlannedRecord {
                    kind: RecordKind::FileEntry,
                    id: id.0,
                    code: None,
                    revision: expected_revision,
                }],
                consequences: vec![Consequence {
                    code: ConsequenceCode::FilesTrashed,
                    count: 1,
                }],
                financial: None,
                provisional: Vec::new(),
            })
        },
        |tx, _| {
            let mut entry = deletable(tx)?;
            let (_, root) = ports.require_root()?;
            let path = folders::managed_path(&entry.location).ok_or(BackendError::InvalidValue)?;
            let trashed = dispose(&root, path, permanent.is_some())?;
            entry.state = FileState::Removed;
            store(tx, entry)?;
            Ok(Done::new(DeleteReport { entry: id, trashed }, subject(id)))
        },
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(done) => Outcome::Applied(done.value),
    })
}

/// Whether the file went to the trash rather than being deleted for good.
fn dispose<R: ManagedFs>(root: &R, path: &RelPath, permanent: bool) -> Result<bool> {
    if root.stat(path)?.is_none() {
        return Ok(true);
    }
    match root.trash(path)? {
        DesktopOutcome::Done => Ok(true),
        DesktopOutcome::Unavailable(DesktopUnavailable::Cancelled) => Err(BackendError::Cancelled),
        DesktopOutcome::Unavailable(_) if permanent => {
            root.delete_permanently(path).map(|()| false)
        }
        DesktopOutcome::Unavailable(_) => Err(BackendError::PermanentDeleteNotConfirmed),
    }
}

/// Chooses whether backups carry the content of a linked file, capturing it at
/// once when they do.
pub fn set_backup_inclusion<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    id: FileEntryId,
    expected_revision: i64,
    include: bool,
) -> Result<FileEntryView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let op = OperationId::FileSetBackupInclusion;
    let path = runner.read(op, |tx, _| {
        let entry = current(tx, id, expected_revision)?;
        match entry.location {
            StoredLocation::Linked(path) => Ok(path),
            StoredLocation::Managed(_) => Err(BackendError::InvalidValue),
        }
    })?;
    let content = include.then(|| read_linked(ports, &path)).transpose()?;
    let done = runner.write(op, &[], |tx, ctx| {
        require_idle(tx)?;
        let mut entry = current(tx, id, expected_revision)?;
        entry.include_content = include;
        if let Some((blob, seen)) = &content {
            capture(tx, ctx.ids, &mut entry, blob.clone(), ctx.now)?;
            entry.observed = Some(*seen);
            entry.state = FileState::Present;
        }
        store(tx, entry)?;
        let entry = tx.file_entry(id)?.ok_or(BackendError::NotFound)?;
        Ok(Done::new(view(tx, &entry)?, subject(id)))
    })?;
    Ok(done.value)
}

fn read_linked<Fs: Filesystem, C>(
    ports: &FilePorts<'_, Fs, C>,
    path: &Path,
) -> Result<(BlobRef, Observed)> {
    let stat = ports.filesystem.stat_external(path)?;
    let stat = stat.ok_or(BackendError::FileMissing)?;
    let blob = ports.blobs.put(&ports.filesystem.read_external(path)?)?;
    let seen = Observed {
        len: stat.len,
        mtime_ns: stat.mtime_ns,
    };
    Ok((blob, seen))
}

/// Writes the stored content back as the working copy. A different file in its
/// place goes to the trash first, never overwritten.
pub fn restore_working_copy<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    id: FileEntryId,
    expected_revision: i64,
) -> Result<FileEntryView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let (_, root) = ports.require_root()?;
    let done = runner.write(OperationId::FileRestoreWorkingCopy, &[], |tx, ctx| {
        require_idle(tx)?;
        let mut entry = current(tx, id, expected_revision)?;
        let path = folders::managed_path(&entry.location)
            .ok_or(BackendError::InvalidValue)?
            .clone();
        let version = current_version(tx, &entry)?.ok_or(BackendError::FileMissing)?;
        let sha256 = version.blob.sha256;
        let intact = root.stat(&path)?.is_some() && root.hash(&path)? == sha256;
        if !intact {
            let bytes = ports.blobs.get(&sha256)?;
            trash_existing(&root, &path)?;
            match root.place(&bytes, &path, None)? {
                Placement::Placed(_) => {}
                Placement::Conflict | Placement::Skipped => return Err(BackendError::Conflict),
            }
        }
        entry.state = FileState::Present;
        entry.observed = observed(&root, &path)?;
        store(tx, entry)?;
        let incident = tx.open_incident(&StoredSubject::FileEntry(id), &sha256)?;
        if let Some(incident) = incident {
            tx.resolve_incident(incident.id, ctx.now, IncidentResolution::Restored)?;
        }
        let entry = tx.file_entry(id)?.ok_or(BackendError::NotFound)?;
        Ok(Done::new(view(tx, &entry)?, subject(id)))
    })?;
    Ok(done.value)
}

/// What the desktop is given: a copy of the stored bytes for a protected entry,
/// else the file itself.
pub fn open<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    id: FileEntryId,
    action: DesktopAction,
) -> Result<DesktopOutcome>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let (entry, version) = runner.read(OperationId::FileOpen, |tx, _| {
        let entry = tx.file_entry(id)?.ok_or(BackendError::NotFound)?;
        let version = current_version(tx, &entry)?;
        Ok((entry, version))
    })?;
    if entry.state == FileState::Removed {
        return Err(BackendError::NotFound);
    }
    let path = match &entry.location {
        _ if entry.protected => {
            let sha256 = version.ok_or(BackendError::FileMissing)?.blob.sha256;
            let bytes = ports.blobs.get(&sha256)?;
            ports
                .desktop
                .viewer_copy(&file_name(&entry.location), &bytes)?
        }
        StoredLocation::Managed(path) => {
            let (_, root) = ports.require_root()?;
            root.stat(path)?.ok_or(BackendError::FileMissing)?;
            root.resolve(path)?
        }
        StoredLocation::Linked(path) => {
            let stat = ports.filesystem.stat_external(path)?;
            stat.ok_or(BackendError::FileMissing)?;
            path.clone()
        }
    };
    match action {
        DesktopAction::Open => ports.desktop.open(&path),
        DesktopAction::Print => ports.desktop.print(&path),
    }
}
