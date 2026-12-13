//! The quotes module: list and record (V15), the quote and item forms (V16,
//! V17, V61, V62) and the conversion review (V74).

mod form;
pub mod model;
#[cfg(test)]
mod quotes_tests;
mod view;
mod view_form;
mod view_record;
pub mod worker;

pub use model::Model;
