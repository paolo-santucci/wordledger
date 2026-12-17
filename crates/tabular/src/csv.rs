//! Bounded RFC 4180 reading and writing: UTF-8 with BOM, CRLF, canonical
//! decimals, ISO dates and the currency in its own column.

use crate::{
    Cell, ColumnKind, Table,
    encoding::{self, Encoding, UndefinedByte},
    limits::{Limits, TabularError},
    neutralise,
};

const UTF8_BOM: &str = "\u{feff}";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReadOptions {
    /// `None` detects from the BOM (UTF-8 otherwise).
    pub encoding: Option<Encoding>,
    pub delimiter: u8,
}

impl Default for ReadOptions {
    fn default() -> Self {
        Self {
            encoding: None,
            delimiter: b',',
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CsvRead {
    pub rows: Vec<Vec<String>>,
    pub flags: Vec<UndefinedByte>,
}

/// Decodes and parses; every row, column and cell is bounded. Quoted cells are
/// returned as read: reading never un-neutralises.
pub fn read(bytes: &[u8], options: &ReadOptions, limits: &Limits) -> Result<CsvRead, TabularError> {
    limits.check_bytes(bytes.len())?;
    let decoded = encoding::decode(bytes, options.encoding)?;
    let mut reader = ::csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .delimiter(options.delimiter)
        .from_reader(decoded.text.as_bytes());
    let mut rows = Vec::new();
    for record in reader.records() {
        let record = record.map_err(|_| TabularError::Malformed)?;
        limits.check_rows(rows.len() + 1)?;
        limits.check_columns(record.len())?;
        record
            .iter()
            .try_for_each(|cell| limits.check_cell(cell.len()))?;
        rows.push(record.iter().map(str::to_owned).collect());
    }
    Ok(CsvRead {
        rows,
        flags: decoded.flags,
    })
}

/// Writes UTF-8 with BOM and CRLF. Text is neutralised; numeric, date and
/// money cells are emitted unprefixed only when canonical.
pub fn write(table: &Table, limits: &Limits) -> Result<Vec<u8>, TabularError> {
    table.check(limits)?;
    let mut records = vec![header(table)];
    records.extend(table.rows.iter().map(|row| record(row)));
    let text = serialise(&records, limits)?;
    Ok(format!("{UTF8_BOM}{text}").into_bytes())
}

/// Renders untyped rows (a header row, then data) as CSV without BOM. A column
/// is numeric when every data cell is empty or canonical and one is non-empty;
/// any other column is text.
pub fn render_rows(rows: &[Vec<String>], limits: &Limits) -> Result<String, TabularError> {
    let width = rows.iter().map(Vec::len).max().unwrap_or(0);
    let numeric: Vec<bool> = (0..width)
        .map(|column| is_numeric_column(rows, column))
        .collect();
    let records: Vec<Vec<String>> = rows
        .iter()
        .enumerate()
        .map(|(index, row)| {
            row.iter()
                .enumerate()
                .map(|(column, cell)| {
                    let numeric_cell = index > 0 && numeric[column];
                    let safe = if numeric_cell {
                        neutralise::numeric(cell)
                    } else {
                        neutralise::text(cell)
                    };
                    safe.into_owned()
                })
                .collect()
        })
        .collect();
    limits.check_rows(records.len())?;
    limits.check_columns(width)?;
    serialise(&records, limits)
}

fn is_numeric_column(rows: &[Vec<String>], column: usize) -> bool {
    let cells = rows
        .iter()
        .skip(1)
        .filter_map(|row| row.get(column))
        .filter(|cell| !cell.is_empty());
    let mut any = false;
    for cell in cells {
        if !neutralise::is_canonical_decimal(cell) {
            return false;
        }
        any = true;
    }
    any
}

fn header(table: &Table) -> Vec<String> {
    let mut names = Vec::with_capacity(table.columns.len());
    for column in &table.columns {
        names.push(neutralise::text(&column.name).into_owned());
        if column.kind == ColumnKind::Money {
            names.push(neutralise::text(&format!("{}_currency", column.name)).into_owned());
        }
    }
    names
}

fn record(row: &[Cell]) -> Vec<String> {
    let mut fields = Vec::with_capacity(row.len());
    for cell in row {
        match cell {
            Cell::Empty => fields.push(String::new()),
            Cell::Text(value) => fields.push(neutralise::text(value).into_owned()),
            Cell::Decimal(value) => fields.push(neutralise::numeric(value).into_owned()),
            Cell::Date(value) => fields.push(neutralise::date(value).into_owned()),
            Cell::Money { amount, currency } => {
                fields.push(neutralise::numeric(amount).into_owned());
                fields.push(neutralise::text(currency).into_owned());
            }
        }
    }
    fields
}

/// Money columns expand to two fields, so an empty money cell needs both.
fn serialise(records: &[Vec<String>], limits: &Limits) -> Result<String, TabularError> {
    let mut writer = ::csv::WriterBuilder::new()
        .terminator(::csv::Terminator::CRLF)
        .flexible(true)
        .from_writer(Vec::new());
    for fields in records {
        fields
            .iter()
            .try_for_each(|cell| limits.check_cell(cell.len()))?;
        writer
            .write_record(fields)
            .map_err(|_| TabularError::Malformed)?;
    }
    let bytes = writer.into_inner().map_err(|_| TabularError::Malformed)?;
    limits.check_bytes(bytes.len())?;
    String::from_utf8(bytes).map_err(|_| TabularError::Encoding)
}
