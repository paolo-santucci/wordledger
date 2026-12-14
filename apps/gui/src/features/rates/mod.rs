//! The exchange rates module (V95 catalogue, V96 new or superseding rate).

pub mod model;
#[cfg(test)]
mod rates_tests;
mod view;
pub mod worker;

pub use model::Model;
