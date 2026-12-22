//! The refunds module: the list (V25), the record form (V26) and its review
//! (V66), one refund (V141) with its reversals, and the allocation of its
//! credit (V112).

mod model;
#[cfg(test)]
mod refunds_tests;
mod view;
mod view_form;
mod view_record;
pub mod worker;

pub use model::{Model, RefundStart};

use crate::features::handoff::Handoff;

impl Model {
    /// What `Feature::receive` does here: a refund asked by a credit note.
    fn accept(&mut self, handoff: Handoff) {
        match handoff {
            Handoff::Refund(start) => self.start_for(start),
            Handoff::New => self.start_new(),
            _ => debug_assert!(false, "unexpected hand-off for refunds"),
        }
    }
}
