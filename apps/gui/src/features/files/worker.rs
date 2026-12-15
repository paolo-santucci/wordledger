//! The folders and files calls, run off the drawing thread. TASK-21 adds the requests.

use wl_backend_api::{FileAdmin, FileBackend};

use crate::messages::Failure;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {}

/// What the backend answered.
pub enum Reply {}

pub fn handle(_: &(impl FileBackend + FileAdmin), request: Request) -> Result<Reply, Failure> {
    match request {}
}
