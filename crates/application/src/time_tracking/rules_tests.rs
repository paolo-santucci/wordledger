use wl_backend_api::{BackendError, JobId, SessionState, TimeSessionId};
use wl_domain::{RecordId, UtcTimestamp};

use super::ports::{EndKind, Interval, IntervalEnd, StoredSession};
use super::rules;

fn at(hour: i64, minute: i64, second: i64) -> UtcTimestamp {
    UtcTimestamp::from_unix_millis((hour * 3600 + minute * 60 + second) * 1000).unwrap()
}

fn closed(from: UtcTimestamp, to: UtcTimestamp, kind: EndKind) -> Interval {
    Interval {
        started_at: from,
        end: Some(IntervalEnd { at: to, kind }),
    }
}

fn open(from: UtcTimestamp) -> Interval {
    Interval {
        started_at: from,
        end: None,
    }
}

fn session(state: SessionState, intervals: Vec<Interval>) -> StoredSession {
    StoredSession {
        id: TimeSessionId(RecordId::from_bytes([1; 16])),
        revision: 3,
        job: JobId(RecordId::from_bytes([2; 16])),
        state,
        intervals,
    }
}

#[test]
fn fr_other_02_elapsed_is_closed_plus_open() {
    let stored = session(
        SessionState::Running,
        vec![
            closed(at(9, 0, 0), at(9, 30, 0), EndKind::Pause),
            open(at(10, 0, 0)),
        ],
    );
    let view = rules::view(&stored, at(10, 20, 0)).unwrap();
    assert_eq!(view.elapsed_seconds, 3000);
    assert_eq!(view.running_since, Some(at(10, 0, 0)));
    assert!(!view.clock_went_back);

    let paused = session(
        SessionState::Paused,
        vec![closed(at(9, 0, 0), at(9, 30, 0), EndKind::Pause)],
    );
    let view = rules::view(&paused, at(23, 0, 0)).unwrap();
    assert_eq!(view.elapsed_seconds, 1800);
    assert_eq!(view.running_since, None);
}

#[test]
fn fr_other_02_a_clock_before_the_start_counts_nothing() {
    let stored = session(SessionState::Running, vec![open(at(10, 0, 0))]);
    let view = rules::view(&stored, at(9, 0, 0)).unwrap();
    assert_eq!(view.elapsed_seconds, 0);
    assert!(view.clock_went_back);

    // Closing at that clock stores a zero interval, never a negative one.
    let closed_at = rules::close_open(&stored.intervals, at(9, 0, 0), EndKind::Pause);
    assert_eq!(closed_at[0].end.unwrap().at, at(10, 0, 0));
}

#[test]
fn fr_other_02_states_gate_the_actions() {
    let recovery = session(SessionState::RecoveryRequired, vec![open(at(9, 0, 0))]);
    let running = session(SessionState::Running, vec![open(at(9, 0, 0))]);
    assert_eq!(
        rules::require_state(&recovery, &[SessionState::Running]),
        Err(BackendError::TimerRecoveryRequired)
    );
    assert_eq!(
        rules::require_state(&running, &[SessionState::Paused]),
        Err(BackendError::TimerNotActive)
    );
    assert_eq!(
        rules::require_state(&running, &[SessionState::Running]),
        Ok(())
    );
}

#[test]
fn fr_other_02_a_chosen_stop_is_bounded() {
    let intervals = vec![open(at(10, 0, 0))];
    let now = at(10, 20, 0);
    assert_eq!(
        rules::bounded_stop(&intervals, at(10, 5, 0), now),
        at(10, 5, 0)
    );
    assert_eq!(rules::bounded_stop(&intervals, at(11, 0, 0), now), now);
    assert_eq!(
        rules::bounded_stop(&intervals, at(9, 0, 0), now),
        at(10, 0, 0)
    );
}
