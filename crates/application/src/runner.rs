//! The use-case runner: lock, gate, transaction and audit around one operation.
//!
//! Locks and transactions are released in the reverse order of their taking. A
//! keyed write looks its key up before any plan or revision check, so a retry of
//! an applied request replays instead of being refused as stale.

use std::cell::Cell;

use wl_backend_api::{
    BackendError, BatchId, BatchItemStatus, BatchKind, CapabilityClass, Consequence, Execution,
    FieldId, FinancialPreview, IdempotencyKey, OperationId, Outcome, Plan, PlanToken,
    PlannedRecord, ProvisionalNumber, RecordKind, RequestProblem, Result, RuleViolation, Serialize,
};
use wl_domain::{CivilDate, Clock, CodeSet, IdSource, RecordId, UtcTimestamp};

use crate::{
    AccessGate, AuditAction, AuditActor, AuditEntry, AuditSeq, AuditSubject, BatchTx,
    BusinessStore, BusinessTx, CodeSeries, Fingerprinter, Grant, IdempotencyTx, LocalCalendar,
    LockKind, ProfileLock, ReferenceTx, StoredBatch, StoredBatchItem, StoredBatchRun,
    StoredIdempotency,
};

/// Audit detail of an operation that needed a confirmation.
const CONFIRMED: &str = "confirmed";
/// Audit detail of each further record an operation changed.
const AFFECTED: &str = "affected";
/// The most items one batch may hold.
const BATCH_LIMIT: usize = 500;
/// The stored status of a run that may still have items to apply.
const RUNNING: &str = "running";

/// What one operation is told about its caller and its moment.
pub struct Ctx<'a> {
    pub now: UtcTimestamp,
    /// The local calendar date of `now`.
    pub today: CivilDate,
    pub actor: AuditActor,
    pub ids: &'a dyn IdSource,
    pub grant: Grant,
    operation: OperationId,
    /// The audit detail of the operation, unless its result names another.
    detail: Option<&'static str>,
    /// The audit row of the operation, once written.
    audited: Cell<Option<(AuditSeq, AuditSubject)>>,
}

impl Ctx<'_> {
    /// Writes the audit row of the operation before its records, for those that
    /// store its number, and answers the same number to later calls. Only for
    /// work that writes. `subject` must be that of the result, which then names
    /// no detail of its own; the runner otherwise refuses to commit.
    pub fn audit_operation(
        &self,
        tx: &mut impl BusinessTx,
        subject: AuditSubject,
    ) -> Result<AuditSeq> {
        if let Some((seq, named)) = self.audited.get() {
            return if named == subject {
                Ok(seq)
            } else {
                Err(BackendError::Storage)
            };
        }
        let seq = tx.append_audit(self.entry(subject, self.detail))?;
        self.audited.set(Some((seq, subject)));
        Ok(seq)
    }

    /// Writes the row of a further record the operation changed, for one its
    /// result does not name.
    pub(crate) fn audit_affected(
        &self,
        tx: &mut impl BusinessTx,
        subject: AuditSubject,
    ) -> Result<()> {
        tx.append_audit(self.entry(subject, Some(AFFECTED)))?;
        Ok(())
    }

    /// The row of the operation, unless already written, then one for each
    /// further record. Answers the number of the first.
    fn complete_audit(&self, tx: &mut impl BusinessTx, done: &impl Audited) -> Result<AuditSeq> {
        let seq = match self.audited.get() {
            None => {
                let detail = done.detail_code().or(self.detail);
                tx.append_audit(self.entry(done.subject(), detail))?
            }
            Some((seq, named)) if named == done.subject() && done.detail_code().is_none() => seq,
            Some(_) => return Err(BackendError::Storage),
        };
        for subject in done.also_affected() {
            tx.append_audit(self.entry(subject, Some(AFFECTED)))?;
        }
        Ok(seq)
    }

    fn entry(&self, subject: AuditSubject, detail_code: Option<&'static str>) -> AuditEntry {
        let action = AuditAction::Business(self.operation);
        AuditEntry {
            subject: Some(subject),
            detail_code,
            ..AuditEntry::succeeded(self.now, self.actor, action)
        }
    }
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
    /// The further records the operation changed, each audited by itself.
    fn also_affected(&self) -> Vec<AuditSubject> {
        Vec::new()
    }
}

/// What a sensitive operation would change, as its plan reports it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PlanBody {
    pub affected: Vec<PlannedRecord>,
    pub consequences: Vec<Consequence>,
    /// The typed figures of a financial operation, bound into the token.
    pub financial: Option<FinancialPreview>,
    /// The legal numbers the documents would get. Not bound into the token.
    pub provisional: Vec<ProvisionalNumber>,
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

/// The price changes of M3 are financial too, and their screens keep speaking
/// for the owner. Any other financial operation needs its plan.
fn is_earlier_price_change(op: OperationId) -> bool {
    use OperationId as O;
    matches!(
        op,
        O::PriceCreate
            | O::PriceUpdate
            | O::PriceArchive
            | O::PriceUnarchive
            | O::PriceCopyToClient
    )
}

/// Whether a batch item failed for what it asks or what it is about, so that
/// the batch goes on. Any other failure stops the batch.
pub(crate) fn is_item_refusal(cause: &BackendError) -> bool {
    is_about_values(cause) || matches!(cause, BackendError::NotFound | BackendError::Conflict)
}

/// What a batch is, apart from its payload and its items.
pub struct BatchCommand<'a> {
    pub op: OperationId,
    pub kind: BatchKind,
    pub fields: &'a [FieldId],
    pub key: &'a IdempotencyKey,
    pub execution: Execution,
}

/// One item of a batch, in request order. `request` is the canonical JSON that
/// applying the item reads back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BatchEntry {
    /// To be applied.
    Pending(String),
    /// Reported with `reason`, a stable code, and never applied.
    Excluded {
        request: String,
        reason: &'static str,
    },
}

/// The attempts an issue renders before another issue is let win the number.
const MAX_RENDERS: u32 = 3;

/// The key and payload digest a staged issue records in its journal.
pub struct JournalRequest<'k> {
    pub key: &'k IdempotencyKey,
    pub request_sha256: String,
}

/// The journal row one attempt works on. A later attempt under the same key
/// takes the row over with a higher number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JournalEntry {
    pub id: RecordId,
    pub attempt: u32,
}

/// Why a render gave nothing to publish, with what it leaves to record.
pub struct Refusal<E> {
    pub cause: BackendError,
    pub evidence: Option<E>,
}

impl<E> From<BackendError> for Refusal<E> {
    fn from(cause: BackendError) -> Self {
        Self {
            cause,
            evidence: None,
        }
    }
}

/// The steps of an issue that renders outside the dataset lock (AD-12).
/// [`UseCase::issued`] takes the lock, the gate and a transaction around every
/// one of them except [`Issuance::render`].
pub trait Issuance<S: BusinessStore> {
    type Prepared;
    type Rendered;
    type Evidence;
    type Done: Audited;

    /// What the confirmation is bound to. Writes nothing.
    fn plan(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<PlanBody>;
    /// The records already committed under this key, if any.
    fn claim(&self, tx: &mut S::Tx<'_>, request: &JournalRequest) -> Result<Option<Vec<RecordId>>>;
    fn replay(&self, tx: &mut S::Tx<'_>, ids: &[RecordId]) -> Result<Self::Done>;
    /// Opens or resumes the journal row of this attempt.
    fn prepare(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        request: &JournalRequest,
    ) -> Result<Self::Prepared>;
    fn journal(&self, prepared: &Self::Prepared) -> JournalEntry;
    /// The slow work, with nothing held.
    fn render(
        &self,
        prepared: &Self::Prepared,
    ) -> std::result::Result<Self::Rendered, Refusal<Self::Evidence>>;
    fn rendered(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        request: &JournalRequest,
        prepared: &Self::Prepared,
        rendered: &Self::Rendered,
    ) -> Result<()>;
    /// Writes the business records. `NumberRace` rolls the whole step back and
    /// renders again.
    fn commit(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        request: &JournalRequest,
        prepared: &Self::Prepared,
        rendered: &Self::Rendered,
    ) -> Result<Self::Done>;
    /// Closes the journal row of a refused attempt.
    fn refuse(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        request: &JournalRequest,
        journal: JournalEntry,
        refusal: &Refusal<Self::Evidence>,
    ) -> Result<()>;
}

/// What the first step of an attempt found.
enum Begun<D, P> {
    Replayed(D),
    Prepared(Box<P>),
}

/// The confirmation one attempt works under.
struct Confirmed<'a, P> {
    op: OperationId,
    fields: &'a [FieldId],
    payload: &'a P,
    token: PlanToken,
    request: JournalRequest<'a>,
}

impl<P> Confirmed<'_, P> {
    fn keyed(&self) -> Keyed<'_> {
        Keyed {
            key: self.request.key,
            payload_sha256: self.request.request_sha256.clone(),
        }
    }
}

/// What an admitted confirmable operation was asked for.
enum Asked<'e> {
    Plan(Box<Plan>),
    Apply(Option<&'e PlanToken>),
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
    calendar: Box<dyn LocalCalendar>,
    ids: Box<dyn IdSource>,
    actor: AuditActor,
}

impl<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter> UseCase<S, L, G, F> {
    /// The fingerprint port, for the digests a use case binds into a cursor.
    pub fn fingerprinter(&self) -> &F {
        &self.fingerprinter
    }

    /// `actor` is the interface this runner serves; it is never a request value.
    #[expect(
        clippy::too_many_arguments,
        reason = "one argument per port of the composition root"
    )]
    pub fn new(
        store: S,
        lock: L,
        gate: G,
        fingerprinter: F,
        clock: Box<dyn Clock>,
        calendar: Box<dyn LocalCalendar>,
        ids: Box<dyn IdSource>,
        actor: AuditActor,
    ) -> Self {
        Self {
            store,
            lock,
            gate,
            fingerprinter,
            clock,
            calendar,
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
            let ctx = self.ctx(grant, op, None)?;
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
            let ctx = self.ctx(grant, op, None)?;
            self.mutate(&ctx, None, work, replay, record)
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
            let ctx = self.ctx(grant, op, None)?;
            self.mutate(&ctx, request, work, replay, |_, _, _, _| Ok(()))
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
            self.permit(op, &execution)?;
            let request = self.keyed(key, payload)?;
            let ctx = self.ctx(grant, op, Some(CONFIRMED))?;
            let token = match self.asked(&ctx, &execution, payload, &plan)? {
                Asked::Plan(shown) => return Ok(Outcome::Planned(*shown)),
                Asked::Apply(token) => token,
            };
            let checked_apply = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
                match token {
                    Some(token) => self.require_current(tx, ctx, payload, &plan, token)?,
                    None => {
                        plan(tx, ctx)?;
                    }
                }
                apply(tx, ctx)
            };
            let done = self.mutate(&ctx, request, checked_apply, replay, |_, _, _, _| Ok(()))?;
            Ok(Outcome::Applied(done))
        })
    }

    /// Runs a confirmed issue in admitted steps with the slow work between
    /// them: nothing is held while a document renders, and the gate and the
    /// plan are checked again before anything is published.
    pub fn issued<J: Issuance<S>, P: Serialize>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        key: &IdempotencyKey,
        execution: Execution,
        payload: &P,
        job: &J,
    ) -> Result<Outcome<J::Done>> {
        let plan = |tx: &mut S::Tx<'_>, ctx: &Ctx| job.plan(tx, ctx);
        let asked = self.admitted(op, fields, |grant| {
            self.permit(op, &execution)?;
            let ctx = self.ctx(grant, op, Some(CONFIRMED))?;
            self.asked(&ctx, &execution, payload, &plan)
        })?;
        let token = match asked {
            Asked::Plan(shown) => return Ok(Outcome::Planned(*shown)),
            Asked::Apply(token) => {
                token.ok_or(BackendError::InvalidRequest(RequestProblem::Confirmation))?
            }
        };
        let keyed = self.keyed_by(key, payload)?;
        let confirmed = Confirmed {
            op,
            fields,
            payload,
            token: token.clone(),
            request: JournalRequest {
                key,
                request_sha256: keyed.payload_sha256,
            },
        };
        let mut journal = None;
        let mut renders = 0;
        loop {
            renders += 1;
            let refusal = match self.attempt(&confirmed, job, &mut journal) {
                Ok(done) => return Ok(Outcome::Applied(done)),
                Err(refusal) => refusal,
            };
            if refusal.cause == BackendError::NumberRace && renders < MAX_RENDERS {
                continue;
            }
            if let Some(journal) = journal {
                // The cause is what the caller needs; a row that cannot be
                // closed now is closed by recovery.
                let _ = self.step(op, fields, |tx, ctx| {
                    job.refuse(tx, ctx, &confirmed.request, journal, &refusal)
                });
            }
            return Err(refusal.cause);
        }
    }

    /// One pass through the steps of an issue.
    fn attempt<J: Issuance<S>, P: Serialize>(
        &self,
        confirmed: &Confirmed<'_, P>,
        job: &J,
        journal: &mut Option<JournalEntry>,
    ) -> std::result::Result<J::Done, Refusal<J::Evidence>> {
        let Confirmed {
            op,
            fields,
            payload,
            ref token,
            ref request,
        } = *confirmed;
        let plan = |tx: &mut S::Tx<'_>, ctx: &Ctx| job.plan(tx, ctx);
        let begun = self.step(op, fields, |tx, ctx| {
            if let Some(first) = first_result(tx, ctx, &confirmed.keyed())? {
                return job.replay(tx, &first).map(Begun::Replayed);
            }
            if let Some(committed) = job.claim(tx, request)? {
                return job.replay(tx, &committed).map(Begun::Replayed);
            }
            self.require_current(tx, ctx, payload, &plan, token)?;
            let prepared = job.prepare(tx, ctx, request)?;
            Ok(Begun::Prepared(Box::new(prepared)))
        })?;
        let prepared = match begun {
            Begun::Replayed(done) => return Ok(done),
            Begun::Prepared(prepared) => *prepared,
        };
        *journal = Some(job.journal(&prepared));
        let rendered = job.render(&prepared)?;
        self.step(op, fields, |tx, ctx| {
            job.rendered(tx, ctx, request, &prepared, &rendered)
        })?;
        let done = self.admitted(op, fields, |grant| {
            let ctx = self.ctx(grant, op, Some(CONFIRMED))?;
            let work = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
                // Whatever moved since the render was confirmed, the plan that
                // was rendered is not the current one.
                self.require_current(tx, ctx, payload, &plan, token)
                    .map_err(|cause| match cause {
                        BackendError::Conflict => BackendError::PlanStale,
                        other => other,
                    })?;
                job.commit(tx, ctx, request, &prepared, &rendered)
            };
            let replay = |tx: &mut S::Tx<'_>, ids: &[RecordId]| job.replay(tx, ids);
            self.mutate(&ctx, Some(confirmed.keyed()), work, replay, |_, _, _, _| {
                Ok(())
            })
        })?;
        Ok(done)
    }

    /// Generation and regeneration: `prepare` reads under the lock and gate,
    /// `produce` renders with nothing held, and `commit` publishes under a new
    /// gate decision. A repeated `key` answers through `replay` without
    /// producing again.
    #[expect(
        clippy::too_many_arguments,
        reason = "the keyed contract plus the three stages"
    )]
    pub fn staged<T: Audited, P: Serialize, A, R>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        key: Option<&IdempotencyKey>,
        payload: &P,
        prepare: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<A>,
        produce: impl FnOnce(&A) -> Result<R>,
        commit: impl FnOnce(&mut S::Tx<'_>, &Ctx, A, R) -> Result<T>,
        replay: impl Fn(&mut S::Tx<'_>, &[RecordId]) -> Result<T>,
    ) -> Result<T> {
        let prepared = self.admitted(op, fields, |grant| {
            let request = self.keyed(key, payload)?;
            let ctx = self.ctx(grant, op, None)?;
            self.store.read(|tx| {
                if let Some(request) = &request
                    && let Some(first) = first_result(tx, &ctx, request)?
                {
                    return replay(tx, &first).map(Begun::Replayed);
                }
                prepare(tx, &ctx).map(|prepared| Begun::Prepared(Box::new(prepared)))
            })
        })?;
        let prepared = match prepared {
            Begun::Replayed(done) => return Ok(done),
            Begun::Prepared(prepared) => *prepared,
        };
        let produced = produce(&prepared)?;
        self.admitted(op, fields, |grant| {
            let request = self.keyed(key, payload)?;
            let ctx = self.ctx(grant, op, None)?;
            let work = |tx: &mut S::Tx<'_>, ctx: &Ctx| commit(tx, ctx, prepared, produced);
            self.mutate(&ctx, request, work, &replay, |_, _, _, _| Ok(()))
        })
    }

    /// One admitted write of a staged operation, without audit or idempotency.
    pub(crate) fn step<T>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
    ) -> Result<T> {
        self.admitted(op, fields, |grant| {
            let ctx = self.ctx(grant, op, Some(CONFIRMED))?;
            self.store.write(|tx| work(tx, &ctx))
        })
    }

    /// Runs `work`, which has effects of its own, while the permission for `op`
    /// stays in force, so that no restriction is acknowledged until it is done.
    /// `work` opens its own transactions and must be bounded. It must not come
    /// back to this caller's gate, which a waiting policy change would refuse.
    pub(crate) fn while_admitted<T>(&self, op: OperationId, work: impl FnOnce() -> T) -> Result<T> {
        self.admitted(op, &[], |_| Ok(work()))
    }

    /// A key for a request that names none, so that its journal row has one.
    pub(crate) fn fresh_key(&self) -> IdempotencyKey {
        IdempotencyKey(format!("auto-{}", self.ids.next_id()))
    }

    /// Runs a confirmed batch under one dataset lock and gate decision: one
    /// transaction checks the token and stores the run with the entries of
    /// `items`, one more applies each pending item, and a last one closes the
    /// run for `report`. An item refused for what it asks is rolled back and
    /// marked failed; any other failure stops the batch. A retry of the key
    /// applies only what is still pending, without checking the token again.
    pub fn batched<T: Audited, P: Serialize, R>(
        &self,
        command: BatchCommand<'_>,
        payload: &P,
        plan: impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
        items: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<Vec<BatchEntry>>,
        apply_item: impl Fn(&mut S::Tx<'_>, &Ctx, &StoredBatchItem) -> Result<T>,
        report: impl FnOnce(&mut S::Tx<'_>, StoredBatch) -> Result<R>,
    ) -> Result<Outcome<R>> {
        let BatchCommand {
            op,
            kind,
            fields,
            key,
            execution,
        } = command;
        self.admitted(op, fields, |grant| {
            self.permit(op, &execution)?;
            let request = self.keyed_by(key, payload)?;
            let ctx = self.ctx(grant, op, Some(CONFIRMED))?;
            let token = match self.asked(&ctx, &execution, payload, &plan)? {
                Asked::Plan(shown) => return Ok(Outcome::Planned(*shown)),
                // `permit` lets no batch run without a token.
                Asked::Apply(token) => {
                    token.ok_or(BackendError::InvalidRequest(RequestProblem::Confirmation))?
                }
            };
            let id = self.store.write(|tx| {
                if let Some(first) = first_result(tx, &ctx, &request)? {
                    return first
                        .first()
                        .map(|id| BatchId(*id))
                        .ok_or(BackendError::DatasetDamaged);
                }
                self.require_current(tx, &ctx, payload, &plan, token)?;
                let entries = items(tx, &ctx)?;
                open_run(tx, &ctx, kind, request, token, entries)
            })?;
            while self.apply_next(grant, op, id, &apply_item)? {}
            let report = self.close_run(id, report)?;
            Ok(Outcome::Applied(report))
        })
    }

    /// Applies the first pending item of `run`, or answers `false` if none is
    /// left. The status is read in the transaction that applies, so two
    /// resumptions never apply one item twice.
    fn apply_next<T: Audited>(
        &self,
        grant: Grant,
        op: OperationId,
        run: BatchId,
        apply_item: &impl Fn(&mut S::Tx<'_>, &Ctx, &StoredBatchItem) -> Result<T>,
    ) -> Result<bool> {
        let mut refused = None;
        let applied = self.store.write(|tx| {
            let Some(item) = tx.pending_items(run)?.into_iter().next() else {
                return Ok(false);
            };
            let ctx = self.ctx(grant, op, Some(CONFIRMED))?;
            let done = apply_item(tx, &ctx, &item).inspect_err(|cause| {
                if is_item_refusal(cause) {
                    refused = Some((item.clone(), *cause));
                }
            })?;
            tx.mark_item(&StoredBatchItem {
                status: BatchItemStatus::Applied.code().to_owned(),
                result_ids: Some(done.result_ids()),
                finished_at: Some(ctx.now),
                ..item
            })?;
            ctx.complete_audit(tx, &done)?;
            Ok(true)
        });
        match (applied, refused) {
            (Err(_), Some((item, cause))) => self.mark_failed(run, item, cause).map(|()| true),
            (applied, _) => applied,
        }
    }

    /// Records why the rolled back `item` failed, unless another resumption has
    /// finished it since.
    fn mark_failed(&self, run: BatchId, item: StoredBatchItem, cause: BackendError) -> Result<()> {
        let at = self.clock.now();
        self.store.write(|tx| {
            let pending = tx.pending_items(run)?;
            if !pending.iter().any(|left| left.position == item.position) {
                return Ok(());
            }
            let reason = cause.reason_code().unwrap_or(cause.code());
            tx.mark_item(&StoredBatchItem {
                status: BatchItemStatus::Failed.code().to_owned(),
                outcome_code: Some(reason.to_owned()),
                finished_at: Some(at),
                ..item
            })
        })
    }

    /// Finishes a run that has no pending item, then reports what it stored.
    fn close_run<R>(
        &self,
        id: BatchId,
        report: impl FnOnce(&mut S::Tx<'_>, StoredBatch) -> Result<R>,
    ) -> Result<R> {
        let at = self.clock.now();
        self.store.write(|tx| {
            let mut batch = tx.run(id)?.ok_or(BackendError::DatasetDamaged)?;
            if batch.run.status == RUNNING {
                tx.finish_run(id, at)?;
                batch = tx.run(id)?.ok_or(BackendError::DatasetDamaged)?;
            }
            report(tx, batch)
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

    fn ctx(
        &self,
        grant: Grant,
        operation: OperationId,
        detail: Option<&'static str>,
    ) -> Result<Ctx<'_>> {
        let now = self.clock.now();
        Ok(Ctx {
            now,
            today: self.calendar.local_date(now)?,
            actor: self.actor,
            ids: self.ids.as_ref(),
            grant,
            operation,
            detail,
            audited: Cell::new(None),
        })
    }

    /// The owner speaks only through the graphical interface and diagnostics,
    /// and confirms a financial operation or an invoice batch with its plan.
    fn permit(&self, op: OperationId, execution: &Execution) -> Result<()> {
        if !matches!(execution, Execution::Owner(_)) {
            return Ok(());
        }
        if !matches!(self.actor, AuditActor::Gui | AuditActor::Diagnostics) {
            return Err(BackendError::AccessDenied);
        }
        let planned_only = op == OperationId::BatchInvoiceCommit
            || (op.spec().capability == CapabilityClass::Financial && !is_earlier_price_change(op));
        if planned_only {
            return Err(BackendError::InvalidRequest(RequestProblem::Confirmation));
        }
        Ok(())
    }

    /// The plan to show, or the token to apply with; `None` is the owner.
    fn asked<'e, P: Serialize>(
        &self,
        ctx: &Ctx,
        execution: &'e Execution,
        payload: &P,
        plan: &impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
    ) -> Result<Asked<'e>> {
        match execution {
            // The plan finds the records and their revisions; what it would
            // refuse about the values is told after the confirmation.
            Execution::Unconfirmed => self.store.read(|tx| match plan(tx, ctx) {
                Err(cause) if !is_about_values(&cause) => Err(cause),
                _ => Err(BackendError::ConfirmationRequired),
            }),
            Execution::DryRun => self.store.read(|tx| {
                let shown = self.planned(tx, ctx, payload, plan)?;
                Ok(Asked::Plan(Box::new(shown)))
            }),
            Execution::Confirm(token) => {
                token.validate()?;
                Ok(Asked::Apply(Some(token)))
            }
            Execution::Owner(_) => Ok(Asked::Apply(None)),
        }
    }

    /// Refuses a token that the data as it is now would not give.
    fn require_current<P: Serialize>(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        payload: &P,
        plan: &impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
        token: &PlanToken,
    ) -> Result<()> {
        if self.planned(tx, ctx, payload, plan)?.token == *token {
            Ok(())
        } else {
            Err(BackendError::PlanStale)
        }
    }

    fn keyed<'k, P: Serialize>(
        &self,
        key: Option<&'k IdempotencyKey>,
        payload: &P,
    ) -> Result<Option<Keyed<'k>>> {
        key.map(|key| self.keyed_by(key, payload)).transpose()
    }

    fn keyed_by<'k, P: Serialize>(
        &self,
        key: &'k IdempotencyKey,
        payload: &P,
    ) -> Result<Keyed<'k>> {
        key.validate()?;
        Ok(Keyed {
            key,
            payload_sha256: self.fingerprinter.of(payload)?,
        })
    }

    /// One write transaction: the replay of `request`, or `work` with its
    /// idempotency record, audit rows and `record`.
    fn mutate<T: Audited>(
        &self,
        ctx: &Ctx,
        request: Option<Keyed>,
        work: impl FnOnce(&mut S::Tx<'_>, &Ctx) -> Result<T>,
        replay: impl FnOnce(&mut S::Tx<'_>, &[RecordId]) -> Result<T>,
        record: impl FnOnce(&mut S::Tx<'_>, &Ctx, &T, AuditSeq) -> Result<()>,
    ) -> Result<T> {
        self.store.write(|tx| {
            if let Some(request) = &request
                && let Some(first) = first_result(tx, ctx, request)?
            {
                return replay(tx, &first);
            }
            let done = work(tx, ctx)?;
            if let Some(request) = request {
                remember(tx, ctx, request, done.result_ids())?;
            }
            let seq = ctx.complete_audit(tx, &done)?;
            record(tx, ctx, &done, seq)?;
            Ok(done)
        })
    }

    /// The plan of the data as it is now, bound to everything it depends on.
    fn planned<P: Serialize>(
        &self,
        tx: &mut S::Tx<'_>,
        ctx: &Ctx,
        payload: &P,
        plan: &impl Fn(&mut S::Tx<'_>, &Ctx) -> Result<PlanBody>,
    ) -> Result<Plan> {
        let operation = ctx.operation;
        let PlanBody {
            affected,
            consequences,
            financial,
            provisional,
        } = plan(tx, ctx)?;
        let revisions: Vec<_> = affected
            .iter()
            .map(|record| (record.kind, record.id, record.revision))
            .collect();
        // A tuple, in this order: operation, payload, lineage, epoch, policy
        // revision, affected records, consequences, financial preview.
        let token = self.fingerprinter.of(&(
            operation,
            payload,
            tx.lineage_id()?,
            tx.epoch()?,
            ctx.grant.policy_revision,
            revisions,
            &consequences,
            &financial,
        ))?;
        Ok(Plan {
            operation,
            affected,
            consequences,
            financial: financial.map(Box::new),
            provisional,
            token: PlanToken(token),
        })
    }
}

/// The records the first request with this key produced, if it was applied.
fn first_result(
    tx: &mut impl IdempotencyTx,
    ctx: &Ctx,
    request: &Keyed,
) -> Result<Option<Vec<RecordId>>> {
    let Some(first) = tx.idempotency(ctx.actor, ctx.operation, request.key)? else {
        return Ok(None);
    };
    if first.payload_sha256 != request.payload_sha256 {
        return Err(BackendError::IdempotencyMismatch);
    }
    Ok(Some(first.result_ids))
}

fn remember(
    tx: &mut impl IdempotencyTx,
    ctx: &Ctx,
    request: Keyed,
    result_ids: Vec<RecordId>,
) -> Result<()> {
    tx.insert_idempotency(&StoredIdempotency {
        actor: ctx.actor,
        operation: ctx.operation,
        key: request.key.clone(),
        payload_sha256: request.payload_sha256,
        result_ids,
        created_at: ctx.now,
    })
}

/// Stores a new run with its items, the idempotency record and the audit row of
/// the batch. A batch with nothing to apply, or too much, is refused.
fn open_run(
    tx: &mut (impl BatchTx + BusinessTx + IdempotencyTx),
    ctx: &Ctx,
    kind: BatchKind,
    request: Keyed,
    token: &PlanToken,
    entries: Vec<BatchEntry>,
) -> Result<BatchId> {
    if entries.len() > BATCH_LIMIT {
        return Err(BackendError::Rule(RuleViolation::BatchTooLarge));
    }
    let has_work = entries
        .iter()
        .any(|entry| matches!(entry, BatchEntry::Pending(_)));
    if !has_work {
        return Err(BackendError::Rule(RuleViolation::BatchEmpty));
    }
    let id = BatchId(ctx.ids.next_id());
    let items: Vec<_> = (1..)
        .zip(entries)
        .map(|(position, entry)| stored_item(id, position, entry, ctx.now))
        .collect();
    let code = tx.allocate_code(CodeSeries::Batch, ctx.now, ctx.actor)?;
    tx.insert_run(&StoredBatchRun {
        id,
        code,
        kind: kind.code().to_owned(),
        actor: ctx.actor,
        status: RUNNING.to_owned(),
        item_count: u32::try_from(items.len()).map_err(|_| BackendError::InvalidValue)?,
        plan_token: token.0.clone(),
        created_at: ctx.now,
        finished_at: None,
        revision: 0,
    })?;
    tx.insert_items(&items)?;
    remember(tx, ctx, request, vec![id.0])?;
    let subject = AuditSubject {
        kind: RecordKind::Batch.code(),
        id: id.0,
    };
    ctx.audit_operation(tx, subject)?;
    Ok(id)
}

fn stored_item(
    run: BatchId,
    position: u32,
    entry: BatchEntry,
    now: UtcTimestamp,
) -> StoredBatchItem {
    let (status, request, reason) = match entry {
        BatchEntry::Pending(request) => (BatchItemStatus::Pending, request, None),
        BatchEntry::Excluded { request, reason } => {
            (BatchItemStatus::Excluded, request, Some(reason))
        }
    };
    StoredBatchItem {
        run,
        position,
        status: status.code().to_owned(),
        request,
        result_ids: None,
        outcome_code: reason.map(str::to_owned),
        finished_at: reason.map(|_| now),
    }
}
