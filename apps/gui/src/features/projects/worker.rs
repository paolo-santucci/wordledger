//! The projects calls, run on the worker thread.

use wl_backend_api::BusinessBackend;

use crate::messages::Failure;

/// What the views ask for.
pub enum Request {}

/// What the backend answered.
pub enum Reply {}

pub fn handle(_: &impl BusinessBackend, request: Request) -> Result<Reply, Failure> {
    match request {}
}
