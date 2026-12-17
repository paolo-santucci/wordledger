//! The migration requests, run on the worker thread. A source is a list of the
//! files the owner named; the backend opens them read-only and reads their
//! content, so no byte of a file passes through this module. Whether a source,
//! a report or a signoff is acceptable is the backend's answer.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use wl_backend_api::{
    ActivationReport, CancelToken, Execution, IdempotencyKey, Inventory, MappingReport,
    MigrationAdmin, MigrationBackend, MigrationRunId, MigrationSource, OperationStage,
    ProgressSink, ReconciliationReport, Signoff, UserChosenPath, UserConfirmed,
};

use crate::messages::Failure;

/// The last stage a staging announced: the worker writes it, the view reads it.
#[derive(Debug, Clone, Default)]
pub struct StageCell(Arc<Mutex<Option<OperationStage>>>);

impl StageCell {
    pub fn latest(&self) -> Option<OperationStage> {
        self.0.lock().ok()?.clone()
    }
}

impl ProgressSink for StageCell {
    fn stage(&self, stage: OperationStage) {
        if let Ok(mut latest) = self.0.lock() {
            *latest = Some(stage);
        }
    }
}

/// A staging: the key names the run, so that a retry stages nothing twice, and
/// the token is the owner's.
#[derive(Debug)]
pub struct Stage {
    pub paths: Vec<PathBuf>,
    pub key: IdempotencyKey,
    pub cancel: CancelToken,
    pub stages: StageCell,
}

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    /// Reads and hashes the files; writes nothing.
    Inventory(Vec<PathBuf>),
    /// Maps the files; writes nothing.
    DryRun(Vec<PathBuf>),
    Stage(Box<Stage>),
    /// The reconciliation of a staged run, as the backend has it now.
    Report(MigrationRunId),
    /// The decision is bound to the report hash the owner was shown.
    Signoff {
        run: MigrationRunId,
        report_sha256: String,
        decision: Signoff,
    },
    Abandon(MigrationRunId),
}

/// What the backend answered.
#[derive(Debug)]
pub enum Reply {
    Inventory(Box<Inventory>),
    Mapping(Box<MappingReport>),
    Staged(Box<ReconciliationReport>),
    Report(Box<ReconciliationReport>),
    Decided(Box<ActivationReport>),
    Abandoned,
}

/// Whether the request only reads, which sends it to the read lane. A new
/// request that is not named here takes the write lane.
pub fn is_read(request: &Request) -> bool {
    matches!(
        request,
        Request::Inventory(..) | Request::DryRun(..) | Request::Report(..)
    )
}

/// A signoff reports no stage of its own to this window.
struct Silent;

impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

fn chosen(paths: Vec<PathBuf>) -> MigrationSource {
    MigrationSource::Chosen(paths.into_iter().map(UserChosenPath::new).collect())
}

pub fn handle(
    migration: &impl MigrationBackend,
    admin: &impl MigrationAdmin,
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Inventory(paths) => {
            Reply::Inventory(Box::new(migration.migration_inventory(&chosen(paths))?))
        }
        Request::DryRun(paths) => Reply::Mapping(Box::new(
            migration.migration_dry_run(&chosen(paths), &CancelToken::default())?,
        )),
        Request::Stage(stage) => {
            let Stage {
                paths,
                key,
                cancel,
                stages,
            } = *stage;
            let execution = Execution::Owner(UserConfirmed::by_owner());
            let source = chosen(paths);
            Reply::Staged(Box::new(
                migration.migration_stage(&source, key, execution, &cancel, &stages)?,
            ))
        }
        Request::Report(run) => Reply::Report(Box::new(migration.migration_report(run)?)),
        Request::Signoff {
            run,
            report_sha256,
            decision,
        } => Reply::Decided(Box::new(admin.migration_signoff(
            run,
            report_sha256,
            decision,
            UserConfirmed::by_owner(),
            &CancelToken::default(),
            &Silent,
        )?)),
        Request::Abandon(run) => {
            admin.migration_abandon(run)?;
            Reply::Abandoned
        }
    })
}
