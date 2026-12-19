//! What every table and column of the business schema means, in Italian and
//! English. Types and nullability are read from the database itself.

use rusqlite::Connection;
use serde::Serialize;
use wl_backend_api::Result;

use crate::error::sql;

mod core;
mod crm;
mod documents;
mod finance;
mod m6;
mod pricing;
mod quotes;
mod snapshot;
mod work;

#[derive(Debug, Clone, Copy, Serialize)]
pub(crate) struct Meaning {
    it: &'static str,
    en: &'static str,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Column {
    pub(crate) name: &'static str,
    /// The first schema that has it.
    since: u32,
    unit: Option<&'static str>,
    meaning: Meaning,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Table {
    pub(crate) name: &'static str,
    /// The first schema that has it.
    since: u32,
    meaning: Meaning,
    columns: &'static [Column],
}

impl Table {
    /// The columns a store of `schema` has, in schema order.
    pub(crate) fn columns_at(&self, schema: u32) -> impl Iterator<Item = &'static Column> {
        let columns: &'static [Column] = self.columns;
        columns.iter().filter(move |column| column.since <= schema)
    }
}

/// Whether a store of `schema` has the column written `table.column`.
pub(crate) fn has_column(schema: u32, qualified: &str) -> bool {
    tables_at(schema).any(|table| {
        let column = qualified
            .strip_prefix(table.name)
            .and_then(|rest| rest.strip_prefix('.'));
        column.is_some_and(|name| table.columns_at(schema).any(|column| column.name == name))
    })
}

/// The tables a store of `schema` has, in name order.
pub(crate) fn tables_at(schema: u32) -> impl Iterator<Item = &'static Table> {
    let tables: &'static [Table] = &TABLES;
    tables.iter().filter(move |table| table.since <= schema)
}

/// `since` is the first schema that has the table.
const fn table(
    since: u32,
    name: &'static str,
    it: &'static str,
    en: &'static str,
    columns: &'static [Column],
) -> Table {
    Table {
        name,
        since,
        meaning: Meaning { it, en },
        columns,
    }
}

/// `since` is the first schema that has the column.
const fn column(
    since: u32,
    name: &'static str,
    unit: Option<&'static str>,
    it: &'static str,
    en: &'static str,
) -> Column {
    Column {
        name,
        since,
        unit,
        meaning: Meaning { it, en },
    }
}

/// In name order, each with its columns in schema order.
const TABLES: [Table; 87] = [
    m6::ACT_PROPOSAL,
    m6::ACT_PROPOSAL_TARGET,
    core::ALLOCATION,
    core::AUDIT_EVENT,
    documents::BLOB,
    core::BUSINESS_SETTING,
    m6::CAL_REMINDER,
    crm::CLIENT,
    crm::CLIENT_CATEGORY,
    crm::CLIENT_HISTORY,
    core::CODE_ALLOCATION,
    core::CODE_SERIES,
    crm::CONTACT,
    core::DATASET_INFO,
    core::DEMO,
    documents::DOC_FACTS,
    documents::DOC_ISSUE_JOURNAL,
    documents::DOC_ISSUER,
    documents::DOC_RENDITION,
    core::FILE,
    finance::FIN_BANK_FEE,
    finance::FIN_BATCH_ITEM,
    finance::FIN_BATCH_RUN,
    finance::FIN_CASH_REVERSAL,
    finance::FIN_COMPONENT,
    finance::FIN_CREDIT_NOTE,
    finance::FIN_CREDIT_NOTE_LINE,
    finance::FIN_DOCUMENT_NUMBER,
    finance::FIN_EXCHANGE_RATE,
    finance::FIN_INVOICE,
    finance::FIN_INVOICE_LINE,
    finance::FIN_JOB_BILLING,
    finance::FIN_NUMBERING_COUNTER,
    finance::FIN_NUMBERING_SEQUENCE,
    finance::FIN_PAYMENT,
    finance::FIN_RATE_SNAPSHOT,
    finance::FIN_REFUND,
    finance::FIN_REVERSAL,
    finance::FIN_SETTLEMENT,
    finance::FIN_SETTLEMENT_LEG,
    finance::FIN_SHARE_ADJUSTMENT,
    documents::FS_ENTRY,
    documents::FS_ENTRY_VERSION,
    documents::FS_FOLDER_TEMPLATE,
    documents::FS_INCIDENT,
    documents::FS_OPERATION,
    documents::FS_OPERATION_STEP,
    documents::FS_RECORD_FOLDER,
    core::IDEMPOTENCY_RECORD,
    m6::IMP_ROW,
    m6::IMP_RUN,
    core::INVOICE,
    core::INVOICE_LINE,
    work::JOB,
    work::JOB_MEMBERSHIP_CHANGE,
    work::JOB_SPECIAL_STATUS,
    m6::KB_ARTICLE,
    m6::KB_ATTACHMENT,
    m6::MIG_ID_MAP,
    m6::MIG_PAYLOAD,
    m6::MIG_RUN,
    m6::MIG_SIGNOFF,
    m6::MIG_SKIPPED,
    m6::MIG_SOURCE_FILE,
    crm::PARTY_CHANNEL,
    core::PAYMENT,
    pricing::PRICE,
    work::PROJECT,
    work::PROJECT_SPECIAL_STATUS,
    quotes::QUOTE,
    quotes::QUOTE_ITEM,
    core::SCHEMA_MIGRATION,
    pricing::SERVICE,
    pricing::SERVICE_GROUP,
    work::SPECIAL_STATUS,
    m6::TIME_ENTRY,
    m6::TIME_ENTRY_CORRECTION,
    m6::TIME_INTERVAL,
    m6::TIME_SESSION,
    documents::TPL_DEFAULT,
    documents::TPL_LEGACY_SOURCE,
    documents::TPL_TEMPLATE,
    documents::TPL_VERSION,
    documents::TPL_VERSION_FILE,
    m6::UI_SAVED_VIEW,
    pricing::UNIT,
    pricing::UNIT_RATIO,
];

#[derive(Serialize)]
pub(crate) struct Document {
    tables: Vec<TableEntry>,
}

#[derive(Serialize)]
struct TableEntry {
    name: &'static str,
    meaning: Meaning,
    columns: Vec<ColumnEntry>,
}

#[derive(Serialize)]
struct ColumnEntry {
    name: &'static str,
    #[serde(rename = "type")]
    declared_type: String,
    nullable: bool,
    unit: Option<&'static str>,
    meaning: Meaning,
}

/// The data dictionary of `database`, whose columns the caller has matched with
/// those of `schema`.
pub(crate) fn document(database: &Connection, schema: u32) -> Result<Document> {
    let tables = tables_at(schema).map(|table| entry(database, table, schema));
    Ok(Document {
        tables: tables.collect::<Result<_>>()?,
    })
}

fn entry(database: &Connection, table: &Table, schema: u32) -> Result<TableEntry> {
    // A primary key of a STRICT table refuses NULL without saying so here.
    let mut statement = database
        .prepare(
            "SELECT type, \"notnull\" = 0 AND pk = 0 FROM pragma_table_info(?1) WHERE name = ?2",
        )
        .map_err(sql)?;
    let columns = table.columns_at(schema).map(|column| {
        statement
            .query_row([table.name, column.name], |row| {
                Ok(ColumnEntry {
                    name: column.name,
                    declared_type: row.get(0)?,
                    nullable: row.get(1)?,
                    unit: column.unit,
                    meaning: column.meaning,
                })
            })
            .map_err(sql)
    });
    Ok(TableEntry {
        name: table.name,
        meaning: table.meaning,
        columns: columns.collect::<Result<_>>()?,
    })
}
