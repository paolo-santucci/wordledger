//! `timer`: the one running timer, started on a job, paused, resumed and
//! stopped. Recovering a timer after the app closed is the owner's, in the
//! graphical interface, so no subcommand here does it.

use wl_backend_api::{JobId, RecordId, TimeBackend, TimeSessionId};

use crate::args::{Revised, record_id};
use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Timer {
    #[command(subcommand)]
    action: Timers,
}

subcommands!(Timers {
    /// The timer that is not stopped, or null.
    Get(Current) => TimerGet,
    Start(Start) => TimerStart,
    Pause(Revised) => TimerPause,
    Resume(Revised) => TimerResume,
    /// Stop the timer and keep the time it counted as an entry.
    Stop(Revised) => TimerStop,
});

#[derive(Debug, clap::Args)]
pub struct Current {}

#[derive(Debug, clap::Args)]
pub struct Start {
    #[arg(long, value_name = "ID", value_parser = record_id)]
    job: RecordId,
}

pub fn run<B: TimeBackend>(backend: &B, timer: Timer) -> Result<Reply, Failure> {
    match timer.action {
        Timers::Get(Current {}) => Reply::of(&backend.active_timer()?),
        Timers::Start(start) => Reply::of(&backend.start_timer(JobId(start.job))?),
        Timers::Pause(record) => {
            let id = TimeSessionId(record.target.id);
            Reply::of(&backend.pause_timer(id, record.expected_revision)?)
        }
        Timers::Resume(record) => {
            let id = TimeSessionId(record.target.id);
            Reply::of(&backend.resume_timer(id, record.expected_revision)?)
        }
        Timers::Stop(record) => {
            let id = TimeSessionId(record.target.id);
            Reply::of(&backend.stop_timer(id, record.expected_revision)?)
        }
    }
}
