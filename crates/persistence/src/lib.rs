mod audit;
mod bulk_load;
mod calendar;
mod connection;
mod copy_aside;
mod dataset_files;
mod dictionary;
mod error;
mod export;
mod fault;
mod files;
mod fingerprint;
pub mod import_load;
mod inspection;
mod migrations;
mod profile;
mod profile_backup;
mod records;
mod repo;
mod search;
mod snapshot;
mod staged;
mod store;

#[cfg(test)]
mod backup_catalog_tests;
#[cfg(test)]
mod migration_tests;
#[cfg(test)]
mod profile_tests;
#[cfg(test)]
mod schema4_tests;

pub use calendar::SqliteLocalCalendar;
pub use dataset_files::SqliteDatasetFiles;
pub use export::{JsonFinanceCodec, Rfc4180Renderer};
pub use fingerprint::Sha256Fingerprinter;
pub use migrations::{SCHEMA_FINGERPRINT, SUPPORTED_SCHEMA, schema_fingerprint};
pub use records::ReferencedBlob;
pub use search::{DERIVED_DIRECTORY, INDEX_FILE, SqliteSearchIndex, SqliteSearchSource};

pub use profile::SqliteProfileCatalog;
pub use store::{SqliteBusinessStore, SqliteBusinessTx};

use connection::Access;
use rusqlite::Connection;
use sha2::{Digest, Sha256};
use std::path::Path;
use wl_backend_api::{BackendError, Result};

const LEGACY_SCHEMA: i64 = 1;

/// Lowercase hex SHA-256, for compositions that may not hash by themselves.
pub fn sha256_hex(bytes: &[u8]) -> String {
    migrations::hex(&Sha256::digest(bytes))
}

/// The blobs the business database at `path` refers to, read without changing it.
pub fn referenced_blobs(path: &Path) -> Result<Vec<ReferencedBlob>> {
    records::referenced_blobs(&inspection::open_read_only(path)?)
}

/// Whether the business database at `path` is marked synthetic, read without
/// changing it.
pub fn is_synthetic(path: &Path) -> Result<bool> {
    inspection::open_read_only(path)?
        .query_row("SELECT synthetic FROM dataset_info WHERE id=1", [], |row| {
            row.get(0)
        })
        .map_err(error::sql)
}

/// Streams the file at `path` into `sink` and returns its length and SHA-256.
pub fn copy_hashing(path: &Path, sink: &mut impl std::io::Write) -> std::io::Result<(u64, String)> {
    files::transfer(path, sink)
}

fn journal_mode(c: &Connection) -> Result<String> {
    connection::journal_mode(c).map_err(|_| BackendError::Storage)
}

/// The business database is a WAL database. A read-only open must still be able
/// to observe the WAL; a `DELETE`/`OFF` store or an unreadable WAL/SHM fails
/// closed instead of silently proceeding on a different durability model.
fn require_wal(c: &Connection) -> Result<()> {
    if journal_mode(c)?.eq_ignore_ascii_case("wal") {
        Ok(())
    } else {
        Err(BackendError::Storage)
    }
}

fn open(path: &Path, read_only: bool) -> Result<Connection> {
    let access = if read_only {
        Access::ReadOnly
    } else {
        Access::Write
    };
    let c = connection::open(path, access).map_err(|_| BackendError::Storage)?;
    let version: i64 = c
        .query_row("PRAGMA user_version", [], |r| r.get(0))
        .map_err(|_| BackendError::Storage)?;
    if version != LEGACY_SCHEMA {
        return Err(BackendError::Storage);
    }
    require_wal(&c)?;
    Ok(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicU64, Ordering};
    use wl_application::{BusinessStore, BusinessTx, StoredDemo};

    static NEXT: AtomicU64 = AtomicU64::new(0);

    struct TempDb(PathBuf);
    impl Drop for TempDb {
        fn drop(&mut self) {
            let base = self.0.display().to_string();
            for suffix in ["", "-journal", "-wal", "-shm"] {
                let _ = std::fs::remove_file(format!("{base}{suffix}"));
            }
        }
    }
    fn temp_db() -> TempDb {
        let unique = NEXT.fetch_add(1, Ordering::Relaxed);
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let path = std::env::temp_dir().join(format!(
            "wl-demo-{}-{}-{}.sqlite",
            std::process::id(),
            nanos,
            unique
        ));
        let _ = std::fs::remove_file(&path);
        TempDb(path)
    }

    /// The version-1 store, which only the upgrade paths still read and write.
    fn v1_store(path: &Path) {
        let c = Connection::open(path).unwrap();
        assert!(connection::enable_wal(&c).unwrap());
        c.execute_batch(migrations::CHAIN[0].sql).unwrap();
        c.pragma_update(None, "user_version", LEGACY_SCHEMA)
            .unwrap();
    }

    fn read_demo(path: &Path) -> Result<StoredDemo> {
        SqliteBusinessStore::new(path.into()).read(|tx| tx.demo())
    }

    fn bump(path: &Path) -> Result<()> {
        SqliteBusinessStore::new(path.into()).write(|tx| {
            tx.store_demo(StoredDemo {
                value: 1,
                revision: 1,
            })
        })
    }

    #[test]
    fn non_wal_store_is_refused() {
        let db = temp_db();
        let c = Connection::open(&db.0).unwrap();
        c.execute_batch(
            "CREATE TABLE demo(id INTEGER PRIMARY KEY CHECK(id=1), value INTEGER NOT NULL, revision INTEGER NOT NULL) STRICT;
             INSERT INTO demo VALUES (1,0,0);
             PRAGMA user_version=1;",
        )
        .unwrap();
        drop(c);
        assert!(matches!(read_demo(&db.0), Err(BackendError::Storage)));
    }

    #[test]
    fn write_commits_only_on_ok_and_rolls_back_on_error_or_panic() {
        let db = temp_db();
        v1_store(&db.0);
        let store = SqliteBusinessStore::new(db.0.clone());
        let changed = StoredDemo {
            value: 9,
            revision: 9,
        };
        let untouched = StoredDemo {
            value: 0,
            revision: 0,
        };

        let failed: Result<()> = store.write(|tx| {
            tx.store_demo(changed)?;
            // Uncommitted data is invisible to a concurrent reader.
            assert_eq!(read_demo(&db.0)?, untouched);
            Err(BackendError::InvalidValue)
        });
        assert!(matches!(failed, Err(BackendError::InvalidValue)));
        assert_eq!(read_demo(&db.0).unwrap(), untouched);

        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            store.write(|tx| -> Result<()> {
                tx.store_demo(changed)?;
                panic!("abandon the transaction");
            })
        }));
        assert!(panicked.is_err());
        assert_eq!(read_demo(&db.0).unwrap(), untouched);

        store.write(|tx| tx.store_demo(changed)).unwrap();
        assert_eq!(read_demo(&db.0).unwrap(), changed);
    }

    #[test]
    fn second_writer_is_refused_after_the_busy_timeout() {
        let db = temp_db();
        v1_store(&db.0);
        let store = SqliteBusinessStore::new(db.0.clone());
        store
            .write(|_| {
                assert!(matches!(bump(&db.0), Err(BackendError::Busy)));
                Ok(())
            })
            .unwrap();
        bump(&db.0).unwrap();
    }

    #[test]
    fn m1_store_reports_epoch_zero() {
        let db = temp_db();
        v1_store(&db.0);
        let store = SqliteBusinessStore::new(db.0.clone());
        assert_eq!(store.read(|tx| tx.epoch()).unwrap(), 0);
    }
}
