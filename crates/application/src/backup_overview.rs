//! What the recorded runs and copies say: destination status, health and the
//! schedule, and the settling of runs a crash left running.

use wl_backend_api::{
    BackendError, BackupOverview, BackupRunReport, CopyFailure, CopyStatus, DestinationStatus,
    EncryptionSetting, Result, RunOutcome,
};
use wl_domain::UtcTimestamp;

use crate::{
    BackupService, BackupWorkspace, BusinessStore, CopyRecord, CopyState, DestinationRecord,
    ProfileCatalog, RunRecord, RunState,
    backup_run::{fail_pending, outcome_of},
    health::{HealthInput, health, newest_verified, remote_status},
    schedule::{Interval, Schedule},
};

const INTERRUPTED: &str = "INTERRUPTED";

impl<S: BusinessStore> BackupService<S> {
    pub(crate) fn overview(&self) -> Result<BackupOverview> {
        let settings = self.ports.catalog.settings()?;
        let destinations = self.ports.catalog.destinations()?;
        let statuses = (destinations.iter())
            .map(|destination| self.destination_status(destination))
            .collect::<Result<Vec<_>>>()?;
        let runs = self.ports.catalog.runs()?;
        let latest = runs.iter().rev().find(|run| attempted(run));
        let last_run = latest
            .and_then(|run| Some((run, finished(run)?.0)))
            .map(|(run, at)| self.report(run, at, &destinations))
            .transpose()?;
        let now = self.environment.clock.now();
        let newest: Vec<_> = statuses.iter().map(|s| s.last_verified_at).collect();
        let input = HealthInput {
            encryption: settings.encryption,
            onboarding: settings.onboarding,
            latest_outcome: last_run.as_ref().map(|run| run.outcome),
            newest_verified: &newest,
        };
        let configured =
            settings.encryption != EncryptionSetting::Unset && !destinations.is_empty();
        let schedule = schedule_of(&runs);
        let interval = Interval::from_hours(settings.interval_hours)?;
        Ok(BackupOverview {
            health: health(&input, now),
            last_verified_at: newest.iter().flatten().max().copied(),
            // A configured profile that never ran is due now.
            next_due_at: configured.then(|| schedule.next_due_at(interval).unwrap_or(now)),
            overdue: configured && schedule.is_due(now, interval),
            missed_runs: schedule.missed_runs(),
            destinations: statuses,
            last_run,
            settings,
        })
    }

    /// The state of the newest copy still meant to be there.
    pub(crate) fn destination_status(
        &self,
        destination: &DestinationRecord,
    ) -> Result<DestinationStatus> {
        let copies = self.ports.catalog.copies(destination.id)?;
        let latest = copies.iter().rev().find(|c| c.state != CopyState::Pruned);
        Ok(status(destination, latest, newest_verified(&copies)))
    }

    /// The run as the owner sees it, without destinations since removed.
    pub(crate) fn report(
        &self,
        run: &RunRecord,
        finished_at: UtcTimestamp,
        destinations: &[DestinationRecord],
    ) -> Result<BackupRunReport> {
        let mut copies = Vec::new();
        for destination in destinations {
            let recorded = run.copies.iter().find(|(id, _)| *id == destination.id);
            if let Some((_, copy)) = recorded {
                let newest = newest_verified(&self.ports.catalog.copies(destination.id)?);
                copies.push(status(destination, Some(copy), newest));
            }
        }
        Ok(BackupRunReport {
            linked_content_missing: Vec::new(),
            id: run.id,
            trigger: run.trigger,
            started_at: run.started_at,
            finished_at,
            outcome: finished(run).map_or(RunOutcome::Failed, |(_, outcome)| outcome),
            copies,
        })
    }
}

/// Ends the runs a crash left running: their partial and unrecorded copies are
/// deleted and the copies still pending become interrupted. A run whose files
/// cannot be deleted stays for the next start. The caller holds the maintenance lock,
/// under which no run can be alive.
pub fn recover_interrupted(
    catalog: &dyn ProfileCatalog,
    workspace: &dyn BackupWorkspace,
    now: UtcTimestamp,
) -> Result<()> {
    let destinations = catalog.destinations()?;
    for mut run in catalog.runs()? {
        if run.state != RunState::Running {
            continue;
        }
        let cleared = (run.copies.iter())
            .filter(|(_, copy)| copy.state == CopyState::Pending)
            .filter_map(|(id, _)| destinations.iter().find(|chosen| chosen.id == *id))
            .try_for_each(|chosen| {
                workspace.remove_partial_copy(&chosen.path, run.id)?;
                // Killed between naming the copy and recording it.
                workspace.remove_unrecorded_copy(&chosen.path, &run)
            });
        if cleared.is_err() {
            continue;
        }
        fail_pending(&mut run, CopyFailure::Interrupted);
        run.state = RunState::Finished {
            at: now,
            outcome: outcome_of(&run),
        };
        run.reason_code = Some(INTERRUPTED.to_owned());
        catalog.record_run(&run)?;
    }
    Ok(())
}

/// When the newest locally verified copy of any destination was verified.
pub fn last_verified(catalog: &dyn ProfileCatalog) -> Result<Option<UtcTimestamp>> {
    let runs = catalog.runs()?;
    let copies: Vec<CopyRecord> = (runs.into_iter())
        .flat_map(|run| run.copies.into_iter().map(|(_, copy)| copy))
        .collect();
    Ok(newest_verified(&copies))
}

fn finished(run: &RunRecord) -> Option<(UtcTimestamp, RunOutcome)> {
    match run.state {
        RunState::Finished { at, outcome } => Some((at, outcome)),
        RunState::Running => None,
    }
}

/// A run that tried to make copies: not one that found the profile busy or
/// that the owner cancelled.
fn attempted(run: &RunRecord) -> bool {
    let skipped = [BackendError::Busy.code(), BackendError::Cancelled.code()];
    finished(run).is_some()
        && !(run.reason_code.as_deref()).is_some_and(|code| skipped.contains(&code))
}

/// Folded in the order the runs were recorded. A partial run is retried too.
fn schedule_of(runs: &[RunRecord]) -> Schedule {
    let mut schedule = Schedule::default();
    for (at, outcome) in runs.iter().filter_map(finished) {
        match outcome {
            RunOutcome::Succeeded => schedule.succeeded(at),
            RunOutcome::Partial | RunOutcome::Failed => schedule.failed(at),
        }
    }
    schedule
}

fn status(
    destination: &DestinationRecord,
    copy: Option<&CopyRecord>,
    last_verified_at: Option<UtcTimestamp>,
) -> DestinationStatus {
    DestinationStatus {
        id: destination.id,
        label: destination.label.clone(),
        path_display: destination.path.display().to_string(),
        kind: destination.kind,
        copy: match copy.map(|copy| copy.state) {
            None | Some(CopyState::Pending) => CopyStatus::Pending,
            Some(CopyState::LocallyVerified | CopyState::Pruned) => CopyStatus::LocallyVerified,
            Some(CopyState::Failed(failure)) => CopyStatus::Failed(failure),
            Some(CopyState::MissingOrChanged) => {
                CopyStatus::Failed(CopyFailure::VerificationMismatch)
            }
        },
        remote: remote_status(destination.kind),
        last_verified_at,
        revision: destination.revision,
    }
}
