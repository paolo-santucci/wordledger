//! The window shell: owns the startup state and the channel to the worker.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::sync::{Arc, OnceLock};
use std::thread;

use eframe::egui;
use wl_backend_api::{DocumentBackend, Language};
use wl_backend_local::GuiBackend;

use crate::backup::{Action as BackupAction, BackupEvent, BackupState, Page};
use crate::executor::business::{Dispatch, Refused, Shared, Slot};
use crate::executor::{CancelOutcome, JobId, stale, strip};
use crate::features::PageLayout;
use crate::features::documents::{self, Landed};
use crate::i18n::{self, Catalog};
use crate::main_view::{Busy, Confirmation, PolicyView, initial_policies};
use crate::messages::Failure;
use crate::preview_thread::{DEBOUNCE, Previews};
use crate::restore::{Effect, RestoreState};
use crate::shell::{Leave, Route, Shell};
use crate::startup::{Action, CloseDecision, CopyEnd, Job, Startup};
use crate::startup_view;
use crate::view_model::{ViewModel, ViewState, view};
use crate::widgets::scroll;
use crate::widgets::status::{self, Tone};
use crate::worker::{self, Command, Event, Notice, Preference, Records};
use crate::{backup_model, backup_view, manual, restore_view};

pub struct Worker {
    /// What only the backend thread serves: the dataset, the policies, the
    /// backups and the restore.
    pub commands: Sender<Command>,
    events: Receiver<Event>,
    previews: Previews,
    /// Every business command runs here, as a job.
    jobs: Dispatch,
}

/// A screen opened over the startup check or the main window.
enum Overlay {
    None,
    /// Canon V70. Dropped when left, with the paths typed in it.
    Restore(RestoreState),
    /// Canon V124, reached from a blocked upgrade.
    Destination,
    ManualRecovery,
}

/// C02: the status footer height.
const STATUS_FOOTER: f32 = 28.0;
/// C05: the content inset of a page.
const CONTENT_INSET: f32 = 24.0;

/// The C02 footer: `surface` with a 1pt line above, 24pt side padding.
fn footer_frame(ui: &egui::Ui) -> egui::Frame {
    let surface = crate::widgets::palette::color(ui, crate::widgets::palette::ColorRole::Surface);
    egui::Frame::side_top_panel(ui.style())
        .fill(surface)
        .inner_margin(egui::Margin::symmetric(24, 0))
}

pub struct App {
    ctx: egui::Context,
    pub worker: Worker,
    pub startup: Startup,
    graphics: Option<wgpu::AdapterInfo>,
    pub language: Language,
    /// The language asked of the preference store and not yet answered.
    language_pending: Option<Language>,
    /// Why the last choice of language was not stored.
    language_failure: Option<Failure>,
    /// The startup screen whose heading already received the initial focus.
    focused: Option<ViewState>,
    pub policies: [PolicyView; 2],
    pub busy: Option<Busy>,
    pub confirmation: Option<Confirmation>,
    pub notice: Option<Notice>,
    pub backup: BackupState,
    pub shell: Shell,
    /// F1 help and the guided creation flows.
    pub help: crate::help::Help,
    /// The page whose safe default already received the initial focus.
    shown_page: Option<Page>,
    overlay: Overlay,
    /// The overlay's safe default still has to receive the initial focus.
    overlay_entered: bool,
    /// The last record whose folders could not be created, until dismissed.
    folder_failure: Option<Failure>,
    /// Selected linked files the last backup found missing.
    linked_missing: usize,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let mut startup = Startup::new();
        let worker = spawn_worker(&ctx, &mut startup);
        let graphics = cc
            .wgpu_render_state
            .as_ref()
            .map(|state| state.adapter.get_info());
        if cfg!(debug_assertions)
            && let Some(adapter) = &graphics
        {
            eprintln!(
                "Graphics adapter: {} ({:?}, {:?})",
                adapter.name, adapter.backend, adapter.device_type
            );
        }
        Self::assemble(ctx, startup, worker, graphics)
    }

    fn assemble(
        ctx: egui::Context,
        startup: Startup,
        worker: Worker,
        graphics: Option<wgpu::AdapterInfo>,
    ) -> Self {
        crate::widgets::palette::install(&ctx);
        Self {
            ctx,
            worker,
            startup,
            graphics,
            language: Language::default(),
            language_pending: None,
            language_failure: None,
            focused: None,
            policies: initial_policies(),
            busy: None,
            confirmation: None,
            notice: None,
            backup: BackupState::default(),
            shell: Shell::default(),
            help: crate::help::Help::default(),
            shown_page: None,
            overlay: Overlay::None,
            overlay_entered: false,
            folder_failure: None,
            linked_missing: 0,
        }
    }

    /// The window over channels the caller serves instead of a backend thread.
    #[cfg(test)]
    pub fn headless(
        ctx: &egui::Context,
        commands: Sender<Command>,
        events: Receiver<Event>,
    ) -> Self {
        // The jobs hand each business command to the channel the test serves.
        let forward = crate::executor::business::Forward(std::sync::Mutex::new(commands.clone()));
        let slot: Slot = Arc::new(OnceLock::new());
        let _ = slot.set(Arc::new(forward));
        Self::assemble(
            ctx.clone(),
            Startup::new(),
            Worker {
                commands,
                events,
                previews: Previews::default(),
                jobs: Dispatch::new(repaint_hook(ctx), slot),
            },
            None,
        )
    }

    /// Waits until every job has answered, so the test that plays the backend
    /// sees what the window asked for.
    #[cfg(test)]
    pub fn settle_jobs(&mut self) {
        for event in self.worker.jobs.settle() {
            self.apply(event);
        }
    }

    /// Opens the profile again with a new worker.
    pub fn retry(&mut self) {
        self.startup.restart();
        self.worker = spawn_worker(&self.ctx, &mut self.startup);
        self.focused = None;
        self.policies = initial_policies();
        self.busy = None;
        self.confirmation = None;
        self.notice = None;
        self.language_pending = None;
        self.folder_failure = None;
        self.linked_missing = 0;
        // A run of the replaced worker must not go on unseen.
        self.backup.close_requested();
        self.backup = BackupState::default();
        self.shown_page = None;
        // A review of the replaced worker is cleared at the next start.
        self.overlay = Overlay::None;
        // The routes and drafts stay; what was read may be of another epoch.
        self.shell.features.invalidate();
        self.ctx.request_repaint();
    }

    /// Leaves where the owner is, unless a dirty form asks first.
    pub fn leave(&mut self, leave: Leave) {
        if let Some(leave) = self.shell.leave(leave) {
            self.proceed(leave);
        }
    }

    fn proceed(&mut self, leave: Leave) {
        match leave {
            Leave::To(_) | Leave::Back | Leave::Editor | Leave::Record(..) => {
                self.shell.arrive(leave);
            }
            Leave::Close => self.close_window(),
            Leave::Retry => self.retry(),
            Leave::Restore => self.open(Overlay::Restore(RestoreState::open())),
        }
        self.ctx.request_repaint();
    }

    fn show_guard(&mut self, ctx: &egui::Context) {
        let mut commands = Vec::new();
        let leave = self.shell.show_guard(ctx, self.language, &mut commands);
        self.send_all(commands);
        if let Some(leave) = leave {
            self.proceed(leave);
        }
    }

    /// F1 and the guided flows, once a dataset is ready.
    fn show_help(&mut self, ctx: &egui::Context) {
        let covered = !matches!(self.overlay, Overlay::None);
        let ready = !covered && view(&self.startup, self.texts()).is_none();
        if !ready {
            return;
        }
        let mut commands = Vec::new();
        self.help
            .pass(ctx, self.language, &mut self.shell, &mut commands);
        self.send_all(commands);
    }

    fn send_all(&mut self, commands: Vec<Command>) {
        for command in commands {
            self.send(command);
        }
    }

    fn open(&mut self, overlay: Overlay) {
        self.overlay = overlay;
        self.overlay_entered = true;
        self.ctx.request_repaint();
    }

    /// Back to what the overlay covered, which takes the focus again.
    fn close_overlay(&mut self) {
        self.overlay = Overlay::None;
        self.focused = None;
        self.shown_page = None;
        self.ctx.request_repaint();
    }

    fn send(&mut self, command: Command) {
        let command = match command {
            // Past the worker: a new preview must not wait for it.
            Command::Preview(tag, request) => {
                return self.worker.previews.submit(tag, *request);
            }
            Command::CancelPreview => return self.worker.previews.cancel(),
            other => other,
        };
        let command = match self.worker.jobs.submit(command) {
            Ok(_) => return,
            Err(Refused::Unavailable) => return self.backend_lost(),
            // The view hears that its request was refused.
            Err(Refused::Rejected(reply)) => return self.apply(*reply),
            Err(Refused::Foreign(command)) => *command,
        };
        if self.worker.commands.send(command).is_err() {
            self.backend_lost();
        }
    }

    fn backend_lost(&mut self) {
        self.close_overlay();
        self.startup.unavailable(Failure::BackendUnavailable);
    }

    /// Cancel of a running job, from its row.
    fn cancel_job(&mut self, job: JobId) {
        if self.worker.jobs.cancel(job) == CancelOutcome::Unknown {
            // It finished first; its reply is on the way.
            self.ctx.request_repaint();
        }
    }

    fn run_effect(&mut self, effect: Option<Effect>) {
        match effect {
            None => {}
            Some(Effect::Send(request)) => self.send(Command::Restore(request)),
            Some(Effect::Leave) => self.close_overlay(),
            Some(Effect::Reload) => self.retry(),
            Some(Effect::CloseWindow) => {
                self.close_overlay();
                self.close_window();
            }
        }
    }

    fn drain_events(&mut self) {
        for event in self.worker.jobs.take() {
            self.apply(event);
        }
        loop {
            match self.worker.events.try_recv() {
                Ok(event) => self.apply(event),
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    self.worker_lost();
                    break;
                }
            }
        }
    }

    pub(crate) fn apply(&mut self, event: Event) {
        let written = stale::written(&event);
        self.land(event);
        if let Some((operation, writer)) = written {
            stale::mark(&mut self.shell.features, operation, writer);
        }
    }

    fn land(&mut self, event: Event) {
        let features = &mut self.shell.features;
        match event {
            Event::Clients(tag, reply) => features.clients.apply(tag, reply),
            Event::Catalog(tag, reply) => features.catalog.apply(tag, reply),
            Event::Prices(tag, reply) => features.prices.apply(tag, reply),
            Event::Projects(tag, reply) => features.projects.apply(tag, reply),
            Event::Jobs(tag, reply) => features.jobs.apply(tag, reply),
            Event::Quotes(tag, reply) => features.quotes.apply(tag, reply),
            Event::Invoices(tag, reply) => features.invoices.apply(tag, reply),
            Event::Accounts(tag, reply) => features.accounts.apply(tag, reply),
            Event::CreditNotes(tag, reply) => features.credit_notes.apply(tag, reply),
            Event::Payments(tag, reply) => features.payments.apply(tag, reply),
            Event::Refunds(tag, reply) => features.refunds.apply(tag, reply),
            Event::Batch(tag, reply) => features.batch.apply(tag, reply),
            Event::Settings(tag, reply) => features.settings.apply(tag, reply),
            Event::Rates(tag, reply) => features.rates.apply(tag, reply),
            Event::Numbering(tag, reply) => features.settings.numbering.apply(tag, reply),
            Event::BaseCurrency(tag, reply) => features.settings.base_currency.apply(tag, reply),
            Event::Proposals(tag, reply) => {
                features.proposals.apply(tag, reply);
                // An executed proposal changed records that other modules show.
                let stale = features.proposals.take_stale();
                features.mark_stale(stale);
            }
            Event::Dashboard(tag, reply) => features.dashboard.apply(tag, reply),
            Event::Search(tag, reply) => features.search.apply(tag, reply),
            Event::Calendar(tag, reply) => features.calendar.apply(tag, reply),
            Event::Time(tag, reply) => features.time.apply(tag, reply),
            Event::Knowledge(tag, reply) => features.knowledge.apply(tag, reply),
            Event::Transfer(tag, reply) => features.transfer.apply(tag, reply),
            Event::Migration(tag, reply) => features.migration.apply(tag, reply),
            Event::Files(tag, reply) => features.files.apply(tag, reply),
            Event::Templates(tag, reply) => features.templates.apply(tag, reply),
            // An issue runs on the library lane; its reply goes to the module that asked.
            Event::Documents(tag, reply) => match documents::land(tag, reply) {
                Landed::Invoices(reply) => self.apply(Event::Invoices(tag, reply)),
                Landed::CreditNotes(reply) => self.apply(Event::CreditNotes(tag, reply)),
                Landed::Own(reply) => features.documents.apply(tag, reply),
            },
            Event::Folders(tag, reply) => features.settings.folders.apply(tag, reply),
            Event::Issuer(tag, reply) => features.settings.issuer.apply(tag, reply),
            Event::DocumentSettings(tag, reply) => features.settings.documents.apply(tag, reply),
            Event::Preview(tag, reply) => {
                if tag.view.starts_with("templates") {
                    features.templates.apply_preview(tag, reply);
                } else {
                    features.documents.apply_preview(tag, reply);
                }
            }
            Event::Rescanned(result) => features.files.rescanned(result),
            Event::FolderNotCreated(failure) => self.folder_failure = Some(failure),
            Event::Preference(preference) => self.preference(preference),
            Event::Loaded {
                generation,
                language,
                format_region,
                status,
            } => {
                if let Some(region) = format_region {
                    features.settings.preferences.loaded(region);
                }
                // Only at start: a retry keeps the language chosen meanwhile.
                if generation == 0
                    && let Some(language) = language
                {
                    self.language = language;
                }
                self.startup.loaded(generation, status);
            }
            Event::Progress { generation, stage } => self.startup.progress(generation, stage),
            Event::Completed {
                generation,
                completion,
            } => {
                if self.startup.completed(generation, completion) {
                    self.close_window();
                }
            }
            Event::State { snapshot, notice } => self.apply_state(snapshot, notice),
            Event::Backup(event) => {
                if let BackupEvent::Finished(Ok(report)) = &event {
                    self.linked_missing = report.linked_content_missing.len();
                }
                if self.backup.apply(event) {
                    self.close_window();
                }
            }
            Event::CopiedAside { generation, result } => {
                match self.startup.copied_aside(generation, result) {
                    CopyEnd::Stay => {}
                    CopyEnd::Restore => self.leave(Leave::Restore),
                    CopyEnd::Close => self.close_window(),
                }
            }
            Event::Restore(event) => {
                if let Overlay::Restore(state) = &mut self.overlay {
                    let effect = state.apply(event);
                    self.run_effect(effect);
                }
            }
        }
    }

    fn worker_lost(&mut self) {
        // A profile that could not be opened has already said why.
        if !matches!(
            self.startup.screen(),
            crate::startup::Screen::Unavailable { .. }
        ) {
            self.startup.unavailable(Failure::BackendUnavailable);
        }
        self.overlay = Overlay::None;
        self.busy = None;
        self.confirmation = None;
        self.backup.run = None;
        self.backup.saving = false;
        // A save in flight will never be answered.
        self.shell.features.invalidate();
    }

    fn close_window(&self) {
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Holds the window open while a job must not be interrupted.
    fn guard_close(&mut self) {
        if !self.ctx.input(|input| input.viewport().close_requested()) {
            return;
        }
        // Unsaved changes first: a held window must not cancel a running job.
        if self.shell.leave(Leave::Close).is_none() {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
            return;
        }
        // All are asked: a running backup is told to stop.
        let backing_up = self.backup.close_requested();
        let restoring = match &mut self.overlay {
            Overlay::Restore(state) => {
                let (wait, effect) = state.close_requested();
                self.run_effect(effect);
                wait
            }
            _ => false,
        };
        if self.startup.close_requested() == CloseDecision::Wait || backing_up || restoring {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    fn act_backup(&mut self, action: BackupAction) {
        if let Some(request) = self.backup.act(action)
            && self.worker.commands.send(Command::Backup(request)).is_err()
        {
            self.startup.unavailable(Failure::BackendUnavailable);
        }
    }

    fn act(&mut self, action: Action, model: &ViewModel) {
        match action {
            // The close guard cancels a running backup first.
            Action::Close | Action::CancelAndClose => self.close_window(),
            Action::Retry => self.leave(Leave::Retry),
            Action::CopyDiagnostics => self.ctx.copy_text(model.diagnostics()),
            Action::CreateDataset
            | Action::Upgrade
            | Action::RetryUpgrade
            | Action::RetryBackup
            | Action::CopyAside => self.start_job(action),
            Action::RestoreBackup if self.startup.opens_restore() => self.leave(Leave::Restore),
            Action::RestoreBackup => self.start_job(action),
            Action::ShowRecovery => self.open(Overlay::ManualRecovery),
            Action::ChooseDestination => {
                self.open(Overlay::Destination);
                self.send(Command::Backup(crate::backup::Request::Overview));
            }
        }
    }

    fn start_job(&mut self, action: Action) {
        if let Some(job) = self.startup.begin(action) {
            self.send_job(job);
        }
    }

    fn send_job(&mut self, job: Job) {
        let generation = self.startup.generation();
        let command = match job {
            Job::Create => Command::Create { generation },
            Job::Upgrade { cancel } => Command::Upgrade { generation, cancel },
            Job::CopyAside => Command::CopyAside { generation },
        };
        self.send(command);
    }

    pub fn texts(&self) -> &'static Catalog {
        i18n::catalog(self.language)
    }

    pub fn tr(&self, context: &'static str) -> &'static str {
        self.texts().tr(context)
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        let model = view(&self.startup, self.texts());
        if matches!(self.overlay, Overlay::None) && model.is_none() {
            // C01–C04: the shell frame carries the product name and language.
            return self.show_ready(ui);
        }
        ui.heading("WordLegger");
        self.show_language(ui);
        ui.separator();
        if !matches!(self.overlay, Overlay::None) {
            return self.show_overlay(ui);
        }
        if let Some(model) = model {
            self.show_startup(ui, &model);
        }
    }

    /// C16: the radio shows the stored language. A choice goes to the preference
    /// store and applies once it is stored, never only in memory (FR-49).
    fn show_language(&mut self, ui: &mut egui::Ui) {
        let italian = self.tr("app.language.italian");
        let english = self.tr("app.language.english");
        let mut chosen = self.language;
        ui.horizontal(|ui| {
            ui.radio_value(&mut chosen, Language::It, italian);
            ui.radio_value(&mut chosen, Language::En, english);
        });
        if let Some(failure) = self.language_failure {
            let color = ui.visuals().error_fg_color;
            let text = self.tr("settings.language.failed");
            ui.colored_label(color, format!("⚠ {text} {}", failure.message(self.texts())));
        }
        if chosen != self.language && self.language_pending != Some(chosen) {
            self.language_pending = Some(chosen);
            self.language_failure = None;
            self.send(Command::SetLanguage(chosen));
            ui.ctx().request_repaint();
        }
    }

    fn preference(&mut self, preference: Preference) {
        match preference {
            Preference::Language(language, stored) => {
                self.language_pending = None;
                match stored {
                    Ok(()) => {
                        self.language = language;
                        self.language_failure = None;
                    }
                    Err(failure) => self.language_failure = Some(failure),
                }
                // Labels drawn before the selector this pass change.
                self.ctx.request_repaint();
            }
            Preference::FormatRegion(region, stored) => {
                let settings = &mut self.shell.features.settings;
                settings.preferences.apply(region, stored);
            }
        }
    }

    fn show_overlay(&mut self, ui: &mut egui::Ui) {
        let texts = self.texts();
        let entered = std::mem::take(&mut self.overlay_entered);
        match &mut self.overlay {
            Overlay::None => {}
            Overlay::Restore(state) => {
                if let Some(action) = restore_view::show(ui, state, texts) {
                    let effect = state.act(action);
                    ui.ctx().request_repaint();
                    self.run_effect(effect);
                }
            }
            Overlay::ManualRecovery => {
                let copied = self.startup.copied();
                let location = copied.map(|report| report.location_display.as_str());
                if manual::show(ui, self.language, location, texts, entered) {
                    self.close_overlay();
                }
            }
            Overlay::Destination => {
                let model = backup_model::model(&self.backup, texts);
                let (back, action) = backup_view::show_destination_choice(
                    ui,
                    model,
                    &mut self.backup,
                    texts,
                    entered,
                );
                if back {
                    self.close_overlay();
                } else if let Some(action) = action {
                    self.act_backup(action);
                }
            }
        }
    }

    /// A ready dataset: the module navigation beside the warning and the
    /// current module.
    fn show_ready(&mut self, ui: &mut egui::Ui) {
        // The footer is drawn last so that Tab reaches it after the page,
        // but its 28pt are kept free first (C02).
        let whole = ui.available_rect_before_wrap();
        let (body, footer) = whole.split_top_bottom_at_y(whole.bottom() - STATUS_FOOTER);
        ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
            self.show_body(ui)
        });
        ui.scope_builder(egui::UiBuilder::new().max_rect(footer), |ui| {
            footer_frame(ui).show(ui, |ui| {
                ui.set_min_size(ui.available_size());
                self.show_status(ui);
            });
        });
    }

    fn show_body(&mut self, ui: &mut egui::Ui) {
        let texts = self.texts();
        if let Some(leave) = self.shell.navigation(ui, texts) {
            self.leave(leave);
        }
        let route = self.shell.routes.current();
        let page = match route {
            Route::Protection => Page::Protection,
            _ => Page::Home,
        };
        if page != self.backup.page {
            self.act_backup(BackupAction::Open(page));
        }
        let content = egui::Frame::central_panel(ui.style()).inner_margin(CONTENT_INSET);
        egui::CentralPanel::default()
            .frame(content)
            .show_inside(ui, |ui| {
                let mut commands = Vec::new();
                self.shell.header(ui, self.language, &mut commands);
                self.send_all(commands);
                self.show_jobs(ui);
                self.show_route(ui, route);
            });
    }

    /// C02 status footer: backup health, the database kind and the language.
    fn show_status(&mut self, ui: &mut egui::Ui) {
        let texts = self.texts();
        // The footer is 28pt (C02): its controls are compact.
        ui.spacing_mut().interact_size.y = STATUS_FOOTER - 4.0;
        ui.horizontal_centered(|ui| {
            if let Some(overview) = self.backup.current() {
                let tone = if overview.health == wl_backend_api::BackupHealth::Healthy {
                    Tone::Success
                } else {
                    Tone::Warning
                };
                let text = backup_model::health_text(overview.health, texts);
                status::label(ui, tone, text);
                ui.add_space(24.0);
            }
            let database = ui.small(texts.tr("backup.database.plain"));
            if let Some(adapter) = &self.graphics {
                let backend = format!("{:?}", adapter.backend);
                let args = [("name", adapter.name.as_str()), ("backend", &backend)];
                database.on_hover_text(texts.tr_args("main.adapter", &args));
            }
            crate::widgets::align::right(ui, "status-right", |ui| {
                if let Some(at) = self.backup.current().and_then(|view| view.last_verified_at) {
                    let label = texts.tr("backup.row.last_verified");
                    ui.small(format!("{label}: {}", at.to_rfc3339()));
                    ui.add_space(24.0);
                }
                self.show_language(ui);
            });
        });
    }

    /// C48: the stage of each running job, with its Cancel.
    fn show_jobs(&mut self, ui: &mut egui::Ui) {
        let texts = self.texts();
        if let Some(job) = strip::show(ui, self.worker.jobs.board(), texts) {
            self.cancel_job(job);
        }
    }

    fn show_route(&mut self, ui: &mut egui::Ui, route: Route) {
        let texts = self.texts();
        if let Some(message) = backup_model::banner(&self.backup, texts)
            && backup_view::show_banner(ui, message, texts, route != Route::Protection)
        {
            self.leave(Leave::To(Route::Protection));
        }
        self.show_file_banners(ui);
        match route {
            Route::Home => {
                self.shown_page = Some(Page::Home);
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.show_main(ui);
                });
            }
            Route::Protection => self.show_protection(ui),
            _ => self.show_feature(ui),
        }
    }

    /// C50: what went wrong with files while the owner did something else.
    fn show_file_banners(&mut self, ui: &mut egui::Ui) {
        let texts = self.texts();
        let color = ui.visuals().warn_fg_color;
        if self.linked_missing > 0 {
            let count = self.linked_missing.to_string();
            let text = texts.tr_args("shell.linked_content_missing", &[("count", &count)]);
            ui.colored_label(color, format!("⚠ {text}"));
        }
        let Some(failure) = self.folder_failure else {
            return;
        };
        ui.horizontal_wrapped(|ui| {
            let text = texts.tr("shell.folder_not_created");
            let why = failure.message(texts);
            ui.colored_label(color, format!("⚠ {text} {why}"));
            if ui.button(texts.tr("shell.dismiss")).clicked() {
                self.folder_failure = None;
            }
        });
    }

    fn show_feature(&mut self, ui: &mut egui::Ui) {
        self.shown_page = None;
        let mut commands = Vec::new();
        let route = self.shell.routes.current();
        let layout =
            (self.shell.features.get(route)).map_or(PageLayout::ShellScroll, |f| f.page_layout());
        let language = self.language;
        let mut draw =
            |shell: &mut Shell, ui: &mut egui::Ui| shell.feature(ui, language, &mut commands);
        let leave = match layout {
            PageLayout::ShellScroll => scroll::show(ui, egui::ScrollArea::vertical(), |ui| {
                draw(&mut self.shell, ui)
            }),
            PageLayout::OwnScroll => draw(&mut self.shell, ui),
        };
        self.send_all(commands);
        if let Some(leave) = leave {
            self.leave(leave);
        }
        self.hand_over();
    }

    /// What one module asks of another once its view is drawn.
    pub(crate) fn hand_over(&mut self) {
        let features = &mut self.shell.features;
        if let Some(start) = features.credit_notes.refund_asked.take() {
            features.refunds.start_for(start);
        }
        let asked = features.invoices.document_asked.take();
        if let Some(ask) = asked.or_else(|| features.credit_notes.document_asked.take()) {
            features.documents.open(ask);
        }
        if std::mem::take(&mut features.settings.folders.relocation_asked) {
            features.files.open_relocation();
        }
    }

    fn show_protection(&mut self, ui: &mut egui::Ui) {
        let texts = self.texts();
        if ui.button(texts.tr("action.restore_backup")).clicked() {
            self.leave(Leave::Restore);
            return;
        }
        let model = backup_model::model(&self.backup, texts);
        // Focus once, and only when there is an action to focus.
        let entered = !model.loading && self.shown_page != Some(Page::Protection);
        if entered {
            self.shown_page = Some(Page::Protection);
        }
        if let Some(action) = backup_view::show(ui, &model, &mut self.backup, texts, entered) {
            self.act_backup(action);
        }
    }

    fn show_startup(&mut self, ui: &mut egui::Ui, model: &ViewModel) {
        let entered = self.focused != Some(model.state);
        self.focused = Some(model.state);
        if entered {
            // One extra frame so the focus ring is visible without idling.
            ui.ctx().request_repaint();
        }
        if let Some(action) = startup_view::show(ui, model, self.texts(), entered) {
            self.act(action, model);
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.draw(ctx);
    }
}

impl App {
    /// One pass over the whole window.
    pub fn draw(&mut self, ctx: &egui::Context) {
        scroll::pass_over(ctx);
        // The V43 dialog is drawn after the page: the page asks first.
        crate::widgets::form::set_shell_modal(ctx, self.shell.modal_open());
        self.drain_events();
        self.guard_close();
        // The shell frame fills the window; startup pages keep egui's margin.
        let ready =
            matches!(self.overlay, Overlay::None) && view(&self.startup, self.texts()).is_none();
        let mut frame = egui::Frame::central_panel(&ctx.style());
        if ready {
            frame = frame.inner_margin(0);
        }
        egui::CentralPanel::default()
            .frame(frame)
            .show(ctx, |ui| self.ui(ui));
        self.show_confirmation(ctx);
        self.show_guard(ctx);
        self.show_help(ctx);
        let texts = self.texts();
        if let Some(action) = backup_view::confirm_plaintext(ctx, &mut self.backup, texts) {
            self.act_backup(action);
        }
        if let Some(accepted) = startup_view::confirm_create(ctx, &mut self.startup, texts)
            && let Some(job) = self.startup.answer_create(accepted)
        {
            self.send_job(job);
        }
        crate::widgets::palette::paint_focus(ctx);
    }
}

fn spawn_worker(ctx: &egui::Context, startup: &mut Startup) -> Worker {
    let (commands, command_rx) = mpsc::channel();
    let (event_tx, events) = mpsc::channel();
    let previews = Previews::default();
    let generation = startup.generation();
    let served = previews.clone();
    let slot: Slot = Arc::new(OnceLock::new());
    let jobs = Dispatch::new(repaint_hook(ctx), Arc::clone(&slot));
    let ctx = ctx.clone();
    let spawned = thread::Builder::new()
        .name("wordlegger-gui-backend".to_owned())
        .spawn(move || run_worker(ctx, generation, command_rx, event_tx, &served, &slot));
    if spawned.is_err() {
        startup.unavailable(Failure::BackendUnavailable);
    }
    Worker {
        commands,
        events,
        previews,
        jobs,
    }
}

/// The executor wakes the window with this once a job has something to show.
fn repaint_hook(ctx: &egui::Context) -> crate::executor::Repaint {
    let ctx = ctx.clone();
    Arc::new(move || ctx.request_repaint())
}

/// Ends the preview thread however the worker ends.
struct Closing<'a>(&'a Previews);

impl Drop for Closing<'_> {
    fn drop(&mut self) {
        self.0.close();
    }
}

fn run_worker(
    ctx: egui::Context,
    generation: u64,
    commands: Receiver<Command>,
    events: Sender<Event>,
    previews: &Previews,
    slot: &Slot,
) {
    let emit = move |event| {
        // A closed window no longer listens; the job still completes.
        let _ = events.send(event);
        ctx.request_repaint();
    };
    match GuiBackend::open() {
        Ok(backend) => {
            let backend = Arc::new(backend);
            // Before the dataset is reported: the window sends nothing earlier.
            let _ = slot.set(Arc::new(Shared(Arc::clone(&backend))));
            let records = Records {
                business: &*backend,
                settings: &*backend,
                library: &*backend,
            };
            thread::scope(|scope| {
                scope.spawn(|| {
                    previews.serve(
                        DEBOUNCE,
                        |request, cancel| backend.document_preview(request, cancel),
                        |tag, result| emit(Event::Preview(tag, result)),
                    );
                });
                let _closing = Closing(previews);
                worker::run(&*backend, records, generation, &commands, &emit);
            });
        }
        Err(error) => emit(Event::Loaded {
            generation,
            language: None,
            format_region: None,
            status: Err(Failure::from(error)),
        }),
    }
}

#[cfg(test)]
mod tests {
    use wl_backend_api::{BackendError, PreviewRequest, PreviewSource};

    use super::*;
    use crate::worker::RequestTag;

    fn window() -> (App, Receiver<Command>, Sender<Event>) {
        let (command_tx, commands) = mpsc::channel();
        let (events, event_rx) = mpsc::channel();
        let app = App::headless(&egui::Context::default(), command_tx, event_rx);
        (app, commands, events)
    }

    #[test]
    fn fr_tpl_10_a_preview_never_queues_behind_the_backend_worker() {
        let (mut app, commands, _events) = window();
        let tag = RequestTag {
            view: "templates_preview",
            seq: 1,
            draft: None,
        };
        let request = PreviewRequest {
            source: PreviewSource::Sample(wl_backend_api::DocumentType::Invoice),
            doc_type: Some(wl_backend_api::DocumentType::Invoice),
            period: None,
            template: None,
            params: None,
            language: Language::En,
            first_page: 0,
            last_page: 0,
            pixels_per_pt: "1".to_owned(),
        };

        app.send(Command::Preview(tag, Box::new(request)));
        app.send(Command::CancelPreview);

        assert!(commands.try_recv().is_err());
    }

    #[test]
    fn fr_file_01_a_failed_folder_creation_is_reported_until_the_next_reload() {
        let (mut app, _commands, _events) = window();
        let failure = Failure::Backend(BackendError::Busy);

        app.apply(Event::FolderNotCreated(failure));

        assert_eq!(app.folder_failure, Some(failure));
        app.retry();
        assert_eq!(app.folder_failure, None);
    }
}
