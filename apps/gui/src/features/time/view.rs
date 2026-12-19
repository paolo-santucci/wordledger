//! The time views: the timer (V83, C64), the recorded sessions, the correction
//! (V130) and the apply-to-job dialogs (C51).
// <!-- CANON GAP: C20 asks for a "Now" shortcut and a local time zone; the
// interface has neither (OQ-24), so the stop time of the recovery prompt is
// typed in UTC. -->

use eframe::egui;
use wl_backend_api::{BackendError, EntrySource, JobId, SessionState};

use super::model::{Correcting, Dialog, Loaded, Model, Notice, clock};
use super::worker::Listed;
use crate::features::Context;
use crate::i18n::Catalog;
use crate::widgets::dialog::{self, Confirmation};
use crate::widgets::form::{self, Field};
use crate::widgets::metrics::{CONTROL_HEIGHT, FIELD_GAP, SECTION_GAP};
use crate::widgets::state::{self, PanelAction};

/// The elapsed readout of C64.
const ELAPSED_SIZE: f32 = 32.0;
const TICK: std::time::Duration = std::time::Duration::from_secs(1);

/// What the views ask the model for.
enum Intent {
    Select(JobId),
    Start,
    Pause,
    Resume,
    Stop,
    Correct(usize),
    Apply(usize),
    More,
    Retry,
}

fn control(ui: &mut egui::Ui, enabled: bool, text: &str) -> bool {
    let button = egui::Button::new(text).min_size(egui::vec2(0.0, CONTROL_HEIGHT));
    ui.add_enabled(enabled, button).clicked()
}

/// A row action named by its record, so that a screen reader tells the rows apart.
fn row_action(ui: &mut egui::Ui, enabled: bool, text: &str, record: &str) -> bool {
    let response = ui.add_enabled(enabled, egui::Button::new(text));
    let name = format!("{text}: {record}");
    response
        .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, enabled, name.clone()));
    response.clicked()
}

fn state_text(state: SessionState, texts: &'static Catalog) -> &'static str {
    texts.tr(match state {
        SessionState::Running => "time.state.running",
        SessionState::Paused => "time.state.paused",
        SessionState::RecoveryRequired => "time.state.recovery",
    })
}

fn source_text(source: EntrySource, texts: &'static Catalog) -> &'static str {
    texts.tr(match source {
        EntrySource::Timer => "time.source.timer",
        EntrySource::Manual => "time.source.manual",
    })
}

impl Model {
    pub(super) fn draw(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        self.load_if_needed(cx);
        ui.heading(texts.tr("time.title"));
        self.show_notice(ui, texts);
        let busy = self.is_busy();
        let mut intents = Vec::new();
        match &self.loaded {
            None => {
                ui.spinner();
                ui.label(texts.tr("shell.state.loading"));
            }
            Some(Err(failure)) => {
                if state::error(ui, *failure, texts) == Some(PanelAction::Retry) {
                    intents.push(Intent::Retry);
                }
            }
            Some(Ok(loaded)) => {
                timer_panel(ui, loaded, self.selected, busy, texts, &mut intents);
                ui.add_space(SECTION_GAP);
                entries_panel(ui, loaded, busy, texts, &mut intents);
            }
        }
        for intent in intents {
            self.handle(intent, cx);
        }
        self.show_dialogs(ui.ctx(), cx);
    }

    fn handle(&mut self, intent: Intent, cx: &mut Context) {
        let timer = self.timer();
        match (intent, timer) {
            (Intent::Select(job), _) => self.selected = Some(job),
            (Intent::Start, _) => self.start(cx),
            (Intent::Pause, Some(timer)) => self.pause(cx, &timer),
            (Intent::Resume, Some(timer)) => self.resume(cx, &timer),
            (Intent::Stop, Some(timer)) => self.stop(cx, &timer),
            (Intent::Correct(row), _) => {
                if let Some(listed) = self.listed(row) {
                    self.open_correction(&listed);
                }
            }
            (Intent::Apply(row), _) => {
                if let Some(listed) = self.listed(row) {
                    self.open_apply(cx, &listed.entry);
                }
            }
            (Intent::More, _) => self.more(cx),
            (Intent::Retry, _) => self.retry(),
            _ => {}
        }
    }

    fn loaded(&self) -> Option<&Loaded> {
        self.loaded.as_ref()?.as_ref().ok()
    }

    fn timer(&self) -> Option<wl_backend_api::TimerView> {
        Some(self.loaded()?.timer.as_ref()?.timer.clone())
    }

    fn listed(&self, row: usize) -> Option<Listed> {
        self.loaded()?.entries.get(row).cloned()
    }

    fn show_notice(&self, ui: &mut egui::Ui, texts: &'static Catalog) {
        match &self.notice {
            None => {}
            Some(Notice::Applied { job, quantity }) => {
                let message = texts.tr_args(
                    "time.apply.done",
                    &[("job", job.as_str()), ("quantity", quantity.as_str())],
                );
                ui.label(message);
            }
            Some(Notice::Failure(failure)) => {
                let color = ui.visuals().error_fg_color;
                let active = self.loaded().and_then(|loaded| loaded.timer.as_ref());
                let message = match (failure, active) {
                    (
                        crate::messages::Failure::Backend(BackendError::TimerActive),
                        Some(active),
                    ) => texts.tr_args("time.busy", &[("job", active.job.as_str())]),
                    _ => failure.message(texts).to_owned(),
                };
                ui.colored_label(color, format!("⚠ {message}"));
                if let Some(detail) = failure.detail(texts) {
                    ui.label(detail);
                }
            }
        }
    }

    fn show_dialogs(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let texts = cx.texts;
        if let Some(Ok(loaded)) = &self.loaded
            && let Some(active) = loaded.recovering()
        {
            let timer = active.timer.clone();
            let elapsed = clock(timer.elapsed_seconds);
            let job = active.job.clone();
            self.recovery_prompt(ctx, cx, &timer, &job, &elapsed);
            return;
        }
        match &mut self.dialog {
            Dialog::None => {}
            Dialog::Correct(_) => self.correction_form(ctx, texts),
            Dialog::Review(..) => self.correction_review(ctx, cx),
            Dialog::Apply(..) => self.apply_review(ctx, cx),
        }
    }

    /// C64: after a restart the owner chooses what counts.
    fn recovery_prompt(
        &mut self,
        ctx: &egui::Context,
        cx: &mut Context,
        timer: &wl_backend_api::TimerView,
        job: &str,
        elapsed: &str,
    ) {
        let texts = cx.texts;
        let busy = self.is_busy();
        let (mut keep, mut stop) = (false, false);
        let error = self.recovering.error;
        egui::Modal::new(egui::Id::new("time_recovery")).show(ctx, |ui| {
            ui.strong(texts.tr("time.recovery.title"));
            let body = texts.tr_args("time.recovery.body", &[("job", job), ("elapsed", elapsed)]);
            ui.label(body);
            ui.add_space(FIELD_GAP);
            keep = control(ui, !busy, texts.tr("time.recovery.keep"));
            ui.add_space(FIELD_GAP);
            let field = Field {
                label: texts.tr("time.recovery.stop_at"),
                required: true,
                error,
                focus: false,
            };
            form::text(ui, field, &mut self.recovering.stop_at, texts);
            ui.weak(texts.tr("time.stop_at.hint"));
            stop = control(ui, !busy, texts.tr("time.recovery.stop"));
        });
        if keep {
            self.keep_running(cx, timer);
        } else if stop {
            self.stop_at(cx, timer);
        }
    }

    /// V130: what is corrected and why, before it is reviewed.
    fn correction_form(&mut self, ctx: &egui::Context, texts: &'static Catalog) {
        let Dialog::Correct(form_state) = &mut self.dialog else {
            return;
        };
        let (mut review, mut cancel) = (false, false);
        let modal = egui::Modal::new(egui::Id::new("time_correct")).show(ctx, |ui| {
            correction_fields(ui, form_state, texts);
            ui.horizontal(|ui| {
                cancel = control(ui, true, texts.tr("shell.commit.cancel"));
                review = control(ui, true, texts.tr("time.correct.review"));
            });
        });
        if review {
            self.review_correction();
        } else if cancel || modal.should_close() {
            self.close_dialog();
        }
    }

    fn correction_review(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let texts = cx.texts;
        let Dialog::Review(form_state, seconds, focus) = &mut self.dialog else {
            return;
        };
        let lines = [
            texts.tr_args("time.correct.line_job", &[("job", form_state.job.as_str())]),
            texts.tr_args(
                "time.correct.line_recorded",
                &[("duration", clock(form_state.entry.seconds).as_str())],
            ),
            texts.tr_args(
                "time.correct.line_proposed",
                &[("duration", clock(*seconds).as_str())],
            ),
            texts.tr_args(
                "time.correct.line_reason",
                &[("reason", form_state.reason.trim())],
            ),
            texts.tr("time.correct.history").to_owned(),
        ];
        let consequences: Vec<&str> = lines.iter().map(String::as_str).collect();
        let confirmation = Confirmation {
            id: "time_correct_review",
            title: texts.tr("time.correct.confirm_title"),
            consequences: &consequences,
            accept: texts.tr("time.correct.confirm"),
            role: crate::widgets::button::ActionRole::Primary,
        };
        match dialog::show(ctx, &confirmation, focus, texts) {
            Some(true) => self.confirm_correction(cx),
            Some(false) => self.back_to_correction(),
            None => {}
        }
    }

    /// C51: the dry run is shown and nothing is written before the owner accepts.
    fn apply_review(&mut self, ctx: &egui::Context, cx: &mut Context) {
        let texts = cx.texts;
        let Dialog::Apply(preview, focus) = &mut self.dialog else {
            return;
        };
        let adds = match &preview.added {
            Some(hours) => {
                let quantity = format!("{hours} {}", texts.tr("time.unit.hours"));
                texts.tr_args(
                    "time.apply.adds",
                    &[
                        ("quantity", quantity.as_str()),
                        ("job", preview.job.as_str()),
                    ],
                )
            }
            None => texts.tr_args(
                "time.apply.adds_duration",
                &[
                    ("duration", clock(preview.entry.seconds).as_str()),
                    ("job", preview.job.as_str()),
                ],
            ),
        };
        let lines = [
            adds,
            texts.tr_args(
                "time.apply.current",
                &[("quantity", preview.current.as_str())],
            ),
            texts.tr("time.apply.no_invoice").to_owned(),
        ];
        let consequences: Vec<&str> = lines.iter().map(String::as_str).collect();
        let confirmation = Confirmation {
            id: "time_apply",
            title: texts.tr("time.apply.title"),
            consequences: &consequences,
            accept: texts.tr("time.apply.confirm"),
            role: crate::widgets::button::ActionRole::Primary,
        };
        match dialog::show(ctx, &confirmation, focus, texts) {
            Some(true) => self.confirm_apply(cx),
            Some(false) => self.close_dialog(),
            None => {}
        }
    }
}

fn correction_fields(ui: &mut egui::Ui, correcting: &mut Correcting, texts: &'static Catalog) {
    ui.strong(texts.tr("time.correct.title"));
    form::read_only(ui, texts.tr("time.col.job"), &correcting.job);
    let recorded = clock(correcting.entry.seconds);
    form::read_only(ui, texts.tr("time.correct.recorded"), &recorded);
    let first = std::mem::take(&mut correcting.focus);
    let duration = Field {
        label: texts.tr("time.correct.proposed"),
        required: true,
        error: correcting.duration_error,
        focus: first,
    };
    form::text(ui, duration, &mut correcting.duration, texts);
    ui.weak(texts.tr("time.correct.hint"));
    let reason = Field {
        label: texts.tr("time.correct.reason"),
        required: true,
        error: correcting.reason_error,
        focus: false,
    };
    form::multiline(ui, reason, &mut correcting.reason, texts);
}

/// V83 and C64: the job, the state, the elapsed time and the four controls.
fn timer_panel(
    ui: &mut egui::Ui,
    loaded: &Loaded,
    selected: Option<JobId>,
    busy: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    let Some(active) = &loaded.timer else {
        job_chooser(ui, loaded, selected, busy, texts, intents);
        return;
    };
    let timer = &active.timer;
    form::read_only(ui, texts.tr("time.col.job"), &active.job);
    form::read_only(ui, texts.tr("time.state"), state_text(timer.state, texts));
    let elapsed = clock(loaded.elapsed().unwrap_or(timer.elapsed_seconds));
    let label = ui.weak(texts.tr("time.elapsed"));
    let readout = egui::RichText::new(elapsed).monospace().size(ELAPSED_SIZE);
    ui.add(egui::Label::new(readout).selectable(true))
        .labelled_by(label.id);
    if let Some(since) = timer.running_since {
        let started = since.to_rfc3339();
        form::read_only(
            ui,
            texts.tr("time.started"),
            &started[..16].replace('T', " "),
        );
    }
    if timer.clock_went_back {
        ui.label(texts.tr("time.clock_back"));
    }
    if timer.state == SessionState::Running {
        ui.ctx().request_repaint_after(TICK);
    }
    ui.horizontal(|ui| match timer.state {
        SessionState::Running => {
            if control(ui, !busy, texts.tr("time.pause")) {
                intents.push(Intent::Pause);
            }
            if control(ui, !busy, texts.tr("time.stop")) {
                intents.push(Intent::Stop);
            }
        }
        SessionState::Paused => {
            if control(ui, !busy, texts.tr("time.resume")) {
                intents.push(Intent::Resume);
            }
            if control(ui, !busy, texts.tr("time.stop")) {
                intents.push(Intent::Stop);
            }
        }
        // The recovery prompt holds the choice.
        SessionState::RecoveryRequired => {}
    });
}

fn job_chooser(
    ui: &mut egui::Ui,
    loaded: &Loaded,
    selected: Option<JobId>,
    busy: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.strong(texts.tr("time.choose_job"));
    if loaded.jobs.is_empty() {
        ui.label(texts.tr("time.no_jobs"));
    }
    for job in &loaded.jobs {
        let chosen = selected == Some(job.id);
        if ui.selectable_label(chosen, &job.label).clicked() {
            intents.push(Intent::Select(job.id));
        }
    }
    ui.add_space(FIELD_GAP);
    if control(ui, selected.is_some() && !busy, texts.tr("time.start")) {
        intents.push(Intent::Start);
    }
}

fn entries_panel(
    ui: &mut egui::Ui,
    loaded: &Loaded,
    busy: bool,
    texts: &'static Catalog,
    intents: &mut Vec<Intent>,
) {
    ui.strong(texts.tr("time.entries"));
    if loaded.entries.is_empty() {
        ui.label(texts.tr("time.entries.empty"));
        return;
    }
    egui::Grid::new("time_entries")
        .striped(true)
        .show(ui, |ui| {
            for column in [
                "time.col.job",
                "time.col.date",
                "time.col.duration",
                "time.col.source",
                "time.col.corrections",
                "time.col.applied",
            ] {
                ui.strong(texts.tr(column));
            }
            ui.end_row();
            for (row, listed) in loaded.entries.iter().enumerate() {
                let entry = &listed.entry;
                ui.label(&listed.job);
                ui.label(entry.started_on.to_string());
                ui.monospace(clock(entry.seconds));
                ui.label(source_text(entry.source, texts));
                ui.label(entry.corrections.to_string());
                let applied = if entry.applied {
                    "time.applied.yes"
                } else {
                    "time.applied.no"
                };
                ui.label(texts.tr(applied));
                if row_action(ui, !busy, texts.tr("time.correct"), &listed.job) {
                    intents.push(Intent::Correct(row));
                }
                if row_action(
                    ui,
                    !busy && !entry.applied,
                    texts.tr("time.apply"),
                    &listed.job,
                ) {
                    intents.push(Intent::Apply(row));
                }
                ui.end_row();
            }
        });
    if loaded.next.is_some() && control(ui, true, texts.tr("time.more")) {
        intents.push(Intent::More);
    }
}
