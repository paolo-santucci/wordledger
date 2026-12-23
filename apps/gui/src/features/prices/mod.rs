//! The prices module.

#[cfg(test)]
mod list_tests;
pub mod model;
#[cfg(test)]
mod prices_tests;
mod view;
pub mod worker;

pub use model::Model;
