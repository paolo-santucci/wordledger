//! The record of keyed writes already applied.

use wl_backend_api::{IdempotencyKey, OperationId, Result};
use wl_domain::{RecordId, UtcTimestamp};

use crate::AuditActor;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoredIdempotency {
    pub actor: AuditActor,
    pub operation: OperationId,
    pub key: IdempotencyKey,
    /// Digest of the payload first seen under this key.
    pub payload_sha256: String,
    pub result_ids: Vec<RecordId>,
    pub created_at: UtcTimestamp,
}

pub trait IdempotencyTx {
    /// The record of `key`, which is scoped by `actor` and `operation`.
    fn idempotency(
        &mut self,
        actor: AuditActor,
        operation: OperationId,
        key: &IdempotencyKey,
    ) -> Result<Option<StoredIdempotency>>;
    fn insert_idempotency(&mut self, record: &StoredIdempotency) -> Result<()>;
}
