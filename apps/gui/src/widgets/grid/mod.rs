//! The shared grid (C38 to C42, C71, C73).
//!
//! `model`, `layout` and `selection` are the pure state behind the grid: they
//! hold no egui type and never see the loaded rows, so they cannot sort or
//! filter them. Sorting, grouping and filtering produce a typed backend query.
//! `view` draws the model over rows the owner loaded, with `header` for the
//! column headers and the column settings; `view_bar` is the saved-view bar.
//! `legacy` is the M3 table that the list views still use until each moves to
//! `view`.

mod header;
pub mod layout;
mod legacy;
pub mod model;
#[cfg(test)]
mod model_tests;
pub mod selection;
pub mod view;
pub mod view_bar;
pub mod view_codec;
#[cfg(test)]
mod view_codec_tests;
#[cfg(test)]
mod view_tests;

pub use legacy::*;
