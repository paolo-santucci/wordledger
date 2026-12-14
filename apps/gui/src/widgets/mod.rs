//! Shared parts of the canon (C19 to C81) that the features compose. None of
//! them calls the backend or computes a business value.

#[allow(dead_code, reason = "the M4 views that show amounts come next")]
pub mod amount;
pub mod conflict;
pub mod dialog;
pub mod form;
pub mod grid;
pub mod metrics;
pub mod mode;
pub mod paged;
pub mod picker;
pub mod scroll;
pub mod special_status;
pub mod state;
pub mod status;
#[cfg(test)]
mod widgets_tests;
