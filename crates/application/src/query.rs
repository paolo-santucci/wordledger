//! Keyset positions of list operations.

use wl_domain::RecordId;

/// The last row of a page: its sort key and, to break ties, its id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keyset {
    pub key: String,
    pub id: RecordId,
}
