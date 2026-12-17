//! What the calendar has loaded, what is being typed and what the owner was
//! told. A reminder that falls due is shown as a toast and kept as a banner
//! until it is dismissed; the desktop is never assumed to have said anything.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use wl_backend_api::{
    CalendarEntry, CalendarQuery, CalendarStatus, CivilDate, FieldError, FieldId, FieldReason,
    Language, RecordKind, RecordRef, ReminderId, ReminderView, SaveReminder, UtcTimestamp,
};

use super::layout::{self, Mode};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::flow::refused;
use crate::forms::input::Input;
use crate::messages::Failure;
use crate::shell::Route;
use crate::widgets::paged::Remote;
use crate::worker::{Command, RequestTag};

const TODAY: &str = "calendar_today";
const RANGE: &str = "calendar_range";
const REMINDERS: &str = "calendar_reminders";
const DUE: &str = "calendar_due";
const WRITE: &str = "calendar_write";

/// How often the application asks for due reminders.
const TICK: Duration = Duration::from_secs(60);
/// How long a toast stays (C49).
pub const TOAST_LIFETIME: Duration = Duration::from_secs(5);
/// More new reminders than this are announced by one toast, so that a long
/// absence does not flood the window.
const MAX_TOASTS: usize = 3;

/// What the desktop can do for a reminder that falls due.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Desktop {
    /// No platform notification: the application says so once.
    #[default]
    Unavailable,
    // The desktop shell has no notification port yet; the variant is set by
    // the window once it reports one.
    #[allow(dead_code, reason = "no desktop notifier is wired into the window yet")]
    Delivering,
}

/// Whether the owner was told that the desktop does not notify.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Notice {
    #[default]
    Unseen,
    Showing,
    Dismissed,
}

pub enum ToastText {
    Reminder(ReminderView),
    /// More reminders than the toasts show one by one.
    Many(u64),
}

pub struct Toast {
    pub text: ToastText,
    /// When the first frame drew it; a toast lives from then.
    shown: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Write {
    Save,
    Dismiss,
}

/// A reminder being typed, for the record of one entry.
pub struct Editor {
    pub subject: RecordRef,
    pub due: String,
    pub note: String,
    pub errors: Vec<FieldError>,
    pub failure: Option<Failure>,
    pub focus: Option<FieldId>,
    saving: bool,
}

impl Editor {
    pub fn reason(&self, field: FieldId) -> Option<FieldReason> {
        let found = self.errors.iter().find(|error| error.field == field);
        found.map(|error| error.reason)
    }

    pub fn is_dirty(&self) -> bool {
        !(self.due.trim().is_empty() && self.note.trim().is_empty())
    }

    pub fn is_saving(&self) -> bool {
        self.saving
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Today,
    /// The period before (-1) or after (1).
    Step(i64),
    Mode(Mode),
    Filter(Option<CalendarStatus>),
    /// The record of the entry with this index.
    Open(usize),
    /// A reminder for the record of the entry with this index.
    Remind(usize),
    Dismiss(ReminderId, i64),
    Save,
    Cancel,
    CloseToast(usize),
    AcknowledgeNotice,
    Retry,
}

#[derive(Default)]
pub struct Model {
    pub mode: Mode,
    pub filter: Option<CalendarStatus>,
    pub desktop: Desktop,
    /// The record of the entry the owner opened; the module of its kind was
    /// asked for through the shell.
    #[allow(
        dead_code,
        reason = "the record modules take an open request only through the shell"
    )]
    pub open_asked: Option<RecordRef>,
    today: Remote<CivilDate>,
    anchor: Option<CivilDate>,
    range: Remote<Vec<CalendarEntry>>,
    asked: Option<(CivilDate, CivilDate)>,
    reminders: Remote<Vec<ReminderView>>,
    /// The reminders due at the last tick; a failed tick keeps the last ones.
    due: Vec<ReminderView>,
    due_tag: Option<RequestTag>,
    announced: HashSet<ReminderId>,
    toasts: Vec<Toast>,
    notice: Notice,
    next_tick: Option<Instant>,
    pub editor: Option<Editor>,
    write: Option<(RequestTag, Write)>,
    pub failure: Option<Failure>,
    language: Language,
}

/// The module that shows the records of a kind, when there is one.
fn route_of(kind: RecordKind) -> Option<Route> {
    Some(match kind {
        RecordKind::Job => Route::Jobs,
        RecordKind::Quote => Route::Quotes,
        RecordKind::Invoice | RecordKind::LegacyInvoice => Route::Invoices,
        RecordKind::CreditNote => Route::CreditNotes,
        RecordKind::Payment => Route::Payments,
        RecordKind::Refund => Route::Refunds,
        RecordKind::Project => Route::Projects,
        RecordKind::Client | RecordKind::Contact | RecordKind::HistoryEntry => Route::Clients,
        _ => return None,
    })
}

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        // A reply of the wrong kind is a failure of the worker, never data.
        let wrong = Failure::BackendUnavailable;
        match tag.view {
            TODAY => {
                let result = result.and_then(|reply| match reply {
                    Reply::Today(today) => Ok(today),
                    _ => Err(wrong),
                });
                self.today.accept(tag, result);
            }
            RANGE => {
                let result = result.and_then(|reply| match reply {
                    Reply::Range(entries) => Ok(entries),
                    _ => Err(wrong),
                });
                self.range.accept(tag, result);
            }
            REMINDERS => {
                let result = result.and_then(|reply| match reply {
                    Reply::Reminders(rows) => Ok(rows),
                    _ => Err(wrong),
                });
                self.reminders.accept(tag, result);
            }
            DUE => self.apply_due(tag, result),
            WRITE => self.apply_write(tag, result),
            _ => {}
        }
    }

    fn apply_due(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if self.due_tag != Some(tag) {
            return;
        }
        self.due_tag = None;
        // The next tick asks again: a failure needs no message of its own.
        if let Ok(Reply::Due(rows)) = result {
            self.announce(&rows);
            self.due = rows;
        }
    }

    /// A reminder is announced once, whatever the next ticks say.
    fn announce(&mut self, rows: &[ReminderView]) {
        let fresh: Vec<&ReminderView> = rows
            .iter()
            .filter(|row| self.announced.insert(row.id))
            .collect();
        if fresh.is_empty() {
            return;
        }
        if fresh.len() <= MAX_TOASTS {
            for row in fresh {
                self.toasts.push(Toast {
                    text: ToastText::Reminder(row.clone()),
                    shown: None,
                });
            }
        } else {
            self.toasts.push(Toast {
                text: ToastText::Many(fresh.len() as u64),
                shown: None,
            });
        }
        if self.desktop == Desktop::Unavailable && self.notice == Notice::Unseen {
            self.notice = Notice::Showing;
        }
    }

    fn apply_write(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let Some((pending, kind)) = self.write else {
            return;
        };
        if pending != tag {
            return;
        }
        self.write = None;
        match (kind, result) {
            (Write::Save, Ok(Reply::Saved)) => {
                self.editor = None;
                self.reload_reminders();
            }
            (Write::Dismiss, Ok(Reply::Dismissed(id))) => {
                self.toasts.retain(
                    |toast| !matches!(&toast.text, ToastText::Reminder(row) if row.id == id),
                );
                self.reload_reminders();
            }
            (Write::Save, Err(failure)) => self.refuse_save(failure),
            (Write::Dismiss, Err(failure)) => self.failure = Some(failure),
            (_, _) => self.failure = Some(Failure::BackendUnavailable),
        }
    }

    fn refuse_save(&mut self, failure: Failure) {
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.saving = false;
        match failure {
            Failure::Backend(wl_backend_api::BackendError::Validation(error)) => {
                editor.focus = Some(error.field);
                editor.errors = vec![error];
            }
            other => editor.failure = Some(other),
        }
    }

    /// What was written changes what is pending and what is due.
    fn reload_reminders(&mut self) {
        self.reminders.invalidate();
        self.next_tick = None;
    }

    /// Asks for what the views need and has not been asked for.
    pub fn load(&mut self, cx: &mut Context) {
        self.language = cx.language;
        if self.today.needs_load() {
            let tag = self.today.begin(cx.tags, TODAY);
            cx.send(Command::Calendar(tag, Request::Today));
        }
        if self.anchor.is_none() {
            self.anchor = self.today.value().copied();
        }
        if self.reminders.needs_load() {
            let tag = self.reminders.begin(cx.tags, REMINDERS);
            cx.send(Command::Calendar(tag, Request::Reminders));
        }
        self.load_range(cx);
    }

    fn load_range(&mut self, cx: &mut Context) {
        let Some(anchor) = self.anchor else {
            return;
        };
        let span = layout::span(self.mode, anchor);
        if self.asked == Some(span) {
            return;
        }
        self.asked = Some(span);
        let query = CalendarQuery {
            from: span.0,
            to: span.1,
            kinds: Vec::new(),
            statuses: Vec::new(),
        };
        let tag = self.range.begin(cx.tags, RANGE);
        cx.send(Command::Calendar(tag, Request::Range(query)));
    }

    /// Asks for the due reminders once a minute and says how long to wait for
    /// the next question: the window asks for one repaint after that, so that
    /// no frame is drawn for nothing.
    pub fn tick(&mut self, at: Instant, cx: &mut Context) -> Duration {
        let next = *self.next_tick.get_or_insert(at);
        if at < next {
            return next - at;
        }
        let tag = cx.tags.next(DUE);
        self.due_tag = Some(tag);
        self.next_tick = Some(at + TICK);
        cx.send(Command::Calendar(tag, Request::Due));
        TICK
    }

    /// Marks the toasts the frame draws, drops the ones that have lived their
    /// time and says when the next one expires.
    pub fn expire_toasts(&mut self, at: Instant) -> Option<Duration> {
        for toast in &mut self.toasts {
            toast.shown.get_or_insert(at);
        }
        self.toasts.retain(|toast| {
            toast
                .shown
                .is_none_or(|shown| at.saturating_duration_since(shown) < TOAST_LIFETIME)
        });
        self.toasts
            .iter()
            .filter_map(|toast| toast.shown)
            .map(|shown| TOAST_LIFETIME.saturating_sub(at.saturating_duration_since(shown)))
            .min()
    }

    pub fn toasts(&self) -> &[Toast] {
        &self.toasts
    }

    pub fn anchor(&self) -> Option<CivilDate> {
        self.anchor
    }

    pub fn today(&self) -> Option<CivilDate> {
        self.today.value().copied()
    }

    pub fn today_failure(&self) -> Option<Failure> {
        self.today.failure()
    }

    pub fn range_failure(&self) -> Option<Failure> {
        self.range.failure()
    }

    pub fn entries(&self) -> Option<&[CalendarEntry]> {
        self.range.value().map(Vec::as_slice)
    }

    pub fn reminders_failure(&self) -> Option<Failure> {
        self.reminders.failure()
    }

    /// The pending reminders that are not due yet.
    pub fn upcoming(&self) -> Vec<&ReminderView> {
        let due: HashSet<ReminderId> = self.due.iter().map(|row| row.id).collect();
        let rows = self
            .reminders
            .value()
            .map(Vec::as_slice)
            .unwrap_or_default();
        rows.iter().filter(|row| !due.contains(&row.id)).collect()
    }

    pub fn due(&self) -> &[ReminderView] {
        &self.due
    }

    pub fn shows_notice(&self) -> bool {
        self.notice == Notice::Showing
    }

    /// The entries of the view by day, as the model places them and the status
    /// filter lets them through.
    pub fn groups(&self) -> Option<Vec<(CivilDate, Vec<usize>)>> {
        let (anchor, entries) = (self.anchor?, self.entries()?);
        let placed = layout::place(self.mode, anchor, entries);
        let wanted = |index: &usize| {
            self.filter
                .is_none_or(|status| entries[*index].status == status)
        };
        let groups = placed.into_iter().filter_map(|(on, indexes)| {
            let kept: Vec<usize> = indexes.into_iter().filter(wanted).collect();
            (!kept.is_empty()).then_some((on, kept))
        });
        Some(groups.collect())
    }

    #[cfg(test)]
    pub fn is_editing(&self) -> bool {
        self.editor.is_some()
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        self.failure = None;
        match intent {
            Intent::Today => self.anchor = self.today().or(self.anchor),
            Intent::Step(direction) => {
                self.anchor = self.anchor.map(|at| layout::step(self.mode, at, direction));
            }
            Intent::Mode(mode) => self.mode = mode,
            Intent::Filter(status) => self.filter = status,
            Intent::Open(index) => self.open(index, cx),
            Intent::Remind(index) => self.remind(index),
            Intent::Dismiss(id, revision) => self.dismiss(id, revision, cx),
            Intent::Save => self.save(cx),
            Intent::Cancel => self.editor = None,
            Intent::CloseToast(index) => {
                if index < self.toasts.len() {
                    self.toasts.remove(index);
                }
            }
            Intent::AcknowledgeNotice => self.notice = Notice::Dismissed,
            Intent::Retry => self.retry(),
        }
    }

    fn entry(&self, index: usize) -> Option<&CalendarEntry> {
        self.entries()?.get(index)
    }

    fn open(&mut self, index: usize, cx: &mut Context) {
        let Some(record) = self.entry(index).map(|entry| entry.record.clone()) else {
            return;
        };
        if let Some(route) = route_of(record.kind) {
            cx.navigate(route);
        }
        self.open_asked = Some(record);
    }

    fn remind(&mut self, index: usize) {
        let Some(subject) = self.entry(index).map(|entry| entry.record.clone()) else {
            return;
        };
        self.editor = Some(Editor {
            subject,
            due: String::new(),
            note: String::new(),
            errors: Vec::new(),
            failure: None,
            focus: None,
            saving: false,
        });
    }

    fn dismiss(&mut self, id: ReminderId, revision: i64, cx: &mut Context) {
        if self.write.is_some() {
            return;
        }
        let tag = cx.tags.next(WRITE);
        self.write = Some((tag, Write::Dismiss));
        cx.send(Command::Calendar(tag, Request::Dismiss(id, revision)));
    }

    /// Sends the reminder typed; an unreadable entry sends nothing.
    pub fn save(&mut self, cx: &mut Context) {
        if self.write.is_some() {
            return;
        }
        let language = self.language;
        let Some(editor) = &mut self.editor else {
            return;
        };
        editor.failure = None;
        match read(editor, language) {
            Ok(request) => {
                let tag = cx.tags.next(WRITE);
                editor.errors.clear();
                editor.saving = true;
                self.write = Some((tag, Write::Save));
                cx.send(Command::Calendar(tag, Request::Save(request)));
            }
            Err(errors) => {
                editor.focus = errors.first().map(|error| error.field);
                editor.errors = errors;
            }
        }
    }

    /// Reads the days again: the date of today and the entries.
    fn retry(&mut self) {
        self.today.invalidate();
        self.range.invalidate();
        self.asked = None;
        self.anchor = None;
    }

    /// The dataset may have changed: everything is read again.
    pub fn reload(&mut self) {
        self.retry();
        self.reminders.invalidate();
        self.due.clear();
        self.due_tag = None;
        self.next_tick = None;
        self.write = None;
        if let Some(editor) = &mut self.editor {
            editor.saving = false;
        }
    }
}

/// The reminder as typed: the time is read in the regional format of the
/// language and taken as UTC, which the form says.
fn read(editor: &Editor, language: Language) -> Result<SaveReminder, Vec<FieldError>> {
    let mut input = Input::new(language);
    let at = input.date_time(FieldId::ReminderDueAt, &editor.due);
    input.finish(())?;
    let due_at = at
        .ok_or_else(|| vec![refused(FieldId::ReminderDueAt, FieldReason::Required)])
        .and_then(|at| {
            let text = format!("{}T{:02}:{:02}:00.000Z", at.date(), at.hour(), at.minute());
            UtcTimestamp::parse_rfc3339(&text)
                .map_err(|_| vec![refused(FieldId::ReminderDueAt, FieldReason::OutOfRange)])
        })?;
    let note = editor.note.trim();
    Ok(SaveReminder {
        id: None,
        expected_revision: None,
        subject: editor.subject.clone(),
        due_at,
        note: (!note.is_empty()).then(|| note.to_owned()),
    })
}
