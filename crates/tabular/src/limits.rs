//! Bounds that every reader and writer enforces, and the crate error.

use std::fmt;

/// Input and output ceilings. The defaults are the product limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    pub max_bytes: u64,
    pub max_rows: usize,
    pub max_columns: usize,
    pub max_cell_bytes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_bytes: 256 * 1024 * 1024,
            max_rows: 1_000_000,
            max_columns: 256,
            max_cell_bytes: 64 * 1024,
        }
    }
}

impl Limits {
    pub(crate) fn check_bytes(&self, len: usize) -> Result<(), TabularError> {
        within(len as u64, self.max_bytes)
    }

    pub(crate) fn check_rows(&self, rows: usize) -> Result<(), TabularError> {
        within(rows as u64, self.max_rows as u64)
    }

    pub(crate) fn check_columns(&self, columns: usize) -> Result<(), TabularError> {
        within(columns as u64, self.max_columns as u64)
    }

    pub(crate) fn check_cell(&self, bytes: usize) -> Result<(), TabularError> {
        within(bytes as u64, self.max_cell_bytes as u64)
    }
}

fn within(value: u64, max: u64) -> Result<(), TabularError> {
    if value > max {
        Err(TabularError::TooLarge)
    } else {
        Ok(())
    }
}

/// Why a read or a write was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TabularError {
    /// A byte, row, column or cell limit was exceeded.
    TooLarge,
    /// Bytes that are not valid in the declared or detected encoding.
    Encoding,
    /// Malformed CSV or a failing reader.
    Malformed,
    /// A row does not match the columns, or a cell does not match its column kind.
    ShapeMismatch,
    /// A value that must be canonical (decimal, ISO date, currency) is not.
    NotCanonical,
    /// A container part that must never be opened: a path that escapes the
    /// package, an external link, a macro project or a DTD.
    UnsafeEntry,
}

impl TabularError {
    /// The stable code the adapters map to their own contract.
    pub fn code(&self) -> &'static str {
        match self {
            Self::TooLarge => "IMPORT_TOO_LARGE",
            Self::Encoding => "IMPORT_ENCODING",
            Self::Malformed => "IMPORT_MALFORMED",
            Self::ShapeMismatch => "TABLE_SHAPE",
            Self::NotCanonical => "VALUE_NOT_CANONICAL",
            Self::UnsafeEntry => "IMPORT_UNSAFE_ENTRY",
        }
    }
}

impl fmt::Display for TabularError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for TabularError {}
