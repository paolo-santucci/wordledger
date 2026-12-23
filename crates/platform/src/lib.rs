mod blob_fs;
mod desktop;
mod layout;
mod legacy;
mod lock;
mod managed_fs;
mod owner_only;
mod partial;
mod path_policy;
mod sources;

use std::{env, path::PathBuf};
use wl_backend_api::{BackendError, Result};

pub use blob_fs::{StagedBlob, stage_blob};
pub use desktop::{Desktop, NativeShell, Shell};
pub use layout::ProfileLayout;
pub use lock::FileProfileLock;
pub use managed_fs::{ManagedRoot, PlatformFilesystem};
pub use partial::remove_partial_copy;
pub use path_policy::FilesystemPathPolicy;
pub use sources::{RandomIdSource, SystemClock};

#[cfg(test)]
mod desktop_tests;
#[cfg(test)]
mod legacy_tests;
#[cfg(test)]
mod managed_fs_tests;
#[cfg(test)]
mod path_policy_tests;
#[cfg(test)]
mod profile_tests;

pub const DEVELOPMENT_PROFILE_ENV: &str = "WORDLEDGER_DEV_PROFILE";

/// Deliberately separate from any eventual production data.
pub fn development_data_dir() -> Result<PathBuf> {
    match env::var(DEVELOPMENT_PROFILE_ENV) {
        Ok(profile) => development_profile_dir(&profile),
        Err(env::VarError::NotPresent) => default_data_dir(),
        Err(env::VarError::NotUnicode(_)) => Err(BackendError::InvalidValue),
    }
}

/// A named synthetic profile stays within the application data directory.
pub fn development_profile_dir(profile: &str) -> Result<PathBuf> {
    if profile.is_empty()
        || profile.len() > 64
        || !profile
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    {
        return Err(BackendError::InvalidValue);
    }
    // The prefix also prevents reserved Windows device names (such as `con`).
    Ok(default_data_dir()?
        .join("profiles")
        .join(format!("dev-{profile}")))
}

fn default_data_dir() -> Result<PathBuf> {
    let current = directories::ProjectDirs::from("io", "WordLedger", "WordLedgerDev")
        .map(|p| p.data_local_dir().to_path_buf())
        .ok_or(BackendError::Storage)?;
    // The product was called WordLegger until 23 December 2026: its data
    // follows the new name, once, without replacing anything.
    if let Some(former) = legacy::former_data_dir() {
        legacy::adopt(&former, &current);
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_cannot_select_an_arbitrary_path() {
        for invalid in ["", "../other", "foo/bar", r"foo\bar", r"C:\foo", "a."] {
            assert!(matches!(
                development_profile_dir(invalid),
                Err(BackendError::InvalidValue)
            ));
        }
        assert!(
            development_profile_dir("con")
                .unwrap()
                .ends_with("profiles/dev-con")
        );
    }
}
