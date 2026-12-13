//! What the backups of a profile are worth right now.

use wl_backend_api::{
    BackupHealth, DestinationKind, EncryptionSetting, OnboardingState, RemoteStatus, RunOutcome,
};
use wl_domain::UtcTimestamp;

use crate::{CopyRecord, CopyState};

const STALE_AFTER_MILLIS: i64 = 48 * 3_600_000;

#[derive(Debug, Clone, Copy)]
pub struct HealthInput<'a> {
    pub encryption: EncryptionSetting,
    pub onboarding: OnboardingState,
    /// Of the latest finished run.
    pub latest_outcome: Option<RunOutcome>,
    /// One entry per active destination: its [`newest_verified`] time.
    /// Protection snapshots are not copies and never appear here.
    pub newest_verified: &'a [Option<UtcTimestamp>],
}

/// The first state that applies, in the order [`BackupHealth`] declares them.
pub fn health(input: &HealthInput<'_>, now: UtcTimestamp) -> BackupHealth {
    let configured =
        input.encryption != EncryptionSetting::Unset && !input.newest_verified.is_empty();
    // A copy dated after `now` has a negative age, so it is fresh.
    let stale = |at: &UtcTimestamp| now.unix_millis() - at.unix_millis() >= STALE_AFTER_MILLIS;
    if input.onboarding == OnboardingState::Deferred {
        BackupHealth::Deferred
    } else if !configured {
        BackupHealth::NotConfigured
    } else if matches!(
        input.latest_outcome,
        Some(RunOutcome::Failed | RunOutcome::Partial)
    ) {
        BackupHealth::Failing
    } else if input.newest_verified.contains(&None) {
        BackupHealth::NeverVerified
    } else if input.newest_verified.iter().flatten().any(stale) {
        BackupHealth::Stale
    } else {
        BackupHealth::Healthy
    }
}

/// When the newest locally verified copy among these was verified.
pub fn newest_verified(copies: &[CopyRecord]) -> Option<UtcTimestamp> {
    copies
        .iter()
        .filter(|copy| copy.state == CopyState::LocallyVerified)
        .filter_map(|copy| copy.verified_at)
        .max()
}

/// A synced folder says nothing about what reached the other side.
pub fn remote_status(kind: DestinationKind) -> RemoteStatus {
    match kind {
        DestinationKind::Synced => RemoteStatus::Unknown,
        DestinationKind::Local | DestinationKind::External => RemoteStatus::NotApplicable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::{BackupRunId, CopyFailure};
    use wl_domain::{Clock, FixedClock, RecordId};

    const MINUTE: i64 = 60_000;
    const HOUR: i64 = 60 * MINUTE;

    fn now() -> UtcTimestamp {
        FixedClock::new(UtcTimestamp::parse_rfc3339("2027-01-20T12:00:00.000Z").unwrap()).now()
    }

    fn ago(millis: i64) -> Option<UtcTimestamp> {
        now().checked_add_millis(-millis)
    }

    fn input(newest_verified: &[Option<UtcTimestamp>]) -> HealthInput<'_> {
        HealthInput {
            encryption: EncryptionSetting::Recipient,
            onboarding: OnboardingState::Configured,
            latest_outcome: Some(RunOutcome::Succeeded),
            newest_verified,
        }
    }

    #[test]
    fn a_recent_copy_everywhere_is_healthy() {
        let copies = [ago(HOUR), ago(48 * HOUR - MINUTE)];

        assert_eq!(health(&input(&copies), now()), BackupHealth::Healthy);
    }

    #[test]
    fn stale_from_exactly_48_hours() {
        let copies = [ago(48 * HOUR)];

        assert_eq!(health(&input(&copies), now()), BackupHealth::Stale);
    }

    #[test]
    fn staleness_is_per_destination() {
        let copies = [ago(HOUR), ago(49 * HOUR)];

        assert_eq!(health(&input(&copies), now()), BackupHealth::Stale);
    }

    #[test]
    fn a_copy_dated_in_the_future_is_fresh() {
        let copies = [ago(-100 * HOUR)];

        assert_eq!(health(&input(&copies), now()), BackupHealth::Healthy);
    }

    #[test]
    fn never_verified_wins_over_stale() {
        let copies = [ago(72 * HOUR), None];

        assert_eq!(health(&input(&copies), now()), BackupHealth::NeverVerified);
    }

    #[test]
    fn a_failed_or_partial_run_wins_over_never_verified_and_stale() {
        let copies = [ago(72 * HOUR), None];
        for outcome in [RunOutcome::Failed, RunOutcome::Partial] {
            let failing = HealthInput {
                latest_outcome: Some(outcome),
                ..input(&copies)
            };

            assert_eq!(health(&failing, now()), BackupHealth::Failing);
        }
    }

    #[test]
    fn deferred_wins_over_failing() {
        let deferred = HealthInput {
            onboarding: OnboardingState::Deferred,
            latest_outcome: Some(RunOutcome::Failed),
            ..input(&[])
        };

        assert_eq!(health(&deferred, now()), BackupHealth::Deferred);
    }

    #[test]
    fn no_destination_or_no_encryption_choice_is_not_configured() {
        let no_destination = HealthInput {
            latest_outcome: Some(RunOutcome::Failed),
            ..input(&[])
        };
        let copies = [ago(HOUR)];
        let unset = HealthInput {
            encryption: EncryptionSetting::Unset,
            onboarding: OnboardingState::NotStarted,
            ..input(&copies)
        };

        assert_eq!(health(&no_destination, now()), BackupHealth::NotConfigured);
        assert_eq!(health(&unset, now()), BackupHealth::NotConfigured);
    }

    #[test]
    fn only_verified_copies_give_the_newest_verification() {
        let copy = |state, verified_at| CopyRecord {
            run: BackupRunId(RecordId::from_bytes([0; 16])),
            file_name: String::new(),
            state,
            bytes: None,
            sha256: None,
            verified_at,
        };
        let copies = [
            copy(CopyState::LocallyVerified, ago(50 * HOUR)),
            copy(CopyState::LocallyVerified, ago(49 * HOUR)),
            copy(CopyState::Failed(CopyFailure::Io), ago(HOUR)),
            copy(CopyState::Pending, ago(HOUR)),
            copy(CopyState::Pruned, ago(HOUR)),
            copy(CopyState::MissingOrChanged, ago(HOUR)),
        ];

        assert_eq!(newest_verified(&copies), ago(49 * HOUR));
    }

    #[test]
    fn a_synced_folder_never_claims_to_know_the_remote_copy() {
        assert_eq!(
            remote_status(DestinationKind::Synced),
            RemoteStatus::Unknown
        );
        assert_eq!(
            remote_status(DestinationKind::Local),
            RemoteStatus::NotApplicable
        );
        assert_eq!(
            remote_status(DestinationKind::External),
            RemoteStatus::NotApplicable
        );
    }
}
