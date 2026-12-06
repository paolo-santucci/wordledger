use std::path::PathBuf;
use wl_backend_api::{BackendError, Result};

/// Deliberately separate from any eventual production data.
pub fn development_data_dir() -> Result<PathBuf> {
    directories::ProjectDirs::from("io", "WordLegger", "WordLeggerDev")
        .map(|p| p.data_local_dir().to_path_buf())
        .ok_or(BackendError::Storage)
}
