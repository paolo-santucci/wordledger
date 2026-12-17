//! Time tracking (FR-65..FR-68).
//!
//! One timer session lives at a time. Its state and intervals are stored, and
//! the elapsed time is computed from the injected clock when it is read, so a
//! killed process loses nothing. A session found running when the application
//! starts enters `recovery` ([`enter_recovery`]) and waits for the owner's
//! choice. Stopping leaves an entry, which can be corrected with a reason and
//! applied, once, to the quantity of its job.
//!
//! The services run on the use-case runner, so access checks, audit rows,
//! revision checks and the dry-run-then-confirm plan are the runner's. They
//! need a store whose transaction also implements [`TimeTx`]; `wl-persistence`
//! provides it for `SqliteBusinessStore`. Applying time writes the job
//! quantity and marks the entry in the one transaction of the runner.

mod ports;
mod quantity;
mod rules;
mod service;

pub use ports::{
    EndKind, Interval, IntervalEnd, NewCorrection, NewEntry, NewSession, StoredEntry,
    StoredSession, TimeTx,
};
pub use service::{
    active_timer, apply_time, correct_time_entry, enter_recovery, list_time_entries, pause_timer,
    recover_timer, resume_timer, start_timer, stop_timer,
};

#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod rules_tests;
