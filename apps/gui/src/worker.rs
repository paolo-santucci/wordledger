//! The one thread that owns the backend. Commands are serialized here, so a
//! long operation never blocks drawing.

use std::sync::mpsc::Receiver;

use wl_backend_api::{
    AccessMode, Backend, BackendError, CancelToken, DatasetAdmin, DatasetState, DatasetStatus,
    DemoRecord, ExternalInterface, Language, OperationStage, PolicyAdmin, PolicyRecord,
    PreferenceAdmin, ProgressSink, UserConfirmed,
};

use crate::messages::Failure;
use crate::startup::Completion;

/// The complete state the main window renders. The worker re-reads it after
/// every command, so a revision conflict simply produces a newer snapshot.
pub struct Snapshot {
    pub demo: Result<DemoRecord, Failure>,
    pub cli: Result<PolicyRecord, Failure>,
    pub mcp: Result<PolicyRecord, Failure>,
}

/// Outcome of the command that produced the snapshot. `None` means the
/// snapshot came from initial load or a successful read-only action.
#[derive(Clone, Copy)]
pub enum Notice {
    Saved,
    DemoConflict,
    PolicyConflict,
    Failed(Failure),
}

pub enum Command {
    Increment {
        expected_revision: i64,
    },
    SetPolicy {
        interface: ExternalInterface,
        desired: AccessMode,
        expected_revision: i64,
        confirmed: bool,
    },
    /// Sent only after the owner chose it on the confirmation screen.
    Create {
        generation: u64,
    },
    /// Sent only after the owner chose it on an upgrade screen.
    Upgrade {
        generation: u64,
        cancel: CancelToken,
    },
}

pub enum Event {
    Loaded {
        generation: u64,
        language: Option<Language>,
        status: Result<DatasetStatus, Failure>,
    },
    Progress {
        generation: u64,
        stage: OperationStage,
    },
    Completed {
        generation: u64,
        completion: Completion,
    },
    State {
        snapshot: Snapshot,
        notice: Option<Notice>,
    },
}

/// Delivers an event to the UI thread.
pub type Emit = dyn Fn(Event) + Send + Sync;

struct Progress<'a> {
    generation: u64,
    emit: &'a Emit,
}

impl ProgressSink for Progress<'_> {
    fn stage(&self, stage: OperationStage) {
        (self.emit)(Event::Progress {
            generation: self.generation,
            stage,
        });
    }
}

/// Inspects the dataset, then serves commands until the UI goes away. Nothing
/// is created or migrated without the matching command.
pub fn run<B>(backend: &B, generation: u64, commands: &Receiver<Command>, emit: &Emit)
where
    B: Backend + PolicyAdmin + DatasetAdmin + PreferenceAdmin,
{
    let status = backend.dataset_status().map_err(Failure::from);
    let ready = is_ready(&status);
    emit(Event::Loaded {
        generation,
        language: backend.language().ok(),
        status,
    });
    if ready {
        send_state(backend, emit, None);
    }
    while let Ok(command) = commands.recv() {
        execute(backend, command, emit);
    }
}

fn execute<B>(backend: &B, command: Command, emit: &Emit)
where
    B: Backend + PolicyAdmin + DatasetAdmin,
{
    match command {
        Command::Increment { expected_revision } => {
            let notice = match backend.increment_demo(expected_revision) {
                Ok(_) => None,
                Err(BackendError::Conflict) => Some(Notice::DemoConflict),
                Err(error) => Some(Notice::Failed(Failure::from(error))),
            };
            send_state(backend, emit, notice);
        }
        Command::SetPolicy {
            interface,
            desired,
            expected_revision,
            confirmed,
        } => {
            let notice = match backend.set_policy(interface, desired, expected_revision, confirmed)
            {
                Ok(_) => Some(Notice::Saved),
                Err(BackendError::Conflict) => Some(Notice::PolicyConflict),
                Err(error) => Some(Notice::Failed(Failure::from(error))),
            };
            send_state(backend, emit, notice);
        }
        Command::Create { generation } => {
            let error = backend.create_dataset(UserConfirmed::by_owner()).err();
            finish(backend, generation, error, emit);
        }
        Command::Upgrade { generation, cancel } => {
            let progress = Progress { generation, emit };
            let error = backend
                .upgrade_dataset(UserConfirmed::by_owner(), &progress, &cancel)
                .err();
            finish(backend, generation, error, emit);
        }
    }
}

/// Ends a job with a fresh inspection: only that proves what the data is now.
fn finish<B>(backend: &B, generation: u64, error: Option<BackendError>, emit: &Emit)
where
    B: Backend + PolicyAdmin + DatasetAdmin,
{
    let status = backend.dataset_status().map_err(Failure::from);
    let ready = is_ready(&status);
    emit(Event::Completed {
        generation,
        completion: Completion {
            status,
            error: error.map(Failure::from),
        },
    });
    if ready {
        send_state(backend, emit, None);
    }
}

fn is_ready(status: &Result<DatasetStatus, Failure>) -> bool {
    matches!(
        status,
        Ok(DatasetStatus {
            state: DatasetState::Ready { .. },
            ..
        })
    )
}

fn send_state<B: Backend + PolicyAdmin>(backend: &B, emit: &Emit, notice: Option<Notice>) {
    let policy = |interface| backend.policy(interface).map_err(Failure::from);
    emit(Event::State {
        snapshot: Snapshot {
            demo: backend.read_demo().map_err(Failure::from),
            cli: policy(ExternalInterface::Cli),
            mcp: policy(ExternalInterface::Mcp),
        },
        notice,
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::startup::tests::{LEGACY, status};
    use std::sync::{Mutex, mpsc};
    use wl_backend_api::{CopyAsideReport, UpgradeReport};

    /// Records which dataset operations the worker asked for.
    struct FakeOwner {
        state: Mutex<DatasetState>,
        calls: Mutex<Vec<&'static str>>,
    }

    impl FakeOwner {
        fn new(state: DatasetState) -> Self {
            Self {
                state: Mutex::new(state),
                calls: Mutex::default(),
            }
        }

        fn calls(&self) -> Vec<&'static str> {
            self.calls.lock().unwrap().clone()
        }

        fn call(&self, name: &'static str) {
            self.calls.lock().unwrap().push(name);
        }
    }

    impl DatasetAdmin for FakeOwner {
        fn dataset_status(&self) -> wl_backend_api::Result<DatasetStatus> {
            Ok(status(*self.state.lock().unwrap()))
        }

        fn create_dataset(&self, _: UserConfirmed) -> wl_backend_api::Result<DatasetStatus> {
            self.call("create");
            *self.state.lock().unwrap() = DatasetState::Ready { schema: 3 };
            self.dataset_status()
        }

        fn upgrade_dataset(
            &self,
            _: UserConfirmed,
            progress: &dyn ProgressSink,
            cancel: &CancelToken,
        ) -> wl_backend_api::Result<UpgradeReport> {
            self.call("upgrade");
            progress.stage(OperationStage::Snapshotting);
            assert!(cancel.is_cancelled());
            Err(BackendError::Cancelled)
        }

        fn copy_aside_damaged(
            &self,
            _: &dyn ProgressSink,
        ) -> wl_backend_api::Result<CopyAsideReport> {
            self.call("copy");
            Err(BackendError::Storage)
        }
    }

    impl PreferenceAdmin for FakeOwner {
        fn language(&self) -> wl_backend_api::Result<Language> {
            Ok(Language::En)
        }

        fn set_language(&self, _: Language) -> wl_backend_api::Result<()> {
            self.call("set_language");
            Ok(())
        }
    }

    impl Backend for FakeOwner {
        fn read_demo(&self) -> wl_backend_api::Result<DemoRecord> {
            self.call("read");
            Err(BackendError::Storage)
        }

        fn increment_demo(&self, _: i64) -> wl_backend_api::Result<DemoRecord> {
            Err(BackendError::Storage)
        }
    }

    impl PolicyAdmin for FakeOwner {
        fn policy(&self, _: ExternalInterface) -> wl_backend_api::Result<PolicyRecord> {
            Err(BackendError::Storage)
        }

        fn set_policy(
            &self,
            _: ExternalInterface,
            _: AccessMode,
            _: i64,
            _: bool,
        ) -> wl_backend_api::Result<PolicyRecord> {
            Err(BackendError::Storage)
        }
    }

    fn drive(owner: &FakeOwner, commands: Vec<Command>) -> Vec<&'static str> {
        let (sender, receiver) = mpsc::channel();
        for command in commands {
            sender.send(command).unwrap();
        }
        drop(sender);
        let seen = std::sync::Arc::new(Mutex::new(Vec::new()));
        let log = std::sync::Arc::clone(&seen);
        run(owner, 7, &receiver, &move |event| {
            log.lock().unwrap().push(match event {
                Event::Loaded { generation: 7, .. } => "loaded",
                Event::Progress { generation: 8, .. } => "progress",
                Event::Completed { generation: 8, .. } => "completed",
                Event::State { .. } => "state",
                _ => "wrong generation",
            });
        });
        std::mem::take(&mut *seen.lock().unwrap())
    }

    #[test]
    fn a_missing_dataset_is_never_created_without_a_confirmation() {
        let owner = FakeOwner::new(DatasetState::NotInitialized);
        assert_eq!(drive(&owner, Vec::new()), ["loaded"]);
        assert!(owner.calls().is_empty());
    }

    #[test]
    fn a_confirmed_creation_runs_once_and_then_opens_the_main_window() {
        let owner = FakeOwner::new(DatasetState::NotInitialized);
        let events = drive(&owner, vec![Command::Create { generation: 8 }]);
        assert_eq!(events, ["loaded", "completed", "state"]);
        assert_eq!(owner.calls(), ["create", "read"]);
    }

    #[test]
    fn an_upgrade_reports_stages_and_receives_the_cancel_request() {
        let owner = FakeOwner::new(LEGACY);
        let cancel = CancelToken::default();
        cancel.cancel();
        let events = drive(
            &owner,
            vec![Command::Upgrade {
                generation: 8,
                cancel,
            }],
        );
        assert_eq!(events, ["loaded", "progress", "completed"]);
        assert_eq!(owner.calls(), ["upgrade"]);
    }
}
