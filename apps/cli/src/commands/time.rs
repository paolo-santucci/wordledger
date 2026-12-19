//! `time`: the entries a timer leaves, and their correction. Applying an
//! entry to a job is the owner's, in the graphical interface.

use wl_backend_api::{CorrectTimeEntry, JobId, RecordId, TimeBackend, TimeEntryId, TimeEntryQuery};

use crate::args::{Confirmation, Paging, Revised, record_id};
use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Time {
    #[command(subcommand)]
    action: Entries,
}

subcommands!(Entries {
    List(List) => TimeEntryList,
    /// Replace the seconds of an entry; the old value stays in its history.
    Correct(Correct) => TimeEntryCorrect,
});

#[derive(Debug, clap::Args)]
pub struct List {
    #[arg(long, value_name = "ID", value_parser = record_id)]
    job: Option<RecordId>,
    /// true for the entries added to a job's quantity, false for the others.
    #[arg(long, value_name = "BOOL")]
    applied: Option<bool>,
    #[command(flatten)]
    page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Correct {
    #[command(flatten)]
    record: Revised,
    /// The new duration, in seconds.
    #[arg(long)]
    seconds: u64,
    /// Why the entry changes: 1 to 500 characters.
    #[arg(long, value_name = "TEXT")]
    reason: String,
    #[command(flatten)]
    confirmation: Confirmation,
}

pub fn run<B: TimeBackend>(backend: &B, time: Time) -> Result<Reply, Failure> {
    match time.action {
        Entries::List(list) => {
            let query = TimeEntryQuery {
                job: list.job.map(JobId),
                applied: list.applied,
            };
            Reply::of(&backend.list_time_entries(&query, &list.page.request())?)
        }
        Entries::Correct(correct) => {
            let request = CorrectTimeEntry {
                entry: TimeEntryId(correct.record.target.id),
                seconds: correct.seconds,
                reason: correct.reason,
                expected_revision: correct.record.expected_revision,
                execution: correct.confirmation.execution(),
            };
            Reply::of(&backend.correct_time_entry(&request)?)
        }
    }
}
