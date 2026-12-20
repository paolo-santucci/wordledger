//! Shared parts of the canon (C19 to C81) that the features compose. None of
//! them calls the backend or computes a business value.

pub mod align;
pub mod amount;
pub mod button;
pub mod conflict;
pub mod dialog;
pub mod form;
pub mod grid;
pub mod icon;
pub mod metrics;
pub mod mode;
pub mod paged;
pub mod palette;
pub mod picker;
pub mod scroll;
pub mod special_status;
pub mod state;
pub mod status;
pub mod undo;
#[cfg(test)]
mod widgets_tests;
