//! The documents module (V29, V104, V105, V121 to V123). TASK-23 draws its views.
//!
//! Its previews use request tags whose view starts with `documents`, which is how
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
        ui.heading(cx.texts.tr("documents.title"));
    }

    fn invalidate(&mut self) {}
}
