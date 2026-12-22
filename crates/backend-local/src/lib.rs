use std::path::{Path, PathBuf};
use std::sync::Arc;
use wl_application::{
    AccessGate, AuditActor, DatasetEnvironment, DatasetService, DemoService, Grant, HeldLock,
    LockKind, ProfileCatalog, ProfileLock, StagedReviews, last_verified,
};
use wl_backend_api::{
    AccessMode, ActivationReport, AddDestination, Backend, BackendError, BackupAdmin,
    BackupOverview, BackupRunReport, BackupSettingsView, BackupTrigger, CancelToken,
    CopyAsideReport, DamageReason, DatasetAdmin, DatasetState, DatasetStatus, DemoRecord,
    DestinationId, DestinationStatus, Exposure, ExternalInterface, FieldId, FormatRegion, Language,
    OperationId, PolicyAdmin, PolicyRecord, PreferenceAdmin, ProgressSink, RestoreAdmin, Result,
    StageRestore, StagedRestore, StagedRestoreId, ThemeMode, UpgradeReport, UserConfirmed,
};
use wl_domain::{Clock, UtcTimestamp};
use wl_persistence::{
    SUPPORTED_SCHEMA, SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog,
};
use wl_platform::{FileProfileLock, ProfileLayout, RandomIdSource, SystemClock};

mod artifacts;
mod backups;
mod blobs;
mod business;
mod diagnostics;
mod document_ports;
mod import_activation;
mod imports;
mod renderer;
mod restores;
mod search_index;
mod startup;
mod validator;
mod view_codec;
mod working_copy;

/// The current time from the production clock (`wl_platform::SystemClock`),
/// for adapters that must compare a typed time with now before asking the
/// backend; the backend still checks it against its own clock.
pub fn utc_now() -> UtcTimestamp {
    SystemClock.now()
}

pub use diagnostics::{
    ArchiveProtection, DiagnosticsBackend, DiagnosticsBackup, DiagnosticsRestore,
};
/// The codec of stored snapshots and journal parameters, for tests that drive
/// a use case over the same profile.
#[doc(hidden)]
pub use document_ports::JsonSnapshots;
pub use view_codec::{
    MAX_VIEW_QUERY_BYTES, StoredQuery, ViewCodecError, decode_invoice_query, decode_job_query,
    encode_invoice_query, encode_job_query,
};

/// A version-1 store (`tests/fixtures/schema/m1.sql` in WAL mode). No shipped code
/// can create one any more.
#[cfg(test)]
const M1_STORE: &[u8] = include_bytes!("../tests/fixtures/m1-store.bin");

#[cfg(test)]
mod backup_tests;
#[cfg(test)]
mod composition_tests;
#[cfg(test)]
mod diagnostics_tests;
#[cfg(test)]
mod process_tests;
#[cfg(test)]
mod recovery_audit_tests;
#[cfg(test)]
mod restore_kill_tests;
#[cfg(test)]
mod restore_tests;

/// A cheap read and write that every external interface is offered. `demo.*`
/// is hidden from MCP, so tests of what the composition does for any interface
/// (policy, store state, locks) probe through the client operations instead.
#[cfg(test)]
pub(crate) mod probe {
    use wl_backend_api::{
        ClientQuery, ClientView, CrmBackend, NewClient, PageRequest, PartyKind, Result,
    };

    /// `client.list`.
    pub(crate) fn read(backend: &dyn CrmBackend) -> Result<()> {
        backend
            .list_clients(&ClientQuery::default(), &PageRequest::default())
            .map(|_| ())
    }

    /// `client.create`, the cheapest write that MCP is offered.
    pub(crate) fn write(backend: &dyn CrmBackend) -> Result<ClientView> {
        let client = NewClient {
            kind: PartyKind::Client,
            name: "Probe client".into(),
            company: None,
            salutation: None,
            address: None,
            country: None,
            website: None,
            application_info: None,
            vat_id: None,
            tax_code: None,
            categories: Vec::new(),
            notes: None,
            locale: None,
            emails: Vec::new(),
            phones: Vec::new(),
            currency: None,
            minimum_fee: None,
            invoice_threshold: None,
            invoice_period: None,
            payment_terms_days: None,
        };
        backend.create_client(&client, None)
    }
}

#[derive(Clone, Copy)]
enum Caller {
    Gui,
    /// The development tool: the owner's authority, under its own audit actor.
    Diagnostics,
    External(ExternalInterface),
}
/// Authorization checkpoint chosen by the composed caller, never by a request.
struct CallerGate {
    caller: Caller,
    policy: PathBuf,
}
impl AccessGate for CallerGate {
    fn guarded<T>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        let Caller::External(interface) = self.caller else {
            return action(Grant {
                policy_revision: None,
            });
        };
        let (exposure, allowed) = offer(op, interface);
        if !fields.iter().all(|field| allowed.contains(field)) {
            return Err(BackendError::AccessDenied);
        }
        wl_authorization::guarded(&self.policy, interface, exposure, |policy| {
            action(Grant {
                policy_revision: Some(policy.revision),
            })
        })
    }
}

/// How `interface` offers `op`, and the fields it may write through it.
fn offer(op: OperationId, interface: ExternalInterface) -> (Exposure, &'static [FieldId]) {
    let spec = op.spec();
    match interface {
        ExternalInterface::Cli => (spec.cli, spec.cli_fields),
        ExternalInterface::Mcp => (spec.mcp, spec.mcp_fields),
    }
}
/// The clock the composition shares with every component that stamps time.
struct SharedClock(Arc<dyn Clock>);
impl Clock for SharedClock {
    fn now(&self) -> UtcTimestamp {
        self.0.now()
    }
}
/// The profile locks. They are absent only for an external caller of a profile
/// that was never opened: there is nothing to protect and nothing may be created.
struct Locks(Option<FileProfileLock>);
impl ProfileLock for Locks {
    fn acquire(&self, kind: LockKind) -> Result<HeldLock> {
        match &self.0 {
            Some(locks) => locks.acquire(kind),
            None => Ok(HeldLock::new(())),
        }
    }
}
#[derive(Clone)]
pub struct LocalBackend {
    root: PathBuf,
    caller: Caller,
    clock: Arc<dyn Clock>,
    /// The restores this process is reviewing, shared by its clones.
    reviews: Arc<StagedReviews>,
    /// A render worker other than the installed one.
    worker: Option<PathBuf>,
}
pub struct GuiBackend(LocalBackend);
impl LocalBackend {
    pub fn cli() -> Result<Self> {
        Ok(Self::external(
            wl_platform::development_data_dir()?,
            ExternalInterface::Cli,
        ))
    }
    pub fn mcp() -> Result<Self> {
        Ok(Self::external(
            wl_platform::development_data_dir()?,
            ExternalInterface::Mcp,
        ))
    }
    fn external(root: PathBuf, interface: ExternalInterface) -> Self {
        Self {
            root,
            caller: Caller::External(interface),
            clock: Arc::new(SystemClock),
            reviews: Arc::default(),
            worker: None,
        }
    }
    /// The operations `interface` is offered under the policy as it stands now.
    /// The policy is read on every call and nothing is cached; `Disabled` offers
    /// nothing, and a missing or unreadable policy fails closed with
    /// `AccessDenied`.
    pub fn offered(&self, interface: ExternalInterface) -> Result<Vec<OperationId>> {
        let mode = wl_authorization::read_policy(&self.policy_path(), interface)?.mode;
        Ok(OperationId::ALL
            .iter()
            .copied()
            .filter(|&op| offer(op, interface).0.permits(mode))
            .collect())
    }
    fn gate(&self) -> CallerGate {
        CallerGate {
            caller: self.caller,
            policy: self.policy_path(),
        }
    }
    fn policy_path(&self) -> PathBuf {
        self.root.join("access.sqlite")
    }
    fn catalog(&self) -> SqliteProfileCatalog {
        SqliteProfileCatalog::new(&self.root)
    }
    fn store(&self) -> SqliteBusinessStore {
        SqliteBusinessStore::registered(self.catalog())
    }
    fn layout(&self) -> Result<ProfileLayout> {
        ProfileLayout::open(&self.root, Arc::clone(&self.clock))
    }
    fn locks(&self) -> Result<Locks> {
        if !self.root.is_dir() {
            return Ok(Locks(None));
        }
        Ok(Locks(Some(self.layout()?.locks())))
    }
    /// Turns a refused external caller away before the profile is touched
    /// (AD-12). The gate still decides under the policy lock.
    fn precheck(&self, op: OperationId) -> Result<()> {
        match self.caller {
            Caller::Gui | Caller::Diagnostics => Ok(()),
            Caller::External(interface) => {
                let (exposure, _) = offer(op, interface);
                wl_authorization::precheck(&self.policy_path(), interface, exposure)
            }
        }
    }
    /// The demo use cases, composed for a caller that may run `op`.
    fn demo(&self, op: OperationId) -> Result<DemoService<SqliteBusinessStore, Locks, CallerGate>> {
        self.precheck(op)?;
        Ok(DemoService::new(
            self.store(),
            self.locks()?,
            self.gate(),
            Box::new(SharedClock(Arc::clone(&self.clock))),
            self.actor(),
        ))
    }
    fn actor(&self) -> AuditActor {
        match self.caller {
            Caller::Gui => AuditActor::Gui,
            Caller::Diagnostics => AuditActor::Diagnostics,
            Caller::External(ExternalInterface::Cli) => AuditActor::Cli,
            Caller::External(ExternalInterface::Mcp) => AuditActor::Mcp,
        }
    }
    pub fn check_read_access(&self) -> Result<()> {
        self.gate()
            .guarded(OperationId::SessionCheck, &[], |_| Ok(()))
    }
}
impl Backend for LocalBackend {
    fn read_demo(&self) -> Result<DemoRecord> {
        self.demo(OperationId::DemoRead)?.read()
    }
    fn increment_demo(&self, expected: i64) -> Result<DemoRecord> {
        self.demo(OperationId::DemoIncrement)?.increment(expected)
    }
}
impl LocalBackend {
    fn environment(&self, layout: ProfileLayout) -> DatasetEnvironment {
        DatasetEnvironment {
            layout: Box::new(layout),
            clock: Box::new(SharedClock(Arc::clone(&self.clock))),
            ids: Box::new(RandomIdSource),
            actor: self.actor(),
            app_version: env!("CARGO_PKG_VERSION").to_owned(),
            supported_schema: SUPPORTED_SCHEMA,
        }
    }
}
impl GuiBackend {
    /// Opens the profile whatever state its business data is in: only an
    /// unusable profile directory or policy store fails. No dataset is created
    /// or migrated here.
    pub fn open() -> Result<Self> {
        Self::initialize(&wl_platform::development_data_dir()?, Arc::new(SystemClock))
    }

    /// Test-fixture composition constructor. Resolves the isolated development
    /// profile selected by `profile` and initializes its policy store. This is
    /// a test-only composition root, not part of the production external Backend
    /// contract; GUI binaries remain the only production policy administrators.
    pub fn open_profile(profile: &str) -> Result<Self> {
        Self::initialize(
            &wl_platform::development_profile_dir(profile)?,
            Arc::new(SystemClock),
        )
    }

    fn initialize(root: &Path, clock: Arc<dyn Clock>) -> Result<Self> {
        let backend = LocalBackend {
            root: root.to_path_buf(),
            caller: Caller::Gui,
            clock,
            reviews: Arc::default(),
            worker: None,
        };
        let layout = backend.layout()?;
        wl_authorization::initialize(&backend.policy_path())?;
        startup::clean_up(&layout, &backend.catalog(), backend.clock.now());
        startup::recover_issues(&backend);
        startup::recover_file_operations(&backend);
        business::recover_interrupted_timer(&backend);
        Ok(Self(backend))
    }

    /// Composition for tests: renders with `program` instead of the installed
    /// worker. No request can name it.
    #[doc(hidden)]
    pub fn with_render_worker(mut self, program: PathBuf) -> Self {
        self.0.worker = Some(program);
        self
    }

    /// Composition for tests: reads the time from `clock` instead of the
    /// system. No request can name it.
    #[doc(hidden)]
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.0.clock = clock;
        self
    }

    fn datasets(
        &self,
    ) -> Result<DatasetService<SqliteDatasetFiles, SqliteProfileCatalog, FileProfileLock>> {
        let layout = self.0.layout()?;
        let locks = layout.locks();
        Ok(DatasetService::new(
            SqliteDatasetFiles,
            self.0.catalog(),
            locks,
            self.0.environment(layout),
        ))
    }
}
impl DatasetAdmin for GuiBackend {
    fn dataset_status(&self) -> Result<DatasetStatus> {
        let mut status = self.datasets()?.status()?;
        // An unreadable registry has no records to tell from.
        if !matches!(
            status.state,
            DatasetState::Damaged(DamageReason::RegistryDamaged) | DatasetState::Inaccessible(_)
        ) {
            status.last_verified_backup = last_verified(&self.0.catalog())?;
        }
        Ok(status)
    }
    fn create_dataset(&self, confirmed: UserConfirmed) -> Result<DatasetStatus> {
        self.datasets()?.create(confirmed)
    }
    /// The choice between adoption and in-place upgrade is only a route: each
    /// use case re-inspects inside its own locks and refuses the other case.
    fn upgrade_dataset(
        &self,
        confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<UpgradeReport> {
        let datasets = self.datasets()?;
        match datasets.status()?.state {
            DatasetState::UpgradeRequired {
                legacy_layout: true,
                ..
            } => datasets.adopt_legacy(confirmed, progress, cancel),
            _ => datasets
                .with_archive(Box::new(self.0.backups()?))
                .upgrade(confirmed, progress, cancel),
        }
    }
    fn copy_aside_damaged(&self, progress: &dyn ProgressSink) -> Result<CopyAsideReport> {
        self.datasets()?.copy_aside_damaged(progress)
    }
}
impl PreferenceAdmin for GuiBackend {
    /// A damaged registry cannot tell the choice: the default language is used.
    fn language(&self) -> Result<Language> {
        match self.0.catalog().language() {
            Err(BackendError::DatasetDamaged) => Ok(Language::default()),
            language => language,
        }
    }
    fn set_language(&self, language: Language) -> Result<()> {
        let _held = self.0.locks()?.acquire(LockKind::MaintenanceExclusive)?;
        self.0.catalog().set_language(language)
    }
    /// A damaged registry cannot tell the choice: the default region is used.
    fn format_region(&self) -> Result<FormatRegion> {
        match self.0.catalog().format_region() {
            Err(BackendError::DatasetDamaged) => Ok(FormatRegion::default()),
            region => region,
        }
    }
    fn set_format_region(&self, region: FormatRegion) -> Result<()> {
        let _held = self.0.locks()?.acquire(LockKind::MaintenanceExclusive)?;
        self.0.catalog().set_format_region(region)
    }
    fn theme(&self) -> Result<ThemeMode> {
        self.0.catalog().theme()
    }
    fn set_theme(&self, theme: ThemeMode) -> Result<()> {
        let _held = self.0.locks()?.acquire(LockKind::MaintenanceExclusive)?;
        self.0.catalog().set_theme(theme)
    }
}
impl BackupAdmin for GuiBackend {
    fn backup_overview(&self) -> Result<BackupOverview> {
        self.0.backups()?.backup_overview()
    }
    fn add_destination(&self, request: AddDestination) -> Result<DestinationStatus> {
        self.0.backups()?.add_destination(request)
    }
    fn remove_destination(&self, id: DestinationId, expected_revision: i64) -> Result<()> {
        self.0.backups()?.remove_destination(id, expected_revision)
    }
    fn generate_identity(
        &self,
        save_to: PathBuf,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        self.0
            .backups()?
            .generate_identity(save_to, expected_revision)
    }
    fn set_recipient(
        &self,
        recipient: String,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        self.0
            .backups()?
            .set_recipient(recipient, expected_revision)
    }
    fn set_plaintext(
        &self,
        acknowledged: UserConfirmed,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        self.0
            .backups()?
            .set_plaintext(acknowledged, expected_revision)
    }
    fn set_schedule(
        &self,
        interval_hours: u16,
        expected_revision: i64,
    ) -> Result<BackupSettingsView> {
        self.0
            .backups()?
            .set_schedule(interval_hours, expected_revision)
    }
    fn defer_onboarding(&self) -> Result<BackupSettingsView> {
        self.0.backups()?.defer_onboarding()
    }
    fn run_backup(
        &self,
        trigger: BackupTrigger,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<BackupRunReport> {
        self.0.run_backup(trigger, progress, cancel)
    }
}
/// A staged restore belongs to the backend that staged it: keep that one alive
/// through the review.
impl RestoreAdmin for GuiBackend {
    fn stage_restore(
        &self,
        request: StageRestore,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<StagedRestore> {
        self.0.restores()?.stage_restore(request, progress, cancel)
    }
    fn activate_restore(
        &self,
        staged: StagedRestoreId,
        confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
    ) -> Result<ActivationReport> {
        self.0
            .restores()?
            .activate_restore(staged, confirmed, progress)
    }
    fn discard_staged(&self, staged: StagedRestoreId) -> Result<()> {
        self.0.restores()?.discard_staged(staged)
    }
}
impl Backend for GuiBackend {
    fn read_demo(&self) -> Result<DemoRecord> {
        self.0.read_demo()
    }
    fn increment_demo(&self, expected: i64) -> Result<DemoRecord> {
        self.0.increment_demo(expected)
    }
}
impl PolicyAdmin for GuiBackend {
    fn policy(&self, i: ExternalInterface) -> Result<PolicyRecord> {
        wl_authorization::read_policy(&self.0.policy_path(), i)
    }
    fn set_policy(
        &self,
        i: ExternalInterface,
        m: AccessMode,
        expected_revision: i64,
        confirmed: bool,
    ) -> Result<PolicyRecord> {
        wl_authorization::set_policy(
            &self.0.policy_path(),
            i,
            m,
            expected_revision,
            confirmed,
            self.0.clock.now(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(
        gui: &GuiBackend,
        i: ExternalInterface,
        m: AccessMode,
        confirmed: bool,
    ) -> Result<PolicyRecord> {
        let revision = gui.policy(i)?.revision;
        gui.set_policy(i, m, revision, confirmed)
    }

    fn gui(root: &Path) -> GuiBackend {
        GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap()
    }

    #[test]
    fn independent_policies_and_revocation() {
        let d = tempfile::tempdir().unwrap();
        let gui = gui(d.path());
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        let cli = LocalBackend::external(d.path().into(), ExternalInterface::Cli);
        let mcp = LocalBackend::external(d.path().into(), ExternalInterface::Mcp);
        use AccessMode::*;
        use ExternalInterface::*;
        for cm in [Disabled, ReadOnly, ReadWrite] {
            for mm in [Disabled, ReadOnly, ReadWrite] {
                set(&gui, Cli, cm, true).unwrap();
                set(&gui, Mcp, mm, true).unwrap();
                for (b, mode) in [(&cli, cm), (&mcp, mm)] {
                    assert_eq!(probe::read(b).is_ok(), mode != Disabled);
                    assert_eq!(probe::write(b).is_ok(), mode == ReadWrite);
                }
            }
        }
        let old = gui.read_demo().unwrap().revision;
        set(&gui, Mcp, Disabled, false).unwrap();
        assert!(matches!(
            probe::write(&mcp),
            Err(BackendError::AccessDenied)
        ));
        assert!(matches!(
            gui.set_policy(Mcp, ReadWrite, gui.policy(Mcp).unwrap().revision, false),
            Err(BackendError::AccessDenied)
        ));
        gui.increment_demo(old).unwrap();
        assert!(matches!(
            gui.increment_demo(old),
            Err(BackendError::Conflict)
        ));
    }

    #[test]
    fn missing_policy_denied_without_creation() {
        let d = tempfile::tempdir().unwrap();
        let cli = LocalBackend::external(d.path().into(), ExternalInterface::Cli);
        assert!(matches!(cli.read_demo(), Err(BackendError::AccessDenied)));
        assert!(!d.path().join("access.sqlite").exists());
    }

    #[test]
    fn revision_is_monotonic_and_noop_is_idempotent() {
        let d = tempfile::tempdir().unwrap();
        let gui = gui(d.path());
        use AccessMode::*;
        use ExternalInterface::*;
        let created = gui.policy(Cli).unwrap();
        assert_eq!(created.mode, Disabled);
        let enabled = gui
            .set_policy(Cli, ReadOnly, created.revision, true)
            .unwrap();
        assert_eq!(enabled.revision, created.revision + 1);
        assert_eq!(enabled.mode, ReadOnly);
        let noop = gui
            .set_policy(Cli, ReadOnly, enabled.revision, false)
            .unwrap();
        assert_eq!(
            noop.revision, enabled.revision,
            "no-op must not bump the revision"
        );
    }

    #[test]
    fn stale_revision_is_rejected_across_aba_change() {
        let d = tempfile::tempdir().unwrap();
        let gui = gui(d.path());
        use AccessMode::*;
        use ExternalInterface::*;
        let first = set(&gui, Cli, ReadOnly, true).unwrap();
        let stale = first.revision;
        // Change away and back: the mode is ReadOnly again, but the revision moved on.
        set(&gui, Cli, Disabled, false).unwrap();
        let back = set(&gui, Cli, ReadOnly, true).unwrap();
        assert_eq!(back.mode, ReadOnly);
        assert_ne!(back.revision, stale);
        assert!(matches!(
            gui.set_policy(Cli, ReadOnly, stale, false),
            Err(BackendError::Conflict)
        ));
    }
}

/// AD-12: an external caller that the policy refuses touches nothing.
#[cfg(test)]
mod precheck_tests {
    use super::*;

    /// Every entry below `root` with its permissions, size and modification time.
    fn listing(root: &Path) -> Vec<String> {
        let metadata = std::fs::symlink_metadata(root).unwrap();
        let mut entries = vec![format!(
            "{} {:?} {} {:?}",
            root.display(),
            metadata.permissions(),
            metadata.len(),
            metadata.modified().unwrap()
        )];
        if metadata.is_dir() {
            for child in std::fs::read_dir(root).unwrap() {
                entries.extend(listing(&child.unwrap().path()));
            }
        }
        entries.sort();
        entries
    }

    fn assert_denied_untouched(root: &Path, watched: &Path) {
        let before = listing(watched);
        for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
            let caller = LocalBackend::external(root.into(), interface);
            assert_eq!(caller.read_demo(), Err(BackendError::AccessDenied));
            assert_eq!(caller.increment_demo(0), Err(BackendError::AccessDenied));
            assert_eq!(caller.check_read_access(), Err(BackendError::AccessDenied));
        }
        assert_eq!(listing(watched), before);
    }

    #[test]
    fn an_absent_profile_is_denied_and_nothing_is_created() {
        let d = tempfile::tempdir().unwrap();
        assert_denied_untouched(&d.path().join("absent"), d.path());
        assert_denied_untouched(d.path(), d.path());
    }

    #[test]
    fn a_disabled_caller_is_denied_before_any_lock() {
        let d = tempfile::tempdir().unwrap();
        GuiBackend::initialize(d.path(), Arc::new(SystemClock)).unwrap();
        let locks = ProfileLayout::open(d.path(), Arc::new(SystemClock))
            .unwrap()
            .locks();
        let _maintenance = locks.acquire(LockKind::MaintenanceExclusive).unwrap();

        assert_denied_untouched(d.path(), d.path());
    }
}

#[cfg(test)]
mod gate_tests {
    use super::*;
    use wl_backend_api::{FieldId, OperationId};

    fn gate(root: &Path, caller: Caller) -> CallerGate {
        CallerGate {
            caller,
            policy: root.join("access.sqlite"),
        }
    }

    fn granted(root: &Path, mode: AccessMode) {
        let gui = GuiBackend::initialize(root, Arc::new(SystemClock)).unwrap();
        for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
            gui.set_policy(interface, mode, 0, true).unwrap();
        }
    }

    /// The grant the action ran under, or the denial; a denied action never runs.
    fn run(gate: &CallerGate, op: OperationId, fields: &[FieldId]) -> Result<Grant> {
        let mut ran = None;
        let outcome = gate.guarded(op, fields, |grant| {
            ran = Some(grant);
            Ok(grant)
        });
        assert_eq!(ran, outcome.as_ref().ok().copied());
        outcome
    }

    const CLI: Caller = Caller::External(ExternalInterface::Cli);
    const MCP: Caller = Caller::External(ExternalInterface::Mcp);

    #[test]
    fn an_unexposed_operation_is_denied_in_every_mode() {
        let d = tempfile::tempdir().unwrap();
        granted(d.path(), AccessMode::ReadWrite);

        let outcome = run(&gate(d.path(), MCP), OperationId::ClientArchive, &[]);

        assert_eq!(outcome, Err(BackendError::AccessDenied));
        assert!(run(&gate(d.path(), CLI), OperationId::ClientArchive, &[]).is_ok());
    }

    #[test]
    fn an_insufficient_mode_is_denied() {
        let d = tempfile::tempdir().unwrap();
        granted(d.path(), AccessMode::ReadOnly);
        let cli = gate(d.path(), CLI);

        let outcome = run(&cli, OperationId::DemoIncrement, &[]);

        assert_eq!(outcome, Err(BackendError::AccessDenied));
        assert!(run(&cli, OperationId::DemoRead, &[]).is_ok());
    }

    #[test]
    fn a_field_outside_the_interface_allowlist_is_denied() {
        let d = tempfile::tempdir().unwrap();
        granted(d.path(), AccessMode::ReadWrite);
        let mcp = gate(d.path(), MCP);
        let mixed = [FieldId::ClientName, FieldId::ClientCurrency];

        let outcome = run(&mcp, OperationId::ClientUpdate, &mixed);

        assert_eq!(outcome, Err(BackendError::AccessDenied));
        assert!(run(&mcp, OperationId::ClientUpdate, &[FieldId::ClientName]).is_ok());
        assert!(run(&gate(d.path(), CLI), OperationId::ClientUpdate, &mixed).is_ok());
    }

    #[test]
    fn the_grant_names_the_policy_revision_of_an_external_caller() {
        let d = tempfile::tempdir().unwrap();
        granted(d.path(), AccessMode::ReadOnly);

        let grant = run(&gate(d.path(), CLI), OperationId::SessionCheck, &[]).unwrap();

        assert_eq!(grant.policy_revision, Some(1));
    }

    #[test]
    fn the_owner_and_diagnostics_need_no_policy() {
        let d = tempfile::tempdir().unwrap();
        for caller in [Caller::Gui, Caller::Diagnostics] {
            let grant = run(&gate(d.path(), caller), OperationId::WorkflowSet, &[]).unwrap();

            assert_eq!(grant.policy_revision, None);
        }
    }
}

#[cfg(test)]
mod guard_tests {
    use super::*;
    use std::time::Duration;
    use wl_authorization::{guarded, initialize, read_policy, set_policy};

    fn store(dir: &Path) -> std::path::PathBuf {
        let path = dir.join("access.sqlite");
        initialize(&path).unwrap();
        // Start from ReadWrite so a later downgrade can be attempted without a confirmation.
        let revision = read_policy(&path, ExternalInterface::Cli).unwrap().revision;
        set_policy(
            &path,
            ExternalInterface::Cli,
            AccessMode::ReadWrite,
            revision,
            true,
            SystemClock.now(),
        )
        .unwrap();
        path
    }

    #[test]
    fn guard_blocks_policy_change_until_action_finishes() {
        let d = tempfile::tempdir().unwrap();
        let path = store(d.path());

        let (entered_tx, entered_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let guard_path = path.clone();
        let guard = std::thread::spawn(move || {
            guarded(&guard_path, ExternalInterface::Cli, Exposure::Read, |_| {
                entered_tx.send(()).unwrap();
                release_rx.recv().unwrap();
                Ok(())
            })
        });
        entered_rx.recv().unwrap();

        // The guard holds a SHARED rollback-journal lock; the exclusive writer must wait.
        let revision = read_policy(&path, ExternalInterface::Cli).unwrap().revision;
        let (done_tx, done_rx) = std::sync::mpsc::channel();
        let write_path = path.clone();
        let writer = std::thread::spawn(move || {
            let result = set_policy(
                &write_path,
                ExternalInterface::Cli,
                AccessMode::ReadOnly,
                revision,
                false,
                SystemClock.now(),
            );
            done_tx.send(result).unwrap();
        });
        assert!(done_rx.recv_timeout(Duration::from_millis(150)).is_err());

        release_tx.send(()).unwrap();
        guard.join().unwrap().unwrap();
        let result = done_rx
            .recv_timeout(Duration::from_secs(5))
            .expect("writer should proceed after the guard drops");
        result.unwrap();
        writer.join().unwrap();
        assert_eq!(
            read_policy(&path, ExternalInterface::Cli).unwrap().mode,
            AccessMode::ReadOnly
        );
    }

    #[test]
    fn guard_releases_lock_when_action_fails() {
        let d = tempfile::tempdir().unwrap();
        let path = store(d.path());
        let failed = guarded(&path, ExternalInterface::Cli, Exposure::Read, |_| {
            Err::<(), _>(BackendError::Storage)
        });
        assert!(matches!(failed, Err(BackendError::Storage)));
        let revision = read_policy(&path, ExternalInterface::Cli).unwrap().revision;
        set_policy(
            &path,
            ExternalInterface::Cli,
            AccessMode::ReadOnly,
            revision,
            false,
            SystemClock.now(),
        )
        .unwrap();
    }

    #[test]
    fn downgrade_takes_effect_for_subsequent_operations() {
        let d = tempfile::tempdir().unwrap();
        let path = store(d.path());
        guarded(&path, ExternalInterface::Cli, Exposure::Write, |_| Ok(())).unwrap();
        let revision = read_policy(&path, ExternalInterface::Cli).unwrap().revision;
        set_policy(
            &path,
            ExternalInterface::Cli,
            AccessMode::ReadOnly,
            revision,
            false,
            SystemClock.now(),
        )
        .unwrap();
        assert!(matches!(
            guarded(&path, ExternalInterface::Cli, Exposure::Write, |_| Ok::<
                (),
                BackendError,
            >(
                ()
            )),
            Err(BackendError::AccessDenied)
        ));
        assert!(guarded(&path, ExternalInterface::Cli, Exposure::Read, |_| Ok(())).is_ok());
    }

    #[test]
    fn incompatible_or_corrupt_store_fails_closed() {
        let d = tempfile::tempdir().unwrap();

        // A business store is WAL-mode and shares user_version=1; it must not be
        // accepted as an authorization store, and external access must be denied.
        let business = d.path().join("business.sqlite");
        std::fs::write(&business, M1_STORE).unwrap();
        assert!(matches!(
            initialize(&business),
            Err(BackendError::AccessDenied)
        ));
        assert!(matches!(
            guarded(
                &business,
                ExternalInterface::Cli,
                Exposure::Read,
                |_| Ok(())
            ),
            Err(BackendError::AccessDenied)
        ));

        // Garbage bytes must be denied without being recreated.
        let garbage = d.path().join("garbage.sqlite");
        std::fs::write(&garbage, b"not a database").unwrap();
        assert!(matches!(
            initialize(&garbage),
            Err(BackendError::AccessDenied)
        ));
        assert_eq!(std::fs::read(&garbage).unwrap(), b"not a database");
    }
}
