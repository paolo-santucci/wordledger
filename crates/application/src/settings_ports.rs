//! The business settings of a dataset.

use wl_backend_api::Result;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredSettings {
    pub workflow_mode: String,
    pub default_currency: String,
    pub revision: i64,
}

pub trait SettingsTx {
    fn business_settings(&mut self) -> Result<StoredSettings>;
    /// Writes the whole row, whose revision the caller has advanced.
    fn update_business_settings(&mut self, settings: &StoredSettings) -> Result<()>;
}
