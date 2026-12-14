//! What an audit row records. Its category follows from the action, so no
//! caller can choose it.

use wl_backend_api::{BackendError, OperationId};
use wl_domain::{RecordId, UtcTimestamp};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditActor {
    Gui,
    Cli,
    Mcp,
    Diagnostics,
    System,
}

impl AuditActor {
    pub fn code(self) -> &'static str {
        match self {
            Self::Gui => "gui",
            Self::Cli => "cli",
            Self::Mcp => "mcp",
            Self::Diagnostics => "diagnostics",
            Self::System => "system",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditCategory {
    Business,
    Maintenance,
}

impl AuditCategory {
    pub fn code(self) -> &'static str {
        match self {
            Self::Business => "business",
            Self::Maintenance => "maintenance",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditAction {
    DemoIncrement,
    CodeAllocate,
    DatasetCreate,
    SchemaMigrate,
    BackupSnapshot,
    BackupPublish,
    RestoreActivate,
    FixtureSeed,
    /// The allocation of a legal document number, written by the operation
    /// that takes it, beside its own row.
    NumberAllocate,
    /// A business operation, recorded under its registry code.
    Business(OperationId),
}

impl AuditAction {
    pub fn code(self) -> &'static str {
        match self {
            Self::DemoIncrement => "demo.increment",
            Self::CodeAllocate => "code.allocate",
            Self::DatasetCreate => "dataset.create",
            Self::SchemaMigrate => "schema.migrate",
            Self::BackupSnapshot => "backup.snapshot",
            Self::BackupPublish => "backup.publish",
            Self::RestoreActivate => "restore.activate",
            Self::FixtureSeed => "fixture.seed",
            Self::NumberAllocate => "number.allocate",
            Self::Business(operation) => operation.code(),
        }
    }

    /// Only the listed actions are maintenance. Anything else counts as a
    /// business write, the fail-closed side of "no write since the backup".
    pub fn category(self) -> AuditCategory {
        match self {
            Self::DatasetCreate
            | Self::SchemaMigrate
            | Self::BackupSnapshot
            | Self::BackupPublish
            | Self::RestoreActivate => AuditCategory::Maintenance,
            Self::DemoIncrement
            | Self::CodeAllocate
            | Self::NumberAllocate
            | Self::FixtureSeed
            | Self::Business(_) => AuditCategory::Business,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AuditOutcome {
    Succeeded,
    Failed,
    Refused,
}

impl AuditOutcome {
    /// How an attempt that ended in `error` is recorded: a fault while doing
    /// it failed, anything else was refused.
    pub(crate) fn of_error(error: BackendError) -> Self {
        match error {
            BackendError::DiskFull
            | BackendError::PermissionDenied
            | BackendError::Storage
            | BackendError::Cancelled
            | BackendError::PreOperationBackupFailed => Self::Failed,
            _ => Self::Refused,
        }
    }

    pub fn code(self) -> &'static str {
        match self {
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Refused => "refused",
        }
    }
}

/// Position of an audit row; it only ever grows within a dataset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct AuditSeq(pub i64);

/// The record an action applied to: identifiers only, never payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AuditSubject {
    pub kind: &'static str,
    pub id: RecordId,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditEntry {
    pub occurred_at: UtcTimestamp,
    pub actor: AuditActor,
    pub action: AuditAction,
    pub subject: Option<AuditSubject>,
    pub outcome: AuditOutcome,
    pub detail_code: Option<&'static str>,
}

impl AuditEntry {
    /// A successful action with no subject or detail.
    pub fn succeeded(occurred_at: UtcTimestamp, actor: AuditActor, action: AuditAction) -> Self {
        Self {
            occurred_at,
            actor,
            action,
            subject: None,
            outcome: AuditOutcome::Succeeded,
            detail_code: None,
        }
    }
}
