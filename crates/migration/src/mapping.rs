//! The owner-replaceable mapping sheet (`mapping/to3000.v1.json`).
//!
//! The sheet says, per source table, where it goes (a target entity), that it is
//! kept as opaque payload, or that it is excluded with a reason. It is data the
//! owner can replace, so it is validated before use and refuses on any doubt.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;
use wl_backend_api::{BackendError, MappingProblem};

use crate::decode::SourceTable;

pub const SUPPORTED_VERSION: u32 = 1;
const MAX_SHEET_BYTES: usize = 1024 * 1024;
const BUNDLED_SHEET: &str = include_str!("../mapping/to3000.v1.json");

/// The entities a table may be mapped to. The staging task owns what each means.
pub const TARGET_ENTITIES: [&str; 11] = [
    "client",
    "contact",
    "project",
    "job",
    "quote",
    "quote_item",
    "invoice",
    "payment",
    "payment_link",
    "price_list",
    "price_item",
];

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Mapping {
    pub version: u32,
    /// How the files write numbers. Without it the delimiter of a file decides.
    #[serde(default)]
    pub decimal_separator: Option<DecimalSeparator>,
    pub tables: Vec<TableMapping>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum DecimalSeparator {
    #[serde(rename = ".")]
    Point,
    #[serde(rename = ",")]
    Comma,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TableMapping {
    pub source: String,
    pub target: Disposition,
    #[serde(default)]
    pub key: Vec<String>,
    /// Columns made from another table before the rows are read.
    #[serde(default)]
    pub lookups: Vec<Lookup>,
    #[serde(default)]
    pub columns: Vec<ColumnMapping>,
}

/// A column named `name` holding what the id in `column` stands for: the
/// `value` of the row of `table` with that key.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Lookup {
    pub name: String,
    pub column: String,
    pub table: String,
    pub value: String,
    /// The column of `table` naming the row above it, for a hierarchy.
    #[serde(default)]
    pub parent: Option<String>,
}

/// What happens to a source table.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "RawDisposition")]
pub enum Disposition {
    Entity(String),
    Opaque,
    Excluded(String),
}

#[derive(Deserialize)]
#[serde(untagged)]
enum RawDisposition {
    Name(String),
    Excluded { excluded: String },
}

impl TryFrom<RawDisposition> for Disposition {
    type Error = &'static str;

    fn try_from(raw: RawDisposition) -> Result<Self, Self::Error> {
        match raw {
            RawDisposition::Name(name) if name == "opaque" => Ok(Self::Opaque),
            RawDisposition::Name(name) if !name.is_empty() => Ok(Self::Entity(name)),
            RawDisposition::Excluded { excluded } if !excluded.is_empty() => {
                Ok(Self::Excluded(excluded))
            }
            _ => Err("empty target or exclusion reason"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ColumnMapping {
    pub source: String,
    pub target: String,
    #[serde(rename = "type")]
    pub kind: ColumnType,
    #[serde(default)]
    pub unit: Option<String>,
    #[serde(default)]
    pub null_marker: Option<String>,
    /// What the source codes of the column mean here, by source code. A code
    /// it does not list is taken as it is written.
    #[serde(default)]
    pub codes: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ColumnType {
    Text,
    Integer,
    Decimal,
    Money,
    Date,
    Datetime,
    Boolean,
    /// A coded value; an unknown code is kept verbatim and flagged needs-review.
    Code,
}

/// Why a sheet or a source file does not fit the sheet. Variants carry names
/// from the sheet or the file header, never cell values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MappingError {
    Oversized,
    Syntax,
    UnsupportedVersion(u32),
    DuplicateTable { table: String },
    ProtectedTable { table: String },
    UnknownTarget { table: String, target: String },
    MissingKey { table: String },
    EmptyNullMarker { table: String, column: String },
    DuplicateTarget { table: String, targets: Vec<String> },
    UnknownColumn { table: String, column: String },
    UnknownTable { table: String },
}

impl MappingError {
    /// The contract problem; `MappingProblem` has three kinds, so every sheet
    /// defect that is neither a duplicate nor a missing column reports as unknown target.
    pub fn problem(&self) -> MappingProblem {
        match self {
            Self::DuplicateTarget { .. } => MappingProblem::DuplicateTarget,
            Self::UnknownColumn { .. } => MappingProblem::UnknownColumn,
            _ => MappingProblem::UnknownTarget,
        }
    }

    pub fn backend_error(&self) -> BackendError {
        BackendError::ImportMappingInvalid(self.problem())
    }
}

impl std::fmt::Display for MappingError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(formatter, "IMPORT_MAPPING_INVALID: {self:?}")
    }
}

impl std::error::Error for MappingError {}

impl Mapping {
    /// The sheet shipped with the application.
    pub fn bundled() -> Result<Self, MappingError> {
        Self::from_json(BUNDLED_SHEET)
    }

    pub fn from_json(json: &str) -> Result<Self, MappingError> {
        if json.len() > MAX_SHEET_BYTES {
            return Err(MappingError::Oversized);
        }
        let mapping: Self = serde_json::from_str(json).map_err(|_| MappingError::Syntax)?;
        mapping.validate()?;
        Ok(mapping)
    }

    pub fn table(&self, source: &str) -> Option<&TableMapping> {
        self.tables.iter().find(|table| table.source == source)
    }

    /// Excluded tables with their reasons, in sheet order, for the report.
    pub fn excluded(&self) -> Vec<(&str, &str)> {
        self.tables
            .iter()
            .filter_map(|table| match &table.target {
                Disposition::Excluded(reason) => Some((table.source.as_str(), reason.as_str())),
                _ => None,
            })
            .collect()
    }

    /// Checks that a decoded source table has every column the sheet names.
    pub fn check_source(&self, source: &str, table: &SourceTable) -> Result<(), MappingError> {
        let mapped = self
            .table(source)
            .ok_or_else(|| MappingError::UnknownTable {
                table: source.to_owned(),
            })?;
        let named = mapped
            .key
            .iter()
            .chain(mapped.lookups.iter().map(|lookup| &lookup.column))
            .chain(mapped.columns.iter().map(|column| &column.source))
            // A looked-up column is made from the file, not read in it.
            .filter(|column| mapped.lookups.iter().all(|lookup| lookup.name != **column));
        for column in named {
            if table.column_index(column).is_none() {
                return Err(MappingError::UnknownColumn {
                    table: source.to_owned(),
                    column: column.clone(),
                });
            }
        }
        Ok(())
    }

    fn validate(&self) -> Result<(), MappingError> {
        if self.version != SUPPORTED_VERSION {
            return Err(MappingError::UnsupportedVersion(self.version));
        }
        let mut seen = BTreeSet::new();
        for table in &self.tables {
            if !seen.insert(table.source.as_str()) {
                return Err(MappingError::DuplicateTable {
                    table: table.source.clone(),
                });
            }
            table.validate()?;
        }
        for table in &self.tables {
            for lookup in &table.lookups {
                let usable = self.table(&lookup.table).is_some_and(|referenced| {
                    !matches!(referenced.target, Disposition::Excluded(_))
                        && referenced.key.len() == 1
                });
                if !usable {
                    return Err(MappingError::UnknownTable {
                        table: lookup.table.clone(),
                    });
                }
            }
        }
        Ok(())
    }
}

impl TableMapping {
    /// Mapping-sheet null markers by source column, for `DecodeOptions`.
    pub fn null_markers(&self) -> BTreeMap<String, String> {
        self.columns
            .iter()
            .filter_map(|column| Some((column.source.clone(), column.null_marker.clone()?)))
            .collect()
    }

    fn validate(&self) -> Result<(), MappingError> {
        let table = &self.source;
        match &self.target {
            Disposition::Excluded(_) => return Ok(()),
            _ if is_protected_table(table) => {
                return Err(MappingError::ProtectedTable {
                    table: table.clone(),
                });
            }
            Disposition::Entity(target) if !TARGET_ENTITIES.contains(&target.as_str()) => {
                return Err(MappingError::UnknownTarget {
                    table: table.clone(),
                    target: target.clone(),
                });
            }
            _ => {}
        }
        if self.key.is_empty() {
            return Err(MappingError::MissingKey {
                table: table.clone(),
            });
        }
        self.validate_columns()
    }

    fn validate_columns(&self) -> Result<(), MappingError> {
        let mut seen = BTreeSet::new();
        let mut repeated = BTreeSet::new();
        for column in &self.columns {
            if column.null_marker.as_deref() == Some("") {
                return Err(MappingError::EmptyNullMarker {
                    table: self.source.clone(),
                    column: column.source.clone(),
                });
            }
            if !seen.insert(column.target.as_str()) {
                repeated.insert(column.target.clone());
            }
        }
        if repeated.is_empty() {
            Ok(())
        } else {
            Err(MappingError::DuplicateTarget {
                table: self.source.clone(),
                targets: repeated.into_iter().collect(),
            })
        }
    }
}

/// Words that mark a credential or access-policy table. A table whose name has
/// one of them can only be excluded, whatever the sheet says (FR-96).
const PROTECTED_EXACT: [&str; 12] = [
    "ftp",
    "ftps",
    "cftps",
    "smtp",
    "imap",
    "pop3",
    "acl",
    "acls",
    "users",
    "tmplaccess",
    "rocketchat",
    "xero",
];
const PROTECTED_PARTS: [&str; 6] = [
    "password",
    "credential",
    "secret",
    "policy",
    "policies",
    "permission",
];
const MAIL_QUALIFIERS: [&str; 6] = [
    "account", "accounts", "server", "servers", "setting", "settings",
];
const ACCESS_QUALIFIERS: [&str; 5] = ["right", "rights", "control", "level", "levels"];

/// Splits on anything not alphanumeric and on lower-to-upper case changes.
fn name_tokens(name: &str) -> Vec<String> {
    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut previous_lower = false;
    for ch in name.chars() {
        if !ch.is_alphanumeric() {
            flush(&mut tokens, &mut current);
            previous_lower = false;
            continue;
        }
        if ch.is_uppercase() && previous_lower {
            flush(&mut tokens, &mut current);
        }
        previous_lower = ch.is_lowercase() || ch.is_ascii_digit();
        current.extend(ch.to_lowercase());
    }
    flush(&mut tokens, &mut current);
    tokens
}

fn flush(tokens: &mut Vec<String>, current: &mut String) {
    if !current.is_empty() {
        tokens.push(std::mem::take(current));
    }
}

/// True when the table name denotes mail or FTP credentials or an access policy.
pub fn is_protected_table(name: &str) -> bool {
    let tokens = name_tokens(name);
    let has = |word: &str| tokens.iter().any(|token| token == word);
    let has_any = |words: &[&str]| words.iter().any(|word| has(word));
    tokens
        .iter()
        .any(|token| PROTECTED_PARTS.iter().any(|part| token.contains(part)))
        || has_any(&PROTECTED_EXACT)
        || (has("mail") && has_any(&MAIL_QUALIFIERS))
        || (has("access") && has_any(&ACCESS_QUALIFIERS))
}
