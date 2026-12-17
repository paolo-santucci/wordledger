//! The timer and the time entries. A timer is one session at a time, so each
//! sample first stops what an earlier one left running.

use wl_backend_api::{
    CorrectTimeEntry, SessionState, TimeBackend, TimeEntryQuery, TimeEntryView, TimeSessionId,
    TimerView,
};

use super::*;

fn unknown_session() -> TimeSessionId {
    TimeSessionId(RecordId::from_bytes([0xee; 16]))
}

/// Stops the session an earlier sample left, which the owner may always do.
fn idle(world: &World) {
    if let Some(timer) = world.gui.active_timer().expect("the active timer") {
        world
            .gui
            .stop_timer(timer.session, timer.revision)
            .expect("the owner stops a timer");
    }
}

/// A running timer on a new job.
fn running(world: &World) -> TimerView {
    idle(world);
    let job = world.job(world.client().id).id;
    world
        .gui
        .start_timer(job)
        .expect("the owner starts a timer")
}

fn paused(world: &World) -> TimerView {
    let timer = running(world);
    let paused = world.gui.pause_timer(timer.session, timer.revision);
    let paused = paused.expect("the owner pauses a timer");
    assert_eq!(paused.state, SessionState::Paused);
    paused
}

fn entry(world: &World) -> TimeEntryView {
    let timer = running(world);
    let stopped = world.gui.stop_timer(timer.session, timer.revision);
    stopped.expect("the owner stops a timer")
}

fn correction(entry: &TimeEntryView, reason: &str, execution: Execution) -> CorrectTimeEntry {
    CorrectTimeEntry {
        entry: entry.id,
        seconds: 120,
        reason: reason.into(),
        expected_revision: entry.revision,
        execution,
    }
}

pub(super) fn time(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::TimerGet => Sample {
            success: external(|b| b.active_timer().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::TimerStart => {
            idle(world);
            let job = world.job(world.client().id).id;
            both(
                external(move |b| b.start_timer(job).map(drop)),
                external(|b| b.start_timer(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        // After the success the session is no longer in the state the operation
        // needs, and that is judged before its revision: the refusal names a
        // session that is not the active one. The stale revision is a case of
        // the contract suite.
        Op::TimerPause => {
            let timer = running(world);
            let (id, seen) = (timer.session, timer.revision);
            both(
                external(move |b| b.pause_timer(id, seen).map(drop)),
                external(|b| b.pause_timer(unknown_session(), 0).map(drop)),
                BackendError::TimerNotActive,
            )
        }
        Op::TimerResume => {
            let timer = paused(world);
            let (id, seen) = (timer.session, timer.revision);
            both(
                external(move |b| b.resume_timer(id, seen).map(drop)),
                external(|b| b.resume_timer(unknown_session(), 0).map(drop)),
                BackendError::TimerNotActive,
            )
        }
        Op::TimerStop => {
            let timer = running(world);
            let (id, seen) = (timer.session, timer.revision);
            both(
                external(move |b| b.stop_timer(id, seen).map(drop)),
                external(|b| b.stop_timer(unknown_session(), 0).map(drop)),
                BackendError::TimerNotActive,
            )
        }
        Op::TimeEntryList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_time_entries(&TimeEntryQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| {
                    b.list_time_entries(&TimeEntryQuery::default(), &page)
                        .map(drop)
                }),
                error,
            )
        }
        Op::TimeEntryCorrect => {
            let entry = entry(world);
            let valid = correction(&entry, "Synthetic correction", Execution::DryRun);
            // The success advances the entry, and a revision is judged before the
            // reason, so the refusal is the revision nobody has read.
            let stale = CorrectTimeEntry {
                expected_revision: entry.revision + NEVER_READ,
                ..valid.clone()
            };
            both(
                external(move |b| {
                    confirmed(|execution| {
                        let request = CorrectTimeEntry {
                            execution,
                            ..valid.clone()
                        };
                        b.correct_time_entry(&request)
                    })
                }),
                external(move |b| b.correct_time_entry(&stale).map(drop)),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a time operation"),
    }
}
