//! The main window of a ready dataset: demo counter and external access policy.

use eframe::egui;
use wl_backend_api::{AccessMode, DemoRecord, ExternalInterface, PolicyRecord};

use crate::app::App;
use crate::messages::Failure;
use crate::shell::Leave;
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

    fn interface_label(&self, interface: ExternalInterface) -> &'static str {
        match interface {
            ExternalInterface::Cli => "CLI",
            ExternalInterface::Mcp => "MCP",
        }
    }

    fn mode_label(&self, mode: AccessMode) -> &'static str {
        self.tr(match mode {
            AccessMode::Disabled => "policy.mode.disabled",
            AccessMode::ReadOnly => "policy.mode.read_only",
            AccessMode::ReadWrite => "policy.mode.read_write",
        })
    }

    fn mode_consequence(&self, mode: AccessMode) -> &'static str {
        self.tr(match mode {
            AccessMode::Disabled => "policy.consequence.disabled",
            AccessMode::ReadOnly => "policy.consequence.read_only",
            AccessMode::ReadWrite => "policy.consequence.read_write",
        })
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
                ui.label(self.tr("main.counter.loading"));
            }
            DemoState::Failed(error) => {
                ui.label(self.tr("main.counter.unavailable"));
                let color = ui.visuals().error_fg_color;
                ui.colored_label(color, error.message(self.texts()));
                if ui
                    .add_enabled(
                        self.busy.is_none(),
                        egui::Button::new(self.tr("main.counter.retry")),
                    )
                    .clicked()
                {
                    self.leave(Leave::Retry);
                }
            }
            DemoState::Loaded(record) => {
                let value = record.value.to_string();
                let args = [("value", value.as_str())];
                ui.label(self.texts().tr_args("main.counter.value", &args));
                let revision = record.revision.to_string();
                let args = [("revision", revision.as_str())];
                ui.label(self.texts().tr_args("main.counter.revision", &args));
                let updating = matches!(self.busy, Some(Busy::Demo));
                let label = if updating {
                    self.tr("main.counter.updating")
                } else {
                    self.tr("main.counter.increment")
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
        ui.heading(self.tr("policy.heading"));
        ui.label(egui::RichText::new(self.tr("policy.limitation")).small());

        for index in 0..self.policies.len() {
            self.show_policy(ui, index);
        }

        if self.policies.iter().any(|policy| policy.record.is_none())
            && ui
                .add_enabled(
                    self.busy.is_none(),
                    egui::Button::new(self.tr("policy.retry")),
                )
                .clicked()
        {
            self.leave(Leave::Retry);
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
                ui.label(self.tr("policy.unavailable"));
                if let Some(error) = error {
                    let color = ui.visuals().error_fg_color;
                    ui.colored_label(color, error.message(self.texts()));
                }
            }
        }

        if let Some(Busy::Policy {
            interface: busy_interface,
            desired,
        }) = self.busy
            && busy_interface == interface
        {
            let args = [("mode", self.mode_label(desired))];
            ui.label(self.texts().tr_args("policy.saving", &args));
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
            ui.label(egui::RichText::new(self.tr("policy.confirm.title")).strong());
            let args = [
                ("interface", self.interface_label(confirmation.interface)),
                ("from", self.mode_label(confirmation.expected)),
                ("to", self.mode_label(confirmation.desired)),
            ];
            ui.label(self.texts().tr_args("policy.confirm.change", &args));
            ui.label(self.mode_consequence(confirmation.desired));

            let mut confirmed = false;
            let mut cancelled = false;
            ui.horizontal(|ui| {
                confirmed = ui.button(self.tr("policy.confirm.accept")).clicked();
                let cancel = ui.button(self.tr("policy.confirm.cancel"));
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
                ui.label(self.tr("notice.saved"));
            }
            Notice::DemoConflict => {
                ui.label(self.tr("notice.demo_conflict"));
            }
            Notice::PolicyConflict => {
                ui.label(self.tr("notice.policy_conflict"));
            }
            Notice::Failed(error) => {
                let color = ui.visuals().error_fg_color;
                ui.colored_label(color, error.message(self.texts()));
            }
        }
    }
}
