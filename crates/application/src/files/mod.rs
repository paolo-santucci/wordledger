//! Managed folders and files: the use cases and the ports they need.

pub mod entries;
pub mod folders;
pub mod integrity;
pub mod operations;
mod ports;
pub mod rescan;

pub use ports::*;
