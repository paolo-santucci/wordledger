//! The window shell: owns the startup state and the channel to the worker.

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use eframe::egui;
use wl_backend_api::Language;
use wl_backend_local::GuiBackend;

use crate::main_view::{Busy, Confirmation, DemoState, PolicyView, initial_policies};
use crate::messages::Failure;
use crate::startup::{Action, CloseDecision, Job, Startup};
use crate::startup_view;
use crate::view_model::{ViewModel, ViewState, view};
use crate::worker::{self, Command, Event, Notice};

pub struct Worker {
    pub commands: Sender<Command>,
    events: Receiver<Event>,
}

pub struct App {
    ctx: egui::Context,
    pub worker: Worker,
    pub startup: Startup,
    graphics: Option<wgpu::AdapterInfo>,
    pub english: bool,
    /// The startup screen whose heading already received the initial focus.
    focused: Option<ViewState>,
    pub demo: DemoState,
    pub policies: [PolicyView; 2],
    pub busy: Option<Busy>,
    pub confirmation: Option<Confirmation>,
    pub notice: Option<Notice>,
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
        Self {
            ctx,
            worker,
            startup,
            graphics,
            english: false,
            focused: None,
            demo: DemoState::Loading,
            policies: initial_policies(),
            busy: None,
            confirmation: None,
            notice: None,
        }
    }

    /// Opens the profile again with a new worker.
    pub fn retry(&mut self) {
        self.startup.restart();
        self.worker = spawn_worker(&self.ctx, &mut self.startup);
        self.focused = None;
        self.demo = DemoState::Loading;
        self.policies = initial_policies();
        self.busy = None;
        self.confirmation = None;
        self.notice = None;
        self.ctx.request_repaint();
    }

    fn drain_events(&mut self) {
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

    fn apply(&mut self, event: Event) {
        match event {
            Event::Loaded {
                generation,
                language,
                status,
            } => {
                // Only at start: a retry keeps the language chosen meanwhile.
                if generation == 0
                    && let Some(language) = language
                {
                    self.english = language == Language::En;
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
        self.busy = None;
        self.confirmation = None;
    }

    fn close_window(&self) {
        self.ctx.send_viewport_cmd(egui::ViewportCommand::Close);
    }

    /// Holds the window open while a job must not be interrupted.
    fn guard_close(&mut self) {
        if self.ctx.input(|input| input.viewport().close_requested())
            && self.startup.close_requested() == CloseDecision::Wait
        {
            self.ctx
                .send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    fn act(&mut self, action: Action, model: &ViewModel) {
        match action {
            // The close guard cancels a running backup first.
            Action::Close | Action::CancelAndClose => self.close_window(),
            Action::Retry => self.retry(),
            Action::CopyDiagnostics => self.ctx.copy_text(model.diagnostics()),
            Action::CreateDataset
            | Action::Upgrade
            | Action::RetryUpgrade
            | Action::RetryBackup => self.start_job(action),
        }
    }

    fn start_job(&mut self, action: Action) {
        let Some(job) = self.startup.begin(action) else {
            return;
        };
        let generation = self.startup.generation();
        let command = match job {
            Job::Create => Command::Create { generation },
            Job::Upgrade { cancel } => Command::Upgrade { generation, cancel },
        };
        if self.worker.commands.send(command).is_err() {
            self.startup.unavailable(Failure::BackendUnavailable);
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        ui.heading("WordLegger");
        ui.label(self.tr(
            "Prototipo tecnico: solo dati sintetici",
            "Technical prototype: synthetic data only",
        ));
        let english_before = self.english;
        ui.horizontal(|ui| {
            ui.radio_value(&mut self.english, false, "Italiano");
            ui.radio_value(&mut self.english, true, "English");
        });
        if english_before != self.english {
            // Redraw the labels rendered before the selector this pass.
            ui.ctx().request_repaint();
        }
        ui.separator();
        match view(&self.startup, self.english) {
            Some(model) => self.show_startup(ui, &model),
            None => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    self.show_adapter(ui);
                    self.show_main(ui);
                });
            }
        }
    }

    fn show_startup(&mut self, ui: &mut egui::Ui, model: &ViewModel) {
        let entered = self.focused != Some(model.state);
        self.focused = Some(model.state);
        if entered {
            // One extra frame so the focus ring is visible without idling.
            ui.ctx().request_repaint();
        }
        if let Some(action) = startup_view::show(ui, model, self.english, entered) {
            self.act(action, model);
        }
    }

    fn show_adapter(&self, ui: &mut egui::Ui) {
        if let Some(adapter) = &self.graphics {
            ui.small(format!(
                "{}: {} ({:?})",
                self.tr("Adattatore grafico", "Graphics adapter"),
                adapter.name,
                adapter.backend
            ));
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        self.guard_close();
        egui::CentralPanel::default().show(ctx, |ui| self.ui(ui));
        self.show_confirmation(ctx);
    }
}

fn spawn_worker(ctx: &egui::Context, startup: &mut Startup) -> Worker {
    let (commands, command_rx) = mpsc::channel();
    let (event_tx, events) = mpsc::channel();
    let generation = startup.generation();
    let ctx = ctx.clone();
    let spawned = thread::Builder::new()
        .name("wordlegger-gui-backend".to_owned())
        .spawn(move || run_worker(ctx, generation, command_rx, event_tx));
    if spawned.is_err() {
        startup.unavailable(Failure::BackendUnavailable);
    }
    Worker { commands, events }
}

fn run_worker(
    ctx: egui::Context,
    generation: u64,
    commands: Receiver<Command>,
    events: Sender<Event>,
) {
    let emit = move |event| {
        // A closed window no longer listens; the job still completes.
        let _ = events.send(event);
        ctx.request_repaint();
    };
    match GuiBackend::open() {
        Ok(backend) => worker::run(&backend, generation, &commands, &emit),
        Err(error) => emit(Event::Loaded {
            generation,
            language: None,
            status: Err(Failure::from(error)),
        }),
    }
}
