//! The calendar (V45, C46) and its reminders (C68): day, week, month and
//! timeline show the entries where the model places them, the status filter hides
//! what it does not name, Enter on an entry asks for its record, a due reminder is
//! a toast and a banner whatever the desktop can do, and the tick of 60 seconds
//! asks once and never loops (FR-80..FR-84).

use std::time::{Duration, Instant};

use eframe::egui::{self, accesskit};
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::Model;
use super::layout::{self, Mode};
use super::worker::{Reply, Request, handle};
use crate::features::{Context, Feature};
use crate::forms::flow::shown_date;
use crate::messages::Failure;
use crate::shell::{Leave, Route};
use crate::worker::{Command, RequestTag, Tags};

const TODAY: &str = "2026-12-16";

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("a date")
}

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn record(kind: RecordKind, n: u8) -> RecordRef {
    RecordRef {
        kind,
        id: id(n),
        code: Some(format!("R-{n}")),
        number: None,
    }
}

fn entry(n: u8, kind: CalendarKind, on: &str, status: CalendarStatus) -> CalendarEntry {
    let subject = match kind {
        CalendarKind::JobDeadline | CalendarKind::JobAssigned => RecordKind::Job,
        CalendarKind::QuoteRequested => RecordKind::Quote,
        CalendarKind::InvoiceDue => RecordKind::Invoice,
        CalendarKind::FollowUp => RecordKind::HistoryEntry,
        CalendarKind::Reminder => RecordKind::Reminder,
    };
    CalendarEntry {
        kind,
        record: record(subject, n),
        on: day(on),
        at: None,
        title: format!("Entry {n}"),
        status,
    }
}

/// Five entries of the week of the 16th: two on the day, then one on the 17th,
/// 18th and 20th.
fn five() -> Vec<CalendarEntry> {
    use CalendarKind as K;
    use CalendarStatus as S;
    vec![
        entry(0, K::JobDeadline, "2026-12-16", S::Open),
        entry(1, K::InvoiceDue, "2026-12-16", S::Done),
        entry(2, K::QuoteRequested, "2026-12-17", S::Open),
        entry(3, K::FollowUp, "2026-12-18", S::Overdue),
        entry(4, K::JobAssigned, "2026-12-20", S::Open),
    ]
}

fn reminder(n: u8, note: Option<&str>) -> ReminderView {
    ReminderView {
        id: ReminderId(id(n)),
        revision: 3,
        subject: record(RecordKind::Job, 9),
        due_at: UtcTimestamp::parse_rfc3339("2026-12-16T08:00:00.000Z").expect("a time"),
        note: note.map(str::to_owned),
        state: ReminderState::Pending,
        notified_at: None,
    }
}

fn page<T>(rows: Vec<T>) -> std::result::Result<Page<T>, BackendError> {
    Ok(Page {
        rows,
        next: None,
        total: None,
    })
}

fn ok<T>(value: T) -> std::result::Result<T, BackendError> {
    Ok(value)
}

struct Rig {
    model: Model,
    backend: MockBackend,
    tags: Tags,
    commands: Vec<Command>,
    ctx: egui::Context,
    language: Language,
    left: Option<Leave>,
}

impl Rig {
    /// A window whose first load reads the week of the 16th.
    fn opened(language: Language, pending: Vec<ReminderView>, due: Vec<ReminderView>) -> Self {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut rig = Self {
            model: Model::default(),
            backend: MockBackend::new(),
            tags: Tags::default(),
            commands: Vec::new(),
            ctx,
            language,
            left: None,
        };
        // The window asks the date, and so does the question of what is due.
        rig.backend.queue("finance_today", ok(day(TODAY)));
        rig.backend.queue("finance_today", ok(day(TODAY)));
        rig.backend.queue("list_reminders", page(pending));
        rig.backend.queue("list_reminders", page(due));
        rig.backend.queue("calendar", ok(five()));
        rig.pump();
        rig
    }

    fn frame(&mut self, events: Vec<egui::Event>) -> egui::FullOutput {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(900.0, 3000.0),
            )),
            events,
            ..Default::default()
        };
        let mut left = None;
        let output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
                self.model.show(ui, &mut cx);
                left = cx.requested();
            });
        });
        self.left = left.or(self.left);
        output
    }

    fn key(&mut self, key: egui::Key) {
        let event = egui::Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        self.frame(vec![event]);
    }

    /// Answers every request that is waiting, on the mock, until none is.
    fn pump(&mut self) {
        for _ in 0..8 {
            self.frame(Vec::new());
            self.frame(Vec::new());
            let waiting: Vec<(RequestTag, Request)> = std::mem::take(&mut self.commands)
                .into_iter()
                .filter_map(|command| match command {
                    Command::Calendar(tag, request) => Some((tag, request)),
                    _ => None,
                })
                .collect();
            if waiting.is_empty() {
                return;
            }
            for (tag, request) in waiting {
                let reply: std::result::Result<Reply, Failure> = handle(&self.backend, request);
                self.model.apply(tag, reply);
            }
        }
        panic!("the calendar never settled");
    }

    fn nodes(&mut self) -> Vec<(accesskit::NodeId, accesskit::Node)> {
        self.frame(Vec::new());
        let output = self.frame(Vec::new());
        let update = output.platform_output.accesskit_update;
        update.map(|update| update.nodes).unwrap_or_default()
    }

    fn shown(&mut self) -> Vec<String> {
        let texts = |(_, node): (_, accesskit::Node)| {
            [node.label(), node.value()].map(|text| text.map(str::to_owned))
        };
        self.nodes().into_iter().flat_map(texts).flatten().collect()
    }

    fn shows(&mut self, text: &str) -> bool {
        self.shown().iter().any(|shown| shown.contains(text))
    }

    fn tr(&self, context: &'static str) -> String {
        crate::i18n::catalog(self.language).tr(context).to_owned()
    }

    /// Whether Tab lands on a control whose name satisfies the test.
    fn reaches(&mut self, wanted: impl Fn(&str) -> bool) -> bool {
        self.frame(Vec::new());
        self.frame(Vec::new());
        for _ in 0..120 {
            let output = self.frame(Vec::new());
            let update = output.platform_output.accesskit_update;
            let focused = update.as_ref().and_then(|update| {
                let found = update.nodes.iter().find(|(id, _)| *id == update.focus);
                found.and_then(|(_, node)| name_of(update, node))
            });
            if focused.is_some_and(|name| wanted(&name)) {
                return true;
            }
            self.key(egui::Key::Tab);
        }
        false
    }

    fn reach_named(&mut self, name: &str) {
        assert!(
            self.reaches(|found| found == name),
            "Tab never reaches {name:?}"
        );
    }

    fn activate(&mut self, name: &str) {
        self.reach_named(name);
        self.key(egui::Key::Space);
        self.pump();
    }

    fn enter(&mut self, name: &str, text: &str) {
        self.reach_named(name);
        self.frame(vec![egui::Event::Text(text.to_owned())]);
        self.frame(Vec::new());
    }

    fn switch(&mut self, mode: &'static str) {
        self.backend.queue("calendar", ok(five()));
        let name = self.tr(mode);
        self.activate(&name);
    }

    fn calls(&self, method: &str) -> Vec<String> {
        let calls = self.backend.calls().into_iter();
        calls
            .filter(|call| call.method == method)
            .map(|call| call.arguments)
            .collect()
    }

    fn tick(&mut self, at: Instant) -> Duration {
        let mut cx = Context::new(self.language, &mut self.tags, &mut self.commands);
        self.model.tick(at, &mut cx)
    }

    fn requested(&self, wanted: &str) -> usize {
        let named = |command: &&Command| matches!(command, Command::Calendar(_, request) if format!("{request:?}").starts_with(wanted));
        self.commands.iter().filter(named).count()
    }
}

/// The accessible name of a node: its label, or the label it is labelled by.
fn name_of(update: &accesskit::TreeUpdate, node: &accesskit::Node) -> Option<String> {
    let labelled = node.labelled_by().iter().find_map(|id| {
        let (_, label) = update.nodes.iter().find(|(found, _)| found == id)?;
        label.label().or_else(|| label.value())
    });
    labelled.or_else(|| node.label()).map(str::to_owned)
}

#[test]
fn weekday_counts_from_monday() {
    assert_eq!(layout::weekday(day("2026-12-16")), 2);
    assert_eq!(layout::weekday(day("2000-01-01")), 5);
    assert_eq!(layout::weekday(day("2026-12-20")), 6);
    assert_eq!(layout::weekday(day("2026-12-14")), 0);
}

#[test]
fn spans_follow_the_mode_of_the_view() {
    let anchor = day(TODAY);
    assert_eq!(layout::span(Mode::Day, anchor), (anchor, anchor));
    assert_eq!(
        layout::span(Mode::Week, anchor),
        (day("2026-12-14"), day("2026-12-20"))
    );
    assert_eq!(
        layout::span(Mode::Month, anchor),
        (day("2026-12-01"), day("2026-12-31"))
    );
    let (from, to) = layout::span(Mode::Timeline, anchor);
    assert_eq!(from, anchor);
    assert_eq!(to, day("2027-03-15"));
    // The longest span of one query is 366 days.
    let leap = layout::span(Mode::Month, day("2024-02-10"));
    assert_eq!(leap, (day("2024-02-01"), day("2024-02-29")));
}

#[test]
fn stepping_moves_by_the_unit_of_the_mode() {
    let anchor = day("2026-12-31");
    assert_eq!(layout::step(Mode::Day, anchor, 1), day("2027-01-01"));
    assert_eq!(layout::step(Mode::Week, anchor, -1), day("2026-12-24"));
    assert_eq!(layout::step(Mode::Month, anchor, 1), day("2027-01-01"));
    assert_eq!(
        layout::step(Mode::Month, day("2026-01-15"), -1),
        day("2025-12-01")
    );
}

#[test]
fn fr_other_05_placement_follows_the_dates_of_the_entries() {
    let anchor = day(TODAY);
    let mut entries = five();
    entries.push(entry(
        5,
        CalendarKind::Reminder,
        "2027-01-02",
        CalendarStatus::Open,
    ));
    let on = |text: &str| day(text);
    let week = vec![
        (on("2026-12-16"), vec![0, 1]),
        (on("2026-12-17"), vec![2]),
        (on("2026-12-18"), vec![3]),
        (on("2026-12-20"), vec![4]),
    ];
    assert_eq!(
        layout::place(Mode::Day, anchor, &entries),
        vec![(on("2026-12-16"), vec![0, 1])]
    );
    assert_eq!(layout::place(Mode::Week, anchor, &entries), week);
    // The month ends on the 31st: the entry of the 2nd of January is outside.
    assert_eq!(layout::place(Mode::Month, anchor, &entries), week);
    let mut timeline = week;
    timeline.push((on("2027-01-02"), vec![5]));
    assert_eq!(layout::place(Mode::Timeline, anchor, &entries), timeline);
}

#[test]
fn fr_other_05_gui_views() {
    for language in [Language::It, Language::En] {
        let mut rig = Rig::opened(language, Vec::new(), Vec::new());
        // The week is the first view; the same five entries stay in every mode.
        for (mode, expected) in [
            ("calendar.mode.week", vec![0, 1, 2, 3, 4]),
            ("calendar.mode.day", vec![0, 1]),
            ("calendar.mode.month", vec![0, 1, 2, 3, 4]),
            ("calendar.mode.timeline", vec![0, 1, 2, 3, 4]),
        ] {
            rig.switch(mode);
            let shown = rig.shown();
            for n in 0..5 {
                let title = format!("Entry {n}");
                let found = shown.iter().any(|text| text.contains(&title));
                assert_eq!(found, expected.contains(&n), "{mode} {title}: {shown:?}");
            }
        }
        // The timeline and the week head each group with its date.
        rig.switch("calendar.mode.timeline");
        for date in ["2026-12-16", "2026-12-17", "2026-12-18", "2026-12-20"] {
            let text = shown_date(day(date), language);
            assert!(rig.shows(&text), "{text}");
        }
        // The asked span of each mode is the one of the layout.
        let asked = rig.calls("calendar");
        let spans = [
            "day: 14 }, to: CivilDate { year: 2026, month: 12, day: 20",
            "day: 16 }, to: CivilDate { year: 2026, month: 12, day: 16",
            "month: 12, day: 1 }, to: CivilDate { year: 2026, month: 12, day: 31",
            "day: 16 }, to: CivilDate { year: 2027, month: 3, day: 15",
        ];
        assert_eq!(asked.len(), spans.len(), "{asked:?}");
        for (query, span) in asked.iter().zip(spans) {
            assert!(query.contains(span), "{query} should span {span}");
        }
    }
}

#[test]
fn fr_other_05_status_filter_open_hides_the_paid_entry() {
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    assert!(rig.shows("Entry 1"));
    let open = rig.tr("calendar.status.open");
    rig.activate(&open);
    assert!(rig.shows("Entry 0"));
    assert!(!rig.shows("Entry 1"), "the done entry is hidden");
    assert!(!rig.shows("Entry 3"), "the overdue entry is hidden");
    assert!(rig.shows("Entry 4"));
    // One query served the week: the filter is applied on what was read.
    assert_eq!(rig.calls("calendar").len(), 1);
    let all = rig.tr("calendar.filter.all");
    rig.activate(&all);
    assert!(rig.shows("Entry 1"));
}

#[test]
fn fr_other_05_enter_on_an_entry_asks_for_its_record() {
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    assert!(rig.reaches(|name| name.contains("Entry 2")));
    rig.key(egui::Key::Enter);
    assert_eq!(rig.model.open_asked, Some(record(RecordKind::Quote, 2)));
    assert_eq!(rig.left, Some(Leave::To(Route::Quotes)));
}

#[test]
fn fr_other_05_a_due_reminder_is_a_toast_and_the_desktop_is_told_once() {
    for language in [Language::It, Language::En] {
        let due = reminder(1, Some("Call the client"));
        let mut rig = Rig::opened(language, vec![due.clone()], vec![due]);
        let toast = crate::i18n::catalog(language)
            .tr_args("calendar.toast.reminder", &[("text", "Call the client")]);
        let notice = rig.tr("calendar.notice.desktop");
        assert!(rig.shows(&toast), "{toast}");
        assert!(rig.shows(&notice), "{notice}");
        // Dismissing the notice is final: a later tick never brings it back.
        let understood = rig.tr("calendar.notice.dismiss");
        rig.activate(&understood);
        assert!(!rig.shows(&notice));
        rig.backend.queue(
            "list_reminders",
            page(vec![reminder(1, Some("Call the client"))]),
        );
        let at = Instant::now() + Duration::from_secs(61);
        rig.tick(at);
        rig.pump();
        assert!(!rig.shows(&notice), "the notice is shown once");
        assert_eq!(rig.model.toasts().len(), 1, "a reminder is announced once");
    }
}

#[test]
fn fr_other_05_due_means_by_the_end_of_the_backend_day() {
    let rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    let end = UtcTimestamp::parse_rfc3339("2026-12-16T23:59:59.999Z").expect("a time");
    let asked = rig.calls("list_reminders");
    assert_eq!(asked.len(), 2, "{asked:?}");
    // Every pending reminder is read for the list; the due ones by the day.
    assert!(asked[0].contains("due_before: None"), "{asked:?}");
    assert!(
        asked[1].contains(&format!("due_before: Some({end:?})")),
        "{asked:?}"
    );
    assert!(asked[1].contains("Pending"), "{asked:?}");
}

#[test]
fn fr_other_05_a_notifier_that_delivers_needs_no_notice() {
    let due = reminder(1, None);
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    rig.model.desktop = super::model::Desktop::Delivering;
    rig.backend.queue("finance_today", ok(day(TODAY)));
    rig.backend.queue("list_reminders", page(vec![due]));
    let at = Instant::now() + Duration::from_secs(61);
    rig.tick(at);
    rig.pump();
    let notice = rig.tr("calendar.notice.desktop");
    assert!(!rig.shows(&notice));
}

#[test]
fn fr_other_05_the_tick_asks_every_sixty_seconds_and_never_loops() {
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    let start = Instant::now() + Duration::from_secs(1_000);
    rig.commands.clear();
    // The first call after the window opened asks and waits a minute.
    assert_eq!(rig.tick(start), Duration::from_secs(60));
    assert_eq!(rig.requested("Due"), 1);
    // Calls inside the minute ask nothing and wait for what is left.
    assert_eq!(
        rig.tick(start + Duration::from_secs(10)),
        Duration::from_secs(50)
    );
    assert_eq!(
        rig.tick(start + Duration::from_secs(59)),
        Duration::from_secs(1)
    );
    assert_eq!(rig.requested("Due"), 1);
    assert_eq!(
        rig.tick(start + Duration::from_secs(60)),
        Duration::from_secs(60)
    );
    assert_eq!(rig.requested("Due"), 2);
}

#[test]
fn fr_other_05_every_frame_asks_for_one_repaint_after_the_wait_and_none_at_once() {
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    for _ in 0..3 {
        let output = rig.frame(Vec::new());
        let delays: Vec<Duration> = output
            .viewport_output
            .values()
            .map(|viewport| viewport.repaint_delay)
            .collect();
        assert_eq!(delays.len(), 1);
        assert!(
            delays[0] > Duration::from_secs(1),
            "{delays:?}: a busy loop"
        );
        assert!(delays[0] <= Duration::from_secs(60), "{delays:?}");
    }
}

/// The form of a reminder for the entry 2, open.
fn form(rig: &mut Rig) {
    let add = rig.tr("calendar.reminder.add");
    rig.activate(&add);
}

fn due_field(rig: &Rig) -> String {
    let label = rig.tr("field.reminder.due_at");
    crate::i18n::catalog(rig.language).tr_args("shell.field.required", &[("label", &label)])
}

#[test]
fn fr_other_05_a_time_that_cannot_be_read_is_refused_beside_its_field() {
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    form(&mut rig);
    let due = due_field(&rig);
    rig.enter(&due, "tomorrow");
    let save = rig.tr("shell.commit.save");
    rig.activate(&save);
    assert!(rig.calls("save_reminder").is_empty());
    let reason = rig.tr("field_reason.malformed");
    assert!(rig.shows(&reason), "{reason}");
}

#[test]
fn fr_other_05_a_reminder_is_created_for_an_entry() {
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    form(&mut rig);
    let due = due_field(&rig);
    rig.enter(&due, "16/12/2026 09:30");
    rig.backend.queue("save_reminder", ok(reminder(2, None)));
    rig.backend.queue("finance_today", ok(day(TODAY)));
    rig.backend
        .queue("list_reminders", page(vec![reminder(2, None)]));
    rig.backend
        .queue("list_reminders", page(Vec::<ReminderView>::new()));
    let save = rig.tr("shell.commit.save");
    rig.activate(&save);
    let sent = rig.calls("save_reminder");
    assert_eq!(sent.len(), 1, "{sent:?}");
    let when = UtcTimestamp::parse_rfc3339("2026-12-16T09:30:00.000Z").expect("a time");
    assert!(sent[0].contains(&format!("{when:?}")), "{sent:?}");
    assert!(sent[0].contains("id: None"), "{sent:?}");
    // The reminder is the one of the first entry of the agenda.
    assert!(sent[0].contains(&format!("{:?}", id(0))), "{sent:?}");
    assert!(!rig.model.is_editing(), "the form closed");
    assert_eq!(
        rig.calls("list_reminders").len(),
        4,
        "pending and due were read again"
    );
}

#[test]
fn fr_other_05_a_reminder_is_dismissed_at_the_revision_read() {
    let mut rig = Rig::opened(Language::En, vec![reminder(1, Some("Call"))], Vec::new());
    let dismissed = ReminderView {
        state: ReminderState::Dismissed,
        ..reminder(1, Some("Call"))
    };
    // The mock answers for the records it knows, at the revision it knows.
    rig.backend.know(id(1), 3);
    rig.backend.queue("dismiss_reminder", ok(dismissed));
    rig.backend.queue("finance_today", ok(day(TODAY)));
    rig.backend
        .queue("list_reminders", page(Vec::<ReminderView>::new()));
    rig.backend
        .queue("list_reminders", page(Vec::<ReminderView>::new()));
    let dismiss = rig.tr("calendar.reminder.dismiss");
    rig.activate(&dismiss);
    let sent = rig.calls("dismiss_reminder");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(
        sent[0].contains(", 3"),
        "the revision read is sent: {sent:?}"
    );
    assert!(!rig.shows("Call"), "the reminder is gone from the list");
}

#[test]
fn fr_other_05_a_failed_read_is_a_failure_and_never_an_empty_week() {
    let mut rig = Rig::opened(Language::En, Vec::new(), Vec::new());
    rig.model.invalidate();
    rig.backend.queue("finance_today", ok(day(TODAY)));
    rig.backend.queue("finance_today", ok(day(TODAY)));
    rig.backend
        .queue("list_reminders", page(Vec::<ReminderView>::new()));
    rig.backend
        .queue("list_reminders", page(Vec::<ReminderView>::new()));
    rig.backend.queue(
        "calendar",
        Err::<Vec<CalendarEntry>, _>(BackendError::Storage),
    );
    rig.pump();
    let texts = crate::i18n::catalog(Language::En);
    let failure = Failure::from(BackendError::Storage).message(texts);
    assert!(rig.shows(failure), "{failure}");
    let empty = rig.tr("calendar.empty");
    assert!(!rig.shows(&empty));
    let retry = rig.tr("shell.state.retry");
    rig.backend.queue("finance_today", ok(day(TODAY)));
    rig.backend.queue("calendar", ok(five()));
    rig.activate(&retry);
    assert!(rig.shows("Entry 0"));
}
