//! Contracts for dataset administration and interface preferences.
//!
//! These traits are implemented only by the owner-facing compositions (GUI and
//! diagnostics), never by the external CLI and MCP backend.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::{Deserialize, Serialize};
use wl_domain::{RecordId, UtcTimestamp};

use crate::Result;

/// Proof that the owner confirmed an operation. Only a GUI confirmation dialog
/// or an explicit diagnostics flag may build it, never the CLI or MCP adapter.
#[derive(Debug, Clone, Copy)]
pub struct UserConfirmed(());

impl UserConfirmed {
    pub fn by_owner() -> Self {
        Self(())
    }
}

/// Receives the stage a long operation has entered.
pub trait ProgressSink: Send + Sync {
    fn stage(&self, stage: OperationStage);
}

/// Cooperative cancellation request, shared between clones.
///
/// It is honoured only before the commit boundary: until migration or activation
/// starts, and in a backup until the final link of each copy. Later stages
/// ignore it and complete.
#[derive(Debug, Clone, Default)]
pub struct CancelToken(Arc<AtomicBool>);

impl CancelToken {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::SeqCst);
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::SeqCst)
    }
}

/// Opaque identifier of a backup destination.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct DestinationId(pub RecordId);

/// Opaque identifier of one backup run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
pub struct BackupRunId(pub RecordId);

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationStage {
    WaitingForLock,
    PreOperationBackup,
    Snapshotting,
    CheckingIntegrity,
    Exporting,
    Packaging,
    VerifyingArchive,
    Encrypting,
    Publishing(DestinationId),
    VerifyingCopy(DestinationId),
    Pruning(DestinationId),
    Decrypting,
    Extracting,
    VerifyingStaged,
    CopyingAside,
    Migrating,
    Activating,
}

pub trait DatasetAdmin {
    fn dataset_status(&self) -> Result<DatasetStatus>;

    /// Allowed when the dataset is `NotInitialized`, or `Damaged` (never
    /// `RegistryDamaged`) after it has been copied aside.
    fn create_dataset(&self, confirmed: UserConfirmed) -> Result<DatasetStatus>;

    fn upgrade_dataset(
        &self,
        confirmed: UserConfirmed,
        progress: &dyn ProgressSink,
        cancel: &CancelToken,
    ) -> Result<UpgradeReport>;

    fn copy_aside_damaged(&self, progress: &dyn ProgressSink) -> Result<CopyAsideReport>;
}

/// The colour theme of the interface (FR-34, FR-35).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    /// Follows the operating system.
    #[default]
    System,
    Light,
    Dark,
}

impl ThemeMode {
    /// The code stored in the profile registry.
    pub const fn code(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

/// Preferences stay readable when the business store is damaged.
pub trait PreferenceAdmin {
    fn language(&self) -> Result<Language>;
    fn set_language(&self, language: Language) -> Result<()>;
    /// The regional number and date format, apart from the language, the client
    /// document locale, the currency and the OS time zone, which is never stored.
    fn format_region(&self) -> Result<FormatRegion>;
    fn set_format_region(&self, region: FormatRegion) -> Result<()>;
    /// Unset, unknown or unreadable: `Ok(ThemeMode::System)`.
    fn theme(&self) -> Result<ThemeMode>;
    fn set_theme(&self, theme: ThemeMode) -> Result<()>;
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DatasetStatus {
    pub state: DatasetState,
    pub supported_schema: u32,
    pub app_version: String,
    pub synthetic: bool,
    pub last_verified_backup: Option<UtcTimestamp>,
    pub pre_upgrade_backup: Option<ProtectionInfo>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DatasetState {
    NotInitialized,
    Ready { schema: u32 },
    UpgradeRequired { found: u32, legacy_layout: bool },
    TooNew { found: u32 },
    Foreign,
    Damaged(DamageReason),
    Inaccessible(AccessProblem),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum DamageReason {
    Missing,
    Truncated,
    NotSqlite,
    NotWal,
    ChecksumMismatch,
    IntegrityFailed,
    RegistryDamaged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum AccessProblem {
    PermissionDenied,
    DiskFull,
    Busy,
    Io,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Language {
    #[default]
    #[serde(alias = "it")]
    It,
    #[serde(alias = "en")]
    En,
}

/// The regional number and date format of the profile.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormatRegion {
    #[default]
    It,
    EnGb,
    EnUs,
}

impl FormatRegion {
    /// The code stored in the profile registry.
    pub const fn code(self) -> &'static str {
        match self {
            Self::It => "it",
            Self::EnGb => "en_gb",
            Self::EnUs => "en_us",
        }
    }

    pub fn from_code(code: &str) -> Option<Self> {
        match code {
            "it" => Some(Self::It),
            "en_gb" => Some(Self::EnGb),
            "en_us" => Some(Self::EnUs),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ProtectionInfo {
    pub created_at: UtcTimestamp,
    pub location_display: String,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct UpgradeReport {
    pub from: u32,
    pub to: u32,
    pub pre_operation: PreOperationBackup,
}

/// What protects the data before a migration or restore.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub enum PreOperationBackup {
    Archive(BackupRunId),
    ProtectionSnapshot(ProtectionInfo),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CopyAsideReport {
    pub location_display: String,
    pub files: u32,
    pub bytes: u64,
}

#[cfg(test)]
mod tests {
    use super::ThemeMode;

    const MODES: [(ThemeMode, &str); 3] = [
        (ThemeMode::System, "system"),
        (ThemeMode::Light, "light"),
        (ThemeMode::Dark, "dark"),
    ];

    #[test]
    fn fr_34_theme_codes_round_trip() {
        for (mode, code) in MODES {
            assert_eq!(mode.code(), code);
            assert_eq!(ThemeMode::from_code(code), Some(mode));
            let json = format!("\"{code}\"");
            assert_eq!(serde_json::to_string(&mode).unwrap(), json);
            assert_eq!(serde_json::from_str::<ThemeMode>(&json).unwrap(), mode);
        }
    }

    #[test]
    fn fr_35_unknown_theme_codes_are_refused() {
        let long = "d".repeat(10_000);
        for code in [
            "sepia",
            "",
            "DARK",
            " dark",
            "dark\0",
            "high-contrast",
            &long,
        ] {
            assert_eq!(ThemeMode::from_code(code), None);
            let json = serde_json::to_string(code).unwrap();
            assert!(serde_json::from_str::<ThemeMode>(&json).is_err());
        }
    }

    #[test]
    fn fr_35_the_default_theme_follows_the_system() {
        assert_eq!(ThemeMode::default(), ThemeMode::System);
    }
}
