//! The calendar views: day, week, month and timeline over one list of entries
//! (V45, C46), the reminders (C68), the toast of a reminder that fell due (C49)
//! and the banner that keeps it (C50). They draw what the model holds and
//! return what the owner asked for.
// <!-- CANON GAP: C46 asks for keyboard day navigation and an explicit time zone
// with DST checks. Moving by period is by buttons, since the arrow keys move the
// focus; and every time is UTC, as the backend keeps it, because the GUI has no
// local time-zone source (OQ-24). -->
// <!-- CANON GAP: V45 lists a client filter; CalendarQuery has no client field,
// so it is not offered. -->
// <!-- CANON GAP: C49 asks for a live announcement of a toast; egui offers it
// through the AccessKit node of the label, which the platform tests have not
// verified. -->

use std::collections::HashMap;
use std::time::Instant;

use eframe::egui::{self, accesskit};
use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date_time};
use wl_backend_api::{
    CalendarEntry, CalendarKind, CalendarStatus, CivilDate, CivilDateTime, FieldId, Language,
    RecordRef, ReminderView, UtcTimestamp,
};

use super::layout::{self, Mode};
use super::model::{Editor, Intent, Model, ToastText};
use crate::features::{Context, Feature};
use crate::forms::flow::{failed, shown_date};
use crate::i18n::Catalog;
use crate::widgets::form::{self, Commit, Field};
use crate::widgets::metrics::{FIELD_GAP, SECTION_GAP};
use crate::widgets::state::{self, Panel, PanelAction};

const CELL_MIN_WIDTH: f32 = 96.0;
const CELL_MAX_WIDTH: f32 = 112.0;
const CELL_MIN_HEIGHT: f32 = 80.0;
const CELL_GAP: f32 = 6.0;
const DAYS_PER_WEEK: usize = 7;
const BANNER_MIN_HEIGHT: f32 = 44.0;
const BANNER_PADDING: i8 = 12;
const TOAST_MAX_WIDTH: f32 = 380.0;
const TOAST_MARGIN: f32 = 12.0;
const MILLIS_PER_MINUTE: i64 = 60_000;
const MINUTES_PER_DAY: i64 = 1_440;
const MINUTES_PER_HOUR: i64 = 60;

const MODES: [(Mode, &str); 4] = [
    (Mode::Day, "calendar.mode.day"),
    (Mode::Week, "calendar.mode.week"),
    (Mode::Month, "calendar.mode.month"),
    (Mode::Timeline, "calendar.mode.timeline"),
];

const FILTERS: [(Option<CalendarStatus>, &str); 4] = [
    (None, "calendar.filter.all"),
    (Some(CalendarStatus::Open), "calendar.status.open"),
    (Some(CalendarStatus::Overdue), "calendar.status.overdue"),
    (Some(CalendarStatus::Done), "calendar.status.done"),
];

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let at = Instant::now();
        let mut wait = self.tick(at, cx);
        if let Some(expiry) = self.expire_toasts(at) {
            wait = wait.min(expiry);
        }
        let (texts, language) = (cx.texts, cx.language);
        let intent = egui::ScrollArea::vertical()
            .id_salt("calendar")
            .show(ui, |ui| page(ui, self, language, texts))
            .inner;
        let toast = toasts(ui, self, texts);
        // One repaint is asked for per frame, after the time to the next tick or
        // to the end of the toast that expires first.
        ui.ctx().request_repaint_after(wait);
        if let Some(intent) = intent.or(toast) {
            self.act(intent, cx);
            ui.ctx().request_repaint();
        }
    }

    fn invalidate(&mut self) {
        self.reload();
    }

    fn is_dirty(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::is_dirty)
    }

    fn is_saving(&self) -> bool {
        self.editor.as_ref().is_some_and(Editor::is_saving)
    }

    fn save(&mut self, cx: &mut Context) {
        Model::save(self, cx);
    }

    fn discard(&mut self) {
        self.editor = None;
    }

    fn close_editor(&mut self) {
        self.editor = None;
    }
}

fn page(
    ui: &mut egui::Ui,
    model: &mut Model,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = banners(ui, model, language, texts);
    ui.heading(texts.tr("calendar.title"));
    intent = intent.or(toolbar(ui, model, language, texts));
    if let Some(failure) = model.failure {
        failed(ui, failure, texts);
    }
    if let Some(editor) = &mut model.editor {
        intent = intent.or(editor_form(ui, editor, texts));
    }
    intent = intent.or(body(ui, model, language, texts));
    ui.add_space(SECTION_GAP);
    intent.or(reminders(ui, model, language, texts))
}

/// C50: what stays until the owner has seen it.
fn banners(
    ui: &mut egui::Ui,
    model: &Model,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    if model.shows_notice() {
        let tint = ui.visuals().warn_fg_color;
        banner(ui, tint, |ui| {
            let notice = ui.label(texts.tr("calendar.notice.desktop"));
            announce(ui, &notice);
            if ui.button(texts.tr("calendar.notice.dismiss")).clicked() {
                intent = Some(Intent::AcknowledgeNotice);
            }
        });
    }
    let due = model.due();
    if due.is_empty() {
        return intent;
    }
    let tint = ui.visuals().error_fg_color;
    banner(ui, tint, |ui| {
        let count = due.len().to_string();
        let summary = texts.tr_plural("calendar.banner.due", due.len() as u64, &[("n", &count)]);
        let summary = ui.strong(summary);
        announce(ui, &summary);
        for row in due {
            intent = intent.or(reminder_row(ui, row, language, texts));
        }
    });
    intent
}

fn banner(ui: &mut egui::Ui, tint: egui::Color32, add: impl FnOnce(&mut egui::Ui)) {
    egui::Frame::new()
        .stroke(egui::Stroke::new(1.0_f32, tint))
        .inner_margin(BANNER_PADDING)
        .show(ui, |ui| {
            ui.set_min_height(BANNER_MIN_HEIGHT);
            ui.vertical(add);
        });
    ui.add_space(FIELD_GAP / 2.0);
}

/// Asks the screen reader to say the text when it appears, where it can.
fn announce(ui: &egui::Ui, response: &egui::Response) {
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_live(accesskit::Live::Polite);
    });
}

fn toolbar(
    ui: &mut egui::Ui,
    model: &Model,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        if ui.button(texts.tr("calendar.today")).clicked() {
            intent = Some(Intent::Today);
        }
        if ui.button(texts.tr("calendar.previous")).clicked() {
            intent = Some(Intent::Step(-1));
        }
        if ui.button(texts.tr("calendar.next")).clicked() {
            intent = Some(Intent::Step(1));
        }
        if let Some(anchor) = model.anchor() {
            ui.strong(period(model.mode, anchor, language, texts));
        }
    });
    ui.horizontal_wrapped(|ui| {
        for (mode, context) in MODES {
            if ui
                .selectable_label(model.mode == mode, texts.tr(context))
                .clicked()
            {
                intent = Some(Intent::Mode(mode));
            }
        }
        ui.separator();
        ui.label(texts.tr("calendar.filter.label"));
        for (status, context) in FILTERS {
            if ui
                .selectable_label(model.filter == status, texts.tr(context))
                .clicked()
            {
                intent = Some(Intent::Filter(status));
            }
        }
    });
    ui.weak(texts.tr("calendar.zone"));
    ui.add_space(FIELD_GAP);
    intent
}

fn period(mode: Mode, anchor: CivilDate, language: Language, texts: &'static Catalog) -> String {
    let (from, to) = layout::span(mode, anchor);
    if from == to {
        return shown_date(from, language);
    }
    let (from, to) = (shown_date(from, language), shown_date(to, language));
    texts.tr_args("calendar.period", &[("from", &from), ("to", &to)])
}

fn body(
    ui: &mut egui::Ui,
    model: &Model,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let failure = model.today_failure().or(model.range_failure());
    if let Some(failure) = failure {
        let retry = state::error(ui, failure, texts);
        return retry.map(|_: PanelAction| Intent::Retry);
    }
    let (Some(groups), Some(entries), Some(anchor)) =
        (model.groups(), model.entries(), model.anchor())
    else {
        state::show(ui, Panel::Loading, None, texts);
        return None;
    };
    if groups.is_empty() {
        ui.label(texts.tr("calendar.empty"));
        return None;
    }
    ui.strong(texts.tr("calendar.agenda"));
    let month_fits = ui.available_width() >= month_width();
    if model.mode == Mode::Month && month_fits {
        month(ui, &groups, entries, anchor, model.today(), texts)
    } else {
        agenda(ui, &groups, entries, language, texts)
    }
}

fn month_width() -> f32 {
    DAYS_PER_WEEK as f32 * CELL_MIN_WIDTH + (DAYS_PER_WEEK - 1) as f32 * CELL_GAP
}

/// Day, week and timeline: the entries of each day under its date. This is also
/// what a month shows where its grid does not fit.
fn agenda(
    ui: &mut egui::Ui,
    groups: &[(CivilDate, Vec<usize>)],
    entries: &[CalendarEntry],
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    for (on, indexes) in groups {
        let name = weekday_name(layout::weekday(*on), texts);
        ui.add_space(FIELD_GAP / 2.0);
        ui.strong(format!("{name} {}", shown_date(*on, language)));
        for &index in indexes {
            ui.horizontal_wrapped(|ui| {
                intent = intent.or(entry_row(ui, &entries[index], index, texts));
            });
        }
    }
    intent
}

fn month(
    ui: &mut egui::Ui,
    groups: &[(CivilDate, Vec<usize>)],
    entries: &[CalendarEntry],
    anchor: CivilDate,
    today: Option<CivilDate>,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    let by_day: HashMap<CivilDate, &Vec<usize>> =
        groups.iter().map(|(on, indexes)| (*on, indexes)).collect();
    let cells = layout::month_cells(anchor);
    egui::Grid::new("calendar-month")
        .num_columns(DAYS_PER_WEEK)
        .min_col_width(CELL_MIN_WIDTH)
        .min_row_height(CELL_MIN_HEIGHT)
        .spacing([CELL_GAP, CELL_GAP])
        .show(ui, |ui| {
            for weekday in 0..DAYS_PER_WEEK {
                ui.strong(weekday_name(weekday as u8, texts));
            }
            ui.end_row();
            for (position, on) in cells.iter().enumerate() {
                let in_month = on.month_key() == anchor.month_key();
                let accent = (today == Some(*on)).then(|| ui.visuals().selection.stroke.color);
                let indexes = by_day.get(on).map(|indexes| indexes.as_slice());
                intent = intent.or(cell(ui, *on, in_month, accent, indexes, entries, texts));
                if position % DAYS_PER_WEEK == DAYS_PER_WEEK - 1 {
                    ui.end_row();
                }
            }
        });
    intent
}

/// One day of the grid; today is outlined in the accent colour (C46).
fn cell(
    ui: &mut egui::Ui,
    on: CivilDate,
    in_month: bool,
    accent: Option<egui::Color32>,
    indexes: Option<&[usize]>,
    entries: &[CalendarEntry],
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    let stroke = accent.map_or(egui::Stroke::NONE, |color| {
        egui::Stroke::new(2.0_f32, color)
    });
    egui::Frame::new().stroke(stroke).show(ui, |ui| {
        ui.set_min_size(egui::vec2(CELL_MIN_WIDTH, CELL_MIN_HEIGHT));
        ui.set_max_width(CELL_MAX_WIDTH);
        ui.vertical(|ui| {
            let day = on.day().to_string();
            if in_month {
                ui.strong(day);
            } else {
                ui.weak(day);
            }
            for &index in indexes.unwrap_or_default() {
                intent = intent.or(entry_row(ui, &entries[index], index, texts));
            }
        });
    });
    intent
}

fn entry_row(
    ui: &mut egui::Ui,
    entry: &CalendarEntry,
    index: usize,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    let mut label = egui::RichText::new(entry_label(entry, texts));
    if entry.status == CalendarStatus::Overdue {
        label = label.color(ui.visuals().error_fg_color);
    }
    if ui.add(egui::Button::new(label).wrap()).clicked() {
        intent = Some(Intent::Open(index));
    }
    if ui.small_button(texts.tr("calendar.reminder.add")).clicked() {
        intent = Some(Intent::Remind(index));
    }
    intent
}

/// The words of an entry: its time when it has one, its title, what it is and
/// where it stands. The colour only repeats the status.
fn entry_label(entry: &CalendarEntry, texts: &'static Catalog) -> String {
    let at = entry
        .at
        .map_or_else(String::new, |at| format!("{} UTC ", clock_of(at)));
    let (kind, status) = (
        kind_name(entry.kind, texts),
        status_name(entry.status, texts),
    );
    format!("{at}{} · {kind} · {status}", entry.title)
}

fn clock_of(at: UtcTimestamp) -> String {
    let minutes = (at.unix_millis() / MILLIS_PER_MINUTE).rem_euclid(MINUTES_PER_DAY);
    format!(
        "{:02}:{:02}",
        minutes / MINUTES_PER_HOUR,
        minutes % MINUTES_PER_HOUR
    )
}

fn kind_name(kind: CalendarKind, texts: &'static Catalog) -> &'static str {
    texts.tr(match kind {
        CalendarKind::JobDeadline => "calendar.kind.job_deadline",
        CalendarKind::JobAssigned => "calendar.kind.job_assigned",
        CalendarKind::QuoteRequested => "calendar.kind.quote_requested",
        CalendarKind::InvoiceDue => "calendar.kind.invoice_due",
        CalendarKind::FollowUp => "calendar.kind.follow_up",
        CalendarKind::Reminder => "calendar.kind.reminder",
    })
}

fn status_name(status: CalendarStatus, texts: &'static Catalog) -> &'static str {
    texts.tr(match status {
        CalendarStatus::Open => "calendar.status.open",
        CalendarStatus::Overdue => "calendar.status.overdue",
        CalendarStatus::Done => "calendar.status.done",
    })
}

fn weekday_name(weekday: u8, texts: &'static Catalog) -> &'static str {
    texts.tr(match weekday {
        0 => "calendar.weekday.mon",
        1 => "calendar.weekday.tue",
        2 => "calendar.weekday.wed",
        3 => "calendar.weekday.thu",
        4 => "calendar.weekday.fri",
        5 => "calendar.weekday.sat",
        _ => "calendar.weekday.sun",
    })
}

/// What a reminder is for: the number or code of its record.
fn subject_text(subject: &RecordRef) -> String {
    let name = subject.number.as_deref().or(subject.code.as_deref());
    name.map_or_else(|| subject.kind.code().to_owned(), str::to_owned)
}

/// A UTC time as the language writes it.
fn when_text(at: UtcTimestamp, language: Language) -> String {
    let minutes = (at.unix_millis().div_euclid(MILLIS_PER_MINUTE)).rem_euclid(MINUTES_PER_DAY);
    let hour = u8::try_from(minutes / MINUTES_PER_HOUR).unwrap_or_default();
    let minute = u8::try_from(minutes % MINUTES_PER_HOUR).unwrap_or_default();
    match CivilDateTime::new(at.date(), hour, minute) {
        Ok(at) => format_date_time(RegionalFormat::for_language(language), at),
        Err(_) => String::new(),
    }
}

/// The reminder as one line, with its dismissal.
fn reminder_row(
    ui: &mut egui::Ui,
    row: &ReminderView,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    ui.horizontal_wrapped(|ui| {
        let when = when_text(row.due_at, language);
        let due = texts.tr_args("calendar.reminder.due", &[("when", &when)]);
        let note = row.note.as_deref().map(|note| format!(" · {note}"));
        ui.label(format!(
            "{} · {due}{}",
            subject_text(&row.subject),
            note.unwrap_or_default()
        ));
        if ui.button(texts.tr("calendar.reminder.dismiss")).clicked() {
            intent = Some(Intent::Dismiss(row.id, row.revision));
        }
    });
    intent
}

/// The pending reminders that are not due yet; those due are in the banner.
fn reminders(
    ui: &mut egui::Ui,
    model: &Model,
    language: Language,
    texts: &'static Catalog,
) -> Option<Intent> {
    let mut intent = None;
    ui.heading(texts.tr("calendar.reminders.title"));
    if let Some(failure) = model.reminders_failure() {
        failed(ui, failure, texts);
        return None;
    }
    let upcoming = model.upcoming();
    if upcoming.is_empty() && model.due().is_empty() {
        ui.label(texts.tr("calendar.reminders.none"));
    }
    for row in upcoming {
        intent = intent.or(reminder_row(ui, row, language, texts));
    }
    intent
}

/// C68: the reminder of one record, typed in UTC.
fn editor_form(ui: &mut egui::Ui, editor: &mut Editor, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    ui.group(|ui| {
        ui.heading(texts.tr("calendar.reminder.new"));
        let record = subject_text(&editor.subject);
        ui.label(texts.tr_args("calendar.reminder.for", &[("record", &record)]));
        let due = Field {
            label: texts.tr("field.reminder.due_at"),
            required: true,
            error: editor.reason(FieldId::ReminderDueAt),
            focus: editor.focus == Some(FieldId::ReminderDueAt),
        };
        form::date_time(ui, due, &mut editor.due, texts);
        ui.weak(texts.tr("calendar.reminder.utc"));
        let note = Field {
            label: texts.tr("field.reminder.note"),
            required: false,
            error: editor.reason(FieldId::ReminderNote),
            focus: editor.focus == Some(FieldId::ReminderNote),
        };
        form::multiline(ui, note, &mut editor.note, texts);
        editor.focus = None;
        if let Some(failure) = editor.failure {
            failed(ui, failure, texts);
        }
        intent = match form::commit_bar(ui, editor.is_dirty(), editor.is_saving(), texts) {
            Some(Commit::Save) => Some(Intent::Save),
            Some(Commit::Cancel) => Some(Intent::Cancel),
            None => None,
        };
    });
    ui.add_space(FIELD_GAP);
    intent
}

/// C49: the reminders that just fell due, bottom right, for a few seconds.
fn toasts(ui: &mut egui::Ui, model: &Model, texts: &'static Catalog) -> Option<Intent> {
    let mut intent = None;
    if model.toasts().is_empty() {
        return None;
    }
    egui::Area::new(egui::Id::new("calendar-toasts"))
        .anchor(
            egui::Align2::RIGHT_BOTTOM,
            egui::vec2(-TOAST_MARGIN, -TOAST_MARGIN),
        )
        .order(egui::Order::Foreground)
        .show(ui.ctx(), |ui| {
            ui.set_max_width(TOAST_MAX_WIDTH);
            for (index, toast) in model.toasts().iter().enumerate() {
                let text = match &toast.text {
                    ToastText::Reminder(row) => {
                        let what = row
                            .note
                            .clone()
                            .unwrap_or_else(|| subject_text(&row.subject));
                        texts.tr_args("calendar.toast.reminder", &[("text", &what)])
                    }
                    ToastText::Many(count) => {
                        let n = count.to_string();
                        texts.tr_plural("calendar.banner.due", *count, &[("n", &n)])
                    }
                };
                egui::Frame::popup(ui.style()).show(ui, |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let label = ui.label(text);
                        announce(ui, &label);
                        if ui.button(texts.tr("calendar.toast.close")).clicked() {
                            intent = Some(Intent::CloseToast(index));
                        }
                    });
                });
            }
        });
    intent
}
