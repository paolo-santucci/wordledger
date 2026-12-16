//! Shared contract between WordLegger and the internal document render worker.
//!
//! The worker is a separate executable that answers one request per process.
//! This crate owns both sides of the pipe: the versioned, bounded headers
//! ([`protocol`]), their framing ([`framing`]) and the client that enforces
//! sizes, a wall-clock deadline and cancellation ([`client`]). The worker
//! depends on it too, so the two sides cannot drift apart.
//!
//! This is a compiler-level boundary: the worker's restricted Typst world
//! cannot read host files, but the process is not an OS sandbox.

pub mod client;
pub mod font;
pub mod framing;
pub mod highlight;
pub mod manifest;
pub mod package;
pub mod protocol;
pub mod rtf;
pub mod vpath;

pub use vpath::VirtualPath;
