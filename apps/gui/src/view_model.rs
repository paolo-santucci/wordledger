//! Startup screen to what is drawn: heading, read-only rows and ordered
//! actions (safe default first). Strings stay inline until the catalogs exist.

use wl_backend_api::{AccessProblem, BackendError, DamageReason, DatasetState, OperationStage};

use crate::messages::Failure;
use crate::startup::{Action, Screen, Startup};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ViewState {
    Checking,
    CreateDataset,
    Creating,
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
}

/// `None` when the main window, the only one with business data, is shown.
pub fn view(startup: &Startup, english: bool) -> Option<ViewModel> {
    let tr = |italian, in_english| pick(english, italian, in_english);
    let mut model = ViewModel {
        state: ViewState::Checking,
        heading: tr("Avvio in corso…", "Starting…"),
        notes: Vec::new(),
        rows: Vec::new(),
        progress: None,
        actions: Vec::new(),
    };
    match startup.screen() {
        Screen::Ready => return None,
        Screen::Checking => {}
        // CANON GAP: no canon view confirms the creation of a new dataset.
        Screen::NotInitialized { failure } => {
            model.state = ViewState::CreateDataset;
            model.heading = tr("Crea un nuovo archivio dati", "Create a new dataset");
            model.notes = vec![tr(
                "In questo profilo non esiste ancora un archivio dati. Nulla viene creato finché non confermi.",
                "This profile has no dataset yet. Nothing is created until you confirm.",
            )];
            let none = tr("Non ancora creato", "Not created yet").to_owned();
            model.row(tr("Archivio dati", "Dataset"), none);
            if let Some(failure) = failure {
                model.reason(english, failure.message(english));
            }
            model.actions = vec![Action::Close, Action::CreateDataset];
        }
        Screen::Creating => {
            model.state = ViewState::Creating;
            model.heading = tr("Creazione dell'archivio dati…", "Creating the dataset…");
            model.progress = Some(model.heading);
            if startup.wait_explained() {
                model.notes = vec![tr(
                    "La creazione è in corso. Attendi il completamento prima di chiudere WordLegger.",
                    "The dataset is being created. Wait for it to finish before closing WordLegger.",
                )];
            }
        }
        Screen::UpgradeRequired => {
            model.state = ViewState::UpgradeRequired;
            model.heading = tr(
                "È necessario aggiornare il database",
                "Database upgrade required",
            );
            model.notes = vec![tr(
                "WordLegger creerà e verificherà prima un backup. Dopo l'aggiornamento, le versioni precedenti non potranno usare questo database.",
                "WordLegger will first create and verify a backup. After the upgrade, earlier versions cannot use this database.",
            )];
            model.versions(startup, english);
            model.actions = vec![Action::Close, Action::Upgrade];
        }
        Screen::BackingUp { stage } => {
            model.state = ViewState::BackingUp;
            model.heading = tr(
                "Creazione e verifica del backup in corso…",
                "Creating and verifying the backup…",
            );
            model.progress = Some(stage_text(stage, english));
            model.versions(startup, english);
            model.actions = vec![Action::CancelAndClose];
        }
        Screen::Upgrading { stage } => {
            model.state = ViewState::Upgrading;
            model.heading = tr(
                "Aggiornamento del database in corso…",
                "Upgrading the database…",
            );
            model.progress = Some(stage_text(stage, english));
            if startup.wait_explained() {
                model.notes = vec![tr(
                    "L'aggiornamento è in corso. Attendi il completamento prima di chiudere WordLegger.",
                    "The upgrade is being applied. Wait for it to finish before closing WordLegger.",
                )];
            }
            model.versions(startup, english);
        }
        Screen::BackupBlocked { unchanged, failure } => {
            backup_blocked(&mut model, *unchanged, failure.message(english), english);
        }
        Screen::UpgradeFailed {
            rollback_confirmed,
            stage,
            failure,
        } => {
            upgrade_failed(&mut model, *rollback_confirmed, english);
            model.versions(startup, english);
            model.row(
                tr("Fase non riuscita", "Failed stage"),
                stage_text(stage, english).to_owned(),
            );
            model.reason(english, failure.message(english));
            model.pre_upgrade_backup(startup, english);
        }
        Screen::Blocked { state } => blocked(&mut model, startup, *state, english),
        Screen::Unavailable { failure } => {
            cannot_access(&mut model, english);
            model.versions(startup, english);
            model.reason(english, failure.message(english));
        }
    }
    Some(model)
}

/// Only a confirmed rollback may say the data is unchanged and offer a retry.
fn upgrade_failed(model: &mut ViewModel, rollback_confirmed: bool, english: bool) {
    let tr = |italian, in_english| pick(english, italian, in_english);
    model.heading = tr("Aggiornamento non riuscito", "Upgrade failed");
    if rollback_confirmed {
        model.state = ViewState::UpgradeFailedConfirmed;
        model.notes = vec![tr(
            "Aggiornamento non riuscito. I tuoi dati non sono stati modificati.",
            "The upgrade failed. Your data has not been changed.",
        )];
        model.actions = vec![Action::Close, Action::RetryUpgrade, Action::CopyDiagnostics];
    } else {
        // CANON GAP: "Restore a backup" (V70) has no screen yet.
        model.state = ViewState::UpgradeFailedUnconfirmed;
        model.notes = vec![tr(
            "Aggiornamento non riuscito e non è stato possibile verificare lo stato del database. Ripristina il backup verificato.",
            "The upgrade failed and the database state could not be confirmed. Restore the verified backup.",
        )];
        model.actions = vec![Action::Close, Action::CopyDiagnostics];
    }
}

/// V126 for a schema upgrade. CANON GAP: "Choose backup destination" (V124)
/// has no screen yet.
fn backup_blocked(model: &mut ViewModel, unchanged: bool, reason: &str, english: bool) {
    let tr = |italian, in_english| pick(english, italian, in_english);
    let not_confirmed = tr("Non confermato", "Not confirmed");
    let confirmed = |text: &'static str| if unchanged { text } else { not_confirmed };
    model.state = ViewState::BackupBlocked;
    model.heading = tr(
        "Backup preliminare non riuscito",
        "Pre-operation backup blocked",
    );
    for (label, value) in [
        (
            tr("Operazione richiesta", "Requested operation"),
            tr("Aggiornamento dello schema", "Schema upgrade").to_owned(),
        ),
        (
            tr("Archivio dati attivo", "Active dataset"),
            confirmed(tr("Presente", "Present")).to_owned(),
        ),
        (
            tr("Backup preliminare", "Pre-operation backup"),
            format!("{}: {reason}", tr("Non riuscito", "Failed")),
        ),
        (
            tr("Attivazione", "Activation"),
            tr("Bloccata", "Blocked").to_owned(),
        ),
        (
            tr(
                "Archivio esistente e origine",
                "Existing dataset and source",
            ),
            confirmed(tr("Invariati", "Unchanged")).to_owned(),
        ),
    ] {
        model.row(label, value);
    }
    model.actions = vec![Action::Close, Action::RetryBackup];
}

/// A newer, foreign, damaged or inaccessible dataset. CANON GAP: restore,
/// copy-aside and manual recovery have no screen yet.
fn blocked(model: &mut ViewModel, startup: &Startup, state: DatasetState, english: bool) {
    let tr = |italian, in_english| pick(english, italian, in_english);
    let reason = match state {
        DatasetState::TooNew { .. } => {
            model.state = ViewState::NewerSchema;
            model.heading = tr(
                "Questo database richiede una versione più recente di WordLegger",
                "This database needs a newer WordLegger",
            );
            model.notes = vec![tr(
                "Questi dati sono stati salvati da una versione più recente di WordLegger. Questa versione non li modificherà. Installa una versione più recente per aprirli.",
                "A newer version of WordLegger saved this data. This version will not change it. Install a newer version to open it.",
            )];
            model.actions = vec![Action::Close, Action::CopyDiagnostics];
            None
        }
        DatasetState::Inaccessible(problem) => {
            cannot_access(model, english);
            Some(access_reason(problem, english))
        }
        state => {
            model.state = ViewState::Damaged;
            model.heading = tr(
                "Impossibile aprire il database",
                "Database cannot be opened",
            );
            model.notes = vec![tr(
                "Il database non ha superato i controlli di integrità. WordLegger non vi scriverà. Ripristina un backup verificato.",
                "The database failed its integrity checks. WordLegger will not write to it. Restore a verified backup.",
            )];
            model.actions = vec![Action::Close, Action::CopyDiagnostics];
            Some(damage_reason(state, english))
        }
    };
    model.versions(startup, english);
    if let Some(reason) = reason {
        model.reason(english, reason);
    }
    if model.state == ViewState::Damaged {
        let verified = startup
            .status()
            .and_then(|status| status.last_verified_backup)
            .map_or_else(|| not_available(english), |at| at.to_rfc3339());
        model.row(
            tr("Ultimo backup verificato", "Last verified backup"),
            verified,
        );
        model.pre_upgrade_backup(startup, english);
    }
}

fn cannot_access(model: &mut ViewModel, english: bool) {
    model.state = ViewState::CannotAccess;
    model.heading = pick(
        english,
        "Impossibile aprire il database",
        "Database cannot be opened",
    );
    model.notes = vec![pick(
        english,
        "WordLegger non riesce ad accedere al database. Controlla i permessi, lo spazio su disco e gli altri programmi che lo usano, poi riprova.",
        "WordLegger cannot access the database. Check permissions, free disk space and other programs using it, then retry.",
    )];
    model.actions = vec![Action::Close, Action::Retry, Action::CopyDiagnostics];
}

fn access_reason(problem: AccessProblem, english: bool) -> &'static str {
    let error = match problem {
        AccessProblem::PermissionDenied => BackendError::PermissionDenied,
        AccessProblem::DiskFull => BackendError::DiskFull,
        AccessProblem::Busy => BackendError::Busy,
        AccessProblem::Io => BackendError::Storage,
    };
    Failure::from(error).message(english)
}

fn damage_reason(state: DatasetState, english: bool) -> &'static str {
    let (italian, in_english) = match state {
        DatasetState::Damaged(DamageReason::Missing) => {
            ("Il file del database manca", "The database file is missing")
        }
        DatasetState::Damaged(DamageReason::Truncated) => (
            "Il file del database è vuoto o troncato",
            "The database file is empty or truncated",
        ),
        DatasetState::Damaged(DamageReason::NotSqlite) => (
            "Il file non è un database SQLite",
            "The file is not an SQLite database",
        ),
        DatasetState::Damaged(DamageReason::NotWal) => (
            "Il database non usa la modalità di scrittura prevista",
            "The database does not use the expected journal mode",
        ),
        DatasetState::Damaged(DamageReason::ChecksumMismatch) => {
            return Failure::from(BackendError::SchemaChecksumMismatch).message(english);
        }
        DatasetState::Damaged(DamageReason::IntegrityFailed) => (
            "Controllo di integrità non superato",
            "The integrity check failed",
        ),
        DatasetState::Damaged(DamageReason::RegistryDamaged) => (
            "Il registro del profilo è danneggiato",
            "The profile registry is damaged",
        ),
        _ => (
            "Non è un database di WordLegger",
            "Not a WordLegger database",
        ),
    };
    pick(english, italian, in_english)
}

fn stage_text(stage: &OperationStage, english: bool) -> &'static str {
    let (italian, in_english) = match stage {
        OperationStage::WaitingForLock => (
            "In attesa di altre operazioni",
            "Waiting for other operations",
        ),
        OperationStage::PreOperationBackup => ("Preparazione del backup", "Preparing the backup"),
        OperationStage::Snapshotting => ("Copia del database", "Copying the database"),
        OperationStage::CheckingIntegrity => ("Verifica della copia", "Checking the copy"),
        OperationStage::Migrating => ("Applicazione dell'aggiornamento", "Applying the upgrade"),
        OperationStage::Activating => (
            "Attivazione del database aggiornato",
            "Activating the upgraded database",
        ),
        // Stages of backup and restore, which this screen never runs.
        _ => ("Operazione in corso", "Operation in progress"),
    };
    pick(english, italian, in_english)
}

pub fn action_label(action: Action, english: bool) -> &'static str {
    let (italian, in_english) = match action {
        Action::Close => ("Chiudi WordLegger", "Close WordLegger"),
        Action::CreateDataset => ("Crea archivio dati", "Create dataset"),
        Action::Upgrade => ("Esegui il backup e aggiorna", "Back up and upgrade"),
        Action::CancelAndClose => ("Annulla e chiudi", "Cancel and close"),
        Action::RetryUpgrade => ("Riprova l'aggiornamento", "Retry upgrade"),
        Action::RetryBackup => ("Riprova il backup", "Retry backup"),
        Action::Retry => ("Riprova", "Retry"),
        Action::CopyDiagnostics => ("Copia la diagnostica", "Copy diagnostics"),
    };
    pick(english, italian, in_english)
}

fn pick(english: bool, italian: &'static str, in_english: &'static str) -> &'static str {
    if english { in_english } else { italian }
}

fn not_available(english: bool) -> String {
    pick(english, "Non disponibile", "Not available").to_owned()
}

impl ViewModel {
    fn row(&mut self, label: &'static str, value: String) {
        self.rows.push(Row { label, value });
    }

    fn reason(&mut self, english: bool, reason: &str) {
        self.row(pick(english, "Motivo", "Reason"), reason.to_owned());
    }

    fn versions(&mut self, startup: &Startup, english: bool) {
        let tr = |italian, in_english| pick(english, italian, in_english);
        let status = startup.status();
        let found = status.and_then(|status| match status.state {
            DatasetState::UpgradeRequired { found, .. } | DatasetState::TooNew { found } => {
                Some(found)
            }
            DatasetState::Ready { schema } => Some(schema),
            _ => None,
        });
        let text = |version: Option<u32>| {
            version.map_or_else(|| not_available(english), |v| v.to_string())
        };
        self.row(
            tr(
                "Versione dello schema del database",
                "Database schema version",
            ),
            text(found),
        );
        self.row(
            tr(
                "Versione massima dello schema supportata",
                "Highest supported schema version",
            ),
            text(status.map(|status| status.supported_schema)),
        );
        let app = status.map_or(env!("CARGO_PKG_VERSION"), |status| &status.app_version);
        self.row(
            tr("Versione dell'applicazione", "App version"),
            app.to_owned(),
        );
    }

    fn pre_upgrade_backup(&mut self, startup: &Startup, english: bool) {
        let value = startup
            .status()
            .and_then(|status| status.pre_upgrade_backup.as_ref())
            .map_or_else(
                || not_available(english),
                |info| {
                    format!(
                        "{} ({})",
                        info.location_display,
                        info.created_at.to_rfc3339()
                    )
                },
            );
        self.rows.push(Row {
            label: pick(english, BACKUP_LABEL.0, BACKUP_LABEL.1),
            value,
        });
    }

    /// Text safe to paste in a report: no business data and no file locations,
    /// which carry the account name.
    pub fn diagnostics(&self) -> String {
        let private = [BACKUP_LABEL.0, BACKUP_LABEL.1];
        let rows = self
            .rows
            .iter()
            .filter(|row| !private.contains(&row.label))
            .map(|row| format!("\n{}: {}", row.label, row.value));
        format!("WordLegger\n{}{}", self.heading, rows.collect::<String>())
    }
}

const BACKUP_LABEL: (&str, &str) = ("Backup preliminare all'aggiornamento", "Pre-upgrade backup");

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup::Completion;
    use crate::startup::tests::{LEGACY, loaded, status};
    use std::collections::HashSet;
    use wl_backend_api::ProtectionInfo;

    const DAMAGE: [DamageReason; 7] = [
        DamageReason::Missing,
        DamageReason::Truncated,
        DamageReason::NotSqlite,
        DamageReason::NotWal,
        DamageReason::ChecksumMismatch,
        DamageReason::IntegrityFailed,
        DamageReason::RegistryDamaged,
    ];

    fn shown(startup: &Startup) -> ViewModel {
        view(startup, true).expect("a startup screen")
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
        use Action::{Close, CopyDiagnostics, CreateDataset, Retry, Upgrade};
        let cases = [
            (
                DatasetState::NotInitialized,
                ViewState::CreateDataset,
                vec![Close, CreateDataset],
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
                vec![Close, CopyDiagnostics],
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
        assert!(view(&loaded(DatasetState::Ready { schema: 3 }), true).is_none());
    }

    #[test]
    fn a_newer_schema_shows_both_versions_and_offers_no_restore() {
        let model = shown(&loaded(DatasetState::TooNew { found: 4 }));
        let values: Vec<&str> = model.rows.iter().map(|row| row.value.as_str()).collect();
        assert_eq!(values, ["4", "3", "0.0.0-test"]);
        for action in model.actions {
            assert!(!action_label(action, true).contains("Restore"));
        }
    }

    #[test]
    fn every_damage_reason_has_a_distinct_bilingual_text() {
        for english in [false, true] {
            let texts: HashSet<String> = DAMAGE
                .into_iter()
                .map(DatasetState::Damaged)
                .chain([DatasetState::Foreign])
                .map(|state| {
                    let model = view(&loaded(state), english).expect("a startup screen");
                    model.rows.into_iter().map(|row| row.value).collect()
                })
                .collect();
            assert_eq!(texts.len(), DAMAGE.len() + 1, "english: {english}");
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
            [Action::Close, Action::CopyDiagnostics]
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
        assert_eq!(model.actions, [Action::Close, Action::RetryBackup]);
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
}
