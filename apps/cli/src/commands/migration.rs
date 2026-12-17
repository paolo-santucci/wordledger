//! `migration`: bringing in the data of the previous program (FR-90..FR-93).
//!
//! The CLI reads the files the user names and sends their bytes, at most
//! [MAX_MIGRATION_BYTES] in total, so no path reaches the backend. Staging
//! writes a separate dataset: it needs a key and a confirmation, the token of
//! which is the digest of the report that `--dry-run` shows. Signoff,
//! activation and abandon are the owner's in the graphical interface and have
//! no command.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use wl_backend_api::{
    BackendError, CancelToken, Execution, IdempotencyKey, MAX_MIGRATION_BYTES, MAX_MIGRATION_FILES,
    MigrationBackend, MigrationRunId, MigrationSource, OperationStage, ProgressSink, SourceFile,
};

use crate::args::{Confirmation, Target};
use crate::exit::Failure;
use crate::output::Reply;

#[derive(Debug, clap::Args)]
pub struct Migration {
    #[command(subcommand)]
    action: Migrations,
}

subcommands!(Migrations {
    /// Hash the files and count their rows; nothing is written.
    Inventory(Source) => MigrationInventory,
    /// Report how the files map onto the data; nothing is written.
    DryRun(Source) => MigrationDryRun,
    /// Stage a separate dataset. Needs an idempotency key, and --dry-run or
    /// --confirm with the report digest that --dry-run shows.
    Stage(Stage) => MigrationStage,
    /// The reconciliation report of a staged run.
    Report(Target) => MigrationReport,
});

#[derive(Debug, clap::Args)]
pub struct Source {
    /// A file of the old program's export; repeat it for each file. At most
    /// 256 MiB in total.
    #[arg(long, value_name = "FILE", required = true, num_args = 1..)]
    input: Vec<PathBuf>,
}

#[derive(Debug, clap::Args)]
pub struct Stage {
    #[command(flatten)]
    source: Source,
    /// Repeating the command with the same key resumes the same run.
    #[arg(long, value_name = "KEY")]
    idempotency_key: String,
    #[command(flatten)]
    confirmation: Confirmation,
}

impl Source {
    /// The files with their bytes. A name that is not a plain file name, an
    /// unreadable file or a folder is a usage error; a set over the limit is
    /// refused before the file that crosses it is read.
    fn load(self) -> Result<MigrationSource, Failure> {
        if self.input.len() > MAX_MIGRATION_FILES {
            return Err(BackendError::InvalidValue.into());
        }
        let mut room = MAX_MIGRATION_BYTES as u64;
        let mut files = Vec::with_capacity(self.input.len());
        for path in &self.input {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .ok_or(Failure::Usage)?
                .to_owned();
            let bytes = read_within(path, room)?;
            room -= bytes.len() as u64;
            files.push(SourceFile { name, bytes });
        }
        Ok(MigrationSource::Inline(files))
    }
}

/// The bytes of a file of at most `room` bytes.
fn read_within(path: &Path, room: u64) -> Result<Vec<u8>, Failure> {
    let file = File::open(path).map_err(|_| Failure::Usage)?;
    let metadata = file.metadata().map_err(|_| Failure::Usage)?;
    if !metadata.is_file() {
        return Err(Failure::Usage);
    }
    if metadata.len() > room {
        return Err(BackendError::ImportTooLarge.into());
    }
    let mut bytes = Vec::with_capacity(usize::try_from(metadata.len()).unwrap_or_default());
    // The file may have grown since it was measured.
    file.take(room + 1)
        .read_to_end(&mut bytes)
        .map_err(|_| Failure::Usage)?;
    if bytes.len() as u64 > room {
        return Err(BackendError::ImportTooLarge.into());
    }
    Ok(bytes)
}

/// The command line shows no progress: it answers with the report.
struct Silent;

impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

pub fn run<B: MigrationBackend>(backend: &B, migration: Migration) -> Result<Reply, Failure> {
    match migration.action {
        Migrations::Inventory(source) => Reply::of(&backend.migration_inventory(&source.load()?)?),
        Migrations::DryRun(source) => {
            Reply::of(&backend.migration_dry_run(&source.load()?, &CancelToken::default())?)
        }
        Migrations::Stage(stage) => {
            let execution = stage.confirmation.execution();
            // Without a confirmation nothing is read or sent.
            if matches!(execution, Execution::Unconfirmed) {
                return Err(BackendError::ConfirmationRequired.into());
            }
            Reply::of(&backend.migration_stage(
                &stage.source.load()?,
                IdempotencyKey(stage.idempotency_key),
                execution,
                &CancelToken::default(),
                &Silent,
            )?)
        }
        Migrations::Report(target) => {
            Reply::of(&backend.migration_report(MigrationRunId(target.id))?)
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use clap::Parser;
    use wl_backend_api::mock::MockBackend;

    use super::*;
    use crate::args::Args;
    use crate::commands::{Answer, run as run_command};
    use crate::output::Format;

    fn run_on(mock: &MockBackend, arguments: &[&str]) -> Result<String, Failure> {
        let args = Args::try_parse_from(["wordlegger-cli"].iter().chain(arguments))
            .map_err(|_| Failure::Usage)?;
        let answer = run_command(mock, args.command)?;
        let Answer::Reply(_) = &answer else {
            unreachable!("migration answers with a reply");
        };
        let printed = answer.render(Some(Format::Json), false)?;
        Ok(String::from_utf8(printed.stdout).unwrap())
    }

    /// A folder holding `CCLIENT.csv`: a temporary file's own name starts with
    /// a dot, which a source name may not.
    fn source_file() -> (tempfile::TempDir, PathBuf) {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("CCLIENT.csv");
        File::create(&path)
            .unwrap()
            .write_all(b"ID\r\nC-1\r\n")
            .unwrap();
        (dir, path)
    }

    #[test]
    fn a_changed_source_exits_6() {
        let mock = MockBackend::new();
        mock.queue::<wl_backend_api::ReconciliationReport>(
            "migration_stage",
            Err(BackendError::MigrationSourceChanged),
        );
        let (_dir, file) = source_file();
        let path = file.to_str().unwrap();
        let failure = run_on(
            &mock,
            &[
                "migration",
                "stage",
                "--input",
                path,
                "--idempotency-key",
                "K",
                "--dry-run",
            ],
        )
        .unwrap_err();
        assert_eq!(failure.status(), 6);
    }

    #[test]
    fn an_unconfirmed_stage_reads_and_sends_nothing() {
        let mock = MockBackend::new();
        let failure = run_on(
            &mock,
            &[
                "migration",
                "stage",
                "--input",
                "/absent",
                "--idempotency-key",
                "K",
            ],
        )
        .unwrap_err();
        assert_eq!(failure.status(), 9);
        assert!(mock.calls().is_empty());
    }

    #[test]
    fn the_files_reach_the_backend_by_name_and_without_a_path() {
        let mock = MockBackend::new();
        let (_dir, file) = source_file();
        let path = file.to_str().unwrap();
        let failure = run_on(&mock, &["migration", "inventory", "--input", path]).unwrap_err();
        assert_eq!(failure.status(), 10, "nothing queued: not supported");
        let calls = mock.calls();
        assert_eq!(calls.len(), 1);
        assert!(calls[0].arguments.contains("1 files"), "{:?}", calls[0]);
        assert!(!calls[0].arguments.contains(path));
    }

    #[test]
    fn a_set_over_the_limit_is_refused_before_it_is_read() {
        let (_dir, file) = source_file();
        let room = 3;
        assert!(matches!(
            read_within(&file, room),
            Err(Failure::Backend(BackendError::ImportTooLarge))
        ));
    }
}
