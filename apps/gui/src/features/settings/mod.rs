//! The settings module: the workflow mode (V35, V75) and the special statuses
//! (V137).

pub mod model;
#[cfg(test)]
mod settings_tests;
mod view;
pub mod worker;

pub use model::Model;
