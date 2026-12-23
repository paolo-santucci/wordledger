//! The proposals module (FR-14): the inbox of what a command-line or MCP caller
//! left for the owner, the review beside a fresh plan, the decision and the
//! outcome of an execution.
//!
//! The owner alone approves, rejects and executes here. Whether a proposal can
//! be approved or executed is the `executable` answer of the backend review.

#[cfg(test)]
mod grid_tests;
mod intent;
mod model;
#[cfg(test)]
mod proposals_tests;
mod review;
#[cfg(test)]
mod tests;
mod view;
pub mod worker;

use eframe::egui;

use crate::features::{Context, Feature};

pub use intent::Intent;
pub use model::{Model, Stale};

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
