//! The register of stored content. A digest names one length for good.

use rusqlite::params;
use wl_application::documents::{BlobRef, BlobTx};
use wl_backend_api::{BackendError, Result};
use wl_domain::UtcTimestamp;

use crate::{SqliteBusinessTx, repo::row::column};

impl BlobTx for SqliteBusinessTx<'_> {
    fn register_blob(&mut self, blob: &BlobRef, at: UtcTimestamp) -> Result<()> {
        if let Some(known) = self.blob(&blob.sha256)? {
            return if known.byte_len == blob.byte_len {
                Ok(())
            } else {
                Err(BackendError::DatasetDamaged)
            };
        }
        let byte_len = i64::try_from(blob.byte_len).map_err(|_| BackendError::InvalidValue)?;
        self.exec(
            "INSERT INTO blob(sha256, byte_len, created_at) VALUES (?1, ?2, ?3)",
            params![blob.sha256, byte_len, at.to_rfc3339()],
        )?;
        Ok(())
    }

    fn blob(&mut self, sha256: &str) -> Result<Option<BlobRef>> {
        self.fetch_one(
            "SELECT sha256, byte_len FROM blob WHERE sha256=?1",
            [sha256],
            |row| {
                Ok(BlobRef {
                    sha256: column(row, 0)?,
                    byte_len: u64::try_from(column::<i64>(row, 1)?)
                        .map_err(|_| BackendError::DatasetDamaged)?,
                })
            },
        )
    }
}
