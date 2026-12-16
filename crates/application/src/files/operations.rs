//! Journaled relocation and bulk rename (AD-06): the intent of each step is
//! committed before the filesystem is changed and its result after, so that
//! recovery either finishes a verified operation or takes back only what the
//! journal made.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

use wl_backend_api::{
    BackendError, BulkRename, CancelToken, CleanupReport, Consequence, ConsequenceCode,
    DesktopOutcome, Execution, FolderKind, FsOperationId, FsOperationKind, FsOperationReport,
    FsOperationState, IdempotencyKey, OperationId, Outcome, PathRejection, RecordKind, Result,
    UserChosenPath,
};
use wl_domain::{IdSource, UtcTimestamp, files::FolderPattern, files::RelPath};

use super::folders::{self, Done, FilePorts, awaits_recovery, require_idle};
use super::{
    FileEntryTx, Filesystem, FolderTx, FsOperationTx, ManagedFs, Placement, StepAction, StepState,
    StoredFsOperation, StoredFsStep, StoredLocation,
};
use crate::documents::facts::SnapshotCodec;
use crate::runner::{PlanBody, UseCase};
use crate::{AccessGate, AuditSubject, BusinessStore, CrmTx, Fingerprinter, ProfileLock, WorkTx};

/// The parameters of a relocation, kept only while it is unfinished.
const OLD_ROOT: &str = "old";
const NEW_ROOT: &str = "new";
/// The parameters of a bulk rename.
const KIND: &str = "kind";
const PATTERN: &str = "pattern";

type Params = BTreeMap<String, String>;

struct Change {
    action: StepAction,
    from: RelPath,
    to: RelPath,
    sha256: Option<String>,
}

fn stored_steps(changes: &[Change], at: UtcTimestamp) -> Vec<StoredFsStep> {
    (0..)
        .zip(changes)
        .map(|(seq, change)| StoredFsStep {
            seq,
            action: change.action,
            from: change.from.clone(),
            to: change.to.clone(),
            sha256: change.sha256.clone(),
            state: StepState::Pending,
            updated_at: at,
        })
        .collect()
}

fn count(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}

fn plan_of(code: ConsequenceCode, affected: usize) -> PlanBody {
    PlanBody {
        affected: Vec::new(),
        consequences: vec![Consequence {
            code,
            count: count(affected),
        }],
        financial: None,
        provisional: Vec::new(),
    }
}

fn subject(id: FsOperationId) -> AuditSubject {
    AuditSubject {
        kind: RecordKind::FsOperation.code(),
        id: id.0,
    }
}

fn path_text(path: &Path) -> Result<String> {
    let text = path.to_str().ok_or(BackendError::InvalidValue)?;
    Ok(text.to_owned())
}

fn parameter<'a>(params: &'a Params, name: &str) -> Result<&'a str> {
    let value = params.get(name).ok_or(BackendError::DatasetDamaged)?;
    Ok(value)
}

fn params_of<C: SnapshotCodec>(codec: &C, operation: &StoredFsOperation) -> Result<Params> {
    let params = operation.params.as_deref();
    codec.decode(params.ok_or(BackendError::DatasetDamaged)?.as_bytes())
}

fn encoded<C: SnapshotCodec>(codec: &C, pairs: [(&str, String); 2]) -> Result<String> {
    let params: Params = pairs
        .into_iter()
        .map(|(name, value)| (name.to_owned(), value))
        .collect();
    String::from_utf8(codec.encode(&params)?).map_err(|_| BackendError::InvalidValue)
}

fn report(tx: &mut impl FsOperationTx, id: FsOperationId) -> Result<FsOperationReport> {
    let operation = tx.fs_operation(id)?.ok_or(BackendError::NotFound)?;
    let steps = tx.fs_steps(id)?;
    let done = steps
        .iter()
        .filter(|step| matches!(step.state, StepState::Done | StepState::Verified))
        .count();
    Ok(FsOperationReport {
        id,
        kind: operation.kind,
        state: operation.state,
        total_steps: count(steps.len()),
        done_steps: count(done),
    })
}

/// Everything under the root, each directory before what it holds.
fn walk<R: ManagedFs>(root: &R) -> Result<Vec<(RelPath, bool)>> {
    let mut found = Vec::new();
    let mut pending: Vec<Option<RelPath>> = vec![None];
    while let Some(directory) = pending.pop() {
        for listed in root.list(directory.as_ref())? {
            if listed.stat.is_dir {
                pending.push(Some(listed.path.clone()));
            }
            found.push((listed.path, listed.stat.is_dir));
        }
    }
    found.sort();
    Ok(found)
}

/// Where a relocation goes and the copies that take it there. A target that
/// already holds one of the files is refused, so that rolling back can never
/// remove a file it did not make.
fn relocation<Fs: Filesystem, C>(
    ports: &FilePorts<'_, Fs, C>,
    target: &UserChosenPath,
) -> Result<(PathBuf, PathBuf, Vec<Change>)> {
    let (old_path, old) = ports.require_root()?;
    let new_path = ports
        .policy
        .check_destination(target.path())
        .map_err(BackendError::DestinationRejected)?;
    if new_path.starts_with(&old_path) || old_path.starts_with(&new_path) {
        return Err(BackendError::DestinationRejected(
            PathRejection::InsideDestination,
        ));
    }
    let new = ports.filesystem.open_root(&new_path)?;
    let mut changes = Vec::new();
    for (path, is_dir) in walk(&old)? {
        if new
            .stat(&path)?
            .is_some_and(|stat| !(is_dir && stat.is_dir))
        {
            return Err(BackendError::Conflict);
        }
        changes.push(Change {
            action: StepAction::Copy,
            from: path.clone(),
            to: path.clone(),
            sha256: (!is_dir).then(|| old.hash(&path)).transpose()?,
        });
    }
    Ok((old_path, new_path, changes))
}

fn file_count(changes: &[Change]) -> usize {
    changes.iter().filter(|one| one.sha256.is_some()).count()
}

/// Stores a journal, running and with every step pending.
fn journal(
    tx: &mut impl FsOperationTx,
    ids: &dyn IdSource,
    kind: FsOperationKind,
    params: String,
    key: &IdempotencyKey,
    changes: &[Change],
    at: UtcTimestamp,
) -> Result<FsOperationId> {
    let id = FsOperationId(ids.next_id());
    let operation = StoredFsOperation {
        id,
        kind,
        state: FsOperationState::Running,
        params: Some(params),
        key: key.clone(),
        created_at: at,
        updated_at: at,
    };
    tx.insert_fs_operation(&operation, &stored_steps(changes, at))?;
    Ok(id)
}

/// The roots a running operation changes.
enum Work<R> {
    Relocate {
        /// Read only while copying, so recovery does without it.
        old: Option<R>,
        /// `None` when the target is no longer there.
        new: Option<R>,
        new_path: PathBuf,
        old_path: PathBuf,
    },
    Rename {
        root: R,
        kind: FolderKind,
        pattern: String,
    },
}

fn work<Fs: Filesystem, C: SnapshotCodec>(
    ports: &FilePorts<'_, Fs, C>,
    operation: &StoredFsOperation,
) -> Result<Work<Fs::Root>> {
    let params = params_of(ports.codec, operation)?;
    match operation.kind {
        FsOperationKind::Relocate => {
            let old_path = PathBuf::from(parameter(&params, OLD_ROOT)?);
            let new_path = PathBuf::from(parameter(&params, NEW_ROOT)?);
            Ok(Work::Relocate {
                old: ports.filesystem.open_root(&old_path).ok(),
                new: ports.filesystem.open_root(&new_path).ok(),
                new_path,
                old_path,
            })
        }
        FsOperationKind::BulkRename => {
            let (_, root) = ports.require_root()?;
            Ok(Work::Rename {
                root,
                kind: kind_of(parameter(&params, KIND)?)?,
                pattern: parameter(&params, PATTERN)?.to_owned(),
            })
        }
        FsOperationKind::Cleanup => Err(BackendError::InvalidValue),
    }
}

const KINDS: [(FolderKind, &str); 3] = [
    (FolderKind::Client, "client"),
    (FolderKind::Project, "project"),
    (FolderKind::Job, "job"),
];

fn kind_word(kind: FolderKind) -> Result<&'static str> {
    KINDS
        .iter()
        .find(|(known, _)| *known == kind)
        .map(|(_, word)| *word)
        .ok_or(BackendError::InvalidValue)
}

fn kind_of(word: &str) -> Result<FolderKind> {
    KINDS
        .iter()
        .find(|(_, known)| *known == word)
        .map(|(kind, _)| *kind)
        .ok_or(BackendError::DatasetDamaged)
}

/// Whether the result of `step` is on disk as intended.
fn is_applied<R: ManagedFs>(work: &Work<R>, step: &StoredFsStep) -> Result<bool> {
    match work {
        Work::Relocate { new: None, .. } => Ok(false),
        Work::Relocate { new: Some(new), .. } => match (new.stat(&step.to)?, &step.sha256) {
            (Some(stat), None) => Ok(stat.is_dir),
            (Some(stat), Some(sha256)) => Ok(!stat.is_dir && new.hash(&step.to)? == *sha256),
            (None, _) => Ok(false),
        },
        Work::Rename { root, .. } => {
            Ok(root.stat(&step.to)?.is_some() && root.stat(&step.from)?.is_none())
        }
    }
}

/// The journal of one operation, written one admitted step at a time.
struct Journal<'a, S, L, G, F> {
    runner: &'a UseCase<S, L, G, F>,
    op: OperationId,
    id: FsOperationId,
}

impl<S, L, G, F> Journal<'_, S, L, G, F>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    fn load(&self) -> Result<(StoredFsOperation, Vec<StoredFsStep>)> {
        self.runner.read(self.op, |tx, _| {
            let operation = tx.fs_operation(self.id)?.ok_or(BackendError::NotFound)?;
            Ok((operation, tx.fs_steps(self.id)?))
        })
    }

    fn mark(&self, step: &StoredFsStep, state: StepState) -> Result<()> {
        self.runner.step(self.op, &[], |tx, ctx| {
            let mut marked = step.clone();
            marked.state = state;
            marked.updated_at = ctx.now;
            tx.update_fs_step(self.id, &marked)
        })
    }

    fn report(&self) -> Result<FsOperationReport> {
        self.runner.read(self.op, |tx, _| report(tx, self.id))
    }

    fn apply<R: ManagedFs>(&self, work: &Work<R>, step: &StoredFsStep) -> Result<()> {
        self.mark(step, StepState::Intent)?;
        match work {
            Work::Relocate { old, new, .. } => {
                let new = new.as_ref().ok_or(BackendError::BusinessRootUnavailable)?;
                match &step.sha256 {
                    None => new.ensure_dir(&step.to)?,
                    Some(_) => {
                        let old = old.as_ref().ok_or(BackendError::BusinessRootUnavailable)?;
                        let bytes = old.read(&step.from)?;
                        match new.place(&bytes, &step.to, None)? {
                            Placement::Placed(_) => {}
                            Placement::Conflict | Placement::Skipped => {
                                // Not ours: rolling back must leave it alone.
                                self.mark(step, StepState::Pending)?;
                                return Err(BackendError::Conflict);
                            }
                        }
                    }
                }
            }
            Work::Rename { root, .. } => root.rename_no_replace(&step.from, &step.to)?,
        }
        self.mark(step, StepState::Done)?;
        if !is_applied(work, step)? {
            return Err(BackendError::Conflict);
        }
        self.mark(step, StepState::Verified)
    }

    fn run<R: ManagedFs>(
        &self,
        work: &Work<R>,
        steps: &[StoredFsStep],
        cancel: &CancelToken,
    ) -> Result<()> {
        for step in steps {
            if cancel.is_cancelled() {
                return Err(BackendError::Cancelled);
            }
            self.apply(work, step)?;
        }
        Ok(())
    }

    /// Takes back what the journal made: copies whose content still matches, or
    /// renames, newest first.
    fn roll_back<R: ManagedFs>(&self, work: &Work<R>) -> Result<()> {
        let (_, steps) = self.load()?;
        let touched = steps
            .iter()
            .rev()
            .filter(|step| !matches!(step.state, StepState::Pending | StepState::Reverted));
        for step in touched {
            match work {
                Work::Relocate { new: Some(new), .. } => {
                    if let Some(sha256) = &step.sha256 {
                        new.remove_created(&step.to, sha256)?;
                    }
                }
                Work::Relocate { new: None, .. } => {}
                Work::Rename { root, .. } => {
                    if root.stat(&step.to)?.is_some() && root.stat(&step.from)?.is_none() {
                        root.rename_no_replace(&step.to, &step.from)?;
                    }
                }
            }
            self.mark(step, StepState::Reverted)?;
        }
        self.runner.step(self.op, &[], |tx, ctx| {
            close(tx, self.id, FsOperationState::RolledBack, ctx.now)
        })
    }
}

/// Ends an operation; a finished one keeps no parameters.
fn close(
    tx: &mut impl FsOperationTx,
    id: FsOperationId,
    state: FsOperationState,
    at: UtcTimestamp,
) -> Result<()> {
    let mut operation = tx.fs_operation(id)?.ok_or(BackendError::NotFound)?;
    operation.state = state;
    operation.params = None;
    operation.updated_at = at;
    tx.update_fs_operation(&operation)
}

/// The key of the cleanup a finished relocation leaves to the owner.
fn cleanup_key(relocation: FsOperationId) -> IdempotencyKey {
    IdempotencyKey(format!("cleanup-{}", relocation.0))
}

/// Points the records at the folders' new names.
fn rename_rows(
    tx: &mut (impl FolderTx + FileEntryTx),
    steps: &[StoredFsStep],
    kind: FolderKind,
    pattern: &str,
) -> Result<()> {
    let moved = |location: &StoredLocation| {
        let path = folders::managed_path(location)?;
        steps
            .iter()
            .find_map(|step| folders::rebased(path, &step.from, &step.to))
            .map(StoredLocation::Managed)
    };
    for mut folder in tx.record_folders()? {
        if let Some(location) = moved(&folder.location) {
            folder.location = location;
            folder.revision += 1;
            tx.save_record_folder(&folder)?;
        }
    }
    for mut entry in tx.live_file_entries(None)? {
        if let Some(location) = moved(&entry.location) {
            entry.location = location;
            entry.revision += 1;
            tx.update_file_entry(&entry)?;
        }
    }
    if let Some(mut template) = tx.folder_template(kind)? {
        template.name_pattern = pattern.to_owned();
        template.revision += 1;
        tx.save_folder_template(&template)?;
    }
    Ok(())
}

/// Switches to the verified result. A relocation leaves its originals in place
/// and journals their removal for the owner to confirm.
fn finish<S, L, G, F, Fs, C>(
    journal: &Journal<'_, S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    work: &Work<Fs::Root>,
) -> Result<()>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
    C: SnapshotCodec,
{
    if let Work::Relocate { new_path, .. } = work {
        ports.settings.set_business_root(new_path)?;
    }
    let (operation, steps) = journal.load()?;
    journal.runner.step(journal.op, &[], |tx, ctx| {
        match work {
            Work::Relocate {
                old_path, new_path, ..
            } => {
                let params = encoded(
                    ports.codec,
                    [
                        (OLD_ROOT, path_text(old_path)?),
                        (NEW_ROOT, path_text(new_path)?),
                    ],
                )?;
                let removals: Vec<_> = steps
                    .iter()
                    .map(|step| StoredFsStep {
                        action: StepAction::Trash,
                        state: StepState::Pending,
                        updated_at: ctx.now,
                        ..step.clone()
                    })
                    .collect();
                let cleanup = StoredFsOperation {
                    id: FsOperationId(ctx.ids.next_id()),
                    kind: FsOperationKind::Cleanup,
                    state: FsOperationState::Planned,
                    params: Some(params),
                    key: cleanup_key(operation.id),
                    created_at: ctx.now,
                    updated_at: ctx.now,
                };
                tx.insert_fs_operation(&cleanup, &removals)?;
            }
            Work::Rename { kind, pattern, .. } => rename_rows(tx, &steps, *kind, pattern)?,
        }
        close(tx, operation.id, FsOperationState::Done, ctx.now)
    })
}

/// Runs a new journal to its end; a failure takes back what it made. If that
/// fails too, the journal stays for recovery.
fn execute<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    op: OperationId,
    id: FsOperationId,
    cancel: &CancelToken,
) -> Result<FsOperationReport>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
    C: SnapshotCodec,
{
    let journal = Journal { runner, op, id };
    let (operation, steps) = journal.load()?;
    let work = work(ports, &operation)?;
    if let Err(cause) = journal.run(&work, &steps, cancel) {
        // The cause is what the caller needs.
        let _ = journal.roll_back(&work);
        return Err(cause);
    }
    finish(&journal, ports, &work)?;
    journal.report()
}

/// The journal a confirmation created, or found under its key.
struct Started {
    id: FsOperationId,
    fresh: bool,
}

/// Executes a fresh journal; a repeated key only reports the first one.
fn conclude<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    op: OperationId,
    outcome: Outcome<Done<Started>>,
    cancel: &CancelToken,
) -> Result<Outcome<FsOperationReport>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
    C: SnapshotCodec,
{
    let started = match outcome {
        Outcome::Planned(plan) => return Ok(Outcome::Planned(plan)),
        Outcome::Applied(done) => done.value,
    };
    let report = if started.fresh {
        execute(runner, ports, op, started.id, cancel)?
    } else {
        runner.read(op, |tx, _| report(tx, started.id))?
    };
    Ok(Outcome::Applied(report))
}

fn replayed(ids: &[wl_domain::RecordId]) -> Result<Done<Started>> {
    let id = FsOperationId(*ids.first().ok_or(BackendError::DatasetDamaged)?);
    Ok(Done::new(Started { id, fresh: false }, subject(id)))
}

/// Copies the Business root to `target`, verifies every copy, then switches.
pub fn relocate<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    target: &UserChosenPath,
    execution: Execution,
    key: &IdempotencyKey,
    cancel: &CancelToken,
) -> Result<Outcome<FsOperationReport>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
    C: SnapshotCodec,
{
    let op = OperationId::RelocationRun;
    let outcome = runner.sensitive_keyed(
        op,
        &[],
        Some(key),
        execution,
        &path_text(target.path())?,
        |tx, _| {
            require_idle(tx)?;
            let (_, _, changes) = relocation(ports, target)?;
            Ok(plan_of(ConsequenceCode::FilesCopied, file_count(&changes)))
        },
        |tx, ctx| {
            let (old, new, changes) = relocation(ports, target)?;
            let params = encoded(
                ports.codec,
                [(OLD_ROOT, path_text(&old)?), (NEW_ROOT, path_text(&new)?)],
            )?;
            let kind = FsOperationKind::Relocate;
            let id = journal(tx, ctx.ids, kind, params, key, &changes, ctx.now)?;
            Ok(Done::new(Started { id, fresh: true }, subject(id)))
        },
        |_, ids| replayed(ids),
    )?;
    conclude(runner, ports, op, outcome, cancel)
}

/// The folder renames a new name pattern asks for.
fn renames<R: ManagedFs>(
    tx: &mut (impl CrmTx + WorkTx + FolderTx + FileEntryTx),
    root: &R,
    kind: FolderKind,
    pattern: &FolderPattern,
) -> Result<Vec<Change>> {
    let entries = tx.live_file_entries(None)?;
    let mut targets = HashSet::new();
    let mut changes = Vec::new();
    for folder in tx.record_folders()? {
        let Some(from) = folders::managed_path(&folder.location) else {
            continue;
        };
        let record = folders::folder_owner(tx, folder.owner)?;
        if record.kind != kind || !root.stat(from)?.is_some_and(|stat| stat.is_dir) {
            continue;
        }
        let name = folders::parse_path(&pattern.expand(&record.code, &record.name))?;
        let to = match from.as_str().rsplit_once('/') {
            Some((parent, _)) => folders::parse_path(parent)?.join(&name),
            None => name,
        };
        // A change of case alone is not supported: the two names collide.
        if to.fold_key() == from.fold_key() {
            continue;
        }
        let protected = entries.iter().any(|entry| {
            entry.protected
                && folders::managed_path(&entry.location)
                    .is_some_and(|path| folders::rebased(path, from, &to).is_some())
        });
        if protected {
            return Err(BackendError::FileProtected);
        }
        if !targets.insert(to.fold_key())
            || root.stat(&to)?.is_some()
            || tx.folder_by_fold_key(&to.fold_key())?.is_some()
        {
            return Err(BackendError::Conflict);
        }
        changes.push(Change {
            action: StepAction::Rename,
            from: from.clone(),
            to,
            sha256: None,
        });
    }
    Ok(changes)
}

/// Renames the folders of one kind to a new pattern, which becomes the
/// template's.
pub fn bulk_rename<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    request: &BulkRename,
    execution: Execution,
    key: &IdempotencyKey,
    cancel: &CancelToken,
) -> Result<Outcome<FsOperationReport>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
    C: SnapshotCodec,
{
    let word = kind_word(request.kind)?;
    let pattern =
        FolderPattern::parse(&request.name_pattern).map_err(|_| BackendError::InvalidValue)?;
    let op = OperationId::FoldersBulkRename;
    let outcome = runner.sensitive_keyed(
        op,
        &[],
        Some(key),
        execution,
        request,
        |tx, _| {
            require_idle(tx)?;
            let (_, root) = ports.require_root()?;
            let changes = renames(tx, &root, request.kind, &pattern)?;
            Ok(plan_of(ConsequenceCode::FoldersRenamed, changes.len()))
        },
        |tx, ctx| {
            let (_, root) = ports.require_root()?;
            let changes = renames(tx, &root, request.kind, &pattern)?;
            let params = encoded(
                ports.codec,
                [
                    (KIND, word.to_owned()),
                    (PATTERN, pattern.as_str().to_owned()),
                ],
            )?;
            let kind = FsOperationKind::BulkRename;
            let id = journal(tx, ctx.ids, kind, params, key, &changes, ctx.now)?;
            Ok(Done::new(Started { id, fresh: true }, subject(id)))
        },
        |_, ids| replayed(ids),
    )?;
    conclude(runner, ports, op, outcome, cancel)
}

/// Finishes or takes back every interrupted operation. An operation is finished
/// only when every step is verified and still holds.
pub fn recover<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
) -> Result<Vec<FsOperationReport>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
    C: SnapshotCodec,
{
    let op = OperationId::FilesRecover;
    let pending = runner.read(op, |tx, _| tx.pending_fs_operations())?;
    let mut reports = Vec::new();
    for operation in pending.into_iter().filter(awaits_recovery) {
        let journal = Journal {
            runner,
            op,
            id: operation.id,
        };
        let (_, steps) = journal.load()?;
        let work = work(ports, &operation)?;
        // Once the settings name the new root, going back would remove files
        // from the root in use.
        let switched = match &work {
            Work::Relocate { new_path, .. } => {
                ports.settings.business_root()?.as_ref() == Some(new_path)
            }
            Work::Rename { .. } => false,
        };
        if switched || is_verified(&work, &steps)? {
            finish(&journal, ports, &work)?;
        } else {
            journal.roll_back(&work)?;
        }
        reports.push(journal.report()?);
    }
    Ok(reports)
}

fn is_verified<R: ManagedFs>(work: &Work<R>, steps: &[StoredFsStep]) -> Result<bool> {
    for step in steps {
        if step.state != StepState::Verified || !is_applied(work, step)? {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Sends the originals a relocation left to the trash. A file changed since it
/// was copied, or one the trash cannot take, is kept.
fn remove_originals<R: ManagedFs>(root: &R, steps: &[StoredFsStep]) -> Result<CleanupReport> {
    let mut report = CleanupReport {
        removed: 0,
        kept: 0,
    };
    // Newest first, so that a directory is seen after what it held.
    for step in steps.iter().rev() {
        let Some(stat) = root.stat(&step.from)? else {
            continue;
        };
        match &step.sha256 {
            None => {
                if stat.is_dir && root.list(Some(&step.from))?.is_empty() {
                    root.trash(&step.from)?;
                }
            }
            Some(sha256) => {
                let unchanged = !stat.is_dir && root.hash(&step.from)? == *sha256;
                if unchanged && root.trash(&step.from)? == DesktopOutcome::Done {
                    report.removed += 1;
                } else {
                    report.kept += 1;
                }
            }
        }
    }
    Ok(report)
}

/// The cleanup journal of a finished relocation.
fn cleanup_of(tx: &mut impl FsOperationTx, id: FsOperationId) -> Result<StoredFsOperation> {
    let relocation = tx.fs_operation(id)?.ok_or(BackendError::NotFound)?;
    if relocation.kind != FsOperationKind::Relocate {
        return Err(BackendError::InvalidValue);
    }
    match relocation.state {
        FsOperationState::Done => tx
            .fs_operation_by_key(&cleanup_key(id))?
            .ok_or(BackendError::NotFound),
        FsOperationState::Planned | FsOperationState::Running => {
            Err(BackendError::FsOperationPending)
        }
        FsOperationState::RolledBack | FsOperationState::Failed => Err(BackendError::InvalidValue),
    }
}

/// The old root of a cleanup still to do, refused if it is in use again.
fn old_root<Fs: Filesystem, C: SnapshotCodec>(
    ports: &FilePorts<'_, Fs, C>,
    cleanup: &StoredFsOperation,
) -> Result<Fs::Root> {
    let params = params_of(ports.codec, cleanup)?;
    let old = PathBuf::from(parameter(&params, OLD_ROOT)?);
    let (current, _) = ports.require_root()?;
    if old.starts_with(&current) || current.starts_with(&old) {
        return Err(BackendError::Conflict);
    }
    ports.filesystem.open_root(&old)
}

pub fn cleanup<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    relocation: FsOperationId,
    execution: Execution,
) -> Result<Outcome<CleanupReport>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
    C: SnapshotCodec,
{
    let outcome = runner.sensitive(
        OperationId::RelocationCleanup,
        &[],
        execution,
        &relocation,
        |tx, _| {
            require_idle(tx)?;
            let cleanup = cleanup_of(tx, relocation)?;
            let mut files = 0;
            if cleanup.state == FsOperationState::Planned {
                old_root(ports, &cleanup)?;
                let steps = tx.fs_steps(cleanup.id)?;
                files = steps.iter().filter(|step| step.sha256.is_some()).count();
            }
            Ok(plan_of(ConsequenceCode::FilesTrashed, files))
        },
        |tx, ctx| {
            require_idle(tx)?;
            let cleanup = cleanup_of(tx, relocation)?;
            let mut report = CleanupReport {
                removed: 0,
                kept: 0,
            };
            if cleanup.state == FsOperationState::Planned {
                let root = old_root(ports, &cleanup)?;
                report = remove_originals(&root, &tx.fs_steps(cleanup.id)?)?;
                close(tx, cleanup.id, FsOperationState::Done, ctx.now)?;
            }
            Ok(Done::new(report, subject(cleanup.id)))
        },
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(done) => Outcome::Applied(done.value),
    })
}
