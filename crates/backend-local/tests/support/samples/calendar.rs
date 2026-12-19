//! The calendar, the reminders and the dashboard.

use wl_backend_api::{
    CalendarBackend, CalendarQuery, MAX_REMINDER_NOTE_CHARS, ReminderQuery, ReminderView,
    SaveReminder, UtcTimestamp,
};

use super::*;

fn due_at() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2031-02-03T04:05:00.000Z").expect("a timestamp")
}

fn new_reminder(world: &World, note: Option<String>) -> SaveReminder {
    SaveReminder {
        id: None,
        expected_revision: None,
        subject: world.client_record(),
        due_at: due_at(),
        note,
    }
}

fn reminder(world: &World) -> ReminderView {
    let request = new_reminder(world, Some("Synthetic reminder".into()));
    world
        .gui
        .save_reminder(&request)
        .expect("the owner saves a reminder")
}

pub(super) fn calendar(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::DashboardGet => Sample {
            success: external(|b| b.dashboard().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::CalendarRange => {
            let range = |from: CivilDate, to: CivilDate| CalendarQuery {
                from,
                to,
                kinds: Vec::new(),
                statuses: Vec::new(),
            };
            let day = date();
            let before = CivilDate::parse("2001-02-02").expect("a date");
            both(
                external(move |b| b.calendar(&range(day, day)).map(drop)),
                external(move |b| b.calendar(&range(day, before)).map(drop)),
                BackendError::InvalidRequest(RequestProblem::DateRange),
            )
        }
        Op::ReminderList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_reminders(&ReminderQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_reminders(&ReminderQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::ReminderSave => {
            let valid = new_reminder(world, Some("Synthetic note".into()));
            let long = "x".repeat(MAX_REMINDER_NOTE_CHARS + 1);
            let invalid = new_reminder(world, Some(long));
            both(
                external(move |b| b.save_reminder(&valid).map(drop)),
                external(move |b| b.save_reminder(&invalid).map(drop)),
                BackendError::Validation(FieldError {
                    field: FieldId::ReminderNote,
                    reason: FieldReason::TooLong,
                }),
            )
        }
        Op::ReminderDismiss => {
            let view = reminder(world);
            let (id, seen) = (view.id, view.revision);
            let dismiss = |revision| external(move |b| b.dismiss_reminder(id, revision).map(drop));
            both(
                dismiss(seen),
                dismiss(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a calendar operation"),
    }
}
