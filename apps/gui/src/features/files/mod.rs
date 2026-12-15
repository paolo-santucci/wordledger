//! The files module (V27, V76, V106, V127 to V129). TASK-21 draws its views.

pub mod worker;

use eframe::egui;
use wl_backend_api::RescanReport;

use crate::features::{Context, Feature};
use crate::messages::Failure;
use crate::worker::RequestTag;

#[derive(Default)]
pub struct Model {
    /// What the latest rescan found, or why it failed.
    pub rescan: Option<Result<RescanReport, Failure>>,
    /// The owner came from V35 to move the Business root (V76).
    pub relocation_asked: bool,
}

impl Model {
    pub fn apply(&mut self, _: RequestTag, _: Result<worker::Reply, Failure>) {}

    /// The start-up rescan (OQ-19).
    pub fn rescanned(&mut self, result: Result<RescanReport, Failure>) {
        self.rescan = Some(result);
    }

    pub fn open_relocation(&mut self) {
        self.relocation_asked = true;
    }
}

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        ui.heading(cx.texts.tr("files.title"));
    }

    fn invalidate(&mut self) {
        self.rescan = None;
    }
}
