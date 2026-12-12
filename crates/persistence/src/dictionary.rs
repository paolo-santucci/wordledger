//! What every table and column of the business schema means, in Italian and
//! English. Types and nullability are read from the database itself.

use rusqlite::Connection;
use serde::Serialize;
use wl_application::OLDEST_ARCHIVE_SCHEMA;
use wl_backend_api::Result;

use crate::error::sql;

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

/// The tables a store of `schema` has, in name order.
pub(crate) fn tables_at(schema: u32) -> impl Iterator<Item = &'static Table> {
    let tables: &'static [Table] = &TABLES;
    tables.iter().filter(move |table| table.since <= schema)
}

const fn table(
    name: &'static str,
    it: &'static str,
    en: &'static str,
    columns: &'static [Column],
) -> Table {
    Table {
        name,
        since: OLDEST_ARCHIVE_SCHEMA,
        meaning: Meaning { it, en },
        columns,
    }
}

const fn column(
    name: &'static str,
    unit: Option<&'static str>,
    it: &'static str,
    en: &'static str,
) -> Column {
    Column {
        name,
        since: OLDEST_ARCHIVE_SCHEMA,
        unit,
        meaning: Meaning { it, en },
    }
}

/// In name order, each with its columns in schema order.
const TABLES: [Table; 13] = [
    table(
        "allocation",
        "Quote di incasso attribuite alle fatture",
        "Payment amounts allocated to invoices",
        &[
            column("id", None, "Identificativo del record", "Record identifier"),
            column("payment_id", None, "Incasso ripartito", "Allocated payment"),
            column("invoice_id", None, "Fattura saldata", "Settled invoice"),
            column(
                "currency",
                None,
                "Codice della valuta dell'incasso",
                "Payment currency code",
            ),
            column(
                "amount_minor",
                Some("minor currency units"),
                "Importo nella valuta dell'incasso",
                "Amount in the payment currency",
            ),
            column(
                "base_amount_minor",
                Some("minor currency units"),
                "Importo nella valuta di riferimento della fattura",
                "Amount in the base currency of the invoice",
            ),
            column(
                "created_at",
                Some("RFC 3339 UTC"),
                "Data e ora di creazione",
                "Creation date and time",
            ),
        ],
    ),
    table(
        "audit_event",
        "Registro delle operazioni",
        "Log of operations",
        &[
            column("seq", None, "Numero progressivo", "Sequence number"),
            column(
                "occurred_at",
                Some("RFC 3339 UTC"),
                "Data e ora dell'operazione",
                "Date and time of the operation",
            ),
            column(
                "actor",
                None,
                "Interfaccia che ha eseguito l'operazione",
                "Interface that performed the operation",
            ),
            column(
                "category",
                None,
                "Operazione sui dati di lavoro o di manutenzione",
                "Business or maintenance operation",
            ),
            column("action", None, "Operazione eseguita", "Operation performed"),
            column(
                "subject_kind",
                None,
                "Tipo dell'oggetto interessato",
                "Kind of the affected object",
            ),
            column(
                "subject_id",
                None,
                "Identificativo dell'oggetto interessato",
                "Identifier of the affected object",
            ),
            column(
                "outcome",
                None,
                "Esito dell'operazione",
                "Outcome of the operation",
            ),
            column("detail_code", None, "Codice di dettaglio", "Detail code"),
        ],
    ),
    table(
        "client",
        "Clienti",
        "Clients",
        &[
            column("id", None, "Identificativo del record", "Record identifier"),
            column(
                "code",
                None,
                "Codice leggibile assegnato",
                "Assigned human-readable code",
            ),
            column("display_name", None, "Nome visualizzato", "Display name"),
            column(
                "default_currency",
                None,
                "Codice della valuta predefinita",
                "Default currency code",
            ),
            column(
                "created_at",
                Some("RFC 3339 UTC"),
                "Data e ora di creazione",
                "Creation date and time",
            ),
            column(
                "revision",
                None,
                "Revisione per il controllo delle modifiche concorrenti",
                "Revision used to detect concurrent changes",
            ),
        ],
    ),
    table(
        "code_allocation",
        "Codici già assegnati, mai riutilizzati",
        "Codes already assigned, never reused",
        &[
            column(
                "code",
                None,
                "Codice leggibile assegnato",
                "Assigned human-readable code",
            ),
            column("series", None, "Serie del codice", "Code series"),
            column(
                "allocated_at",
                Some("RFC 3339 UTC"),
                "Data e ora di assegnazione",
                "Date and time of assignment",
            ),
            column(
                "audit_seq",
                None,
                "Riga del registro dell'assegnazione",
                "Log entry of the assignment",
            ),
        ],
    ),
    table(
        "code_series",
        "Serie di numerazione dei codici",
        "Numbering series of the codes",
        &[
            column("series", None, "Nome della serie", "Series name"),
            column("prefix", None, "Prefisso dei codici", "Code prefix"),
            column(
                "next_value",
                None,
                "Prossimo numero da assegnare",
                "Next number to assign",
            ),
        ],
    ),
    table(
        "dataset_info",
        "Identità di questo archivio dati",
        "Identity of this dataset",
        &[
            column(
                "id",
                None,
                "Identificativo della riga unica",
                "Identifier of the single row",
            ),
            column(
                "lineage_id",
                None,
                "Identificativo della discendenza dei dati",
                "Identifier of the data lineage",
            ),
            column(
                "synthetic",
                None,
                "1 se i dati sono sintetici, altrimenti 0",
                "1 when the data is synthetic, otherwise 0",
            ),
            column(
                "created_at",
                Some("RFC 3339 UTC"),
                "Data e ora di creazione",
                "Creation date and time",
            ),
            column(
                "created_by_version",
                None,
                "Versione dell'applicazione che lo ha creato",
                "Application version that created it",
            ),
        ],
    ),
    table(
        "demo",
        "Contatore dimostrativo",
        "Demonstration counter",
        &[
            column(
                "id",
                None,
                "Identificativo della riga unica",
                "Identifier of the single row",
            ),
            column("value", None, "Valore del contatore", "Counter value"),
            column(
                "revision",
                None,
                "Revisione per il controllo delle modifiche concorrenti",
                "Revision used to detect concurrent changes",
            ),
        ],
    ),
    table(
        "file",
        "File gestiti",
        "Managed files",
        &[
            column("id", None, "Identificativo del record", "Record identifier"),
            column(
                "sha256",
                None,
                "Impronta SHA-256 del contenuto",
                "SHA-256 digest of the content",
            ),
            column(
                "byte_len",
                Some("bytes"),
                "Dimensione del contenuto",
                "Content size",
            ),
            column("media_type", None, "Tipo di contenuto", "Media type"),
            column(
                "original_name",
                None,
                "Nome originale del file",
                "Original file name",
            ),
            column(
                "owner_kind",
                None,
                "Tipo del record a cui è allegato",
                "Kind of the record it is attached to",
            ),
            column(
                "owner_id",
                None,
                "Identificativo del record a cui è allegato",
                "Identifier of the record it is attached to",
            ),
            column(
                "created_at",
                Some("RFC 3339 UTC"),
                "Data e ora di creazione",
                "Creation date and time",
            ),
        ],
    ),
    table(
        "invoice",
        "Fatture",
        "Invoices",
        &[
            column("id", None, "Identificativo del record", "Record identifier"),
            column(
                "code",
                None,
                "Codice leggibile assegnato",
                "Assigned human-readable code",
            ),
            column("client_id", None, "Cliente intestatario", "Billed client"),
            column("status", None, "Codice dello stato", "Status code"),
            column(
                "currency",
                None,
                "Codice della valuta della fattura",
                "Invoice currency code",
            ),
            column(
                "issue_date",
                Some("YYYY-MM-DD"),
                "Data di emissione",
                "Issue date",
            ),
            column(
                "total_minor",
                Some("minor currency units"),
                "Totale nella valuta della fattura",
                "Total in the invoice currency",
            ),
            column(
                "base_currency",
                None,
                "Codice della valuta di riferimento",
                "Base currency code",
            ),
            column(
                "base_total_minor",
                Some("minor currency units"),
                "Totale nella valuta di riferimento",
                "Total in the base currency",
            ),
            column(
                "fx_rate",
                Some("base currency per invoice currency"),
                "Tasso di cambio; assente se le due valute coincidono",
                "Exchange rate; absent when both currencies are the same",
            ),
            column(
                "created_at",
                Some("RFC 3339 UTC"),
                "Data e ora di creazione",
                "Creation date and time",
            ),
            column(
                "revision",
                None,
                "Revisione per il controllo delle modifiche concorrenti",
                "Revision used to detect concurrent changes",
            ),
        ],
    ),
    table(
        "invoice_line",
        "Righe delle fatture",
        "Invoice lines",
        &[
            column("id", None, "Identificativo del record", "Record identifier"),
            column(
                "invoice_id",
                None,
                "Fattura di appartenenza",
                "Owning invoice",
            ),
            column("line_no", None, "Numero di riga", "Line number"),
            column("job_id", None, "Lavoro fatturato", "Billed job"),
            column("description", None, "Descrizione", "Description"),
            column("quantity", Some("decimal"), "Quantità", "Quantity"),
            column(
                "unit_price_minor",
                Some("minor currency units"),
                "Prezzo unitario nella valuta della fattura",
                "Unit price in the invoice currency",
            ),
            column(
                "amount_minor",
                Some("minor currency units"),
                "Importo della riga nella valuta della fattura",
                "Line amount in the invoice currency",
            ),
        ],
    ),
    table(
        "job",
        "Lavori",
        "Jobs",
        &[
            column("id", None, "Identificativo del record", "Record identifier"),
            column(
                "code",
                None,
                "Codice leggibile assegnato",
                "Assigned human-readable code",
            ),
            column(
                "client_id",
                None,
                "Cliente committente",
                "Commissioning client",
            ),
            column("title", None, "Titolo", "Title"),
            column("status", None, "Codice dello stato", "Status code"),
            column(
                "currency",
                None,
                "Codice della valuta del lavoro",
                "Job currency code",
            ),
            column("quantity", Some("decimal"), "Quantità", "Quantity"),
            column(
                "unit_price_minor",
                Some("minor currency units"),
                "Prezzo unitario nella valuta del lavoro",
                "Unit price in the job currency",
            ),
            column(
                "amount_minor",
                Some("minor currency units"),
                "Importo nella valuta del lavoro",
                "Amount in the job currency",
            ),
            column(
                "created_at",
                Some("RFC 3339 UTC"),
                "Data e ora di creazione",
                "Creation date and time",
            ),
            column(
                "revision",
                None,
                "Revisione per il controllo delle modifiche concorrenti",
                "Revision used to detect concurrent changes",
            ),
        ],
    ),
    table(
        "payment",
        "Incassi",
        "Payments",
        &[
            column("id", None, "Identificativo del record", "Record identifier"),
            column(
                "code",
                None,
                "Codice leggibile assegnato",
                "Assigned human-readable code",
            ),
            column("client_id", None, "Cliente che ha pagato", "Paying client"),
            column(
                "currency",
                None,
                "Codice della valuta dell'incasso",
                "Payment currency code",
            ),
            column(
                "amount_minor",
                Some("minor currency units"),
                "Importo incassato",
                "Amount received",
            ),
            column(
                "received_on",
                Some("YYYY-MM-DD"),
                "Data di incasso",
                "Date received",
            ),
            column(
                "fee_kind",
                None,
                "Codice del tipo di commissione",
                "Fee kind code",
            ),
            column(
                "fee_minor",
                Some("minor currency units"),
                "Commissione nella valuta dell'incasso",
                "Fee in the payment currency",
            ),
            column(
                "created_at",
                Some("RFC 3339 UTC"),
                "Data e ora di creazione",
                "Creation date and time",
            ),
            column(
                "revision",
                None,
                "Revisione per il controllo delle modifiche concorrenti",
                "Revision used to detect concurrent changes",
            ),
        ],
    ),
    table(
        "schema_migration",
        "Versioni applicate allo schema",
        "Applied schema versions",
        &[
            column("version", None, "Numero di versione", "Version number"),
            column("name", None, "Nome della migrazione", "Migration name"),
            column(
                "sha256",
                None,
                "Impronta SHA-256 della migrazione",
                "SHA-256 digest of the migration",
            ),
            column(
                "applied_at",
                Some("RFC 3339 UTC"),
                "Data e ora di applicazione; assente per la base adottata",
                "Date and time applied; absent for an adopted baseline",
            ),
        ],
    ),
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
