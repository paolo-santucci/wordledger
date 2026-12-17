//! The staging of the dataset and the reconciliation it leaves. A staging has a
//! key, so that a retry after a failure is the same run and stages nothing twice;
//! the token is the owner's and is emitted once.

use wl_backend_api::{
    BackendError, CancelToken, IdempotencyKey, MigrationRunId, ReconciliationReport,
};

use super::source::Source;
use super::worker::{Reply, Request, Stage, StageCell};
use crate::features::Context;
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

pub(super) const STAGE: &str = "migration_stage";
pub(super) const REPORT: &str = "migration_report";

/// The staging, from its start to what it left.
#[derive(Default)]
pub enum Run {
    #[default]
    Idle,
    Running {
        tag: RequestTag,
        cancel: CancelToken,
        /// The token is emitted once.
        cancelling: bool,
        stages: StageCell,
    },
    /// Nothing is activated; the same key continues without staging twice.
    Cancelled,
    Failed(Failure),
}

#[derive(Default)]
pub struct Staging {
    run: Run,
    key: Option<IdempotencyKey>,
    report: Option<Box<ReconciliationReport>>,
    /// The report is to be read again: a signoff was refused as stale.
    reload: bool,
    reloading: Option<RequestTag>,
}

impl Staging {
    pub fn run(&self) -> &Run {
        &self.run
    }

    pub fn report(&self) -> Option<&ReconciliationReport> {
        self.report.as_deref()
    }

    pub fn is_running(&self) -> bool {
        matches!(self.run(), Run::Running { .. })
    }

    pub fn is_reloading(&self) -> bool {
        self.reloading.is_some()
    }

    /// The dataset is staged: the files are not edited until it is decided.
    pub fn is_staged(&self) -> bool {
        self.report.is_some()
    }

    pub fn can_stage(&self, source: &Source) -> bool {
        source.mapping().is_some() && !source.is_busy() && !self.is_running() && !self.is_staged()
    }

    pub fn cancel(&mut self) {
        if let Run::Running {
            cancel, cancelling, ..
        } = &mut self.run
            && !*cancelling
        {
            cancel.cancel();
            *cancelling = true;
        }
    }

    pub fn start(&mut self, source: &Source, cx: &mut Context) {
        if !self.can_stage(source) {
            return;
        }
        let key = self.key.get_or_insert_with(new_key).clone();
        let cancel = CancelToken::default();
        let stages = StageCell::default();
        let tag = cx.tags.next(STAGE);
        self.run = Run::Running {
            tag,
            cancel: cancel.clone(),
            cancelling: false,
            stages: stages.clone(),
        };
        let stage = Stage {
            paths: source.paths(),
            key,
            cancel,
            stages,
        };
        cx.send(Command::Migration(tag, Request::Stage(Box::new(stage))));
    }

    /// Asks for the report again, once, after a stale signoff.
    pub fn flush(&mut self, cx: &mut Context) {
        let Some(run) = self.report.as_ref().map(|report| report.run) else {
            self.reload = false;
            return;
        };
        if std::mem::take(&mut self.reload) {
            self.reload_report(run, cx);
        }
    }

    fn reload_report(&mut self, run: MigrationRunId, cx: &mut Context) {
        let tag = cx.tags.next(REPORT);
        self.reloading = Some(tag);
        cx.send(Command::Migration(tag, Request::Report(run)));
    }

    pub fn reload_next_frame(&mut self) {
        self.reload = true;
    }

    /// The decision ended the run: a new one may be named.
    pub fn reset(&mut self) {
        *self = Self::default();
    }

    /// The reply of the staging; whether the files changed under it.
    pub fn staged(&mut self, tag: RequestTag, result: Result<Reply, Failure>) -> Staged {
        if !matches!(self.run(), Run::Running { tag: running, .. } if *running == tag) {
            return Staged::NotMine;
        }
        match result {
            Ok(Reply::Staged(report)) => {
                self.report = Some(report);
                self.key = None;
                self.run = Run::Idle;
                Staged::Done
            }
            Ok(_) => self.fail(Failure::BackendUnavailable),
            Err(Failure::Backend(BackendError::Cancelled)) => {
                self.run = Run::Cancelled;
                Staged::Failed
            }
            Err(failure @ Failure::Backend(BackendError::MigrationSourceChanged)) => {
                self.key = None;
                self.run = Run::Failed(failure);
                Staged::SourceChanged
            }
            Err(failure) => self.fail(failure),
        }
    }

    fn fail(&mut self, failure: Failure) -> Staged {
        self.run = Run::Failed(failure);
        Staged::Failed
    }

    /// The reply of the read of the report: the new one replaces the old.
    pub fn reloaded(
        &mut self,
        tag: RequestTag,
        result: Result<Reply, Failure>,
    ) -> Option<Reloaded> {
        self.reloading.take_if(|asked| *asked == tag)?;
        Some(match result {
            Ok(Reply::Report(report)) => {
                let changed = self
                    .report
                    .as_ref()
                    .is_none_or(|old| old.report_sha256 != report.report_sha256);
                self.report = Some(report);
                Reloaded::Report { changed }
            }
            Ok(_) => Reloaded::Failed(Failure::BackendUnavailable),
            Err(failure) => Reloaded::Failed(failure),
        })
    }
}

/// What a reply to the staging means for the rest of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Staged {
    NotMine,
    Done,
    Failed,
    /// The files differ from the inventory: it is read again.
    SourceChanged,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reloaded {
    Report { changed: bool },
    Failed(Failure),
}
