//! The main window of a ready dataset: demo counter and external access policy.

use eframe::egui;
use wl_backend_api::{AccessMode, DemoRecord, ExternalInterface, PolicyRecord};

use crate::app::App;
use crate::messages::Failure;
use crate::worker::{Command, Notice, Snapshot};

/// One command at a time. Commands are serialized by the worker; the UI only
/// needs to know which action is in flight to avoid duplicate writes.
#[derive(Clone, Copy)]
pub enum Busy {
    Demo,
    Policy {
        interface: ExternalInterface,
        desired: AccessMode,
    },
}

#[derive(Clone)]
pub enum DemoState {
    Loading,
    Loaded(DemoRecord),
    Failed(Failure),
}

pub struct PolicyView {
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
pub struct Confirmation {
    interface: ExternalInterface,
    desired: AccessMode,
    expected: AccessMode,
    expected_revision: i64,
    focus_cancel: bool,
}

pub fn initial_policies() -> [PolicyView; 2] {
    [
        PolicyView::new(ExternalInterface::Cli),
        PolicyView::new(ExternalInterface::Mcp),
    ]
}

impl App {
    pub fn show_main(&mut self, ui: &mut egui::Ui) {
        self.show_demo(ui);
        ui.separator();
        self.show_policies(ui);
        self.show_notice(ui);
    }

    pub fn tr(&self, it: &'static str, en: &'static str) -> &'static str {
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

    pub fn apply_state(&mut self, snapshot: Snapshot, notice: Option<Notice>) {
        self.busy = None;
        self.demo = match snapshot.demo {
            Ok(record) => DemoState::Loaded(record),
            Err(error) => DemoState::Failed(error),
        };
        self.policies[0].apply(snapshot.cli);
        self.policies[1].apply(snapshot.mcp);
        self.notice = notice;
    }

    fn enqueue(&mut self, command: Command, busy: Busy) -> bool {
        if self.worker.commands.send(command).is_ok() {
            self.busy = Some(busy);
            self.notice = None;
            true
        } else {
            self.startup.unavailable(Failure::BackendUnavailable);
            self.busy = None;
            self.confirmation = None;
            false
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

    pub fn show_confirmation(&mut self, ctx: &egui::Context) {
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
