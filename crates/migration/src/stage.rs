//! Typed staging rows, deterministic ids and the skip denylist (FR-91, FR-93..FR-96).
//!
//! `stage` turns decoded source tables into the rows the persistence port loads:
//!
//! - every row gets an id derived from (source table, source key) alone, so a
//!   retry of an interrupted run produces the same dataset as one clean run;
//! - a column the sheet does not map is kept byte-exact as an opaque payload
//!   keyed by (table, key, column); a table the sheet marks opaque keeps all of
//!   its non-key columns that way;
//! - a posted amount is parsed once into minor units and stored; no rate or
//!   base-currency column is ever applied to it (FR-89);
//! - a credential, mail, FTP or access-policy table is skipped before its cells
//!   are read: only its name, a reason code and a row count leave this module.
//!
//! No error, debug print or log line carries a cell value. No floating point.

use std::collections::BTreeSet;
use std::fmt;

use sha2::{Digest, Sha256};
use wl_application::{IdMapping, OpaquePayload};
use wl_backend_api::{BackendError, MigrationSkipReason, SkipLine};
use wl_domain::locale_parse::{NumberLocale, parse_decimal};
use wl_domain::{Currency, CurrencyTable, Money, RecordId};

use crate::decode::{SourceRow, SourceTable, SourceValue};
use crate::mapping::{
    ColumnMapping, ColumnType, Disposition, Mapping, MappingError, TableMapping, is_protected_table,
};

/// The target name of the column that holds a posted total. Reconciliation
/// compares these per currency.
pub const POSTED_TOTAL_TARGET: &str = "posted_total";

const ID_DOMAIN: &str = "wordledger.migration.id.v1";
const KEY_SEPARATOR: char = '\u{1f}';
const UNKNOWN_MARKER: &str = "?";
const CURRENCY_COLUMN_UNIT: &str = "currency_column:";
const OPAQUE_ENTITY: &str = "opaque";

/// A decoded source table with the name the sheet knows it by and the way its
/// numbers are written (the locale differs between files of one export).
#[derive(Clone)]
pub struct StageInput {
    pub table: String,
    pub data: SourceTable,
    pub locale: NumberLocale,
}

/// A debug print shows the name and the size, never a cell.
impl fmt::Debug for StageInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "StageInput({}, {} rows)",
            self.table,
            self.data.rows.len()
        )
    }
}

/// Why a cell carries no value; the three never become zero or today.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnknownKind {
    Null,
    Empty,
    Marker,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StagedValue {
    Unknown(UnknownKind),
    /// Verbatim source text. Dates, codes and the like are interpreted by the
    /// loader, which owns their target types.
    Text(String),
    /// A posted amount in minor units of its currency, as the source wrote it.
    Money {
        minor: i64,
        currency: String,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedField {
    pub target: String,
    pub value: StagedValue,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StagedRow {
    pub table: String,
    /// The mapped entity, or `opaque` for a deferred table.
    pub entity: String,
    /// The source key, unchanged (`C-0042` stays `C-0042`).
    pub key: String,
    pub id: RecordId,
    pub fields: Vec<StagedField>,
}

impl StagedRow {
    pub fn id_mapping(&self) -> IdMapping {
        IdMapping {
            source_table: self.table.clone(),
            source_key: self.key.clone(),
            target_kind: self.entity.clone(),
            target_id: self.id,
        }
    }
}

/// A source cell kept as it was read, keyed by (table, key, column).
#[derive(Clone, PartialEq, Eq)]
pub struct StagedPayload {
    pub table: String,
    pub key: String,
    pub column: String,
    pub value: SourceValue,
}

/// A debug print names the cell, never its content.
impl fmt::Debug for StagedPayload {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "StagedPayload({}, {}, {})",
            self.table, self.key, self.column
        )
    }
}

impl StagedPayload {
    /// The bytes the content store keeps: the text as UTF-8, nothing for a
    /// missing or empty cell (the value says which).
    pub fn blob(&self) -> &[u8] {
        match &self.value {
            SourceValue::Text(text) => text.as_bytes(),
            SourceValue::Null | SourceValue::Empty => &[],
        }
    }

    pub fn blob_sha256(&self) -> String {
        sha256_hex(self.blob())
    }

    pub fn port_payload(&self) -> OpaquePayload {
        OpaquePayload {
            source_table: self.table.clone(),
            source_key: self.key.clone(),
            column: self.column.clone(),
            blob_sha256: self.blob_sha256(),
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct StagedDataset {
    /// Tables in name order, rows in source order.
    pub rows: Vec<StagedRow>,
    pub payloads: Vec<StagedPayload>,
    pub skipped: Vec<SkipLine>,
}

impl StagedDataset {
    /// SHA-256 over the canonical form of everything staged: equal datasets
    /// have equal digests.
    pub fn sha256(&self) -> String {
        let mut out = Vec::new();
        for row in &self.rows {
            put_all(
                &mut out,
                &[
                    "row",
                    &row.table,
                    &row.entity,
                    &row.key,
                    &row.id.to_string(),
                ],
            );
            for field in &row.fields {
                put_all(&mut out, &["field", &field.target]);
                put_value(&mut out, &field.value);
            }
        }
        for payload in &self.payloads {
            put_all(
                &mut out,
                &["payload", &payload.table, &payload.key, &payload.column],
            );
            put_all(
                &mut out,
                &[source_tag(&payload.value), &payload.blob_sha256()],
            );
        }
        for line in &self.skipped {
            put_all(&mut out, &["skip", &line.table, reason_code(line.reason)]);
            put(&mut out, &line.count.to_string());
        }
        sha256_hex(&out)
    }
}

/// Why a source set cannot be staged. Carries names and row numbers, never a cell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StageError {
    Mapping(MappingError),
    UnknownTable {
        table: String,
    },
    DuplicateInput {
        table: String,
    },
    MissingKey {
        table: String,
        row: usize,
    },
    DuplicateKey {
        table: String,
        row: usize,
    },
    BadKey {
        table: String,
        row: usize,
    },
    BadMoney {
        table: String,
        row: usize,
        column: String,
    },
    BadCurrency {
        table: String,
        row: usize,
        column: String,
    },
    BadUnit {
        table: String,
        column: String,
    },
    Overflow {
        currency: String,
    },
    /// The invoice in this row (counted from 1) repeats a document number.
    RepeatedNumber {
        table: String,
        row: usize,
    },
    /// A record could not be built; no value of it is named.
    Record,
}

impl StageError {
    pub fn backend_error(&self) -> BackendError {
        match self {
            Self::Mapping(error) => error.backend_error(),
            Self::RepeatedNumber { .. } => BackendError::Conflict,
            _ => BackendError::InvalidValue,
        }
    }
}

impl fmt::Display for StageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "staging refused: {self:?}")
    }
}

impl std::error::Error for StageError {}

impl From<MappingError> for StageError {
    fn from(error: MappingError) -> Self {
        Self::Mapping(error)
    }
}

/// The code a skip is reported under.
pub fn reason_code(reason: MigrationSkipReason) -> &'static str {
    match reason {
        MigrationSkipReason::MailCredential | MigrationSkipReason::FtpCredential => {
            "SKIPPED_CREDENTIAL"
        }
        MigrationSkipReason::AccessPolicy => "SKIPPED_ACCESS_POLICY",
    }
}

/// The reason a denylisted table is reported under, from its name alone.
fn skip_reason(table: &str) -> MigrationSkipReason {
    let name = table.to_lowercase();
    if name.contains("ftp") {
        MigrationSkipReason::FtpCredential
    } else if name.contains("mail") || name.contains("smtp") || name.contains("imap") {
        MigrationSkipReason::MailCredential
    } else {
        MigrationSkipReason::AccessPolicy
    }
}

/// The id of the record staged from this source row. It depends on nothing but
/// the table name and the key.
pub fn derive_id(table: &str, key: &str) -> RecordId {
    let mut material = Vec::new();
    put_all(&mut material, &[ID_DOMAIN, table, key]);
    let digest = Sha256::digest(&material);
    let mut bytes = [0_u8; 16];
    bytes.copy_from_slice(&digest[..16]);
    RecordId::from_bytes(bytes)
}

/// Stages the tables. Input order does not matter. A table on the denylist, or
/// excluded by the sheet, is skipped without reading a cell; a table the sheet
/// does not know is refused (fail closed).
pub fn stage(mapping: &Mapping, inputs: &[StageInput]) -> Result<StagedDataset, StageError> {
    let mut ordered: Vec<&StageInput> = inputs.iter().collect();
    ordered.sort_by(|a, b| a.table.cmp(&b.table));
    let mut dataset = StagedDataset::default();
    for (position, input) in ordered.iter().enumerate() {
        if position > 0 && ordered[position - 1].table == input.table {
            return Err(StageError::DuplicateInput {
                table: input.table.clone(),
            });
        }
        match plan(mapping, input)? {
            Plan::Skip => dataset.skipped.push(skip_line(input)),
            Plan::Stage(table) => stage_table(&Compiled::new(table, input)?, &mut dataset)?,
        }
    }
    Ok(dataset)
}

pub(crate) enum Plan<'a> {
    Skip,
    Stage(&'a TableMapping),
}

/// The denylist is checked first: a protected name is skipped whatever the sheet says.
pub(crate) fn plan<'a>(mapping: &'a Mapping, input: &StageInput) -> Result<Plan<'a>, StageError> {
    let table = mapping.table(&input.table);
    let excluded = table.is_some_and(|t| matches!(t.target, Disposition::Excluded(_)));
    if excluded || is_protected_table(&input.table) {
        return Ok(Plan::Skip);
    }
    let table = table.ok_or_else(|| StageError::UnknownTable {
        table: input.table.clone(),
    })?;
    mapping.check_source(&input.table, &input.data)?;
    Ok(Plan::Stage(table))
}

fn skip_line(input: &StageInput) -> SkipLine {
    SkipLine {
        table: input.table.clone(),
        reason: skip_reason(&input.table),
        count: input.data.rows.len() as u64,
    }
}

enum CurrencySource {
    Column { index: usize, name: String },
    Fixed(Currency),
}

pub(crate) struct CompiledColumn<'a> {
    pub(crate) spec: &'a ColumnMapping,
    index: usize,
    currency: Option<CurrencySource>,
}

/// A table resolved against its header: column positions and currency sources.
pub(crate) struct Compiled<'a> {
    table: &'a str,
    entity: &'a str,
    input: &'a StageInput,
    key: Vec<usize>,
    pub(crate) columns: Vec<CompiledColumn<'a>>,
    payload: Vec<usize>,
}

impl<'a> Compiled<'a> {
    pub(crate) fn new(
        mapping: &'a TableMapping,
        input: &'a StageInput,
    ) -> Result<Self, StageError> {
        let table = input.table.as_str();
        let header = &input.data.header;
        let index_of = |name: &str| header.iter().position(|column| column == name);
        let key: Vec<usize> = mapping
            .key
            .iter()
            .filter_map(|name| index_of(name))
            .collect();
        let (entity, specs): (&str, &[ColumnMapping]) = match &mapping.target {
            Disposition::Entity(entity) => (entity, &mapping.columns),
            _ => (OPAQUE_ENTITY, &[]),
        };
        let columns = specs
            .iter()
            .filter_map(|spec| Some((spec, index_of(&spec.source)?)))
            .map(|(spec, index)| {
                let currency = currency_source(table, spec, header)?;
                Ok(CompiledColumn {
                    spec,
                    index,
                    currency,
                })
            })
            .collect::<Result<Vec<_>, StageError>>()?;
        let claimed: BTreeSet<usize> = key
            .iter()
            .copied()
            .chain(columns.iter().map(|column| column.index))
            .collect();
        let payload = (0..header.len())
            .filter(|index| !claimed.contains(index))
            .collect();
        Ok(Self {
            table,
            entity,
            input,
            key,
            columns,
            payload,
        })
    }

    fn header(&self, index: usize) -> &str {
        &self.input.data.header[index]
    }

    fn source_key(&self, row: &SourceRow) -> Result<String, StageError> {
        let missing = || StageError::MissingKey {
            table: self.table.to_owned(),
            row: row.number,
        };
        let parts = self
            .key
            .iter()
            .map(|index| match &row.values[*index] {
                SourceValue::Text(text) => Ok(text.as_str()),
                _ => Err(missing()),
            })
            .collect::<Result<Vec<_>, _>>()?;
        if parts.iter().any(|part| part.contains(KEY_SEPARATOR)) {
            return Err(StageError::BadKey {
                table: self.table.to_owned(),
                row: row.number,
            });
        }
        Ok(parts.join(&KEY_SEPARATOR.to_string()))
    }

    pub(crate) fn value(
        &self,
        column: &CompiledColumn<'_>,
        row: &SourceRow,
    ) -> Result<StagedValue, StageError> {
        let cell = &row.values[column.index];
        let kind = column.spec.kind;
        match cell {
            SourceValue::Null => Ok(StagedValue::Unknown(UnknownKind::Null)),
            SourceValue::Empty => Ok(StagedValue::Unknown(UnknownKind::Empty)),
            SourceValue::Text(text) if text == UNKNOWN_MARKER && is_typed(kind) => {
                Ok(StagedValue::Unknown(UnknownKind::Marker))
            }
            SourceValue::Text(text) if kind == ColumnType::Money => self.money(column, row, text),
            SourceValue::Text(text) => Ok(StagedValue::Text(text.clone())),
        }
    }

    fn money(
        &self,
        column: &CompiledColumn<'_>,
        row: &SourceRow,
        text: &str,
    ) -> Result<StagedValue, StageError> {
        let bad_money = || StageError::BadMoney {
            table: self.table.to_owned(),
            row: row.number,
            column: self.header(column.index).to_owned(),
        };
        let currency = self.currency(column, row)?;
        let decimal = parse_decimal(text, self.input.locale).map_err(|_| bad_money())?;
        let amount =
            Money::parse(currency, &decimal.to_canonical_string()).map_err(|_| bad_money())?;
        Ok(StagedValue::Money {
            minor: amount.minor(),
            currency: currency.code().as_str().to_owned(),
        })
    }

    fn currency(
        &self,
        column: &CompiledColumn<'_>,
        row: &SourceRow,
    ) -> Result<Currency, StageError> {
        match &column.currency {
            Some(CurrencySource::Fixed(currency)) => Ok(*currency),
            Some(CurrencySource::Column { index, name }) => match &row.values[*index] {
                SourceValue::Text(code) => CurrencyTable::builtin().get(code).ok(),
                _ => None,
            }
            .ok_or_else(|| StageError::BadCurrency {
                table: self.table.to_owned(),
                row: row.number,
                column: name.clone(),
            }),
            None => Err(StageError::BadUnit {
                table: self.table.to_owned(),
                column: column.spec.source.clone(),
            }),
        }
    }
}

fn is_typed(kind: ColumnType) -> bool {
    !matches!(kind, ColumnType::Text | ColumnType::Code)
}

/// A money column names its currency: `currency_column:<source column>` or a code.
fn currency_source(
    table: &str,
    spec: &ColumnMapping,
    header: &[String],
) -> Result<Option<CurrencySource>, StageError> {
    if spec.kind != ColumnType::Money {
        return Ok(None);
    }
    let bad_unit = || StageError::BadUnit {
        table: table.to_owned(),
        column: spec.source.clone(),
    };
    let unit = spec.unit.as_deref().ok_or_else(bad_unit)?;
    if let Some(name) = unit.strip_prefix(CURRENCY_COLUMN_UNIT) {
        let index = header
            .iter()
            .position(|column| column == name)
            .ok_or_else(bad_unit)?;
        return Ok(Some(CurrencySource::Column {
            index,
            name: name.to_owned(),
        }));
    }
    let currency = CurrencyTable::builtin().get(unit).map_err(|_| bad_unit())?;
    Ok(Some(CurrencySource::Fixed(currency)))
}

fn stage_table(table: &Compiled<'_>, dataset: &mut StagedDataset) -> Result<(), StageError> {
    let mut seen = BTreeSet::new();
    for row in &table.input.data.rows {
        let key = table.source_key(row)?;
        if !seen.insert(key.clone()) {
            return Err(StageError::DuplicateKey {
                table: table.table.to_owned(),
                row: row.number,
            });
        }
        let fields = table
            .columns
            .iter()
            .map(|column| {
                Ok(StagedField {
                    target: column.spec.target.clone(),
                    value: table.value(column, row)?,
                })
            })
            .collect::<Result<Vec<_>, StageError>>()?;
        dataset
            .payloads
            .extend(table.payload.iter().map(|index| StagedPayload {
                table: table.table.to_owned(),
                key: key.clone(),
                column: table.header(*index).to_owned(),
                value: row.values[*index].clone(),
            }));
        dataset.rows.push(StagedRow {
            table: table.table.to_owned(),
            entity: table.entity.to_owned(),
            id: derive_id(table.table, &key),
            key,
            fields,
        });
    }
    Ok(())
}

/// Length-prefixed, so no two sequences of parts share a canonical form.
pub(crate) fn put(out: &mut Vec<u8>, part: &str) {
    out.extend_from_slice(&(part.len() as u64).to_be_bytes());
    out.extend_from_slice(part.as_bytes());
}

pub(crate) fn put_all(out: &mut Vec<u8>, parts: &[&str]) {
    for part in parts {
        put(out, part);
    }
}

fn put_value(out: &mut Vec<u8>, value: &StagedValue) {
    match value {
        StagedValue::Unknown(UnknownKind::Null) => put_all(out, &["null"]),
        StagedValue::Unknown(UnknownKind::Empty) => put_all(out, &["empty"]),
        StagedValue::Unknown(UnknownKind::Marker) => put_all(out, &["marker"]),
        StagedValue::Text(text) => put_all(out, &["text", text]),
        StagedValue::Money { minor, currency } => {
            put_all(out, &["money", &minor.to_string(), currency]);
        }
    }
}

fn source_tag(value: &SourceValue) -> &'static str {
    match value {
        SourceValue::Null => "null",
        SourceValue::Empty => "empty",
        SourceValue::Text(_) => "text",
    }
}

pub fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
