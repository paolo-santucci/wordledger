//! The calendar and reminders module (V45, C46, C68, C49, C50): day, week, month
//! and timeline over the entries of one span, reminders created and dismissed
//! beside them, and the reminders that fall due shown as a toast and a banner.

#[cfg(test)]
mod calendar_tests;
mod layout;
pub mod model;
mod view;
pub mod worker;

pub use model::Model;
