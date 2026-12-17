//! The migration module (FR-90..FR-92, FR-99): the files of the previous
//! program are named and read, mapped by a dry run, staged into a separate
//! dataset, reconciled with the source and signed off by the owner (V36, V67,
//! V68, V69, V77, V99, V107). Every count, total and code on the screen is what
//! the backend sent; no cell value ever reaches this module.

mod signoff;
mod source;
mod staging;
mod view;
mod view_report;
pub mod worker;

#[cfg(test)]
mod migration_tests;

use self::signoff::{Choice, Decision};
use self::source::{DRY_RUN, INVENTORY, Source};
use self::staging::{REPORT, Reloaded, STAGE, Staged, Staging};
use self::worker::Reply;
use crate::features::Context;
use crate::messages::Failure;
use crate::worker::RequestTag;

/// What a view asks the model to do.
#[derive(Debug, Clone, Copy)]
enum Act {
    Add,
    Remove(usize),
    ReadInventory,
    Check,
    Stage,
    CancelStage,
    Decide(Choice),
}

#[derive(Default)]
pub struct Model {
    source: Source,
    staging: Staging,
    decision: Decision,
}

impl Model {
    /// Applies the reply of the worker to the part that asked for it.
    pub fn apply(&mut self, tag: RequestTag, reply: Result<Reply, Failure>) {
        match tag.view {
            INVENTORY | DRY_RUN => self.source.apply(tag, reply),
            STAGE => {
                if self.staging.staged(tag, reply) == Staged::SourceChanged {
                    self.source.withdraw();
                }
            }
            REPORT => match self.staging.reloaded(tag, reply) {
                Some(Reloaded::Report { changed: true }) => self.decision.report_changed(),
                Some(Reloaded::Failed(failure)) => self.decision.reload_failed(failure),
                Some(Reloaded::Report { changed: false }) | None => {}
            },
            _ => {
                let ended = self.decision.apply(tag, reply, &mut self.staging);
                if ended {
                    self.source.withdraw();
                }
            }
        }
    }

    fn act(&mut self, act: Act, cx: &mut Context) {
        match act {
            Act::Add => self.source.add(),
            Act::Remove(index) => self.source.remove(index),
            Act::ReadInventory => {
                self.decision.forget();
                self.source.read(cx);
            }
            Act::Check => self.source.check(cx),
            Act::Stage => self.staging.start(&self.source, cx),
            Act::CancelStage => self.staging.cancel(),
            Act::Decide(choice) => self.decision.act(choice, &mut self.staging, cx.texts, cx),
        }
    }

    /// The files are named only while nothing is staged or being staged.
    fn is_locked(&self) -> bool {
        self.staging.is_running() || self.staging.is_staged()
    }
}
