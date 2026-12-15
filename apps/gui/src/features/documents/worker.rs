//! The document calls, run off the drawing thread. TASK-23 adds the requests.

use wl_backend_api::{BusinessBackend, DocumentBackend, DocumentSettingsAdmin};

use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {}

/// What the backend answered.
pub enum Reply {}

/// The business calls are here for issuing, which renders and can take long.
pub fn handle(
    _: &impl BusinessBackend,
    _: &(impl DocumentBackend + DocumentSettingsAdmin),
    request: Request,
) -> Result<Reply, Failure> {
    match request {}
}
