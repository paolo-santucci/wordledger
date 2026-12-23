//! The client accounts module: one client's account (V53), the period summaries
//! (V89), realized FX (V114) and potential FX (V115, V116), each exportable.

#[cfg(test)]
mod accounts_tests;
mod model;
mod tables;
mod view;
pub mod worker;

pub use model::Model;
