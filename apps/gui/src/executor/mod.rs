//! Runs backend work off the drawing thread.
//!
//! Two lanes: reads run on two threads, writes on one, in submission order. A
//! job reports through events that the window takes with `try_next`; each
//! event is followed by a call to the repaint hook, so the window sleeps until
//! there is something to show and never polls. No method here waits for a job.
//!
//! Only reads may be latest-wins: a newer read of the same `Target` supersedes
//! the older one, whose result is dropped. A write is never superseded and never
//! dropped silently.

pub mod business;
mod invalidation;
mod lane;
pub mod stale;
pub mod strip;

#[cfg(test)]
mod business_tests;
#[cfg(test)]
mod executor_tests;
#[cfg(test)]
mod invalidation_tests;

use std::collections::HashMap;
use std::panic::{self, AssertUnwindSafe};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use wl_backend_api::{CancelToken, OperationStage, ProgressSink};

pub use invalidation::{Module, invalidates};
use lane::Lane;

/// Threads taking reads, and room for reads waiting for one.
const READ_THREADS: usize = 2;
const READ_QUEUE: usize = 64;
/// Writes are serialised.
const WRITE_THREADS: usize = 1;
const WRITE_QUEUE: usize = 64;

/// Asks the window to draw again. The window passes `ctx.request_repaint()`.
pub type Repaint = Arc<dyn Fn() + Send + Sync>;

/// Names one submitted job; a number is never used twice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct JobId(pub u64);

/// What a latest-wins read replaces: the newest read of a target stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Target(pub &'static str);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SubmitError {
    /// The lane has no room; the caller shows it and does not wait.
    QueueFull,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome<T> {
    Done(T),
    /// The job panicked; its lane carries on.
    Panicked,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event<T> {
    Progress {
        job: JobId,
        stage: OperationStage,
    },
    Completed {
        job: JobId,
        outcome: Outcome<T>,
    },
    /// A queued job was cancelled and will never start.
    Cancelled {
        job: JobId,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CancelOutcome {
    /// It was waiting in its lane; `Event::Cancelled` follows at once.
    Dequeued,
    /// It is running; it stops at its next check of the token, and its own
    /// completion event says how it ended.
    Requested,
    /// Finished, already cancelled, superseded, or never submitted.
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Queued,
    Running,
    /// Running, but a newer read of its target stands: the result is dropped.
    Superseded,
    Done,
}

struct JobState {
    id: JobId,
    target: Option<Target>,
    cancel: CancelToken,
    phase: Mutex<Phase>,
}

impl JobState {
    fn phase(&self) -> MutexGuard<'_, Phase> {
        self.phase.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn supersede(&self) {
        self.cancel.cancel();
        let mut phase = self.phase();
        *phase = match *phase {
            Phase::Queued => Phase::Done,
            Phase::Running => Phase::Superseded,
            other => other,
        };
    }
}

#[derive(Default)]
struct Registry {
    jobs: HashMap<JobId, Arc<JobState>>,
    latest: HashMap<Target, JobId>,
}

impl Registry {
    fn forget(&mut self, state: &JobState) {
        self.jobs.remove(&state.id);
        if let Some(target) = state.target
            && self.latest.get(&target) == Some(&state.id)
        {
            self.latest.remove(&target);
        }
    }
}

/// What the lane threads and the progress handles share.
struct Core<T> {
    events: Sender<Event<T>>,
    repaint: Repaint,
    registry: Mutex<Registry>,
}

impl<T> Core<T> {
    fn registry(&self) -> MutexGuard<'_, Registry> {
        self.registry.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn forget(&self, state: &JobState) {
        self.registry().forget(state);
    }

    /// Sends under the phase lock, so that a stage can never follow the
    /// completion of its job.
    fn send_if_running(&self, state: &JobState, event: Event<T>) {
        let sent = {
            let phase = state.phase();
            *phase == Phase::Running && self.events.send(event).is_ok()
        };
        if sent {
            (self.repaint)();
        }
    }

    fn run(&self, state: &Arc<JobState>, job: Job<T>, handle: ProgressHandle) {
        {
            let mut phase = state.phase();
            if *phase != Phase::Queued {
                drop(phase);
                self.forget(state);
                return;
            }
            *phase = Phase::Running;
        }
        let context = JobContext {
            cancel: state.cancel.clone(),
            progress: handle,
        };
        let outcome = match panic::catch_unwind(AssertUnwindSafe(|| job(&context))) {
            Ok(value) => Outcome::Done(value),
            Err(_) => Outcome::Panicked,
        };
        self.finish(state, outcome);
        self.forget(state);
    }

    fn finish(&self, state: &JobState, outcome: Outcome<T>) {
        let sent = {
            let mut phase = state.phase();
            let running = *phase == Phase::Running;
            *phase = Phase::Done;
            running
                && self
                    .events
                    .send(Event::Completed {
                        job: state.id,
                        outcome,
                    })
                    .is_ok()
        };
        if sent {
            (self.repaint)();
        }
    }
}

type Job<T> = Box<dyn FnOnce(&JobContext) -> T + Send>;

/// Reports the stage a job has entered; stages after the job finished, or after
/// it was superseded, are dropped.
pub struct ProgressHandle {
    send: Arc<dyn Fn(OperationStage) + Send + Sync>,
}

impl Clone for ProgressHandle {
    fn clone(&self) -> Self {
        Self {
            send: Arc::clone(&self.send),
        }
    }
}

impl ProgressHandle {
    #[cfg(test)]
    fn stage_now(&self, stage: OperationStage) {
        (self.send)(stage);
    }
}

impl ProgressSink for ProgressHandle {
    fn stage(&self, stage: OperationStage) {
        (self.send)(stage);
    }
}

/// What a job sees of the executor.
pub struct JobContext {
    #[allow(
        dead_code,
        reason = "a job reads these through cancel() and progress(); only the executor tests run such jobs today"
    )]
    cancel: CancelToken,
    #[allow(
        dead_code,
        reason = "a job reads these through cancel() and progress(); only the executor tests run such jobs today"
    )]
    progress: ProgressHandle,
}

impl JobContext {
    /// Honoured by the operation only before its commit boundary.
    #[allow(
        dead_code,
        reason = "a job reads these through cancel() and progress(); only the executor tests run such jobs today"
    )]
    pub fn cancel(&self) -> &CancelToken {
        &self.cancel
    }

    #[allow(
        dead_code,
        reason = "a job reads these through cancel() and progress(); only the executor tests run such jobs today"
    )]
    pub fn progress(&self) -> &dyn ProgressSink {
        &self.progress
    }

    /// For work that hands the sink to another thread.
    #[allow(
        dead_code,
        reason = "a job reads these through cancel() and progress(); only the executor tests run such jobs today"
    )]
    pub fn progress_handle(&self) -> ProgressHandle {
        self.progress.clone()
    }
}

pub struct Executor<T: Send + 'static> {
    core: Arc<Core<T>>,
    events: Receiver<Event<T>>,
    reads: Lane,
    writes: Lane,
    next_id: AtomicU64,
}

impl<T: Send + 'static> Executor<T> {
    pub fn new(repaint: Repaint) -> Self {
        let (sender, events) = mpsc::channel();
        Self {
            core: Arc::new(Core {
                events: sender,
                repaint,
                registry: Mutex::default(),
            }),
            events,
            reads: Lane::spawn("wl-read", READ_THREADS, READ_QUEUE),
            writes: Lane::spawn("wl-write", WRITE_THREADS, WRITE_QUEUE),
            next_id: AtomicU64::new(1),
        }
    }

    /// Queues a read. With a target, a still unfinished read of the same
    /// target is superseded.
    pub fn submit_read(
        &self,
        target: Option<Target>,
        job: impl FnOnce(&JobContext) -> T + Send + 'static,
    ) -> Result<JobId, SubmitError> {
        self.submit(&self.reads, target, Box::new(job))
    }

    /// Queues a write behind the writes before it. It is never superseded.
    pub fn submit_write(
        &self,
        job: impl FnOnce(&JobContext) -> T + Send + 'static,
    ) -> Result<JobId, SubmitError> {
        self.submit(&self.writes, None, Box::new(job))
    }

    fn submit(
        &self,
        lane: &Lane,
        target: Option<Target>,
        job: Job<T>,
    ) -> Result<JobId, SubmitError> {
        let id = JobId(self.next_id.fetch_add(1, Ordering::Relaxed));
        let state = Arc::new(JobState {
            id,
            target,
            cancel: CancelToken::default(),
            phase: Mutex::new(Phase::Queued),
        });
        let task = self.task(&state, job);
        let replaced = {
            // The lock covers the push, so the job is registered before any
            // thread can finish it.
            let mut registry = self.core.registry();
            lane.push(task).map_err(|_| SubmitError::QueueFull)?;
            registry.jobs.insert(id, Arc::clone(&state));
            target.and_then(|target| registry.latest.insert(target, id))
        };
        if let Some(previous) =
            replaced.and_then(|old| self.core.registry().jobs.get(&old).cloned())
        {
            previous.supersede();
        }
        Ok(id)
    }

    fn task(&self, state: &Arc<JobState>, job: Job<T>) -> lane::Task {
        let core = Arc::clone(&self.core);
        let state = Arc::clone(state);
        Box::new(move || {
            let handle = progress_handle(&core, &state);
            core.run(&state, job, handle);
        })
    }

    /// Never waits. A queued job is acknowledged before this returns.
    pub fn cancel(&self, id: JobId) -> CancelOutcome {
        let Some(state) = self.core.registry().jobs.get(&id).cloned() else {
            return CancelOutcome::Unknown;
        };
        state.cancel.cancel();
        let acknowledged = {
            let mut phase = state.phase();
            match *phase {
                Phase::Queued => {
                    *phase = Phase::Done;
                    let _ = self.core.events.send(Event::Cancelled { job: id });
                    Some(CancelOutcome::Dequeued)
                }
                Phase::Running => return CancelOutcome::Requested,
                Phase::Superseded | Phase::Done => None,
            }
        };
        let Some(outcome) = acknowledged else {
            return CancelOutcome::Unknown;
        };
        self.core.forget(&state);
        (self.core.repaint)();
        outcome
    }

    /// The next event, if one is waiting. Never blocks.
    pub fn try_next(&mut self) -> Option<Event<T>> {
        self.events.try_recv().ok()
    }

    #[cfg(test)]
    fn next_timeout(&mut self, wait: std::time::Duration) -> Option<Event<T>> {
        self.events.recv_timeout(wait).ok()
    }
}

fn progress_handle<T: Send + 'static>(
    core: &Arc<Core<T>>,
    state: &Arc<JobState>,
) -> ProgressHandle {
    let (core, state) = (Arc::clone(core), Arc::clone(state));
    ProgressHandle {
        send: Arc::new(move |stage| {
            core.send_if_running(
                &state,
                Event::Progress {
                    job: state.id,
                    stage,
                },
            );
        }),
    }
}

impl<T: Send + 'static> Drop for Executor<T> {
    /// Cancels what is registered, drops what is queued and waits for the
    /// running jobs to see their token.
    fn drop(&mut self) {
        for state in self.core.registry().jobs.values() {
            state.cancel.cancel();
        }
        self.reads.close();
        self.writes.close();
    }
}
