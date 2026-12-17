//! The dashboard (V44, V131; FR-59): the counts, the per-currency totals and the
//! upcoming reminders, as the backend reads them from the same figures as the
//! finance summary. The order of the cards is a saved view of kind `dashboard`
//! (C91), moved by keyboard; there is no free-form designer.

#[cfg(test)]
mod dashboard_tests;
mod intent;
mod model;
mod view;
pub mod worker;

use eframe::egui;

use crate::features::{Context, Feature};

pub use model::Model;

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.load(cx);
        let intents = view::show(self, ui, cx);
        for intent in intents {
            self.act(intent, cx);
        }
    }

    fn invalidate(&mut self) {
        Model::invalidate(self);
    }
}
