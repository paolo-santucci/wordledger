//! The jobs module: list and record (V01, V02), the job form (V03, V04),
//! completion, cancellation and the membership review (V109).

mod form;
pub mod model;
#[cfg(test)]
mod tests;
mod view;
mod view_form;
mod view_record;
pub mod worker;

pub use model::Model;
