//! Folder templates, record folders and the Business root, with the pieces the
//! other file use cases share.

use std::path::PathBuf;

use wl_backend_api::{
    BackendError, ClientId, FileMode, FolderKind, FolderTemplateInput, FolderTemplateView, JobId,
    OperationId, ProjectId, RecordFolderView, RecordKind, RecordRef, Result, RootView,
    SettingState, UnsafePathReason, UserChosenPath,
};
use wl_domain::files::{
    FolderLanguage, FolderPattern, PathRefusal, PatternError, RelPath, default_name_pattern,
    default_subfolders,
};
use wl_domain::{RecordId, UtcTimestamp};

use super::{
    DesktopPort, Filesystem, FolderOrigin, FolderTx, FsOperationTx, ManagedFs, ProfileSettings,
    StoredFolderTemplate, StoredFsOperation, StoredLocation, StoredRecordFolder,
};
use crate::documents::{BlobStore, RecordKey};
use crate::revision;
use crate::runner::{Audited, UseCase};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, CrmTx, Fingerprinter, PathPolicy,
    ProfileLock, ReferenceTx, WorkTx,
};

const KINDS: [FolderKind; 4] = [
    FolderKind::Client,
    FolderKind::Project,
    FolderKind::Job,
    FolderKind::Root,
];
/// Where the default client layout holds its projects and independent jobs.
const PROJECTS: usize = 6;
const JOBS: usize = 7;

/// What the file use cases need beyond the business store.
pub struct FilePorts<'a, Fs, C> {
    pub filesystem: &'a Fs,
    pub desktop: &'a dyn DesktopPort,
    pub settings: &'a dyn ProfileSettings,
    pub blobs: &'a dyn BlobStore,
    /// Which folders may become a Business root.
    pub policy: &'a dyn PathPolicy,
    /// Encodes the parameters of journaled operations.
    pub codec: &'a C,
    /// The interface language, for the names of folders first created now.
    pub language: FolderLanguage,
}

impl<Fs: Filesystem, C> FilePorts<'_, Fs, C> {
    pub(super) fn require_root(&self) -> Result<(PathBuf, Fs::Root)> {
        let path = self
            .settings
            .business_root()?
            .ok_or(BackendError::BusinessRootNotSet)?;
        let root = self.filesystem.open_root(&path)?;
        Ok((path, root))
    }
}

/// A result with the records it changed, the first of them primary.
pub(super) struct Done<T> {
    pub value: T,
    primary: AuditSubject,
    also: Vec<AuditSubject>,
}

impl<T> Done<T> {
    pub fn new(value: T, primary: AuditSubject) -> Self {
        Self {
            value,
            primary,
            also: Vec::new(),
        }
    }

    pub fn with(mut self, also: Vec<AuditSubject>) -> Self {
        self.also = also;
        self
    }
}

impl<T> Audited for Done<T> {
    fn subject(&self) -> AuditSubject {
        self.primary
    }
    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.primary.id]
    }
    fn also_affected(&self) -> Vec<AuditSubject> {
        self.also.clone()
    }
}

/// The subject of a change that is about the dataset rather than one record.
pub(super) fn dataset_subject(
    tx: &mut impl ReferenceTx,
    kind: &'static str,
) -> Result<AuditSubject> {
    let id = tx.lineage_id()?;
    Ok(AuditSubject { kind, id })
}

/// Whether an operation blocks the other file operations. A relocation's
/// cleanup only waits for the owner.
pub(super) fn awaits_recovery(operation: &StoredFsOperation) -> bool {
    operation.kind != wl_backend_api::FsOperationKind::Cleanup
}

pub(super) fn require_idle(tx: &mut impl FsOperationTx) -> Result<()> {
    if tx.pending_fs_operations()?.iter().any(awaits_recovery) {
        Err(BackendError::FsOperationPending)
    } else {
        Ok(())
    }
}

pub(super) fn exposed(tx: &mut impl BusinessTx, stored: i64) -> Result<i64> {
    revision::expose(tx.epoch()?, stored)
}

pub(super) fn record_key(record: &RecordRef) -> RecordKey {
    RecordKey {
        kind: record.kind,
        id: record.id,
    }
}

pub(super) fn record_ref(owner: RecordKey) -> RecordRef {
    RecordRef {
        kind: owner.kind,
        id: owner.id,
        code: None,
        number: None,
    }
}

pub(super) fn subject_of(owner: RecordKey) -> AuditSubject {
    AuditSubject {
        kind: owner.kind.code(),
        id: owner.id,
    }
}

pub(super) fn unsafe_path(refusal: PathRefusal) -> BackendError {
    use PathRefusal as P;
    BackendError::PathUnsafe(match refusal {
        P::ReservedName => UnsafePathReason::Reserved,
        P::TrailingDot | P::TrailingSpace => UnsafePathReason::Trailing,
        P::TooLong => UnsafePathReason::Length,
        P::CurrentDir | P::ParentDir | P::Absolute | P::Drive => UnsafePathReason::Traversal,
        P::Empty | P::Character(_) => UnsafePathReason::Character,
    })
}

pub(super) fn parse_path(text: &str) -> Result<RelPath> {
    RelPath::parse(text).map_err(unsafe_path)
}

/// What a folder name is made of, and where the folder goes.
pub(super) struct FolderOwner {
    pub kind: FolderKind,
    pub code: String,
    pub name: String,
    /// The record whose folder holds this one, and at which default position.
    parent: Option<(RecordKey, Option<usize>)>,
}

/// Clients, projects and jobs have folders; other records do not.
pub(super) fn folder_owner(
    tx: &mut (impl CrmTx + WorkTx),
    owner: RecordKey,
) -> Result<FolderOwner> {
    let client_key = |id: ClientId| RecordKey {
        kind: RecordKind::Client,
        id: id.0,
    };
    match owner.kind {
        RecordKind::Client => {
            let client = tx.client(ClientId(owner.id))?;
            let client = client.ok_or(BackendError::NotFound)?;
            Ok(FolderOwner {
                kind: FolderKind::Client,
                code: client.code.as_str().to_owned(),
                name: client.name,
                parent: None,
            })
        }
        RecordKind::Project => {
            let project = tx.project(ProjectId(owner.id))?;
            let project = project.ok_or(BackendError::NotFound)?;
            Ok(FolderOwner {
                kind: FolderKind::Project,
                code: project.code.as_str().to_owned(),
                name: project.name,
                parent: Some((client_key(project.client), Some(PROJECTS))),
            })
        }
        RecordKind::Job => {
            let job = tx.job(JobId(owner.id))?.ok_or(BackendError::NotFound)?;
            let parent = match job.project {
                Some(project) => {
                    let key = RecordKey {
                        kind: RecordKind::Project,
                        id: project.0,
                    };
                    (key, None)
                }
                None => (client_key(job.client), Some(JOBS)),
            };
            Ok(FolderOwner {
                kind: FolderKind::Job,
                code: job.code.as_str().to_owned(),
                name: job.name,
                parent: Some(parent),
            })
        }
        _ => Err(BackendError::Unsupported),
    }
}

/// The saved template of `kind`, or the default that would be saved now, and
/// whether it is saved.
fn template_of(
    tx: &mut impl FolderTx,
    kind: FolderKind,
    language: FolderLanguage,
    now: UtcTimestamp,
) -> Result<(StoredFolderTemplate, bool)> {
    if let Some(saved) = tx.folder_template(kind)? {
        return Ok((saved, true));
    }
    let subfolders = default_subfolders(kind, language)
        .iter()
        .map(|name| parse_path(name))
        .collect::<Result<_>>()?;
    let template = StoredFolderTemplate {
        kind,
        name_pattern: default_name_pattern(kind).unwrap_or_default().to_owned(),
        subfolders,
        created_at: now,
        revision: 0,
    };
    Ok((template, false))
}

/// The subfolder of a client that holds its projects or jobs: found by its
/// default name in either language, else by its default position.
fn container(subfolders: &[RelPath], position: usize) -> Option<&RelPath> {
    let is_default = |folder: &&RelPath| {
        [FolderLanguage::En, FolderLanguage::It]
            .iter()
            .any(|language| {
                default_subfolders(FolderKind::Client, *language)[position] == folder.as_str()
            })
    };
    subfolders
        .iter()
        .find(is_default)
        .or_else(|| subfolders.get(position))
}

/// One folder of the chain from a client down to a record.
struct Link {
    folder: StoredRecordFolder,
    template: StoredFolderTemplate,
    template_saved: bool,
    is_new: bool,
}

/// The folders `owner` needs, outermost first, without writing anything.
fn chain(
    tx: &mut (impl CrmTx + WorkTx + FolderTx),
    owner: RecordKey,
    language: FolderLanguage,
    now: UtcTimestamp,
) -> Result<Vec<Link>> {
    let record = folder_owner(tx, owner)?;
    let (template, template_saved) = template_of(tx, record.kind, language, now)?;
    if let Some(folder) = tx.record_folder(owner)? {
        return Ok(vec![Link {
            folder,
            template,
            template_saved,
            is_new: false,
        }]);
    }
    let mut links = match record.parent {
        Some((parent, _)) => chain(tx, parent, language, now)?,
        None => Vec::new(),
    };
    let base = match links.last() {
        None => None,
        Some(parent) => {
            let StoredLocation::Managed(path) = &parent.folder.location else {
                return Err(BackendError::PathOutsideRoot);
            };
            let inside = record
                .parent
                .and_then(|(_, position)| container(&parent.template.subfolders, position?));
            Some(inside.map_or_else(|| path.clone(), |inside| path.join(inside)))
        }
    };
    let pattern = FolderPattern::parse(&template.name_pattern).map_err(pattern_error)?;
    let name = pattern.expand(&record.code, &record.name);
    let path = free_folder(tx, base.as_ref(), &name)?;
    links.push(Link {
        folder: StoredRecordFolder {
            owner,
            location: StoredLocation::Managed(path),
            origin: FolderOrigin::Created,
            created_at: now,
            revision: 0,
        },
        template,
        template_saved,
        is_new: true,
    });
    Ok(links)
}

/// `name` under `base`, numbered if another record already has that folder.
fn free_folder(tx: &mut impl FolderTx, base: Option<&RelPath>, name: &str) -> Result<RelPath> {
    let mut number = 1;
    loop {
        let candidate = match number {
            1 => parse_path(name)?,
            _ => parse_path(&format!("{name} ({number})"))?,
        };
        let path = base.map_or_else(|| candidate.clone(), |base| base.join(&candidate));
        if tx.folder_by_fold_key(&path.fold_key())?.is_none() {
            return Ok(path);
        }
        number += 1;
    }
}

fn pattern_error(error: PatternError) -> BackendError {
    match error {
        PatternError::Unsafe(refusal) => unsafe_path(refusal),
        PatternError::Placeholder => BackendError::PathUnsafe(UnsafePathReason::Character),
    }
}

fn folder_view(
    tx: &mut impl BusinessTx,
    record: &RecordRef,
    folder: Option<&StoredRecordFolder>,
) -> Result<RecordFolderView> {
    let (relative_path, external_path_display) = match folder.map(|folder| &folder.location) {
        Some(StoredLocation::Managed(path)) => (Some(path.as_str().to_owned()), None),
        Some(StoredLocation::Linked(path)) => (None, Some(path.display().to_string())),
        None => (None, None),
    };
    Ok(RecordFolderView {
        record: record.clone(),
        mode: folder.map(|folder| folder.location.mode()),
        relative_path,
        external_path_display,
        revision: folder
            .map(|folder| exposed(tx, folder.revision))
            .transpose()?,
    })
}

/// Creates the folders of `record` and of the records above it. What exists is
/// accepted and nothing is moved.
pub fn ensure<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    record: RecordRef,
) -> Result<RecordFolderView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let owner = record_key(&record);
    let (_, root) = ports.require_root()?;
    let (links, existing) = runner.read(OperationId::FoldersEnsure, |tx, ctx| {
        require_idle(tx)?;
        let links = chain(tx, owner, ports.language, ctx.now)?;
        let existing = match links.last() {
            Some(link) if !link.is_new => Some(folder_view(tx, &record, Some(&link.folder))?),
            _ => None,
        };
        Ok((links, existing))
    })?;
    if let Some(view) = existing
        && is_complete(&root, &links)?
    {
        return Ok(view);
    }
    for link in &links {
        if let StoredLocation::Managed(path) = &link.folder.location {
            root.ensure_dir(path)?;
            for subfolder in &link.template.subfolders {
                root.ensure_dir(&path.join(subfolder))?;
            }
        }
    }
    let done = runner.write(OperationId::FoldersEnsure, &[], |tx, _| {
        require_idle(tx)?;
        for link in &links {
            if !link.template_saved && tx.folder_template(link.template.kind)?.is_none() {
                tx.save_folder_template(&link.template)?;
            }
            if tx.record_folder(link.folder.owner)?.is_none() {
                tx.save_record_folder(&link.folder)?;
            }
        }
        let folder = tx.record_folder(owner)?;
        let view = folder_view(tx, &record, folder.as_ref())?;
        Ok(Done::new(view, subject_of(owner)))
    })?;
    Ok(done.value)
}

fn is_complete(root: &impl ManagedFs, links: &[Link]) -> Result<bool> {
    let Some(Link {
        folder, template, ..
    }) = links.last()
    else {
        return Ok(false);
    };
    let StoredLocation::Managed(path) = &folder.location else {
        return Ok(true);
    };
    let mut wanted = vec![path.clone()];
    wanted.extend(template.subfolders.iter().map(|sub| path.join(sub)));
    for directory in wanted {
        if !root.stat(&directory)?.is_some_and(|stat| stat.is_dir) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// Makes an existing folder the record's, without moving anything in it.
pub fn adopt<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    record: RecordRef,
    folder: &UserChosenPath,
) -> Result<RecordFolderView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let stat = ports.filesystem.stat_external(folder.path())?;
    if !stat.ok_or(BackendError::FileMissing)?.is_dir {
        return Err(BackendError::InvalidValue);
    }
    let location = match ports.settings.business_root()? {
        None => StoredLocation::Linked(folder.path().to_path_buf()),
        Some(root) if root == folder.path() => return Err(BackendError::InvalidValue),
        Some(root) => match ports.filesystem.open_root(&root)?.relative(folder.path())? {
            Some(path) => StoredLocation::Managed(path),
            None => StoredLocation::Linked(folder.path().to_path_buf()),
        },
    };
    let owner = record_key(&record);
    let done = runner.write(OperationId::FolderAdopt, &[], |tx, ctx| {
        require_idle(tx)?;
        folder_owner(tx, owner)?;
        if let StoredLocation::Managed(path) = &location
            && tx
                .folder_by_fold_key(&path.fold_key())?
                .is_some_and(|taken| taken.owner != owner)
        {
            return Err(BackendError::Conflict);
        }
        let folder = match tx.record_folder(owner)? {
            Some(current) if current.location == location => current,
            Some(_) => return Err(BackendError::Conflict),
            None => {
                let adopted = StoredRecordFolder {
                    owner,
                    location: location.clone(),
                    origin: FolderOrigin::Adopted,
                    created_at: ctx.now,
                    revision: 0,
                };
                tx.save_record_folder(&adopted)?;
                adopted
            }
        };
        let view = folder_view(tx, &record, Some(&folder))?;
        Ok(Done::new(view, subject_of(owner)))
    })?;
    Ok(done.value)
}

pub fn get<S, L, G, F>(runner: &UseCase<S, L, G, F>, record: RecordRef) -> Result<RecordFolderView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    runner.read(OperationId::FoldersGet, |tx, _| {
        let owner = record_key(&record);
        folder_owner(tx, owner)?;
        let folder = tx.record_folder(owner)?;
        folder_view(tx, &record, folder.as_ref())
    })
}

/// Chooses the Business root for the first time. A later change is a
/// relocation: `Conflict`.
pub fn set_business_root<S, L, G, F, Fs, C>(
    runner: &UseCase<S, L, G, F>,
    ports: &FilePorts<'_, Fs, C>,
    path: &UserChosenPath,
) -> Result<RootView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
    Fs: Filesystem,
{
    let current = ports.settings.business_root()?;
    let chosen = match current {
        Some(current) if current == path.path() => current,
        Some(_) => return Err(BackendError::Conflict),
        None => ports
            .policy
            .check_destination(path.path())
            .map_err(BackendError::DestinationRejected)?,
    };
    let root = ports.filesystem.open_root(&chosen)?;
    runner.write(OperationId::BusinessRootSet, &[], |tx, ctx| {
        require_idle(tx)?;
        let (template, saved) = template_of(tx, FolderKind::Root, ports.language, ctx.now)?;
        for subfolder in &template.subfolders {
            root.ensure_dir(subfolder)?;
        }
        if !saved {
            tx.save_folder_template(&template)?;
        }
        ports.settings.set_business_root(&chosen)?;
        Ok(Done::new((), dataset_subject(tx, "business_root")?))
    })?;
    Ok(RootView {
        path_display: chosen.display().to_string(),
        available: true,
    })
}

fn template_view(
    tx: &mut impl BusinessTx,
    template: StoredFolderTemplate,
    saved: bool,
) -> Result<FolderTemplateView> {
    Ok(FolderTemplateView {
        kind: template.kind,
        state: if saved {
            SettingState::Saved
        } else {
            SettingState::NotYetCreated
        },
        name_pattern: template.name_pattern,
        subfolders: template
            .subfolders
            .iter()
            .map(|path| path.as_str().to_owned())
            .collect(),
        revision: saved.then(|| exposed(tx, template.revision)).transpose()?,
    })
}

/// Every kind's template, with the defaults of those not saved yet.
pub fn folder_templates<S, L, G, F>(
    runner: &UseCase<S, L, G, F>,
    language: FolderLanguage,
) -> Result<Vec<FolderTemplateView>>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    runner.read(OperationId::FolderTemplateList, |tx, ctx| {
        KINDS
            .into_iter()
            .map(|kind| {
                let (template, saved) = template_of(tx, kind, language, ctx.now)?;
                template_view(tx, template, saved)
            })
            .collect()
    })
}

/// The subfolders of a template, each a safe path, no two alike in any case.
fn parse_subfolders(texts: &[String]) -> Result<Vec<RelPath>> {
    let mut parsed: Vec<RelPath> = Vec::with_capacity(texts.len());
    for text in texts {
        let path = parse_path(text)?;
        if parsed.iter().any(|one| one.fold_key() == path.fold_key()) {
            return Err(BackendError::PathCaseCollision);
        }
        parsed.push(path);
    }
    Ok(parsed)
}

/// Changes how folders are made from now on; existing folders stay as they are.
pub fn save_folder_template<S, L, G, F>(
    runner: &UseCase<S, L, G, F>,
    kind: FolderKind,
    expected_revision: Option<i64>,
    input: &FolderTemplateInput,
) -> Result<FolderTemplateView>
where
    S: BusinessStore,
    L: ProfileLock,
    G: AccessGate,
    F: Fingerprinter,
{
    let name_pattern = match kind {
        FolderKind::Root if input.name_pattern.is_empty() => String::new(),
        FolderKind::Root => return Err(BackendError::InvalidValue),
        _ => FolderPattern::parse(&input.name_pattern)
            .map_err(pattern_error)?
            .as_str()
            .to_owned(),
    };
    let subfolders = parse_subfolders(&input.subfolders)?;
    let done = runner.write(OperationId::FolderTemplateSave, &[], |tx, ctx| {
        let (created_at, revision) = match (tx.folder_template(kind)?, expected_revision) {
            (None, None) => (ctx.now, 0),
            (Some(current), Some(expected)) if exposed(tx, current.revision)? == expected => {
                (current.created_at, current.revision + 1)
            }
            _ => return Err(BackendError::Conflict),
        };
        let template = StoredFolderTemplate {
            kind,
            name_pattern: name_pattern.clone(),
            subfolders: subfolders.clone(),
            created_at,
            revision,
        };
        tx.save_folder_template(&template)?;
        let view = template_view(tx, template, true)?;
        Ok(Done::new(view, dataset_subject(tx, "folder_template")?))
    })?;
    Ok(done.value)
}

/// Whether a path is `folder` or lies below it, giving what it becomes below
/// `renamed`.
pub(super) fn rebased(path: &RelPath, folder: &RelPath, renamed: &RelPath) -> Option<RelPath> {
    if path == folder {
        return Some(renamed.clone());
    }
    let rest = path
        .as_str()
        .strip_prefix(folder.as_str())?
        .strip_prefix('/')?;
    RelPath::parse(rest).ok().map(|rest| renamed.join(&rest))
}

pub(super) fn managed_path(location: &StoredLocation) -> Option<&RelPath> {
    match location {
        StoredLocation::Managed(path) => Some(path),
        StoredLocation::Linked(_) => None,
    }
}

/// Whether a location is the managed one, not a linked file.
pub(super) fn is_managed(location: &StoredLocation) -> bool {
    location.mode() == FileMode::Managed
}
