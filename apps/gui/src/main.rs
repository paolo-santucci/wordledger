#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};
use std::thread;

use eframe::egui;
use wl_backend_api::{
    AccessMode, Backend, BackendError, DemoRecord, ExternalInterface, PolicyAdmin, PolicyRecord,
};
use wl_backend_local::GuiBackend;

/// One command at a time. Commands are serialized by the worker; the UI only
/// needs to know which action is in flight to avoid duplicate writes.
#[derive(Clone, Copy)]
enum Busy {
    Demo,
    Policy {
        interface: ExternalInterface,
        desired: AccessMode,
    },
}

/// The complete state the UI renders. The worker re-reads it after every
/// command, so a revision conflict simply produces a newer snapshot.
struct Snapshot {
    demo: Result<DemoRecord, Failure>,
    cli: Result<PolicyRecord, Failure>,
    mcp: Result<PolicyRecord, Failure>,
}

/// Outcome of the command that produced the snapshot. `None` means the
/// snapshot came from initial load or a successful read-only action.
#[derive(Clone, Copy)]
enum Notice {
    Saved,
    DemoConflict,
    PolicyConflict,
    Failed(Failure),
}

enum Command {
    Increment {
        expected_revision: i64,
    },
    SetPolicy {
        interface: ExternalInterface,
        desired: AccessMode,
        expected_revision: i64,
        confirmed: bool,
    },
}

enum Event {
    State {
        snapshot: Snapshot,
        notice: Option<Notice>,
    },
    StartupFailed(Failure),
}

struct Worker {
    commands: Sender<Command>,
    events: Receiver<Event>,
    startup_failure: Option<Failure>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Failure {
    AccessDenied,
    RevisionConflict,
    InvalidValue,
    Storage,
    BackendUnavailable,
}

impl From<BackendError> for Failure {
    fn from(error: BackendError) -> Self {
        match error {
            BackendError::AccessDenied => Self::AccessDenied,
            BackendError::Conflict => Self::RevisionConflict,
            BackendError::InvalidValue => Self::InvalidValue,
            BackendError::Storage => Self::Storage,
        }
    }
}

impl Failure {
    fn message(self, english: bool) -> &'static str {
        match (self, english) {
            (Self::AccessDenied, false) => "Operazione non consentita dalla policy corrente",
            (Self::AccessDenied, true) => "Operation not allowed by the current policy",
            (Self::RevisionConflict, false) => "Conflitto di revisione: i dati sono cambiati",
            (Self::RevisionConflict, true) => "Revision conflict: data changed",
            (Self::InvalidValue, false) => "Valore non valido",
            (Self::InvalidValue, true) => "Invalid value",
            (Self::Storage, false) => "Archivio locale non disponibile",
            (Self::Storage, true) => "Local storage unavailable",
            (Self::BackendUnavailable, false) => "Servizio locale non disponibile",
            (Self::BackendUnavailable, true) => "Local service unavailable",
        }
    }
}

#[derive(Clone, Copy)]
enum Phase {
    Starting,
    Ready,
    Failed(Failure),
}

#[derive(Clone)]
enum DemoState {
    Loading,
    Loaded(DemoRecord),
    Failed(Failure),
}

struct PolicyView {
    interface: ExternalInterface,
    record: Option<PolicyRecord>,
    error: Option<Failure>,
}

impl PolicyView {
    fn new(interface: ExternalInterface) -> Self {
        Self {
            interface,
            record: None,
            error: None,
        }
    }

    fn apply(&mut self, result: Result<PolicyRecord, Failure>) {
        match result {
            Ok(record) => {
                self.record = Some(record);
                self.error = None;
            }
            Err(error) => {
                self.record = None;
                self.error = Some(error);
            }
        }
    }
}

#[derive(Clone, Copy)]
struct Confirmation {
    interface: ExternalInterface,
    desired: AccessMode,
    expected: AccessMode,
    expected_revision: i64,
    focus_cancel: bool,
}

struct App {
    ctx: egui::Context,
    worker: Worker,
    graphics: Option<wgpu::AdapterInfo>,
    english: bool,
    phase: Phase,
    demo: DemoState,
    policies: [PolicyView; 2],
    busy: Option<Busy>,
    confirmation: Option<Confirmation>,
    notice: Option<Notice>,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let ctx = cc.egui_ctx.clone();
        let worker = spawn_worker(ctx.clone());
        let phase = initial_phase(&worker);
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
            graphics,
            english: false,
            phase,
            demo: DemoState::Loading,
            policies: initial_policies(),
            busy: None,
            confirmation: None,
            notice: None,
        }
    }

    fn tr(&self, it: &'static str, en: &'static str) -> &'static str {
        if self.english { en } else { it }
    }

    fn interface_label(&self, interface: ExternalInterface) -> &'static str {
        match interface {
            ExternalInterface::Cli => "CLI",
            ExternalInterface::Mcp => "MCP",
        }
    }

    fn mode_label(&self, mode: AccessMode) -> &'static str {
        match mode {
            AccessMode::Disabled => self.tr("Disabilitato", "Disabled"),
            AccessMode::ReadOnly => self.tr("Sola lettura", "Read-only"),
            AccessMode::ReadWrite => self.tr("Lettura e scrittura", "Read & write"),
        }
    }

    fn mode_consequence(&self, mode: AccessMode) -> &'static str {
        match mode {
            AccessMode::Disabled => self.tr(
                "Nessun accesso esterno consentito.",
                "No external access allowed.",
            ),
            AccessMode::ReadOnly => self.tr(
                "Solo lettura: nessuna modifica ai dati.",
                "Read-only: no data changes.",
            ),
            AccessMode::ReadWrite => self.tr(
                "Lettura e scrittura consentite.",
                "Reading and writing allowed.",
            ),
        }
    }

    fn retry(&mut self) {
        let worker = spawn_worker(self.ctx.clone());
        self.phase = initial_phase(&worker);
        self.worker = worker;
        self.demo = DemoState::Loading;
        self.policies = initial_policies();
        self.busy = None;
        self.confirmation = None;
        self.notice = None;
        self.ctx.request_repaint();
    }

    fn enqueue(&mut self, command: Command, busy: Busy) -> bool {
        if self.worker.commands.send(command).is_ok() {
            self.busy = Some(busy);
            self.notice = None;
            true
        } else {
            self.phase = Phase::Failed(Failure::BackendUnavailable);
            self.busy = None;
            self.confirmation = None;
            false
        }
    }

    fn drain_events(&mut self) {
        loop {
            match self.worker.events.try_recv() {
                Ok(Event::State { snapshot, notice }) => self.apply_state(snapshot, notice),
                Ok(Event::StartupFailed(error)) => {
                    self.phase = Phase::Failed(error);
                    self.confirmation = None;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    if !matches!(self.phase, Phase::Failed(_)) {
                        self.phase = Phase::Failed(Failure::BackendUnavailable);
                    }
                    self.busy = None;
                    self.confirmation = None;
                    break;
                }
            }
        }
    }

    fn apply_state(&mut self, snapshot: Snapshot, notice: Option<Notice>) {
        self.phase = Phase::Ready;
        self.busy = None;
        self.demo = match snapshot.demo {
            Ok(record) => DemoState::Loaded(record),
            Err(error) => DemoState::Failed(error),
        };
        self.policies[0].apply(snapshot.cli);
        self.policies[1].apply(snapshot.mcp);
        self.notice = notice;
    }

    fn ui(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| {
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
            if let Some(adapter) = &self.graphics {
                ui.small(format!(
                    "{}: {} ({:?})",
                    self.tr("Adattatore grafico", "Graphics adapter"),
                    adapter.name,
                    adapter.backend
                ));
            }
            ui.separator();

            match self.phase {
                Phase::Starting => {
                    ui.label(self.tr("Avvio in corso…", "Starting…"));
                }
                Phase::Failed(error) => self.show_failure(ui, error),
                Phase::Ready => {
                    self.show_demo(ui);
                    ui.separator();
                    self.show_policies(ui);
                    self.show_notice(ui);
                }
            };
        });
    }

    fn show_failure(&mut self, ui: &mut egui::Ui, error: Failure) {
        let color = ui.visuals().error_fg_color;
        ui.colored_label(
            color,
            self.tr(
                "Impossibile avviare i dati locali",
                "Unable to start local data",
            ),
        );
        ui.label(error.message(self.english));
        if ui.button(self.tr("Riprova", "Retry")).clicked() {
            self.retry();
        }
    }

    fn show_demo(&mut self, ui: &mut egui::Ui) {
        match self.demo.clone() {
            DemoState::Loading => {
                ui.label(self.tr("Caricamento del contatore…", "Loading counter…"));
            }
            DemoState::Failed(error) => {
                ui.label(self.tr("Contatore non disponibile", "Counter unavailable"));
                let color = ui.visuals().error_fg_color;
                ui.colored_label(color, error.message(self.english));
                if ui
                    .add_enabled(
                        self.busy.is_none(),
                        egui::Button::new(self.tr("Riprova contatore", "Retry counter")),
                    )
                    .clicked()
                {
                    self.retry();
                }
            }
            DemoState::Loaded(record) => {
                ui.label(format!(
                    "{}: {}",
                    self.tr("Contatore di prova", "Test counter"),
                    record.value
                ));
                ui.label(format!(
                    "{}: {}",
                    self.tr("Revisione", "Revision"),
                    record.revision
                ));
                let updating = matches!(self.busy, Some(Busy::Demo));
                let label = if updating {
                    self.tr("Aggiornamento in corso…", "Updating…")
                } else {
                    self.tr("Incrementa", "Increment")
                };
                if ui
                    .add_enabled(self.busy.is_none(), egui::Button::new(label))
                    .clicked()
                {
                    self.increment(record.revision);
                }
            }
        }
    }

    fn increment(&mut self, expected_revision: i64) {
        self.enqueue(Command::Increment { expected_revision }, Busy::Demo);
    }

    fn show_policies(&mut self, ui: &mut egui::Ui) {
        ui.heading(self.tr("Accesso esterno", "External access"));
        ui.label(egui::RichText::new(self.tr(
            "La policy della GUI non protegge i file da altri programmi con lo stesso utente.",
            "The GUI policy does not protect files from other programs running as the same user.",
        )).small());

        for index in 0..self.policies.len() {
            self.show_policy(ui, index);
        }

        if self.policies.iter().any(|policy| policy.record.is_none())
            && ui
                .add_enabled(
                    self.busy.is_none(),
                    egui::Button::new(self.tr("Riprova configurazione", "Retry configuration")),
                )
                .clicked()
        {
            self.retry();
        }
    }

    fn show_policy(&mut self, ui: &mut egui::Ui, index: usize) {
        let interface = self.policies[index].interface;
        let record = self.policies[index].record;
        let error = self.policies[index].error;

        let interface_label = ui.label(self.interface_label(interface));
        match record {
            Some(record) => {
                let mut desired = record.mode;
                let combo =
                    ui.add_enabled_ui(self.busy.is_none() && self.confirmation.is_none(), |ui| {
                        egui::ComboBox::from_id_salt(("policy", interface.as_str()))
                            .selected_text(self.mode_label(record.mode))
                            .show_ui(ui, |ui| {
                                for option in [
                                    AccessMode::Disabled,
                                    AccessMode::ReadOnly,
                                    AccessMode::ReadWrite,
                                ] {
                                    ui.selectable_value(
                                        &mut desired,
                                        option,
                                        self.mode_label(option),
                                    );
                                }
                            })
                            .response
                    });
                let _ = combo.inner.labelled_by(interface_label.id);
                ui.label(egui::RichText::new(self.mode_consequence(record.mode)).small());
                if desired != record.mode {
                    self.request_policy(interface, record, desired);
                }
            }
            None => {
                ui.label(self.tr("Configurazione non disponibile", "Policy unavailable"));
                if let Some(error) = error {
                    let color = ui.visuals().error_fg_color;
                    ui.colored_label(color, error.message(self.english));
                }
            }
        }

        if let Some(Busy::Policy {
            interface: busy_interface,
            desired,
        }) = self.busy
            && busy_interface == interface
        {
            ui.label(format!(
                "{}: {}",
                self.tr("Salvataggio in corso", "Saving"),
                self.mode_label(desired)
            ));
        }
        ui.separator();
    }

    fn request_policy(
        &mut self,
        interface: ExternalInterface,
        record: PolicyRecord,
        desired: AccessMode,
    ) {
        if desired.rank() > record.mode.rank() {
            self.confirmation = Some(Confirmation {
                interface,
                desired,
                expected: record.mode,
                expected_revision: record.revision,
                focus_cancel: true,
            });
            return;
        }
        // Restrictions are submitted immediately; no confirmation is needed.
        self.submit_policy(interface, desired, record.revision, false);
    }

    fn submit_policy(
        &mut self,
        interface: ExternalInterface,
        desired: AccessMode,
        expected_revision: i64,
        confirmed: bool,
    ) {
        self.confirmation = None;
        self.enqueue(
            Command::SetPolicy {
                interface,
                desired,
                expected_revision,
                confirmed,
            },
            Busy::Policy { interface, desired },
        );
    }

    fn show_confirmation(&mut self, ctx: &egui::Context) {
        let Some(confirmation) = self.confirmation else {
            return;
        };

        let mut focus_requested = false;
        let modal = egui::Modal::new(egui::Id::new("policy-confirmation")).show(ctx, |ui| {
            ui.label(
                egui::RichText::new(self.tr(
                    "Confermare l'aumento dei permessi?",
                    "Confirm permission increase?",
                ))
                .strong(),
            );
            ui.label(format!(
                "{}: {} {} {} {}",
                self.interface_label(confirmation.interface),
                self.tr("da", "from"),
                self.mode_label(confirmation.expected),
                self.tr("a", "to"),
                self.mode_label(confirmation.desired)
            ));
            ui.label(self.mode_consequence(confirmation.desired));

            let mut confirmed = false;
            let mut cancelled = false;
            ui.horizontal(|ui| {
                confirmed = ui.button(self.tr("Conferma", "Confirm")).clicked();
                let cancel = ui.button(self.tr("Annulla", "Cancel"));
                if confirmation.focus_cancel {
                    cancel.request_focus();
                    focus_requested = true;
                }
                cancelled = cancel.clicked();
            });
            (confirmed, cancelled)
        });

        let (confirmed, cancelled) = modal.inner;
        if modal.should_close() || cancelled {
            self.confirmation = None;
        } else if confirmed {
            self.submit_policy(
                confirmation.interface,
                confirmation.desired,
                confirmation.expected_revision,
                true,
            );
        }
        if focus_requested {
            if let Some(confirmation) = self.confirmation.as_mut() {
                confirmation.focus_cancel = false;
            }
            // One extra frame so the focus ring is visible without idling.
            ctx.request_repaint();
        }
    }

    fn show_notice(&self, ui: &mut egui::Ui) {
        let Some(notice) = self.notice else {
            return;
        };
        match notice {
            Notice::Saved => {
                ui.label(self.tr("Preferenze salvate", "Preferences saved"));
            }
            Notice::DemoConflict => {
                ui.label(self.tr(
                    "I dati sono cambiati in un'altra sessione. Revisione aggiornata; riprova.",
                    "Data changed in another session. Revision refreshed; try again.",
                ));
            }
            Notice::PolicyConflict => {
                ui.label(self.tr(
                    "La configurazione è cambiata in un'altra sessione. Modalità aggiornata; riprova.",
                    "Configuration changed in another session. Mode refreshed; try again.",
                ));
            }
            Notice::Failed(error) => {
                let color = ui.visuals().error_fg_color;
                ui.colored_label(color, error.message(self.english));
            }
        }
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.drain_events();
        egui::CentralPanel::default().show(ctx, |ui| self.ui(ui));
        self.show_confirmation(ctx);
    }
}

fn initial_policies() -> [PolicyView; 2] {
    [
        PolicyView::new(ExternalInterface::Cli),
        PolicyView::new(ExternalInterface::Mcp),
    ]
}

fn initial_phase(worker: &Worker) -> Phase {
    match worker.startup_failure {
        Some(failure) => Phase::Failed(failure),
        None => Phase::Starting,
    }
}

fn spawn_worker(ctx: egui::Context) -> Worker {
    let (commands, command_rx) = mpsc::channel();
    let (event_tx, events) = mpsc::channel();
    let startup_failure = thread::Builder::new()
        .name("wordlegger-gui-backend".to_owned())
        .spawn(move || run_worker(ctx, command_rx, event_tx))
        .err()
        .map(|_| Failure::BackendUnavailable);
    Worker {
        commands,
        events,
        startup_failure,
    }
}

fn run_worker(ctx: egui::Context, commands: Receiver<Command>, events: Sender<Event>) {
    let backend = match GuiBackend::open() {
        Ok(backend) => backend,
        Err(error) => {
            send_event(&ctx, &events, Event::StartupFailed(Failure::from(error)));
            return;
        }
    };

    if !send_state(&ctx, &events, &backend, None) {
        return;
    }

    while let Ok(command) = commands.recv() {
        let notice = execute(&backend, command);
        if !send_state(&ctx, &events, &backend, notice) {
            return;
        }
    }
}

fn execute(backend: &GuiBackend, command: Command) -> Option<Notice> {
    match command {
        Command::Increment { expected_revision } => match backend.increment_demo(expected_revision)
        {
            Ok(_) => None,
            Err(BackendError::Conflict) => Some(Notice::DemoConflict),
            Err(error) => Some(Notice::Failed(Failure::from(error))),
        },
        Command::SetPolicy {
            interface,
            desired,
            expected_revision,
            confirmed,
        } => match backend.set_policy(interface, desired, expected_revision, confirmed) {
            Ok(_) => Some(Notice::Saved),
            Err(BackendError::Conflict) => Some(Notice::PolicyConflict),
            Err(error) => Some(Notice::Failed(Failure::from(error))),
        },
    }
}

fn snapshot(backend: &GuiBackend) -> Snapshot {
    Snapshot {
        demo: backend.read_demo().map_err(Failure::from),
        cli: backend
            .policy(ExternalInterface::Cli)
            .map_err(Failure::from),
        mcp: backend
            .policy(ExternalInterface::Mcp)
            .map_err(Failure::from),
    }
}

fn send_state(
    ctx: &egui::Context,
    events: &Sender<Event>,
    backend: &GuiBackend,
    notice: Option<Notice>,
) -> bool {
    let event = Event::State {
        snapshot: snapshot(backend),
        notice,
    };
    let sent = events.send(event).is_ok();
    ctx.request_repaint();
    sent
}

fn send_event(ctx: &egui::Context, events: &Sender<Event>, event: Event) {
    let _ = events.send(event);
    ctx.request_repaint();
}

fn requested_backends() -> wgpu::Backends {
    if cfg!(windows) {
        wgpu::Backends::DX12 | wgpu::Backends::VULKAN
    } else {
        wgpu::Backends::VULKAN
    }
}

fn native_options() -> eframe::NativeOptions {
    let mut wgpu_options = eframe::egui_wgpu::WgpuConfiguration::default();
    if let eframe::egui_wgpu::WgpuSetup::CreateNew(setup) = &mut wgpu_options.wgpu_setup {
        // Respect an explicit WGPU_BACKEND override (e.g. Vulkan under Wine).
        setup.instance_descriptor.backends = requested_backends().with_env();
    }
    eframe::NativeOptions {
        renderer: eframe::Renderer::Wgpu,
        wgpu_options,
        viewport: egui::ViewportBuilder::default()
            .with_title("WordLegger")
            .with_inner_size(egui::vec2(560.0, 520.0))
            .with_min_inner_size(egui::vec2(360.0, 320.0)),
        ..Default::default()
    }
}

fn main() -> eframe::Result {
    eframe::run_native(
        "WordLegger",
        native_options(),
        Box::new(|cc| Ok(Box::new(App::new(cc)))),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_failure_has_a_distinct_bilingual_message() {
        for failure in [
            Failure::AccessDenied,
            Failure::RevisionConflict,
            Failure::InvalidValue,
            Failure::Storage,
            Failure::BackendUnavailable,
        ] {
            assert!(!failure.message(false).is_empty());
            assert!(!failure.message(true).is_empty());
            assert_ne!(failure.message(false), failure.message(true));
        }
    }

    #[test]
    fn backend_errors_map_to_specific_failures() {
        assert_eq!(
            Failure::from(BackendError::AccessDenied),
            Failure::AccessDenied
        );
        assert_eq!(
            Failure::from(BackendError::Conflict),
            Failure::RevisionConflict
        );
        assert_eq!(
            Failure::from(BackendError::InvalidValue),
            Failure::InvalidValue
        );
        assert_eq!(Failure::from(BackendError::Storage), Failure::Storage);
    }

    #[test]
    fn permission_increases_and_restrictions_are_distinct() {
        assert!(AccessMode::ReadWrite.rank() > AccessMode::ReadOnly.rank());
        assert!(AccessMode::ReadOnly.rank() > AccessMode::Disabled.rank());
    }

    #[test]
    fn requests_the_vulkan_backend() {
        assert!(requested_backends().contains(wgpu::Backends::VULKAN));
    }
}
