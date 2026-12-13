//! When the next scheduled backup is due.

use wl_backend_api::{BackendError, Result};
use wl_domain::UtcTimestamp;

const MILLIS_PER_HOUR: i64 = 3_600_000;
const MAX_INTERVAL_HOURS: u16 = 168;
/// A failed or busy run is tried again this long after, whatever the interval.
const RETRY_AFTER_HOURS: u16 = 1;

/// How often a backup is due: from 1 to 168 hours.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Interval(u16);

impl Interval {
    pub fn from_hours(hours: u16) -> Result<Self> {
        (1..=MAX_INTERVAL_HOURS)
            .contains(&hours)
            .then_some(Self(hours))
            .ok_or(BackendError::InvalidValue)
    }
}

/// The outcome of past runs, as far as the schedule cares. Fold them in the
/// order they happened.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Schedule {
    last_success: Option<UtcTimestamp>,
    /// Cleared by a success.
    last_failure: Option<UtcTimestamp>,
    missed_runs: u32,
}

impl Schedule {
    pub fn succeeded(&mut self, at: UtcTimestamp) {
        *self = Self {
            last_success: Some(at),
            ..Self::default()
        };
    }

    /// A run that failed or found the lock busy.
    pub fn failed(&mut self, at: UtcTimestamp) {
        self.last_failure = Some(at);
        self.missed_runs = self.missed_runs.saturating_add(1);
    }

    /// Runs missed since the last success.
    pub fn missed_runs(&self) -> u32 {
        self.missed_runs
    }

    /// `None` when nothing has run yet, or when the time would lie past the
    /// last representable instant.
    pub fn next_due_at(&self, interval: Interval) -> Option<UtcTimestamp> {
        let (since, hours) = match self.last_failure {
            Some(at) => (at, RETRY_AFTER_HOURS),
            None => (self.last_success?, interval.0),
        };
        since.checked_add_millis(i64::from(hours) * MILLIS_PER_HOUR)
    }

    /// A schedule that never ran is due at once. However long the gap, one run
    /// is due; a clock set backwards makes none due early.
    pub fn is_due(&self, now: UtcTimestamp, interval: Interval) -> bool {
        let never_ran = self.last_success.is_none() && self.last_failure.is_none();
        never_ran || self.next_due_at(interval).is_some_and(|due| now >= due)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_domain::{Clock, FixedClock};

    const HOUR: i64 = 3_600_000;

    fn start() -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339("2027-01-20T12:00:00.000Z").unwrap()
    }

    fn daily() -> Interval {
        Interval::from_hours(24).unwrap()
    }

    #[test]
    fn intervals_from_1_to_168_hours_are_valid() {
        assert!(Interval::from_hours(1).is_ok());
        assert!(Interval::from_hours(168).is_ok());
    }

    #[test]
    fn intervals_0_and_169_are_invalid() {
        assert_eq!(Interval::from_hours(0), Err(BackendError::InvalidValue));
        assert_eq!(Interval::from_hours(169), Err(BackendError::InvalidValue));
    }

    #[test]
    fn due_at_last_success_plus_interval_and_not_a_millisecond_earlier() {
        let mut schedule = Schedule::default();
        let clock = FixedClock::new(start());
        schedule.succeeded(clock.now());

        clock.advance(24 * HOUR - 1).unwrap();
        assert!(!schedule.is_due(clock.now(), daily()));

        let due = clock.advance(1).unwrap();
        assert!(schedule.is_due(due, daily()));
        assert_eq!(schedule.next_due_at(daily()), Some(due));
    }

    #[test]
    fn never_run_is_due_at_once() {
        let schedule = Schedule::default();

        assert!(schedule.is_due(start(), daily()));
        assert_eq!(schedule.next_due_at(daily()), None);
    }

    #[test]
    fn a_long_gap_queues_one_run() {
        let mut schedule = Schedule::default();
        let clock = FixedClock::new(start());
        schedule.succeeded(clock.now());

        let now = clock.advance(30 * 24 * HOUR).unwrap();
        assert!(schedule.is_due(now, daily()));
        schedule.succeeded(now);
        assert!(!schedule.is_due(now, daily()));
    }

    #[test]
    fn failed_run_retries_after_one_hour_and_counts_as_missed() {
        let mut schedule = Schedule::default();
        let clock = FixedClock::new(start());
        schedule.failed(clock.now());

        assert_eq!(schedule.missed_runs(), 1);
        clock.advance(HOUR - 1).unwrap();
        assert!(!schedule.is_due(clock.now(), daily()));
        let retry = clock.advance(1).unwrap();
        assert!(schedule.is_due(retry, daily()));

        schedule.failed(retry);
        assert_eq!(schedule.missed_runs(), 2);
    }

    #[test]
    fn success_resets_missed_runs_and_the_retry() {
        let mut schedule = Schedule::default();
        schedule.failed(start());
        schedule.succeeded(start());

        assert_eq!(schedule.missed_runs(), 0);
        assert_eq!(
            schedule.next_due_at(daily()),
            start().checked_add_millis(24 * HOUR)
        );
    }

    #[test]
    fn clock_set_backwards_gives_no_burst() {
        let mut schedule = Schedule::default();
        schedule.succeeded(start());
        let earlier = start().checked_add_millis(-72 * HOUR).unwrap();

        assert!(!schedule.is_due(earlier, daily()));
    }

    #[test]
    fn a_due_time_past_the_last_representable_instant_never_comes() {
        let last = UtcTimestamp::parse_rfc3339("9999-12-31T23:59:59.999Z").unwrap();
        let mut schedule = Schedule::default();
        schedule.succeeded(last);

        assert!(!schedule.is_due(last, daily()));
    }
}
