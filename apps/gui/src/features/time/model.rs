//! What the time module has loaded and the dialogs it has open. The views
//! return intents; the model turns them into tagged requests and applies only
//! the latest replies.

use std::time::Instant;

use wl_backend_api::{
    BackendError, FieldReason, JobId, Recovery, SessionState, TimeEntryView, TimerView,
    UtcTimestamp,
};

use super::worker::{
    Active, Application, Correction, JobChoice, Listed, Overview, Preview, Reply, Request,
};
use crate::features::Context;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

const OVERVIEW: &str = "time_overview";
const MORE: &str = "time_more";
const PREVIEW: &str = "time_preview";
const WRITE: &str = "time_write";

/// The most characters of a reason (spec 5.1.4).
const MAX_REASON_CHARS: usize = 500;

/// Everything one read of the module answered.
pub struct Loaded {
    pub timer: Option<Active>,
    pub jobs: Vec<JobChoice>,
    pub entries: Vec<Listed>,
    pub next: Option<wl_backend_api::Cursor>,
    /// When the timer was read: the running display counts from here.
    pub received: Instant,
}

impl Loaded {
    fn new(overview: Overview) -> Self {
        Self {
            timer: overview.timer,
            jobs: overview.jobs,
            entries: overview.entries,
            next: overview.next,
            received: Instant::now(),
        }
    }

    /// The backend's seconds plus the time since they were read, only while
    /// the timer runs (C64: a monotonic display of what the backend holds).
    pub fn elapsed(&self) -> Option<u64> {
        let timer = &self.timer.as_ref()?.timer;
        let running = timer.state == SessionState::Running;
        let since = if running {
            self.received.elapsed().as_secs()
        } else {
            0
        };
        Some(timer.elapsed_seconds.saturating_add(since))
    }

    pub fn recovering(&self) -> Option<&Active> {
        let active = self.timer.as_ref()?;
        (active.timer.state == SessionState::RecoveryRequired).then_some(active)
    }
}

/// What the last action ended with.
pub enum Notice {
    Failure(Failure),
    Applied { job: String, quantity: String },
}

/// The correction of one entry: what the owner typed.
pub struct Correcting {
    pub entry: TimeEntryView,
    pub job: String,
    pub duration: String,
    pub reason: String,
    pub duration_error: Option<FieldReason>,
    pub reason_error: Option<FieldReason>,
    pub focus: bool,
}

pub enum Dialog {
    None,
    Correct(Box<Correcting>),
    /// The correction as it would be written, awaiting the confirmation (C51).
    Review(Box<Correcting>, u64, bool),
    Apply(Box<Preview>, bool),
}

/// The choice of the recovery prompt (C64).
#[derive(Default)]
pub struct Recovering {
    pub stop_at: String,
    pub error: Option<FieldReason>,
}

/// The production clock: the one the backend reads, through its crate.
fn production_now() -> Option<UtcTimestamp> {
    Some(wl_backend_local::utc_now())
}

pub struct Model {
    /// The clock the stop time is checked against.
    pub(super) now: fn() -> Option<UtcTimestamp>,
    pub(super) loaded: Option<Result<Loaded, Failure>>,
    pub(super) selected: Option<JobId>,
    pub(super) recovering: Recovering,
    pub(super) dialog: Dialog,
    pub(super) notice: Option<Notice>,
    reading: Option<RequestTag>,
    paging: Option<RequestTag>,
    previewing: Option<RequestTag>,
    writing: Option<RequestTag>,
}

impl Default for Model {
    fn default() -> Self {
        Self {
            now: production_now,
            loaded: None,
            selected: None,
            recovering: Recovering::default(),
            dialog: Dialog::None,
            notice: None,
            reading: None,
            paging: None,
            previewing: None,
            writing: None,
        }
    }
}

impl Model {
    pub fn is_busy(&self) -> bool {
        self.writing.is_some() || self.previewing.is_some()
    }

    pub(super) fn load_if_needed(&mut self, cx: &mut Context) {
        if self.loaded.is_none() && self.reading.is_none() {
            let tag = cx.tags.next(OVERVIEW);
            self.reading = Some(tag);
            cx.send(Command::Time(tag, Request::Overview));
        }
    }

    pub(super) fn retry(&mut self) {
        self.loaded = None;
        self.reading = None;
    }

    pub(super) fn more(&mut self, cx: &mut Context) {
        let next = match &self.loaded {
            Some(Ok(loaded)) if self.paging.is_none() => loaded.next.clone(),
            _ => None,
        };
        if let Some(cursor) = next {
            let tag = cx.tags.next(MORE);
            self.paging = Some(tag);
            cx.send(Command::Time(tag, Request::Entries(cursor)));
        }
    }

    /// Sends at most one change at a time.
    fn write(&mut self, cx: &mut Context, request: Request) {
        if self.is_busy() {
            return;
        }
        let tag = cx.tags.next(WRITE);
        self.writing = Some(tag);
        self.notice = None;
        cx.send(Command::Time(tag, request));
    }

    pub(super) fn start(&mut self, cx: &mut Context) {
        if let Some(job) = self.selected {
            self.write(cx, Request::Start(job));
        }
    }

    pub(super) fn pause(&mut self, cx: &mut Context, timer: &TimerView) {
        self.write(cx, Request::Pause(timer.session, timer.revision));
    }

    pub(super) fn resume(&mut self, cx: &mut Context, timer: &TimerView) {
        self.write(cx, Request::Resume(timer.session, timer.revision));
    }

    pub(super) fn stop(&mut self, cx: &mut Context, timer: &TimerView) {
        self.write(cx, Request::Stop(timer.session, timer.revision));
    }

    /// Keeps the session running after a restart.
    pub(super) fn keep_running(&mut self, cx: &mut Context, timer: &TimerView) {
        let request = Request::Recover(timer.session, timer.revision, Recovery::KeepRunning);
        self.write(cx, request);
    }

    /// Stops the session at the typed time; a time after now sends nothing.
    pub(super) fn stop_at(&mut self, cx: &mut Context, timer: &TimerView) {
        match parse_stop(&self.recovering.stop_at, (self.now)()) {
            Ok(at) => {
                self.recovering.error = None;
                let request = Request::Recover(timer.session, timer.revision, Recovery::StopAt(at));
                self.write(cx, request);
            }
            Err(reason) => self.recovering.error = Some(reason),
        }
    }

    pub(super) fn open_correction(&mut self, listed: &Listed) {
        self.dialog = Dialog::Correct(Box::new(Correcting {
            entry: listed.entry.clone(),
            job: listed.job.clone(),
            duration: clock(listed.entry.seconds),
            reason: String::new(),
            duration_error: None,
            reason_error: None,
            focus: true,
        }));
    }

    /// Checks the typed correction and moves on to its confirmation.
    pub(super) fn review_correction(&mut self) {
        let Dialog::Correct(form) = std::mem::replace(&mut self.dialog, Dialog::None) else {
            return;
        };
        let mut form = form;
        let seconds = parse_duration(&form.duration);
        form.duration_error = seconds.is_none().then_some(FieldReason::Malformed);
        form.reason_error = reason_error(&form.reason);
        form.focus = false;
        match seconds {
            Some(seconds) if form.reason_error.is_none() => {
                self.dialog = Dialog::Review(form, seconds, true);
            }
            _ => self.dialog = Dialog::Correct(form),
        }
    }

    pub(super) fn back_to_correction(&mut self) {
        if let Dialog::Review(form, ..) = std::mem::replace(&mut self.dialog, Dialog::None) {
            self.dialog = Dialog::Correct(form);
        }
    }

    pub(super) fn confirm_correction(&mut self, cx: &mut Context) {
        let Dialog::Review(form, seconds, _) = std::mem::replace(&mut self.dialog, Dialog::None)
        else {
            return;
        };
        let correction = Correction {
            entry: form.entry.id,
            revision: form.entry.revision,
            seconds,
            reason: form.reason.trim().to_owned(),
        };
        self.write(cx, Request::Correct(Box::new(correction)));
    }

    /// Asks the backend for the dry run of applying an entry.
    pub(super) fn open_apply(&mut self, cx: &mut Context, entry: &TimeEntryView) {
        if self.is_busy() {
            return;
        }
        let tag = cx.tags.next(PREVIEW);
        self.previewing = Some(tag);
        self.notice = None;
        cx.send(Command::Time(
            tag,
            Request::Preview(Box::new(entry.clone())),
        ));
    }

    pub(super) fn confirm_apply(&mut self, cx: &mut Context) {
        let Dialog::Apply(preview, _) = std::mem::replace(&mut self.dialog, Dialog::None) else {
            return;
        };
        let application = Application {
            entry: preview.entry.id,
            job: preview.entry.job,
            expected_job_revision: preview.job_revision,
            token: preview.token,
        };
        self.write(cx, Request::Apply(Box::new(application)));
    }

    pub(super) fn close_dialog(&mut self) {
        self.dialog = Dialog::None;
    }

    /// Applies the reply of the worker; a late one changes nothing.
    pub fn apply(&mut self, tag: RequestTag, reply: Result<Reply, Failure>) {
        match tag.view {
            OVERVIEW if self.reading == Some(tag) => {
                self.reading = None;
                self.loaded = Some(reply.and_then(read));
            }
            MORE if self.paging == Some(tag) => {
                self.paging = None;
                self.append(reply);
            }
            PREVIEW if self.previewing == Some(tag) => {
                self.previewing = None;
                match reply {
                    Ok(Reply::Preview(preview)) => self.dialog = Dialog::Apply(preview, true),
                    Ok(_) => {}
                    Err(failure) => self.notice = Some(Notice::Failure(failure)),
                }
            }
            WRITE if self.writing == Some(tag) => {
                self.writing = None;
                self.written(reply);
            }
            _ => {}
        }
    }

    fn append(&mut self, reply: Result<Reply, Failure>) {
        match (reply, &mut self.loaded) {
            (Ok(Reply::Entries(rows, next)), Some(Ok(loaded))) => {
                loaded.entries.extend(rows);
                loaded.next = next;
            }
            (Err(failure), _) => self.notice = Some(Notice::Failure(failure)),
            _ => {}
        }
    }

    fn written(&mut self, reply: Result<Reply, Failure>) {
        match reply {
            Ok(Reply::Applied(applied)) => {
                self.notice = Some(Notice::Applied {
                    job: applied.job,
                    quantity: applied.quantity,
                });
            }
            Ok(_) => self.notice = None,
            Err(failure) => self.notice = Some(Notice::Failure(failure)),
        }
        // What the backend holds is read again, also after a refusal: the
        // timer another start named is then on the screen.
        self.retry();
    }

    /// The dataset may have changed: what was read is dropped, a change in
    /// flight counts as failed and its late reply is ignored.
    pub fn invalidate(&mut self) {
        self.retry();
        self.paging = None;
        self.previewing = None;
        if self.writing.take().is_some() {
            self.notice = Some(Notice::Failure(Failure::BackendUnavailable));
        }
        self.dialog = Dialog::None;
    }
}

fn read(reply: Reply) -> Result<Loaded, Failure> {
    match reply {
        Reply::Overview(overview) => Ok(Loaded::new(*overview)),
        _ => Err(Failure::Backend(BackendError::Unsupported)),
    }
}

pub fn reason_error(reason: &str) -> Option<FieldReason> {
    match reason.trim().chars().count() {
        0 => Some(FieldReason::Required),
        count if count > MAX_REASON_CHARS => Some(FieldReason::TooLong),
        _ => None,
    }
}

/// Plain digits only: no sign, no space, no decimal point.
fn number(part: &str) -> Option<u64> {
    let plain = !part.is_empty() && part.bytes().all(|byte| byte.is_ascii_digit());
    plain.then(|| part.parse().ok()).flatten()
}

/// `H:MM` or `H:MM:SS`, as shown by [`clock`].
pub fn parse_duration(text: &str) -> Option<u64> {
    let parts: Vec<&str> = text.trim().split(':').collect();
    let (hours, minutes, seconds) = match parts.as_slice() {
        [h, m] => (number(h)?, number(m)?, 0),
        [h, m, s] => (number(h)?, number(m)?, number(s)?),
        _ => return None,
    };
    if minutes > 59 || seconds > 59 {
        return None;
    }
    hours
        .checked_mul(3_600)?
        .checked_add(minutes * 60 + seconds)
}

/// The stop time typed as `YYYY-MM-DD HH:MM` in UTC (the interface has no
/// local time-zone source, OQ-24). It must be a valid time and not after now.
pub fn parse_stop(text: &str, now: Option<UtcTimestamp>) -> Result<UtcTimestamp, FieldReason> {
    let text = text.trim();
    let (date, time) = text.split_once(' ').ok_or(FieldReason::Malformed)?;
    let strict = format!("{date}T{}:00.000Z", time.trim());
    let at = UtcTimestamp::parse_rfc3339(&strict).map_err(|_| FieldReason::Malformed)?;
    match now {
        Some(now) if at <= now => Ok(at),
        _ => Err(FieldReason::OutOfRange),
    }
}

/// Seconds as `H:MM:SS`.
pub fn clock(seconds: u64) -> String {
    format!(
        "{}:{:02}:{:02}",
        seconds / 3_600,
        seconds / 60 % 60,
        seconds % 60
    )
}
