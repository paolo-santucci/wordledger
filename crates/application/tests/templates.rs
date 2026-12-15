//! The template library over an in-memory store: resolution, customization,
//! draft editing and reload, immutability, packages and legacy sources.

#[path = "support/doubles.rs"]
mod doubles;
#[path = "support/unused_files.rs"]
mod unused_files;
#[macro_use]
#[path = "support/unused_ports.rs"]
mod unused_ports;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use doubles::{MemoryBlobStore, ScriptedRenderer, Step, fake_sha256};
use serde_json::{Value, json};
use wl_application::documents::facts::SnapshotCodec;
use wl_application::documents::issuance::{IssueTemplates, TemplateRequest};
use wl_application::documents::{
    BlobRef, BlobStore, BlobTx, FactsTx, IssueJournalTx, IssuerTx, RecordKey, RenderFailure,
    RenditionTx, StoredFacts, StoredIssueJournal, StoredIssuer, StoredRendition,
};
use wl_application::files::{FileStat, Filesystem, ListedEntry, ManagedFs, Placement};
use wl_application::query::Keyset;
use wl_application::runner::UseCase;
use wl_application::templates::catalogue::{TemplateLibrary, TemplatePorts};
use wl_application::templates::{
    Bundle, BundleInput, DraftWorkspace, ImportLimits, LegacyDraft, PackageFile, SourceAnalyzer,
    StoredDefault, StoredLegacySource, StoredTemplate, StoredTemplateFile, StoredTemplateVersion,
    TemplateFileRole, TemplateManifest, TemplatePackager, TemplateTx, UnpackedPackage,
    WorkspaceContent,
};
use wl_application::{
    AccessGate, AuditActor, AuditEntry, AuditSeq, BusinessStore, BusinessTx, Fingerprinter, Grant,
    HeldLock, LocalCalendar, LockKind, ProfileLock, StoredDemo,
};
use wl_backend_api::*;
use wl_domain::{CivilDate, FixedClock, IdSource, RecordId, UtcTimestamp};

// The store.

#[derive(Clone, Default)]
struct Data {
    blobs: Vec<BlobRef>,
    templates: Vec<StoredTemplate>,
    versions: Vec<StoredTemplateVersion>,
    files: BTreeMap<(RecordId, String), StoredTemplateFile>,
    defaults: Vec<StoredDefault>,
    legacy: Vec<StoredLegacySource>,
    audits: u64,
}

#[derive(Default)]
struct World {
    data: Data,
    ids: u64,
}

#[derive(Clone, Default)]
struct Fake(Arc<Mutex<World>>);

struct FakeTx(Data);

impl Fake {
    fn runner(&self) -> UseCase<Fake, Fake, Fake, Fake> {
        UseCase::new(
            self.clone(),
            self.clone(),
            self.clone(),
            self.clone(),
            Box::new(FixedClock::new(now())),
            Box::new(self.clone()),
            Box::new(self.clone()),
            AuditActor::Gui,
        )
    }

    fn data(&self) -> Data {
        self.0.lock().unwrap().data.clone()
    }

    fn edit(&self, change: impl FnOnce(&mut Data)) {
        change(&mut self.0.lock().unwrap().data);
    }
}

fn now() -> UtcTimestamp {
    UtcTimestamp::from_unix_millis(1_767_312_000_000).unwrap()
}

impl BusinessStore for Fake {
    type Tx<'a> = FakeTx;

    fn read<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        work(&mut FakeTx(self.data()))
    }

    fn write<T>(&self, work: impl FnOnce(&mut FakeTx) -> Result<T>) -> Result<T> {
        let mut tx = FakeTx(self.data());
        let output = work(&mut tx)?;
        self.0.lock().unwrap().data = tx.0;
        Ok(output)
    }
}

impl ProfileLock for Fake {
    fn acquire(&self, _: LockKind) -> Result<HeldLock> {
        Ok(HeldLock::new(()))
    }
}

impl AccessGate for Fake {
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

impl Fingerprinter for Fake {
    fn of<T: Serialize + ?Sized>(&self, _: &T) -> Result<String> {
        Ok("f".repeat(64))
    }
}

impl LocalCalendar for Fake {
    fn local_date(&self, at: UtcTimestamp) -> Result<CivilDate> {
        Ok(at.date())
    }
}

impl IdSource for Fake {
    fn next_id(&self) -> RecordId {
        let mut world = self.0.lock().unwrap();
        world.ids += 1;
        let mut bytes = [0x40; 16];
        bytes[8..].copy_from_slice(&world.ids.to_be_bytes());
        RecordId::from_bytes(bytes)
    }
}

impl BusinessTx for FakeTx {
    fn epoch(&mut self) -> Result<u32> {
        Ok(1)
    }
    fn demo(&mut self) -> Result<StoredDemo> {
        unreachable!("no use case under test reaches it")
    }
    fn store_demo(&mut self, _: StoredDemo) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
    fn append_audit(&mut self, _: AuditEntry) -> Result<AuditSeq> {
        self.0.audits += 1;
        Ok(AuditSeq(1))
    }
}

impl BlobTx for FakeTx {
    fn register_blob(&mut self, blob: &BlobRef, _: UtcTimestamp) -> Result<()> {
        if !self.0.blobs.iter().any(|row| row.sha256 == blob.sha256) {
            self.0.blobs.push(blob.clone());
        }
        Ok(())
    }
    fn blob(&mut self, sha256: &str) -> Result<Option<BlobRef>> {
        Ok(self
            .0
            .blobs
            .iter()
            .find(|row| row.sha256 == sha256)
            .cloned())
    }
}

impl RenditionTx for FakeTx {
    fn rendition(&mut self, _: RenditionId) -> Result<Option<StoredRendition>> {
        unreachable!("no use case under test reaches it")
    }
    fn list_renditions(
        &mut self,
        _: &DocumentQuery,
        _: Option<&Keyset>,
        _: u16,
    ) -> Result<Vec<StoredRendition>> {
        unreachable!("no use case under test reaches it")
    }
    fn original_of(&mut self, _: RecordKey) -> Result<Option<StoredRendition>> {
        unreachable!("no use case under test reaches it")
    }
    fn version_is_used(&mut self, _: TemplateVersionId) -> Result<bool> {
        Ok(false)
    }
    fn insert_rendition(&mut self, _: &StoredRendition) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
}

impl IssuerTx for FakeTx {
    fn issuer(&mut self) -> Result<Option<StoredIssuer>> {
        unreachable!("no use case under test reaches it")
    }
    fn save_issuer(&mut self, _: &StoredIssuer) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
}

impl FactsTx for FakeTx {
    fn facts(&mut self, _: RecordId) -> Result<Option<StoredFacts>> {
        unreachable!("no use case under test reaches it")
    }
    fn facts_of(&mut self, _: RecordKey) -> Result<Option<StoredFacts>> {
        unreachable!("no use case under test reaches it")
    }
    fn insert_facts(&mut self, _: &StoredFacts) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
}

impl IssueJournalTx for FakeTx {
    fn journal_by_key(&mut self, _: &IdempotencyKey) -> Result<Option<StoredIssueJournal>> {
        unreachable!("no use case under test reaches it")
    }
    fn unfinished_journals(&mut self) -> Result<Vec<StoredIssueJournal>> {
        unreachable!("no use case under test reaches it")
    }
    fn insert_journal(&mut self, _: &StoredIssueJournal) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
    fn update_journal(&mut self, _: &StoredIssueJournal) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
}

impl FakeTx {
    /// As the schema: a published version and its files never change.
    fn draft_row(&self, id: TemplateVersionId) -> Result<()> {
        self.0
            .versions
            .iter()
            .any(|row| row.id == id && row.state == VersionState::Draft)
            .then_some(())
            .ok_or(BackendError::Storage)
    }
}

impl TemplateTx for FakeTx {
    fn template(&mut self, id: TemplateId) -> Result<Option<StoredTemplate>> {
        Ok(self.0.templates.iter().find(|row| row.id == id).cloned())
    }
    fn template_by_code(&mut self, code: &str) -> Result<Option<StoredTemplate>> {
        Ok(self
            .0
            .templates
            .iter()
            .find(|row| row.code == code)
            .cloned())
    }
    fn list_templates(
        &mut self,
        query: &TemplateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredTemplate>> {
        let mut rows: Vec<_> = self
            .0
            .templates
            .iter()
            .filter(|row| query.doc_type.is_none_or(|kind| row.doc_type == kind))
            .filter(|row| after.is_none_or(|after| row.code > after.key))
            .cloned()
            .collect();
        rows.sort_by(|left, right| left.code.cmp(&right.code));
        rows.truncate(limit.into());
        Ok(rows)
    }
    fn insert_template(&mut self, template: &StoredTemplate) -> Result<()> {
        if self.template_by_code(&template.code)?.is_some() {
            return Err(BackendError::Storage);
        }
        self.0.templates.push(template.clone());
        Ok(())
    }
    fn update_template(&mut self, template: &StoredTemplate) -> Result<()> {
        let rows = &mut self.0.templates;
        let row = rows.iter_mut().find(|row| row.id == template.id);
        *row.ok_or(BackendError::NotFound)? = template.clone();
        Ok(())
    }
    fn version(&mut self, id: TemplateVersionId) -> Result<Option<StoredTemplateVersion>> {
        Ok(self.0.versions.iter().find(|row| row.id == id).cloned())
    }
    fn versions_of(&mut self, template: TemplateId) -> Result<Vec<StoredTemplateVersion>> {
        let mut rows: Vec<_> = self
            .0
            .versions
            .iter()
            .filter(|row| row.template == template)
            .cloned()
            .collect();
        rows.sort_by_key(|row| row.version_no);
        Ok(rows)
    }
    fn insert_version(
        &mut self,
        version: &StoredTemplateVersion,
        files: &[StoredTemplateFile],
    ) -> Result<()> {
        for file in files {
            assert!(self.blob(&file.sha256)?.is_some(), "unregistered blob");
            let key = (version.id.0, file.path.0.clone());
            self.0.files.insert(key, file.clone());
        }
        self.0.versions.push(version.clone());
        Ok(())
    }
    fn update_version(&mut self, version: &StoredTemplateVersion) -> Result<()> {
        self.draft_row(version.id)?;
        let rows = &mut self.0.versions;
        let row = rows.iter_mut().find(|row| row.id == version.id);
        *row.ok_or(BackendError::NotFound)? = version.clone();
        Ok(())
    }
    fn delete_draft(&mut self, id: TemplateVersionId) -> Result<()> {
        self.draft_row(id)?;
        self.0.files.retain(|key, _| key.0 != id.0);
        self.0.versions.retain(|row| row.id != id);
        Ok(())
    }
    fn version_files(&mut self, id: TemplateVersionId) -> Result<Vec<StoredTemplateFile>> {
        let files = self.0.files.iter().filter(|(key, _)| key.0 == id.0);
        Ok(files.map(|(_, file)| file.clone()).collect())
    }
    fn put_version_file(
        &mut self,
        draft: TemplateVersionId,
        file: &StoredTemplateFile,
    ) -> Result<()> {
        self.draft_row(draft)?;
        assert!(self.blob(&file.sha256)?.is_some(), "unregistered blob");
        let key = (draft.0, file.path.0.clone());
        self.0.files.insert(key, file.clone());
        Ok(())
    }
    fn remove_version_file(&mut self, draft: TemplateVersionId, path: &VirtualPath) -> Result<()> {
        self.draft_row(draft)?;
        self.0.files.remove(&(draft.0, path.0.clone()));
        Ok(())
    }
    fn default_for(
        &mut self,
        scope: DefaultScope,
        doc_type: DocumentType,
    ) -> Result<Option<StoredDefault>> {
        let rows = self.0.defaults.iter();
        let mut found = rows.filter(|row| row.scope == scope && row.doc_type == doc_type);
        Ok(found.next().cloned())
    }
    fn save_default(&mut self, default: &StoredDefault) -> Result<()> {
        self.delete_default(default.scope, default.doc_type)?;
        self.0.defaults.push(default.clone());
        Ok(())
    }
    fn delete_default(&mut self, scope: DefaultScope, doc_type: DocumentType) -> Result<()> {
        let rows = &mut self.0.defaults;
        rows.retain(|row| row.scope != scope || row.doc_type != doc_type);
        Ok(())
    }
    fn legacy_source(&mut self, id: LegacySourceId) -> Result<Option<StoredLegacySource>> {
        Ok(self.0.legacy.iter().find(|row| row.id == id).cloned())
    }
    fn insert_legacy_source(&mut self, source: &StoredLegacySource) -> Result<()> {
        assert!(self.blob(&source.sha256)?.is_some(), "unregistered blob");
        self.0.legacy.push(source.clone());
        Ok(())
    }
    fn set_legacy_mapping(&mut self, id: LegacySourceId, template: TemplateId) -> Result<()> {
        let row = self.0.legacy.iter_mut().find(|row| row.id == id);
        row.ok_or(BackendError::NotFound)?.mapped_template = Some(template);
        Ok(())
    }
}

unused_ports!(FakeTx);
unused_files::unused_files!(FakeTx);

// The other ports.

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

/// A package is the JSON of its files. It checks what the real one does that
/// these tests rely on: a manifest, its main source and the `width` bounds.
struct Packager;

impl TemplatePackager for Packager {
    fn unpack(&self, zip: &[u8], _: ImportLimits) -> Result<UnpackedPackage> {
        let entries: Vec<(String, Vec<u8>)> =
            serde_json::from_slice(zip).map_err(|_| BackendError::ImportUnsafeEntry)?;
        if entries.iter().any(|(path, _)| path.contains("..")) {
            return Err(BackendError::ImportUnsafeEntry);
        }
        let files: Vec<_> = entries
            .iter()
            .map(|(path, bytes)| file(path, bytes))
            .collect();
        let find = |name: &str| entries.iter().find(|(path, _)| path == name);
        let (_, manifest_json) = find("template.json").ok_or(BackendError::TemplateInvalid)?;
        let manifest = self.manifest(manifest_json)?;
        if find(&manifest.main.0).is_none() {
            return Err(BackendError::TemplateInvalid);
        }
        if let Some((_, params)) = find("params.json") {
            let params: Value =
                serde_json::from_slice(params).map_err(|_| BackendError::TemplateInvalid)?;
            let width = params["width"].as_i64();
            if width.is_some_and(|width| !(10..=40).contains(&width)) {
                return Err(BackendError::TemplateInvalid);
            }
        }
        Ok(UnpackedPackage { manifest, files })
    }

    fn manifest(&self, template_json: &[u8]) -> Result<TemplateManifest> {
        let raw: Value =
            serde_json::from_slice(template_json).map_err(|_| BackendError::TemplateInvalid)?;
        let text = |key: &str| raw[key].as_str().ok_or(BackendError::TemplateInvalid);
        let languages = raw["languages"].as_array().into_iter().flatten();
        Ok(TemplateManifest {
            code: text("code")?.to_owned(),
            doc_type: serde_json::from_value(raw["doc_type"].clone())
                .map_err(|_| BackendError::TemplateInvalid)?,
            schema_major: 1,
            languages: languages
                .filter_map(|language| serde_json::from_value(language.clone()).ok())
                .collect(),
            name: serde_json::from_value(raw["name"].clone())
                .map_err(|_| BackendError::TemplateInvalid)?,
            description: None,
            main: VirtualPath(text("main")?.to_owned()),
            parameters: vec![ParameterView {
                key: "width".to_owned(),
                kind: ParameterKind::Integer,
                label: name("Width"),
                default: ParamValue::Integer(20),
                min: Some("10".to_owned()),
                max: Some("40".to_owned()),
                choices: Vec::new(),
                max_chars: None,
            }],
        })
    }

    fn pack(&self, files: &[PackageFile]) -> Result<Vec<u8>> {
        let entries: BTreeMap<_, _> = files
            .iter()
            .map(|file| (file.path.0.clone(), file.bytes.to_vec()))
            .collect();
        serde_json::to_vec(&entries.into_iter().collect::<Vec<_>>())
            .map_err(|_| BackendError::InvalidValue)
    }

    fn bundle(&self, _: &BundleInput) -> Result<Bundle> {
        unreachable!("no use case under test reaches it")
    }
}

struct Analyzer;

impl SourceAnalyzer for Analyzer {
    fn highlight(&self, text: &str) -> Result<Vec<HighlightSpan>> {
        Ok(vec![HighlightSpan {
            start: 0,
            end: text.len() as u32,
            tag: "text".to_owned(),
        }])
    }
    fn map_rtf(&self, _: &[u8], _: LegacyKind) -> Result<LegacyDraft> {
        Ok(LegacyDraft {
            source: "mapped".to_owned(),
            mapped: Vec::new(),
            unmapped: vec![LegacyConstruct {
                offset: 6,
                construct: "pict".to_owned(),
            }],
        })
    }
}

/// The directory of each checkout: its base hashes and what is on disk.
#[derive(Default)]
struct Workspace(Mutex<BTreeMap<RecordId, WorkspaceContent>>);

impl Workspace {
    fn external_edit(&self, draft: TemplateVersionId, path: &str, bytes: &[u8]) {
        let mut drafts = self.0.lock().unwrap();
        let files = &mut drafts.get_mut(&draft.0).unwrap().files;
        files.retain(|file| file.path.0 != path);
        files.push(file(path, bytes));
    }
}

impl DraftWorkspace for Workspace {
    fn write(&self, draft: TemplateVersionId, files: &[PackageFile]) -> Result<String> {
        let base = files
            .iter()
            .map(|file| (file.path.clone(), fake_sha256(&file.bytes)))
            .collect();
        let content = WorkspaceContent {
            base,
            files: files.to_vec(),
        };
        self.0.lock().unwrap().insert(draft.0, content);
        Ok("workspace".to_owned())
    }
    fn read(&self, draft: TemplateVersionId) -> Result<Option<WorkspaceContent>> {
        Ok(self.0.lock().unwrap().get(&draft.0).cloned())
    }
    fn discard(&self, draft: TemplateVersionId) -> Result<()> {
        self.0.lock().unwrap().remove(&draft.0);
        Ok(())
    }
}

/// External files in memory; a root is one of their directories.
#[derive(Clone, Default)]
struct Disk(Arc<Mutex<BTreeMap<PathBuf, Vec<u8>>>>);

struct Root(Disk, PathBuf);

impl Filesystem for Disk {
    type Root = Root;
    fn open_root(&self, root: &Path) -> Result<Root> {
        Ok(Root(self.clone(), root.to_owned()))
    }
    fn stat_external(&self, path: &Path) -> Result<Option<FileStat>> {
        Ok(self.0.lock().unwrap().get(path).map(|bytes| FileStat {
            is_dir: false,
            len: bytes.len() as u64,
            mtime_ns: 0,
        }))
    }
    fn read_external(&self, path: &Path) -> Result<Vec<u8>> {
        let files = self.0.lock().unwrap();
        files.get(path).cloned().ok_or(BackendError::FileMissing)
    }
}

impl ManagedFs for Root {
    fn place(
        &self,
        bytes: &[u8],
        path: &wl_domain::files::RelPath,
        _: Option<ConflictResolution>,
    ) -> Result<Placement> {
        let target = self.1.join(path.as_str());
        let mut files = self.0.0.lock().unwrap();
        if files.contains_key(&target) {
            return Ok(Placement::Conflict);
        }
        files.insert(target, bytes.to_vec());
        Ok(Placement::Placed(path.clone()))
    }
    fn resolve(&self, _: &wl_domain::files::RelPath) -> Result<PathBuf> {
        unreachable!("no use case under test reaches it")
    }
    fn relative(&self, _: &Path) -> Result<Option<wl_domain::files::RelPath>> {
        unreachable!("no use case under test reaches it")
    }
    fn ensure_dir(&self, _: &wl_domain::files::RelPath) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
    fn move_in(
        &self,
        _: &UserChosenPath,
        _: &wl_domain::files::RelPath,
        _: Option<ConflictResolution>,
    ) -> Result<Placement> {
        unreachable!("no use case under test reaches it")
    }
    fn stat(&self, _: &wl_domain::files::RelPath) -> Result<Option<FileStat>> {
        unreachable!("no use case under test reaches it")
    }
    fn read(&self, _: &wl_domain::files::RelPath) -> Result<Vec<u8>> {
        unreachable!("no use case under test reaches it")
    }
    fn hash(&self, _: &wl_domain::files::RelPath) -> Result<String> {
        unreachable!("no use case under test reaches it")
    }
    fn list(&self, _: Option<&wl_domain::files::RelPath>) -> Result<Vec<ListedEntry>> {
        unreachable!("no use case under test reaches it")
    }
    fn rename_no_replace(
        &self,
        _: &wl_domain::files::RelPath,
        _: &wl_domain::files::RelPath,
    ) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
    fn trash(&self, _: &wl_domain::files::RelPath) -> Result<DesktopOutcome> {
        unreachable!("no use case under test reaches it")
    }
    fn delete_permanently(&self, _: &wl_domain::files::RelPath) -> Result<()> {
        unreachable!("no use case under test reaches it")
    }
    fn remove_created(&self, _: &wl_domain::files::RelPath, _: &str) -> Result<bool> {
        unreachable!("no use case under test reaches it")
    }
}

// The fixture.

fn file(path: &str, bytes: &[u8]) -> PackageFile {
    PackageFile {
        path: VirtualPath(path.to_owned()),
        bytes: Arc::from(bytes),
    }
}

fn name(text: &str) -> LocalizedText {
    LocalizedText {
        it: text.to_owned(),
        en: text.to_owned(),
    }
}

fn manifest_json(code: &str, doc_type: &str, languages: &[&str]) -> Vec<u8> {
    json!({
        "code": code, "doc_type": doc_type, "languages": languages,
        "name": {"it": "Fattura", "en": "Invoice"}, "main": "main.typ",
    })
    .to_string()
    .into_bytes()
}

fn builtin(code: &str, doc_type: &str, languages: &[&str]) -> Vec<PackageFile> {
    vec![
        file("main.typ", b"#let a = 1"),
        file("sample.json", b"{}"),
        file("template.json", &manifest_json(code, doc_type, languages)),
    ]
}

struct Bench {
    store: Fake,
    blobs: MemoryBlobStore,
    renderer: ScriptedRenderer,
    workspace: Workspace,
    disk: Disk,
}

impl Bench {
    fn new(steps: impl IntoIterator<Item = Step>) -> Self {
        Self {
            store: Fake::default(),
            blobs: MemoryBlobStore::default(),
            renderer: ScriptedRenderer::new(steps),
            workspace: Workspace::default(),
            disk: Disk::default(),
        }
    }

    fn library(&self) -> TemplateLibrary<'_, Json, Disk> {
        let ports = TemplatePorts {
            packager: &Packager,
            blobs: &self.blobs,
            renderer: &self.renderer,
            analyzer: &Analyzer,
            workspace: &self.workspace,
            codec: &Json,
            filesystem: &self.disk,
        };
        let builtins = vec![
            builtin("invoice-standard", "invoice", &["it", "en"]),
            builtin("quote-standard", "quotation", &["it"]),
        ];
        TemplateLibrary::new(ports, builtins).unwrap()
    }

    /// The published version of a built-in.
    fn builtin_version(&self, code: &str) -> TemplateVersionRef {
        let rows = self
            .library()
            .list(&self.store.runner(), &TemplateQuery::default())
            .unwrap()
            .rows;
        let row = rows.into_iter().find(|row| row.code == code).unwrap();
        row.latest_published.unwrap()
    }

    /// A draft derived from the built-in invoice.
    fn draft(&self) -> TemplateVersionView {
        let from = self.builtin_version("invoice-standard").version;
        self.library()
            .derive(&self.store.runner(), from, name("Mine"))
            .unwrap()
    }

    /// The path and content of each file of a stored version.
    fn contents(&self, version: TemplateVersionId) -> BTreeMap<String, String> {
        let data = self.store.data();
        let files = data.files.iter().filter(|(key, _)| key.0 == version.0);
        files
            .map(|((_, path), file)| (path.clone(), file.sha256.clone()))
            .collect()
    }
}

fn path(text: &str) -> VirtualPath {
    VirtualPath(text.to_owned())
}

fn global(template: TemplateId) -> Option<DefaultChoice> {
    Some(DefaultChoice {
        template,
        version: None,
    })
}

// Tests.

#[test]
fn fr_tpl_01_builtins_are_listed_without_a_write() {
    let bench = Bench::new([]);
    let run = bench.store.runner();
    let library = bench.library();

    let first = TemplateQuery {
        page: PageRequest {
            limit: Some(1),
            cursor: None,
        },
        ..TemplateQuery::default()
    };
    let page = library.list(&run, &first).unwrap();
    assert_eq!(page.rows[0].code, "invoice-standard");
    assert!(!page.rows[0].registered);
    let next = TemplateQuery {
        page: PageRequest {
            limit: Some(1),
            cursor: page.next,
        },
        ..first
    };
    let second = library.list(&run, &next).unwrap();
    assert_eq!(second.rows[0].code, "quote-standard");
    assert_eq!(second.next, None);
    let view = library.get(&run, page.rows[0].id).unwrap();
    assert_eq!(view.versions[0].files.len(), 3);
    assert_eq!(bench.store.data().templates.len(), 0);
    assert!(bench.blobs.is_empty());
}

#[test]
fn fr_tpl_06_resolution() {
    let bench = Bench::new([]);
    let run = bench.store.runner();
    let library = bench.library();
    let client = ClientId(RecordId::from_bytes([1; 16]));
    let invoice = bench.builtin_version("invoice-standard");
    let quote = bench.builtin_version("quote-standard");
    let resolve = |doc_type, language| {
        library
            .resolve_default(&run, doc_type, Some(client), language)
            .unwrap()
    };

    let missing = resolve(DocumentType::Invoice, Language::En);
    assert_eq!((missing.resolved, missing.source), (None, None));
    assert!(missing.rejected.is_empty());

    library
        .set_default(
            &run,
            DefaultScope::Global,
            DocumentType::Invoice,
            global(invoice.template),
            None,
        )
        .unwrap();
    let found = resolve(DocumentType::Invoice, Language::En);
    assert_eq!(found.resolved, Some(invoice));
    assert_eq!(found.source, Some(ResolutionStep::Global));

    // A client default wins over the global one, and is never skipped.
    bench.store.edit(|data| {
        data.defaults.push(StoredDefault {
            id: RecordId::from_bytes([2; 16]),
            scope: DefaultScope::Client(client),
            doc_type: DocumentType::Invoice,
            template: invoice.template,
            version: Some(invoice.version),
            created_at: now(),
            revision: 0,
        });
    });
    let own = resolve(DocumentType::Invoice, Language::It);
    assert_eq!(own.source, Some(ResolutionStep::Client));

    library
        .set_default(
            &run,
            DefaultScope::Global,
            DocumentType::Quotation,
            global(quote.template),
            None,
        )
        .unwrap();
    let wrong = resolve(DocumentType::Quotation, Language::En);
    assert_eq!(wrong.resolved, None);
    assert_eq!(
        wrong.rejected,
        vec![(ResolutionStep::Global, quote, Incompatibility::Language)]
    );

    // At issue the explicit choice comes first, and failures are named.
    let request = |doc_type, language, explicit| TemplateRequest {
        doc_type,
        schema_major: 1,
        language,
        client,
        explicit,
    };
    let issue = |request: &TemplateRequest| {
        BusinessStore::read(&bench.store, |tx| library.resolve(tx, request))
    };
    let chosen = issue(&request(DocumentType::Invoice, Language::En, None)).unwrap();
    assert_eq!(chosen.version, invoice.version);
    assert_eq!(chosen.main, path("main.typ"));
    assert_eq!(chosen.files.len(), 2, "never the sample");
    assert_eq!(
        issue(&request(DocumentType::Quotation, Language::En, None)),
        Err(BackendError::TemplateIncompatible(
            Incompatibility::Language
        ))
    );
    assert_eq!(
        issue(&request(DocumentType::PriceList, Language::En, None)),
        Err(BackendError::TemplateDefaultMissing)
    );
    assert_eq!(
        issue(&request(
            DocumentType::Invoice,
            Language::En,
            Some(quote.version)
        )),
        Err(BackendError::TemplateIncompatible(
            Incompatibility::DocumentType
        ))
    );
}

#[test]
fn fr_tpl_08_customize() {
    let bench = Bench::new([]);
    let run = bench.store.runner();
    let library = bench.library();
    let from = bench.builtin_version("invoice-standard").version;
    let width = |value| BTreeMap::from([("width".to_owned(), ParamValue::Integer(value))]);

    assert_eq!(
        library.customize(&run, from, &width(99)),
        Err(BackendError::TemplateInvalid)
    );
    assert!(bench.store.data().templates.is_empty());

    let draft = library.customize(&run, from, &width(30)).unwrap();
    assert_eq!(draft.state, VersionState::Draft);
    let mut customized = bench.contents(draft.reference.version);
    assert_eq!(
        customized.remove("params.json"),
        Some(fake_sha256(br#"{"width":30}"#))
    );
    assert_eq!(
        customized,
        bench.contents(from),
        "sources are byte-identical"
    );
    let view = library.get(&run, draft.reference.template).unwrap();
    assert_eq!(view.parameters[0].default, ParamValue::Integer(30));
}

#[test]
fn fr_tpl_09_reload_conflict() {
    let bench = Bench::new([Step::Failure(RenderFailure::Compile), Step::Pages(1)]);
    let run = bench.store.runner();
    let library = bench.library();
    let draft = bench.draft();
    let id = draft.reference.version;
    library.checkout(&run, id, draft.revision).unwrap();
    let edited = library
        .draft_file_put(&run, id, draft.revision, &path("main.typ"), "app main")
        .unwrap();
    let edited = library
        .draft_file_put(&run, id, edited.revision, &path("extra.typ"), "app extra")
        .unwrap();
    bench.workspace.external_edit(id, "main.typ", b"disk main");
    bench
        .workspace
        .external_edit(id, "extra.typ", b"disk extra");
    let choose = |names: &[&str]| -> Vec<FileChoice> {
        names
            .iter()
            .map(|name| FileChoice {
                path: path(name),
                keep: DraftSide::Disk,
            })
            .collect()
    };

    assert_eq!(
        library.reload(&run, id, draft.revision, &[]),
        Err(BackendError::Conflict)
    );
    let report = library.reload(&run, id, edited.revision, &[]).unwrap();
    assert_eq!(report.applied, Vec::<String>::new());
    assert_eq!(report.conflicts.len(), 2);
    assert_eq!(report.conflicts[0].path, path("extra.typ"));
    assert_eq!(report.conflicts[0].base_sha256, None);
    assert_eq!(
        report.conflicts[0].disk_sha256,
        Some(fake_sha256(b"disk extra"))
    );
    assert_eq!(
        library.reload(&run, id, edited.revision, &choose(&["main.typ"])),
        Err(BackendError::DraftConflict)
    );
    let cancel = CancelToken::default();
    assert_eq!(
        library.promote(&run, id, edited.revision, &cancel),
        Err(BackendError::DraftConflict)
    );
    assert_eq!(
        bench.contents(id)["main.typ"],
        fake_sha256(b"app main"),
        "the draft is intact"
    );

    let both = choose(&["main.typ", "extra.typ"]);
    let report = library.reload(&run, id, edited.revision, &both).unwrap();
    assert_eq!(report.applied, ["extra.typ", "main.typ"]);
    assert_eq!(bench.contents(id)["main.typ"], fake_sha256(b"disk main"));

    // A draft that does not compile is not promoted; a valid one is.
    let revision = library
        .get(&run, draft.reference.template)
        .unwrap()
        .versions[0]
        .revision;
    assert_eq!(
        library.promote(&run, id, revision, &cancel),
        Err(BackendError::TemplateInvalid)
    );
    assert_eq!(bench.store.data().versions[1].state, VersionState::Draft);
    let published = library.promote(&run, id, revision, &cancel).unwrap();
    assert_eq!(published.state, VersionState::Published);
}

#[test]
fn fr_tpl_13_published_and_builtin_writes() {
    let bench = Bench::new([Step::Pages(1)]);
    let run = bench.store.runner();
    let library = bench.library();
    let builtin = bench.builtin_version("invoice-standard");
    let cancel = CancelToken::default();
    let put = |version| library.draft_file_put(&run, version, 0, &path("main.typ"), "x");

    // Before and after the built-in is registered.
    assert_eq!(put(builtin.version), Err(BackendError::TemplateBuiltin));
    let draft = bench.draft();
    assert_eq!(put(builtin.version), Err(BackendError::TemplateBuiltin));
    assert_eq!(
        library.discard_draft(&run, builtin.version, 0),
        Err(BackendError::TemplateBuiltin)
    );

    let id = draft.reference.version;
    for unsafe_path in ["../x.typ", "/x.typ", "data.json", "x.wasm", "MAIN.TYP"] {
        let refused = library.draft_file_put(&run, id, draft.revision, &path(unsafe_path), "x");
        assert!(refused.is_err(), "{unsafe_path}");
    }
    let published = library.promote(&run, id, draft.revision, &cancel).unwrap();
    assert_eq!(put(id), Err(BackendError::TemplateImmutable));
    assert_eq!(
        library.discard_draft(&run, id, published.revision),
        Err(BackendError::TemplateImmutable)
    );
    assert_eq!(
        library.checkout(&run, id, published.revision),
        Err(BackendError::TemplateImmutable)
    );
}

#[test]
fn fr_tpl_03_export_then_import() {
    let bench = Bench::new([Step::Pages(1)]);
    let run = bench.store.runner();
    let library = bench.library();
    let version = bench.builtin_version("invoice-standard").version;
    let target = UserChosenPath::new(PathBuf::from("/out/invoice.zip"));
    let cancel = CancelToken::default();

    library.export(&run, version, &target).unwrap();
    assert_eq!(
        library.export(&run, version, &target),
        Err(BackendError::DestinationRejected(
            PathRejection::AlreadyExists
        ))
    );
    let report = library.import(&run, &target, &cancel).unwrap();
    assert_eq!(report.files, 3);
    let data = bench.store.data();
    assert_eq!(data.templates[0].origin, TemplateOrigin::Imported);
    assert_ne!(
        data.templates[0].code, "invoice-standard",
        "a built-in code"
    );

    let hostile = UserChosenPath::new(PathBuf::from("/out/hostile.zip"));
    let zip = Packager.pack(&[file("../x.typ", b"x")]).unwrap();
    bench
        .disk
        .0
        .lock()
        .unwrap()
        .insert(hostile.path().to_owned(), zip);
    let (rows, blobs) = (bench.store.data().blobs.len(), bench.blobs.len());
    assert_eq!(
        library.import(&run, &hostile, &cancel),
        Err(BackendError::ImportUnsafeEntry)
    );
    assert_eq!(
        (bench.store.data().blobs.len(), bench.blobs.len()),
        (rows, blobs)
    );
}

/// The files of the fixture package, so that only the font is wrong.
fn package_with(extra: &[(&str, &[u8])]) -> Vec<u8> {
    let mut files = builtin("synthetic", "invoice", &["it"]);
    files.extend(extra.iter().map(|(path, bytes)| file(path, bytes)));
    Packager.pack(&files).unwrap()
}

/// The header of a font container that starts with `magic`: what a real font
/// has, without its tables.
fn font_stub(magic: &[u8; 4]) -> Vec<u8> {
    let mut bytes = magic.to_vec();
    match magic {
        b"ttcf" => bytes.extend_from_slice(&[0, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 16]),
        b"wOFF" | b"wOF2" => {
            bytes.resize(44, 0);
            bytes[13] = 1;
        }
        _ => {
            bytes.extend_from_slice(&[0, 1, 0, 16, 0, 0, 0, 0]);
            bytes.extend_from_slice(b"OS/2");
            bytes.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 28, 0, 0, 0, 4]);
        }
    }
    bytes
}

/// Text that only starts like a font tag.
const TAGGED_TEXT: [&str; 4] = [
    "true story, written by hand\n",
    "OTTO is a name\n",
    "ttcf is a tag\n",
    "wOFF is a format\n",
];

#[test]
fn fr_tpl_03_import_takes_text_that_starts_with_a_font_tag() {
    let bench = Bench::new([Step::Pages(1)]);
    let run = bench.store.runner();
    let library = bench.library();
    let target = UserChosenPath::new(PathBuf::from("/in/package.zip"));
    let names = ["notes/a.txt", "notes/b.txt", "notes/c.txt", "notes/d.txt"];
    let extra: Vec<(&str, &[u8])> = names
        .into_iter()
        .zip(TAGGED_TEXT)
        .map(|(name, text)| (name, text.as_bytes()))
        .collect();
    let zip = package_with(&extra);
    bench
        .disk
        .0
        .lock()
        .unwrap()
        .insert(target.path().to_owned(), zip);

    let report = library
        .import(&run, &target, &CancelToken::default())
        .unwrap();

    assert_eq!(report.files, 3 + 4);
}

#[test]
fn fr_tpl_03_import_refuses_any_font_and_stores_nothing() {
    // The packager here checks nothing: the refusal is the library's own.
    let fonts: [(&str, Vec<u8>); 7] = [
        ("fonts/a.ttf", b"not a font".to_vec()),
        ("a.OTF", b"x".to_vec()),
        ("deep/er/a.ttc", b"x".to_vec()),
        ("a.woff2", b"x".to_vec()),
        ("logo.png", font_stub(&[0, 1, 0, 0])),
        ("logo.gif", font_stub(b"wOFF")),
        ("logo.jpg", font_stub(b"true")),
    ];
    for (name, bytes) in fonts {
        let bench = Bench::new([Step::Pages(1)]);
        let run = bench.store.runner();
        let library = bench.library();
        let target = UserChosenPath::new(PathBuf::from("/in/package.zip"));
        let zip = package_with(&[(name, &bytes)]);
        bench
            .disk
            .0
            .lock()
            .unwrap()
            .insert(target.path().to_owned(), zip);

        let outcome = library.import(&run, &target, &CancelToken::default());

        assert_eq!(outcome, Err(BackendError::ImportUnsafeEntry), "{name}");
        let data = bench.store.data();
        assert_eq!(
            (
                data.blobs.len(),
                data.templates.len(),
                data.versions.len(),
                bench.blobs.len()
            ),
            (0, 0, 0, 0),
            "{name}"
        );
    }
}

#[test]
fn fr_tpl_13_a_draft_cannot_take_or_promote_a_font() {
    let bench = Bench::new([Step::Pages(1)]);
    let run = bench.store.runner();
    let library = bench.library();
    let draft = bench.draft();
    let id = draft.reference.version;

    // Written through the editor.
    let stub = |magic: &[u8; 4]| String::from_utf8(font_stub(magic)).unwrap();
    for (name, text) in [
        ("fonts/a.ttf", "x".to_owned()),
        ("a.otf", "x".to_owned()),
        ("logo.png", stub(b"OTTO")),
        ("logo.gif", stub(b"true")),
    ] {
        let put = library.draft_file_put(&run, id, draft.revision, &path(name), &text);
        assert_eq!(put, Err(BackendError::ImportUnsafeEntry), "{name}");
    }

    // A font that an earlier build stored in the draft.
    let font = bench.blobs.put(b"ttcf\0\0\0\0").unwrap();
    bench.store.edit(|data| {
        let font_path = path("fonts/old.ttc");
        let row = StoredTemplateFile {
            path: font_path.clone(),
            role: TemplateFileRole::Font,
            sha256: font.sha256.clone(),
            byte_len: font.byte_len,
        };
        data.files.insert((id.0, font_path.0), row);
    });
    let revision = library
        .get(&run, draft.reference.template)
        .unwrap()
        .versions[0]
        .revision;
    let promoted = library.promote(&run, id, revision, &CancelToken::default());

    assert_eq!(promoted, Err(BackendError::ImportUnsafeEntry));
    assert_eq!(bench.store.data().versions[1].state, VersionState::Draft);
}

#[test]
fn fr_tpl_13_a_draft_with_text_that_starts_with_a_font_tag_promotes() {
    let bench = Bench::new([Step::Pages(1)]);
    let run = bench.store.runner();
    let library = bench.library();
    let draft = bench.draft();
    let id = draft.reference.version;

    let mut revision = draft.revision;
    for (index, text) in TAGGED_TEXT.into_iter().enumerate() {
        let name = path(&format!("notes/{index}.txt"));
        revision = library
            .draft_file_put(&run, id, revision, &name, text)
            .unwrap()
            .revision;
    }
    let published = library
        .promote(&run, id, revision, &CancelToken::default())
        .unwrap();

    assert_eq!(published.state, VersionState::Published);
}

#[test]
fn fr_tpl_16_legacy_catalogue_and_map() {
    let bench = Bench::new([]);
    let run = bench.store.runner();
    let library = bench.library();
    let rtf = br"{\rtf1 {\pict}}".to_vec();
    let chosen = UserChosenPath::new(PathBuf::from("/in/old.rtf"));
    bench
        .disk
        .0
        .lock()
        .unwrap()
        .insert(chosen.path().to_owned(), rtf.clone());

    let source = library
        .catalogue_legacy(&run, &chosen, LegacyKind::Template)
        .unwrap();
    assert_eq!(source.original_name, "old.rtf");
    assert_eq!(source.byte_len, rtf.len() as u64);
    assert_eq!(bench.blobs.get(&source.sha256), Ok(rtf));
    let report = library.map_legacy(&run, source.id).unwrap();
    assert_eq!(report.unmapped.len(), 1);
    assert_eq!(
        bench.contents(report.draft.version)["main.typ"],
        fake_sha256(b"mapped")
    );
    assert_eq!(
        bench.store.data().legacy[0].mapped_template,
        Some(report.draft.template)
    );

    bench
        .disk
        .0
        .lock()
        .unwrap()
        .insert(chosen.path().to_owned(), b"plain".to_vec());
    assert_eq!(
        library.catalogue_legacy(&run, &chosen, LegacyKind::Document),
        Err(BackendError::InvalidValue)
    );
}
