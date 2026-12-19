//! The timer, the recorded sessions, the C64 recovery prompt, the audited
//! correction and the confirmed application of time to a job line.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::model::{Model, clock, parse_duration, parse_stop};
use super::worker::{
    Active, Application, Correction, JobChoice, Listed, Overview, Preview, Reply, Request, handle,
    hours_text,
};
use crate::features::catalog::harness::{Frame, Screen};
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).expect("a time")
}

const JOB: &str = "JB-1 · Manual";

fn timer(state: SessionState, elapsed_seconds: u64) -> TimerView {
    TimerView {
        session: TimeSessionId(id(7)),
        revision: 4,
        job: JobId(id(5)),
        state,
        elapsed_seconds,
        running_since: (state == SessionState::Running).then(|| at("2026-12-16T09:00:00.000Z")),
        clock_went_back: false,
    }
}

fn entry(applied: bool) -> TimeEntryView {
    TimeEntryView {
        id: TimeEntryId(id(9)),
        revision: 2,
        job: JobId(id(5)),
        seconds: 5_400,
        started_on: CivilDate::parse("2026-12-15").expect("a date"),
        source: EntrySource::Timer,
        corrections: 0,
        applied,
    }
}

fn token() -> PlanToken {
    PlanToken("a".repeat(64))
}

/// The window over the module and a backend that answers every read.
struct Desk {
    screen: Screen,
    model: Model,
    timer: Option<Active>,
    entries: Vec<Listed>,
    writes: Vec<(RequestTag, Request)>,
    reads: usize,
}

impl Desk {
    fn new(language: Language) -> Self {
        let mut model = Model::default();
        model.now = || Some(at("2026-12-16T12:00:00.000Z"));
        let mut desk = Self {
            screen: Screen::new(language),
            model,
            timer: None,
            entries: Vec::new(),
            writes: Vec::new(),
            reads: 0,
        };
        desk.sync();
        desk
    }

    fn with_timer(language: Language, state: SessionState, elapsed: u64) -> Self {
        let mut desk = Self::new(language);
        desk.timer = Some(Active {
            timer: timer(state, elapsed),
            job: JOB.to_owned(),
        });
        desk.reload();
        desk
    }

    fn with_entry(language: Language, applied: bool) -> Self {
        let mut desk = Self::new(language);
        desk.entries = vec![Listed {
            entry: entry(applied),
            job: JOB.to_owned(),
        }];
        desk.reload();
        desk
    }

    fn reload(&mut self) {
        self.model.invalidate();
        self.sync();
    }

    fn overview(&self) -> Overview {
        Overview {
            timer: self.timer.clone(),
            jobs: vec![JobChoice {
                id: JobId(id(5)),
                label: JOB.to_owned(),
            }],
            entries: self.entries.clone(),
            next: None,
        }
    }

    /// Answers what was asked for until nothing more is.
    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Time(tag, request) = command else {
                    panic!("only time commands");
                };
                let reply = match request {
                    Request::Overview => {
                        self.reads += 1;
                        Reply::Overview(Box::new(self.overview()))
                    }
                    Request::Preview(entry) => Reply::Preview(Box::new(Preview {
                        entry: *entry,
                        job: JOB.to_owned(),
                        job_revision: 3,
                        current: "2.00".to_owned(),
                        added: Some("1.50".to_owned()),
                        token: token(),
                    })),
                    write => {
                        self.writes.push((tag, write));
                        continue;
                    }
                };
                self.model.apply(tag, Ok(reply));
            }
        }
    }

    fn press(&mut self, name: &str) -> Frame {
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn press_context(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press(&name)
    }

    fn enter_required(&mut self, context: &'static str, text: &str) {
        let name = self.screen.required(context);
        self.screen.enter(&mut self.model, &name, text);
        self.sync();
    }

    fn write(&mut self) -> (RequestTag, Request) {
        assert_eq!(self.writes.len(), 1, "one write");
        self.writes.remove(0)
    }

    fn refuse(&mut self, tag: RequestTag, error: BackendError) -> Frame {
        self.model.apply(tag, Err(Failure::from(error)));
        self.sync()
    }
}

const BOTH: [Language; 2] = [Language::It, Language::En];

#[test]
fn fr_other_02_gui_recovery() {
    for language in BOTH {
        let mut desk = Desk::with_timer(language, SessionState::RecoveryRequired, 5_400);
        let frame = desk.sync();
        assert!(
            frame.shows(&desk.screen.tr("time.recovery.title")),
            "C64 is open"
        );
        assert!(frame.shows("1:30:00"), "the elapsed value of the backend");
        assert!(frame.shows(&desk.screen.tr("time.recovery.keep")));
        assert!(frame.shows(&desk.screen.tr("time.recovery.stop")));

        // A stop time after now is refused on the field and nothing is sent.
        desk.enter_required("time.recovery.stop_at", "2026-12-16 13:00");
        let frame = desk.press_context("time.recovery.stop");
        assert!(frame.shows(&desk.screen.tr("field_reason.out_of_range")));
        assert!(desk.writes.is_empty(), "nothing was sent");
    }
}

#[test]
fn recovery_stops_at_the_entered_time_or_keeps_running() {
    let mut desk = Desk::with_timer(Language::En, SessionState::RecoveryRequired, 5_400);
    desk.enter_required("time.recovery.stop_at", "2026-12-16 11:30");
    desk.press_context("time.recovery.stop");
    let (_, request) = desk.write();
    let Request::Recover(session, 4, Recovery::StopAt(stopped)) = request else {
        panic!("not a stop: {request:?}");
    };
    assert_eq!(session, TimeSessionId(id(7)));
    assert_eq!(stopped, at("2026-12-16T11:30:00.000Z"));

    let mut desk = Desk::with_timer(Language::It, SessionState::RecoveryRequired, 5_400);
    desk.press_context("time.recovery.keep");
    let (_, request) = desk.write();
    assert!(matches!(
        request,
        Request::Recover(_, 4, Recovery::KeepRunning)
    ));
}

#[test]
fn a_malformed_stop_time_is_refused_without_a_request() {
    let mut desk = Desk::with_timer(Language::En, SessionState::RecoveryRequired, 60);
    desk.enter_required("time.recovery.stop_at", "yesterday");
    let frame = desk.press_context("time.recovery.stop");
    assert!(frame.shows(&desk.screen.tr("field_reason.malformed")));
    assert!(desk.writes.is_empty());
}

#[test]
fn fr_other_02_gui_apply() {
    for language in BOTH {
        let mut desk = Desk::with_entry(language, false);
        let apply = format!("{}: {JOB}", desk.screen.tr("time.apply"));
        let frame = desk.press(&apply);
        let hours = format!("1.50 {}", desk.screen.tr("time.unit.hours"));
        assert!(frame.shows(&hours), "the dry-run quantity is shown");
        assert!(desk.writes.is_empty(), "the dry run wrote nothing");

        desk.press_context("time.apply.confirm");
        let (_, request) = desk.write();
        let Request::Apply(application) = request else {
            panic!("not an application: {request:?}");
        };
        let Application {
            entry,
            job,
            expected_job_revision,
            token: sent,
        } = *application;
        assert_eq!(entry, TimeEntryId(id(9)));
        assert_eq!(job, JobId(id(5)));
        assert_eq!(expected_job_revision, 3, "the revision of the dry run");
        assert_eq!(sent, token());
        desk.sync();
        assert!(desk.writes.is_empty(), "sent once");
    }
}

#[test]
fn cancelling_the_apply_dialog_sends_nothing() {
    let mut desk = Desk::with_entry(Language::En, false);
    let apply = format!("{}: {JOB}", desk.screen.tr("time.apply"));
    desk.press(&apply);
    let frame = desk.press_context("policy.confirm.cancel");
    assert!(!frame.shows(&desk.screen.tr("time.apply.title")));
    assert!(desk.writes.is_empty());
}

#[test]
fn an_applied_entry_cannot_be_applied_again() {
    let mut desk = Desk::with_entry(Language::En, true);
    let frame = desk.sync();
    assert!(frame.shows(&desk.screen.tr("time.applied.yes")));
    let apply = format!("{}: {JOB}", desk.screen.tr("time.apply"));
    let reached = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        desk.screen.tab_to(&mut desk.model, &apply);
    }));
    assert!(reached.is_err(), "a disabled action is not reached by Tab");
}

#[test]
fn timer_active_names_the_job_that_is_running() {
    for language in BOTH {
        let mut desk = Desk::new(language);
        desk.press(JOB);
        desk.press_context("time.start");
        let (tag, request) = desk.write();
        assert!(matches!(request, Request::Start(job) if job == JobId(id(5))));

        let mut other = timer(SessionState::Running, 30);
        other.job = JobId(id(6));
        desk.timer = Some(Active {
            timer: other,
            job: "JB-2 · Other".to_owned(),
        });
        let frame = desk.refuse(tag, BackendError::TimerActive);
        let message = desk.screen.tr("time.busy").replace("{job}", "JB-2 · Other");
        assert!(frame.shows(&message), "{message}");
    }
}

#[test]
fn a_running_timer_pauses_and_a_paused_one_resumes_and_stops() {
    let mut desk = Desk::with_timer(Language::En, SessionState::Running, 90);
    let frame = desk.sync();
    assert!(frame.shows("0:01:30"));
    desk.press_context("time.pause");
    assert!(matches!(desk.write().1, Request::Pause(_, 4)));

    let mut desk = Desk::with_timer(Language::En, SessionState::Paused, 90);
    desk.press_context("time.stop");
    assert!(matches!(desk.write().1, Request::Stop(_, 4)));
    let mut desk = Desk::with_timer(Language::En, SessionState::Paused, 90);
    desk.press_context("time.resume");
    assert!(matches!(desk.write().1, Request::Resume(_, 4)));
}

#[test]
fn a_correction_needs_a_reason_and_is_sent_once_after_confirmation() {
    let mut desk = Desk::with_entry(Language::En, false);
    let correct = format!("{}: {JOB}", desk.screen.tr("time.correct"));
    desk.press(&correct);

    let frame = desk.press_context("time.correct.review");
    assert!(frame.shows(&desk.screen.tr("field_reason.required")));
    assert!(desk.writes.is_empty(), "no reason, nothing sent");

    desk.enter_required("time.correct.reason", "  Break not recorded ");
    let frame = desk.press_context("time.correct.review");
    assert!(frame.shows(&desk.screen.tr("time.correct.history")));
    assert!(desk.writes.is_empty(), "the review wrote nothing");

    desk.press_context("time.correct.confirm");
    let (_, request) = desk.write();
    let Request::Correct(correction) = request else {
        panic!("not a correction: {request:?}");
    };
    let Correction {
        entry,
        revision,
        seconds,
        reason,
    } = *correction;
    assert_eq!(entry, TimeEntryId(id(9)));
    assert_eq!((revision, seconds), (2, 5_400));
    assert_eq!(reason, "Break not recorded");
    desk.sync();
    assert!(desk.writes.is_empty(), "sent once");
}

#[test]
fn a_late_reply_is_ignored() {
    let mut desk = Desk::with_entry(Language::En, false);
    let stale = RequestTag {
        view: "time_overview",
        seq: 9_999,
        draft: None,
    };
    desk.model.apply(stale, Err(Failure::BackendUnavailable));
    let frame = desk.sync();
    assert!(!frame.shows(&desk.screen.tr("failure.backend_unavailable")));
    assert!(frame.shows("1:30:00"));
}

#[test]
fn entered_durations_and_times_are_read_exactly() {
    assert_eq!(parse_duration("1:15"), Some(4_500));
    assert_eq!(parse_duration("0:00:07"), Some(7));
    assert_eq!(parse_duration("1:60"), None);
    assert_eq!(parse_duration("-1:00"), None);
    assert_eq!(parse_duration("1.5"), None);
    assert_eq!(parse_duration("18446744073709551615:00"), None);
    assert_eq!(clock(5_400), "1:30:00");

    let now = Some(at("2026-12-16T12:00:00.000Z"));
    assert_eq!(
        parse_stop("2026-12-16 12:00", now),
        Ok(at("2026-12-16T12:00:00.000Z"))
    );
    assert_eq!(
        parse_stop("2026-12-16 12:01", now),
        Err(FieldReason::OutOfRange)
    );
    assert_eq!(
        parse_stop("2026-13-16 12:00", now),
        Err(FieldReason::Malformed)
    );
    assert_eq!(parse_stop("2026-12-16", now), Err(FieldReason::Malformed));
    assert_eq!(
        parse_stop("2026-12-16 12:00", None),
        Err(FieldReason::OutOfRange)
    );
}

#[test]
fn seconds_become_hours_to_two_decimals_half_up() {
    assert_eq!(hours_text(5_400), "1.50");
    assert_eq!(hours_text(18), "0.01");
    assert_eq!(hours_text(17), "0.00");
    assert_eq!(hours_text(0), "0.00");
    assert_eq!(hours_text(360_000), "100.00");
}

#[test]
fn the_worker_refuses_a_second_timer_and_the_view_can_name_the_first() {
    let backend = MockBackend::new();
    let job = JobId(id(5));
    backend.know(job.0, 1);
    let first = handle(&backend, &backend, Request::Start(job));
    assert!(matches!(first, Ok(Reply::Done)));
    let second = handle(&backend, &backend, Request::Start(job));
    assert!(matches!(
        second,
        Err(Failure::Backend(BackendError::TimerActive))
    ));
}

#[test]
fn the_default_clock_is_the_backends_and_not_the_system_time() {
    // The architecture gate keeps the system clock inside crates/platform.
    assert!(!include_str!("model.rs").contains("SystemTime"));
    let now = (Model::default().now)().expect("the production clock reads");
    assert!(now > at("2026-01-01T00:00:00.000Z"));
}
