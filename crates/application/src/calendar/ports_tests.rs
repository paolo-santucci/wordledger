use super::{CalendarSource, ReminderNotifier, ReminderStore};

#[test]
fn the_calendar_ports_are_object_safe() {
    fn reminders(_: &dyn ReminderStore) {}
    fn source(_: &dyn CalendarSource) {}
    fn notifier(_: &dyn ReminderNotifier) {}
    let _ = (reminders, source, notifier);
}
