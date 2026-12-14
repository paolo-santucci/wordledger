//! The payments module: the list (V23), the record form (V24) and its review
//! (V64), one payment (V140) and its reversal (on the V111 pattern).

mod form;
mod model;
#[cfg(test)]
mod payments_tests;
mod view;
mod view_allocation;
mod view_form;
mod view_record;
pub mod worker;

pub use model::Model;
