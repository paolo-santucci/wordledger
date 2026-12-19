//! The Preferences group of V31 (C55): the regional number and date format, the
//! time zone shown read-only, and where the other regional choices are made.
//! The interface language is chosen with the radio of the window and stored by
//! the same preference store; the two choices never write each other (FR-54).
// <!-- CANON GAP: C20 and V31 show the OS time zone, but M6 has no local
// time-zone source without a new dependency (OQ-24); the zone is the TZ
// variable when set, and otherwise the statement that the OS zone is used. -->

use eframe::egui;
use wl_backend_api::FormatRegion;

use super::model::context_of;
use crate::features::Context;
use crate::messages::Failure;
use crate::widgets::form;
use crate::worker::Command;

/// The closed set of regional formats, each with the message that names it.
pub const REGIONS: [(FormatRegion, &str); 3] = [
    (FormatRegion::It, "settings.region.it"),
    (FormatRegion::EnGb, "settings.region.en_gb"),
    (FormatRegion::EnUs, "settings.region.en_us"),
];

const COMBO_WIDTH: f32 = 260.0;

/// The region as stored; a choice shows only once it is stored.
#[derive(Default)]
pub struct Model {
    region: Option<FormatRegion>,
    pending: Option<FormatRegion>,
    failure: Option<Failure>,
}

impl Model {
    /// The stored region, as read at start.
    pub fn loaded(&mut self, region: FormatRegion) {
        self.region = Some(region);
    }

    pub fn region(&self) -> FormatRegion {
        self.region.unwrap_or_default()
    }

    /// The answer of the preference store to a choice.
    pub fn apply(&mut self, region: FormatRegion, result: Result<(), Failure>) {
        self.pending = None;
        match result {
            Ok(()) => {
                self.region = Some(region);
                self.failure = None;
            }
            Err(failure) => self.failure = Some(failure),
        }
    }

    /// The replaced worker will never answer.
    pub fn invalidate(&mut self) {
        self.pending = None;
    }

    pub fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        let texts = cx.texts;
        ui.strong(texts.tr("settings.preferences.title"));
        ui.label(texts.tr("settings.preferences.explanation"));
        ui.weak(texts.tr("settings.preferences.language_note"));
        let current = self.region();
        let mut choice = current;
        let label = ui.label(texts.tr("settings.region.label"));
        let shown = texts.tr(context_of(&REGIONS, Some(current)));
        ui.add_enabled_ui(self.pending.is_none(), |ui| {
            let combo = egui::ComboBox::from_id_salt("settings-format-region")
                .selected_text(shown)
                .width(COMBO_WIDTH)
                .show_ui(ui, |ui| {
                    for (region, context) in REGIONS {
                        ui.selectable_value(&mut choice, region, texts.tr(context));
                    }
                });
            combo.response.labelled_by(label.id);
        });
        ui.add_space(crate::widgets::metrics::FIELD_GAP);
        let zone = time_zone().unwrap_or_else(|| texts.tr("settings.timezone.system").to_owned());
        form::read_only(ui, texts.tr("settings.timezone.label"), &zone);
        ui.weak(texts.tr("settings.preferences.client_note"));
        if let Some(failure) = self.failure {
            let color = ui.visuals().error_fg_color;
            let text = texts.tr("settings.region.failed");
            ui.colored_label(color, format!("⚠ {text} {}", failure.message(texts)));
        }
        if choice != current {
            self.pending = Some(choice);
            self.failure = None;
            cx.send(Command::SetFormatRegion(choice));
            ui.ctx().request_repaint();
        }
    }
}

/// The zone the OS announces to the process, when it does.
fn time_zone() -> Option<String> {
    std::env::var("TZ").ok().filter(|zone| !zone.is_empty())
}
