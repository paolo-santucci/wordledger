//! The readable copies of a snapshot of one archivable schema: every table as
//! JSON and CSV, the schema and the data dictionary. Every exported value is text or null.

use rusqlite::{Connection, Row, types::ValueRef};
use serde::{Serialize, de::DeserializeOwned};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};
use wl_application::finance::batch::BatchCodec;
use wl_application::finance::export::ReportCodec;
use wl_application::{CsvRenderer, ExportReport};
use wl_backend_api::{BackendError, NewInvoiceDraft, PaymentBatchItem, Result};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{
    dictionary::{self, Table},
    error::{self, sql},
    files,
    fingerprint::canonical,
    inspection::number,
    migrations::{
        ArchiveSchema, SUPPORTED_SCHEMA, archive_schema, expected_ledger, ledger,
        schema_fingerprint,
    },
    records, staged,
};

/// The JSON this crate writes for the finance use cases: a batch item as stored
/// and a report as exported, both canonical, so equal content is equal text.
#[derive(Debug, Clone, Copy, Default)]
pub struct JsonFinanceCodec;

fn encode<T: Serialize + ?Sized>(value: &T) -> Result<String> {
    let value = serde_json::to_value(value).map_err(|_| BackendError::InvalidValue)?;
    Ok(canonical(value).to_string())
}

/// A stored item that does not read back is damage, never an input error.
fn decode<T: DeserializeOwned>(text: &str) -> Result<T> {
    serde_json::from_str(text).map_err(|_| BackendError::DatasetDamaged)
}

impl BatchCodec for JsonFinanceCodec {
    fn encode_draft(&self, draft: &NewInvoiceDraft) -> Result<String> {
        encode(draft)
    }

    fn decode_draft(&self, text: &str) -> Result<NewInvoiceDraft> {
        decode(text)
    }

    fn encode_payment(&self, item: &PaymentBatchItem) -> Result<String> {
        encode(item)
    }

    fn decode_payment(&self, text: &str) -> Result<PaymentBatchItem> {
        decode(text)
    }
}

impl ReportCodec for JsonFinanceCodec {
    fn report_json<R, E>(
        &self,
        policy: &str,
        generated_at: UtcTimestamp,
        report: &R,
        entries: &[E],
    ) -> Result<String>
    where
        R: Serialize + ?Sized,
        E: Serialize,
    {
        #[derive(Serialize)]
        struct Document<'a, R: ?Sized, E> {
            policy: &'a str,
            generated_at: UtcTimestamp,
            report: &'a R,
            entries: &'a [E],
        }
        encode(&Document {
            policy,
            generated_at,
            report,
            entries,
        })
    }
}

pub(crate) fn export(snapshot: &Path, out_dir: &Path, schema: u32) -> Result<ExportReport> {
    let pinned = archive_schema(schema).ok_or_else(|| unarchivable(schema))?;
    let database = staged::open(snapshot)?;
    require_documented(&database, schema)?;
    require_pinned(&database, schema, &pinned)?;
    for directory in ["schema", "export/json", "export/csv"] {
        files::create_directory(&out_dir.join(directory)).map_err(error::io)?;
    }
    write_file(&out_dir.join("schema/schema.sql"), |output| {
        write_schema(&database, output)
    })?;
    write_file(&out_dir.join("schema/data-dictionary.json"), |output| {
        let document = dictionary::document(&database, schema)?;
        write_json(output, &document)
    })?;
    for table in dictionary::tables_at(schema) {
        write_table(&database, table, schema, out_dir)?;
    }
    let report = report(&database, schema)?;
    staged::close(database)?;
    Ok(report)
}

fn unarchivable(schema: u32) -> BackendError {
    if schema > SUPPORTED_SCHEMA {
        BackendError::SchemaTooNew
    } else {
        BackendError::SchemaUpgradeRequired
    }
}

/// The store is exactly the one its version's migrations build.
fn require_pinned(database: &Connection, schema: u32, pinned: &ArchiveSchema) -> Result<()> {
    if number(database, "PRAGMA user_version")? != i64::from(schema) {
        return Err(BackendError::DatasetDamaged);
    }
    if ledger(database)? != expected_ledger(pinned.chain) {
        return Err(BackendError::SchemaChecksumMismatch);
    }
    if schema_fingerprint(database)? != pinned.fingerprint {
        return Err(BackendError::DatasetDamaged);
    }
    Ok(())
}

/// Fails closed on any table or column the dictionary does not describe, so none
/// can be left out of an export.
fn require_documented(database: &Connection, schema: u32) -> Result<()> {
    let tables = texts(
        database,
        "SELECT name FROM sqlite_schema
            WHERE type = 'table' AND name NOT LIKE 'sqlite~_%' ESCAPE '~' ORDER BY name",
    )?;
    if !tables
        .iter()
        .eq(dictionary::tables_at(schema).map(|table| table.name))
    {
        return Err(BackendError::DatasetDamaged);
    }
    for table in dictionary::tables_at(schema) {
        let columns = texts(
            database,
            &format!(
                "SELECT name FROM pragma_table_info('{}') ORDER BY cid",
                table.name
            ),
        )?;
        if !columns
            .iter()
            .eq(table.columns_at(schema).map(|column| column.name))
        {
            return Err(BackendError::DatasetDamaged);
        }
    }
    Ok(())
}

fn texts(database: &Connection, query: &str) -> Result<Vec<String>> {
    let mut statement = database.prepare(query).map_err(sql)?;
    let rows = statement.query_map([], |row| row.get(0)).map_err(sql)?;
    rows.collect::<rusqlite::Result<_>>().map_err(sql)
}

/// A new owner-only file.
fn write_file(path: &Path, fill: impl FnOnce(&mut BufWriter<File>) -> Result<()>) -> Result<()> {
    let mut output = BufWriter::new(files::claim(path)?);
    fill(&mut output)?;
    output.flush().map_err(error::io)
}

fn write_json(output: &mut impl Write, value: &(impl serde::Serialize + ?Sized)) -> Result<()> {
    serde_json::to_writer(output, value).map_err(|cause| error::io(cause.into()))
}

fn write_text(output: &mut impl Write, text: &str) -> Result<()> {
    output.write_all(text.as_bytes()).map_err(error::io)
}

fn write_schema(database: &Connection, output: &mut impl Write) -> Result<()> {
    let statements = texts(
        database,
        "SELECT sql FROM sqlite_schema
            WHERE sql IS NOT NULL AND name NOT LIKE 'sqlite~_%' ESCAPE '~' ORDER BY type, name",
    )?;
    for statement in statements {
        write_text(output, &statement.replace("\r\n", "\n"))?;
        write_text(output, ";\n")?;
    }
    Ok(())
}

/// Writes both forms of a table in one pass over its rows, in primary key order.
fn write_table(database: &Connection, table: &Table, schema: u32, out_dir: &Path) -> Result<()> {
    let json = out_dir.join(format!("export/json/{}.json", table.name));
    let csv = out_dir.join(format!("export/csv/{}.csv", table.name));
    write_file(&json, |json| {
        write_file(&csv, |csv| write_rows(database, table, schema, json, csv))
    })
}

fn write_rows(
    database: &Connection,
    table: &Table,
    schema: u32,
    json: &mut impl Write,
    csv: &mut impl Write,
) -> Result<()> {
    let names: Vec<&str> = table.columns_at(schema).map(|column| column.name).collect();
    let mut csv = csv::WriterBuilder::new()
        .terminator(csv::Terminator::CRLF)
        .from_writer(csv);
    csv.write_record(&names).map_err(csv_failure)?;
    write_text(json, "{\"table\":")?;
    write_json(json, table.name)?;
    write_text(json, ",\"columns\":")?;
    write_json(json, &names)?;
    write_text(json, ",\"rows\":[")?;

    let mut statement = database
        .prepare(&select(database, table.name, &names)?)
        .map_err(sql)?;
    let mut rows = statement.query([]).map_err(sql)?;
    let mut separator = "";
    while let Some(row) = rows.next().map_err(sql)? {
        let values = text_values(row, names.len())?;
        write_text(json, separator)?;
        write_json_row(json, &names, &values)?;
        csv.write_record(values.iter().map(|value| value.as_deref().unwrap_or("")))
            .map_err(csv_failure)?;
        separator = ",";
    }
    write_text(json, "]}\n")?;
    csv.flush().map_err(error::io)
}

/// The names are the dictionary's constants, never text from the database.
fn select(database: &Connection, table: &str, columns: &[&str]) -> Result<String> {
    let key = texts(
        database,
        &format!("SELECT name FROM pragma_table_info('{table}') WHERE pk > 0 ORDER BY pk"),
    )?;
    Ok(format!(
        "SELECT {} FROM {table} ORDER BY {}",
        columns.join(","),
        key.join(",")
    ))
}

fn text_values(row: &Row<'_>, columns: usize) -> Result<Vec<Option<String>>> {
    (0..columns)
        .map(|index| match row.get_ref(index).map_err(sql)? {
            ValueRef::Null => Ok(None),
            ValueRef::Integer(number) => Ok(Some(number.to_string())),
            ValueRef::Text(bytes) => std::str::from_utf8(bytes)
                .map(|text| Some(text.to_owned()))
                .map_err(|_| BackendError::DatasetDamaged),
            ValueRef::Real(_) | ValueRef::Blob(_) => Err(BackendError::DatasetDamaged),
        })
        .collect()
}

/// Keeps the column order, which a map would not.
fn write_json_row(
    output: &mut impl Write,
    names: &[&str],
    values: &[Option<String>],
) -> Result<()> {
    let mut separator = "{";
    for (name, value) in names.iter().zip(values) {
        write_text(output, separator)?;
        write_json(output, name)?;
        write_text(output, ":")?;
        write_json(output, value)?;
        separator = ",";
    }
    write_text(output, "}")
}

/// The CSV of the financial reports.
#[derive(Debug, Clone, Copy, Default)]
pub struct Rfc4180Renderer;

impl CsvRenderer for Rfc4180Renderer {
    fn render_csv(&self, rows: &[Vec<String>]) -> Result<String> {
        wl_tabular::csv::render_rows(rows, &wl_tabular::Limits::default())
            .map_err(|_| error::io(io::ErrorKind::InvalidData.into()))
    }
}

fn csv_failure(cause: csv::Error) -> BackendError {
    match cause.into_kind() {
        csv::ErrorKind::Io(cause) => error::io(cause),
        _ => error::io(io::ErrorKind::InvalidData.into()),
    }
}

fn report(database: &Connection, schema: u32) -> Result<ExportReport> {
    let (lineage, synthetic): (String, bool) = database
        .query_row(
            "SELECT lineage_id, synthetic FROM dataset_info WHERE id=1",
            [],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .map_err(sql)?;
    Ok(ExportReport {
        summary: records::summary_at(database, schema)?,
        lineage_id: RecordId::parse(&lineage).map_err(|_| BackendError::DatasetDamaged)?,
        synthetic,
    })
}

#[cfg(test)]
mod tests {
    use wl_application::CsvRenderer;
    use wl_application::finance::batch::BatchCodec;
    use wl_application::finance::export::ReportCodec;
    use wl_backend_api::{
        AllocationInput, BackendError, CashAmounts, ClientId, DocumentTarget, InvoiceId, JobId,
        NewCashMovementDraft, NewInvoiceDraft, PaymentBatchItem, PaymentId,
    };
    use wl_domain::{CivilDate, RecordId, UtcTimestamp};

    use super::{JsonFinanceCodec, Rfc4180Renderer};

    #[test]
    fn fr_batch_a_stored_item_decodes_to_what_was_encoded() {
        let id = RecordId::from_bytes([7; 16]);
        let draft = NewInvoiceDraft {
            client: ClientId(id),
            currency: "EUR".to_owned(),
            jobs: vec![JobId(id)],
            components: Vec::new(),
            notes: None,
            due_on: None,
        };
        let existing = PaymentBatchItem::Existing {
            payment: PaymentId(id),
            allocations: vec![AllocationInput {
                document: DocumentTarget::Invoice(InvoiceId(id)),
                document_amount: "1.50".to_owned(),
                cash_amount: None,
                effective_on: Some(CivilDate::parse("2027-01-10").unwrap()),
            }],
        };
        let new = PaymentBatchItem::New {
            movement: Box::new(NewCashMovementDraft {
                client: ClientId(id),
                currency: "EUR".to_owned(),
                date: CivilDate::parse("2027-01-10").unwrap(),
                amounts: Some(CashAmounts::NetOnly("95".to_owned())),
                rate: None,
                fee: None,
                method: None,
                reference: Some("=1".to_owned()),
                allocations: Vec::new(),
            }),
        };
        let codec = JsonFinanceCodec;

        let stored = codec.encode_draft(&draft).unwrap();
        assert_eq!(codec.decode_draft(&stored).unwrap(), draft);
        for item in [existing, new] {
            let stored = codec.encode_payment(&item).unwrap();
            assert_eq!(codec.decode_payment(&stored).unwrap(), item);
        }
        assert_eq!(
            codec.decode_payment("{}").unwrap_err(),
            BackendError::DatasetDamaged
        );
    }

    #[test]
    fn oq_50_a_json_report_is_canonical_and_never_alters_stored_text() {
        let at = UtcTimestamp::parse_rfc3339("2027-01-10T10:00:00.000Z").unwrap();

        let text = JsonFinanceCodec
            .report_json("fin-alloc/1", at, &"=A1", &[1, 2])
            .unwrap();

        assert_eq!(
            text,
            "{\"entries\":[1,2],\"generated_at\":\"2027-01-10T10:00:00.000Z\",\
             \"policy\":\"fin-alloc/1\",\"report\":\"=A1\"}"
        );
    }

    /// SP-spec M4 OQ-50: RFC 4180 quoting and CRLF rows. Formulas are
    /// neutralised by wl-tabular (TASK-57): numeric columns stay as is.
    #[test]
    fn report_rows_are_rendered_as_rfc_4180_csv() {
        let rows = [
            vec!["name".to_owned(), "amount".to_owned()],
            vec!["a,b \"c\"".to_owned(), "-1.50".to_owned()],
            vec!["two\nlines".to_owned(), String::new()],
        ];

        let text = Rfc4180Renderer.render_csv(&rows).unwrap();

        assert_eq!(
            text,
            "name,amount\r\n\"a,b \"\"c\"\"\",-1.50\r\n\"two\nlines\",\r\n"
        );
    }

    /// FR-OTHER-04: a text column can no longer smuggle a formula.
    #[test]
    fn fr_other_04_report_csv_neutralises_formulas_in_text_columns() {
        let rows = [
            vec!["name".to_owned(), "amount".to_owned()],
            vec!["=HYPERLINK(\"x\")".to_owned(), "-1.50".to_owned()],
            vec!["-12.50".to_owned(), "=1+1".to_owned()],
        ];

        let text = Rfc4180Renderer.render_csv(&rows).unwrap();

        assert_eq!(
            text,
            "name,amount\r\n\"'=HYPERLINK(\"\"x\"\")\",'-1.50\r\n'-12.50,'=1+1\r\n"
        );
    }
}
