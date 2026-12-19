//! Saved views (FR-25): the ports a view service needs, the module catalogues
//! and the service that saves, renames, deletes and lists views.

mod catalog;
mod ports;
mod service;

pub use catalog::builtin_catalogs;
pub use ports::{ColumnCatalog, ColumnSpec, NewView, StoredView, ViewContent, ViewStore};
pub use service::{ViewService, fold_name};

#[cfg(test)]
mod tests;
