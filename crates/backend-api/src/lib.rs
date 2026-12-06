pub use wl_domain::{AccessMode, DemoRecord, ExternalInterface};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum BackendError {
    #[error("ACCESS_DENIED")] AccessDenied,
    #[error("REVISION_CONFLICT")] Conflict,
    #[error("INVALID_VALUE")] InvalidValue,
    #[error("STORAGE_UNAVAILABLE")] Storage,
}
pub type Result<T> = std::result::Result<T, BackendError>;

/// Client-visible contract, independent of SQLite and process location.
/// Caller identity is never a request parameter.
pub trait Backend: Send + Sync {
    fn read_demo(&self) -> Result<DemoRecord>;
    fn increment_demo(&self, expected_revision: i64) -> Result<DemoRecord>;
}

/// Administration is not part of the external Backend contract.
pub trait PolicyAdmin {
    fn policy(&self, interface: ExternalInterface) -> Result<AccessMode>;
    fn set_policy(&self, interface: ExternalInterface, mode: AccessMode,
        expected: AccessMode, confirmed_increase: bool) -> Result<()>;
}
