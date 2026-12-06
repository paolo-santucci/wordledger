#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]
use eframe::egui;
use wl_backend_api::{AccessMode, Backend, ExternalInterface, PolicyAdmin};
use wl_backend_local::GuiBackend;

struct App {
    backend: GuiBackend,
    english: bool,
    notice: String,
    pending: Option<(ExternalInterface, AccessMode, AccessMode)>,
}
impl App {
    fn tr(&self, it: &'static str, en: &'static str) -> &'static str { if self.english { en } else { it } }
    fn mode_label(&self, mode: AccessMode) -> &'static str {
        match mode {
            AccessMode::Disabled => self.tr("Disabilitato", "Disabled"),
            AccessMode::ReadOnly => self.tr("Sola lettura", "Read-only"),
            AccessMode::ReadWrite => self.tr("Lettura e scrittura", "Read & write"),
        }
    }
    fn policy(&mut self, i: ExternalInterface, desired: AccessMode, old: AccessMode, confirm: bool) {
        self.notice = match self.backend.set_policy(i, desired, old, confirm) {
            Ok(()) => self.tr("Preferenze salvate", "Preferences saved").into(),
            Err(e) => e.to_string(),
        };
    }
}
impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        egui::CentralPanel::default().show(ctx, |ui| {
            ui.heading("WordLegger");
            ui.label(self.tr("Prototipo tecnico: solo dati sintetici", "Technical prototype: synthetic data only"));
            ui.horizontal(|ui| {
                ui.selectable_value(&mut self.english, false, "Italiano");
                ui.selectable_value(&mut self.english, true, "English");
            });
            ui.separator();
            match self.backend.read_demo() {
                Ok(record) => {
                    ui.label(format!("{}: {}", self.tr("Contatore di prova", "Test counter"), record.value));
                    if ui.button(self.tr("Incrementa", "Increment")).clicked() {
                        self.notice = match self.backend.increment_demo(record.revision) {
                            Ok(_) => String::new(), Err(e) => e.to_string(),
                        };
                    }
                }
                Err(e) => { ui.label(e.to_string()); }
            }
            ui.separator();
            ui.heading(self.tr("Accesso esterno", "External access"));
            for i in [ExternalInterface::Cli, ExternalInterface::Mcp] {
                if let Ok(old) = self.backend.policy(i) {
                    let mut desired = old;
                    egui::ComboBox::from_id_salt(i.as_str()).selected_text(self.mode_label(old)).show_ui(ui, |ui| {
                        for mode in [AccessMode::Disabled, AccessMode::ReadOnly, AccessMode::ReadWrite] {
                            ui.selectable_value(&mut desired, mode, self.mode_label(mode));
                        }
                    });
                    ui.label(i.as_str());
                    if desired != old {
                        if desired.rank() > old.rank() { self.pending = Some((i, desired, old)); }
                        else { self.policy(i, desired, old, false); }
                    }
                } else { ui.label(self.tr("Configurazione non disponibile", "Policy unavailable")); }
            }
            if let Some((i, desired, old)) = self.pending {
                ui.separator();
                ui.label(self.tr("Confermare l'aumento dei permessi?", "Confirm permission increase?"));
                ui.label(format!("{}: {}", i.as_str(), self.mode_label(desired)));
                ui.horizontal(|ui| {
                    if ui.button(self.tr("Conferma", "Confirm")).clicked() {
                        self.policy(i, desired, old, true); self.pending = None;
                    }
                    if ui.button(self.tr("Annulla", "Cancel")).clicked() { self.pending = None; }
                });
            }
            ui.label(&self.notice);
        });
    }
}
fn main() -> eframe::Result {
    let backend = GuiBackend::open().expect("Cannot initialize isolated development data");
    let options = eframe::NativeOptions { renderer: eframe::Renderer::Wgpu, ..Default::default() };
    eframe::run_native("WordLegger", options, Box::new(move |_| Ok(Box::new(App {
        backend, english: false, notice: String::new(), pending: None,
    }))))
}
