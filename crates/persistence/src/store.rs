use crate::{
    SqliteProfileCatalog, audit,
    connection::{self, Access},
    error::sql,
    inspection, open,
};
use rusqlite::{Connection, Transaction, TransactionBehavior};
use std::path::PathBuf;
use wl_application::{
    AuditEntry, AuditSeq, BusinessStore, BusinessTx, InspectDepth, ProfileCatalog, StoredDemo,
    refusal,
};
use wl_backend_api::{BackendError, DatasetState, Result};

/// Where the business store of a transaction comes from.
enum Source {
    /// The version-1 store, which has no registry and no audit trail.
    Legacy(PathBuf),
    /// Whatever dataset the registry names when the transaction starts.
    Registered(SqliteProfileCatalog),
}

/// The business repository. It never creates the file: every transaction opens
/// and validates the existing database.
pub struct SqliteBusinessStore {
    source: Source,
}

/// An open store and what its transaction needs to know about it.
struct Opened {
    connection: Connection,
    epoch: u32,
    audited: bool,
}

impl SqliteBusinessStore {
    /// The version-1 store at `path`.
    pub fn new(path: PathBuf) -> Self {
        Self {
            source: Source::Legacy(path),
        }
    }

    /// The active dataset of a profile.
    pub fn registered(catalog: SqliteProfileCatalog) -> Self {
        Self {
            source: Source::Registered(catalog),
        }
    }

    fn open(&self, access: Access) -> Result<Opened> {
        match &self.source {
            Source::Legacy(path) => Ok(Opened {
                connection: open(path, matches!(access, Access::ReadOnly))?,
                epoch: 0,
                audited: false,
            }),
            Source::Registered(catalog) => open_active(catalog, access),
        }
    }

    fn transact<T>(
        &self,
        access: Access,
        behavior: TransactionBehavior,
        work: impl FnOnce(&mut SqliteBusinessTx<'_>) -> Result<T>,
    ) -> Result<T> {
        let mut opened = self.open(access)?;
        let mut tx = SqliteBusinessTx {
            transaction: opened
                .connection
                .transaction_with_behavior(behavior)
                .map_err(sql)?,
            epoch: opened.epoch,
            audited: opened.audited,
        };
        // An early return or a panic drops the transaction, which rolls it back.
        let output = work(&mut tx)?;
        tx.transaction.commit().map_err(sql)?;
        Ok(output)
    }
}

/// Runs the cheap checks and opens the store only if it is ready.
fn open_active(catalog: &SqliteProfileCatalog, access: Access) -> Result<Opened> {
    let active = catalog.active()?;
    let location = active
        .as_ref()
        .map_or_else(|| catalog.legacy(), |active| active.location.clone());
    let state = inspection::inspect(&location, InspectDepth::Ordinary);
    let Some(active) = active else {
        return Err(match state {
            // A store nobody registered is not a dataset.
            DatasetState::Ready { .. } => BackendError::DatasetNotInitialized,
            state => refusal(state),
        });
    };
    if !matches!(state, DatasetState::Ready { .. }) {
        return Err(refusal(state));
    }
    Ok(Opened {
        connection: connection::open(&location.database(), access).map_err(sql)?,
        epoch: active.epoch,
        audited: true,
    })
}

impl BusinessStore for SqliteBusinessStore {
    type Tx<'a> = SqliteBusinessTx<'a>;

    fn read<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T> {
        self.transact(Access::ReadOnly, TransactionBehavior::Deferred, work)
    }

    fn write<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T> {
        self.transact(Access::Write, TransactionBehavior::Immediate, work)
    }
}

pub struct SqliteBusinessTx<'a> {
    transaction: Transaction<'a>,
    epoch: u32,
    audited: bool,
}

impl BusinessTx for SqliteBusinessTx<'_> {
    fn epoch(&mut self) -> Result<u32> {
        Ok(self.epoch)
    }

    fn demo(&mut self) -> Result<StoredDemo> {
        self.transaction
            .query_row("SELECT value,revision FROM demo WHERE id=1", [], |row| {
                Ok(StoredDemo {
                    value: row.get(0)?,
                    revision: row.get(1)?,
                })
            })
            .map_err(sql)
    }

    fn store_demo(&mut self, demo: StoredDemo) -> Result<()> {
        self.transaction
            .execute(
                "UPDATE demo SET value=?1,revision=?2 WHERE id=1",
                [demo.value, demo.revision],
            )
            .map_err(sql)?;
        Ok(())
    }

    /// The version-1 schema has nowhere to record it: its rows are numbered 0.
    fn append_audit(&mut self, entry: AuditEntry) -> Result<AuditSeq> {
        if !self.audited {
            return Ok(AuditSeq(0));
        }
        audit::append_audit(&self.transaction, &entry)
    }
}
