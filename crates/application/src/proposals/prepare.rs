//! Prepare, approve and reject (AD-25, AD-26). The service holds only proposal
//! ports and a read-only dry run: no number allocator, ledger or business
//! writer can be reached from here. Executing is a separate use case.

use wl_backend_api::{
    AccessMode, BackendError, CreateProposal, Plan, ProposalId, RecordKind, RecordRevision, Result,
    RuleViolation,
};
use wl_domain::proposal::{ProposalState, expires_at, transition};
use wl_domain::{Clock, ExternalInterface, IdSource};

use super::codec::{canonical_text, encode_payload};
use super::ports::{
    DryRunner, NewProposal, PolicySource, ProposalRecord, ProposalStore, RevisionLookup,
    StateChange,
};
use crate::{AuditAction, AuditActor, AuditEntry, AuditSubject, Fingerprinter};
use wl_backend_api::OperationId;

pub struct ProposalService<'a, F> {
    pub store: &'a dyn ProposalStore,
    pub policy: &'a dyn PolicySource,
    pub revisions: &'a dyn RevisionLookup,
    pub dry_runner: &'a dyn DryRunner,
    pub clock: &'a dyn Clock,
    pub ids: &'a dyn IdSource,
    pub fingerprinter: &'a F,
}

impl<F: Fingerprinter> ProposalService<'_, F> {
    /// Runs the target's dry run and stores the proposal, its targets and one
    /// `proposal.create` audit row, and nothing else. The same key with the
    /// same payload returns the stored proposal; with another, it is refused.
    pub fn prepare(
        &self,
        req: &CreateProposal,
        source: ExternalInterface,
    ) -> Result<ProposalRecord> {
        req.validate()?;
        let payload = encode_payload(&req.action, self.fingerprinter)?;
        let policy = self
            .policy
            .policy(source)
            .map_err(|_| BackendError::AccessDenied)?;
        if policy.mode != AccessMode::ReadWrite {
            return Err(BackendError::AccessDenied);
        }
        if let Some(stored) = self.store.find_by_key(&req.idempotency_key)? {
            return same_request(stored, &payload.sha256);
        }
        let origin_instance = self.revisions.dataset_instance()?;
        let dry = self.dry_runner.dry_run(&req.action)?;
        let created_at = self.clock.now();
        let new = NewProposal {
            id: ProposalId(self.ids.next_id()),
            idempotency_key: req.idempotency_key.clone(),
            kind: req.action.target(),
            payload_sha256: payload.sha256,
            payload: payload.text,
            plan: canonical_text(&dry.plan)?,
            plan_sha256: dry.plan_sha256,
            source,
            source_policy_revision: policy.revision,
            origin_instance,
            note: req.note.clone(),
            created_at,
            expires_at: expires_at(created_at).ok_or(BackendError::InvalidValue)?,
            targets: targets_of(&dry.plan),
        };
        let audit = audit_of(
            created_at,
            actor_of(source),
            OperationId::ProposalCreate,
            new.id,
        );
        self.store.insert(&new, audit)
    }

    /// `prepared` to `approved`, by the owner in the graphical interface.
    pub fn approve(&self, id: ProposalId, expected_revision: i64) -> Result<ProposalRecord> {
        self.decide(
            id,
            expected_revision,
            ProposalState::Approved,
            OperationId::ProposalApprove,
        )
    }

    /// `prepared` to `rejected`, by the owner in the graphical interface.
    pub fn reject(&self, id: ProposalId, expected_revision: i64) -> Result<ProposalRecord> {
        self.decide(
            id,
            expected_revision,
            ProposalState::Rejected,
            OperationId::ProposalReject,
        )
    }

    /// The move is judged on the effective state, so a proposal that went
    /// stale or expired since it was read cannot be decided.
    fn decide(
        &self,
        id: ProposalId,
        expected_revision: i64,
        to: ProposalState,
        operation: OperationId,
    ) -> Result<ProposalRecord> {
        let record = self.store.get(id)?;
        if record.revision != expected_revision {
            return Err(BackendError::Conflict);
        }
        let effective = self.effective(&record)?;
        transition(effective.state, to)
            .map_err(|_| BackendError::Rule(RuleViolation::InvalidTransition))?;
        let at = self.clock.now();
        let change = StateChange {
            to,
            reason: None,
            at,
        };
        let audit = audit_of(at, AuditActor::Gui, operation, id);
        self.store
            .transition(id, expected_revision, &change, Some(audit))
    }
}

fn same_request(stored: ProposalRecord, payload_sha256: &str) -> Result<ProposalRecord> {
    if stored.prepared.payload_sha256 == payload_sha256 {
        Ok(stored)
    } else {
        Err(BackendError::IdempotencyMismatch)
    }
}

fn targets_of(plan: &Plan) -> Vec<RecordRevision> {
    plan.affected
        .iter()
        .map(|record| RecordRevision {
            kind: record.kind,
            id: record.id,
            revision: record.revision,
        })
        .collect()
}

fn actor_of(source: ExternalInterface) -> AuditActor {
    match source {
        ExternalInterface::Cli => AuditActor::Cli,
        ExternalInterface::Mcp => AuditActor::Mcp,
    }
}

fn audit_of(
    at: wl_domain::UtcTimestamp,
    actor: AuditActor,
    operation: OperationId,
    id: ProposalId,
) -> AuditEntry {
    AuditEntry {
        subject: Some(AuditSubject {
            kind: RecordKind::Proposal.code(),
            id: id.0,
        }),
        ..AuditEntry::succeeded(at, actor, AuditAction::Business(operation))
    }
}
