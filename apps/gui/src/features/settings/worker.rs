//! The settings calls, run on the worker thread.

use wl_backend_api::{BusinessBackend, BusinessSettingsAdmin};

use crate::messages::Failure;

/// What the views ask for.
pub enum Request {}

/// What the backend answered.
pub enum Reply {}

pub fn handle(
    _: &impl BusinessBackend,
    _: &impl BusinessSettingsAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    match request {}
}
