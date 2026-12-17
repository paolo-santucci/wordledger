//! `reminder`: list, save and dismiss. Showing a reminder on the desktop is
//! the graphical interface's alone (FR-83).

use wl_backend_api::{
    CalendarBackend, ReminderId, ReminderQuery, ReminderState, SaveReminder, UtcTimestamp,
};

use crate::args::{InputFile, Paging, Revised};
use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Reminder {
    #[command(subcommand)]
    action: Reminders,
}

subcommands!(Reminders {
    List(List) => ReminderList,
    /// Create a reminder, or change one: the input names its id and its
    /// revision together.
    Save(InputFile) => ReminderSave,
    Dismiss(Revised) => ReminderDismiss,
});

#[derive(Debug, clap::Args)]
pub struct List {
    /// Only the reminders due before this UTC time, as YYYY-MM-DDTHH:MM:SS.mmmZ.
    #[arg(long, value_name = "TIME", value_parser = timestamp)]
    due_before: Option<UtcTimestamp>,
    /// pending or dismissed.
    #[arg(long, value_parser = reminder_state)]
    state: Option<ReminderState>,
    #[command(flatten)]
    page: Paging,
}

fn timestamp(text: &str) -> Result<UtcTimestamp, String> {
    UtcTimestamp::parse_rfc3339(text)
        .map_err(|_| "expected a time as YYYY-MM-DDTHH:MM:SS.mmmZ".to_owned())
}

fn reminder_state(text: &str) -> Result<ReminderState, serde_json::Error> {
    serde_json::from_value(text.into())
}

pub fn run<B: CalendarBackend>(backend: &B, reminder: Reminder) -> Result<Reply, Failure> {
    match reminder.action {
        Reminders::List(list) => {
            let query = ReminderQuery {
                due_before: list.due_before,
                state: list.state,
            };
            Reply::of(&backend.list_reminders(&query, &list.page.request())?)
        }
        Reminders::Save(input) => {
            let request: SaveReminder = input.load(|bytes| serde_json::from_slice(bytes))?;
            Reply::of(&backend.save_reminder(&request)?)
        }
        Reminders::Dismiss(revised) => {
            let id = ReminderId(revised.target.id);
            Reply::of(&backend.dismiss_reminder(id, revised.expected_revision)?)
        }
    }
}
