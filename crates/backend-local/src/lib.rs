use std::path::{Path, PathBuf};
use wl_application::DemoService;
use wl_backend_api::{AccessMode, Backend, BackendError, DemoRecord, ExternalInterface, PolicyAdmin, Result};
use wl_domain::Capability;

#[derive(Clone, Copy)]
enum Caller { Gui, External(ExternalInterface) }
#[derive(Clone)]
pub struct LocalBackend { root: PathBuf, caller: Caller }
pub struct GuiBackend(LocalBackend);
impl LocalBackend {
    pub fn cli() -> Result<Self> { Ok(Self::external(wl_platform::development_data_dir()?, ExternalInterface::Cli)) }
    pub fn mcp() -> Result<Self> { Ok(Self::external(wl_platform::development_data_dir()?, ExternalInterface::Mcp)) }
    fn external(root: PathBuf, interface: ExternalInterface) -> Self { Self { root, caller: Caller::External(interface) } }
    fn invoke<T>(&self, capability: Capability, action: impl FnOnce(DemoService) -> Result<T>) -> Result<T> {
        let service = DemoService::new(self.root.join("business.sqlite"));
        match self.caller {
            Caller::Gui => action(service),
            Caller::External(interface) => wl_authorization::guarded(&self.root.join("access.sqlite"), interface, capability, |_| action(service)),
        }
    }
    pub fn check_read_access(&self) -> Result<()> { self.invoke(Capability::Read, |_| Ok(())) }
}
impl Backend for LocalBackend {
    fn read_demo(&self) -> Result<DemoRecord> { self.invoke(Capability::Read, |service| service.read()) }
    fn increment_demo(&self, expected: i64) -> Result<DemoRecord> {
        self.invoke(Capability::Write, |service| service.increment(expected))
    }
}
impl GuiBackend {
    pub fn open() -> Result<Self> { Self::initialize(&wl_platform::development_data_dir()?) }
    fn initialize(root: &Path) -> Result<Self> {
        std::fs::create_dir_all(root).map_err(|_| BackendError::Storage)?;
        wl_authorization::initialize(&root.join("access.sqlite"))?;
        wl_persistence::initialize(&root.join("business.sqlite"))?;
        Ok(Self(LocalBackend { root: root.to_path_buf(), caller: Caller::Gui }))
    }
}
impl Backend for GuiBackend {
    fn read_demo(&self) -> Result<DemoRecord> { self.0.read_demo() }
    fn increment_demo(&self, expected: i64) -> Result<DemoRecord> { self.0.increment_demo(expected) }
}
impl PolicyAdmin for GuiBackend {
    fn policy(&self, i: ExternalInterface) -> Result<AccessMode> {
        wl_authorization::read_policy(&self.0.root.join("access.sqlite"), i)
    }
    fn set_policy(&self, i: ExternalInterface, m: AccessMode, expected: AccessMode, confirmed: bool) -> Result<()> {
        wl_authorization::set_policy(&self.0.root.join("access.sqlite"), i, m, expected, confirmed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
                gui.set_policy(Cli, cm, gui.policy(Cli).unwrap(), true).unwrap();
                gui.set_policy(Mcp, mm, gui.policy(Mcp).unwrap(), true).unwrap();
                for (b, mode) in [(&cli, cm), (&mcp, mm)] {
                    assert_eq!(b.read_demo().is_ok(), mode != Disabled);
                    let revision = gui.read_demo().unwrap().revision;
                    assert_eq!(b.increment_demo(revision).is_ok(), mode == ReadWrite);
                }
            }
        }
        let old = gui.read_demo().unwrap().revision;
        gui.set_policy(Mcp, Disabled, ReadWrite, false).unwrap();
        assert!(matches!(mcp.increment_demo(old), Err(BackendError::AccessDenied)));
        assert!(matches!(gui.set_policy(Mcp, ReadWrite, Disabled, false), Err(BackendError::AccessDenied)));
        gui.increment_demo(old).unwrap();
        assert!(matches!(gui.increment_demo(old), Err(BackendError::Conflict)));
    }
    #[test]
    fn missing_policy_denied_without_creation() {
        let d = tempfile::tempdir().unwrap();
        let cli = LocalBackend::external(d.path().into(), ExternalInterface::Cli);
        assert!(matches!(cli.read_demo(), Err(BackendError::AccessDenied)));
        assert!(!d.path().join("access.sqlite").exists());
    }
}
