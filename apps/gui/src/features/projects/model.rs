//! What the projects module has loaded and is editing.

use super::worker::Reply;
use crate::messages::Failure;
use crate::worker::RequestTag;

#[derive(Default)]
pub struct Model;

impl Model {
    /// A stale tag must change nothing.
    pub fn apply(&mut self, _: RequestTag, result: Result<Reply, Failure>) {
        if let Ok(reply) = result {
            match reply {}
        }
    }
}
