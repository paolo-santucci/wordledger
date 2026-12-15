//! The template library calls, run off the drawing thread. TASK-22 adds the requests.

use wl_backend_api::{TemplateAdmin, TemplateBackend};

use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {}

/// What the backend answered.
pub enum Reply {}

pub fn handle(
    _: &(impl TemplateBackend + TemplateAdmin),
    request: Request,
) -> Result<Reply, Failure> {
    match request {}
}
