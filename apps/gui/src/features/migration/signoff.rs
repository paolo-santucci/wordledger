//! The owner's decision on a reconciliation report. Accept is bound to the hash
//! of the report on the screen and needs the word of the catalog typed in full;
//! the backend refuses a hash that is not the latest reconciliation.

use wl_backend_api::{BackendError, ReconciliationReport, Signoff};

use super::staging::Staging;
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::i18n::Catalog;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

pub(super) const SIGNOFF: &str = "migration_signoff";
pub(super) const ABANDON: &str = "migration_abandon";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Choice {
    Accept,
    Reject,
    Abandon,
}

/// How a decided run ended.
pub enum Outcome {
    /// The dataset is active; the report names the one that was kept.
    Activated(Box<wl_backend_api::ActivationReport>),
    Rejected,
    Abandoned,
}

#[derive(Default)]
enum State {
    #[default]
    Open,
    Sending {
        tag: RequestTag,
        choice: Choice,
    },
    Decided(Outcome),
}

#[derive(Default)]
pub struct Decision {
    /// What the owner typed to confirm.
    pub typed: String,
    state: State,
    failure: Option<Failure>,
}

impl Decision {
    pub fn is_sending(&self) -> bool {
        matches!(self.state, State::Sending { .. })
    }

    pub fn outcome(&self) -> Option<&Outcome> {
        match &self.state {
            State::Decided(outcome) => Some(outcome),
            _ => None,
        }
    }

    pub fn failure(&self) -> Option<Failure> {
        self.failure
    }

    fn is_open(&self) -> bool {
        matches!(self.state, State::Open)
    }

    pub fn is_confirmed(&self, texts: &'static Catalog) -> bool {
        self.typed
            .trim()
            .eq_ignore_ascii_case(texts.tr("migration.signoff.phrase"))
    }

    /// Accept needs a reconciliation without a discrepancy and the typed word.
    pub fn can_accept(&self, staging: &Staging, texts: &'static Catalog) -> bool {
        let clean = staging
            .report()
            .is_some_and(|report| !report.has_discrepancies());
        clean && self.is_confirmed(texts) && self.can_decide(staging)
    }

    /// Reject and abandon need only a run that is staged.
    pub fn can_decide(&self, staging: &Staging) -> bool {
        staging.report().is_some() && self.is_open() && !staging.is_reloading()
    }

    pub fn act(
        &mut self,
        choice: Choice,
        staging: &mut Staging,
        texts: &'static Catalog,
        cx: &mut Context,
    ) {
        let allowed = match choice {
            Choice::Accept => self.can_accept(staging, texts),
            Choice::Reject | Choice::Abandon => self.can_decide(staging),
        };
        let Some(report) = staging.report().filter(|_| allowed) else {
            return;
        };
        let request = request_of(choice, report);
        let view = if choice == Choice::Abandon {
            ABANDON
        } else {
            SIGNOFF
        };
        let tag = cx.tags.next(view);
        self.failure = None;
        self.state = State::Sending { tag, choice };
        cx.send(Command::Migration(tag, request));
    }

    /// The reply of the decision. A stale report is read again and the owner
    /// confirms the new one afresh. Whether the run ended.
    pub fn apply(
        &mut self,
        tag: RequestTag,
        result: Result<Reply, Failure>,
        staging: &mut Staging,
    ) -> bool {
        let State::Sending { tag: asked, choice } = self.state else {
            return false;
        };
        if asked != tag {
            return false;
        }
        match (choice, result) {
            (Choice::Accept, Ok(Reply::Decided(report))) => {
                self.state = State::Decided(Outcome::Activated(report));
                false
            }
            (Choice::Reject, Ok(Reply::Decided(_))) => self.end(Outcome::Rejected, staging),
            (Choice::Abandon, Ok(Reply::Abandoned)) => self.end(Outcome::Abandoned, staging),
            (_, Err(Failure::Backend(BackendError::MigrationReportStale))) => {
                self.refuse(Failure::Backend(BackendError::MigrationReportStale));
                self.typed.clear();
                staging.reload_next_frame();
                false
            }
            (_, Err(failure)) => {
                self.refuse(failure);
                false
            }
            (_, Ok(_)) => {
                self.refuse(Failure::BackendUnavailable);
                false
            }
        }
    }

    fn refuse(&mut self, failure: Failure) {
        self.failure = Some(failure);
        self.state = State::Open;
    }

    fn end(&mut self, outcome: Outcome, staging: &mut Staging) -> bool {
        staging.reset();
        self.typed.clear();
        self.state = State::Decided(outcome);
        true
    }

    /// The new report is not the one that was confirmed.
    pub fn report_changed(&mut self) {
        self.typed.clear();
    }

    pub fn reload_failed(&mut self, failure: Failure) {
        self.failure = Some(failure);
    }

    /// A new source is read: what was decided before is history.
    pub fn forget(&mut self) {
        if self
            .outcome()
            .is_some_and(|outcome| !matches!(outcome, Outcome::Activated(_)))
        {
            self.state = State::Open;
        }
    }
}

fn request_of(choice: Choice, report: &ReconciliationReport) -> Request {
    match choice {
        Choice::Abandon => Request::Abandon(report.run),
        Choice::Accept | Choice::Reject => Request::Signoff {
            run: report.run,
            report_sha256: report.report_sha256.clone(),
            decision: if choice == Choice::Accept {
                Signoff::Accept
            } else {
                Signoff::Reject
            },
        },
    }
}
