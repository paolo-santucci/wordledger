//! The settings module: the workflow mode (V35, V75), the special statuses
//! (V137), the document numbering and the base currency (V32).

pub mod base_currency;
pub mod model;
pub mod numbering;
#[cfg(test)]
mod settings_tests;
mod view;
pub mod worker;

pub use model::Model;
