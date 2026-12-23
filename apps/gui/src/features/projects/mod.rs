//! The projects module: the list (V12), the record (V13) and the form (V14,
//! V60).

mod form;
#[cfg(test)]
mod grid_tests;
pub mod model;
#[cfg(test)]
mod projects_tests;
mod view;
mod view_form;
mod view_record;
pub mod worker;

pub use model::Model;
