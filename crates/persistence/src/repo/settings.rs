//! Not implemented yet: every method answers `Unsupported`.

use wl_application::{SettingsTx, StoredSettings};
use wl_backend_api::{BackendError, Result};

use crate::SqliteBusinessTx;

impl SettingsTx for SqliteBusinessTx<'_> {
    fn business_settings(&mut self) -> Result<StoredSettings> {
        Err(BackendError::Unsupported)
    }

    fn update_business_settings(&mut self, _settings: &StoredSettings) -> Result<()> {
        Err(BackendError::Unsupported)
    }
}
