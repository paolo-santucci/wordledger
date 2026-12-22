//! The credit notes module: the list (V21), the draft editor (V22), the issue
//! review (V65), one credit note (V142) and its void.

#[cfg(test)]
mod credit_notes_tests;
#[cfg(test)]
mod documents_tests;
mod flow;
#[cfg(test)]
mod list_tests;
mod model;
mod view;
mod view_form;
mod view_record;
mod view_review;
pub mod worker;

pub use model::Model;
