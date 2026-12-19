//! Bounded one-sheet XLSX reading and writing (OOXML over `zip` and
//! `quick-xml` only, AD-46).
//!
//! The writer emits text as inline strings (never formulas); text a
//! spreadsheet would execute carries the `quotePrefix` style, which is how
//! the reader hands it back. Numbers with at most 15 significant digits are
//! numeric cells, longer ones are text and listed in the report.
//!
//! The reader bounds everything by counting the bytes it decompresses, never
//! by the sizes a header claims: entry count, total expansion, per-entry
//! compression ratio, shared strings, rows, columns and cell size. External
//! links, macros, path traversal and DTDs are refused as `UnsafeEntry`
//! before or while a part is read. Formulas are never evaluated; a formula
//! cell yields its cached value.

mod calendar;
mod escape;
mod number;
mod package;
mod read;
mod write;

use crate::limits::Limits;

pub use crate::limits::TabularError;

/// The spreadsheet row ceiling (2^20).
pub(crate) const SHEET_MAX_ROWS: usize = 1_048_576;

/// What the reader accepts of the container itself. The defaults are the
/// product limits; tests lower them to reach a boundary cheaply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct XlsxLimits {
    /// ZIP entries in the archive.
    pub max_entries: usize,
    /// Bytes decompressed across all entries.
    pub max_expanded: u64,
    /// Decompressed bytes per compressed byte, per entry.
    pub max_ratio: u64,
    /// Decompressed size of the shared strings part.
    pub max_shared_strings: u64,
}

impl Default for XlsxLimits {
    fn default() -> Self {
        Self {
            max_entries: 1_000,
            max_expanded: 512 * 1024 * 1024,
            max_ratio: 100,
            max_shared_strings: 64 * 1024 * 1024,
        }
    }
}

/// One value read from the sheet. Decimals are canonical text; dates are ISO
/// `YYYY-MM-DD`; there are no floating-point numbers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XlsxCell {
    Empty,
    /// `quote_prefix` is set when the cell carried the `quotePrefix` style.
    Text {
        value: String,
        quote_prefix: bool,
    },
    Decimal(String),
    Date(String),
}

/// The first sheet, padded to one width.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XlsxRead {
    pub rows: Vec<Vec<XlsxCell>>,
    /// Sheets in the workbook; only the first is read.
    pub sheet_count: usize,
}

/// A sheet position, 1-based (`row` 1 is the header, `column` 1 is A).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRef {
    pub row: usize,
    pub column: usize,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct XlsxWrite {
    pub bytes: Vec<u8>,
    /// Typed values written as text because a spreadsheet cannot hold them
    /// exactly: decimals over 15 significant digits and dates before 1900.
    pub written_as_text: Vec<CellRef>,
}

/// Reads the first sheet with the product container limits.
pub fn read(bytes: &[u8], limits: &Limits) -> Result<XlsxRead, TabularError> {
    read_with(bytes, limits, &XlsxLimits::default())
}

pub fn read_with(
    bytes: &[u8],
    limits: &Limits,
    container: &XlsxLimits,
) -> Result<XlsxRead, TabularError> {
    read::read(bytes, limits, container)
}

/// Writes a header row and the data rows. Money columns expand to an amount
/// and a `<name>_currency` column, as in the CSV writer.
pub fn write(table: &crate::Table, limits: &Limits) -> Result<XlsxWrite, TabularError> {
    write::write(table, limits)
}
