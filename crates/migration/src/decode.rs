//! Decoding of TO3000 CSV sources into `SourceValue` tables.
//!
//! Encoding, quoting and limits are `wl-tabular`'s job. This module adds the
//! one thing the import needs on top: a cell is `Null`, `Empty` or `Text`, and the
//! three never collapse into each other. Text is kept exactly as read, so a
//! source identifier such as `C-0042` reaches the mapping unchanged.

use std::collections::{BTreeMap, BTreeSet};

use wl_tabular::{
    Encoding, Limits, TabularError, UndefinedByte,
    csv::{self, ReadOptions},
};

/// The marker a source uses for a missing value unless the mapping sheet says otherwise.
pub const DEFAULT_NULL_MARKER: &str = "NULL";

/// One source cell. `Empty` (no characters) and `Null` (the null marker) are
/// different facts; a later stage maps either to Unknown, never to zero or today.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SourceValue {
    Null,
    Empty,
    Text(String),
}

/// A data row with its 1-based position among the data rows (the header is not
/// counted). Logs and reports cite this number, never the cell values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceRow {
    pub number: usize,
    pub values: Vec<SourceValue>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceTable {
    pub header: Vec<String>,
    pub rows: Vec<SourceRow>,
    /// CP1252 bytes with no assigned character; they stay in the text as C1
    /// controls and the caller flags the table needs-review.
    pub undefined_bytes: Vec<UndefinedByte>,
}

impl SourceTable {
    pub fn column_index(&self, name: &str) -> Option<usize> {
        self.header.iter().position(|column| column == name)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DecodeOptions {
    /// `None` detects from the BOM (UTF-8 otherwise); UTF-16LE needs its BOM.
    pub encoding: Option<Encoding>,
    pub delimiter: u8,
    pub null_marker: String,
    /// Mapping-sheet `null_marker` per source column, overriding the default.
    pub column_null_markers: BTreeMap<String, String>,
    pub limits: Limits,
}

impl Default for DecodeOptions {
    fn default() -> Self {
        Self {
            encoding: None,
            delimiter: b',',
            null_marker: DEFAULT_NULL_MARKER.to_owned(),
            column_null_markers: BTreeMap::new(),
            limits: Limits::default(),
        }
    }
}

/// Decodes one CSV file. The first record is the header; every later record
/// must have exactly the header's width. Nothing is trimmed or normalised.
pub fn decode_table(bytes: &[u8], options: &DecodeOptions) -> Result<SourceTable, TabularError> {
    let read_options = ReadOptions {
        encoding: options.encoding,
        delimiter: options.delimiter,
    };
    let read = csv::read(bytes, &read_options, &options.limits)?;
    let mut records = read.rows.into_iter();
    let header = records.next().ok_or(TabularError::Malformed)?;
    check_header(&header)?;
    let markers = markers_per_column(&header, options);
    let rows = records
        .enumerate()
        .map(|(index, record)| row(index + 1, record, header.len(), &markers))
        .collect::<Result<Vec<_>, _>>()?;
    Ok(SourceTable {
        header,
        rows,
        undefined_bytes: read.flags,
    })
}

fn check_header(header: &[String]) -> Result<(), TabularError> {
    let mut seen = BTreeSet::new();
    let sound = header
        .iter()
        .all(|name| !name.is_empty() && !name.contains('\0') && seen.insert(name.as_str()));
    if sound {
        Ok(())
    } else {
        Err(TabularError::ShapeMismatch)
    }
}

fn markers_per_column<'a>(header: &[String], options: &'a DecodeOptions) -> Vec<&'a str> {
    header
        .iter()
        .map(|name| {
            options
                .column_null_markers
                .get(name)
                .unwrap_or(&options.null_marker)
                .as_str()
        })
        .collect()
}

fn row(
    number: usize,
    record: Vec<String>,
    width: usize,
    markers: &[&str],
) -> Result<SourceRow, TabularError> {
    if record.len() != width {
        return Err(TabularError::ShapeMismatch);
    }
    let values = record
        .into_iter()
        .zip(markers)
        .map(|(cell, marker)| classify(cell, marker))
        .collect();
    Ok(SourceRow { number, values })
}

/// An empty marker never matches: it would swallow every `Empty` cell.
fn classify(cell: String, marker: &str) -> SourceValue {
    if cell.is_empty() {
        SourceValue::Empty
    } else if !marker.is_empty() && cell == marker {
        SourceValue::Null
    } else {
        SourceValue::Text(cell)
    }
}
