//! `import`: the CLI reads the file the user names and sends its bytes, so no
//! path reaches the backend (FR-72, FR-75). A run needs `--confirm` and a
//! key; a file over the limit is refused before anything is sent.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};
use wl_backend_api::{
    BackendError, CancelToken, ImportRequest, ImportRunId, ImportScenario, ImportSource,
    MAX_IMPORT_BYTES, OperationStage, ProgressSink, TabularFormat, TransferBackend,
};

use crate::args::{InputFile, Key, Target};
use crate::exit::Failure;
use crate::output::Reply;

/// The keys of a mapping file. The file says how to read the data, never what
/// it is or where it comes from: those are the command's.
const MAPPING_KEYS: [&str; 4] = ["mapping", "numbers", "dates", "sheet"];

#[derive(Debug, clap::Args)]
pub struct Import {
    #[command(subcommand)]
    action: Imports,
}

subcommands!(Imports {
    /// Read the file and report every row; nothing is written.
    DryRun(Source) => ImportDryRun,
    /// Create the records. Needs --confirm and an idempotency key.
    Run(Run) => ImportRun,
    /// The report of a run.
    Get(Target) => ImportGet,
});

#[derive(Debug, clap::Args)]
pub struct Source {
    /// clients, contacts or jobs.
    #[arg(long, value_parser = scenario)]
    scenario: ImportScenario,
    /// The file to import, at most 256 MiB.
    #[arg(long, value_name = "FILE")]
    input: PathBuf,
    /// JSON with `mapping` (column and target pairs), `numbers` (decimal and
    /// group marks), `dates` (dmy, mdy or ymd) and, for XLSX, `sheet`.
    #[arg(long, value_name = "FILE")]
    mapping: PathBuf,
    /// csv, json or xlsx; without it, the extension of the file says.
    #[arg(long, value_name = "csv|json|xlsx", value_parser = tabular)]
    file_format: Option<TabularFormat>,
}

#[derive(Debug, clap::Args)]
pub struct Run {
    #[command(flatten)]
    source: Source,
    /// Write the records. Without it nothing is read or sent.
    #[arg(long)]
    confirm: bool,
    #[command(flatten)]
    key: Key,
}

fn scenario(text: &str) -> Result<ImportScenario, serde_json::Error> {
    serde_json::from_value(text.into())
}

fn tabular(text: &str) -> Result<TabularFormat, serde_json::Error> {
    serde_json::from_value(text.into())
}

impl Source {
    /// The request with these bytes, which the key makes a run.
    fn request(self) -> Result<ImportRequest, Failure> {
        let format = match self.file_format {
            Some(format) => format,
            None => format_of(&self.input).ok_or(Failure::Usage)?,
        };
        let mapping = InputFile {
            input: self.mapping,
        }
        .load(|bytes| serde_json::from_slice(bytes))?;
        let mut request = request_of(self.scenario, format, mapping).ok_or(Failure::Usage)?;
        request.source = ImportSource::Inline(read_import(&self.input)?);
        Ok(request)
    }
}

/// The request a mapping file describes, before the bytes are read.
fn request_of(
    scenario: ImportScenario,
    format: TabularFormat,
    file: Value,
) -> Option<ImportRequest> {
    let Value::Object(mut fields) = file else {
        return None;
    };
    if fields
        .keys()
        .any(|key| !MAPPING_KEYS.contains(&key.as_str()))
    {
        return None;
    }
    fields.insert("scenario".to_owned(), serde_json::to_value(scenario).ok()?);
    fields.insert("format".to_owned(), serde_json::to_value(format).ok()?);
    fields.insert("source".to_owned(), json!({"inline": []}));
    serde_json::from_value(Value::Object(fields)).ok()
}

fn format_of(path: &Path) -> Option<TabularFormat> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    tabular(&extension).ok()
}

/// The bytes of the file, which is refused when it is over the limit before
/// they are read.
fn read_import(path: &Path) -> Result<Vec<u8>, Failure> {
    let file = File::open(path).map_err(|_| Failure::Usage)?;
    let metadata = file.metadata().map_err(|_| Failure::Usage)?;
    if !metadata.is_file() {
        return Err(Failure::Usage);
    }
    if metadata.len() > MAX_IMPORT_BYTES as u64 {
        return Err(BackendError::ImportTooLarge.into());
    }
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or_default());
    // The file may have grown since it was measured.
    file.take(MAX_IMPORT_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Usage)?;
    if bytes.len() > MAX_IMPORT_BYTES {
        return Err(BackendError::ImportTooLarge.into());
    }
    Ok(bytes)
}

/// The command line shows no progress: it answers with the report.
struct Silent;

impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

pub fn run<B: TransferBackend>(backend: &B, import: Import) -> Result<Reply, Failure> {
    let cancel = CancelToken::default();
    match import.action {
        Imports::DryRun(source) => {
            let request = source.request()?;
            Reply::of(&backend.import_dry_run(&request, &cancel)?)
        }
        Imports::Run(run) => {
            if !run.confirm {
                return Err(BackendError::ConfirmationRequired.into());
            }
            let mut request = run.source.request()?;
            request.idempotency_key = run.key.key();
            Reply::of(&backend.import_run(&request, &cancel, &Silent)?)
        }
        Imports::Get(target) => Reply::of(&backend.import_get(ImportRunId(target.id))?),
    }
}
