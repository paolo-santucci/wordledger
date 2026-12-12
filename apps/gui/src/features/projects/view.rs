//! The projects views.

use eframe::egui;

use super::Model;
use crate::features::{Context, Feature};

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        ui.heading(cx.texts.tr("projects.title"));
    }

    fn invalidate(&mut self) {}
}
