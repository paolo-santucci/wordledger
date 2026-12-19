//! The tabular reader and writer of the transfer services, over wl-tabular.
//!
//! Reading yields text cells: what a spreadsheet holds as a number or a date is
//! written back in the separators and the date order the request chose, so the
//! service parses it like a cell typed as text. Every limit and every
//! refusal of an unsafe package is wl-tabular's.

use wl_application::transfer::{ExportCell, ExportKind, ExportTable, Sheet, TabularCodec};
use wl_backend_api::{BackendError, DateOrder, NumberLocale, Result, TabularFormat};
use wl_tabular::xlsx::XlsxCell;
use wl_tabular::{Cell, Column, ColumnKind, Limits, Table, TabularError, csv, json, xlsx};

/// Bytes of the file inspected to find the delimiter of a CSV file.
const SNIFFED_BYTES: usize = 64 * 1024;
const DELIMITERS: &[u8] = b",;\t";

pub(super) struct FileCodec {
    numbers: NumberLocale,
    dates: DateOrder,
}

impl FileCodec {
    /// For a request that reads a file in the chosen locale.
    pub(super) fn reader(numbers: NumberLocale, dates: DateOrder) -> Self {
        Self { numbers, dates }
    }

    /// For a request that only writes: the locale is never consulted.
    pub(super) fn writer() -> Self {
        Self::reader(
            NumberLocale {
                decimal: '.',
                group: None,
            },
            DateOrder::Ymd,
        )
    }

    fn xlsx_text(&self, cell: XlsxCell) -> String {
        match cell {
            XlsxCell::Empty => String::new(),
            XlsxCell::Text { value, .. } => value,
            XlsxCell::Decimal(canonical) => {
                canonical.replace('.', &self.numbers.decimal.to_string())
            }
            XlsxCell::Date(iso) => self.date_text(&iso),
        }
    }

    fn date_text(&self, iso: &str) -> String {
        let mut parts = iso.splitn(3, '-');
        let (Some(year), Some(month), Some(day)) = (parts.next(), parts.next(), parts.next())
        else {
            return iso.to_owned();
        };
        match self.dates {
            DateOrder::Dmy => format!("{day}/{month}/{year}"),
            DateOrder::Mdy => format!("{month}/{day}/{year}"),
            DateOrder::Ymd => format!("{year}/{month}/{day}"),
        }
    }
}

/// The delimiter that appears most in the first line outside quotes; a comma
/// when none does.
fn delimiter_of(bytes: &[u8]) -> u8 {
    let mut counts = [0usize; DELIMITERS.len()];
    let mut quoted = false;
    for byte in bytes.iter().take(SNIFFED_BYTES) {
        match byte {
            b'"' => quoted = !quoted,
            b'\n' if !quoted => break,
            other if !quoted => {
                if let Some(at) = DELIMITERS.iter().position(|d| d == other) {
                    counts[at] += 1;
                }
            }
            _ => {}
        }
    }
    let mut best = 0;
    for at in 1..counts.len() {
        if counts[at] > counts[best] {
            best = at;
        }
    }
    DELIMITERS[best]
}

fn refused_read(error: TabularError) -> BackendError {
    match error {
        TabularError::TooLarge => BackendError::ImportTooLarge,
        TabularError::UnsafeEntry => BackendError::ImportUnsafeEntry,
        TabularError::Encoding => BackendError::ImportEncodingUnsupported,
        TabularError::Malformed | TabularError::ShapeMismatch | TabularError::NotCanonical => {
            BackendError::InvalidValue
        }
    }
}

/// A source that cannot be written within the limits is a defect or a request
/// too large for a file, never a file the caller sent.
fn refused_write(_: TabularError) -> BackendError {
    BackendError::InvalidValue
}

fn column_kind(kind: ExportKind) -> ColumnKind {
    match kind {
        ExportKind::Text => ColumnKind::Text,
        ExportKind::Decimal => ColumnKind::Decimal,
        ExportKind::Date => ColumnKind::Date,
        ExportKind::Money => ColumnKind::Money,
    }
}

fn cell(value: &ExportCell) -> Cell {
    match value {
        ExportCell::Empty => Cell::Empty,
        ExportCell::Text(text) => Cell::Text(text.clone()),
        ExportCell::Decimal(text) => Cell::Decimal(text.clone()),
        ExportCell::Date(text) => Cell::Date(text.clone()),
        ExportCell::Money { amount, currency } => Cell::Money {
            amount: amount.clone(),
            currency: currency.clone(),
        },
    }
}

fn table_of(table: &ExportTable) -> Table {
    Table {
        columns: table
            .columns
            .iter()
            .map(|column| Column::new(column.name.clone(), column_kind(column.kind)))
            .collect(),
        rows: table
            .rows
            .iter()
            .map(|row| row.iter().map(cell).collect())
            .collect(),
    }
}

impl TabularCodec for FileCodec {
    fn read(&self, format: TabularFormat, bytes: &[u8], sheet: Option<&str>) -> Result<Sheet> {
        let limits = Limits::default();
        let mut rows: Vec<Vec<String>> = match format {
            TabularFormat::Csv => {
                let options = csv::ReadOptions {
                    encoding: None,
                    delimiter: delimiter_of(bytes),
                };
                csv::read(bytes, &options, &limits)
                    .map_err(refused_read)?
                    .rows
            }
            TabularFormat::Xlsx => {
                let read = xlsx::read(bytes, &limits).map_err(refused_read)?;
                // Only the first sheet is read: another one cannot be chosen.
                if sheet.is_some() && read.sheet_count > 1 {
                    return Err(BackendError::Unsupported);
                }
                read.rows
                    .into_iter()
                    .map(|row| row.into_iter().map(|cell| self.xlsx_text(cell)).collect())
                    .collect()
            }
            // There is no JSON reader: JSON is an export format.
            TabularFormat::Json => return Err(BackendError::Unsupported),
        };
        if rows.is_empty() {
            return Err(BackendError::InvalidValue);
        }
        let headers = rows.remove(0);
        Ok(Sheet { headers, rows })
    }

    fn write(&self, format: TabularFormat, table: &ExportTable) -> Result<Vec<u8>> {
        let table = table_of(table);
        let limits = Limits::default();
        match format {
            TabularFormat::Csv => csv::write(&table, &limits),
            TabularFormat::Json => json::write(&table, &limits),
            TabularFormat::Xlsx => xlsx::write(&table, &limits).map(|written| written.bytes),
        }
        .map_err(refused_write)
    }
}
