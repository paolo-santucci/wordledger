//! Pure state machine of the startup check (canon V139, V126): which screen is
//! shown, which job an owner action starts and what a completion means. No
//! widgets and no backend calls, so every rule is testable.

use wl_backend_api::{BackendError, CancelToken, DatasetState, DatasetStatus, OperationStage};

use crate::messages::Failure;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The dataset has not been inspected yet.
    Checking,
    NotInitialized {
        failure: Option<Failure>,
    },
    Creating,
    UpgradeRequired,
    BackingUp {
        stage: OperationStage,
    },
    Upgrading {
        stage: OperationStage,
    },
    BackupBlocked {
        unchanged: bool,
        failure: Failure,
    },
    UpgradeFailed {
        rollback_confirmed: bool,
        stage: OperationStage,
        failure: Failure,
    },
    /// Newer, foreign, damaged or inaccessible dataset.
    Blocked {
        state: DatasetState,
    },
    Unavailable {
        failure: Failure,
    },
    /// The only screen that may show business data.
    Ready,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Close,
    CreateDataset,
    Upgrade,
    CancelAndClose,
    RetryUpgrade,
    RetryBackup,
    Retry,
    CopyDiagnostics,
}

/// A long operation the worker must run.
#[derive(Clone, Debug)]
pub enum Job {
    Create,
    Upgrade { cancel: CancelToken },
}

/// What the worker found after a job: its error, if any, and a fresh inspection.
#[derive(Clone, Debug)]
pub struct Completion {
    pub status: Result<DatasetStatus, Failure>,
    pub error: Option<Failure>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseDecision {
    Close,
    Wait,
}

pub struct Startup {
    screen: Screen,
    /// The latest inspection, for the version and backup rows.
    status: Option<DatasetStatus>,
    /// The state an upgrade started from, to prove a rollback.
    before_upgrade: Option<DatasetState>,
    generation: u64,
    cancel: CancelToken,
    close_after_job: bool,
    wait_explained: bool,
}

impl Action {
    /// Creating and upgrading need a click or Space: never a stray Enter.
    pub fn activates_on_enter(self) -> bool {
        !matches!(
            self,
            Self::CreateDataset | Self::Upgrade | Self::RetryUpgrade | Self::RetryBackup
        )
    }
}

impl Startup {
    pub fn new() -> Self {
        Self {
            screen: Screen::Checking,
            status: None,
            before_upgrade: None,
            generation: 0,
            cancel: CancelToken::default(),
            close_after_job: false,
            wait_explained: false,
        }
    }

    pub fn screen(&self) -> &Screen {
        &self.screen
    }

    pub fn status(&self) -> Option<&DatasetStatus> {
        self.status.as_ref()
    }

    pub fn generation(&self) -> u64 {
        self.generation
    }

    pub fn wait_explained(&self) -> bool {
        self.wait_explained
    }

    /// Starts over, so anything still in flight becomes stale.
    pub fn restart(&mut self) {
        let generation = self.generation + 1;
        *self = Self::new();
        self.generation = generation;
    }

    pub fn loaded(&mut self, generation: u64, status: Result<DatasetStatus, Failure>) {
        if generation != self.generation {
            return;
        }
        match status {
            Ok(status) => self.show(status),
            Err(failure) => self.unavailable(failure),
        }
    }

    pub fn unavailable(&mut self, failure: Failure) {
        self.screen = Screen::Unavailable { failure };
    }

    /// The job an owner action starts, only from the screen that offers it.
    pub fn begin(&mut self, action: Action) -> Option<Job> {
        let job = match (&self.screen, action) {
            (Screen::NotInitialized { .. }, Action::CreateDataset) => {
                self.screen = Screen::Creating;
                Job::Create
            }
            (Screen::UpgradeRequired, Action::Upgrade)
            | (
                Screen::UpgradeFailed {
                    rollback_confirmed: true,
                    ..
                },
                Action::RetryUpgrade,
            )
            | (Screen::BackupBlocked { .. }, Action::RetryBackup) => self.start_upgrade(),
            _ => return None,
        };
        self.generation += 1;
        self.wait_explained = false;
        Some(job)
    }

    fn start_upgrade(&mut self) -> Job {
        self.before_upgrade = self
            .status
            .as_ref()
            .map(|status| status.state)
            .filter(|state| matches!(state, DatasetState::UpgradeRequired { .. }));
        self.screen = Screen::BackingUp {
            stage: OperationStage::WaitingForLock,
        };
        self.cancel = CancelToken::default();
        Job::Upgrade {
            cancel: self.cancel.clone(),
        }
    }

    pub fn progress(&mut self, generation: u64, stage: OperationStage) {
        let running = matches!(
            self.screen,
            Screen::BackingUp { .. } | Screen::Upgrading { .. }
        );
        if generation != self.generation || !running {
            return;
        }
        self.screen = match stage {
            OperationStage::Migrating | OperationStage::Activating => Screen::Upgrading { stage },
            _ => Screen::BackingUp { stage },
        };
    }

    /// Applies the end of a job. `true` means a deferred close is now due.
    pub fn completed(&mut self, generation: u64, completion: Completion) -> bool {
        if generation != self.generation {
            return false;
        }
        match (self.screen.clone(), completion.error) {
            (Screen::BackingUp { stage } | Screen::Upgrading { stage }, Some(failure)) => {
                self.upgrade_failed(stage, failure, completion.status);
            }
            (_, error) => {
                self.loaded(generation, completion.status);
                if let Screen::NotInitialized { failure } = &mut self.screen {
                    *failure = error;
                }
            }
        }
        std::mem::take(&mut self.close_after_job)
    }

    fn upgrade_failed(
        &mut self,
        stage: OperationStage,
        failure: Failure,
        status: Result<DatasetStatus, Failure>,
    ) {
        let after = status.as_ref().ok().map(|status| status.state);
        // Another process finishing the upgrade first is not a failure.
        let ready = matches!(after, Some(DatasetState::Ready { .. }));
        let cancelled = failure == Failure::from(BackendError::Cancelled);
        if ready || cancelled {
            return self.loaded(self.generation, status);
        }
        let unchanged = after.is_some() && after == self.before_upgrade;
        if let Ok(status) = status {
            self.status = Some(status);
        }
        self.screen = if failure == Failure::from(BackendError::PreOperationBackupFailed) {
            Screen::BackupBlocked { unchanged, failure }
        } else {
            Screen::UpgradeFailed {
                rollback_confirmed: unchanged,
                stage,
                failure,
            }
        };
    }

    /// Whether the window may close now. A backup is asked to stop first; a
    /// running creation or upgrade is left to finish.
    pub fn close_requested(&mut self) -> CloseDecision {
        match self.screen {
            Screen::BackingUp { .. } => {
                self.cancel.cancel();
                self.close_after_job = true;
            }
            Screen::Creating | Screen::Upgrading { .. } => self.wait_explained = true,
            _ => return CloseDecision::Close,
        }
        CloseDecision::Wait
    }

    fn show(&mut self, status: DatasetStatus) {
        self.screen = match status.state {
            DatasetState::NotInitialized => Screen::NotInitialized { failure: None },
            DatasetState::Ready { .. } => Screen::Ready,
            DatasetState::UpgradeRequired { .. } => Screen::UpgradeRequired,
            state => Screen::Blocked { state },
        };
        self.status = Some(status);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use wl_backend_api::{AccessProblem, DamageReason};

    pub(crate) fn status(state: DatasetState) -> DatasetStatus {
        DatasetStatus {
            state,
            supported_schema: 3,
            app_version: "0.0.0-test".to_owned(),
            synthetic: false,
            last_verified_backup: None,
            pre_upgrade_backup: None,
        }
    }

    pub(crate) const LEGACY: DatasetState = DatasetState::UpgradeRequired {
        found: 1,
        legacy_layout: true,
    };

    pub(crate) fn loaded(state: DatasetState) -> Startup {
        let mut startup = Startup::new();
        startup.loaded(startup.generation(), Ok(status(state)));
        startup
    }

    fn failed(error: BackendError, state: DatasetState) -> Completion {
        Completion {
            status: Ok(status(state)),
            error: Some(error.into()),
        }
    }

    fn upgrading() -> Startup {
        let mut startup = loaded(LEGACY);
        assert!(startup.begin(Action::Upgrade).is_some());
        startup.progress(startup.generation(), OperationStage::Migrating);
        startup
    }

    #[test]
    fn each_dataset_state_selects_its_screen() {
        for (state, screen) in [
            (
                DatasetState::NotInitialized,
                Screen::NotInitialized { failure: None },
            ),
            (DatasetState::Ready { schema: 3 }, Screen::Ready),
            (LEGACY, Screen::UpgradeRequired),
        ] {
            assert_eq!(loaded(state).screen(), &screen);
        }
        for state in [
            DatasetState::TooNew { found: 4 },
            DatasetState::Foreign,
            DatasetState::Damaged(DamageReason::Truncated),
            DatasetState::Inaccessible(AccessProblem::Busy),
        ] {
            assert_eq!(loaded(state).screen(), &Screen::Blocked { state });
        }
    }

    #[test]
    fn jobs_start_only_from_the_screen_that_offers_them() {
        assert!(matches!(
            loaded(DatasetState::NotInitialized).begin(Action::CreateDataset),
            Some(Job::Create)
        ));
        for state in [
            LEGACY,
            DatasetState::TooNew { found: 4 },
            DatasetState::Foreign,
            DatasetState::Ready { schema: 3 },
        ] {
            assert!(loaded(state).begin(Action::CreateDataset).is_none());
        }
        assert!(
            loaded(DatasetState::NotInitialized)
                .begin(Action::Upgrade)
                .is_none()
        );
        let mut running = upgrading();
        assert!(running.begin(Action::Upgrade).is_none());
    }

    #[test]
    fn a_completion_with_an_older_generation_is_discarded() {
        let mut startup = loaded(LEGACY);
        let stale = startup.generation();
        assert!(startup.begin(Action::Upgrade).is_some());
        let before = startup.screen().clone();
        startup.progress(stale, OperationStage::Migrating);
        let ready = Completion {
            status: Ok(status(DatasetState::Ready { schema: 3 })),
            error: None,
        };
        assert!(!startup.completed(stale, ready.clone()));
        startup.loaded(stale, Ok(status(DatasetState::Foreign)));
        assert_eq!(startup.screen(), &before);
        startup.completed(startup.generation(), ready);
        assert_eq!(startup.screen(), &Screen::Ready);
    }

    #[test]
    fn rollback_is_confirmed_only_by_an_inspection_of_the_original_version() {
        let mut startup = upgrading();
        startup.completed(startup.generation(), failed(BackendError::DiskFull, LEGACY));
        assert_eq!(
            startup.screen(),
            &Screen::UpgradeFailed {
                rollback_confirmed: true,
                stage: OperationStage::Migrating,
                failure: BackendError::DiskFull.into(),
            }
        );
        assert!(startup.begin(Action::RetryUpgrade).is_some());

        for after in [
            Ok(status(DatasetState::Damaged(DamageReason::IntegrityFailed))),
            Err(Failure::from(BackendError::Storage)),
        ] {
            let mut startup = upgrading();
            startup.completed(
                startup.generation(),
                Completion {
                    status: after,
                    error: Some(BackendError::Storage.into()),
                },
            );
            assert!(matches!(
                startup.screen(),
                Screen::UpgradeFailed {
                    rollback_confirmed: false,
                    ..
                }
            ));
            assert!(startup.begin(Action::RetryUpgrade).is_none());
        }
    }

    #[test]
    fn a_failed_pre_operation_backup_blocks_the_upgrade() {
        let mut startup = loaded(LEGACY);
        assert!(startup.begin(Action::Upgrade).is_some());
        startup.completed(
            startup.generation(),
            failed(BackendError::PreOperationBackupFailed, LEGACY),
        );
        assert_eq!(
            startup.screen(),
            &Screen::BackupBlocked {
                unchanged: true,
                failure: BackendError::PreOperationBackupFailed.into(),
            }
        );
        assert!(startup.begin(Action::RetryBackup).is_some());
    }

    #[test]
    fn a_failed_creation_stays_on_the_confirmation_with_the_reason() {
        let mut startup = loaded(DatasetState::NotInitialized);
        assert!(startup.begin(Action::CreateDataset).is_some());
        assert_eq!(startup.screen(), &Screen::Creating);
        startup.completed(
            startup.generation(),
            failed(BackendError::DiskFull, DatasetState::NotInitialized),
        );
        assert_eq!(
            startup.screen(),
            &Screen::NotInitialized {
                failure: Some(BackendError::DiskFull.into())
            }
        );
    }

    #[test]
    fn closing_while_backing_up_cancels_and_closes_after_the_job() {
        let mut startup = loaded(LEGACY);
        let Some(Job::Upgrade { cancel }) = startup.begin(Action::Upgrade) else {
            panic!("no upgrade job");
        };
        assert_eq!(startup.close_requested(), CloseDecision::Wait);
        assert!(cancel.is_cancelled());
        assert!(startup.completed(
            startup.generation(),
            failed(BackendError::Cancelled, LEGACY)
        ));
        assert_eq!(startup.screen(), &Screen::UpgradeRequired);
        assert_eq!(startup.close_requested(), CloseDecision::Close);
    }

    #[test]
    fn closing_while_upgrading_or_creating_waits_and_explains() {
        let mut creating = loaded(DatasetState::NotInitialized);
        assert!(creating.begin(Action::CreateDataset).is_some());
        for mut startup in [upgrading(), creating] {
            assert!(!startup.wait_explained());
            assert_eq!(startup.close_requested(), CloseDecision::Wait);
            assert!(startup.wait_explained());
        }
        assert_eq!(loaded(LEGACY).close_requested(), CloseDecision::Close);
    }

    #[test]
    fn enter_never_maps_to_create_or_upgrade() {
        for action in [
            Action::CreateDataset,
            Action::Upgrade,
            Action::RetryUpgrade,
            Action::RetryBackup,
        ] {
            assert!(!action.activates_on_enter(), "{action:?}");
        }
        assert!(Action::Close.activates_on_enter());
    }
}
