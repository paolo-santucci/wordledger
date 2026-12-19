//! Mapping report: the lines a dry run collects, by table name, code and row
//! number. No cell value reaches it.

use wl_backend_api::{
    BackendError, ErrorCode, MappingProblem, MappingReport, MigrationSkipReason, RowProblem,
    TableDisposition, TableMapping,
};

/// Most row problems one report lists; later ones are dropped (memory stays bounded).
pub const MAX_PROBLEMS: usize = 10_000;

/// Problem codes of a row; they spell the field reasons of the contract.
pub const REQUIRED: &str = "REQUIRED";
pub const DUPLICATE: &str = "DUPLICATE";

/// The contract has three reasons for leaving a table out. A table name that
/// is none of them cannot be reported, so the sheet is refused, not relabelled.
pub fn skip_reason(table: &str) -> Option<MigrationSkipReason> {
    let name = table.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|word| name.contains(word));
    if has(&["ftp"]) {
        Some(MigrationSkipReason::FtpCredential)
    } else if has(&["mail", "smtp", "imap", "pop3"]) {
        Some(MigrationSkipReason::MailCredential)
    } else if has(&["access", "polic", "acl", "permission", "right"]) {
        Some(MigrationSkipReason::AccessPolicy)
    } else {
        None
    }
}

pub fn excluded_disposition(table: &str) -> Result<TableDisposition, BackendError> {
    skip_reason(table)
        .map(TableDisposition::Excluded)
        .ok_or(BackendError::ImportMappingInvalid(
            MappingProblem::UnknownTarget,
        ))
}

#[derive(Debug, Default)]
pub struct ReportBuilder {
    tables: Vec<TableMapping>,
    problems: Vec<RowProblem>,
    needs_review: u64,
}

impl ReportBuilder {
    pub fn table(&mut self, source: &str, disposition: TableDisposition, rows: u64) {
        self.tables.push(TableMapping {
            source: source.to_owned(),
            disposition,
            rows,
        });
    }

    pub fn problem(&mut self, row: usize, column: &str, code: &str) {
        if self.problems.len() < MAX_PROBLEMS {
            self.problems.push(RowProblem {
                row: row as u64,
                column: column.to_owned(),
                code: ErrorCode(code.to_owned()),
            });
        }
    }

    pub fn needs_review(&mut self, cells: u64) {
        self.needs_review += cells;
    }

    pub fn finish(self) -> MappingReport {
        MappingReport {
            tables: self.tables,
            problems: self.problems,
            needs_review: self.needs_review,
        }
    }
}
