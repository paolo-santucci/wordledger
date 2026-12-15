//! Folder, file, rescan and relocation services over an in-memory store and an
//! in-memory managed filesystem.

#[path = "support/doubles.rs"]
mod doubles;
#[macro_use]
#[path = "support/unused_ports.rs"]
mod unused_ports;
#[macro_use]
#[path = "support/files_ports.rs"]
mod files_ports;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use doubles::{MemoryBlobStore, fake_sha256};
use wl_application::documents::facts::SnapshotCodec;
use wl_application::documents::{BlobRef, BlobStore, BlobTx, RecordKey};
use wl_application::files::folders::FilePorts;
use wl_application::files::{self, *};
use wl_application::query::Keyset;
use wl_application::runner::UseCase;
use wl_application::{
    AccessGate, AuditActor, AuditEntry, AuditSeq, BusinessStore, BusinessTx, Fingerprinter, Grant,
    HeldLock, LocalCalendar, LockKind, PathPolicy, ProfileLock, StoredClient, StoredDemo,
    StoredIdempotency, StoredJob, StoredProject,
};
use wl_backend_api::*;
use wl_domain::files::{FolderLanguage, RelPath};
use wl_domain::{CivilDate, FixedClock, HumanCode, IdSource, RecordId, UtcTimestamp};

const NOW: &str = "2027-01-10T10:00:00.000Z";

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(NOW).unwrap()
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

// The crash switch shared by the store and the filesystem.

/// Simulates a kill: after `writes_left` committed writes nothing works.
#[derive(Default)]
struct Power {
    writes_left: Option<u32>,
    dead: bool,
    committed: u32,
}

type Switch = Arc<Mutex<Power>>;

fn alive(power: &Switch) -> Result<()> {
    if power.lock().unwrap().dead {
        Err(BackendError::Storage)
    } else {
        Ok(())
    }
}

// Business store.

#[derive(Clone, Default)]
struct Data {
    clients: Vec<StoredClient>,
    projects: Vec<StoredProject>,
    jobs: Vec<StoredJob>,
    audit: Vec<AuditEntry>,
    idempotency: Vec<StoredIdempotency>,
    blobs: Vec<BlobRef>,
    templates: Vec<StoredFolderTemplate>,
    folders: Vec<StoredRecordFolder>,
    entries: Vec<StoredFileEntry>,
    versions: Vec<(FileEntryId, StoredFileVersion)>,
    operations: Vec<StoredFsOperation>,
    steps: Vec<(FsOperationId, StoredFsStep)>,
    incidents: Vec<StoredIncident>,
}

#[derive(Clone, Default)]
struct Store {
    data: Arc<Mutex<Data>>,
    ids: Arc<Mutex<u64>>,
    power: Switch,
}

struct FakeTx {
    data: Data,
}

impl Store {
    fn data(&self) -> Data {
        self.data.lock().unwrap().clone()
    }
}

impl BusinessStore for Store {
    type Tx<'a> = FakeTx;

    fn read<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        alive(&self.power)?;
        work(&mut FakeTx { data: self.data() })
    }

    fn write<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        alive(&self.power)?;
        let mut tx = FakeTx { data: self.data() };
        let output = work(&mut tx)?;
        let mut power = self.power.lock().unwrap();
        if power.writes_left == Some(0) {
            power.dead = true;
            return Err(BackendError::Storage);
        }
        power.writes_left = power.writes_left.map(|left| left - 1);
        power.committed += 1;
        *self.data.lock().unwrap() = tx.data;
        Ok(output)
    }
}

files_ports_impls!();

impl IdSource for Store {
    fn next_id(&self) -> RecordId {
        let mut next = self.ids.lock().unwrap();
        *next += 1;
        let mut bytes = [0x40; 16];
        bytes[8..].copy_from_slice(&next.to_be_bytes());
        RecordId::from_bytes(bytes)
    }
}

impl ProfileLock for Store {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}

impl AccessGate for Store {
    fn guarded<T>(
        &self,
        _: OperationId,
        _: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        action(Grant {
            policy_revision: None,
        })
    }
}

impl Fingerprinter for Store {
    fn of<T: Serialize + ?Sized>(&self, value: &T) -> Result<String> {
        Ok(fake_sha256(&Json.encode(value)?))
    }
}

impl LocalCalendar for Store {
    fn local_date(&self, at: UtcTimestamp) -> Result<CivilDate> {
        Ok(at.date())
    }
}

impl BusinessTx for FakeTx {
    fn epoch(&mut self) -> Result<u32> {
        Ok(0)
    }
    fn demo(&mut self) -> Result<StoredDemo> {
        Err(BackendError::Storage)
    }
    fn store_demo(&mut self, _: StoredDemo) -> Result<()> {
        Err(BackendError::Storage)
    }
    fn append_audit(&mut self, entry: AuditEntry) -> Result<AuditSeq> {
        self.data.audit.push(entry);
        Ok(AuditSeq(self.data.audit.len() as i64))
    }
}

impl BlobTx for FakeTx {
    fn register_blob(&mut self, blob: &BlobRef, _: UtcTimestamp) -> Result<()> {
        if !self.data.blobs.iter().any(|row| row.sha256 == blob.sha256) {
            self.data.blobs.push(blob.clone());
        }
        Ok(())
    }
    fn blob(&mut self, sha256: &str) -> Result<Option<BlobRef>> {
        Ok(self
            .data
            .blobs
            .iter()
            .find(|row| row.sha256 == sha256)
            .cloned())
    }
}

impl FolderTx for FakeTx {
    fn folder_template(&mut self, kind: FolderKind) -> Result<Option<StoredFolderTemplate>> {
        Ok(self
            .data
            .templates
            .iter()
            .find(|row| row.kind == kind)
            .cloned())
    }
    fn save_folder_template(&mut self, template: &StoredFolderTemplate) -> Result<()> {
        self.data.templates.retain(|row| row.kind != template.kind);
        self.data.templates.push(template.clone());
        Ok(())
    }
    fn record_folder(&mut self, owner: RecordKey) -> Result<Option<StoredRecordFolder>> {
        Ok(self
            .data
            .folders
            .iter()
            .find(|row| row.owner == owner)
            .cloned())
    }
    fn folder_by_fold_key(&mut self, key: &str) -> Result<Option<StoredRecordFolder>> {
        let found = self.data.folders.iter().find(
            |row| matches!(&row.location, StoredLocation::Managed(path) if path.fold_key() == key),
        );
        Ok(found.cloned())
    }
    fn record_folders(&mut self) -> Result<Vec<StoredRecordFolder>> {
        Ok(self.data.folders.clone())
    }
    fn save_record_folder(&mut self, folder: &StoredRecordFolder) -> Result<()> {
        self.data.folders.retain(|row| row.owner != folder.owner);
        self.data.folders.push(folder.clone());
        Ok(())
    }
}

fn managed_key(entry: &StoredFileEntry) -> Option<String> {
    match &entry.location {
        StoredLocation::Managed(path) if entry.state != FileState::Removed => Some(path.fold_key()),
        _ => None,
    }
}

impl FileEntryTx for FakeTx {
    fn file_entry(&mut self, id: FileEntryId) -> Result<Option<StoredFileEntry>> {
        Ok(self.data.entries.iter().find(|row| row.id == id).cloned())
    }
    fn list_file_entries(
        &mut self,
        query: &FileQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredFileEntry>> {
        let mut rows = self.data.entries.clone();
        rows.retain(|row| {
            let after_it = after.is_none_or(|after| {
                (row.created_at.to_rfc3339(), row.id.0) > (after.key.clone(), after.id)
            });
            after_it
                && query
                    .state
                    .map_or(row.state != FileState::Removed, |s| s == row.state)
        });
        rows.sort_by_key(|row| (row.created_at, row.id.0));
        rows.truncate(usize::from(limit));
        Ok(rows)
    }
    fn live_file_entries(&mut self, owner: Option<RecordKey>) -> Result<Vec<StoredFileEntry>> {
        let mut rows = self.data.entries.clone();
        rows.retain(|row| {
            row.state != FileState::Removed && owner.is_none_or(|owner| owner == row.owner)
        });
        Ok(rows)
    }
    fn entry_by_fold_key(&mut self, key: &str) -> Result<Option<StoredFileEntry>> {
        let mut rows = self.data.entries.iter();
        Ok(rows
            .find(|row| managed_key(row).as_deref() == Some(key))
            .cloned())
    }
    fn insert_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()> {
        if let Some(key) = managed_key(entry)
            && self.entry_by_fold_key(&key)?.is_some()
        {
            return Err(BackendError::Storage);
        }
        self.data.entries.push(entry.clone());
        Ok(())
    }
    fn update_file_entry(&mut self, entry: &StoredFileEntry) -> Result<()> {
        let row = self.data.entries.iter_mut().find(|row| row.id == entry.id);
        let row = row.ok_or(BackendError::NotFound)?;
        let frozen = row.location != entry.location
            || row.current_version != entry.current_version
            || row.rendition != entry.rendition
            || entry.state == FileState::Removed;
        if row.protected && frozen {
            return Err(BackendError::FileProtected);
        }
        *row = entry.clone();
        Ok(())
    }
    fn file_versions(&mut self, entry: FileEntryId) -> Result<Vec<StoredFileVersion>> {
        let rows = self
            .data
            .versions
            .iter()
            .filter(|(owner, _)| *owner == entry);
        Ok(rows.map(|(_, version)| version.clone()).collect())
    }
    fn insert_file_version(
        &mut self,
        entry: &StoredFileEntry,
        version: &StoredFileVersion,
    ) -> Result<()> {
        if self.blob(&version.blob.sha256)?.is_none() {
            return Err(BackendError::DatasetDamaged);
        }
        self.data.versions.push((entry.id, version.clone()));
        Ok(())
    }
}

impl FsOperationTx for FakeTx {
    fn fs_operation(&mut self, id: FsOperationId) -> Result<Option<StoredFsOperation>> {
        Ok(self
            .data
            .operations
            .iter()
            .find(|row| row.id == id)
            .cloned())
    }
    fn fs_operation_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredFsOperation>> {
        Ok(self
            .data
            .operations
            .iter()
            .find(|row| row.key == *key)
            .cloned())
    }
    fn pending_fs_operations(&mut self) -> Result<Vec<StoredFsOperation>> {
        use FsOperationState as S;
        let rows = self.data.operations.iter();
        let pending = rows.filter(|row| matches!(row.state, S::Planned | S::Running));
        Ok(pending.cloned().collect())
    }
    fn fs_steps(&mut self, id: FsOperationId) -> Result<Vec<StoredFsStep>> {
        let rows = self.data.steps.iter().filter(|(owner, _)| *owner == id);
        Ok(rows.map(|(_, step)| step.clone()).collect())
    }
    fn insert_fs_operation(
        &mut self,
        operation: &StoredFsOperation,
        steps: &[StoredFsStep],
    ) -> Result<()> {
        self.data.operations.push(operation.clone());
        let owned = steps.iter().map(|step| (operation.id, step.clone()));
        self.data.steps.extend(owned);
        Ok(())
    }
    fn update_fs_operation(&mut self, operation: &StoredFsOperation) -> Result<()> {
        use FsOperationState as S;
        // As schema 6: only an unfinished operation keeps its parameters.
        assert!(matches!(operation.state, S::Planned | S::Running) || operation.params.is_none());
        let mut rows = self.data.operations.iter_mut();
        let row = rows.find(|row| row.id == operation.id);
        *row.ok_or(BackendError::NotFound)? = operation.clone();
        Ok(())
    }
    fn update_fs_step(&mut self, id: FsOperationId, step: &StoredFsStep) -> Result<()> {
        let mut rows = self.data.steps.iter_mut();
        let row = rows.find(|(owner, row)| *owner == id && row.seq == step.seq);
        row.ok_or(BackendError::NotFound)?.1 = step.clone();
        Ok(())
    }
}

impl IncidentTx for FakeTx {
    fn list_incidents(
        &mut self,
        query: &IncidentQuery,
        _: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredIncident>> {
        let mut rows = self.data.incidents.clone();
        rows.retain(|row| !query.open_only || row.resolved.is_none());
        rows.truncate(usize::from(limit));
        Ok(rows)
    }
    fn open_incident(
        &mut self,
        subject: &StoredSubject,
        expected: &str,
    ) -> Result<Option<StoredIncident>> {
        let mut rows = self.data.incidents.iter();
        let found = rows.find(|row| {
            row.subject == *subject && row.expected_sha256 == expected && row.resolved.is_none()
        });
        Ok(found.cloned())
    }
    fn insert_incident(&mut self, incident: &StoredIncident) -> Result<()> {
        self.data.incidents.push(incident.clone());
        Ok(())
    }
    fn resolve_incident(
        &mut self,
        id: IncidentId,
        at: UtcTimestamp,
        resolution: IncidentResolution,
    ) -> Result<()> {
        let mut rows = self.data.incidents.iter_mut();
        let row = rows
            .find(|row| row.id == id)
            .ok_or(BackendError::NotFound)?;
        row.resolved = Some((at, resolution));
        Ok(())
    }
}

struct Json;

impl SnapshotCodec for Json {
    fn encode<V: Serialize + ?Sized>(&self, value: &V) -> Result<Vec<u8>> {
        serde_json::to_vec(value).map_err(|_| BackendError::InvalidValue)
    }
    fn encode_without<V: Serialize + ?Sized>(&self, value: &V, _: &str) -> Result<Vec<u8>> {
        self.encode(value)
    }
    fn decode<V: DeserializeOwned>(&self, json: &[u8]) -> Result<V> {
        serde_json::from_slice(json).map_err(|_| BackendError::DatasetDamaged)
    }
}

// Filesystem: a map of absolute paths; `None` is a directory.

#[derive(Default)]
struct Disk {
    nodes: BTreeMap<PathBuf, Option<Vec<u8>>>,
    trash: Vec<PathBuf>,
    no_trash: bool,
    /// A path suffix whose next write fails, as a full disk would.
    full_at: Option<String>,
}

#[derive(Clone, Default)]
struct Fs {
    disk: Arc<Mutex<Disk>>,
    power: Switch,
}

impl Fs {
    fn mkdir(&self, path: &str) {
        let mut disk = self.disk.lock().unwrap();
        for dir in Path::new(path).ancestors() {
            disk.nodes.insert(dir.to_path_buf(), None);
        }
    }

    fn put(&self, path: &str, bytes: &[u8]) {
        self.mkdir(Path::new(path).parent().unwrap().to_str().unwrap());
        let mut disk = self.disk.lock().unwrap();
        disk.nodes.insert(path.into(), Some(bytes.to_vec()));
    }

    fn file(&self, path: &str) -> Option<Vec<u8>> {
        let disk = self.disk.lock().unwrap();
        disk.nodes.get(Path::new(path)).cloned().flatten()
    }

    fn exists(&self, path: &str) -> bool {
        self.disk
            .lock()
            .unwrap()
            .nodes
            .contains_key(Path::new(path))
    }

    fn delete(&self, path: &str) {
        let mut disk = self.disk.lock().unwrap();
        disk.nodes.retain(|node, _| !node.starts_with(path));
    }

    fn files_under(&self, root: &str) -> Vec<(String, Vec<u8>)> {
        let disk = self.disk.lock().unwrap();
        disk.nodes
            .iter()
            .filter_map(|(path, node)| {
                let relative = path.strip_prefix(root).ok()?.to_str()?.to_owned();
                Some((relative, node.clone()?))
            })
            .collect()
    }
}

struct Root {
    base: PathBuf,
    fs: Fs,
}

fn stat_of(node: &Option<Vec<u8>>) -> FileStat {
    FileStat {
        is_dir: node.is_none(),
        len: node.as_ref().map_or(0, |bytes| bytes.len() as u64),
        mtime_ns: 1,
    }
}

impl Root {
    fn at(&self, path: &RelPath) -> Result<PathBuf> {
        alive(&self.fs.power)?;
        Ok(self.base.join(path.as_str()))
    }

    fn node(&self, path: &RelPath) -> Result<Option<Option<Vec<u8>>>> {
        let at = self.at(path)?;
        Ok(self.fs.disk.lock().unwrap().nodes.get(&at).cloned())
    }

    fn mkdirs(&self, at: &Path) {
        let mut disk = self.fs.disk.lock().unwrap();
        for dir in at.ancestors() {
            disk.nodes.entry(dir.to_path_buf()).or_insert(None);
        }
    }
}

impl ManagedFs for Root {
    fn resolve(&self, path: &RelPath) -> Result<PathBuf> {
        self.at(path)
    }
    fn relative(&self, absolute: &Path) -> Result<Option<RelPath>> {
        let relative = absolute.strip_prefix(&self.base).ok();
        Ok(relative.and_then(|path| RelPath::parse(path.to_str()?).ok()))
    }
    fn ensure_dir(&self, path: &RelPath) -> Result<()> {
        let at = self.at(path)?;
        self.mkdirs(&at);
        Ok(())
    }
    fn place(
        &self,
        bytes: &[u8],
        path: &RelPath,
        on_conflict: Option<ConflictResolution>,
    ) -> Result<Placement> {
        let at = self.at(path)?;
        if self.node(path)?.is_some() {
            assert!(on_conflict.is_none(), "the services choose a free name");
            return Ok(Placement::Conflict);
        }
        {
            let disk = self.fs.disk.lock().unwrap();
            if disk.full_at.as_ref().is_some_and(|end| at.ends_with(end)) {
                return Err(BackendError::DiskFull);
            }
        }
        self.mkdirs(at.parent().unwrap());
        let mut disk = self.fs.disk.lock().unwrap();
        disk.nodes.insert(at, Some(bytes.to_vec()));
        Ok(Placement::Placed(path.clone()))
    }
    fn move_in(
        &self,
        source: &UserChosenPath,
        path: &RelPath,
        on_conflict: Option<ConflictResolution>,
    ) -> Result<Placement> {
        let bytes = self.fs.file(source.path().to_str().unwrap());
        let placement = self.place(&bytes.ok_or(BackendError::FileMissing)?, path, on_conflict)?;
        if matches!(placement, Placement::Placed(_)) {
            self.fs.delete(source.path().to_str().unwrap());
        }
        Ok(placement)
    }
    fn stat(&self, path: &RelPath) -> Result<Option<FileStat>> {
        Ok(self.node(path)?.as_ref().map(stat_of))
    }
    fn read(&self, path: &RelPath) -> Result<Vec<u8>> {
        self.node(path)?.flatten().ok_or(BackendError::FileMissing)
    }
    fn hash(&self, path: &RelPath) -> Result<String> {
        Ok(fake_sha256(&self.read(path)?))
    }
    fn list(&self, directory: Option<&RelPath>) -> Result<Vec<ListedEntry>> {
        alive(&self.fs.power)?;
        let base = directory.map_or_else(|| self.base.clone(), |dir| self.base.join(dir.as_str()));
        let disk = self.fs.disk.lock().unwrap();
        let children = disk.nodes.iter().filter(|(p, _)| p.parent() == Some(&base));
        Ok(children
            .map(|(path, node)| ListedEntry {
                path: RelPath::parse(path.strip_prefix(&self.base).unwrap().to_str().unwrap())
                    .unwrap(),
                stat: stat_of(node),
            })
            .collect())
    }
    fn rename_no_replace(&self, from: &RelPath, to: &RelPath) -> Result<()> {
        let (from, to) = (self.at(from)?, self.at(to)?);
        let mut disk = self.fs.disk.lock().unwrap();
        if disk.nodes.contains_key(&to) {
            return Err(BackendError::Conflict);
        }
        let moved: Vec<_> = disk
            .nodes
            .keys()
            .filter(|p| p.starts_with(&from))
            .cloned()
            .collect();
        if moved.is_empty() {
            return Err(BackendError::FileMissing);
        }
        for path in moved {
            let node = disk.nodes.remove(&path).unwrap();
            let rest = path.strip_prefix(&from).unwrap();
            let target = if rest.as_os_str().is_empty() {
                to.clone()
            } else {
                to.join(rest)
            };
            disk.nodes.insert(target, node);
        }
        Ok(())
    }
    fn trash(&self, path: &RelPath) -> Result<DesktopOutcome> {
        let at = self.at(path)?;
        let mut disk = self.fs.disk.lock().unwrap();
        if disk.no_trash {
            return Ok(DesktopOutcome::Unavailable(
                DesktopUnavailable::PortalMissing,
            ));
        }
        disk.nodes.remove(&at).ok_or(BackendError::FileMissing)?;
        disk.trash.push(at);
        Ok(DesktopOutcome::Done)
    }
    fn delete_permanently(&self, path: &RelPath) -> Result<()> {
        let at = self.at(path)?;
        let removed = self.fs.disk.lock().unwrap().nodes.remove(&at);
        removed.map(drop).ok_or(BackendError::FileMissing)
    }
    fn remove_created(&self, path: &RelPath, sha256: &str) -> Result<bool> {
        let same = self
            .node(path)?
            .flatten()
            .is_some_and(|b| fake_sha256(&b) == sha256);
        if same {
            let at = self.at(path)?;
            self.fs.disk.lock().unwrap().nodes.remove(&at);
        }
        Ok(same)
    }
}

impl Filesystem for Fs {
    type Root = Root;

    fn open_root(&self, root: &Path) -> Result<Root> {
        alive(&self.power)?;
        match self.disk.lock().unwrap().nodes.get(root) {
            Some(None) => Ok(Root {
                base: root.to_path_buf(),
                fs: self.clone(),
            }),
            _ => Err(BackendError::BusinessRootUnavailable),
        }
    }
    fn stat_external(&self, path: &Path) -> Result<Option<FileStat>> {
        Ok(self.disk.lock().unwrap().nodes.get(path).map(stat_of))
    }
    fn read_external(&self, path: &Path) -> Result<Vec<u8>> {
        let node = self.disk.lock().unwrap().nodes.get(path).cloned();
        node.flatten().ok_or(BackendError::FileMissing)
    }
}

#[derive(Default)]
struct Desktop(Mutex<Vec<(PathBuf, Vec<u8>)>>, Mutex<Vec<PathBuf>>);

impl DesktopPort for Desktop {
    fn open(&self, path: &Path) -> Result<DesktopOutcome> {
        self.1.lock().unwrap().push(path.to_path_buf());
        Ok(DesktopOutcome::Done)
    }
    fn print(&self, path: &Path) -> Result<DesktopOutcome> {
        self.open(path)
    }
    fn trash(&self, _: &Path) -> Result<DesktopOutcome> {
        unreachable!("the root trashes")
    }
    fn reveal(&self, path: &Path) -> Result<DesktopOutcome> {
        self.open(path)
    }
    fn choose_file(&self) -> Result<Option<UserChosenPath>> {
        Ok(None)
    }
    fn choose_folder(&self) -> Result<Option<UserChosenPath>> {
        Ok(None)
    }
    fn viewer_copy(&self, name: &str, bytes: &[u8]) -> Result<PathBuf> {
        let path = Path::new("/outbox").join(name);
        self.0.lock().unwrap().push((path.clone(), bytes.to_vec()));
        Ok(path)
    }
}

#[derive(Default)]
struct Settings(Mutex<Option<PathBuf>>, Switch);

impl ProfileSettings for Settings {
    fn business_root(&self) -> Result<Option<PathBuf>> {
        Ok(self.0.lock().unwrap().clone())
    }
    fn set_business_root(&self, root: &Path) -> Result<()> {
        alive(&self.1)?;
        *self.0.lock().unwrap() = Some(root.to_path_buf());
        Ok(())
    }
    fn validator_path(&self) -> Result<Option<PathBuf>> {
        Ok(None)
    }
    fn set_validator_path(&self, _: Option<&Path>) -> Result<()> {
        Ok(())
    }
    fn create_folders_on_record_creation(&self) -> Result<bool> {
        Ok(false)
    }
    fn set_create_folders_on_record_creation(&self, _: bool) -> Result<()> {
        Ok(())
    }
}

struct Policy(Fs);

impl PathPolicy for Policy {
    fn check_destination(&self, path: &Path) -> std::result::Result<PathBuf, PathRejection> {
        if path.starts_with("/profile") {
            return Err(PathRejection::InsideProfile);
        }
        match self.0.disk.lock().unwrap().nodes.get(path) {
            Some(None) => Ok(path.to_path_buf()),
            _ => Err(PathRejection::Missing),
        }
    }
    fn check_identity_location(
        &self,
        _: &Path,
        _: &[PathBuf],
    ) -> std::result::Result<PathBuf, PathRejection> {
        unreachable!("no identity is involved")
    }
}

// The world of one test.

struct World {
    store: Store,
    fs: Fs,
    desktop: Desktop,
    settings: Settings,
    blobs: MemoryBlobStore,
    policy: Policy,
}

type Runner = UseCase<Store, Store, Store, Store>;

const ACME: RecordKind = RecordKind::Client;

fn client() -> RecordRef {
    record(ACME, 1)
}

fn record(kind: RecordKind, byte: u8) -> RecordRef {
    RecordRef {
        kind,
        id: id(byte),
        code: None,
        number: None,
    }
}

fn stored_client(byte: u8, number: u64, name: &str) -> StoredClient {
    StoredClient {
        id: ClientId(id(byte)),
        code: HumanCode::new("C", number).unwrap(),
        kind: "client".to_owned(),
        name: name.to_owned(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        notes: None,
        locale: None,
        currency: "EUR".to_owned(),
        minimum_fee_minor: None,
        minimum_fee_scope: None,
        invoice_threshold_minor: None,
        invoice_period: None,
        payment_terms_days: None,
        pm_contact: None,
        converted_at: None,
        created_at: now(),
        revision: 0,
        archived_at: None,
    }
}

impl World {
    fn new() -> Self {
        let power = Switch::default();
        let fs = Fs {
            power: power.clone(),
            ..Fs::default()
        };
        fs.mkdir("/business");
        let store = Store {
            power: power.clone(),
            ..Store::default()
        };
        store.data.lock().unwrap().clients = vec![stored_client(1, 1, "Acme")];
        Self {
            store,
            desktop: Desktop::default(),
            settings: Settings(Mutex::new(None), power),
            blobs: MemoryBlobStore::default(),
            policy: Policy(fs.clone()),
            fs,
        }
    }

    /// With the root chosen and the client's folder made.
    fn ready() -> Self {
        let world = Self::new();
        world.set_root("/business").unwrap();
        files::folders::ensure(&world.runner(), &world.ports(), client()).unwrap();
        world
    }

    fn runner(&self) -> Runner {
        UseCase::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Box::new(FixedClock::new(now())),
            Box::new(self.store.clone()),
            Box::new(self.store.clone()),
            AuditActor::Gui,
        )
    }

    fn ports(&self) -> FilePorts<'_, Fs, Json> {
        FilePorts {
            filesystem: &self.fs,
            desktop: &self.desktop,
            settings: &self.settings,
            blobs: &self.blobs,
            policy: &self.policy,
            codec: &Json,
            language: FolderLanguage::En,
        }
    }

    fn set_root(&self, root: &str) -> Result<RootView> {
        let path = UserChosenPath::new(root.into());
        files::folders::set_business_root(&self.runner(), &self.ports(), &path)
    }

    fn associate(
        &self,
        sources: &[&str],
        mode: AssociateMode,
        on_conflict: Option<ConflictResolution>,
    ) -> Result<AssociateResult> {
        let request = Associate {
            record: client(),
            sources: sources.iter().map(|path| chosen(path)).collect(),
            mode,
            include_content: false,
            subfolder: Some("Quotes".to_owned()),
            on_conflict,
        };
        files::entries::associate(&self.runner(), &self.ports(), &request)
    }

    /// Associates a new copy of `bytes` named `name`.
    fn copy_in(&self, name: &str, bytes: &[u8]) -> FileEntryView {
        let source = format!("/home/{name}");
        self.fs.put(&source, bytes);
        let result = self.associate(&[&source], AssociateMode::Copy, None);
        result.unwrap().applied.remove(0)
    }

    fn entry(&self, id: FileEntryId) -> FileEntryView {
        files::entries::get(&self.runner(), id).unwrap()
    }

    fn rescan(&self) -> RescanReport {
        let cancel = CancelToken::default();
        files::rescan::rescan(&self.runner(), &self.ports(), RescanScope::All, &cancel).unwrap()
    }

    fn reconcile(&self, resolution: FileResolution) -> ReconcileReport {
        files::rescan::reconcile(&self.runner(), &self.ports(), &[resolution]).unwrap()
    }

    /// Plans, then confirms, a relocation to `target`.
    fn relocate(&self, target: &str, key: &str) -> Result<FsOperationReport> {
        let (runner, ports) = (self.runner(), self.ports());
        let key = IdempotencyKey(key.to_owned());
        let cancel = CancelToken::default();
        let run = |execution| {
            let to = chosen(target);
            files::operations::relocate(&runner, &ports, &to, execution, &key, &cancel)
        };
        let token = planned(run(Execution::DryRun)?).token;
        applied(run(Execution::Confirm(token))?)
    }

    fn recover(&self) -> Vec<FsOperationReport> {
        files::operations::recover(&self.runner(), &self.ports()).unwrap()
    }

    fn cleanup(&self, operation: FsOperationId) -> Result<CleanupReport> {
        let (runner, ports) = (self.runner(), self.ports());
        let run = |execution| files::operations::cleanup(&runner, &ports, operation, execution);
        let token = planned(run(Execution::DryRun)?).token;
        applied(run(Execution::Confirm(token))?)
    }

    fn revive(&self) {
        let mut power = self.store.power.lock().unwrap();
        power.dead = false;
        power.writes_left = None;
    }

    fn root(&self) -> PathBuf {
        self.settings.business_root().unwrap().unwrap()
    }

    /// Marks the entry's file as the protected copy of an issued document.
    fn protect(&self, id: FileEntryId) {
        let mut data = self.store.data.lock().unwrap();
        let entry = data.entries.iter_mut().find(|row| row.id == id).unwrap();
        entry.protected = true;
    }
}

fn chosen(path: &str) -> UserChosenPath {
    UserChosenPath::new(path.into())
}

fn planned<T: std::fmt::Debug>(outcome: Outcome<T>) -> Plan {
    match outcome {
        Outcome::Planned(plan) => plan,
        Outcome::Applied(done) => panic!("applied without a plan: {done:?}"),
    }
}

fn applied<T>(outcome: Outcome<T>) -> Result<T> {
    match outcome {
        Outcome::Applied(done) => Ok(done),
        Outcome::Planned(_) => panic!("only planned"),
    }
}

const QUOTES: &str = "/business/C-000001 Acme/Quotes";

#[test]
fn fr_file_01_root_is_checked_and_gets_its_default_folders() {
    let world = World::new();
    world.fs.mkdir("/profile/inside");
    assert_eq!(
        world.set_root("/profile/inside"),
        Err(BackendError::DestinationRejected(
            PathRejection::InsideProfile
        ))
    );
    let ensure = || files::folders::ensure(&world.runner(), &world.ports(), client());
    assert_eq!(ensure(), Err(BackendError::BusinessRootNotSet));

    assert!(world.set_root("/business").unwrap().available);
    assert!(world.fs.exists("/business/Expenses"));
    assert!(world.fs.exists("/business/Knowledgebase"));
    world.fs.mkdir("/other");
    assert_eq!(world.set_root("/other"), Err(BackendError::Conflict));
    assert_eq!(world.root(), Path::new("/business"));
}

#[test]
fn fr_file_02_ensure_twice_changes_nothing_and_renamed_template_keeps_ids_and_paths() {
    let world = World::ready();
    for name in ["Prices", "Quotes", "Invoices", "Credit notes", "Jobs"] {
        assert!(world.fs.exists(&format!("/business/C-000001 Acme/{name}")));
    }
    let ensure = |record| files::folders::ensure(&world.runner(), &world.ports(), record);
    let first = ensure(client()).unwrap();
    let writes = world.store.power.lock().unwrap().committed;
    assert_eq!(ensure(client()).unwrap(), first);
    assert_eq!(world.store.power.lock().unwrap().committed, writes);

    let templates = files::folders::folder_templates(&world.runner(), FolderLanguage::En).unwrap();
    let saved = templates
        .iter()
        .find(|t| t.kind == FolderKind::Client)
        .unwrap();
    let input = FolderTemplateInput {
        name_pattern: "{name} ({code})".to_owned(),
        subfolders: saved.subfolders.clone(),
    };
    let save = |revision, input: &FolderTemplateInput| {
        let runner = world.runner();
        files::folders::save_folder_template(&runner, FolderKind::Client, revision, input)
    };
    assert_eq!(save(None, &input), Err(BackendError::Conflict));
    let reserved = FolderTemplateInput {
        name_pattern: "CON".to_owned(),
        subfolders: Vec::new(),
    };
    assert_eq!(
        save(saved.revision, &reserved),
        Err(BackendError::PathUnsafe(UnsafePathReason::Reserved))
    );
    save(saved.revision, &input).unwrap();

    assert_eq!(ensure(client()).unwrap(), first);
    let mut beta = stored_client(2, 2, "Beta");
    beta.name = "Beta".to_owned();
    world.store.data.lock().unwrap().clients.push(beta);
    let second = ensure(record(ACME, 2)).unwrap();
    assert_eq!(second.relative_path.as_deref(), Some("Beta (C-000002)"));
}

#[test]
fn fr_file_01_projects_and_jobs_nest_under_their_client() {
    let world = World::ready();
    world.store.data.lock().unwrap().projects = vec![StoredProject {
        id: ProjectId(id(3)),
        code: HumanCode::new("P", 1).unwrap(),
        client: ClientId(id(1)),
        name: "Site".to_owned(),
        description: None,
        start_at: None,
        deadline_at: None,
        completed_at: None,
        cancelled_at: None,
        status: "open".to_owned(),
        origin_quote: None,
        created_at: now(),
        revision: 0,
    }];
    let view = files::folders::ensure(
        &world.runner(),
        &world.ports(),
        record(RecordKind::Project, 3),
    )
    .unwrap();
    assert_eq!(
        view.relative_path.as_deref(),
        Some("C-000001 Acme/Projects/P-000001 Site")
    );
    assert!(
        world
            .fs
            .exists("/business/C-000001 Acme/Projects/P-000001 Site/Incoming")
    );
}

#[test]
fn fr_file_03_adopt_moves_nothing() {
    let world = World::new();
    world.set_root("/business").unwrap();
    world.fs.put("/elsewhere/Acme/a.txt", b"a");
    let view = files::folders::adopt(
        &world.runner(),
        &world.ports(),
        client(),
        &chosen("/elsewhere/Acme"),
    )
    .unwrap();
    assert_eq!(view.mode, Some(FileMode::Linked));
    assert_eq!(
        view.external_path_display.as_deref(),
        Some("/elsewhere/Acme")
    );
    assert_eq!(world.fs.file("/elsewhere/Acme/a.txt"), Some(b"a".to_vec()));
}

#[test]
fn fr_file_03_copy_move_and_link_are_recorded() {
    let world = World::ready();
    world.fs.put("/home/a.pdf", b"a");
    world.fs.put("/home/b.pdf", b"b");
    world.fs.put("/home/c.pdf", b"c");
    let copy = world
        .associate(&["/home/a.pdf"], AssociateMode::Copy, None)
        .unwrap();
    let moved = world
        .associate(&["/home/b.pdf"], AssociateMode::Move, None)
        .unwrap();
    let linked = world
        .associate(&["/home/c.pdf"], AssociateMode::Link, None)
        .unwrap();

    assert_eq!(
        world.fs.file(&format!("{QUOTES}/a.pdf")),
        Some(b"a".to_vec())
    );
    assert!(world.fs.exists("/home/a.pdf") && !world.fs.exists("/home/b.pdf"));
    assert_eq!(copy.applied[0].versions.len(), 1);
    assert_eq!(moved.applied[0].row.ownership, FileOwnership::Managed);
    assert_eq!(linked.applied[0].row.ownership, FileOwnership::Linked);
    assert!(linked.applied[0].versions.is_empty());
    assert_eq!(world.store.data().blobs.len(), 2);
    let page = files::entries::list(&world.runner(), &FileQuery::default()).unwrap();
    assert_eq!(page.rows.len(), 3);
}

#[test]
fn fr_file_06_conflicts_wait_for_a_choice() {
    let world = World::ready();
    let first = world.copy_in("a.pdf", b"old");
    world.fs.put("/new/a.pdf", b"new");
    let blocked = world
        .associate(&["/new/a.pdf"], AssociateMode::Copy, None)
        .unwrap();
    assert!(blocked.applied.is_empty());
    assert_eq!(blocked.conflicts[0].source_name, "a.pdf");

    let skip = Some(ConflictResolution::Skip);
    let skipped = world
        .associate(&["/new/a.pdf"], AssociateMode::Copy, skip)
        .unwrap();
    assert!(skipped.applied.is_empty() && skipped.conflicts.is_empty());

    let keep = Some(ConflictResolution::KeepBoth);
    let kept = world
        .associate(&["/new/a.pdf"], AssociateMode::Copy, keep)
        .unwrap();
    assert_eq!(kept.applied[0].row.name, "a (2).pdf");
    assert_eq!(
        world.fs.file(&format!("{QUOTES}/a.pdf")),
        Some(b"old".to_vec())
    );

    let replace = Some(ConflictResolution::ReplaceMovingExistingToTrash);
    world.fs.disk.lock().unwrap().no_trash = true;
    assert_eq!(
        world.associate(&["/new/a.pdf"], AssociateMode::Copy, replace),
        Err(BackendError::PermanentDeleteNotConfirmed)
    );
    world.fs.disk.lock().unwrap().no_trash = false;
    world
        .associate(&["/new/a.pdf"], AssociateMode::Copy, replace)
        .unwrap();
    assert_eq!(
        world.fs.file(&format!("{QUOTES}/a.pdf")),
        Some(b"new".to_vec())
    );
    assert_eq!(world.fs.disk.lock().unwrap().trash.len(), 1);
    assert_eq!(world.entry(first.row.id).row.state, FileState::Removed);
}

#[test]
fn fr_file_03_failed_copy_leaves_no_association_and_no_file() {
    let world = World::ready();
    world.fs.put("/home/a.pdf", b"a");
    world.fs.put("/home/b.pdf", b"b");
    world.fs.disk.lock().unwrap().full_at = Some("b.pdf".to_owned());
    let both = ["/home/a.pdf", "/home/b.pdf"];
    assert_eq!(
        world.associate(&both, AssociateMode::Copy, None),
        Err(BackendError::DiskFull)
    );
    assert!(!world.fs.exists(&format!("{QUOTES}/a.pdf")));
    assert!(world.store.data().entries.is_empty());
    assert_eq!(
        world.associate(&["/home/b.pdf"], AssociateMode::Move, None),
        Err(BackendError::DiskFull)
    );
    assert_eq!(world.fs.file("/home/b.pdf"), Some(b"b".to_vec()));
}

#[test]
fn fr_file_05_rescan_classifies_new_modified_missing_and_move_suggestion() {
    let world = World::ready();
    let edited = world.copy_in("edited.pdf", b"v1");
    let gone = world.copy_in("gone.pdf", b"gone");
    let renamed = world.copy_in("renamed.pdf", b"same");
    world.fs.put(&format!("{QUOTES}/edited.pdf"), b"v2");
    world.fs.delete(&format!("{QUOTES}/gone.pdf"));
    world.fs.delete(&format!("{QUOTES}/renamed.pdf"));
    world.fs.put(&format!("{QUOTES}/elsewhere.pdf"), b"same");

    let report = world.rescan();
    assert_eq!(report.modified, [edited.row.id]);
    assert_eq!(report.missing, [gone.row.id, renamed.row.id]);
    assert_eq!(report.new.len(), 1);
    assert_eq!(report.new[0].record.as_ref().map(|r| r.id), Some(id(1)));
    let found = "C-000001 Acme/Quotes/elsewhere.pdf".to_owned();
    assert_eq!(
        report.moved,
        [PossibleMove {
            missing: renamed.row.id,
            found: found.clone()
        }]
    );
    assert_eq!(world.entry(edited.row.id).versions.len(), 2);
    assert_eq!(world.entry(gone.row.id).row.state, FileState::Missing);
    assert_eq!(
        world.entry(renamed.row.id).row.relative_path,
        renamed.row.relative_path
    );

    let accept = FileResolution::AcceptMove {
        missing: renamed.row.id,
        found: found.clone(),
    };
    assert_eq!(world.reconcile(accept).applied, 1);
    let moved = world.entry(renamed.row.id).row;
    assert_eq!(
        (moved.state, moved.relative_path),
        (FileState::Present, Some(found))
    );
    let restore = FileResolution::RestoreFromStore(gone.row.id);
    assert_eq!(world.reconcile(restore).applied, 1);
    assert_eq!(
        world.fs.file(&format!("{QUOTES}/gone.pdf")),
        Some(b"gone".to_vec())
    );
}

#[test]
fn fr_file_05_two_candidates_are_never_assigned() {
    let world = World::ready();
    let lost = world.copy_in("a.pdf", b"same");
    world.fs.delete(&format!("{QUOTES}/a.pdf"));
    world.fs.put(&format!("{QUOTES}/one.pdf"), b"same");
    world.fs.put(&format!("{QUOTES}/two.pdf"), b"same");

    let report = world.rescan();
    assert_eq!(report.moved.len(), 2);
    let row = world.entry(lost.row.id).row;
    assert_eq!(row.state, FileState::Missing);
    assert_eq!(row.relative_path, lost.row.relative_path);

    world.fs.delete("/business");
    let cancel = CancelToken::default();
    let unavailable =
        files::rescan::rescan(&world.runner(), &world.ports(), RescanScope::All, &cancel);
    assert_eq!(unavailable, Err(BackendError::BusinessRootUnavailable));
}

#[test]
fn fr_file_06_protected_copies_are_refused_and_raise_incidents() {
    let world = World::ready();
    let issued = world.copy_in("invoice.pdf", b"issued");
    world.protect(issued.row.id);
    let (runner, ports) = (world.runner(), world.ports());
    let revision = issued.row.revision;
    assert_eq!(
        files::entries::remove_reference(&runner, issued.row.id, revision),
        Err(BackendError::FileProtected)
    );
    assert_eq!(
        files::entries::delete(
            &runner,
            &ports,
            issued.row.id,
            revision,
            None,
            Execution::DryRun
        ),
        Err(BackendError::FileProtected)
    );
    world.fs.put("/new/invoice.pdf", b"forged");
    let replace = Some(ConflictResolution::ReplaceMovingExistingToTrash);
    assert_eq!(
        world.associate(&["/new/invoice.pdf"], AssociateMode::Copy, replace),
        Err(BackendError::FileProtected)
    );

    let copy = format!("{QUOTES}/invoice.pdf");
    world.fs.put(&copy, b"altered");
    world.rescan();
    world.rescan();
    let view = world.entry(issued.row.id);
    assert_eq!(
        (view.row.state, view.versions.len()),
        (FileState::Incident, 1)
    );
    let incidents = files::integrity::incidents(&runner, &IncidentQuery::default()).unwrap();
    assert_eq!(incidents.rows.len(), 1);
    assert_eq!(incidents.rows[0].expected_sha256, fake_sha256(b"issued"));
    assert_eq!(
        incidents.rows[0].recovery,
        RecoveryRoute::RestoreWorkingCopy
    );

    // The stored original is what opens, never the altered copy.
    files::entries::open(&runner, &ports, issued.row.id, DesktopAction::Open).unwrap();
    assert_eq!(world.desktop.0.lock().unwrap()[0].1, b"issued");

    let restored =
        files::entries::restore_working_copy(&runner, &ports, view.row.id, view.row.revision)
            .unwrap();
    assert_eq!(restored.row.state, FileState::Present);
    assert_eq!(world.fs.file(&copy), Some(b"issued".to_vec()));
    assert_eq!(world.fs.disk.lock().unwrap().trash.len(), 1);
    assert!(world.store.data().incidents[0].resolved.is_some());
}

#[test]
fn fr_file_06_remove_reference_never_touches_the_external_file() {
    let world = World::ready();
    world.fs.put("/home/c.pdf", b"c");
    let mut linked = world
        .associate(&["/home/c.pdf"], AssociateMode::Link, None)
        .unwrap();
    let row = linked.applied.remove(0).row;
    files::entries::remove_reference(&world.runner(), row.id, row.revision).unwrap();
    assert_eq!(world.entry(row.id).row.state, FileState::Removed);
    assert_eq!(world.fs.file("/home/c.pdf"), Some(b"c".to_vec()));
    assert!(world.fs.disk.lock().unwrap().trash.is_empty());
}

#[test]
fn fr_file_06_delete_needs_confirmation_before_any_permanent_removal() {
    let world = World::ready();
    let row = world.copy_in("a.pdf", b"a").row;
    world.fs.disk.lock().unwrap().no_trash = true;
    let (runner, ports) = (world.runner(), world.ports());
    let delete = |permanent, execution| {
        files::entries::delete(&runner, &ports, row.id, row.revision, permanent, execution)
    };
    assert_eq!(
        delete(None, Execution::Unconfirmed),
        Err(BackendError::ConfirmationRequired)
    );
    let token = planned(delete(None, Execution::DryRun).unwrap()).token;
    assert_eq!(
        delete(None, Execution::Confirm(token.clone())),
        Err(BackendError::PermanentDeleteNotConfirmed)
    );
    assert!(world.fs.exists(&format!("{QUOTES}/a.pdf")));
    let confirmed = Some(UserConfirmed::by_owner());
    let report = applied(delete(confirmed, Execution::Confirm(token)).unwrap()).unwrap();
    assert!(!report.trashed);
    assert!(!world.fs.exists(&format!("{QUOTES}/a.pdf")));
}

#[test]
fn fr_file_02_backup_inclusion_captures_linked_content() {
    let world = World::ready();
    world.fs.put("/home/c.pdf", b"c");
    let mut linked = world
        .associate(&["/home/c.pdf"], AssociateMode::Link, None)
        .unwrap();
    let row = linked.applied.remove(0).row;
    let (runner, ports) = (world.runner(), world.ports());
    let set = |revision, include| {
        files::entries::set_backup_inclusion(&runner, &ports, row.id, revision, include)
    };
    let included = set(row.revision, true).unwrap();
    assert_eq!(included.row.ownership, FileOwnership::LinkedWithContent);
    assert_eq!(world.store.data().blobs.len(), 1);

    world.fs.put("/home/c.pdf", b"c2");
    world.rescan();
    assert_eq!(world.entry(row.id).versions.len(), 2);

    world.fs.delete("/home/c.pdf");
    world.rescan();
    let lost = world.entry(row.id).row;
    let missing = runner
        .read(OperationId::FilesList, |tx, _| {
            files::integrity::linked_content_missing(tx)
        })
        .unwrap();
    assert_eq!(missing, [row.id]);
    let off = set(lost.revision, false).unwrap();
    assert_eq!(set(off.row.revision, true), Err(BackendError::FileMissing));

    let managed = world.copy_in("m.pdf", b"m").row;
    assert_eq!(
        files::entries::set_backup_inclusion(&runner, &ports, managed.id, managed.revision, true),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn fr_file_01_sweep_removes_only_old_unreferenced_blobs() {
    let mut world = World::ready();
    world.copy_in("a.pdf", b"kept");
    world.blobs.put(b"orphan").unwrap();
    let report = files::integrity::sweep_orphans(&world.runner(), &world.ports()).unwrap();
    assert_eq!((report.removed, report.bytes), (1, 6));
    assert_eq!(world.blobs.len(), 1);

    world.blobs.put(b"young").unwrap();
    world.blobs.stored_at = now();
    let report = files::integrity::sweep_orphans(&world.runner(), &world.ports()).unwrap();
    assert_eq!(report.removed, 0);
}

// Journaled operations.

fn relocatable() -> World {
    let world = World::ready();
    world.copy_in("a.pdf", b"a");
    world.copy_in("b.pdf", b"b");
    world.fs.put("/business/notes.txt", b"untracked");
    world.fs.mkdir("/moved");
    world
}

#[test]
fn fr_file_04_relocation_copies_verifies_switches_and_cleans_up_later() {
    let world = relocatable();
    let before = world.fs.files_under("/business");
    let audit = world.store.data().audit.len();
    let plan = {
        let (runner, ports) = (world.runner(), world.ports());
        let key = IdempotencyKey("k".to_owned());
        let cancel = CancelToken::default();
        let to = chosen("/moved");
        files::operations::relocate(&runner, &ports, &to, Execution::DryRun, &key, &cancel)
    };
    assert_eq!(planned(plan.unwrap()).consequences[0].count, 3);
    assert_eq!(world.store.data().audit.len(), audit);
    assert!(world.fs.files_under("/moved").is_empty());

    let report = world.relocate("/moved", "k").unwrap();
    assert_eq!(report.state, FsOperationState::Done);
    assert_eq!(report.done_steps, report.total_steps);
    assert_eq!(world.root(), Path::new("/moved"));
    assert_eq!(world.fs.files_under("/moved"), before);
    assert_eq!(world.fs.files_under("/business"), before);

    world.fs.put("/business/notes.txt", b"changed since");
    let cleaned = world.cleanup(report.id).unwrap();
    assert_eq!((cleaned.removed > 0, cleaned.kept), (true, 1));
    assert_eq!(world.fs.files_under("/business").len(), 1);
    assert_eq!(world.fs.files_under("/moved"), before);
}

#[test]
fn fr_file_04_relocation_refuses_nested_and_occupied_targets() {
    let world = relocatable();
    world.fs.mkdir("/business/inside");
    assert_eq!(
        world.relocate("/business/inside", "k1"),
        Err(BackendError::DestinationRejected(
            PathRejection::InsideDestination
        ))
    );
    world.fs.put("/moved/notes.txt", b"theirs");
    assert_eq!(world.relocate("/moved", "k2"), Err(BackendError::Conflict));
    assert_eq!(world.fs.file("/moved/notes.txt"), Some(b"theirs".to_vec()));
    assert!(world.store.data().operations.is_empty());
}

#[test]
fn fr_file_04_full_disk_rolls_back_and_keeps_originals() {
    let world = relocatable();
    let before = world.fs.files_under("/business");
    world.fs.disk.lock().unwrap().full_at = Some("notes.txt".to_owned());
    assert_eq!(world.relocate("/moved", "k"), Err(BackendError::DiskFull));
    assert_eq!(world.root(), Path::new("/business"));
    assert_eq!(world.fs.files_under("/business"), before);
    assert!(world.fs.files_under("/moved").is_empty());
    assert_eq!(
        world.store.data().operations[0].state,
        FsOperationState::RolledBack
    );
}

#[test]
fn fr_file_04_recovery_after_a_kill_at_every_write() {
    let mut finished = 0;
    for survived in 0.. {
        let world = relocatable();
        let before = world.fs.files_under("/business");
        world.store.power.lock().unwrap().writes_left = Some(survived);
        let outcome = world.relocate("/moved", "k");
        world.revive();
        let pending = world.store.data().operations.iter().any(|row| {
            row.kind == FsOperationKind::Relocate && row.state == FsOperationState::Running
        });
        if pending {
            world.fs.put("/home/late.pdf", b"late");
            assert_eq!(
                world.associate(&["/home/late.pdf"], AssociateMode::Copy, None),
                Err(BackendError::FsOperationPending)
            );
        }
        world.recover();
        assert_eq!(
            world.fs.files_under("/business"),
            before,
            "write {survived}"
        );
        if world.root() == Path::new("/moved") {
            assert_eq!(world.fs.files_under("/moved"), before, "write {survived}");
            finished += 1;
        } else {
            assert!(
                world.fs.files_under("/moved").is_empty(),
                "write {survived}"
            );
        }
        assert!(world.recover().is_empty(), "write {survived}");
        if outcome.is_ok() {
            break;
        }
    }
    assert!(
        finished > 1,
        "a kill after the last verification finishes forward"
    );
}

#[test]
fn fr_file_04_bulk_rename_moves_folders_and_their_rows_or_nothing() {
    let world = World::ready();
    let entry = world.copy_in("a.pdf", b"a");
    let request = BulkRename {
        kind: FolderKind::Client,
        name_pattern: "{name}".to_owned(),
    };
    let run = |world: &World, key: &str| {
        let (runner, ports) = (world.runner(), world.ports());
        let key = IdempotencyKey(key.to_owned());
        let cancel = CancelToken::default();
        let call = |execution| {
            files::operations::bulk_rename(&runner, &ports, &request, execution, &key, &cancel)
        };
        let token = planned(call(Execution::DryRun)?).token;
        applied(call(Execution::Confirm(token))?)
    };
    let report = run(&world, "k").unwrap();
    assert_eq!(report.state, FsOperationState::Done);
    assert!(world.fs.exists("/business/Acme/Quotes/a.pdf"));
    assert_eq!(
        world.entry(entry.row.id).row.relative_path.as_deref(),
        Some("Acme/Quotes/a.pdf")
    );

    for survived in 0.. {
        let world = World::ready();
        let entry = world.copy_in("a.pdf", b"a");
        world.store.power.lock().unwrap().writes_left = Some(survived);
        let outcome = run(&world, "k");
        world.revive();
        world.recover();
        let path = world.entry(entry.row.id).row.relative_path.unwrap();
        assert!(
            world.fs.exists(&format!("/business/{path}")),
            "write {survived}"
        );
        if outcome.is_ok() {
            break;
        }
    }

    let world = World::ready();
    let issued = world.copy_in("invoice.pdf", b"issued");
    world.protect(issued.row.id);
    assert_eq!(run(&world, "k"), Err(BackendError::FileProtected));
}

#[test]
fn fr_file_04_cancel_takes_back_and_a_repeated_key_runs_once() {
    let world = relocatable();
    let (runner, ports) = (world.runner(), world.ports());
    let cancel = CancelToken::default();
    cancel.cancel();
    let run = |key: &str, execution, cancel: &CancelToken| {
        let key = IdempotencyKey(key.to_owned());
        let to = chosen("/moved");
        files::operations::relocate(&runner, &ports, &to, execution, &key, cancel)
    };
    let token = planned(run("k1", Execution::DryRun, &cancel).unwrap()).token;
    assert_eq!(
        run("k1", Execution::Confirm(token), &cancel),
        Err(BackendError::Cancelled)
    );
    assert!(world.fs.files_under("/moved").is_empty());
    assert_eq!(world.root(), Path::new("/business"));
    assert_eq!(
        files::rescan::rescan(&runner, &ports, RescanScope::All, &cancel),
        Err(BackendError::Cancelled)
    );

    let going = CancelToken::default();
    let token = planned(run("k2", Execution::DryRun, &going).unwrap()).token;
    let first = run("k2", Execution::Confirm(token.clone()), &going);
    let again = run("k2", Execution::Confirm(token), &going);
    assert_eq!(first, again);
    assert_eq!(world.store.data().operations.len(), 3);
}
