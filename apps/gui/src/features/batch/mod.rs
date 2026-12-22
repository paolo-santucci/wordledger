//! The batch operations module: batch invoicing (V79) and batch payments
//! (V80), each a wizard with a selection, a preview, an explicit commit and a
//! report (C54, C60).

pub mod model;
mod tables;
mod view;
pub mod worker;

#[cfg(test)]
mod batch_tests;
#[cfg(test)]
mod grid_tests;

pub use model::Model;
