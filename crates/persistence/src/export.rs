//! The readable copies of a snapshot of one archivable schema: every table as
//! JSON and CSV, the schema and the data dictionary. Every exported value is text or null.

use rusqlite::{Connection, Row, types::ValueRef};
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    path::Path,
};
use wl_application::ExportReport;
use wl_backend_api::{BackendError, Result};
use wl_domain::RecordId;

use crate::{
    dictionary::{self, Table},
    error::{self, sql},
    files,
    inspection::number,
    migrations::{
        ArchiveSchema, SUPPORTED_SCHEMA, archive_schema, expected_ledger, ledger,
        schema_fingerprint,
    },
    records, staged,
};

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
