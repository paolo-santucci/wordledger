//! Pure state machine of the startup check (canon V139, V126): which screen is
//! shown, which job an owner action starts and what a completion means. No
//! widgets and no backend calls, so every rule is testable.

use wl_backend_api::{
    BackendError, CancelToken, CopyAsideReport, DamageReason, DatasetState, DatasetStatus,
    OperationStage,
};

use crate::messages::Failure;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Screen {
    /// The dataset has not been inspected yet.
    Checking,
    NotInitialized {
        failure: Option<Failure>,
    },
    Creating,
    /// The damaged store is being copied; `back` is shown again afterwards.
    CopyingAside {
        back: Box<Screen>,
    },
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
    RestoreBackup,
    CopyAside,
    ShowRecovery,
    /// Opens the backup setup from a blocked upgrade (canon V126).
    ChooseDestination,
}

/// A long operation the worker must run.
#[derive(Clone, Debug)]
pub enum Job {
    Create,
    Upgrade { cancel: CancelToken },
    CopyAside,
}

/// What the window must do when a copy aside has ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyEnd {
    Stay,
    /// The copy was the first step of a restore.
    Restore,
    Close,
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
    /// The damaged store copied by this window; creating needs it.
    copied: Option<CopyAsideReport>,
    /// Why the last recovery step failed.
    problem: Option<Failure>,
    restore_after_copy: bool,
    /// The second confirmation of a creation; `true` until it takes focus.
    confirm_create: Option<bool>,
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
            copied: None,
            problem: None,
            restore_after_copy: false,
            confirm_create: None,
        }
    }

    pub fn copied(&self) -> Option<&CopyAsideReport> {
        self.copied.as_ref()
    }

    pub fn problem(&self) -> Option<Failure> {
        self.problem
    }

    pub fn confirming_create(&self) -> bool {
        self.confirm_create.is_some()
    }

    /// True once per confirmation: its safe button takes the focus then.
    pub fn take_confirm_focus(&mut self) -> bool {
        self.confirm_create.as_mut().is_some_and(std::mem::take)
    }

    /// Whether the restore screen may open now; a damaged store is copied
    /// aside first (canon V139, V70).
    pub fn opens_restore(&self) -> bool {
        match &self.screen {
            Screen::NotInitialized { .. } => true,
            Screen::UpgradeFailed {
                rollback_confirmed: false,
                ..
            } => !self.needs_copy(),
            Screen::Blocked { .. } => self.replaceable_damage() && !self.needs_copy(),
            _ => false,
        }
    }

    fn damage(&self) -> Option<DamageReason> {
        match self.status.as_ref()?.state {
            DatasetState::Damaged(reason) => Some(reason),
            _ => None,
        }
    }

    /// Damage a restore or a new dataset may replace: never a damaged registry.
    fn replaceable_damage(&self) -> bool {
        self.damage()
            .is_some_and(|reason| reason != DamageReason::RegistryDamaged)
    }

    fn needs_copy(&self) -> bool {
        self.damage().is_some() && self.copied.is_none()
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
            (Screen::NotInitialized { .. }, Action::CreateDataset) => self.start_create(),
            (Screen::Blocked { .. }, Action::CreateDataset)
                if self.replaceable_damage() && !self.needs_copy() =>
            {
                self.confirm_create = Some(true);
                return None;
            }
            (Screen::Blocked { .. }, Action::CopyAside) if self.damage().is_some() => {
                self.start_copy(false)
            }
            (Screen::Blocked { .. }, Action::RestoreBackup)
                if self.replaceable_damage() && self.needs_copy() =>
            {
                self.start_copy(true)
            }
            (
                Screen::UpgradeFailed {
                    rollback_confirmed: false,
                    ..
                },
                Action::RestoreBackup,
            ) if self.needs_copy() => self.start_copy(true),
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
        Some(self.started(job))
    }

    /// The answer to the second confirmation of a creation.
    pub fn answer_create(&mut self, accepted: bool) -> Option<Job> {
        self.confirm_create.take()?;
        if !accepted {
            return None;
        }
        let job = self.start_create();
        Some(self.started(job))
    }

    fn started(&mut self, job: Job) -> Job {
        self.generation += 1;
        self.wait_explained = false;
        self.problem = None;
        job
    }

    fn start_create(&mut self) -> Job {
        self.screen = Screen::Creating;
        Job::Create
    }

    fn start_copy(&mut self, then_restore: bool) -> Job {
        self.restore_after_copy = then_restore;
        self.screen = Screen::CopyingAside {
            back: Box::new(self.screen.clone()),
        };
        Job::CopyAside
    }

    /// Applies the end of a copy aside.
    pub fn copied_aside(
        &mut self,
        generation: u64,
        result: Result<CopyAsideReport, Failure>,
    ) -> CopyEnd {
        let Screen::CopyingAside { back } = &self.screen else {
            return CopyEnd::Stay;
        };
        if generation != self.generation {
            return CopyEnd::Stay;
        }
        self.screen = (**back).clone();
        let restore = std::mem::take(&mut self.restore_after_copy) && result.is_ok();
        match result {
            Ok(report) => self.copied = Some(report),
            Err(failure) => self.problem = Some(failure),
        }
        if std::mem::take(&mut self.close_after_job) {
            CopyEnd::Close
        } else if restore {
            CopyEnd::Restore
        } else {
            CopyEnd::Stay
        }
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
                match &mut self.screen {
                    Screen::NotInitialized { failure } => *failure = error,
                    Screen::Blocked { .. } => self.problem = error,
                    _ => {}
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
            Screen::CopyingAside { .. } => {
                self.close_after_job = true;
                self.wait_explained = true;
            }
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

    fn copy_report() -> CopyAsideReport {
        CopyAsideReport {
            location_display: "/home/synthetic/quarantine/x".to_owned(),
            files: 3,
            bytes: 4096,
        }
    }

    const BROKEN: DatasetState = DatasetState::Damaged(DamageReason::Truncated);

    #[test]
    fn creating_over_damage_needs_a_copy_and_a_second_confirmation() {
        let mut startup = loaded(BROKEN);
        assert!(startup.begin(Action::CreateDataset).is_none());
        assert!(!startup.confirming_create(), "nothing is copied yet");

        assert!(matches!(
            startup.begin(Action::CopyAside),
            Some(Job::CopyAside)
        ));
        let failed = Err(Failure::from(BackendError::DiskFull));
        assert_eq!(
            startup.copied_aside(startup.generation(), failed),
            CopyEnd::Stay
        );
        assert_eq!(startup.problem(), Some(BackendError::DiskFull.into()));
        assert!(startup.begin(Action::CreateDataset).is_none());
        assert!(!startup.confirming_create(), "the copy failed");

        startup.begin(Action::CopyAside);
        startup.copied_aside(startup.generation(), Ok(copy_report()));
        assert!(startup.begin(Action::CreateDataset).is_none());
        assert!(startup.confirming_create());
        assert!(startup.answer_create(false).is_none());
        assert_eq!(startup.screen(), &Screen::Blocked { state: BROKEN });
        assert!(startup.answer_create(true).is_none(), "nothing was asked");

        startup.begin(Action::CreateDataset);
        assert!(matches!(startup.answer_create(true), Some(Job::Create)));
        assert_eq!(startup.screen(), &Screen::Creating);
    }

    #[test]
    fn restoring_over_damage_copies_it_aside_first() {
        let mut startup = loaded(BROKEN);
        assert!(!startup.opens_restore());
        assert!(matches!(
            startup.begin(Action::RestoreBackup),
            Some(Job::CopyAside)
        ));
        assert_eq!(
            startup.copied_aside(startup.generation(), Ok(copy_report())),
            CopyEnd::Restore
        );
        assert!(startup.opens_restore());
    }

    #[test]
    fn a_damaged_registry_only_allows_a_copy_aside() {
        let mut startup = loaded(DatasetState::Damaged(DamageReason::RegistryDamaged));
        assert!(startup.begin(Action::RestoreBackup).is_none());
        assert!(!startup.opens_restore());
        assert!(startup.begin(Action::CopyAside).is_some());
        startup.copied_aside(startup.generation(), Ok(copy_report()));
        assert!(startup.begin(Action::CreateDataset).is_none());
        assert!(!startup.confirming_create());
        assert!(!startup.opens_restore());
    }

    #[test]
    fn closing_during_a_copy_aside_waits_for_it() {
        let mut startup = loaded(BROKEN);
        startup.begin(Action::CopyAside);
        assert_eq!(startup.close_requested(), CloseDecision::Wait);
        assert_eq!(
            startup.copied_aside(startup.generation(), Ok(copy_report())),
            CopyEnd::Close
        );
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
