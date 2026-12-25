//! Read-only dry run: inventory plus mapping report over bytes already read.
//!
//! The run holds no path and opens nothing, so it cannot write to a source or
//! to the dataset. Files are decoded one at a time and dropped, so memory is one
//! table plus the report, which lists at most [MAX_PROBLEMS] problems.

use std::collections::HashSet;

use wl_backend_api::{
    BackendError, CancelToken, Inventory, MappingProblem, MappingReport, Result, SourceFile,
    TableDisposition,
};

use crate::decode::{SourceTable, SourceValue};
use crate::inventory::{self, Scanned, by_name, table_for, verify_unchanged};
use crate::mapping::{Disposition, Mapping, MappingError, TableMapping};
use crate::report::{DUPLICATE, REQUIRED, ReportBuilder, excluded_disposition};

/// Rows walked between two looks at the cancel token.
const CANCEL_CHECK_ROWS: usize = 4096;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DryRun {
    pub inventory: Inventory,
    pub report: MappingReport,
}

/// Inventories the files and reports what the sheet would do with them.
///
/// With `recorded` (the inventory taken earlier), a file that is not the one
/// recorded is `MIGRATION_SOURCE_CHANGED` and nothing is read further. The
/// composition that re-reads the files from disk calls [verify_unchanged] again
/// after the run, with `DryRun::inventory`.
pub fn dry_run(
    files: &[SourceFile],
    mapping: &Mapping,
    recorded: Option<&Inventory>,
    cancel: &CancelToken,
) -> Result<DryRun> {
    if let Some(recorded) = recorded {
        verify_unchanged(recorded, files)?;
    }
    let mut report = ReportBuilder::default();
    let mut listed = Vec::with_capacity(files.len());
    let mut unknown_files = Vec::new();
    check_lookups(files, mapping)?;
    for file in by_name(files) {
        stop_if_cancelled(cancel)?;
        let sheet_entry = table_for(mapping, &file.name);
        let markers = sheet_entry
            .map(TableMapping::null_markers)
            .unwrap_or_default();
        let Scanned { info, table } = inventory::scan(file, markers)?;
        match sheet_entry {
            Some(entry) => visit(entry, &table, mapping, cancel, &mut report)?,
            None => unknown_files.push(file.name.clone()),
        }
        listed.push(info);
    }
    Ok(DryRun {
        inventory: Inventory {
            files: listed,
            unknown_files,
        },
        report: report.finish(),
    })
}

/// A table read through another one needs the file of that other one.
fn check_lookups(files: &[SourceFile], mapping: &Mapping) -> Result<()> {
    let present: HashSet<&str> = files
        .iter()
        .filter_map(|file| table_for(mapping, &file.name))
        .map(|table| table.source.as_str())
        .collect();
    let missing = mapping
        .tables
        .iter()
        .filter(|table| present.contains(table.source.as_str()))
        .flat_map(|table| &table.lookups)
        .find(|lookup| !present.contains(lookup.table.as_str()));
    match missing {
        Some(lookup) => Err(MappingError::UnknownTable {
            table: lookup.table.clone(),
        }
        .backend_error()),
        None => Ok(()),
    }
}

fn stop_if_cancelled(cancel: &CancelToken) -> Result<()> {
    if cancel.is_cancelled() {
        Err(BackendError::Cancelled)
    } else {
        Ok(())
    }
}

fn visit(
    entry: &TableMapping,
    table: &SourceTable,
    mapping: &Mapping,
    cancel: &CancelToken,
    report: &mut ReportBuilder,
) -> Result<()> {
    let rows = table.rows.len() as u64;
    match &entry.target {
        Disposition::Excluded(_) => {
            report.table(&entry.source, excluded_disposition(&entry.source)?, rows);
        }
        Disposition::Opaque => {
            check_columns(mapping, entry, table)?;
            report.table(&entry.source, TableDisposition::PreservedOpaque, rows);
            report.needs_review(cells_to_review(table));
        }
        Disposition::Entity(_) => {
            check_columns(mapping, entry, table)?;
            report.table(&entry.source, TableDisposition::Mapped, rows);
            report.needs_review(cells_to_review(table));
            check_keys(entry, table, cancel, report)?;
        }
    }
    Ok(())
}

fn check_columns(mapping: &Mapping, entry: &TableMapping, table: &SourceTable) -> Result<()> {
    mapping
        .check_source(&entry.source, table)
        .map_err(|error| error.backend_error())
}

/// Cells holding a character that stands for a CP1252 byte with no assigned
/// character; the decoder keeps it as a C1 control and flags the table.
fn cells_to_review(table: &SourceTable) -> u64 {
    if table.undefined_bytes.is_empty() {
        return 0;
    }
    let undefined: Vec<char> = table
        .undefined_bytes
        .iter()
        .map(|flag| char::from(flag.byte))
        .collect();
    let holds_one = |value: &SourceValue| match value {
        SourceValue::Text(text) => text.chars().any(|ch| undefined.contains(&ch)),
        SourceValue::Null | SourceValue::Empty => false,
    };
    table
        .rows
        .iter()
        .flat_map(|row| &row.values)
        .filter(|value| holds_one(value))
        .count() as u64
}

/// A row without a key value, or repeating the key of an earlier row, is a problem.
fn check_keys(
    entry: &TableMapping,
    table: &SourceTable,
    cancel: &CancelToken,
    report: &mut ReportBuilder,
) -> Result<()> {
    let positions = entry
        .key
        .iter()
        .map(|name| {
            table
                .column_index(name)
                .ok_or(BackendError::ImportMappingInvalid(
                    MappingProblem::UnknownColumn,
                ))
        })
        .collect::<Result<Vec<usize>>>()?;
    let first_key_column = entry.key.first().map_or("", String::as_str);
    let mut seen: HashSet<Vec<&str>> = HashSet::with_capacity(table.rows.len());
    for (index, row) in table.rows.iter().enumerate() {
        if index % CANCEL_CHECK_ROWS == 0 {
            stop_if_cancelled(cancel)?;
        }
        let key: Option<Vec<&str>> = positions
            .iter()
            .map(|position| match &row.values[*position] {
                SourceValue::Text(text) => Some(text.as_str()),
                SourceValue::Null | SourceValue::Empty => None,
            })
            .collect();
        let problem = match key {
            None => Some(REQUIRED),
            Some(key) => (!seen.insert(key)).then_some(DUPLICATE),
        };
        if let Some(code) = problem {
            report.problem(row.number, first_key_column, code);
        }
    }
    Ok(())
}
