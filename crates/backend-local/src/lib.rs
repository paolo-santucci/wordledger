use std::path::{Path, PathBuf};
use wl_application::DemoService;
use wl_backend_api::{
    AccessMode, Backend, BackendError, DemoRecord, ExternalInterface, PolicyAdmin, PolicyRecord,
    Result,
};
use wl_domain::Capability;

#[cfg(test)]
mod process_tests;

#[derive(Clone, Copy)]
enum Caller {
    Gui,
    External(ExternalInterface),
}
#[derive(Clone)]
pub struct LocalBackend {
    root: PathBuf,
    caller: Caller,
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
        }
    }
    fn invoke<T>(
        &self,
        capability: Capability,
        action: impl FnOnce(DemoService) -> Result<T>,
    ) -> Result<T> {
        let service = DemoService::new(self.root.join("business.sqlite"));
        match self.caller {
            Caller::Gui => action(service),
            Caller::External(interface) => wl_authorization::guarded(
                &self.root.join("access.sqlite"),
                interface,
                capability,
                |_| action(service),
            ),
        }
    }
    pub fn check_read_access(&self) -> Result<()> {
        self.invoke(Capability::Read, |_| Ok(()))
    }
}
impl Backend for LocalBackend {
    fn read_demo(&self) -> Result<DemoRecord> {
        self.invoke(Capability::Read, |service| service.read())
    }
    fn increment_demo(&self, expected: i64) -> Result<DemoRecord> {
        self.invoke(Capability::Write, |service| service.increment(expected))
    }
}
impl GuiBackend {
    pub fn open() -> Result<Self> {
        Self::initialize(&wl_platform::development_data_dir()?)
    }

    /// Test-fixture composition constructor. Resolves the isolated development
    /// profile selected by `profile` and initializes its policy and business
    /// stores. This is a test-only composition root, not part of the production
    /// external Backend contract; GUI binaries remain the only production policy
    /// administrators.
    pub fn open_profile(profile: &str) -> Result<Self> {
        Self::initialize(&wl_platform::development_profile_dir(profile)?)
    }

    fn initialize(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root).map_err(|_| BackendError::Storage)?;
        wl_authorization::initialize(&root.join("access.sqlite"))?;
        wl_persistence::initialize(&root.join("business.sqlite"))?;
        Ok(Self(LocalBackend {
            root: root.to_path_buf(),
            caller: Caller::Gui,
        }))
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
        wl_authorization::read_policy(&self.0.root.join("access.sqlite"), i)
    }
    fn set_policy(
        &self,
        i: ExternalInterface,
        m: AccessMode,
        expected_revision: i64,
        confirmed: bool,
    ) -> Result<PolicyRecord> {
        wl_authorization::set_policy(
            &self.0.root.join("access.sqlite"),
            i,
            m,
            expected_revision,
            confirmed,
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

    #[test]
    fn independent_policies_and_revocation() {
        let d = tempfile::tempdir().unwrap();
        let gui = GuiBackend::initialize(d.path()).unwrap();
        let cli = LocalBackend::external(d.path().into(), ExternalInterface::Cli);
        let mcp = LocalBackend::external(d.path().into(), ExternalInterface::Mcp);
        use AccessMode::*;
        use ExternalInterface::*;
        for cm in [Disabled, ReadOnly, ReadWrite] {
            for mm in [Disabled, ReadOnly, ReadWrite] {
                set(&gui, Cli, cm, true).unwrap();
                set(&gui, Mcp, mm, true).unwrap();
                for (b, mode) in [(&cli, cm), (&mcp, mm)] {
                    assert_eq!(b.read_demo().is_ok(), mode != Disabled);
                    let revision = gui.read_demo().unwrap().revision;
                    assert_eq!(b.increment_demo(revision).is_ok(), mode == ReadWrite);
                }
            }
        }
        let old = gui.read_demo().unwrap().revision;
        set(&gui, Mcp, Disabled, false).unwrap();
        assert!(matches!(
            mcp.increment_demo(old),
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
        let gui = GuiBackend::initialize(d.path()).unwrap();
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
        let gui = GuiBackend::initialize(d.path()).unwrap();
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
            guarded(
                &guard_path,
                ExternalInterface::Cli,
                Capability::Read,
                |_| {
                    entered_tx.send(()).unwrap();
                    release_rx.recv().unwrap();
                    Ok(())
                },
            )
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
        let failed = guarded(&path, ExternalInterface::Cli, Capability::Read, |_| {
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
        )
        .unwrap();
    }

    #[test]
    fn downgrade_takes_effect_for_subsequent_operations() {
        let d = tempfile::tempdir().unwrap();
        let path = store(d.path());
        guarded(&path, ExternalInterface::Cli, Capability::Write, |_| Ok(())).unwrap();
        let revision = read_policy(&path, ExternalInterface::Cli).unwrap().revision;
        set_policy(
            &path,
            ExternalInterface::Cli,
            AccessMode::ReadOnly,
            revision,
            false,
        )
        .unwrap();
        assert!(matches!(
            guarded(&path, ExternalInterface::Cli, Capability::Write, |_| Ok::<
                (),
                BackendError,
            >(
                ()
            )),
            Err(BackendError::AccessDenied)
        ));
        assert!(guarded(&path, ExternalInterface::Cli, Capability::Read, |_| Ok(())).is_ok());
    }

    #[test]
    fn incompatible_or_corrupt_store_fails_closed() {
        let d = tempfile::tempdir().unwrap();

        // A business store is WAL-mode and shares user_version=1; it must not be
        // accepted as an authorization store, and external access must be denied.
        let business = d.path().join("business.sqlite");
        wl_persistence::initialize(&business).unwrap();
        assert!(matches!(
            initialize(&business),
            Err(BackendError::AccessDenied)
        ));
        assert!(matches!(
            guarded(&business, ExternalInterface::Cli, Capability::Read, |_| Ok(
                ()
            )),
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
