//! The rules of a timer session, as pure functions over its stored intervals.
//! Time is whole seconds; the clock reading is the caller's.

use wl_backend_api::{BackendError, Result, SessionState, TimerView};
use wl_domain::UtcTimestamp;
use wl_domain::timer::{self, Elapsed};

use super::ports::{EndKind, Interval, IntervalEnd, StoredSession};

fn arithmetic(_: timer::TimerError) -> BackendError {
    BackendError::ArithmeticOverflow
}

/// Closed intervals and the start of the open one.
fn position(intervals: &[Interval]) -> (Vec<(UtcTimestamp, UtcTimestamp)>, Option<UtcTimestamp>) {
    let mut closed = Vec::new();
    let mut open = None;
    for interval in intervals {
        match interval.end {
            Some(end) => closed.push((interval.started_at, end.at)),
            None => open = Some(interval.started_at),
        }
    }
    (closed, open)
}

/// Closed intervals plus the open one up to `now`.
pub(super) fn elapsed(intervals: &[Interval], now: UtcTimestamp) -> Result<Elapsed> {
    let (closed, open) = position(intervals);
    timer::elapsed(&closed, open, now).map_err(arithmetic)
}

pub(super) fn view(session: &StoredSession, now: UtcTimestamp) -> Result<TimerView> {
    let total = elapsed(&session.intervals, now)?;
    let running_since = match session.state {
        SessionState::Running => session
            .intervals
            .iter()
            .find(|interval| interval.end.is_none())
            .map(|interval| interval.started_at),
        SessionState::Paused | SessionState::RecoveryRequired => None,
    };
    Ok(TimerView {
        session: session.id,
        revision: session.revision,
        job: session.job,
        state: session.state,
        elapsed_seconds: total.seconds,
        running_since,
        clock_went_back: total.clock_went_back,
    })
}

/// A session in `recovery` accepts nothing but the owner's choice; in any
/// other state outside `allowed` the action is not for the session.
pub(super) fn require_state(session: &StoredSession, allowed: &[SessionState]) -> Result<()> {
    if allowed.contains(&session.state) {
        Ok(())
    } else if session.state == SessionState::RecoveryRequired {
        Err(BackendError::TimerRecoveryRequired)
    } else {
        Err(BackendError::TimerNotActive)
    }
}

/// Closes the open interval at `at`, or at its start if the clock stands
/// before it, so that no interval is ever negative.
pub(super) fn close_open(intervals: &[Interval], at: UtcTimestamp, kind: EndKind) -> Vec<Interval> {
    intervals
        .iter()
        .map(|interval| match interval.end {
            Some(_) => *interval,
            None => Interval {
                started_at: interval.started_at,
                end: Some(IntervalEnd {
                    at: if at.unix_millis() < interval.started_at.unix_millis() {
                        interval.started_at
                    } else {
                        at
                    },
                    kind,
                }),
            },
        })
        .collect()
}

/// A new open interval after the closed ones.
pub(super) fn open_new(intervals: &[Interval], at: UtcTimestamp) -> Vec<Interval> {
    let mut next = intervals.to_vec();
    next.push(Interval {
        started_at: at,
        end: None,
    });
    next
}

/// The later of `stop` and the start of the open interval, never after `now`.
pub(super) fn bounded_stop(
    intervals: &[Interval],
    stop: UtcTimestamp,
    now: UtcTimestamp,
) -> UtcTimestamp {
    let earliest = intervals
        .iter()
        .find(|interval| interval.end.is_none())
        .map_or(stop, |interval| interval.started_at);
    let capped = if stop.unix_millis() > now.unix_millis() {
        now
    } else {
        stop
    };
    if capped.unix_millis() < earliest.unix_millis() {
        earliest
    } else {
        capped
    }
}
