//! The effective state of a proposal, computed on every read (AD-26): what
//! was stored, compared with the dataset, the source's policy and the records
//! as they are now. Nothing is written, so a crash between a policy commit and
//! any later update cannot let a stale proposal run (EC-12).

use wl_backend_api::{BackendError, Result};
use wl_domain::proposal::{
    CurrentContext, EffectiveState, ExpectedRevision, ProposalState, StaleReason, StoredProposal,
    effective_state,
};

use super::ports::ProposalRecord;
use super::prepare::ProposalService;

/// The state a reader sees, and why when it is stale.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Effective {
    pub state: ProposalState,
    pub reason: Option<StaleReason>,
}

impl<F> ProposalService<'_, F> {
    /// Effective state of `record` now. A closed proposal is returned as stored
    /// without reading the policy. For an open one an unreadable policy is
    /// `ACCESS_DENIED`, never "allowed", and nothing is changed.
    pub fn effective(&self, record: &ProposalRecord) -> Result<Effective> {
        if !is_open(record.state) {
            return Ok(Effective {
                state: record.state,
                reason: record.reason,
            });
        }
        let prepared = &record.prepared;
        let policy = self
            .policy
            .policy(prepared.source)
            .map_err(|_| BackendError::AccessDenied)?;
        let instance = self.revisions.dataset_instance()?;
        let revisions = self.revisions.revisions(&prepared.targets)?;
        let stored = StoredProposal {
            state: record.state,
            expires_at: prepared.expires_at,
            dataset_instance: &prepared.origin_instance,
            source_policy_revision: prepared.source_policy_revision,
            expected_revisions: expected(record),
        };
        let current = CurrentContext {
            dataset_instance: &instance,
            source_mode: policy.mode,
            source_policy_revision: policy.revision,
            revisions,
        };
        Ok(match effective_state(&stored, self.clock.now(), &current) {
            EffectiveState::Stored(state) => Effective {
                state,
                reason: None,
            },
            EffectiveState::Stale(reason) => Effective {
                state: ProposalState::Stale,
                reason: Some(reason),
            },
            EffectiveState::Expired => Effective {
                state: ProposalState::Expired,
                reason: None,
            },
        })
    }
}

fn is_open(state: ProposalState) -> bool {
    matches!(state, ProposalState::Prepared | ProposalState::Approved)
}

fn expected(record: &ProposalRecord) -> Vec<ExpectedRevision> {
    record
        .prepared
        .targets
        .iter()
        .map(|target| ExpectedRevision {
            record: target.id,
            revision: target.revision,
        })
        .collect()
}
