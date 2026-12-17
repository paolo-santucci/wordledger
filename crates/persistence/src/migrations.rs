//! The versioned, checksummed, forward-only schema chain. All pending steps run
//! in one transaction.

use crate::{
    audit::append_audit,
    connection::{self, Access},
    error::sql,
    fault,
};
use rusqlite::{Connection, Transaction, TransactionBehavior, params};
use sha2::{Digest, Sha256};
use wl_application::{AuditEntry, DatasetLocation, MigrationOutcome, OLDEST_ARCHIVE_SCHEMA};
use wl_backend_api::{BackendError, Result};
use wl_domain::{RecordId, UtcTimestamp};

/// "WLGD".
pub(crate) const APPLICATION_ID: i64 = 0x574C_4744;
/// The first schema that records its ledger, identity and application id.
const LEDGER_VERSION: u32 = 2;
/// The schema whose migration registers each file content as a blob.
const DOCUMENTS_VERSION: u32 = 6;
/// "WLPR", the registry's own application id.
pub(crate) const REGISTRY_APPLICATION_ID: i64 = 0x574C_5052;
pub(crate) const REGISTRY_VERSION: i64 = 2;
/// The registry version before the format region; still read, upgraded by the next write.
pub(crate) const REGISTRY_FIRST_VERSION: i64 = 1;
pub const SUPPORTED_SCHEMA: u32 = 7;
const SCHEMA_3_FINGERPRINT: &str =
    "faa1d9881ca5ceb3c589f81f98f37a9faefd883be802d33e62c537ba376bb3ae";
const SCHEMA_4_FINGERPRINT: &str =
    "1171e7249c805005282bbd4ce10ccd37431fce0db95738eb8756ca6ba0e5a80e";
const SCHEMA_5_FINGERPRINT: &str =
    "6522289ba3fa4856b6fe5ebeae788fb2419def86876cd5f35f72a764d6d8d04a";
const SCHEMA_6_FINGERPRINT: &str =
    "5f2d513352ac4ed647833029b2eb4d9ee025467e425c830dc1cef73688de3935";
const SCHEMA_7_FINGERPRINT: &str =
    "985a337e59e3827b2223dbb330f3d13d8670664cf02ed9687b9f771c13d366f8";
/// [`schema_fingerprint`] of a store at [`SUPPORTED_SCHEMA`]. A changed
/// migration changes both in the same commit.
pub const SCHEMA_FINGERPRINT: &str = SCHEMA_7_FINGERPRINT;
/// One per schema from [`OLDEST_ARCHIVE_SCHEMA`] to [`SUPPORTED_SCHEMA`].
const ARCHIVE_FINGERPRINTS: [&str; (SUPPORTED_SCHEMA - OLDEST_ARCHIVE_SCHEMA + 1) as usize] = [
    SCHEMA_3_FINGERPRINT,
    SCHEMA_4_FINGERPRINT,
    SCHEMA_5_FINGERPRINT,
    SCHEMA_6_FINGERPRINT,
    SCHEMA_7_FINGERPRINT,
];

#[derive(Debug, Clone, Copy)]
pub(crate) struct Migration {
    pub(crate) version: u32,
    pub(crate) name: &'static str,
    pub(crate) sql: &'static str,
}

pub(crate) const CHAIN: [Migration; SUPPORTED_SCHEMA as usize] = [
    Migration {
        version: 1,
        name: "demo",
        sql: include_str!("../migrations/0001_demo.sql"),
    },
    Migration {
        version: 2,
        name: "ledger_identity",
        sql: include_str!("../migrations/0002_ledger_identity.sql"),
    },
    Migration {
        version: 3,
        name: "core_audit",
        sql: include_str!("../migrations/0003_core_audit.sql"),
    },
    Migration {
        version: 4,
        name: "business_core",
        sql: include_str!("../migrations/0004_business_core.sql"),
    },
    Migration {
        version: 5,
        name: "finance",
        sql: include_str!("../migrations/0005_finance.sql"),
    },
    Migration {
        version: DOCUMENTS_VERSION,
        name: "documents",
        sql: include_str!("../migrations/0006_documents.sql"),
    },
    Migration {
        version: 7,
        name: "m6",
        sql: include_str!("../migrations/0007_m6.sql"),
    },
];

/// What a store of one archivable schema must match.
pub(crate) struct ArchiveSchema {
    /// The migrations that build it, which are also its ledger.
    pub(crate) chain: &'static [Migration],
    pub(crate) fingerprint: &'static str,
}

/// `None` for a schema no archive can have.
pub(crate) fn archive_schema(schema: u32) -> Option<ArchiveSchema> {
    let pinned = schema.checked_sub(OLDEST_ARCHIVE_SCHEMA)?;
    let chain: &'static [Migration] = &CHAIN;
    Some(ArchiveSchema {
        chain: chain.get(..schema as usize)?,
        fingerprint: ARCHIVE_FINGERPRINTS.get(pinned as usize)?,
    })
}

/// The chain of `profile.sqlite`, which has no ledger or audit trail of its own.
const PROFILE_CHAIN: [Migration; REGISTRY_VERSION as usize] = [
    Migration {
        version: 1,
        name: "profile",
        sql: include_str!("../migrations/profile/0001_profile.sql"),
    },
    Migration {
        version: 2,
        name: "format_region",
        sql: include_str!("../migrations/profile/0002_format_region.sql"),
    },
];

/// What the runner writes into `dataset_info`.
pub(crate) struct DatasetIdentity<'a> {
    /// `None` draws a new one, for an adopted store.
    pub(crate) lineage_id: Option<RecordId>,
    pub(crate) synthetic: bool,
    pub(crate) created_at: UtcTimestamp,
    pub(crate) created_by_version: &'a str,
}

fn lf(text: &str) -> String {
    text.replace("\r\n", "\n")
}

pub(crate) fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// SHA-256 of a migration with CRLF read as LF.
pub(crate) fn checksum(text: &str) -> String {
    hex(&Sha256::digest(lf(text).as_bytes()))
}

/// SHA-256 over every `sqlite_schema` row, ordered by type and name.
pub fn schema_fingerprint(connection: &Connection) -> Result<String> {
    let mut statement = connection
        .prepare(
            "SELECT type || char(9) || name || char(9) || tbl_name || char(9)
                || coalesce(sql, '') || char(10) FROM sqlite_schema ORDER BY type, name",
        )
        .map_err(sql)?;
    let lines = statement
        .query_map([], |row| row.get::<_, String>(0))
        .map_err(sql)?;
    let mut digest = Sha256::new();
    for line in lines {
        digest.update(line.map_err(sql)?.as_bytes());
    }
    Ok(hex(&digest.finalize()))
}

/// Upgrades an existing store to the end of `chain` and records `audit`.
pub(crate) fn migrate_chain(
    location: &DatasetLocation,
    chain: &[Migration],
    audit: AuditEntry,
) -> Result<MigrationOutcome> {
    let mut connection = connection::open(&location.database(), Access::Write).map_err(sql)?;
    let transaction = begin(&mut connection)?;
    let from = user_version(&transaction)?;
    require_upgradable(&transaction, chain, from)?;
    let identity = DatasetIdentity {
        lineage_id: None,
        synthetic: false,
        created_at: audit.occurred_at,
        created_by_version: env!("CARGO_PKG_VERSION"),
    };
    let to = apply(transaction, chain, from, &identity, &audit)?;
    Ok(MigrationOutcome { from, to })
}

/// Builds the whole chain in the empty database behind `connection`.
pub(crate) fn initialize_empty(
    connection: &mut Connection,
    identity: &DatasetIdentity<'_>,
    audit: &AuditEntry,
) -> Result<()> {
    let transaction = begin(connection)?;
    apply(transaction, &CHAIN, 0, identity, audit).map(|_| ())
}

/// Builds the registry schema in the empty database behind `connection`.
pub(crate) fn initialize_profile(connection: &mut Connection) -> Result<()> {
    let transaction = begin(connection)?;
    run_steps(&transaction, &PROFILE_CHAIN, 0)?;
    transaction
        .pragma_update(None, "application_id", REGISTRY_APPLICATION_ID)
        .map_err(sql)?;
    transaction
        .pragma_update(None, "user_version", REGISTRY_VERSION)
        .map_err(sql)?;
    transaction.commit().map_err(sql)
}

/// Brings an older registry to [`REGISTRY_VERSION`] inside the caller's
/// transaction. A registry already there is left as it is.
pub(crate) fn upgrade_profile(transaction: &Transaction<'_>) -> Result<()> {
    let from = user_version(transaction)?;
    if i64::from(from) >= REGISTRY_VERSION {
        return Ok(());
    }
    run_steps(transaction, &PROFILE_CHAIN, from)?;
    transaction
        .pragma_update(None, "user_version", REGISTRY_VERSION)
        .map_err(sql)
}

fn run_steps(connection: &Connection, chain: &[Migration], from: u32) -> Result<()> {
    for step in chain.iter().filter(|step| step.version > from) {
        if step.version == DOCUMENTS_VERSION {
            require_one_length_per_content(connection)?;
        }
        connection.execute_batch(&lf(step.sql)).map_err(sql)?;
        fault::reach(&format!("after-step-{}", step.version));
    }
    Ok(())
}

/// A digest names one content, so two lengths under it are damage.
fn require_one_length_per_content(connection: &Connection) -> Result<()> {
    let mut statement = connection
        .prepare("SELECT 1 FROM file GROUP BY sha256 HAVING min(byte_len) <> max(byte_len)")
        .map_err(sql)?;
    if statement.exists([]).map_err(sql)? {
        return Err(BackendError::DatasetDamaged);
    }
    Ok(())
}

fn begin(connection: &mut Connection) -> Result<Transaction<'_>> {
    connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(sql)
}

fn user_version(connection: &Connection) -> Result<u32> {
    connection
        .query_row("PRAGMA user_version", [], |row| row.get(0))
        .map_err(sql)
}

/// Fails closed unless the store is one of ours, behind the chain and, once it
/// has a ledger, built by exactly these migrations.
fn require_upgradable(connection: &Connection, chain: &[Migration], from: u32) -> Result<()> {
    let applied = from as usize;
    if applied > chain.len() {
        return Err(BackendError::SchemaTooNew);
    }
    if applied == chain.len() {
        return Err(BackendError::InvalidValue);
    }
    let application_id: i64 = connection
        .query_row("PRAGMA application_id", [], |row| row.get(0))
        .map_err(sql)?;
    let expected_id = if from < LEDGER_VERSION {
        0
    } else {
        APPLICATION_ID
    };
    if from == 0 || application_id != expected_id {
        return Err(BackendError::DatasetForeign);
    }
    if from >= LEDGER_VERSION && ledger(connection)? != expected_ledger(&chain[..applied]) {
        return Err(BackendError::SchemaChecksumMismatch);
    }
    Ok(())
}

pub(crate) type LedgerRow = (u32, String, String);

pub(crate) fn ledger(connection: &Connection) -> Result<Vec<LedgerRow>> {
    let mut statement = connection
        .prepare("SELECT version, name, sha256 FROM schema_migration ORDER BY version")
        .map_err(sql)?;
    let rows = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))
        .map_err(sql)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql)
}

pub(crate) fn expected_ledger(chain: &[Migration]) -> Vec<LedgerRow> {
    chain
        .iter()
        .map(|step| (step.version, step.name.to_owned(), checksum(step.sql)))
        .collect()
}

fn apply(
    transaction: Transaction<'_>,
    chain: &[Migration],
    from: u32,
    identity: &DatasetIdentity<'_>,
    audit: &AuditEntry,
) -> Result<u32> {
    run_steps(&transaction, chain, from)?;
    record_steps(&transaction, chain, from, identity.created_at)?;
    if from < LEDGER_VERSION {
        record_identity(&transaction, identity)?;
    }
    append_audit(&transaction, audit)?;
    let to = chain.last().map_or(from, |step| step.version);
    transaction
        .pragma_update(None, "user_version", to)
        .map_err(sql)?;
    require_intact_references(&transaction)?;
    fault::reach("before-commit");
    transaction.commit().map_err(sql)?;
    Ok(to)
}

/// A version 1 store has no ledger: its baseline is recorded as adopted, with no
/// time of application.
fn record_steps(
    connection: &Connection,
    chain: &[Migration],
    from: u32,
    now: UtcTimestamp,
) -> Result<()> {
    let recorded = if from < LEDGER_VERSION { 0 } else { from };
    for step in chain.iter().filter(|step| step.version > recorded) {
        let applied_at = (step.version > from).then(|| now.to_rfc3339());
        connection
            .execute(
                "INSERT INTO schema_migration(version, name, sha256, applied_at)
                    VALUES (?1, ?2, ?3, ?4)",
                params![step.version, step.name, checksum(step.sql), applied_at],
            )
            .map_err(sql)?;
    }
    Ok(())
}

fn record_identity(connection: &Connection, identity: &DatasetIdentity<'_>) -> Result<()> {
    connection
        .execute(
            "INSERT INTO dataset_info(id, lineage_id, synthetic, created_at, created_by_version)
                VALUES (1, coalesce(?1, lower(hex(randomblob(16)))), ?2, ?3, ?4)",
            params![
                identity.lineage_id.map(|id| id.to_string()),
                identity.synthetic,
                identity.created_at.to_rfc3339(),
                identity.created_by_version,
            ],
        )
        .map_err(sql)?;
    Ok(())
}

fn require_intact_references(connection: &Connection) -> Result<()> {
    let mut statement = connection
        .prepare("PRAGMA foreign_key_check")
        .map_err(sql)?;
    if statement.exists([]).map_err(sql)? {
        return Err(BackendError::DatasetDamaged);
    }
    Ok(())
}
