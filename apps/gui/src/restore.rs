//! Pure state of the restore screen (canon V70): choose an archive, verify it,
//! review it, then activate or discard. No widgets and no backend calls.

use std::path::PathBuf;

use wl_backend_api::{
    ActivationReport, ArchiveRejection, BackendError, CancelToken, OperationStage, StageRestore,
    StagedRestore, StagedRestoreId,
};

use crate::messages::Failure;

/// What an owner does on this screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Verify,
    CancelVerification,
    /// Also the retry after a refused pre-operation backup.
    Activate,
    /// Leaves the screen; a staged archive is discarded first.
    Cancel,
    Continue,
}

/// What the backend is asked to do. A staged restore belongs to the backend
/// instance that staged it, so all three go to the same worker.
#[derive(Debug)]
pub enum Request {
    Stage {
        request: StageRestore,
        cancel: CancelToken,
    },
    Activate(StagedRestoreId),
    Discard(StagedRestoreId),
}

/// What the worker reports.
pub enum RestoreEvent {
    Stage(OperationStage),
    Staged(Result<Box<StagedRestore>, Failure>),
    Activated(Result<Box<ActivationReport>, Failure>),
    Discarded(Result<(), Failure>),
}

/// What the window must do next.
#[derive(Debug)]
pub enum Effect {
    Send(Request),
    /// Close this screen.
    Leave,
    /// Close this screen and inspect the dataset again.
    Reload,
    CloseWindow,
}

#[derive(Default)]
pub enum Phase {
    #[default]
    Choose,
    Verifying {
        stage: OperationStage,
        cancel: CancelToken,
    },
    Review(Box<StagedRestore>),
    Activating {
        staged: Box<StagedRestore>,
        stage: OperationStage,
    },
    Discarding(Box<StagedRestore>),
    Activated(Box<ActivationReport>),
}

#[derive(Default)]
pub struct RestoreState {
    pub archive: String,
    /// The path of the identity file, never its contents.
    pub identity: String,
    phase: Phase,
    problem: Option<Failure>,
    /// The safe default takes the focus once after each change of phase.
    focus_default: bool,
    focus_identity: bool,
    /// An activation was asked for, so the data may have changed.
    attempted: bool,
    /// The owner gave up on the running verification.
    abandoned: bool,
    closing: bool,
}

impl RestoreState {
    pub fn open() -> Self {
        Self {
            focus_default: true,
            ..Self::default()
        }
    }

    pub fn phase(&self) -> &Phase {
        &self.phase
    }

    pub fn problem(&self) -> Option<Failure> {
        self.problem
    }

    pub fn take_default_focus(&mut self) -> bool {
        std::mem::take(&mut self.focus_default)
    }

    pub fn take_identity_focus(&mut self) -> bool {
        std::mem::take(&mut self.focus_identity)
    }

    pub fn act(&mut self, action: Action) -> Option<Effect> {
        match (&self.phase, action) {
            (Phase::Choose, Action::Verify) => self.verify(),
            (Phase::Verifying { cancel, .. }, Action::CancelVerification) => {
                cancel.cancel();
                self.abandoned = true;
                None
            }
            (Phase::Review(_), Action::Activate) => self.activate(),
            (Phase::Review(_), Action::Cancel) => self.discard(),
            (Phase::Choose, Action::Cancel) | (Phase::Activated(_), Action::Continue) => {
                Some(self.leave())
            }
            _ => None,
        }
    }

    fn verify(&mut self) -> Option<Effect> {
        if self.archive.is_empty() {
            return None;
        }
        let cancel = CancelToken::default();
        let request = StageRestore {
            archive: PathBuf::from(&self.archive),
            identity: (!self.identity.is_empty()).then(|| PathBuf::from(&self.identity)),
        };
        self.problem = None;
        self.abandoned = false;
        self.enter(Phase::Verifying {
            stage: OperationStage::WaitingForLock,
            cancel: cancel.clone(),
        });
        Some(Effect::Send(Request::Stage { request, cancel }))
    }

    fn activate(&mut self) -> Option<Effect> {
        let Phase::Review(staged) = std::mem::take(&mut self.phase) else {
            return None;
        };
        let id = staged.id;
        self.problem = None;
        self.attempted = true;
        self.enter(Phase::Activating {
            staged,
            stage: OperationStage::WaitingForLock,
        });
        Some(Effect::Send(Request::Activate(id)))
    }

    fn discard(&mut self) -> Option<Effect> {
        let Phase::Review(staged) = std::mem::take(&mut self.phase) else {
            return None;
        };
        let id = staged.id;
        self.enter(Phase::Discarding(staged));
        Some(Effect::Send(Request::Discard(id)))
    }

    /// Forgets the paths too: nothing is kept after leaving (canon C92).
    fn leave(&mut self) -> Effect {
        let attempted = self.attempted;
        *self = Self::open();
        if attempted {
            Effect::Reload
        } else {
            Effect::Leave
        }
    }

    fn enter(&mut self, phase: Phase) {
        self.phase = phase;
        self.focus_default = true;
    }

    pub fn apply(&mut self, event: RestoreEvent) -> Option<Effect> {
        match event {
            RestoreEvent::Stage(found) => {
                if let Phase::Verifying { stage, .. } | Phase::Activating { stage, .. } =
                    &mut self.phase
                {
                    *stage = found;
                }
                None
            }
            RestoreEvent::Staged(result) => self.staged(result),
            RestoreEvent::Activated(result) => self.activated(result),
            RestoreEvent::Discarded(result) => self.discarded(result),
        }
    }

    fn staged(&mut self, result: Result<Box<StagedRestore>, Failure>) -> Option<Effect> {
        match result {
            Ok(staged) => {
                self.enter(Phase::Review(staged));
                (self.abandoned || self.closing)
                    .then(|| self.discard())
                    .flatten()
            }
            Err(failure) => {
                self.enter(Phase::Choose);
                if !self.abandoned {
                    self.refused(failure);
                }
                self.closing.then_some(Effect::CloseWindow)
            }
        }
    }

    /// Keeps the typed paths, so the owner can correct them.
    fn refused(&mut self, failure: Failure) {
        use ArchiveRejection as A;
        self.problem = Some(failure);
        self.focus_identity = matches!(
            failure,
            Failure::Backend(BackendError::ArchiveRejected(
                A::DecryptionFailed | A::IdentityUnreadable
            ))
        );
        self.focus_default = !self.focus_identity;
    }

    /// The backend keeps the review after a failure before the staged store is
    /// written; a rejected staging and any later failure end it.
    fn activated(&mut self, result: Result<Box<ActivationReport>, Failure>) -> Option<Effect> {
        let Phase::Activating { staged, stage } = std::mem::take(&mut self.phase) else {
            return None;
        };
        let failure = match result {
            Ok(report) => {
                self.enter(Phase::Activated(report));
                return self.closing.then_some(Effect::CloseWindow);
            }
            Err(failure) => failure,
        };
        let rejected = matches!(failure, Failure::Backend(BackendError::ArchiveRejected(_)));
        if rejected || stage == OperationStage::Activating {
            self.enter(Phase::Choose);
            self.refused(failure);
            return self.closing.then_some(Effect::CloseWindow);
        }
        self.problem = Some(failure);
        self.enter(Phase::Review(staged));
        self.closing.then(|| self.discard()).flatten()
    }

    fn discarded(&mut self, result: Result<(), Failure>) -> Option<Effect> {
        let Phase::Discarding(staged) = std::mem::take(&mut self.phase) else {
            return None;
        };
        // What stays behind is deleted at the next start.
        if self.closing {
            return Some(Effect::CloseWindow);
        }
        if let Err(failure) = result
            && failure != Failure::from(BackendError::InvalidValue)
        {
            self.problem = Some(failure);
            self.enter(Phase::Review(staged));
            return None;
        }
        if self.abandoned {
            self.abandoned = false;
            self.enter(Phase::Choose);
            return None;
        }
        Some(self.leave())
    }

    /// Whether the window must wait, and what to ask before it closes.
    pub fn close_requested(&mut self) -> (bool, Option<Effect>) {
        let effect = match &self.phase {
            Phase::Choose | Phase::Activated(_) => return (false, None),
            Phase::Verifying { cancel, .. } => {
                cancel.cancel();
                None
            }
            Phase::Review(_) => self.discard(),
            Phase::Activating { .. } | Phase::Discarding(_) => None,
        };
        self.closing = true;
        (true, effect)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use wl_backend_api::RecordId;

    pub(crate) fn staged() -> Box<StagedRestore> {
        let mut staged = StagedRestore {
            id: StagedRestoreId(RecordId::from_bytes([3; 16])),
            created_at: String::from("2027-01-20T12:00:00.000Z")
                .try_into()
                .expect("a fixed timestamp"),
            schema_version: 3,
            synthetic: true,
            summary: Default::default(),
            encrypted: true,
            active_dataset_present: true,
            writes_since_last_backup: true,
        };
        staged.summary.counts.client = 2;
        Box::new(staged)
    }

    pub(crate) fn reviewing() -> RestoreState {
        let mut state = verifying();
        state.apply(RestoreEvent::Staged(Ok(staged())));
        state
    }

    fn verifying() -> RestoreState {
        let mut state = RestoreState {
            archive: "/synthetic/archive.zip.age".to_owned(),
            identity: "/synthetic/identity.txt".to_owned(),
            ..RestoreState::default()
        };
        assert!(matches!(
            state.act(Action::Verify),
            Some(Effect::Send(Request::Stage { .. }))
        ));
        state
    }

    #[test]
    fn cancelling_the_review_discards_the_staging_and_then_leaves() {
        let mut state = reviewing();
        let id = staged().id;
        assert!(matches!(
            state.act(Action::Cancel),
            Some(Effect::Send(Request::Discard(found))) if found == id
        ));
        assert!(state.act(Action::Activate).is_none());
        assert!(matches!(
            state.apply(RestoreEvent::Discarded(Ok(()))),
            Some(Effect::Leave)
        ));
        assert!(state.archive.is_empty() && state.identity.is_empty());
    }

    #[test]
    fn a_rejected_archive_keeps_the_paths_and_focuses_the_identity_field() {
        let mut state = verifying();
        let failure = Failure::from(BackendError::ArchiveRejected(
            ArchiveRejection::DecryptionFailed,
        ));
        assert!(state.apply(RestoreEvent::Staged(Err(failure))).is_none());
        assert!(matches!(state.phase(), Phase::Choose));
        assert_eq!(state.problem(), Some(failure));
        assert!(state.take_identity_focus());
        assert!(!state.archive.is_empty());
    }

    #[test]
    fn cancelling_the_verification_discards_a_late_staging() {
        let mut state = verifying();
        let Phase::Verifying { cancel, .. } = state.phase() else {
            panic!("not verifying");
        };
        let cancel = cancel.clone();
        assert!(state.act(Action::CancelVerification).is_none());
        assert!(cancel.is_cancelled());
        assert!(matches!(
            state.apply(RestoreEvent::Staged(Ok(staged()))),
            Some(Effect::Send(Request::Discard(_)))
        ));
        assert!(state.apply(RestoreEvent::Discarded(Ok(()))).is_none());
        assert!(matches!(state.phase(), Phase::Choose));
    }

    #[test]
    fn a_refused_pre_operation_backup_keeps_the_review_for_a_retry() {
        let mut state = reviewing();
        state.act(Action::Activate);
        state.apply(RestoreEvent::Stage(OperationStage::PreOperationBackup));
        let failure = Failure::from(BackendError::PreOperationBackupFailed);
        state.apply(RestoreEvent::Activated(Err(failure)));
        assert!(matches!(state.phase(), Phase::Review(_)));
        assert!(matches!(
            state.act(Action::Activate),
            Some(Effect::Send(Request::Activate(_)))
        ));
    }

    #[test]
    fn a_failure_after_the_commit_boundary_ends_the_review() {
        let mut state = reviewing();
        state.act(Action::Activate);
        state.apply(RestoreEvent::Stage(OperationStage::Activating));
        state.apply(RestoreEvent::Activated(Err(Failure::from(
            BackendError::Storage,
        ))));
        assert!(matches!(state.phase(), Phase::Choose));
        // The data may differ now: leaving reads it again.
        assert!(matches!(state.act(Action::Cancel), Some(Effect::Reload)));
    }

    #[test]
    fn closing_during_the_review_discards_before_the_window_closes() {
        let mut state = reviewing();
        let (wait, effect) = state.close_requested();
        assert!(wait);
        assert!(matches!(effect, Some(Effect::Send(Request::Discard(_)))));
        assert!(matches!(
            state.apply(RestoreEvent::Discarded(Ok(()))),
            Some(Effect::CloseWindow)
        ));
        assert!(!state.close_requested().0);
    }

    #[test]
    fn closing_during_activation_waits_for_its_end() {
        let mut state = reviewing();
        state.act(Action::Activate);
        assert!(state.close_requested().0);
        let failure = Err(Failure::from(BackendError::Busy));
        // The review survived, so it is discarded before closing.
        assert!(matches!(
            state.apply(RestoreEvent::Activated(failure)),
            Some(Effect::Send(Request::Discard(_)))
        ));
    }
}
