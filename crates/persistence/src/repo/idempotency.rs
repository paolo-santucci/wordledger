//! The record of keyed writes already applied.

use rusqlite::{OptionalExtension, params};
use wl_application::{AuditActor, IdempotencyTx, StoredIdempotency};
use wl_backend_api::{BackendError, IdempotencyKey, OperationId, Result};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{SqliteBusinessTx, error::sql};

impl IdempotencyTx for SqliteBusinessTx<'_> {
    fn idempotency(
        &mut self,
        actor: AuditActor,
        operation: OperationId,
        key: &IdempotencyKey,
    ) -> Result<Option<StoredIdempotency>> {
        let found: Option<(String, String, String)> = self
            .connection()
            .query_row(
                "SELECT payload_sha256, result_ids, created_at FROM idempotency_record
                    WHERE actor=?1 AND operation=?2 AND key=?3",
                params![actor.code(), operation.code(), key.0],
                |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
            )
            .optional()
            .map_err(sql)?;
        found
            .map(|(payload_sha256, result_ids, created_at)| {
                Ok(StoredIdempotency {
                    actor,
                    operation,
                    key: key.clone(),
                    payload_sha256,
                    result_ids: serde_json::from_str::<Vec<RecordId>>(&result_ids)
                        .map_err(|_| BackendError::DatasetDamaged)?,
                    created_at: UtcTimestamp::parse_rfc3339(&created_at)
                        .map_err(|_| BackendError::DatasetDamaged)?,
                })
            })
            .transpose()
    }

    fn insert_idempotency(&mut self, record: &StoredIdempotency) -> Result<()> {
        let result_ids =
            serde_json::to_string(&record.result_ids).map_err(|_| BackendError::Storage)?;
        self.connection()
            .execute(
                "INSERT INTO idempotency_record(actor, operation, key, payload_sha256,
                    result_ids, created_at) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![
                    record.actor.code(),
                    record.operation.code(),
                    record.key.0,
                    record.payload_sha256,
                    result_ids,
                    record.created_at.to_rfc3339(),
                ],
            )
            .map_err(sql)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use wl_application::{AuditActor, BusinessStore, IdempotencyTx, StoredIdempotency};
    use wl_backend_api::{BackendError, IdempotencyKey, OperationId, Result};

    use crate::repo::testing::{id, now, store};

    fn record() -> StoredIdempotency {
        StoredIdempotency {
            actor: AuditActor::Cli,
            operation: OperationId::DemoIncrement,
            key: IdempotencyKey("retry-1".into()),
            payload_sha256: "a".repeat(64),
            result_ids: vec![id(2), id(3)],
            created_at: now(),
        }
    }

    #[test]
    fn a_lookup_returns_the_record_of_that_actor_and_operation_only() {
        let (_root, store) = store();
        let stored = record();
        store.write(|tx| tx.insert_idempotency(&stored)).unwrap();

        store
            .read(|tx| {
                let key = &stored.key;
                assert_eq!(
                    tx.idempotency(AuditActor::Cli, OperationId::DemoIncrement, key)?,
                    Some(stored.clone())
                );
                assert_eq!(
                    tx.idempotency(AuditActor::Mcp, OperationId::DemoIncrement, key)?,
                    None
                );
                assert_eq!(
                    tx.idempotency(AuditActor::Cli, OperationId::DemoRead, key)?,
                    None
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_rolled_back_transaction_leaves_no_record() {
        let (_root, store) = store();
        let stored = record();

        let failed: Result<()> = store.write(|tx| {
            tx.insert_idempotency(&stored)?;
            Err(BackendError::InvalidValue)
        });

        assert_eq!(failed, Err(BackendError::InvalidValue));
        let found = store
            .read(|tx| tx.idempotency(stored.actor, stored.operation, &stored.key))
            .unwrap();
        assert_eq!(found, None);
    }
}
