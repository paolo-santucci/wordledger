//! Pure tabular readers and writers: bounded CSV and JSON, text encodings and
//! formula neutralisation. No internal dependency and no JSON or SQLite access
//! (AD-46): values arrive as typed cells and leave as bytes. Spreadsheet
//! containers arrive in `xlsx`.

pub mod csv;
pub mod encoding;
pub mod json;
pub mod limits;
pub mod neutralise;
pub mod xlsx;

pub use encoding::{Decoded, Encoding, UndefinedByte};
pub use limits::{Limits, TabularError};

/// What a column holds. `Money` carries an amount and its currency.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnKind {
    Text,
    Decimal,
    Date,
    Money,
}

/// A named, typed column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Column {
    pub name: String,
    pub kind: ColumnKind,
}

impl Column {
    pub fn new(name: impl Into<String>, kind: ColumnKind) -> Self {
        Self {
            name: name.into(),
            kind,
        }
    }
}

/// One value. Decimals are canonical text (`-12.50`), dates are ISO
/// `YYYY-MM-DD`; there are no floating-point numbers anywhere.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Cell {
    Empty,
    Text(String),
    Decimal(String),
    Date(String),
    Money { amount: String, currency: String },
}

impl Cell {
    fn fits(&self, kind: ColumnKind) -> bool {
        matches!(
            (self, kind),
            (Self::Empty, _)
                | (Self::Text(_), ColumnKind::Text)
                | (Self::Decimal(_), ColumnKind::Decimal)
                | (Self::Date(_), ColumnKind::Date)
                | (Self::Money { .. }, ColumnKind::Money)
        )
    }
}

/// Columns plus rows; every row has one cell per column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Table {
    pub columns: Vec<Column>,
    pub rows: Vec<Vec<Cell>>,
}

impl Table {
    /// Checks the shape and the bounds shared by every writer.
    pub(crate) fn check(&self, limits: &Limits) -> Result<(), TabularError> {
        limits.check_columns(self.columns.len())?;
        limits.check_rows(self.rows.len())?;
        for row in &self.rows {
            let aligned = row.len() == self.columns.len()
                && row
                    .iter()
                    .zip(&self.columns)
                    .all(|(cell, column)| cell.fits(column.kind));
            if !aligned {
                return Err(TabularError::ShapeMismatch);
            }
        }
        Ok(())
    }
}
