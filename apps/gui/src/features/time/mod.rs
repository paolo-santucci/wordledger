//! The timer and the time entries (V83, V130): the timer control (C64) with its
//! recovery prompt after a restart, the recorded sessions with their audited
//! correction and the confirmed application of an entry to a job line.

mod model;
#[cfg(test)]
mod time_tests;
mod view;
pub mod worker;

use eframe::egui;

use crate::features::{Context, Feature};

pub use model::Model;

impl Feature for Model {
    fn show(&mut self, ui: &mut egui::Ui, cx: &mut Context) {
        self.draw(ui, cx);
    }

    fn invalidate(&mut self) {
        Model::invalidate(self);
    }
}
