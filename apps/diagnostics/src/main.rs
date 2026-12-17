//! Development-only diagnostics for synthetic datasets. It is never part of a
//! release package.
//!
//! Every command prints one JSON object and a newline on stdout, keys in a fixed
//! order and integers as strings. Argument errors are clap's: exit 2, stderr.

use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
};

use clap::{Parser, Subcommand, ValueEnum};
use wl_backend_api::{
    BackendError, BenchmarkOperation, BuildInfo, FixtureAdmin, FixtureSize, OracleFailure, Result,
    UserConfirmed,
};
use wl_backend_local::{
    ArchiveProtection, DiagnosticsBackend, DiagnosticsBackup, DiagnosticsRestore,
};

const DEFAULT_SEED: u64 = 20_261_212;
const ORACLE_MISMATCH: &str = "ORACLE_MISMATCH";

const EXIT_UNCLASSIFIED: u8 = 1;
const EXIT_NOT_FOUND: u8 = 4;
const EXIT_REFUSED: u8 = 5;
const EXIT_BUSY: u8 = 7;
const EXIT_INTEGRITY: u8 = 8;
const EXIT_ORACLE_MISMATCH: u8 = 20;

#[derive(Parser)]
#[command(version, about = "WordLegger diagnostics for synthetic datasets")]
struct Args {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Generate a synthetic dataset into an empty development profile.
    Seed {
        #[arg(long)]
        profile: String,
        #[arg(long)]
        size: Size,
        #[arg(long, default_value_t = DEFAULT_SEED)]
        seed: u64,
    },
    /// Compare the dataset with every oracle of its fixture manifest.
    Check {
        #[arg(long)]
        profile: String,
    },
    /// Schema version, synthetic mark and record counts.
    Info {
        #[arg(long)]
        profile: String,
    },
    /// Time one operation and describe the build and the machine.
    Benchmark {
        #[arg(long)]
        profile: String,
        #[arg(long)]
        operation: Operation,
        #[arg(long)]
        size: Size,
        #[arg(long, default_value_t = DEFAULT_SEED)]
        seed: u64,
    },
    /// Back the dataset up into a folder, which becomes a destination of the profile.
    Backup {
        #[arg(long)]
        profile: String,
        #[arg(long)]
        destination: PathBuf,
        #[command(flatten)]
        protection: Protection,
    },
    /// Verify an archive and make it the dataset of the profile.
    Restore {
        #[arg(long)]
        profile: String,
        #[arg(long)]
        archive: PathBuf,
        /// The identity file of an encrypted archive.
        #[arg(long)]
        identity: Option<PathBuf>,
        /// Required: the current dataset is replaced (and retained).
        #[arg(long, required = true)]
        confirm: bool,
    },
}

/// Exactly one of the two.
#[derive(clap::Args)]
#[group(required = true, multiple = false)]
struct Protection {
    /// Encrypt to this age recipient.
    #[arg(long)]
    recipient: Option<String>,
    /// Write an unencrypted archive.
    #[arg(long)]
    plaintext: bool,
}

impl From<&Protection> for ArchiveProtection {
    fn from(protection: &Protection) -> Self {
        // The group admits a recipient or the plaintext flag, never neither.
        match &protection.recipient {
            Some(recipient) => Self::Recipient(recipient.clone()),
            None => Self::Plaintext,
        }
    }
}

impl Command {
    fn name(&self) -> &'static str {
        match self {
            Self::Seed { .. } => "seed",
            Self::Check { .. } => "check",
            Self::Info { .. } => "info",
            Self::Benchmark { .. } => "benchmark",
            Self::Backup { .. } => "backup",
            Self::Restore { .. } => "restore",
        }
    }

    fn profile(&self) -> &str {
        match self {
            Self::Seed { profile, .. }
            | Self::Check { profile }
            | Self::Info { profile }
            | Self::Benchmark { profile, .. }
            | Self::Backup { profile, .. }
            | Self::Restore { profile, .. } => profile,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Size {
    Small,
    Medium,
    Large,
}

impl From<Size> for FixtureSize {
    fn from(size: Size) -> Self {
        match size {
            Size::Small => Self::Small,
            Size::Medium => Self::Medium,
            Size::Large => Self::Large,
        }
    }
}

#[derive(Clone, Copy, ValueEnum)]
enum Operation {
    Seed,
    Check,
    Backup,
    Restore,
}

impl From<Operation> for BenchmarkOperation {
    fn from(operation: Operation) -> Self {
        match operation {
            Operation::Seed => Self::Seed,
            Operation::Check => Self::Check,
            Operation::Backup => Self::Backup,
            Operation::Restore => Self::Restore,
        }
    }
}

/// What a command that ran to completion found.
enum Outcome {
    /// The report, as a JSON object.
    Success(String),
    Mismatch(Vec<OracleFailure>),
}

fn build_info() -> BuildInfo {
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    BuildInfo {
        git_sha: env!("WORDLEGGER_BUILD_GIT_SHA").to_owned(),
        toolchain: env!("WORDLEGGER_BUILD_TOOLCHAIN").to_owned(),
        profile: profile.to_owned(),
    }
}

/// A report as one JSON object. A macro, because the trait that bounds it
/// belongs to `serde`, which this binary does not depend on.
macro_rules! to_json {
    ($report:expr) => {
        serde_json::to_string(&$report).map_err(|_| BackendError::Storage)?
    };
}

/// A JSON string. File names and summaries only: never a path.
fn backup_json(backup: &DiagnosticsBackup) -> Result<String> {
    Ok(format!(
        r#"{{"file":{},"encrypted":{}}}"#,
        to_json!(backup.file_name),
        backup.encrypted
    ))
}

fn restore_json(restore: &DiagnosticsRestore) -> Result<String> {
    Ok(format!(
        r#"{{"schema_version":"{}","encrypted":{},"replaced_previous":{},"summary":{}}}"#,
        restore.schema_version,
        restore.encrypted,
        restore.replaced_previous,
        to_json!(restore.summary)
    ))
}

fn execute(command: &Command) -> Result<Outcome> {
    let backend = DiagnosticsBackend::open(command.profile(), build_info())?;
    let report = match *command {
        Command::Seed { size, seed, .. } => to_json!(backend.seed(size.into(), seed)?),
        Command::Check { .. } => {
            let report = backend.check()?;
            if !report.passed() {
                return Ok(Outcome::Mismatch(report.failures));
            }
            to_json!(report)
        }
        Command::Info { .. } => to_json!(backend.info()?),
        Command::Benchmark {
            operation,
            size,
            seed,
            ..
        } => to_json!(backend.benchmark(operation.into(), size.into(), seed)?),
        Command::Backup {
            ref destination,
            ref protection,
            ..
        } => backup_json(&backend.backup(destination, protection.into())?)?,
        Command::Restore {
            ref archive,
            ref identity,
            ..
        } => {
            // `--confirm` is required, so the owner has confirmed.
            let confirmed = UserConfirmed::by_owner();
            restore_json(&backend.restore(archive, identity.as_deref(), confirmed)?)?
        }
    };
    Ok(Outcome::Success(report))
}

/// The report's keys follow `ok` and `command`.
fn success(command: &str, report: &str) -> String {
    let fields = report.strip_prefix('{').unwrap_or(report);
    format!(r#"{{"ok":true,"command":"{command}",{fields}"#)
}

/// Codes are fixed ASCII identifiers: they need no escaping.
fn failure(command: &str, error: &str, reason: Option<&str>, failures: &str) -> String {
    let reason = reason.map_or_else(|| "null".to_owned(), |code| format!(r#""{code}""#));
    format!(
        r#"{{"ok":false,"command":"{command}","error":"{error}","reason":{reason},"failures":{failures}}}"#
    )
}

fn exit_code(error: BackendError) -> u8 {
    use BackendError as E;
    match error {
        E::DatasetNotInitialized | E::NotFound => EXIT_NOT_FOUND,
        E::SyntheticRequired
        | E::DatasetNotEmpty
        | E::DestinationRejected(_)
        | E::IdentityLocationRejected(_)
        | E::RecipientInvalid
        | E::InvalidValue
        | E::NeedsReview
        | E::ArithmeticOverflow
        | E::UnknownCurrency
        | E::CurrencyMismatch => EXIT_REFUSED,
        E::Busy => EXIT_BUSY,
        E::ArchiveRejected(_)
        | E::BlobIntegrity(_)
        | E::DatasetDamaged
        | E::DatasetForeign
        | E::SchemaUpgradeRequired
        | E::SchemaTooNew
        | E::SchemaChecksumMismatch
        | E::PreOperationBackupFailed => EXIT_INTEGRITY,
        E::AccessDenied
        | E::Conflict
        | E::Storage
        | E::PermissionDenied
        | E::DiskFull
        | E::ConfirmationRequired
        | E::Cancelled
        // No diagnostics command issues a business request.
        | E::InvalidRequest(_)
        | E::Validation(_)
        | E::Rule(_)
        | E::PlanStale
        | E::IdempotencyMismatch
        | E::Unsupported
        | E::IssuerIncomplete(_)
        | E::DocumentLanguageRequired
        | E::TemplateDefaultMissing
        | E::TemplateIncompatible(_)
        | E::TemplateImmutable
        | E::TemplateBuiltin
        | E::TemplateInvalid
        | E::DraftConflict
        | E::ImportTooLarge
        | E::ImportUnsafeEntry
        | E::RenderFailed
        | E::RenderDenied(_)
        | E::RenderLimit(_)
        | E::PdfValidationFailed
        | E::ValidationUnavailable(_)
        | E::FactsMissing
        | E::NumberRace
        | E::OriginalExists
        | E::PathUnsafe(_)
        | E::PathLinkEscape
        | E::PathCaseCollision
        | E::PathTooLong
        | E::PathOutsideRoot
        | E::BusinessRootNotSet
        | E::BusinessRootUnavailable
        | E::FileProtected
        | E::FileMissing
        | E::PermanentDeleteNotConfirmed
        | E::FsOperationPending
        | E::StdoutIsTerminal
        | E::CursorMismatch
        | E::ViewNameTaken
        | E::ViewDefinitionInvalid(_)
        | E::SearchQueryInvalid
        | E::SearchIndexRebuilding
        | E::TimerActive
        | E::TimerNotActive
        | E::TimerRecoveryRequired
        | E::UnitNotTime
        | E::KbExternalEdit
        | E::KbTitleTaken
        | E::ImportEncodingUnsupported
        | E::ImportMappingInvalid(_)
        | E::MigrationSourceChanged
        | E::MigrationReportStale
        | E::MigrationSignoffRequired => EXIT_UNCLASSIFIED,
    }
}

/// The line to print and the exit status.
fn respond(command: &Command) -> (String, u8) {
    let name = command.name();
    let outcome = execute(command).and_then(|outcome| match outcome {
        Outcome::Success(report) => Ok((success(name, &report), 0)),
        Outcome::Mismatch(failures) => {
            let failures = to_json!(failures);
            let line = failure(name, ORACLE_MISMATCH, None, &failures);
            Ok((line, EXIT_ORACLE_MISMATCH))
        }
    });
    outcome.unwrap_or_else(|error| {
        let line = failure(name, error.code(), error.reason_code(), "[]");
        (line, exit_code(error))
    })
}

fn main() -> ExitCode {
    let (line, status) = respond(&Args::parse().command);
    if writeln!(io::stdout().lock(), "{line}").is_err() {
        eprintln!("wordlegger-diagnostics: stdout is not writable");
        return ExitCode::from(EXIT_UNCLASSIFIED);
    }
    ExitCode::from(status)
}

#[cfg(test)]
mod tests {
    use wl_backend_api::{
        BenchmarkOperation, BenchmarkReport, DatasetInfo, FixtureReport, FixtureSize,
        OracleFailure, OracleReport, RecordCounts, RecordId,
    };

    #[test]
    fn every_error_has_its_contract_exit_code() {
        use super::{BackendError as E, exit_code, failure};
        use wl_backend_api::{ArchiveRejection, PathRejection};
        let rejected = E::DestinationRejected(PathRejection::Missing);
        for (error, expected) in [
            (E::DatasetNotInitialized, 4),
            (E::SyntheticRequired, 5),
            (E::DatasetNotEmpty, 5),
            (E::InvalidValue, 5),
            (rejected, 5),
            (E::Busy, 7),
            (E::ArchiveRejected(ArchiveRejection::HashMismatch), 8),
            (E::DatasetDamaged, 8),
            (E::SchemaTooNew, 8),
            (E::SchemaChecksumMismatch, 8),
            (E::Storage, 1),
            (E::PermissionDenied, 1),
            (E::NotFound, 4),
        ] {
            assert_eq!(exit_code(error), expected, "{error}");
        }
        let line = failure("seed", rejected.code(), rejected.reason_code(), "[]");
        assert!(
            line.contains(r#""reason":"MISSING","failures":[]"#),
            "{line}"
        );
    }

    fn counts() -> RecordCounts {
        RecordCounts {
            job: 200,
            ..RecordCounts::default()
        }
    }

    const COUNTS_JSON: &str = concat!(
        r#"{"client":"0","job":"200","invoice":"0","invoice_line":"0","#,
        r#""payment":"0","allocation":"0","file":"0","audit_event":"0","#,
        r#""contact":"0","party_channel":"0","client_category":"0","client_history":"0","#,
        r#""service_group":"0","service":"0","unit":"0","unit_ratio":"0","price":"0","#,
        r#""special_status":"0","project":"0","quote":"0","quote_item":"0","#,
        r#""job_special_status":"0","project_special_status":"0","job_membership_change":"0","#,
        r#""idempotency_record":"0","#,
        r#""fin_bank_fee":"0","fin_batch_item":"0","fin_batch_run":"0","fin_cash_reversal":"0","#,
        r#""fin_component":"0","fin_credit_note":"0","fin_credit_note_line":"0","#,
        r#""fin_document_number":"0","fin_exchange_rate":"0","fin_invoice":"0","#,
        r#""fin_invoice_line":"0","fin_job_billing":"0","fin_numbering_counter":"0","#,
        r#""fin_numbering_sequence":"0","fin_payment":"0","fin_rate_snapshot":"0","#,
        r#""fin_refund":"0","fin_reversal":"0","fin_settlement":"0","#,
        r#""fin_settlement_leg":"0","fin_share_adjustment":"0","#,
        r#""doc_facts":"0","doc_issue_journal":"0","doc_issuer":"0","#,
        r#""doc_rendition":"0","fs_entry":"0","fs_entry_version":"0","#,
        r#""fs_folder_template":"0","fs_incident":"0","fs_operation":"0","#,
        r#""fs_operation_step":"0","fs_record_folder":"0","tpl_default":"0","#,
        r#""tpl_legacy_source":"0","tpl_template":"0","tpl_version":"0","#,
        r#""tpl_version_file":"0","act_proposal":"0","act_proposal_target":"0","#,
        r#""ui_saved_view":"0","time_session":"0","time_interval":"0","time_entry":"0","#,
        r#""time_entry_correction":"0","kb_article":"0","kb_attachment":"0","#,
        r#""cal_reminder":"0","imp_run":"0","imp_row":"0","mig_run":"0","#,
        r#""mig_source_file":"0","mig_id_map":"0","mig_payload":"0","mig_skipped":"0","#,
        r#""mig_signoff":"0"}"#
    );

    #[test]
    fn fixture_report_keys_are_in_declared_order() {
        let report = FixtureReport {
            size: FixtureSize::Small,
            seed: u64::MAX,
            schema_version: 5,
            lineage_id: RecordId::from_bytes([1; 16]),
            counts: counts(),
            unknown_values: 3,
            manifest_sha256: "ab".to_owned(),
        };
        let expected = [
            r#"{"size":"small","seed":"18446744073709551615","schema_version":"5","#,
            r#""lineage_id":"01010101010101010101010101010101","counts":"#,
            COUNTS_JSON,
            r#","unknown_values":"3","manifest_sha256":"ab"}"#,
        ];
        let json = serde_json::to_string(&report).expect("serialize");
        assert_eq!(json, expected.concat());
    }

    #[test]
    fn oracle_report_keys_are_in_declared_order() {
        let mut report = OracleReport {
            size: FixtureSize::Medium,
            seed: 7,
            failures: Vec::new(),
        };
        assert!(report.passed());
        report.failures.push(OracleFailure {
            oracle: "count.job".to_owned(),
            expected: "200".to_owned(),
            actual: "199".to_owned(),
        });
        assert!(!report.passed());
        let json = serde_json::to_string(&report).expect("serialize");
        assert_eq!(
            json,
            concat!(
                r#"{"size":"medium","seed":"7","failures":"#,
                r#"[{"oracle":"count.job","expected":"200","actual":"199"}]}"#
            )
        );
    }

    #[test]
    fn dataset_info_keys_are_in_declared_order() {
        let info = DatasetInfo {
            schema_version: 5,
            synthetic: true,
            counts: counts(),
        };
        let expected = [
            r#"{"schema_version":"5","synthetic":true,"counts":"#,
            COUNTS_JSON,
            "}",
        ];
        let json = serde_json::to_string(&info).expect("serialize");
        assert_eq!(json, expected.concat());
    }

    #[test]
    fn benchmark_report_keys_are_in_declared_order() {
        let report = BenchmarkReport {
            operation: BenchmarkOperation::Restore,
            elapsed_ms: 12,
            rows: 400,
            seed: 20_261_212,
            size: FixtureSize::Large,
            git_sha: "unknown".to_owned(),
            toolchain: "1.100.0".to_owned(),
            profile: "release".to_owned(),
            os: "linux".to_owned(),
            arch: "x86_64".to_owned(),
            cpus: 8,
        };
        let json = serde_json::to_string(&report).expect("serialize");
        assert_eq!(
            json,
            concat!(
                r#"{"operation":"restore","elapsed_ms":"12","rows":"400","seed":"20261212","#,
                r#""size":"large","git_sha":"unknown","toolchain":"1.100.0","#,
                r#""profile":"release","os":"linux","arch":"x86_64","cpus":"8"}"#
            )
        );
    }
}
