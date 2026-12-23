//! The catalog module. `editing` is the draft, confirmation and save shared
//! with the price views.

#[cfg(test)]
mod catalog_tests;
pub mod editing;
#[cfg(test)]
#[path = "harness_tests.rs"]
pub mod harness;
#[cfg(test)]
pub mod list_tests;
pub mod model;
mod view;
pub mod worker;

pub use model::Model;
