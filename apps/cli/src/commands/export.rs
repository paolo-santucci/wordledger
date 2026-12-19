//! `export`: the records of one module as CSV, JSON or XLSX bytes on stdout,
//! never in a file the CLI names (FR-76, FR-77). The module is a closed set,
//! the optional query is a typed JSON file, and the columns are the module's
//! defaults.

use std::path::PathBuf;

use clap::builder::PossibleValuesParser;
use serde_json::{Value, json};
use wl_backend_api::{ExportQuery, ExportRecords, TabularFormat, TransferBackend};

use crate::args::InputFile;
use crate::commands::Answer;
use crate::exit::Failure;
use crate::output::Format;

/// The codes of [ExportQuery::module_code]; a test keeps the two together.
const MODULES: [&str; 6] = [
    "clients",
    "projects",
    "jobs",
    "quotes",
    "invoices",
    "credit_notes",
];

#[cfg(test)]
pub const OPERATIONS: &[wl_backend_api::OperationId] =
    &[wl_backend_api::OperationId::ExportRecords];

#[derive(Debug, clap::Args)]
pub struct Export {
    /// The records to export.
    #[arg(value_parser = PossibleValuesParser::new(MODULES))]
    module: String,
    /// csv, json or xlsx. The bytes go to stdout, which must not be a terminal.
    // The id of the global output option, which this one replaces here: after
    // `export`, `--format` is the format of the file written.
    #[arg(id = "format", long = "format", value_name = "csv|json|xlsx", value_parser = file_format)]
    format: Format,
    /// A typed query of the module, as JSON; without it, every active record.
    #[arg(long, value_name = "FILE")]
    input: Option<PathBuf>,
}

fn file_format(text: &str) -> Result<Format, String> {
    match text {
        "csv" => Ok(Format::Csv),
        "json" => Ok(Format::Json),
        "xlsx" => Ok(Format::Xlsx),
        _ => Err("expected csv, json or xlsx".to_owned()),
    }
}

impl Export {
    fn request(self) -> Result<ExportRecords, Failure> {
        let format = match self.format {
            Format::Csv => TabularFormat::Csv,
            Format::Json => TabularFormat::Json,
            Format::Xlsx => TabularFormat::Xlsx,
            _ => return Err(Failure::Usage),
        };
        let fields = match self.input {
            Some(input) => InputFile { input }.load(|bytes| serde_json::from_slice(bytes))?,
            None => json!({}),
        };
        let query = query_of(&self.module, fields).ok_or(Failure::Usage)?;
        Ok(ExportRecords {
            format,
            query,
            columns: Vec::new(),
        })
    }
}

/// The query the file holds for `module`. The module is the command's, so a
/// file that names one is refused rather than allowed to disagree.
fn query_of(module: &str, fields: Value) -> Option<ExportQuery> {
    let Value::Object(mut fields) = fields else {
        return None;
    };
    if fields.insert("module".to_owned(), json!(module)).is_some() {
        return None;
    }
    serde_json::from_value(Value::Object(fields)).ok()
}

pub fn run<B: TransferBackend>(backend: &B, export: Export) -> Result<Answer<'_>, Failure> {
    Ok(Answer::Records {
        backend,
        request: export.request()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modules_are_those_the_backend_exports() {
        for module in MODULES {
            let query = query_of(module, json!({})).unwrap();
            assert_eq!(query.module_code(), module);
        }
    }
}
