//! Backup state to what is drawn. All text comes from the catalogs and every
//! time, state and reason from the backend.

use wl_backend_api::{
    BackendError, BackupHealth, BackupOverview, CopyFailure, CopyStatus, DestinationId,
    DestinationKind, DestinationStatus, EncryptionSetting, OperationStage, RemoteStatus,
    RunOutcome,
};

use crate::backup::{BackupState, Step};
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::view_model::stage_text;

#[derive(Debug)]
pub struct DestinationRow {
    pub id: DestinationId,
    pub revision: i64,
    pub name: String,
    pub path: String,
    pub lines: Vec<String>,
    pub retry: bool,
}

#[derive(Debug, Default)]
pub struct BackupModel {
    /// The overview could not be read.
    pub unavailable: Option<&'static str>,
    pub loading: bool,
    pub setup: bool,
    pub readouts: Vec<(&'static str, String)>,
    pub destinations: Vec<DestinationRow>,
    /// Why no backup can be started by hand.
    pub run_blocked: Option<&'static str>,
    /// Named stage of the running backup; there is never a percentage.
    pub stage: Option<String>,
    pub outcome: Option<&'static str>,
    pub encryption: EncryptionChoice,
    pub interval_hours: u16,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub enum EncryptionChoice {
    #[default]
    Unset,
    Recipient,
    Plaintext,
}

pub fn health_text(health: BackupHealth, texts: &'static Catalog) -> &'static str {
    texts.tr(match health {
        BackupHealth::NotConfigured => "backup.health.not_configured",
        BackupHealth::Deferred => "backup.health.deferred",
        BackupHealth::Failing => "backup.health.failing",
        BackupHealth::NeverVerified => "backup.health.never_verified",
        BackupHealth::Stale => "backup.health.stale",
        BackupHealth::Healthy => "backup.health.healthy",
    })
}

pub fn copy_failure_text(failure: CopyFailure, texts: &'static Catalog) -> &'static str {
    texts.tr(match failure {
        CopyFailure::DestinationMissing => "backup.copy_failure.destination_missing",
        CopyFailure::PermissionDenied => "backup.copy_failure.permission_denied",
        CopyFailure::DiskFull => "backup.copy_failure.disk_full",
        CopyFailure::VerificationMismatch => "backup.copy_failure.verification_mismatch",
        CopyFailure::NameCollision => "backup.copy_failure.name_collision",
        CopyFailure::Interrupted => "backup.copy_failure.interrupted",
        CopyFailure::Io => "backup.copy_failure.io",
    })
}

/// The persistent warning (C50, C88): shown in every state but healthy.
pub fn banner(state: &BackupState, texts: &'static Catalog) -> Option<&'static str> {
    match state.overview.as_ref()? {
        Ok(overview) => {
            (overview.health != BackupHealth::Healthy).then(|| health_text(overview.health, texts))
        }
        Err(_) => Some(texts.tr("backup.banner.unavailable")),
    }
}

pub fn model(state: &BackupState, texts: &'static Catalog) -> BackupModel {
    let mut model = BackupModel {
        stage: state.run.as_ref().map(|run| {
            run.stage.as_ref().map_or_else(
                || texts.tr("stage.waiting_for_lock").to_owned(),
                |stage| run_stage(stage, state.current(), texts),
            )
        }),
        outcome: state
            .outcome
            .as_ref()
            .map(|outcome| outcome_text(outcome, texts)),
        ..BackupModel::default()
    };
    match &state.overview {
        None => model.loading = true,
        Some(Err(failure)) => model.unavailable = Some(failure.message(texts)),
        Some(Ok(overview)) => fill(&mut model, state, overview, texts),
    }
    model
}

fn fill(
    model: &mut BackupModel,
    state: &BackupState,
    overview: &BackupOverview,
    texts: &'static Catalog,
) {
    let settings = &overview.settings;
    model.setup = state.setting_up();
    model.interval_hours = settings.interval_hours;
    model.encryption = match settings.encryption {
        EncryptionSetting::Unset => EncryptionChoice::Unset,
        EncryptionSetting::Recipient => EncryptionChoice::Recipient,
        EncryptionSetting::PlaintextAcknowledged => EncryptionChoice::Plaintext,
    };
    model.run_blocked = run_blocked(overview, texts);
    model.readouts = readouts(state, overview, texts);
    let runnable = model.run_blocked.is_none() && !state.busy();
    model.destinations = overview
        .destinations
        .iter()
        .map(|status| row(status, model.encryption, runnable, texts))
        .collect();
}

fn run_blocked(overview: &BackupOverview, texts: &'static Catalog) -> Option<&'static str> {
    if overview.settings.encryption == EncryptionSetting::Unset {
        Some(texts.tr("backup.blocked.encryption"))
    } else if overview.destinations.is_empty() {
        Some(texts.tr("backup.blocked.destination"))
    } else {
        None
    }
}

fn readouts(
    state: &BackupState,
    overview: &BackupOverview,
    texts: &'static Catalog,
) -> Vec<(&'static str, String)> {
    let settings = &overview.settings;
    let fixed = |context: &'static str| texts.tr(context).to_owned();
    let (encryption, identity) = match settings.encryption {
        EncryptionSetting::Unset => ("backup.encryption.unset", "backup.identity.not_configured"),
        EncryptionSetting::Recipient => (
            "backup.encryption.on",
            if state.identity_created && !state.form.stored_separately {
                "backup.identity.created"
            } else {
                "backup.identity.configured"
            },
        ),
        EncryptionSetting::PlaintextAcknowledged => {
            ("backup.encryption.off", "backup.identity.not_configured")
        }
    };
    let time = |at: Option<String>, missing| at.unwrap_or_else(|| fixed(missing));
    let hours = u64::from(settings.interval_hours);
    let retention = settings.retention;
    let [daily, weekly, monthly] =
        [retention.daily, retention.weekly, retention.monthly].map(|kept| kept.to_string());
    let mut rows = vec![
        ("backup.row.database", fixed("backup.database.plain")),
        ("backup.row.encryption", fixed(encryption)),
        ("backup.row.identity", fixed(identity)),
        (
            "backup.row.last_verified",
            time(
                overview.last_verified_at.map(|at| at.to_rfc3339()),
                "backup.never",
            ),
        ),
        (
            "backup.row.next_due",
            time(
                overview.next_due_at.map(|at| at.to_rfc3339()),
                "backup.not_scheduled",
            ),
        ),
        (
            "backup.row.schedule",
            texts.tr_plural("backup.schedule.every", hours, &[("n", &hours.to_string())]),
        ),
        (
            "backup.row.retention",
            texts.tr_args(
                "backup.retention",
                &[
                    ("daily", &daily),
                    ("weekly", &weekly),
                    ("monthly", &monthly),
                ],
            ),
        ),
        ("backup.row.stale", fixed("backup.stale_after")),
    ];
    if overview.missed_runs > 0 {
        let missed = u64::from(overview.missed_runs);
        let text = texts.tr_plural("backup.missed", missed, &[("n", &missed.to_string())]);
        rows.push(("backup.row.missed", text));
    }
    rows.into_iter()
        .map(|(label, value)| (texts.tr(label), value))
        .collect()
}

fn row(
    status: &DestinationStatus,
    encryption: EncryptionChoice,
    runnable: bool,
    texts: &'static Catalog,
) -> DestinationRow {
    let kind = texts.tr(kind_context(status.kind)).to_owned();
    let copy = match status.copy {
        CopyStatus::Pending => texts.tr("backup.copy.pending").to_owned(),
        CopyStatus::LocallyVerified => texts.tr("backup.copy.verified").to_owned(),
        CopyStatus::Failed(failure) => {
            let reason = copy_failure_text(failure, texts);
            texts.tr_args("backup.copy.failed", &[("reason", reason)])
        }
    };
    let remote = texts.tr(match status.remote {
        RemoteStatus::NotApplicable => "backup.remote.not_applicable",
        RemoteStatus::Unknown => "backup.remote.unknown",
    });
    let verified = status
        .last_verified_at
        .map_or_else(|| texts.tr("backup.never").to_owned(), |at| at.to_rfc3339());
    let verified = texts.tr_args("backup.destination.last_verified", &[("time", &verified)]);
    let mut lines = vec![kind, copy, remote.to_owned(), verified];
    if encryption == EncryptionChoice::Plaintext {
        lines.push(texts.tr("backup.not_encrypted").to_owned());
    }
    DestinationRow {
        id: status.id,
        revision: status.revision,
        name: status.label.clone(),
        path: status.path_display.clone(),
        lines,
        retry: runnable && matches!(status.copy, CopyStatus::Failed(_)),
    }
}

pub fn kind_context(kind: DestinationKind) -> &'static str {
    match kind {
        DestinationKind::Local => "backup.kind.local",
        DestinationKind::External => "backup.kind.external",
        DestinationKind::Synced => "backup.kind.synced",
    }
}

fn run_stage(
    stage: &OperationStage,
    overview: Option<&BackupOverview>,
    texts: &'static Catalog,
) -> String {
    let text = stage_text(stage, texts);
    let destination = match stage {
        OperationStage::Publishing(id)
        | OperationStage::VerifyingCopy(id)
        | OperationStage::Pruning(id) => {
            overview.and_then(|overview| overview.destinations.iter().find(|d| d.id == *id))
        }
        _ => None,
    };
    destination.map_or_else(
        || text.to_owned(),
        |destination| {
            let args = [("stage", text), ("name", &destination.label)];
            texts.tr_args("backup.stage.destination", &args)
        },
    )
}

fn outcome_text(outcome: &Result<RunOutcome, Failure>, texts: &'static Catalog) -> &'static str {
    match outcome {
        Ok(RunOutcome::Succeeded) => texts.tr("backup.outcome.succeeded"),
        Ok(RunOutcome::Partial) => texts.tr("backup.outcome.partial"),
        Ok(RunOutcome::Failed) => texts.tr("backup.outcome.failed"),
        Err(Failure::Backend(BackendError::RecipientInvalid)) => {
            texts.tr("backup.run.identity_missing")
        }
        Err(failure) => failure.message(texts),
    }
}

/// The refusal of a change, and the reason of a refused path (V85 field error).
pub fn refusal(
    state: &BackupState,
    step: Step,
    texts: &'static Catalog,
) -> Option<(&'static str, Option<&'static str>)> {
    let failure = state.problem(step)?;
    let message = match failure {
        Failure::Backend(BackendError::RecipientInvalid) => texts.tr("backup.public_key.invalid"),
        failure => failure.message(texts),
    };
    Some((message, failure.detail(texts)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backup::BackupEvent;
    use crate::backup::tests::{configured, destination, loaded, overview};
    use crate::i18n::catalog;
    use std::collections::HashSet;
    use wl_backend_api::{CancelToken, DestinationKind, Language, RecordId};

    const HEALTH: [BackupHealth; 6] = [
        BackupHealth::NotConfigured,
        BackupHealth::Deferred,
        BackupHealth::Failing,
        BackupHealth::NeverVerified,
        BackupHealth::Stale,
        BackupHealth::Healthy,
    ];
    const COPY_FAILURES: [CopyFailure; 7] = [
        CopyFailure::DestinationMissing,
        CopyFailure::PermissionDenied,
        CopyFailure::DiskFull,
        CopyFailure::VerificationMismatch,
        CopyFailure::NameCollision,
        CopyFailure::Interrupted,
        CopyFailure::Io,
    ];

    fn assert_distinct_and_translated<T: Copy>(
        values: &[T],
        text: impl Fn(T, &'static Catalog) -> &'static str,
    ) {
        let [italian, english] = [Language::It, Language::En].map(catalog);
        for texts in [italian, english] {
            let shown: HashSet<&str> = values.iter().map(|&v| text(v, texts)).collect();
            assert_eq!(shown.len(), values.len(), "{shown:?}");
            assert!(shown.iter().all(|m| m.contains(' ') || !m.contains('.')));
        }
        for &value in values {
            assert_ne!(text(value, italian), text(value, english));
        }
    }

    #[test]
    fn every_backup_health_has_a_distinct_bilingual_message() {
        assert_distinct_and_translated(&HEALTH, health_text);
    }

    #[test]
    fn every_copy_failure_has_a_distinct_bilingual_message() {
        assert_distinct_and_translated(&COPY_FAILURES, copy_failure_text);
    }

    #[test]
    fn a_synced_folder_shows_that_the_remote_copy_is_unknown() {
        let mut synced = configured(CopyStatus::LocallyVerified);
        synced.destinations = vec![destination(
            CopyStatus::LocallyVerified,
            DestinationKind::Synced,
        )];
        let model = model(&loaded(synced), catalog(Language::En));
        let row = &model.destinations[0];
        assert!(row.lines.iter().any(|line| line.contains("unknown")));
        assert!(!row.retry);
    }

    #[test]
    fn a_failed_copy_names_its_reason_and_offers_a_retry() {
        let failed = configured(CopyStatus::Failed(CopyFailure::DiskFull));
        let texts = catalog(Language::En);
        let model = model(&loaded(failed), texts);
        let reason = copy_failure_text(CopyFailure::DiskFull, texts);
        let row = &model.destinations[0];
        assert!(row.lines.iter().any(|line| line.contains(reason)));
        assert!(row.retry);
    }

    #[test]
    fn the_warning_stays_until_healthy_even_when_setup_was_deferred() {
        let texts = catalog(Language::En);
        for health in HEALTH {
            let banner = banner(&loaded(overview(health)), texts);
            assert_eq!(
                banner.is_some(),
                health != BackupHealth::Healthy,
                "{health:?}"
            );
        }
    }

    #[test]
    fn an_unencrypted_profile_says_so_on_every_destination() {
        let mut plain = configured(CopyStatus::LocallyVerified);
        plain.settings.encryption = EncryptionSetting::PlaintextAcknowledged;
        let model = model(&loaded(plain), catalog(Language::En));
        assert!(
            model.destinations[0]
                .lines
                .iter()
                .any(|l| l == "Not encrypted")
        );
    }

    #[test]
    fn a_backup_is_blocked_with_its_reason_until_configured() {
        let texts = catalog(Language::En);
        let empty = model(&loaded(overview(BackupHealth::NotConfigured)), texts);
        assert!(empty.run_blocked.is_some());
        let ready = model(&loaded(configured(CopyStatus::Pending)), texts);
        assert!(ready.run_blocked.is_none());
    }

    #[test]
    fn running_stages_are_named_and_never_a_percentage() {
        let id = DestinationId(RecordId::from_bytes([1; 16]));
        let stages = [
            OperationStage::WaitingForLock,
            OperationStage::Snapshotting,
            OperationStage::CheckingIntegrity,
            OperationStage::Exporting,
            OperationStage::Packaging,
            OperationStage::VerifyingArchive,
            OperationStage::Encrypting,
            OperationStage::Publishing(id),
            OperationStage::VerifyingCopy(id),
            OperationStage::Pruning(id),
        ];
        for texts in [Language::It, Language::En].map(catalog) {
            let shown: HashSet<String> = stages
                .iter()
                .map(|stage| {
                    let mut state = loaded(configured(CopyStatus::Pending));
                    state.apply(BackupEvent::Started(CancelToken::default()));
                    state.apply(BackupEvent::Stage(stage.clone()));
                    model(&state, texts).stage.expect("a running stage")
                })
                .collect();
            assert_eq!(shown.len(), stages.len(), "{shown:?}");
            assert!(shown.iter().all(|s| !s.contains('%') && !s.contains('{')));
        }
    }
}
