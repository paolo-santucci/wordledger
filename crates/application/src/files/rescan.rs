//! Rescan of record folders and reconciliation. A rescan records what it sees
//! and never decides for the owner.

use std::collections::{HashMap, HashSet};

use wl_backend_api::{
    BackendError, CancelToken, FileEntryId, FileResolution, FileState, FoundFile, IncidentId,
    OperationId, PossibleMove, ReconcileReport, RescanReport, RescanScope, Result, UserChosenPath,
};
use wl_domain::{IdSource, UtcTimestamp, files::RelPath};

use super::folders::{self, Done, FilePorts, dataset_subject, record_key, require_idle};
use super::{
    FileEntryTx, Filesystem, FolderTx, IncidentResolution, IncidentTx, ManagedFs, Observed,
    StoredFileEntry, StoredIncident, StoredLocation, StoredRecordFolder, StoredSubject, entries,
};
use crate::documents::{BlobRef, BlobTx, RecordKey};
use crate::runner::UseCase;
use crate::{AccessGate, BusinessStore, Fingerprinter, ProfileLock};

/// What the filesystem showed for one entry.
enum Seen {
    Same(Observed),
    /// The content, or for a linked file without content its size or time,
    /// differs. `sha256` and `content` are known only if the file was read.
    Changed {
        observed: Observed,
        sha256: Option<String>,
        content: Option<BlobRef>,
    },
    Missing,
}

/// An entry as it was read, with the digest it should have.
struct Known {
    entry: StoredFileEntry,
    sha256: Option<String>,
}

fn observe<Fs: Filesystem, C>(
    ports: &FilePorts<'_, Fs, C>,
    root: &Fs::Root,
    known: &Known,
) -> Result<Seen> {
    let entry = &known.entry;
    match &entry.location {
        StoredLocation::Managed(path) => {
            let Some(stat) = root.stat(path)?.filter(|stat| !stat.is_dir) else {
                return Ok(Seen::Missing);
            };
            let observed = Observed {
                len: stat.len,
                mtime_ns: stat.mtime_ns,
            };
            let sha256 = root.hash(path)?;
            if known.sha256.as_ref() == Some(&sha256) {
                return Ok(Seen::Same(observed));
            }
            let content = (!entry.protected)
                .then(|| ports.blobs.put(&root.read(path)?))
                .transpose()?;
            Ok(Seen::Changed {
                observed,
                sha256: Some(sha256),
                content,
            })
        }
        StoredLocation::Linked(path) => {
            let Some(stat) = ports.filesystem.stat_external(path)? else {
                return Ok(Seen::Missing);
            };
            let observed = Observed {
                len: stat.len,
                mtime_ns: stat.mtime_ns,
            };
            if !entry.include_content {
                return Ok(if entry.observed.is_none_or(|before| before == observed) {
                    Seen::Same(observed)
                } else {
                    Seen::Changed {
                        observed,
                        sha256: None,
                        content: None,
                    }
                });
            }
            let blob = ports.blobs.put(&ports.filesystem.read_external(path)?)?;
            Ok(if known.sha256.as_ref() == Some(&blob.sha256) {
                Seen::Same(observed)
            } else {
                Seen::Changed {
                    observed,
                    sha256: Some(blob.sha256.clone()),
                    content: Some(blob),
                }
            })
        }
    }
}

fn check(cancel: &CancelToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(BackendError::Cancelled)
    } else {
        Ok(())
    }
}

/// The untracked files in the record folders of the scope. A folder of another
/// record is left to that record.
fn untracked<R: ManagedFs>(
    root: &R,
    folders: &[StoredRecordFolder],
    scope: Option<RecordKey>,
    tracked: &HashSet<String>,
    cancel: &CancelToken,
) -> Result<Vec<(RelPath, RecordKey)>> {
    let record_folders: HashSet<String> = folders
        .iter()
        .filter_map(|folder| folders::managed_path(&folder.location))
        .map(RelPath::fold_key)
        .collect();
    let mut found = Vec::new();
    for folder in folders {
        if scope.is_some_and(|owner| owner != folder.owner) {
            continue;
        }
        let mut pending: Vec<RelPath> = folders::managed_path(&folder.location)
            .into_iter()
            .cloned()
            .collect();
        while let Some(directory) = pending.pop() {
            check(cancel)?;
            if !root.stat(&directory)?.is_some_and(|stat| stat.is_dir) {
                continue;
            }
            for listed in root.list(Some(&directory))? {
                let key = listed.path.fold_key();
                if listed.stat.is_dir {
                    if !record_folders.contains(&key) {
                        pending.push(listed.path);
                    }
                } else if !tracked.contains(&key) {
                    found.push((listed.path, folder.owner));
                }
            }
        }
    }
    found.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(found)
}

/// Records an incident unless one is already open for the same content.
fn raise(
    tx: &mut impl IncidentTx,
    ids: &dyn IdSource,
    entry: FileEntryId,
    expected: &str,
    observed_sha256: Option<String>,
    at: UtcTimestamp,
) -> Result<()> {
    let subject = StoredSubject::FileEntry(entry);
    if tx.open_incident(&subject, expected)?.is_some() {
        return Ok(());
    }
    tx.insert_incident(&StoredIncident {
        id: IncidentId(ids.next_id()),
        subject,
        expected_sha256: expected.to_owned(),
        observed_sha256,
        detected_at: at,
        resolved: None,
    })
}

/// Persists one observation. Returns whether the entry changed.
fn persist(
    tx: &mut (impl BlobTx + FileEntryTx + IncidentTx),
    ids: &dyn IdSource,
    known: &Known,
    seen: &Seen,
    at: UtcTimestamp,
) -> Result<bool> {
    let id = known.entry.id;
    // Another change since the files were read wins over this observation.
    let Some(before) = tx
        .file_entry(id)?
        .filter(|entry| entry.revision == known.entry.revision)
    else {
        return Ok(false);
    };
    let mut entry = before.clone();
    match seen {
        Seen::Same(observed) => {
            entry.state = FileState::Present;
            entry.observed = Some(*observed);
            let subject = StoredSubject::FileEntry(id);
            if let Some(sha256) = &known.sha256
                && let Some(open) = tx.open_incident(&subject, sha256)?
            {
                tx.resolve_incident(open.id, at, IncidentResolution::Restored)?;
            }
        }
        Seen::Changed {
            observed, content, ..
        } if !entry.protected => {
            entry.state = FileState::Modified;
            entry.observed = Some(*observed);
            if let Some(blob) = content {
                entries::capture(tx, ids, &mut entry, blob.clone(), at)?;
            }
        }
        Seen::Changed { sha256, .. } => {
            entry.state = FileState::Incident;
            if let Some(expected) = &known.sha256 {
                raise(tx, ids, id, expected, sha256.clone(), at)?;
            }
        }
        Seen::Missing if entry.protected => {
            entry.state = FileState::Incident;
            if let Some(expected) = &known.sha256 {
                raise(tx, ids, id, expected, None, at)?;
            }
        }
        Seen::Missing => entry.state = FileState::Missing,
    }
    if entry == before {
        return Ok(false);
    }
    entries::store(tx, entry)?;
    Ok(true)
}

pub fn rescan<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    scope: RescanScope,
    cancel: &CancelToken,
) -> Result<RescanReport>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    // An unreachable root fails here rather than marking every file missing.
    let (_, root) = ports.require_root()?;
    let owner = match &scope {
        RescanScope::All => None,
        RescanScope::Record(record) => Some(record_key(record)),
    };
    let op = OperationId::FilesRescan;
    let (known, tracked, record_folders) = runner.read(op, |tx, _| {
        require_idle(tx)?;
        let mut known = Vec::new();
        for entry in tx.live_file_entries(owner)? {
            let sha256 = entries::current_version(tx, &entry)?.map(|version| version.blob.sha256);
            known.push(Known { entry, sha256 });
        }
        let tracked: HashSet<String> = tx
            .live_file_entries(None)?
            .iter()
            .filter_map(|entry| folders::managed_path(&entry.location))
            .map(RelPath::fold_key)
            .collect();
        Ok((known, tracked, tx.record_folders()?))
    })?;

    let mut observations = Vec::with_capacity(known.len());
    let mut report = RescanReport {
        new: Vec::new(),
        modified: Vec::new(),
        missing: Vec::new(),
        moved: Vec::new(),
    };
    for one in &known {
        check(cancel)?;
        let seen = observe(ports, &root, one)?;
        match &seen {
            Seen::Changed { .. } if !one.entry.protected => report.modified.push(one.entry.id),
            Seen::Missing => report.missing.push(one.entry.id),
            Seen::Changed { .. } | Seen::Same(_) => {}
        }
        observations.push(seen);
    }

    let found = untracked(&root, &record_folders, owner, &tracked, cancel)?;
    let mut digests: HashMap<String, Vec<String>> = HashMap::new();
    if !report.missing.is_empty() {
        for (path, _) in &found {
            check(cancel)?;
            let paths = digests.entry(root.hash(path)?).or_default();
            paths.push(path.as_str().to_owned());
        }
    }
    for (one, seen) in known.iter().zip(&observations) {
        let movable = matches!(seen, Seen::Missing)
            && !one.entry.protected
            && folders::is_managed(&one.entry.location);
        let candidates = one.sha256.as_ref().and_then(|sha256| digests.get(sha256));
        if let Some(candidates) = candidates.filter(|_| movable) {
            report
                .moved
                .extend(candidates.iter().map(|found| PossibleMove {
                    missing: one.entry.id,
                    found: found.clone(),
                }));
        }
    }
    report.new = found
        .into_iter()
        .map(|(path, owner)| FoundFile {
            relative_path: path.as_str().to_owned(),
            record: Some(folders::record_ref(owner)),
        })
        .collect();

    runner.write(op, &[], |tx, ctx| {
        require_idle(tx)?;
        let mut changed = Vec::new();
        for (one, seen) in known.iter().zip(&observations) {
            if persist(tx, ctx.ids, one, seen, ctx.now)? {
                changed.push(entries::subject(one.entry.id));
            }
        }
        Ok(Done::new((), dataset_subject(tx, "file_rescan")?).with(changed))
    })?;
    Ok(report)
}

/// Applies the owner's answers, each on its own.
pub fn reconcile<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    resolutions: &[FileResolution],
) -> Result<ReconcileReport>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let mut report = ReconcileReport {
        applied: 0,
        refused: Vec::new(),
    };
    for resolution in resolutions {
        let (entry, result) = match resolution {
            FileResolution::AcceptMove { missing, found } => {
                (Some(*missing), accept_move(runner, ports, *missing, found))
            }
            FileResolution::Relink { entry, path } => {
                (Some(*entry), relink(runner, ports, *entry, path))
            }
            FileResolution::Adopt { found, record } => {
                (None, adopt_found(runner, ports, found, record_key(record)))
            }
            FileResolution::KeepMissing(entry) => (Some(*entry), keep_missing(runner, *entry)),
            FileResolution::RestoreFromStore(entry) => {
                (Some(*entry), restore(runner, ports, *entry))
            }
        };
        match (result, entry) {
            (Ok(()), _) => report.applied += 1,
            (Err(cause), Some(entry)) if is_refusal(cause) => report.refused.push(entry),
            (Err(cause), _) => return Err(cause),
        }
    }
    Ok(report)
}

/// A failure about the one entry, after which the others are still applied.
fn is_refusal(cause: BackendError) -> bool {
    use BackendError as E;
    matches!(
        cause,
        E::Conflict
            | E::NotFound
            | E::InvalidValue
            | E::FileProtected
            | E::FileMissing
            | E::PathUnsafe(_)
            | E::PathOutsideRoot
            | E::PathCaseCollision
            | E::PathLinkEscape
    )
}

/// An entry that may be pointed elsewhere.
fn movable(tx: &mut impl FileEntryTx, id: FileEntryId) -> Result<StoredFileEntry> {
    let entry = tx
        .file_entry(id)?
        .filter(|entry| entry.state != FileState::Removed)
        .ok_or(BackendError::NotFound)?;
    if entry.protected {
        return Err(BackendError::FileProtected);
    }
    Ok(entry)
}

fn untaken(tx: &mut impl FileEntryTx, path: &RelPath, entry: Option<FileEntryId>) -> Result<()> {
    match tx.entry_by_fold_key(&path.fold_key())? {
        Some(taken) if Some(taken.id) != entry => Err(BackendError::Conflict),
        _ => Ok(()),
    }
}

/// Follows a move only while the found file still holds the entry's content.
fn accept_move<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    missing: FileEntryId,
    found: &str,
) -> Result<()>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let (_, root) = ports.require_root()?;
    let found = folders::parse_path(found)?;
    runner.write(OperationId::FilesReconcile, &[], |tx, _| {
        require_idle(tx)?;
        let mut entry = movable(tx, missing)?;
        if entry.state != FileState::Missing || !folders::is_managed(&entry.location) {
            return Err(BackendError::Conflict);
        }
        untaken(tx, &found, Some(missing))?;
        let version = entries::current_version(tx, &entry)?.ok_or(BackendError::Conflict)?;
        if root.stat(&found)?.is_none() || root.hash(&found)? != version.blob.sha256 {
            return Err(BackendError::Conflict);
        }
        entry.location = StoredLocation::Managed(found.clone());
        entry.state = FileState::Present;
        entry.observed = entries::observed(&root, &found)?;
        entries::store(tx, entry)?;
        Ok(Done::new((), entries::subject(missing)))
    })?;
    Ok(())
}

/// Points an entry at a file the owner chose.
fn relink<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    id: FileEntryId,
    chosen: &UserChosenPath,
) -> Result<()>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let path = chosen.path();
    let stat = ports.filesystem.stat_external(path)?;
    let stat = stat.ok_or(BackendError::FileMissing)?;
    if stat.is_dir {
        return Err(BackendError::InvalidValue);
    }
    let observed = Observed {
        len: stat.len,
        mtime_ns: stat.mtime_ns,
    };
    runner.write(OperationId::FilesReconcile, &[], |tx, ctx| {
        require_idle(tx)?;
        let mut entry = movable(tx, id)?;
        let read = if folders::is_managed(&entry.location) {
            let (_, root) = ports.require_root()?;
            let target = root.relative(path)?.ok_or(BackendError::PathOutsideRoot)?;
            untaken(tx, &target, Some(id))?;
            let bytes = root.read(&target)?;
            entry.location = StoredLocation::Managed(target);
            Some(bytes)
        } else {
            entry.location = StoredLocation::Linked(path.to_path_buf());
            entry
                .include_content
                .then(|| ports.filesystem.read_external(path))
                .transpose()?
        };
        if let Some(bytes) = read {
            let blob = ports.blobs.put(&bytes)?;
            entries::capture(tx, ctx.ids, &mut entry, blob, ctx.now)?;
        }
        entry.state = FileState::Present;
        entry.observed = Some(observed);
        entries::store(tx, entry)?;
        Ok(Done::new((), entries::subject(id)))
    })?;
    Ok(())
}

/// Tracks a file the rescan reported as new.
fn adopt_found<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    found: &str,
    owner: RecordKey,
) -> Result<()>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let (_, root) = ports.require_root()?;
    let path = folders::parse_path(found)?;
    let blob = ports.blobs.put(&root.read(&path)?)?;
    runner.write(OperationId::FilesReconcile, &[], |tx, ctx| {
        require_idle(tx)?;
        folders::folder_owner(tx, owner)?;
        untaken(tx, &path, None)?;
        let id = FileEntryId(ctx.ids.next_id());
        let location = StoredLocation::Managed(path.clone());
        let seen = entries::observed(&root, &path)?;
        let entry = entries::new_entry(id, owner, location, seen, ctx.now);
        entries::insert(tx, ctx.ids, entry, Some(blob.clone()))?;
        Ok(Done::new((), entries::subject(id)))
    })?;
    Ok(())
}

/// The owner keeps the association of a missing file; nothing changes.
fn keep_missing<S, L, G, F>(runner: &UseCase<S, L, G, F>, id: FileEntryId) -> Result<()>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    runner.read(OperationId::FilesReconcile, |tx, _| {
        let entry = tx.file_entry(id)?.ok_or(BackendError::NotFound)?;
        if entry.state == FileState::Missing {
            Ok(())
        } else {
            Err(BackendError::Conflict)
        }
    })
}

fn restore<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    id: FileEntryId,
) -> Result<()>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let revision = entries::get(runner, id)?.row.revision;
    entries::restore_working_copy(runner, ports, id, revision).map(drop)
}
