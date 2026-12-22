//! The clients module: clients and prospects (V05, V06, V52, V57, V78), their
//! contacts (V08, V09, V58) and marketing history (V92, V94, basic form).

pub mod form;
mod grid;
pub mod model;
#[cfg(test)]
mod tests;
mod view;
mod view_form;
mod view_record;
pub mod worker;

pub use model::Model;
