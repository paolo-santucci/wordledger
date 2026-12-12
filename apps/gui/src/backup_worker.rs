//! The backup side of the worker. Settings changes stay serial; a run has its
//! own long-job thread, so ordinary commands are served meanwhile.

use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::{self, Scope};

use wl_backend_api::{
    BackendError, BackupAdmin, BackupTrigger, CancelToken, OperationStage, ProgressSink,
    UserConfirmed,
};

use crate::backup::{BackupEvent, Request, Step};
use crate::messages::Failure;
use crate::worker::{Emit, Event};

pub struct Jobs<'scope, 'env, B> {
    pub scope: &'scope Scope<'scope, 'env>,
    pub backend: &'env B,
    pub emit: &'env Emit,
    pub running: &'env AtomicBool,
}

struct RunProgress<'a>(&'a Emit);

impl ProgressSink for RunProgress<'_> {
    fn stage(&self, stage: OperationStage) {
        (self.0)(Event::Backup(BackupEvent::Stage(stage)));
    }
}

impl<B: BackupAdmin + Sync> Jobs<'_, '_, B> {
    /// Reads the status again and starts a run the backend calls overdue.
    pub fn check(&self, trigger: BackupTrigger) {
        if send_overview(self.backend, self.emit) {
            self.start(trigger);
        }
    }

    pub fn execute(&self, request: Request) {
        let backend = self.backend;
        let (step, result) = match request {
            Request::Run => return self.start(BackupTrigger::Manual),
            Request::Overview => {
                send_overview(backend, self.emit);
                return;
            }
            Request::AddDestination(request) => (
                Step::Destination,
                backend.add_destination(request).map(drop),
            ),
            Request::Remove { id, revision } => {
                (Step::Removal, backend.remove_destination(id, revision))
            }
            Request::CreateIdentity { save_to, revision } => (
                Step::Identity,
                backend.generate_identity(save_to, revision).map(drop),
            ),
            Request::UsePublicKey {
                recipient,
                revision,
            } => (
                Step::PublicKey,
                backend.set_recipient(recipient, revision).map(drop),
            ),
            Request::Plaintext { revision } => (
                Step::Encryption,
                backend
                    .set_plaintext(UserConfirmed::by_owner(), revision)
                    .map(drop),
            ),
            Request::Schedule { hours, revision } => (
                Step::Schedule,
                backend.set_schedule(hours, revision).map(drop),
            ),
            Request::Defer => (Step::Defer, backend.defer_onboarding().map(drop)),
        };
        let result = result.map_err(Failure::from);
        (self.emit)(Event::Backup(BackupEvent::Saved(step, result)));
        send_overview(backend, self.emit);
    }

    /// One run at a time: a second request joins the one under way.
    fn start(&self, trigger: BackupTrigger) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        let (backend, emit, running) = (self.backend, self.emit, self.running);
        let spawned = thread::Builder::new()
            .name("wordlegger-gui-backup".to_owned())
            .spawn_scoped(self.scope, move || {
                run_backup(backend, emit, running, trigger);
            });
        if spawned.is_err() {
            running.store(false, Ordering::SeqCst);
            let failure = Err(Failure::from(BackendError::Storage));
            emit(Event::Backup(BackupEvent::Finished(failure)));
        }
    }
}

fn run_backup<B: BackupAdmin>(
    backend: &B,
    emit: &Emit,
    running: &AtomicBool,
    trigger: BackupTrigger,
) {
    let cancel = CancelToken::default();
    emit(Event::Backup(BackupEvent::Started(cancel.clone())));
    let result = backend
        .run_backup(trigger, &RunProgress(emit), &cancel)
        .map_err(Failure::from);
    // Before the end is reported: a new request must not be dropped.
    running.store(false, Ordering::SeqCst);
    emit(Event::Backup(BackupEvent::Finished(result)));
    send_overview(backend, emit);
}

/// Whether a run is overdue.
fn send_overview<B: BackupAdmin>(backend: &B, emit: &Emit) -> bool {
    let overview = backend.backup_overview().map_err(Failure::from);
    let overdue = overview.as_ref().is_ok_and(|overview| overview.overdue);
    emit(Event::Backup(BackupEvent::Overview(overview.map(Box::new))));
    overdue
}
