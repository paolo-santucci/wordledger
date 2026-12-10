use thiserror::Error;
pub use wl_domain::{AccessMode, DemoRecord, ExternalInterface, PolicyRecord};

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("ACCESS_DENIED")]
    AccessDenied,
    #[error("REVISION_CONFLICT")]
    Conflict,
    #[error("INVALID_VALUE")]
    InvalidValue,
    #[error("STORAGE_UNAVAILABLE")]
    Storage,
}
pub type Result<T> = std::result::Result<T, BackendError>;

/// Client-visible contract, independent of SQLite and process location.
/// Caller identity is never a request parameter.
pub trait Backend: Send + Sync {
    fn read_demo(&self) -> Result<DemoRecord>;
    fn increment_demo(&self, expected_revision: i64) -> Result<DemoRecord>;
}

/// Administration is not part of the external Backend contract.
///
/// Policy changes are optimistic: `expected_revision` must be the revision last
/// observed through [`PolicyAdmin::policy`]. A stale revision yields
/// `REVISION_CONFLICT` instead of a silent write, so a mode that changed away
/// and back again (ABA) cannot be overwritten by a stale caller.
pub trait PolicyAdmin {
    fn policy(&self, interface: ExternalInterface) -> Result<PolicyRecord>;
    fn set_policy(
        &self,
        interface: ExternalInterface,
        mode: AccessMode,
        expected_revision: i64,
        confirmed_increase: bool,
    ) -> Result<PolicyRecord>;
}
