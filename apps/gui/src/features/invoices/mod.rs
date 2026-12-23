//! The invoices module: the list (V18), one invoice (V20), the draft editor
//! (V19), the issue review (V63) and the void confirmation (V90).

#[cfg(test)]
mod actions_tests;
#[cfg(test)]
mod documents_tests;
mod editor;
mod form;
mod grid;
#[cfg(test)]
mod grid_tests;
#[cfg(test)]
mod invoices_tests;
pub mod model;
mod operation;
mod view;
mod view_actions;
mod view_draft;
mod view_record;
mod view_review;
pub mod worker;
#[cfg(test)]
mod write_tests;

pub use model::Model;
