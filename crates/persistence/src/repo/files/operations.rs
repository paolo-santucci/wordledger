//! Journaled filesystem operations and their steps. A finished operation keeps
//! no parameters, which hold absolute roots.

use rusqlite::{Row, params};
use wl_application::files::{FsOperationTx, StoredFsOperation, StoredFsStep};
use wl_backend_api::{BackendError, FsOperationId, FsOperationState, IdempotencyKey, Result};
use wl_domain::files::RelPath;

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, id, parsed, time, word},
};

const SELECT: &str = "SELECT id, kind, state, params, idempotency_key, created_at, updated_at
    FROM fs_operation";

impl FsOperationTx for SqliteBusinessTx<'_> {
    fn fs_operation(&mut self, id: FsOperationId) -> Result<Option<StoredFsOperation>> {
        let query = format!("{SELECT} WHERE id=?1");
        self.fetch_one(&query, [id.0.to_string()], read_operation)
    }

    fn fs_operation_by_key(&mut self, key: &IdempotencyKey) -> Result<Option<StoredFsOperation>> {
        let query = format!(
            "{SELECT} WHERE idempotency_key=?1 ORDER BY created_at DESC, rowid DESC LIMIT 1"
        );
        self.fetch_one(&query, [&key.0], read_operation)
    }

    fn pending_fs_operations(&mut self) -> Result<Vec<StoredFsOperation>> {
        let query =
            format!("{SELECT} WHERE state IN ('planned', 'running') ORDER BY created_at, id");
        self.fetch_all(&query, [], read_operation)
    }

    fn fs_steps(&mut self, id: FsOperationId) -> Result<Vec<StoredFsStep>> {
        self.fetch_all(
            "SELECT seq, action, from_rel, to_rel, sha256, state, updated_at
                FROM fs_operation_step WHERE operation_id=?1 ORDER BY seq",
            [id.0.to_string()],
            read_step,
        )
    }

    fn insert_fs_operation(
        &mut self,
        operation: &StoredFsOperation,
        steps: &[StoredFsStep],
    ) -> Result<()> {
        self.atomically(|database| {
            database
                .execute(
                    "INSERT INTO fs_operation(id, kind, state, params, idempotency_key,
                            created_at, updated_at)
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    params![
                        operation.id.0.to_string(),
                        operation.kind.word(),
                        operation.state.word(),
                        kept_params(operation),
                        operation.key.0,
                        operation.created_at.to_rfc3339(),
                        operation.updated_at.to_rfc3339(),
                    ],
                )
                .map_err(crate::error::sql)?;
            let mut insert = database
                .prepare(
                    "INSERT INTO fs_operation_step(operation_id, seq, action, from_rel, to_rel,
                            sha256, state, updated_at)
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )
                .map_err(crate::error::sql)?;
            for step in steps {
                insert
                    .execute(params![
                        operation.id.0.to_string(),
                        step.seq,
                        step.action.word(),
                        step.from.as_str(),
                        step.to.as_str(),
                        step.sha256,
                        step.state.word(),
                        step.updated_at.to_rfc3339(),
                    ])
                    .map_err(crate::error::sql)?;
            }
            Ok(())
        })
    }

    /// The kind, key and creation time of an operation never change.
    fn update_fs_operation(&mut self, operation: &StoredFsOperation) -> Result<()> {
        self.exec_existing(
            "UPDATE fs_operation SET state=?2, params=?3, updated_at=?4 WHERE id=?1",
            params![
                operation.id.0.to_string(),
                operation.state.word(),
                kept_params(operation),
                operation.updated_at.to_rfc3339(),
            ],
        )
    }

    fn update_fs_step(&mut self, id: FsOperationId, step: &StoredFsStep) -> Result<()> {
        self.exec_existing(
            "UPDATE fs_operation_step SET action=?3, from_rel=?4, to_rel=?5, sha256=?6, state=?7,
                updated_at=?8 WHERE operation_id=?1 AND seq=?2",
            params![
                id.0.to_string(),
                step.seq,
                step.action.word(),
                step.from.as_str(),
                step.to.as_str(),
                step.sha256,
                step.state.word(),
                step.updated_at.to_rfc3339(),
            ],
        )
    }
}

fn kept_params(operation: &StoredFsOperation) -> Option<&str> {
    let live = matches!(
        operation.state,
        FsOperationState::Planned | FsOperationState::Running
    );
    operation.params.as_deref().filter(|_| live)
}

fn read_operation(row: &Row<'_>) -> Result<StoredFsOperation> {
    Ok(StoredFsOperation {
        id: FsOperationId(id(row, 0)?),
        kind: word(row, 1)?,
        state: word(row, 2)?,
        params: column(row, 3)?,
        key: IdempotencyKey(column(row, 4)?),
        created_at: time(row, 5)?,
        updated_at: time(row, 6)?,
    })
}

fn read_step(row: &Row<'_>) -> Result<StoredFsStep> {
    Ok(StoredFsStep {
        seq: u32::try_from(column::<i64>(row, 0)?).map_err(|_| BackendError::DatasetDamaged)?,
        action: word(row, 1)?,
        from: parsed(row, 2, RelPath::parse)?,
        to: parsed(row, 3, RelPath::parse)?,
        sha256: column(row, 4)?,
        state: word(row, 5)?,
        updated_at: time(row, 6)?,
    })
}
