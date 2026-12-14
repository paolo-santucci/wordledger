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
