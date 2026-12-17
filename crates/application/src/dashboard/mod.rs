//! The dashboard (FR-81).
//!
//! The ports its use cases need are object-safe, so a service holds them as
//! `&dyn` and the backend composes the concrete stores. The services live in
//! the files below, one owner each.

mod ports;
mod service;

pub use ports::DashboardReads;
pub use service::DashboardService;

#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod service_tests;
