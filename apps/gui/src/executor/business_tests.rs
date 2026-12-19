//! FR-35 to FR-38 on the window's side of the executor: business commands run
//! as jobs, with a fake runner standing in for the backend.

use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::Duration;

use wl_backend_api::{BackendError, OperationStage};

use super::business::{Dispatch, Done, End, Refused, Runner, Slot, TagTarget};
use super::{CancelOutcome, JobContext, Repaint};
use crate::features::settings::base_currency;
use crate::messages::Failure;
use crate::worker::{Command, Event, Tags};

const WAIT: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_millis(200);

#[derive(Default)]
struct Latch {
    open: Mutex<bool>,
    changed: Condvar,
}

impl Latch {
    fn open(&self) {
        *self.open.lock().unwrap() = true;
        self.changed.notify_all();
    }

    fn wait(&self) {
        let mut open = self.open.lock().unwrap();
        while !*open {
            open = self.changed.wait(open).unwrap();
        }
    }
}

/// What the fake store holds: the base currencies written.
#[derive(Default)]
struct Store(Mutex<Vec<String>>);

impl Store {
    fn written(&self) -> Vec<String> {
        self.0.lock().unwrap().clone()
    }
}

/// A write that announces a stage, waits at the gate, and only then commits.
/// Before the commit boundary it honours the cancel token.
struct LongWrite {
    store: Arc<Store>,
    gate: Arc<Latch>,
}

impl Runner for LongWrite {
    fn run(&self, command: Command, job: &JobContext) -> Done {
        let Command::BaseCurrency(tag, request) = command else {
            return Done::default();
        };
        let base_currency::Request::Set { currency, .. } = request else {
            let reply = Ok(base_currency::Reply::Changed);
            return Done::events(vec![Event::BaseCurrency(tag, reply)]);
        };
        job.progress().stage(OperationStage::Snapshotting);
        self.gate.wait();
        if job.cancel().is_cancelled() {
            let failure = Failure::from(BackendError::Cancelled);
            return Done::cancelled(vec![Event::BaseCurrency(tag, Err(failure))]);
        }
        job.progress().stage(OperationStage::Exporting);
        self.store.0.lock().unwrap().push(currency);
        Done::events(vec![Event::BaseCurrency(
            tag,
            Ok(base_currency::Reply::Changed),
        )])
    }
}

struct Panics;

impl Runner for Panics {
    fn run(&self, _: Command, _: &JobContext) -> Done {
        panic!("a synthetic fault in a job");
    }
}

struct Desk {
    dispatch: Dispatch,
    repaints: Receiver<()>,
    tags: Tags,
}

impl Desk {
    fn with(runner: impl Runner + 'static) -> Self {
        let slot: Slot = Arc::new(OnceLock::new());
        let _ = slot.set(Arc::new(runner));
        Self::over(slot)
    }

    fn over(slot: Slot) -> Self {
        let (tx, repaints) = mpsc::channel();
        let tx = Mutex::new(tx);
        let hook: Repaint = Arc::new(move || {
            let _ = tx.lock().unwrap().send(());
        });
        Self {
            dispatch: Dispatch::new(hook, slot),
            repaints,
            tags: Tags::default(),
        }
    }

    fn set(&mut self, currency: &str) -> Command {
        let request = base_currency::Request::Set {
            currency: currency.to_owned(),
            revision: 1,
        };
        Command::BaseCurrency(self.tags.next("base_currency_write"), request)
    }

    fn read(&mut self) -> Command {
        let tag = self.tags.next("base_currency_read");
        Command::BaseCurrency(tag, base_currency::Request::Read)
    }

    fn repainted(&self) {
        self.repaints.recv_timeout(WAIT).expect("a repaint");
    }
}

fn long_write() -> (Desk, Arc<Store>, Arc<Latch>) {
    let (store, gate) = (Arc::new(Store::default()), Arc::new(Latch::default()));
    let runner = LongWrite {
        store: Arc::clone(&store),
        gate: Arc::clone(&gate),
    };
    (Desk::with(runner), store, gate)
}

fn replies_to(events: &[Event]) -> Vec<Result<(), Failure>> {
    events
        .iter()
        .filter_map(|event| match event {
            Event::BaseCurrency(_, reply) => Some(reply.as_ref().map(|_| ()).map_err(|e| *e)),
            _ => None,
        })
        .collect()
}

#[test]
fn fr_ux_05_gui_progress_shows_the_stages_in_order_and_commits() {
    let (mut desk, store, gate) = long_write();
    gate.open();
    let command = desk.set("EUR");

    desk.dispatch.submit(command).unwrap();
    // Two stages, then the completion: one repaint each.
    (0..3).for_each(|_| desk.repainted());
    let events = desk.dispatch.take();

    let last = desk.dispatch.board().last().expect("the job ended");
    assert_eq!(
        last.stages,
        [OperationStage::Snapshotting, OperationStage::Exporting]
    );
    assert_eq!(last.end, Some(End::Done));
    assert_eq!(replies_to(&events), [Ok(())]);
    assert_eq!(store.written(), ["EUR"]);
}

#[test]
fn fr_ux_05_gui_progress_cancel_before_the_commit_leaves_the_store_unchanged() {
    let (mut desk, store, gate) = long_write();
    let command = desk.set("EUR");
    let id = desk.dispatch.submit(command).unwrap();
    desk.repainted();
    desk.dispatch.take();
    let running = desk.dispatch.board().running();
    assert_eq!(running.len(), 1);
    assert_eq!(running[0].stages, [OperationStage::Snapshotting]);

    assert_eq!(desk.dispatch.cancel(id), CancelOutcome::Requested);
    assert!(desk.dispatch.board().running()[0].cancelling);
    gate.open();
    desk.repainted();
    let events = desk.dispatch.take();

    let cancelled = Failure::from(BackendError::Cancelled);
    assert_eq!(replies_to(&events), [Err(cancelled)]);
    let last = desk.dispatch.board().last().expect("the job ended");
    assert_eq!(last.end, Some(End::Cancelled));
    assert_eq!(last.stages, [OperationStage::Snapshotting]);
    assert!(store.written().is_empty());
}

#[test]
fn fr_ux_05_gui_progress_a_queued_write_is_cancelled_and_never_starts() {
    let (mut desk, store, gate) = long_write();
    let (first, second) = (desk.set("EUR"), desk.set("USD"));
    desk.dispatch.submit(first).unwrap();
    desk.repainted();
    let queued = desk.dispatch.submit(second).unwrap();

    assert_eq!(desk.dispatch.cancel(queued), CancelOutcome::Dequeued);
    desk.repainted();
    let events = desk.dispatch.take();
    assert_eq!(
        replies_to(&events),
        [Err(Failure::from(BackendError::Cancelled))]
    );
    gate.open();
    (0..2).for_each(|_| desk.repainted());
    desk.dispatch.take();

    assert_eq!(store.written(), ["EUR"], "the cancelled write never ran");
}

#[test]
fn fr_ux_05_gui_completion_repaints_once_and_an_idle_window_never() {
    let (mut desk, _store, _gate) = long_write();
    assert!(
        desk.repaints.recv_timeout(QUIET).is_err(),
        "idle: no repaint"
    );
    let command = desk.read();

    desk.dispatch.submit(command).unwrap();
    desk.repainted();

    assert!(
        desk.repaints.recv_timeout(QUIET).is_err(),
        "one repaint only"
    );
    assert_eq!(replies_to(&desk.dispatch.take()), [Ok(())]);
}

#[test]
fn fr_ux_05_gui_reads_are_served_while_a_write_runs() {
    let (mut desk, _store, gate) = long_write();
    let write = desk.set("EUR");
    desk.dispatch.submit(write).unwrap();
    desk.repainted();
    let read = desk.read();

    desk.dispatch.submit(read).unwrap();
    desk.repainted();
    let events = desk.dispatch.take();

    assert_eq!(replies_to(&events), [Ok(())], "the read answered");
    assert_eq!(
        desk.dispatch.board().running().len(),
        1,
        "the write goes on"
    );
    gate.open();
    (0..2).for_each(|_| desk.repainted());
    desk.dispatch.take();
}

#[test]
fn fr_ux_05_gui_a_job_that_panics_is_answered_and_the_lane_carries_on() {
    let mut desk = Desk::with(Panics);
    let command = desk.set("EUR");

    desk.dispatch.submit(command).unwrap();
    desk.repainted();
    let events = desk.dispatch.take();

    assert_eq!(replies_to(&events), [Err(Failure::BackendUnavailable)]);
    assert_eq!(
        desk.dispatch.board().last().and_then(|job| job.end),
        Some(End::Panicked)
    );
    let again = desk.read();
    assert!(desk.dispatch.submit(again).is_ok());
}

#[test]
fn fr_ux_05_gui_a_backend_not_yet_open_refuses_and_other_commands_come_back() {
    let mut desk = Desk::over(Arc::new(OnceLock::new()));
    let command = desk.read();
    assert!(matches!(
        desk.dispatch.submit(command),
        Err(Refused::Unavailable)
    ));

    let foreign = desk.dispatch.submit(Command::CancelPreview);

    assert!(matches!(
        foreign,
        Err(Refused::Foreign(command)) if matches!(*command, Command::CancelPreview)
    ));
}

#[test]
fn fr_ux_05_gui_a_reply_names_its_view_as_a_target() {
    let mut desk = Desk::with(Panics);
    let Command::BaseCurrency(tag, _) = desk.read() else {
        unreachable!("a base currency command");
    };

    assert_eq!(tag.target(), TagTarget::View("base_currency_read"));
}
