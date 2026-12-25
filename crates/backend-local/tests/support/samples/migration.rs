//! The TO3000 migration reads and the stage of a source set. Signoff and
//! abandon are the graphical interface's alone and are exempt. The source is
//! synthetic files the bundled mapping sheet knows; no request holds a path.

use wl_backend_api::{
    MigrationBackend, MigrationRunId, MigrationSource, OperationStage, ProgressSink, SourceFile,
};

use super::*;

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

/// The client table and the two it reads names through, in the bundled sheet's
/// own table names and columns.
fn source() -> MigrationSource {
    let files: [(&str, &[u8]); 3] = [
        (
            "CLIENTS.csv",
            include_bytes!("../../../../../tests/fixtures/to30005d/CLIENTS.csv"),
        ),
        (
            "CURR.csv",
            include_bytes!("../../../../../tests/fixtures/to30005d/CURR.csv"),
        ),
        (
            "COUNTRIES.csv",
            include_bytes!("../../../../../tests/fixtures/to30005d/COUNTRIES.csv"),
        ),
    ];
    let files = files.into_iter().map(|(name, bytes)| SourceFile {
        name: name.to_owned(),
        bytes: bytes.to_vec(),
    });
    MigrationSource::Inline(files.collect())
}

/// A source that holds no file at all.
fn no_files() -> MigrationSource {
    MigrationSource::Inline(Vec::new())
}

fn key(text: &str) -> IdempotencyKey {
    IdempotencyKey(text.to_owned())
}

fn unknown_run() -> MigrationRunId {
    MigrationRunId(RecordId::from_bytes([0xee; 16]))
}

pub(super) fn migration(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::MigrationInventory => both(
            external(|b| b.migration_inventory(&source()).map(drop)),
            external(|b| b.migration_inventory(&no_files()).map(drop)),
            BackendError::InvalidValue,
        ),
        Op::MigrationDryRun => both(
            external(|b| {
                b.migration_dry_run(&source(), &CancelToken::default())
                    .map(drop)
            }),
            external(|b| {
                b.migration_dry_run(&no_files(), &CancelToken::default())
                    .map(drop)
            }),
            BackendError::InvalidValue,
        ),
        // The command line shows the report of a dry run; the stage itself
        // waits for a confirmation the owner gives.
        Op::MigrationStage => both(
            external(|b| {
                let run = key("migration-stage");
                b.migration_stage(
                    &source(),
                    run,
                    Execution::DryRun,
                    &CancelToken::default(),
                    &Quiet,
                )
                .map(drop)
            }),
            external(|b| {
                let run = key("");
                b.migration_stage(
                    &source(),
                    run,
                    Execution::DryRun,
                    &CancelToken::default(),
                    &Quiet,
                )
                .map(drop)
            }),
            BackendError::InvalidRequest(RequestProblem::IdempotencyKey),
        ),
        Op::MigrationReport => {
            let staged = world
                .gui
                .migration_stage(
                    &source(),
                    key("migration-report"),
                    Execution::Owner(UserConfirmed::by_owner()),
                    &CancelToken::default(),
                    &Quiet,
                )
                .expect("the owner stages the source");
            both(
                external(move |b| b.migration_report(staged.run).map(drop)),
                external(|b| b.migration_report(unknown_run()).map(drop)),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a migration operation"),
    }
}
