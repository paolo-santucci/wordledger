//! The use-case runner: lock, gate, transaction and audit around one operation.
//!
//! Locks and transactions are released in the reverse order of their taking. A
//! keyed write looks its key up before any plan or revision check, so a retry of
//! an applied request replays instead of being refused as stale.

use wl_backend_api::{
    BackendError, Consequence, Execution, FieldId, IdempotencyKey, OperationId, Outcome, Plan,
    PlanToken, PlannedRecord, Result, Serialize,
};
use wl_domain::{Clock, IdSource, RecordId, UtcTimestamp};

use crate::{
    AccessGate, AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, BusinessStore,
    BusinessTx, Fingerprinter, Grant, IdempotencyTx, LockKind, ProfileLock, ReferenceTx,
    StoredIdempotency,
};

/// Audit detail of an operation that needed a confirmation.
const CONFIRMED: &str = "confirmed";

/// What one operation is told about its caller and its moment.
pub struct Ctx<'a> {
    pub now: UtcTimestamp,
    pub actor: AuditActor,
    pub ids: &'a dyn IdSource,
    pub grant: Grant,
}

/// The result of a mutation, as far as its records are concerned.
pub trait Audited {
    /// The primary record, named by the audit row.
    fn subject(&self) -> AuditSubject;
    /// The records a replay of the same request reads again.
    fn result_ids(&self) -> Vec<RecordId>;
    /// Tells apart the changes one operation can make.
    fn detail_code(&self) -> Option<&'static str> {
        None
    }
}

/// What a sensitive operation would change, as its plan reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanBody {
    pub affected: Vec<PlannedRecord>,
    pub consequences: Vec<Consequence>,
}

/// Whether a refusal is of field validation or a rule, the check that follows
/// confirmation.
fn is_about_values(cause: &BackendError) -> bool {
    matches!(
        cause,
        BackendError::Validation(_)
            | BackendError::Rule(_)
            | BackendError::InvalidValue
            | BackendError::NeedsReview
            | BackendError::ArithmeticOverflow
            | BackendError::UnknownCurrency
            | BackendError::CurrencyMismatch
    )
}

/// A keyed request: the key and the digest of the payload sent with it.
struct Keyed<'k> {
    key: &'k IdempotencyKey,
    payload_sha256: String,
}

/// Runs the operations of one interface.
pub struct UseCase<S, L, G, F> {
    store: S,
    lock: L,
    gate: G,
    fingerprinter: F,
    clock: Box<dyn Clock>,
    ids: Box<dyn IdSource>,
    actor: AuditActor,
}

impl<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter> UseCase<S, L, G, F> {
    /// `actor` is the interface this runner serves; it is never a request value.
    pub fn new(
        store: S,
        lock: L,
        gate: G,
        fingerprinter: F,
        clock: Box<dyn Clock>,
        ids: Box<dyn IdSource>,
        actor: AuditActor,
    ) -> Self {
        Self {
            store,
            lock,
            gate,
            fingerprinter,
            clock,
            ids,
            actor,
        }
    }

    /// Runs `work` over committed data.
    pub fn read<T>(
        &self,
        op: OperationId,
        work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
    ) -> Result<T> {
        self.admitted(op, &[], |grant| {
            let ctx = self.ctx(grant);
            self.store.read(|tx| work(tx, &ctx))
        })
    }

    /// Commits `work` together with its audit row, or neither.
    pub fn write<T: Audited>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
    ) -> Result<T> {
        self.write_keyed(op, fields, None, &(), work, |_, _| {
            Err(BackendError::Storage)
        })
    }

    /// As [`UseCase::write`]; `record` then stores what names the audit row of
    /// the operation, in the same transaction.
    pub fn write_recorded<T: Audited>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
        record: impl FnOnce(&mut S::Tx<'_>, &Ctx, &T, AuditSeq) -> Result<()>,
    ) -> Result<T> {
        self.admitted(op, fields, |grant| {
            let replay = |_: &mut S::Tx<'_>, _: &[RecordId]| Err(BackendError::Storage);
            self.mutate(&self.ctx(grant), op, None, None, work, replay, record)
        })
    }

    /// As [`UseCase::write`]; a repeated `key` returns what `replay` reads
    /// from the first result, without a second write or audit row.
    pub fn write_keyed<T: Audited, P: Serialize>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        key: Option<&IdempotencyKey>,
        payload: &P,
        work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
        replay: impl FnOnce(&mut S::Tx<'_>, &[RecordId]) -> Result<T>,
    ) -> Result<T> {
        self.admitted(op, fields, |grant| {
            let request = self.keyed(key, payload)?;
            let ctx = self.ctx(grant);
            self.mutate(&ctx, op, request, None, work, replay, |_, _, _, _| Ok(()))
        })
    }

    /// Runs an operation that needs a confirmation. `plan` checks that the
    /// records exist and are current before it checks values or rules, and
    /// reports what `apply` would change.
    pub fn sensitive<T: Audited, P: Serialize>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        execution: Execution,
        payload: &P,
        plan: impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
        apply: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
    ) -> Result<Outcome<T>> {
        let replay = |_: &mut S::Tx<'_>, _: &[RecordId]| Err(BackendError::Storage);
        self.sensitive_keyed(op, fields, None, execution, payload, plan, apply, replay)
    }

    /// As [`UseCase::sensitive`], with the replay of [`UseCase::write_keyed`].
    #[expect(
        clippy::too_many_arguments,
        reason = "the union of the keyed and sensitive contracts"
    )]
    pub fn sensitive_keyed<T: Audited, P: Serialize>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        key: Option<&IdempotencyKey>,
        execution: Execution,
        payload: &P,
        plan: impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
        apply: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
        replay: impl FnOnce(&mut S::Tx<'_>, &[RecordId]) -> Result<T>,
    ) -> Result<Outcome<T>> {
        self.admitted(op, fields, |grant| {
            self.permit(&execution)?;
            let request = self.keyed(key, payload)?;
            let ctx = self.ctx(grant);
            let token = match &execution {
                // The plan finds the records and their revisions; what it
                // would refuse about the values is told after the confirmation.
                Execution::Unconfirmed => {
                    return self.store.read(|tx| match plan(tx, &ctx) {
                        Err(cause) if !is_about_values(&cause) => Err(cause),
                        _ => Err(BackendError::ConfirmationRequired),
                    });
                }
                Execution::DryRun => {
                    return self.store.read(|tx| {
                        let shown = self.planned(tx, &ctx, op, payload, &plan)?;
                        Ok(Outcome::Planned(shown))
                    });
                }
                Execution::Confirm(token) => {
                    token.validate()?;
                    Some(token)
                }
                Execution::Owner(_) => None,
            };
            let checked_apply = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
                match token {
                    Some(token) => {
                        if self.planned(tx, ctx, op, payload, &plan)?.token != *token {
                            return Err(BackendError::PlanStale);
                        }
                    }
                    None => {
                        plan(tx, ctx)?;
                    }
                }
                apply(tx, ctx)
            };
            let detail = Some(CONFIRMED);
            let done = self.mutate(
                &ctx,
                op,
                request,
                detail,
                checked_apply,
                replay,
                |_, _, _, _| Ok(()),
            )?;
            Ok(Outcome::Applied(done))
        })
    }

    /// The dataset lock, then the gate, around `action`.
    fn admitted<T>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        action: impl FnOnce(Grant) -> Result<T>,
    ) -> Result<T> {
        let _held = self.lock.acquire(LockKind::DatasetShared)?;
        self.gate.guarded(op, fields, action)
    }

    fn ctx(&self, grant: Grant) -> Ctx<'_> {
        Ctx {
            now: self.clock.now(),
            actor: self.actor,
            ids: self.ids.as_ref(),
            grant,
        }
    }

    /// Only the graphical interface, and diagnostics, speak for the owner.
    fn permit(&self, execution: &Execution) -> Result<()> {
        let by_owner = matches!(self.actor, AuditActor::Gui | AuditActor::Diagnostics);
        match execution {
            Execution::Owner(_) if !by_owner => Err(BackendError::AccessDenied),
            _ => Ok(()),
        }
    }

    fn keyed<'k, P: Serialize>(
        &self,
        key: Option<&'k IdempotencyKey>,
        payload: &P,
    ) -> Result<Option<Keyed<'k>>> {
        let Some(key) = key else { return Ok(None) };
        key.validate()?;
        Ok(Some(Keyed {
            key,
            payload_sha256: self.fingerprinter.of(payload)?,
        }))
    }

    /// One write transaction: the replay of `request`, or `work` with its
    /// idempotency record, audit row and `record`.
    #[expect(
        clippy::too_many_arguments,
        reason = "the single path of every mutation"
    )]
    fn mutate<T: Audited>(
        &self,
        ctx: &Ctx,
        op: OperationId,
        request: Option<Keyed>,
        detail: Option<&'static str>,
        work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
        replay: impl FnOnce(&mut S::Tx<'_>, &[RecordId]) -> Result<T>,
        record: impl FnOnce(&mut S::Tx<'_>, &Ctx, &T, AuditSeq) -> Result<()>,
    ) -> Result<T> {
        self.store.write(|tx| {
            if let Some(request) = &request
                && let Some(first) = tx.idempotency(ctx.actor, op, request.key)?
            {
                if first.payload_sha256 != request.payload_sha256 {
                    return Err(BackendError::IdempotencyMismatch);
                }
                return replay(tx, &first.result_ids);
            }
            let done = work(tx, ctx)?;
            if let Some(request) = request {
                tx.insert_idempotency(&StoredIdempotency {
                    actor: ctx.actor,
                    operation: op,
                    key: request.key.clone(),
                    payload_sha256: request.payload_sha256,
                    result_ids: done.result_ids(),
                    created_at: ctx.now,
                })?;
            }
            let action = AuditAction::Business(op);
            let seq = tx.append_audit(AuditEntry {
                subject: Some(done.subject()),
                detail_code: done.detail_code().or(detail),
                ..AuditEntry::succeeded(ctx.now, ctx.actor, action)
            })?;
            record(tx, ctx, &done, seq)?;
            Ok(done)
        })
    }

    /// The plan of the data as it is now, bound to everything it depends on.
    fn planned<P: Serialize>(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        operation: OperationId,
        payload: &P,
        plan: &impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
    ) -> Result<Plan> {
        let PlanBody {
            affected,
            consequences,
        } = plan(tx, ctx)?;
        let revisions: Vec<_> = affected
            .iter()
            .map(|record| (record.kind, record.id, record.revision))
            .collect();
        // A tuple, in this order: operation, payload, lineage, epoch, policy
        // revision, affected records, consequences.
        let token = self.fingerprinter.of(&(
            operation,
            payload,
            tx.lineage_id()?,
            tx.epoch()?,
            ctx.grant.policy_revision,
            revisions,
            &consequences,
        ))?;
        Ok(Plan {
            operation,
            affected,
            consequences,
            token: PlanToken(token),
        })
    }
}
