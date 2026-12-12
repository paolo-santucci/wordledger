//! Startup screen to what is drawn: heading, read-only rows and ordered
//! actions (safe default first). All text comes from the catalogs.

use wl_backend_api::{AccessProblem, BackendError, DamageReason, DatasetState, OperationStage};

use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::startup::{Action, Screen, Startup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewState {
    Checking,
    CreateDataset,
    Creating,
    CopyingAside,
    UpgradeRequired,
    BackingUp,
    Upgrading,
    NewerSchema,
    UpgradeFailedConfirmed,
    UpgradeFailedUnconfirmed,
    BackupBlocked,
    Damaged,
    CannotAccess,
}

#[derive(Debug)]
pub struct Row {
    pub label: &'static str,
    pub value: String,
    /// Holds a file location, which diagnostics leave out.
    private: bool,
}

#[derive(Debug)]
pub struct ViewModel {
    pub state: ViewState,
    pub heading: &'static str,
    pub notes: Vec<&'static str>,
    pub rows: Vec<Row>,
    /// Named stage of a running job; there is never a percentage.
    pub progress: Option<&'static str>,
    pub actions: Vec<Action>,
    /// An action that is offered but not yet available.
    pub disabled: Option<Action>,
}

/// `None` when the main window, the only one with business data, is shown.
pub fn view(startup: &Startup, texts: &'static Catalog) -> Option<ViewModel> {
    let mut model = ViewModel {
        state: ViewState::Checking,
        heading: texts.tr("startup.checking.heading"),
        notes: Vec::new(),
        rows: Vec::new(),
        progress: None,
        actions: Vec::new(),
        disabled: None,
    };
    match startup.screen() {
        Screen::Ready => return None,
        Screen::Checking => {}
        // CANON GAP: no canon view confirms the creation of a new dataset.
        Screen::NotInitialized { failure } => {
            model.state = ViewState::CreateDataset;
            model.heading = texts.tr("startup.create.heading");
            model.notes = vec![texts.tr("startup.create.note")];
            let none = texts.tr("startup.create.not_created").to_owned();
            model.row(texts.tr("startup.create.row.dataset"), none);
            if let Some(failure) = failure {
                model.reason(texts, failure.message(texts));
            }
            model.actions = vec![Action::Close, Action::CreateDataset, Action::RestoreBackup];
        }
        Screen::CopyingAside { .. } => {
            model.state = ViewState::CopyingAside;
            model.heading = texts.tr("startup.copying_aside.heading");
            model.progress = Some(texts.tr("stage.copying_aside"));
            if startup.wait_explained() {
                model.notes = vec![texts.tr("startup.copying_aside.wait")];
            }
        }
        Screen::Creating => {
            model.state = ViewState::Creating;
            model.heading = texts.tr("startup.creating.heading");
            model.progress = Some(model.heading);
            if startup.wait_explained() {
                model.notes = vec![texts.tr("startup.creating.wait")];
            }
        }
        Screen::UpgradeRequired => {
            model.state = ViewState::UpgradeRequired;
            model.heading = texts.tr("startup.upgrade_required.heading");
            model.notes = vec![texts.tr("startup.upgrade_required.note")];
            model.versions(startup, texts);
            model.actions = vec![Action::Close, Action::Upgrade];
        }
        Screen::BackingUp { stage } => {
            model.state = ViewState::BackingUp;
            model.heading = texts.tr("startup.backing_up.heading");
            model.progress = Some(stage_text(stage, texts));
            model.versions(startup, texts);
            model.actions = vec![Action::CancelAndClose];
        }
        Screen::Upgrading { stage } => {
            model.state = ViewState::Upgrading;
            model.heading = texts.tr("startup.upgrading.heading");
            model.progress = Some(stage_text(stage, texts));
            if startup.wait_explained() {
                model.notes = vec![texts.tr("startup.upgrading.wait")];
            }
            model.versions(startup, texts);
        }
        Screen::BackupBlocked { unchanged, failure } => {
            backup_blocked(&mut model, *unchanged, failure.message(texts), texts);
        }
        Screen::UpgradeFailed {
            rollback_confirmed,
            stage,
            failure,
        } => {
            upgrade_failed(&mut model, *rollback_confirmed, texts);
            model.versions(startup, texts);
            model.row(
                texts.tr("startup.row.failed_stage"),
                stage_text(stage, texts).to_owned(),
            );
            model.reason(texts, failure.message(texts));
            model.pre_upgrade_backup(startup, texts);
            model.recovery_rows(startup, texts);
        }
        Screen::Blocked { state } => blocked(&mut model, startup, *state, texts),
        Screen::Unavailable { failure } => {
            cannot_access(&mut model, texts);
            model.versions(startup, texts);
            model.reason(texts, failure.message(texts));
        }
    }
    Some(model)
}

/// Only a confirmed rollback may say the data is unchanged and offer a retry.
fn upgrade_failed(model: &mut ViewModel, rollback_confirmed: bool, texts: &'static Catalog) {
    model.heading = texts.tr("startup.upgrade_failed.heading");
    if rollback_confirmed {
        model.state = ViewState::UpgradeFailedConfirmed;
        model.notes = vec![texts.tr("startup.upgrade_failed.confirmed")];
        model.actions = vec![Action::Close, Action::RetryUpgrade, Action::CopyDiagnostics];
    } else {
        model.state = ViewState::UpgradeFailedUnconfirmed;
        model.notes = vec![texts.tr("startup.upgrade_failed.unconfirmed")];
        model.actions = vec![
            Action::Close,
            Action::RestoreBackup,
            Action::CopyDiagnostics,
        ];
    }
}

/// V126 for a schema upgrade.
fn backup_blocked(model: &mut ViewModel, unchanged: bool, reason: &str, texts: &'static Catalog) {
    let confirmed = |context: &'static str| {
        texts.tr(if unchanged {
            context
        } else {
            "startup.blocked_backup.not_confirmed"
        })
    };
    model.state = ViewState::BackupBlocked;
    model.heading = texts.tr("startup.blocked_backup.heading");
    for (label, value) in [
        (
            "startup.blocked_backup.operation",
            texts.tr("startup.blocked_backup.schema_upgrade").to_owned(),
        ),
        (
            "startup.blocked_backup.dataset",
            confirmed("startup.blocked_backup.present").to_owned(),
        ),
        (
            "startup.blocked_backup.backup",
            texts.tr_args("startup.blocked_backup.failed", &[("reason", reason)]),
        ),
        (
            "startup.blocked_backup.activation",
            texts.tr("startup.blocked_backup.blocked").to_owned(),
        ),
        (
            "startup.blocked_backup.source",
            confirmed("startup.blocked_backup.unchanged").to_owned(),
        ),
    ] {
        model.row(texts.tr(label), value);
    }
    model.actions = vec![
        Action::Close,
        Action::ChooseDestination,
        Action::RetryBackup,
    ];
}

/// A newer, foreign, damaged or inaccessible dataset.
fn blocked(model: &mut ViewModel, startup: &Startup, state: DatasetState, texts: &'static Catalog) {
    let reason = match state {
        DatasetState::TooNew { .. } => {
            model.state = ViewState::NewerSchema;
            model.heading = texts.tr("startup.newer.heading");
            model.notes = vec![texts.tr("startup.newer.note")];
            model.actions = vec![Action::Close, Action::CopyDiagnostics];
            None
        }
        DatasetState::Inaccessible(problem) => {
            cannot_access(model, texts);
            Some(access_reason(problem, texts))
        }
        state => {
            model.state = ViewState::Damaged;
            model.heading = texts.tr("startup.unopenable.heading");
            damaged_actions(model, startup, state, texts);
            Some(damage_reason(state, texts))
        }
    };
    model.versions(startup, texts);
    if let Some(reason) = reason {
        model.reason(texts, reason);
    }
    if model.state == ViewState::Damaged {
        let verified = startup
            .status()
            .and_then(|status| status.last_verified_backup)
            .map_or_else(|| not_available(texts), |at| at.to_rfc3339());
        model.row(texts.tr("startup.row.last_verified_backup"), verified);
        model.pre_upgrade_backup(startup, texts);
        model.recovery_rows(startup, texts);
    }
}

/// CANON GAP: V139 lacks Copy aside, Show manual recovery and Create new
/// dataset (OQ-27).
fn damaged_actions(
    model: &mut ViewModel,
    startup: &Startup,
    state: DatasetState,
    texts: &'static Catalog,
) {
    let (note, actions) = match state {
        DatasetState::Damaged(DamageReason::RegistryDamaged) => (
            "startup.registry.note",
            vec![Action::Close, Action::CopyAside, Action::ShowRecovery],
        ),
        DatasetState::Damaged(_) => (
            "startup.damaged.note",
            vec![
                Action::Close,
                Action::RestoreBackup,
                Action::CopyAside,
                Action::ShowRecovery,
                Action::CreateDataset,
                Action::CopyDiagnostics,
            ],
        ),
        // The backend neither copies nor replaces a foreign database.
        _ => (
            "startup.damaged.note",
            vec![Action::Close, Action::CopyDiagnostics],
        ),
    };
    model.notes = vec![texts.tr(note)];
    if actions.contains(&Action::CreateDataset) && startup.copied().is_none() {
        model.disabled = Some(Action::CreateDataset);
        model
            .notes
            .push(texts.tr("startup.damaged.create_needs_copy"));
    }
    model.actions = actions;
}

fn cannot_access(model: &mut ViewModel, texts: &'static Catalog) {
    model.state = ViewState::CannotAccess;
    model.heading = texts.tr("startup.unopenable.heading");
    model.notes = vec![texts.tr("startup.inaccessible.note")];
    model.actions = vec![Action::Close, Action::Retry, Action::CopyDiagnostics];
}

fn access_reason(problem: AccessProblem, texts: &'static Catalog) -> &'static str {
    let error = match problem {
        AccessProblem::PermissionDenied => BackendError::PermissionDenied,
        AccessProblem::DiskFull => BackendError::DiskFull,
        AccessProblem::Busy => BackendError::Busy,
        AccessProblem::Io => BackendError::Storage,
    };
    Failure::from(error).message(texts)
}

fn damage_reason(state: DatasetState, texts: &'static Catalog) -> &'static str {
    texts.tr(match state {
        DatasetState::Damaged(DamageReason::Missing) => "damage.missing",
        DatasetState::Damaged(DamageReason::Truncated) => "damage.truncated",
        DatasetState::Damaged(DamageReason::NotSqlite) => "damage.not_sqlite",
        DatasetState::Damaged(DamageReason::NotWal) => "damage.not_wal",
        DatasetState::Damaged(DamageReason::ChecksumMismatch) => {
            return Failure::from(BackendError::SchemaChecksumMismatch).message(texts);
        }
        DatasetState::Damaged(DamageReason::IntegrityFailed) => "damage.integrity_failed",
        DatasetState::Damaged(DamageReason::RegistryDamaged) => "damage.registry_damaged",
        _ => "damage.foreign",
    })
}

pub fn stage_text(stage: &OperationStage, texts: &'static Catalog) -> &'static str {
    texts.tr(match stage {
        OperationStage::WaitingForLock => "stage.waiting_for_lock",
        OperationStage::PreOperationBackup => "stage.pre_operation_backup",
        OperationStage::Snapshotting => "stage.snapshotting",
        OperationStage::CheckingIntegrity => "stage.checking_integrity",
        OperationStage::Migrating => "stage.migrating",
        OperationStage::Activating => "stage.activating",
        OperationStage::Exporting => "stage.exporting",
        OperationStage::Packaging => "stage.packaging",
        OperationStage::VerifyingArchive => "stage.verifying_archive",
        OperationStage::Encrypting => "stage.encrypting",
        OperationStage::Publishing(_) => "stage.publishing",
        OperationStage::VerifyingCopy(_) => "stage.verifying_copy",
        OperationStage::Pruning(_) => "stage.pruning",
        OperationStage::Decrypting => "stage.decrypting",
        OperationStage::Extracting => "stage.extracting",
        OperationStage::VerifyingStaged => "stage.verifying_staged",
        OperationStage::CopyingAside => "stage.copying_aside",
    })
}

pub fn action_label(action: Action, texts: &'static Catalog) -> &'static str {
    texts.tr(match action {
        Action::Close => "action.close",
        Action::CreateDataset => "action.create_dataset",
        Action::Upgrade => "action.upgrade",
        Action::CancelAndClose => "action.cancel_and_close",
        Action::RetryUpgrade => "action.retry_upgrade",
        Action::RetryBackup => "action.retry_backup",
        Action::Retry => "action.retry",
        Action::CopyDiagnostics => "action.copy_diagnostics",
        Action::RestoreBackup => "action.restore_backup",
        Action::CopyAside => "action.copy_aside",
        Action::ShowRecovery => "action.show_recovery",
        Action::ChooseDestination => "action.choose_destination",
    })
}

fn not_available(texts: &'static Catalog) -> String {
    texts.tr("startup.not_available").to_owned()
}

impl ViewModel {
    /// Where the damaged files were copied, or why that did not happen.
    fn recovery_rows(&mut self, startup: &Startup, texts: &'static Catalog) {
        if let Some(problem) = startup.problem() {
            let reason = problem.message(texts).to_owned();
            self.row(texts.tr("startup.row.recovery_failed"), reason);
        }
        let Some(report) = startup.copied() else {
            return;
        };
        self.rows.push(Row {
            label: texts.tr("startup.row.copy_location"),
            value: report.location_display.clone(),
            private: true,
        });
        let (files, bytes) = (report.files.to_string(), report.bytes.to_string());
        let size = [("files", files.as_str()), ("bytes", bytes.as_str())];
        self.row(
            texts.tr("startup.row.copy"),
            texts.tr_args("startup.copy.size", &size),
        );
    }

    fn row(&mut self, label: &'static str, value: String) {
        self.rows.push(Row {
            label,
            value,
            private: false,
        });
    }

    fn reason(&mut self, texts: &'static Catalog, reason: &str) {
        self.row(texts.tr("startup.row.reason"), reason.to_owned());
    }

    fn versions(&mut self, startup: &Startup, texts: &'static Catalog) {
        let status = startup.status();
        let found = status.and_then(|status| match status.state {
            DatasetState::UpgradeRequired { found, .. } | DatasetState::TooNew { found } => {
                Some(found)
            }
            DatasetState::Ready { schema } => Some(schema),
            _ => None,
        });
        let text =
            |version: Option<u32>| version.map_or_else(|| not_available(texts), |v| v.to_string());
        self.row(texts.tr("startup.row.schema"), text(found));
        self.row(
            texts.tr("startup.row.supported_schema"),
            text(status.map(|status| status.supported_schema)),
        );
        let app = status.map_or(env!("CARGO_PKG_VERSION"), |status| &status.app_version);
        self.row(texts.tr("startup.row.app_version"), app.to_owned());
    }

    fn pre_upgrade_backup(&mut self, startup: &Startup, texts: &'static Catalog) {
        let value = startup
            .status()
            .and_then(|status| status.pre_upgrade_backup.as_ref())
            .map_or_else(
                || not_available(texts),
                |info| {
                    format!(
                        "{} ({})",
                        info.location_display,
                        info.created_at.to_rfc3339()
                    )
                },
            );
        self.rows.push(Row {
            label: texts.tr("startup.row.pre_upgrade_backup"),
            value,
            private: true,
        });
    }

    /// Text safe to paste in a report: no business data and no file locations,
    /// which carry the account name.
    pub fn diagnostics(&self) -> String {
        let rows = self
            .rows
            .iter()
            .filter(|row| !row.private)
            .map(|row| format!("\n{}: {}", row.label, row.value));
        format!("WordLegger\n{}{}", self.heading, rows.collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::catalog;
    use crate::startup::Completion;
    use crate::startup::tests::{LEGACY, loaded, status};
    use std::collections::HashSet;
    use wl_backend_api::{Language, ProtectionInfo};

    const DAMAGE: [DamageReason; 7] = [
        DamageReason::Missing,
        DamageReason::Truncated,
        DamageReason::NotSqlite,
        DamageReason::NotWal,
        DamageReason::ChecksumMismatch,
        DamageReason::IntegrityFailed,
        DamageReason::RegistryDamaged,
    ];

    fn english() -> &'static Catalog {
        catalog(Language::En)
    }

    fn shown(startup: &Startup) -> ViewModel {
        view(startup, english()).expect("a startup screen")
    }

    fn after_failed_upgrade(error: BackendError, after: DatasetState) -> Startup {
        let mut startup = loaded(LEGACY);
        startup.begin(Action::Upgrade);
        startup.completed(
            startup.generation(),
            Completion {
                status: Ok(status(after)),
                error: Some(error.into()),
            },
        );
        startup
    }

    #[test]
    fn each_dataset_state_shows_its_screen_with_the_safe_action_first() {
        use Action::{
            Close, CopyAside, CopyDiagnostics, CreateDataset, RestoreBackup, Retry, ShowRecovery,
            Upgrade,
        };
        let cases = [
            (
                DatasetState::NotInitialized,
                ViewState::CreateDataset,
                vec![Close, CreateDataset, RestoreBackup],
            ),
            (LEGACY, ViewState::UpgradeRequired, vec![Close, Upgrade]),
            (
                DatasetState::TooNew { found: 4 },
                ViewState::NewerSchema,
                vec![Close, CopyDiagnostics],
            ),
            (
                DatasetState::Foreign,
                ViewState::Damaged,
                vec![Close, CopyDiagnostics],
            ),
            (
                DatasetState::Damaged(DamageReason::Truncated),
                ViewState::Damaged,
                vec![
                    Close,
                    RestoreBackup,
                    CopyAside,
                    ShowRecovery,
                    CreateDataset,
                    CopyDiagnostics,
                ],
            ),
            (
                DatasetState::Damaged(DamageReason::RegistryDamaged),
                ViewState::Damaged,
                vec![Close, CopyAside, ShowRecovery],
            ),
            (
                DatasetState::Inaccessible(AccessProblem::Busy),
                ViewState::CannotAccess,
                vec![Close, Retry, CopyDiagnostics],
            ),
        ];
        for (dataset, state, actions) in cases {
            let model = shown(&loaded(dataset));
            assert_eq!(
                (model.state, model.actions),
                (state, actions),
                "{dataset:?}"
            );
        }
        assert!(view(&loaded(DatasetState::Ready { schema: 3 }), english()).is_none());
    }

    #[test]
    fn a_newer_schema_shows_both_versions_and_offers_no_restore() {
        let model = shown(&loaded(DatasetState::TooNew { found: 4 }));
        let values: Vec<&str> = model.rows.iter().map(|row| row.value.as_str()).collect();
        assert_eq!(values, ["4", "3", "0.0.0-test"]);
        for action in model.actions {
            assert!(!action_label(action, english()).contains("Restore"));
        }
    }

    #[test]
    fn every_damage_reason_has_a_distinct_bilingual_text() {
        for texts in [Language::It, Language::En].map(catalog) {
            let reasons: HashSet<String> = DAMAGE
                .into_iter()
                .map(DatasetState::Damaged)
                .chain([DatasetState::Foreign])
                .map(|state| {
                    let model = view(&loaded(state), texts).expect("a startup screen");
                    model.rows.into_iter().map(|row| row.value).collect()
                })
                .collect();
            assert_eq!(reasons.len(), DAMAGE.len() + 1);
        }
    }

    #[test]
    fn upgrade_failures_claim_unchanged_data_only_when_confirmed() {
        let confirmed = shown(&after_failed_upgrade(BackendError::DiskFull, LEGACY));
        assert_eq!(confirmed.state, ViewState::UpgradeFailedConfirmed);
        assert_eq!(
            confirmed.actions,
            [Action::Close, Action::RetryUpgrade, Action::CopyDiagnostics]
        );
        assert!(confirmed.notes[0].contains("has not been changed"));

        let unconfirmed = shown(&after_failed_upgrade(
            BackendError::Storage,
            DatasetState::Damaged(DamageReason::IntegrityFailed),
        ));
        assert_eq!(unconfirmed.state, ViewState::UpgradeFailedUnconfirmed);
        assert_eq!(
            unconfirmed.actions,
            [
                Action::Close,
                Action::RestoreBackup,
                Action::CopyDiagnostics
            ]
        );
        assert!(
            !unconfirmed
                .notes
                .iter()
                .any(|n| n.contains("not been changed"))
        );
    }

    #[test]
    fn a_failed_backup_shows_the_blocked_view() {
        let model = shown(&after_failed_upgrade(
            BackendError::PreOperationBackupFailed,
            LEGACY,
        ));
        assert_eq!(model.state, ViewState::BackupBlocked);
        assert_eq!(
            model.actions,
            [
                Action::Close,
                Action::ChooseDestination,
                Action::RetryBackup
            ]
        );
        assert_eq!(
            model.rows.last().map(|row| row.value.as_str()),
            Some("Unchanged")
        );
    }

    #[test]
    fn running_jobs_name_their_stage_and_offer_only_what_is_safe() {
        let mut startup = loaded(LEGACY);
        startup.begin(Action::Upgrade);
        startup.progress(startup.generation(), OperationStage::Snapshotting);
        let backing_up = shown(&startup);
        assert_eq!(backing_up.state, ViewState::BackingUp);
        assert_eq!(backing_up.actions, [Action::CancelAndClose]);
        assert!(backing_up.progress.is_some());

        startup.progress(startup.generation(), OperationStage::Migrating);
        startup.close_requested();
        let upgrading = shown(&startup);
        assert_eq!(upgrading.state, ViewState::Upgrading);
        assert!(upgrading.actions.is_empty());
        assert!(upgrading.notes.iter().any(|n| n.contains("Wait for it")));
    }

    #[test]
    fn creating_over_damage_is_disabled_until_a_copy_aside_succeeds() {
        let mut startup = loaded(DatasetState::Damaged(DamageReason::Truncated));
        assert_eq!(shown(&startup).disabled, Some(Action::CreateDataset));

        startup.begin(Action::CopyAside);
        assert_eq!(shown(&startup).state, ViewState::CopyingAside);
        assert!(shown(&startup).actions.is_empty());
        startup.copied_aside(startup.generation(), Err(BackendError::DiskFull.into()));
        assert_eq!(shown(&startup).disabled, Some(Action::CreateDataset));

        startup.begin(Action::CopyAside);
        let report = wl_backend_api::CopyAsideReport {
            location_display: "/home/synthetic/quarantine/x".to_owned(),
            files: 3,
            bytes: 4096,
        };
        startup.copied_aside(startup.generation(), Ok(report));
        let model = shown(&startup);
        assert_eq!(model.disabled, None);
        assert!(
            model
                .rows
                .iter()
                .any(|row| row.value.contains("quarantine"))
        );
        assert!(!model.diagnostics().contains("/home/synthetic"));
    }

    #[test]
    fn diagnostics_leave_out_the_backup_location() {
        let mut startup = Startup::new();
        let mut damaged = status(DatasetState::Damaged(DamageReason::Truncated));
        damaged.pre_upgrade_backup = Some(ProtectionInfo {
            created_at: String::from("2025-01-01T00:00:00.000Z")
                .try_into()
                .expect("a fixed timestamp"),
            location_display: "/home/synthetic/protection/x".to_owned(),
            verified: true,
        });
        startup.loaded(startup.generation(), Ok(damaged));
        let model = shown(&startup);
        assert!(
            model
                .rows
                .iter()
                .any(|row| row.value.contains("/home/synthetic"))
        );
        let text = model.diagnostics();
        assert!(text.contains(model.heading));
        assert!(!text.contains("/home/synthetic"));
    }

    #[test]
    fn every_screen_text_is_resolved_in_both_languages() {
        let blocked = after_failed_upgrade(BackendError::PreOperationBackupFailed, LEGACY);
        for texts in [Language::It, Language::En].map(catalog) {
            let model = view(&blocked, texts).expect("a startup screen");
            let shown: Vec<&str> = std::iter::once(model.heading)
                .chain(model.rows.iter().flat_map(|row| [row.label, &row.value]))
                .collect();
            assert!(shown.iter().all(|text| !text.contains('{')), "{shown:?}");
        }
    }
}
