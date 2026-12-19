//! The jobs module: list and record (V01, V02), the job form (V03, V04),
//! completion, cancellation and the membership review (V109). The list is on
//! the shared grid; each editor is an open record.

mod editors;
mod fields;
mod form;
mod grid;
mod host;
pub mod model;
#[cfg(test)]
mod tests;
mod view;
mod view_form;
mod view_record;
pub mod worker;

pub use model::Model;
