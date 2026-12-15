//! Pure state of the backup screens (canon V37, V85, V86, V124): the drafts,
//! what an owner action asks of the backend and what an answer means. No
//! widgets and no backend calls.

use std::path::PathBuf;

use wl_backend_api::{
    AddDestination, BackupOverview, BackupRunReport, CancelToken, DestinationId, DestinationKind,
    EncryptionSetting, OnboardingState, OperationStage, RunOutcome, UserConfirmed,
};

use crate::messages::Failure;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Page {
    #[default]
    Home,
    Protection,
}

/// How the owner gives the backups an encryption key.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    NewIdentity,
    PublicKey,
}

/// The part of the screen a change belongs to, where its refusal is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Destination,
    Removal,
    Identity,
    PublicKey,
    Encryption,
    Schedule,
    Defer,
}

/// What an owner does on these screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Open(Page),
    SetUpLater,
    AddDestination,
    CreateIdentity,
    UsePublicKey,
    TurnEncryptionOff,
    KeepEncryption,
    AcceptPlaintext,
    Schedule(u16),
    Remove(DestinationId, i64),
    RunNow,
    /// A new full run: M2 retries no single destination.
    Retry,
    CancelRun,
    Reload,
}

/// What the backend is asked to do.
#[derive(Debug)]
pub enum Request {
    Overview,
    AddDestination(AddDestination),
    Remove { id: DestinationId, revision: i64 },
    CreateIdentity { save_to: PathBuf, revision: i64 },
    UsePublicKey { recipient: String, revision: i64 },
    Plaintext { revision: i64 },
    Schedule { hours: u16, revision: i64 },
    Defer,
    Run,
}

/// What the worker reports.
pub enum BackupEvent {
    Overview(Result<Box<BackupOverview>, Failure>),
    Saved(Step, Result<(), Failure>),
    /// A run began, asked for by the owner or by the schedule.
    Started(CancelToken),
    Stage(OperationStage),
    Finished(Result<BackupRunReport, Failure>),
}

/// The typed, not yet accepted values.
pub struct Form {
    pub label: String,
    pub path: String,
    pub kind: DestinationKind,
    pub separate_storage: bool,
    pub method: Method,
    pub identity_path: String,
    pub public_key: String,
    pub stored_separately: bool,
}

impl Default for Form {
    fn default() -> Self {
        Self {
            label: String::new(),
            path: String::new(),
            kind: DestinationKind::Local,
            separate_storage: false,
            method: Method::default(),
            identity_path: String::new(),
            public_key: String::new(),
            stored_separately: false,
        }
    }
}

/// A run asked for or under way.
#[derive(Default)]
pub struct Run {
    cancel: Option<CancelToken>,
    pub stage: Option<OperationStage>,
}

#[derive(Default)]
pub struct BackupState {
    pub overview: Option<Result<Box<BackupOverview>, Failure>>,
    pub form: Form,
    pub page: Page,
    pub run: Option<Run>,
    /// A settings change is waiting for its answer.
    pub saving: bool,
    pub problem: Option<(Step, Failure)>,
    /// The end of the latest run seen by this window.
    pub outcome: Option<Result<RunOutcome, Failure>>,
    /// An identity file was created since the window opened.
    pub identity_created: bool,
    focus_problem: bool,
    confirm_plaintext: Option<PlaintextWarning>,
    introduced: bool,
    cancel_requested: bool,
    close_after_run: bool,
}

#[derive(Clone, Copy)]
struct PlaintextWarning {
    focus_pending: bool,
}

impl BackupState {
    pub fn current(&self) -> Option<&BackupOverview> {
        self.overview.as_ref()?.as_deref().ok()
    }

    pub fn busy(&self) -> bool {
        self.saving || self.run.is_some()
    }

    pub fn confirming_plaintext(&self) -> bool {
        self.confirm_plaintext.is_some()
    }

    /// True once per warning: its safe button takes the focus then.
    pub fn take_warning_focus(&mut self) -> bool {
        self.confirm_plaintext
            .as_mut()
            .is_some_and(|warning| std::mem::take(&mut warning.focus_pending))
    }

    /// True once after a refusal: the refused field takes the focus then.
    pub fn take_problem_focus(&mut self, step: Step) -> bool {
        self.problem(step).is_some() && std::mem::take(&mut self.focus_problem)
    }

    pub fn problem(&self, step: Step) -> Option<Failure> {
        self.problem
            .filter(|(refused, _)| *refused == step)
            .map(|(_, failure)| failure)
    }

    /// Onboarding is shown until the backend calls the setup complete.
    pub fn setting_up(&self) -> bool {
        self.current()
            .is_some_and(|overview| overview.settings.onboarding != OnboardingState::Configured)
    }

    pub fn can_add_destination(&self) -> bool {
        let form = &self.form;
        !self.busy()
            && form.separate_storage
            && !form.label.trim().is_empty()
            && !form.path.is_empty()
    }

    pub fn act(&mut self, action: Action) -> Option<Request> {
        match action {
            Action::Open(page) => self.page = page,
            Action::KeepEncryption => self.confirm_plaintext = None,
            Action::TurnEncryptionOff => {
                self.confirm_plaintext = Some(PlaintextWarning {
                    focus_pending: true,
                });
            }
            Action::CancelRun => self.cancel_run(),
            Action::Reload => return Some(Request::Overview),
            Action::RunNow | Action::Retry => return self.start_run(),
            Action::SetUpLater if !self.setting_up() => self.page = Page::Home,
            _ => return self.change(action),
        }
        None
    }

    fn start_run(&mut self) -> Option<Request> {
        if self.busy() {
            return None;
        }
        self.run = Some(Run::default());
        self.outcome = None;
        Some(Request::Run)
    }

    fn cancel_run(&mut self) {
        let Some(run) = &self.run else {
            return;
        };
        match &run.cancel {
            Some(cancel) => cancel.cancel(),
            // Not started yet: cancelled as soon as its token arrives.
            None => self.cancel_requested = true,
        }
    }

    /// A settings change, one at a time and never during a run.
    fn change(&mut self, action: Action) -> Option<Request> {
        if self.busy() {
            return None;
        }
        let request = self.request(action)?;
        self.saving = true;
        self.problem = None;
        Some(request)
    }

    fn request(&mut self, action: Action) -> Option<Request> {
        let revision = self.current()?.settings.revision;
        let form = &self.form;
        Some(match action {
            Action::SetUpLater => Request::Defer,
            Action::AddDestination if self.can_add_destination() => {
                Request::AddDestination(AddDestination {
                    label: form.label.clone(),
                    path: PathBuf::from(&form.path),
                    kind: form.kind,
                    separate_storage: UserConfirmed::by_owner(),
                })
            }
            Action::CreateIdentity if !form.identity_path.is_empty() => Request::CreateIdentity {
                save_to: PathBuf::from(&form.identity_path),
                revision,
            },
            Action::UsePublicKey if !form.public_key.trim().is_empty() => Request::UsePublicKey {
                recipient: form.public_key.clone(),
                revision,
            },
            Action::AcceptPlaintext => {
                self.confirm_plaintext.take()?;
                Request::Plaintext { revision }
            }
            Action::Schedule(hours) => Request::Schedule { hours, revision },
            Action::Remove(id, revision) => Request::Remove { id, revision },
            _ => return None,
        })
    }

    /// `true` means a deferred close is now due.
    pub fn apply(&mut self, event: BackupEvent) -> bool {
        match event {
            BackupEvent::Overview(overview) => self.show(overview),
            BackupEvent::Saved(step, result) => self.saved(step, result),
            BackupEvent::Started(cancel) => self.started(cancel),
            BackupEvent::Stage(stage) => {
                if let Some(run) = &mut self.run {
                    run.stage = Some(stage);
                }
            }
            BackupEvent::Finished(result) => {
                self.run = None;
                self.cancel_requested = false;
                self.outcome = Some(result.map(|report| report.outcome));
                return std::mem::take(&mut self.close_after_run);
            }
        }
        false
    }

    /// The first overview of a profile that chose nothing opens the setup.
    fn show(&mut self, overview: Result<Box<BackupOverview>, Failure>) {
        if let Ok(overview) = &overview
            && !std::mem::replace(&mut self.introduced, true)
            && overview.settings.onboarding == OnboardingState::NotStarted
        {
            self.page = Page::Protection;
        }
        if let Ok(overview) = &overview
            && overview.settings.encryption != EncryptionSetting::Recipient
        {
            self.identity_created = false;
        }
        self.overview = Some(overview);
    }

    fn saved(&mut self, step: Step, result: Result<(), Failure>) {
        self.saving = false;
        if let Err(failure) = result {
            self.problem = Some((step, failure));
            self.focus_problem = true;
            return;
        }
        self.problem = None;
        let form = &mut self.form;
        match step {
            Step::Destination => {
                form.label.clear();
                form.path.clear();
                form.separate_storage = false;
            }
            Step::Identity => {
                form.identity_path.clear();
                form.stored_separately = false;
                self.identity_created = true;
            }
            Step::PublicKey => {
                form.public_key.clear();
                self.identity_created = false;
            }
            Step::Defer => self.page = Page::Home,
            Step::Removal | Step::Encryption | Step::Schedule => {}
        }
    }

    fn started(&mut self, cancel: CancelToken) {
        if self.cancel_requested {
            cancel.cancel();
        }
        let run = self.run.get_or_insert_default();
        run.cancel = Some(cancel);
        self.outcome = None;
    }

    /// Whether the window must wait: a run is asked to stop first.
    pub fn close_requested(&mut self) -> bool {
        if self.run.is_none() {
            return false;
        }
        self.cancel_run();
        self.close_after_run = true;
        true
    }
}
#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use wl_backend_api::{
        BackendError, BackupHealth, BackupSettingsView, BackupTrigger, CopyStatus, DestinationKind,
        DestinationStatus, PathRejection, RecordId, RemoteStatus,
    };

    pub(crate) fn destination(copy: CopyStatus, kind: DestinationKind) -> DestinationStatus {
        DestinationStatus {
            id: DestinationId(RecordId::from_bytes([1; 16])),
            label: "Drive".to_owned(),
            path_display: "/synthetic/drive".to_owned(),
            kind,
            copy,
            remote: match kind {
                DestinationKind::Synced => RemoteStatus::Unknown,
                _ => RemoteStatus::NotApplicable,
            },
            last_verified_at: None,
            revision: 4,
        }
    }

    pub(crate) fn overview(health: BackupHealth) -> BackupOverview {
        BackupOverview {
            settings: BackupSettingsView {
                revision: 7,
                ..BackupSettingsView::default()
            },
            destinations: Vec::new(),
            health,
            last_run: None,
            last_verified_at: None,
            next_due_at: None,
            overdue: false,
            missed_runs: 0,
        }
    }

    pub(crate) fn configured(copy: CopyStatus) -> BackupOverview {
        let mut overview = overview(BackupHealth::NeverVerified);
        overview.settings.onboarding = OnboardingState::Configured;
        overview.settings.encryption = EncryptionSetting::Recipient;
        overview.destinations = vec![destination(copy, DestinationKind::Local)];
        overview
    }

    pub(crate) fn report() -> BackupRunReport {
        let at = || {
            String::from("2027-01-20T12:00:00.000Z")
                .try_into()
                .expect("a fixed timestamp")
        };
        BackupRunReport {
            linked_content_missing: Vec::new(),
            id: wl_backend_api::BackupRunId(RecordId::from_bytes([2; 16])),
            trigger: BackupTrigger::Manual,
            started_at: at(),
            finished_at: at(),
            outcome: RunOutcome::Succeeded,
            copies: Vec::new(),
        }
    }

    pub(crate) fn loaded(overview: BackupOverview) -> BackupState {
        let mut state = BackupState::default();
        state.apply(BackupEvent::Overview(Ok(Box::new(overview))));
        state
    }

    #[test]
    fn plaintext_is_chosen_only_after_the_warned_confirmation() {
        let mut state = loaded(overview(BackupHealth::NotConfigured));

        assert!(state.act(Action::TurnEncryptionOff).is_none());
        assert!(state.confirming_plaintext());
        assert!(state.act(Action::KeepEncryption).is_none());
        assert!(!state.confirming_plaintext());
        assert!(
            state.act(Action::AcceptPlaintext).is_none(),
            "no warning shown"
        );

        state.act(Action::TurnEncryptionOff);
        assert!(matches!(
            state.act(Action::AcceptPlaintext),
            Some(Request::Plaintext { revision: 7 })
        ));
    }

    #[test]
    fn a_destination_needs_a_path_a_name_and_the_separate_storage_statement() {
        let mut state = loaded(overview(BackupHealth::NotConfigured));
        state.form.label = "Drive".to_owned();
        state.form.path = "/synthetic/drive".to_owned();
        assert!(state.act(Action::AddDestination).is_none());

        state.form.separate_storage = true;
        let Some(Request::AddDestination(request)) = state.act(Action::AddDestination) else {
            panic!("expected a destination request");
        };
        assert_eq!(request.path.to_str(), Some("/synthetic/drive"));

        // A refusal keeps the draft; a success clears it.
        let refused = Failure::from(BackendError::DestinationRejected(PathRejection::Missing));
        state.apply(BackupEvent::Saved(Step::Destination, Err(refused)));
        assert_eq!(state.form.path, "/synthetic/drive");
        assert_eq!(state.problem(Step::Destination), Some(refused));
        state.act(Action::AddDestination);
        state.apply(BackupEvent::Saved(Step::Destination, Ok(())));
        assert!(state.form.path.is_empty() && !state.form.separate_storage);
    }

    #[test]
    fn closing_during_a_backup_cancels_it_and_waits_for_its_end() {
        let mut state = loaded(configured(CopyStatus::Pending));
        assert!(!state.close_requested());
        assert!(matches!(state.act(Action::RunNow), Some(Request::Run)));
        assert!(state.act(Action::RunNow).is_none(), "one run at a time");

        assert!(state.close_requested());
        let cancel = CancelToken::default();
        state.apply(BackupEvent::Started(cancel.clone()));
        assert!(cancel.is_cancelled());
        let cancelled = Err(Failure::from(BackendError::Cancelled));
        assert!(state.apply(BackupEvent::Finished(cancelled)));
        assert!(!state.close_requested());
    }

    #[test]
    fn a_first_run_opens_the_setup_once_and_deferring_returns_home() {
        let mut state = loaded(overview(BackupHealth::NotConfigured));
        assert_eq!(state.page, Page::Protection);
        assert!(matches!(
            state.act(Action::SetUpLater),
            Some(Request::Defer)
        ));
        state.apply(BackupEvent::Saved(Step::Defer, Ok(())));
        assert_eq!(state.page, Page::Home);
        state.apply(BackupEvent::Overview(Ok(Box::new(overview(
            BackupHealth::NotConfigured,
        )))));
        assert_eq!(state.page, Page::Home);
    }
}
