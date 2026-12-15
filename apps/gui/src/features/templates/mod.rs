//! The templates module (V28, V30, V91, V117 to V120). TASK-22 draws its views.
//!
//! Its previews use request tags whose view starts with `templates`, which is how
//! their replies find it.

pub mod worker;

use eframe::egui;
use wl_backend_api::PreviewPages;

use crate::features::{Context, Feature};
use crate::messages::Failure;
use crate::worker::RequestTag;

#[derive(Default)]
pub struct Model {}

impl Model {
    pub fn apply(&mut self, _: RequestTag, _: Result<worker::Reply, Failure>) {}

    pub fn apply_preview(&mut self, _: RequestTag, _: Result<PreviewPages, Failure>) {}
}

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        ui.heading(cx.texts.tr("templates.title"));
    }

    fn invalidate(&mut self) {}
}
