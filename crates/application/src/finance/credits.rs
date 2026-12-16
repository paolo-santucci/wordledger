//! Credit notes (ALG-3, ALG-7): drafts, issue with the split between the unpaid
//! balance and a refundable remainder, and void. Every figure comes from
//! `wl_domain::finance`.

use wl_backend_api::snapshot::{Decimal, Fx, InvoiceReference, Issuer, Line};
use wl_backend_api::{
    Availability, BackendError, BalanceChange, ClientId, ConsequenceCode, CreditIssuePreview,
    CreditLineView, CreditNoteId, CreditNotePatch, CreditNoteQuery, CreditNoteRow, CreditNoteView,
    CreditScope, DifferenceKind, DiscardedDraft, DocumentKind, DocumentStatus, DocumentTarget,
    Execution, FieldId, FieldReason, Fields, FinancialPreview, IdempotencyKey, InvoiceLineId,
    InvoiceTotalsView, IssueCreditNote, IssueDocumentOptions, Language, LegRole, LegView,
    NewCreditNoteDraft, OperationId, Outcome, Page, PageRequest, Patch, PlannedRecord,
    ProvisionalNumber, RecordKind, RecordRef, Result, RuleViolation, SettlementId,
    SettlementKindView, SettlementPreview, SettlementView, UnavailableReason, VoidDocument,
    VoidPreview,
};
use wl_domain::finance::codes::{CreditScopeKind, ReversalCause};
use wl_domain::finance::{
    CreditCalculation, CreditLine, CreditPosition, CreditRefundability, CreditSplit,
    CreditableComponent, CreditableInvoice, CreditableLine, Difference, Ledger, LedgerSide,
    difference_delta, settlement_difference, split_credit,
};
use wl_domain::{CivilDate, CodeSet, Currency, DomainError, Money, RecordId};

use crate::documents::RecordKey;
use crate::documents::facts::{self, CreditNoteParts, Printed, SnapshotCodec};
use crate::documents::issuance::{self, Issuable, IssuancePorts, IssueTemplates, WorkingCopies};
use crate::revision::expose;
use crate::runner::{Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, AuditSeq, AuditSubject, BusinessStore, BusinessTx, CodeSeries, CreditIssueStamp,
    CreditTx, CreditVoidStamp, Fingerprinter, InvoiceTx, LedgerRef, LedgerTx, NumberingTx,
    ProfileLock, RateTx, StoredComponent, StoredCreditLine, StoredCreditNote, StoredCreditSplit,
    StoredInvoice, StoredInvoiceLine, StoredLedger, StoredLedgerLeg, StoredLeg, StoredPosting,
    StoredReversal, StoredSettlement, StoredShareAdjustment, StoredVoid,
};

use super::invoices::{consequence, missing};
use super::numbering;
use super::views::{
    ALLOCATION_POLICY, CALC_POLICY, Changed, InvoiceAccount, Priced, amount, balance_view,
    calculated_totals, check_notes, check_reason, component_kind, component_value,
    created_position, currency, current_entries, filtered_page, invalid, invoice_ref, leg_role,
    legs, minor, number_text, posted_base, posted_number, posted_rate, posted_totals,
    priced_components, record_ref, refundability, replayed, share, status, subject, void_view,
};

pub fn list<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &CreditNoteQuery,
    page: &PageRequest,
) -> Result<Page<CreditNoteRow>> {
    let op = OperationId::CreditNoteList;
    run.read(op, |tx, ctx| {
        filtered_page(
            tx,
            op,
            page,
            |tx, after, limit| tx.list_credit_notes(query, after, limit),
            |note| created_position(note.created_at, note.id.0),
            |tx, note| row(tx, ctx, &note).map(Some),
        )
    })
}

pub fn get<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: CreditNoteId,
) -> Result<CreditNoteView> {
    run.read(OperationId::CreditNoteGet, |tx, ctx| {
        let note = tx.credit_note(id)?.ok_or(BackendError::NotFound)?;
        view(tx, ctx, note)
    })
}

pub fn create_draft<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewCreditNoteDraft,
    key: Option<&IdempotencyKey>,
) -> Result<CreditNoteView> {
    let changed = run.write_keyed(
        OperationId::CreditNoteCreateDraft,
        &request.fields(),
        key,
        request,
        |tx, ctx| {
            check_notes(FieldId::CreditNoteNotes, request.notes.as_deref())?;
            let Some(invoice) = tx.invoice(request.invoice)? else {
                return Err(missing(tx, request.invoice)?);
            };
            require_creditable(&invoice)?;
            let id = CreditNoteId(ctx.ids.next_id());
            let lines = scope_lines(tx, ctx, id, &invoice, &request.scope)?;
            let note = StoredCreditNote {
                id,
                code: tx.allocate_code(CodeSeries::CreditNote, ctx.now, ctx.actor)?,
                invoice: invoice.id,
                client: invoice.client,
                status: DocumentStatus::Draft.code().to_owned(),
                scope: scope_kind(&request.scope).code().to_owned(),
                currency: invoice.currency.clone(),
                notes: request.notes.clone(),
                posting: None,
                split: None,
                ledger_seq: 0,
                void: None,
                created_at: ctx.now,
                revision: 0,
            };
            tx.insert_credit_draft(&note)?;
            tx.replace_credit_lines(id, &lines)?;
            // Refuses what the invoice cannot be credited with.
            Figures::of_draft(tx, &note)?;
            changed_view(tx, ctx, id)
        },
        |_, ids| replayed(RecordKind::CreditNote, ids),
    )?;
    view_or_read(run, changed)
}

pub fn update_draft<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: CreditNoteId,
    rev: i64,
    patch: &CreditNotePatch,
) -> Result<CreditNoteView> {
    let changed = run.write(
        OperationId::CreditNoteUpdateDraft,
        &patch.fields(),
        |tx, ctx| {
            let mut note = draft_at(tx, id, rev)?;
            match &patch.notes {
                Patch::Keep => {}
                Patch::Clear => note.notes = None,
                Patch::Set(text) => note.notes = Some(text.clone()),
            }
            check_notes(FieldId::CreditNoteNotes, note.notes.as_deref())?;
            if let Some(scope) = &patch.scope {
                let invoice = tx
                    .invoice(note.invoice)?
                    .ok_or(BackendError::DatasetDamaged)?;
                require_creditable(&invoice)?;
                let lines = scope_lines(tx, ctx, id, &invoice, scope)?;
                note.scope = scope_kind(scope).code().to_owned();
                tx.replace_credit_lines(id, &lines)?;
                Figures::of_draft(tx, &note)?;
            }
            tx.update_credit_header(&note)?;
            bump(tx, &note)?;
            changed_view(tx, ctx, id)
        },
    )?;
    view_or_read(run, changed)
}

pub fn discard_draft<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: CreditNoteId,
    rev: i64,
) -> Result<DiscardedDraft> {
    let changed = run.write(OperationId::CreditNoteDiscardDraft, &[], |tx, _| {
        let note = draft_at(tx, id, rev)?;
        tx.delete_credit_draft(id)?;
        let view = DiscardedDraft {
            id: note_ref(&note),
            released_jobs: Vec::new(),
        };
        Ok(Changed::new(view, RecordKind::CreditNote, id.0))
    })?;
    Ok(changed.view)
}

/// Gives a credit note its legal number, freezes it and reduces what the
/// invoice still owes. It takes the invoice's rate, so it realizes no FX.
pub fn issue<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: CreditNoteId,
    rev: i64,
    request: &IssueCreditNote,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<CreditNoteView>> {
    let outcome = run.sensitive_keyed(
        OperationId::CreditNoteIssue,
        &request.fields(),
        key,
        execution,
        &(id, rev, request),
        |tx, ctx| Issue::prepare(tx, id, rev, request.issue_on)?.plan(tx, ctx),
        |tx, ctx| {
            Issue::prepare(tx, id, rev, request.issue_on)?.commit(tx, ctx)?;
            let mut changed = changed_view(tx, ctx, id)?;
            changed.affected = records_of(&changed)?;
            Ok(changed)
        },
        |_, ids| replayed(RecordKind::CreditNote, ids),
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(changed) => Outcome::Applied(view_or_read(run, changed)?),
    })
}

/// As [`issue`], with the original PDF, as
/// [`super::invoices::issue_documented`] does for an invoice.
pub fn issue_documented<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    ports: &IssuancePorts<'_, impl SnapshotCodec, impl IssueTemplates, impl WorkingCopies>,
    id: CreditNoteId,
    rev: i64,
    request: &IssueCreditNote,
    key: Option<&IdempotencyKey>,
    execution: Execution,
) -> Result<Outcome<CreditNoteView>> {
    let outcome = issuance::issue(
        run,
        ports,
        OperationId::CreditNoteIssue,
        Documented { id, rev, request },
        &request.fields(),
        key,
        execution,
        &(id, rev, request),
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied((changed, original)) => Outcome::Applied(CreditNoteView {
            original,
            ..view_or_read(run, changed)?
        }),
    })
}

/// The credit-note side of a documented issue.
struct Documented<'a> {
    id: CreditNoteId,
    rev: i64,
    request: &'a IssueCreditNote,
}

impl<S: BusinessStore> Issuable<S> for Documented<'_> {
    type Done = Changed<Option<CreditNoteView>>;

    fn record(&self) -> RecordKey {
        RecordKey {
            kind: RecordKind::CreditNote,
            id: self.id.0,
        }
    }

    fn options(&self) -> &IssueDocumentOptions {
        &self.request.document
    }

    fn client(&self, tx: &mut S::Tx<'_>) -> Result<ClientId> {
        let note = tx.credit_note(self.id)?.ok_or(BackendError::NotFound)?;
        Ok(note.client)
    }

    fn plan(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<PlanBody> {
        Issue::prepare(tx, self.id, self.rev, self.request.issue_on)?.plan(tx, ctx)
    }

    fn printed(&self, tx: &mut S::Tx<'_>, language: Language, issuer: Issuer) -> Result<Printed> {
        Issue::prepare(tx, self.id, self.rev, self.request.issue_on)?.printed(tx, language, issuer)
    }

    fn commit(&self, tx: &mut S::Tx<'_>, ctx: &Ctx) -> Result<Self::Done> {
        Issue::prepare(tx, self.id, self.rev, self.request.issue_on)?.commit(tx, ctx)?;
        let mut changed = changed_view(tx, ctx, self.id)?;
        changed.affected = records_of(&changed)?;
        Ok(changed)
    }

    fn number(&self, tx: &mut S::Tx<'_>) -> Result<String> {
        tx.credit_note(self.id)?
            .and_then(|note| note.posting)
            .map(|posting| posting.number.text)
            .ok_or(BackendError::DatasetDamaged)
    }

    fn replay(&self, _: &mut S::Tx<'_>, ids: &[RecordId]) -> Result<Self::Done> {
        replayed(RecordKind::CreditNote, ids)
    }
}

/// Voids the latest credit note of an invoice, restoring what it reduced.
pub fn void<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: CreditNoteId,
    rev: i64,
    request: &VoidDocument,
    execution: Execution,
) -> Result<Outcome<CreditNoteView>> {
    let outcome = run.sensitive(
        OperationId::CreditNoteVoid,
        &request.fields(),
        execution,
        &(id, rev, request),
        |tx, _| {
            let (note, posting) = voidable(tx, id, rev, request)?;
            let invoice = tx
                .invoice(note.invoice)?
                .ok_or(BackendError::DatasetDamaged)?;
            let currency = currency(&note.currency)?;
            Ok(PlanBody {
                affected: affected(tx, &note, &invoice)?,
                consequences: vec![
                    consequence(ConsequenceCode::DocumentVoided, 1)?,
                    consequence(ConsequenceCode::BalanceChanged, 1)?,
                ],
                financial: Some(FinancialPreview::CreditVoid(VoidPreview {
                    released_jobs: Vec::new(),
                    turnover_removed: minor(currency, posting.total_minor),
                    base_removed: amount(posted_base(&posting)?),
                })),
                provisional: Vec::new(),
            })
        },
        |tx, ctx| {
            let (note, _) = voidable(tx, id, rev, request)?;
            let audit_seq = ctx.audit_operation(tx, subject(RecordKind::CreditNote, id.0))?;
            let mut adjusted = Vec::new();
            let reduction = legs(tx, LedgerRef::CreditNote(id))?
                .into_iter()
                .find(|leg| {
                    leg.kind == SettlementKindView::CreditReduction.code() && leg.reversal.is_none()
                });
            if let Some(leg) = reduction {
                let reversal = StoredReversal {
                    id: ctx.ids.next_id(),
                    settlement: leg.settlement,
                    cause: ReversalCause::CreditVoid.code().to_owned(),
                    reason: request.reason.clone(),
                    effective_on: request.voided_on,
                    created_at: ctx.now,
                    audit_seq,
                };
                adjusted = reverse_rows(tx, ctx, &reversal)?;
            }
            let stamp = CreditVoidStamp {
                credit_note: id,
                void: StoredVoid {
                    voided_on: request.voided_on,
                    voided_at: ctx.now,
                    reason: request.reason.clone(),
                },
            };
            if !tx.mark_credit_void(&stamp)? {
                return Err(BackendError::Conflict);
            }
            bump(tx, &note)?;
            bump_invoice_of(tx, &note)?;
            let mut changed = changed_view(tx, ctx, id)?;
            changed.affected = records_of(&changed)?;
            changed.affected.extend(settlement_subjects(&adjusted));
            Ok(changed)
        },
    )?;
    Ok(match outcome {
        Outcome::Planned(plan) => Outcome::Planned(plan),
        Outcome::Applied(changed) => Outcome::Applied(view_or_read(run, changed)?),
    })
}

// Reversal rows.

/// Appends `reversal` and the share adjustments it causes on both ledgers of
/// its settlement (ALG-5, ALG-6). No posted row changes. Answers the other
/// settlements whose shares were adjusted, for the audit.
pub(crate) fn reverse_rows(
    tx: &mut impl LedgerTx,
    ctx: &Ctx,
    reversal: &StoredReversal,
) -> Result<Vec<SettlementId>> {
    let reversed = tx
        .settlement(reversal.settlement)?
        .ok_or(BackendError::DatasetDamaged)?;
    let mut adjustments = Vec::new();
    let mut adjusted = Vec::new();
    for leg in &reversed.legs {
        let ledger = tx.ledger(leg.record)?.ok_or(BackendError::DatasetDamaged)?;
        let added = retargeted(tx, ctx, &ledger, reversal)?;
        for other in &ledger.legs {
            let changed = added.iter().any(|row| row.leg == other.leg.id);
            if changed && !adjusted.contains(&other.settlement) {
                adjusted.push(other.settlement);
            }
        }
        adjustments.extend(added);
    }
    tx.insert_reversal(reversal)?;
    tx.insert_share_adjustments(&adjustments)?;
    Ok(adjusted)
}

pub(crate) fn settlement_subjects(ids: &[SettlementId]) -> impl Iterator<Item = AuditSubject> + '_ {
    ids.iter().map(|id| subject(RecordKind::Settlement, id.0))
}

fn retargeted(
    tx: &mut impl LedgerTx,
    ctx: &Ctx,
    ledger: &StoredLedger,
    reversal: &StoredReversal,
) -> Result<Vec<StoredShareAdjustment>> {
    let native = currency(&ledger.currency)?;
    let base = currency(&ledger.base_currency)?;
    let side = match ledger.owner {
        LedgerRef::Invoice(_) | LedgerRef::CreditNote(_) => LedgerSide::Document,
        LedgerRef::Payment(_) | LedgerRef::Refund(_) => LedgerSide::Cash,
    };
    let removed = ledger
        .legs
        .iter()
        .position(|leg| leg.settlement == reversal.settlement)
        .ok_or(BackendError::DatasetDamaged)?;
    let changes = Ledger::new(
        side,
        Money::from_minor(native, ledger.total_minor),
        ledger
            .base_total_minor
            .map(|total| Money::from_minor(base, total)),
    )?
    .retarget(&current_entries(&ledger.legs, native, base)?, removed)?;
    changes
        .into_iter()
        .map(|change| {
            let leg = ledger
                .legs
                .get(change.position)
                .ok_or(BackendError::DatasetDamaged)?;
            let difference_delta_minor = changed_difference(tx, leg, base, change.base_delta)?;
            Ok(StoredShareAdjustment {
                id: ctx.ids.next_id(),
                leg: leg.leg.id,
                reversal: reversal.id,
                base_delta_minor: change.base_delta.minor(),
                difference_delta_minor,
                effective_on: reversal.effective_on,
                created_at: ctx.now,
                audit_seq: reversal.audit_seq,
            })
        })
        .collect()
}

fn changed_difference(
    tx: &mut impl LedgerTx,
    leg: &StoredLedgerLeg,
    base: Currency,
    base_delta: Money,
) -> Result<Option<i64>> {
    let settlement = tx
        .settlement(leg.settlement)?
        .ok_or(BackendError::DatasetDamaged)?;
    let kind = SettlementKindView::parse_code(&settlement.kind).ok_or(BackendError::NeedsReview)?;
    let difference = Difference {
        kind: DifferenceKind::parse_code(&settlement.difference_kind)
            .ok_or(BackendError::NeedsReview)?,
        amount: Ok(settlement
            .difference_minor
            .map(|value| Money::from_minor(base, value))),
    };
    let delta = difference_delta(kind, &difference, leg_role(&leg.leg.role)?, base_delta)?;
    Ok(delta.map(Money::minor))
}

// Figures.

fn scope_kind(scope: &CreditScope) -> CreditScopeKind {
    match scope {
        CreditScope::Remainder => CreditScopeKind::Remainder,
        CreditScope::Lines(_) => CreditScopeKind::Lines,
    }
}

/// The lines a draft stores: those entered, none for the remainder.
fn scope_lines(
    tx: &mut impl InvoiceTx,
    ctx: &Ctx,
    note: CreditNoteId,
    invoice: &StoredInvoice,
    scope: &CreditScope,
) -> Result<Vec<StoredCreditLine>> {
    let CreditScope::Lines(entered) = scope else {
        return Ok(Vec::new());
    };
    if entered.is_empty() {
        return Err(BackendError::Rule(RuleViolation::DraftEmpty));
    }
    let currency = currency(&invoice.currency)?;
    let billed = tx.invoice_lines(invoice.id)?;
    let mut lines: Vec<StoredCreditLine> = Vec::with_capacity(entered.len());
    for input in entered {
        let field = FieldId::CreditNoteLines;
        if !billed.iter().any(|line| line.id == input.invoice_line) {
            return Err(BackendError::NotFound);
        }
        if lines
            .iter()
            .any(|line| line.invoice_line == input.invoice_line)
        {
            return Err(invalid(field, FieldReason::Duplicate));
        }
        let value = Money::parse(currency, &input.amount).map_err(|error| match error {
            DomainError::ExcessScale => invalid(field, FieldReason::ExcessScale),
            DomainError::Overflow => BackendError::ArithmeticOverflow,
            _ => invalid(field, FieldReason::Malformed),
        })?;
        if value.minor() <= 0 {
            return Err(invalid(field, FieldReason::NotPositive));
        }
        lines.push(StoredCreditLine {
            id: ctx.ids.next_id(),
            credit_note: note,
            invoice_line: input.invoice_line,
            amount_minor: value.minor(),
        });
    }
    Ok(lines)
}

/// What the other active credit notes of an invoice took from it.
#[derive(Default)]
struct Credited {
    lines: Vec<StoredCreditLine>,
    components: Vec<StoredComponent>,
    total_minor: Vec<i64>,
    refundable_minor: Vec<i64>,
}

impl Credited {
    fn of(tx: &mut impl CreditTx, notes: &[StoredCreditNote]) -> Result<Self> {
        let mut credited = Self::default();
        for note in notes {
            let posting = note.posting.as_ref().ok_or(BackendError::DatasetDamaged)?;
            let split = note.split.ok_or(BackendError::DatasetDamaged)?;
            credited.lines.extend(tx.credit_lines(note.id)?);
            credited.total_minor.push(posting.total_minor);
            credited.refundable_minor.push(split.refundable_minor);
        }
        Ok(credited)
    }
}

fn sum(currency: Currency, values: impl IntoIterator<Item = i64>) -> Result<Money> {
    let money = values
        .into_iter()
        .map(|value| Money::from_minor(currency, value));
    Ok(Money::checked_sum(currency, money)?)
}

/// The calculation of a draft credit note against its invoice as it stands.
struct Figures {
    currency: Currency,
    calculation: CreditCalculation,
    priced: Priced,
    /// In the order of the calculated lines.
    lines: Vec<(InvoiceLineId, String, Money)>,
    credited: Credited,
}

impl Figures {
    /// The draft against what the issued credit notes of its invoice left.
    fn of_draft(tx: &mut (impl InvoiceTx + CreditTx), note: &StoredCreditNote) -> Result<Self> {
        let invoice = tx
            .invoice(note.invoice)?
            .ok_or(BackendError::DatasetDamaged)?;
        let others = active_credits(tx, &invoice)?;
        Self::against(tx, note, &others)
    }

    /// The draft against its invoice as credited by `others`.
    fn against(
        tx: &mut (impl InvoiceTx + CreditTx),
        note: &StoredCreditNote,
        others: &[StoredCreditNote],
    ) -> Result<Self> {
        let invoice = tx
            .invoice(note.invoice)?
            .ok_or(BackendError::DatasetDamaged)?;
        let posting = invoice
            .posting
            .as_ref()
            .ok_or(BackendError::DatasetDamaged)?;
        let currency = currency(&invoice.currency)?;
        let billed = tx.invoice_lines(invoice.id)?;
        let components = tx.components(DocumentTarget::Invoice(invoice.id))?;
        let mut credited = Credited::of(tx, others)?;
        for other in others {
            let taken = tx.components(DocumentTarget::CreditNote(other.id))?;
            credited.components.extend(taken);
        }
        let lines = creditable_lines(currency, &billed, &credited)?;
        let creditable = creditable_components(currency, &components, &credited)?;
        let entered = entered_lines(tx, note, currency, &billed)?;
        let scope = match CreditScopeKind::parse_code(&note.scope) {
            Some(CreditScopeKind::Remainder) => wl_domain::finance::CreditScope::Remainder,
            Some(CreditScopeKind::Lines) => wl_domain::finance::CreditScope::Lines(&entered),
            None => return Err(BackendError::NeedsReview),
        };
        let credit_invoice = CreditableInvoice {
            total: Money::from_minor(currency, posting.total_minor),
            credited_total: sum(currency, credited.total_minor.iter().copied())?,
            lines: &lines,
            components: &creditable,
        };
        let calculation = wl_domain::finance::calculate_credit(&credit_invoice, scope)?;
        let owner = DocumentTarget::CreditNote(note.id);
        let mut priced = priced_components(&calculation.calculation, owner, &components)?;
        for component in &mut priced {
            component.source = Some(component.id);
        }
        let shown = calculation
            .lines
            .iter()
            .map(|line| {
                let billed = billed.get(line.line).ok_or(BackendError::DatasetDamaged)?;
                Ok((billed.id, billed.description.clone(), line.amount))
            })
            .collect::<Result<_>>()?;
        Ok(Self {
            currency,
            priced: Priced {
                figures: calculation.calculation.clone(),
                components: priced,
            },
            calculation,
            lines: shown,
            credited,
        })
    }

    fn total(&self) -> Money {
        self.calculation.calculation.total
    }
}

fn active_credits(
    tx: &mut impl CreditTx,
    invoice: &StoredInvoice,
) -> Result<Vec<StoredCreditNote>> {
    let mut active = Vec::new();
    for note in tx.credits_of_invoice(invoice.id)? {
        if status(&note.status)? == DocumentStatus::Issued {
            active.push(note);
        }
    }
    Ok(active)
}

fn creditable_lines(
    currency: Currency,
    billed: &[StoredInvoiceLine],
    credited: &Credited,
) -> Result<Vec<CreditableLine>> {
    billed
        .iter()
        .map(|line| {
            let taken = credited
                .lines
                .iter()
                .filter(|credit| credit.invoice_line == line.id)
                .map(|credit| credit.amount_minor);
            Ok(CreditableLine {
                amount: Money::from_minor(currency, line.amount_minor),
                credited: sum(currency, taken)?,
            })
        })
        .collect()
}

fn creditable_components(
    currency: Currency,
    components: &[StoredComponent],
    credited: &Credited,
) -> Result<Vec<CreditableComponent>> {
    components
        .iter()
        .map(|component| {
            let taken = credited
                .components
                .iter()
                .filter(|credit| credit.source == Some(component.id))
                .filter_map(|credit| credit.amount_minor);
            Ok(CreditableComponent {
                kind: component_kind(component)?,
                value: component_value(currency, component)?,
                taxable: component.taxable,
                amount: Money::from_minor(
                    currency,
                    component.amount_minor.ok_or(BackendError::DatasetDamaged)?,
                ),
                credited: sum(currency, taken)?,
            })
        })
        .collect()
}

fn entered_lines(
    tx: &mut impl CreditTx,
    note: &StoredCreditNote,
    currency: Currency,
    billed: &[StoredInvoiceLine],
) -> Result<Vec<CreditLine>> {
    tx.credit_lines(note.id)?
        .iter()
        .map(|stored| {
            let line = billed
                .iter()
                .position(|line| line.id == stored.invoice_line)
                .ok_or(BackendError::DatasetDamaged)?;
            Ok(CreditLine {
                line,
                amount: Money::from_minor(currency, stored.amount_minor),
            })
        })
        .collect()
}

// Issue.

/// The settlement a draft would post, and the balance it would leave, if it
/// were issued on `issue_on`.
pub(crate) fn preview(
    tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx + NumberingTx + RateTx),
    ctx: &Ctx,
    id: CreditNoteId,
    issue_on: CivilDate,
) -> Result<SettlementPreview> {
    let note = tx.credit_note(id)?.ok_or(BackendError::NotFound)?;
    let rev = expose(tx.epoch()?, note.revision)?;
    let issue = Issue::prepare(tx, id, rev, issue_on)?;
    let as_of = ctx.today.max(issue_on);
    let before = InvoiceAccount::read(tx, &issue.invoice, as_of)?.balance(as_of)?;
    let reduces = issue.split.reduction.minor() > 0;
    let settlement = reduces.then(|| issue.reduction_view(tx)).transpose()?;
    Ok(SettlementPreview {
        settlements: settlement.into_iter().collect(),
        adjustments: Vec::new(),
        balances: vec![BalanceChange {
            record: invoice_ref(&issue.invoice),
            before: balance_view(&before, as_of)?,
            after: issue.invoice_after(tx, as_of)?,
        }],
        unallocated_before: None,
        unallocated_after: None,
    })
}

/// What a draft credit note would print if it were issued today, for a preview.
pub(crate) fn draft_printed(
    tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx + NumberingTx + RateTx),
    id: CreditNoteId,
    today: CivilDate,
    language: Language,
    issuer: Issuer,
) -> Result<Printed> {
    let note = tx.credit_note(id)?.ok_or(BackendError::NotFound)?;
    let rev = expose(tx.epoch()?, note.revision)?;
    Issue::prepare(tx, id, rev, today)?.printed(tx, language, issuer)
}

/// An issue as it would happen now.
struct Issue {
    note: StoredCreditNote,
    invoice: StoredInvoice,
    invoice_posting: StoredPosting,
    figures: Figures,
    split: CreditSplit,
    /// The share the reduction takes of the invoice's base total.
    target_share: Option<Money>,
    issue_on: CivilDate,
    number: String,
}

impl Issue {
    fn prepare(
        tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx + NumberingTx),
        id: CreditNoteId,
        rev: i64,
        issue_on: CivilDate,
    ) -> Result<Self> {
        let note = draft_at(tx, id, rev)?;
        let invoice = tx
            .invoice(note.invoice)?
            .ok_or(BackendError::DatasetDamaged)?;
        require_creditable(&invoice)?;
        let posting = invoice
            .posting
            .clone()
            .ok_or(BackendError::DatasetDamaged)?;
        if issue_on < posting.issue_on {
            return Err(invalid(FieldId::CreditNoteIssueOn, FieldReason::DateOrder));
        }
        let figures = Figures::of_draft(tx, &note)?;
        if figures.total().minor() <= 0 {
            return Err(BackendError::Rule(RuleViolation::TotalNotPositive));
        }
        let (split, target_share) = split_of(tx, &invoice, &posting, &figures)?;
        let number = numbering::peek(tx, DocumentKind::CreditNote, note.client, issue_on)?;
        Ok(Self {
            note,
            invoice,
            invoice_posting: posting,
            figures,
            split,
            target_share,
            issue_on,
            number,
        })
    }

    /// Everything the credit note would print, with the client as frozen on the
    /// credited invoice.
    fn printed(
        self,
        tx: &mut (impl InvoiceTx + RateTx),
        language: Language,
        issuer: Issuer,
    ) -> Result<Printed> {
        let posting = &self.invoice_posting;
        let currency = self.figures.currency;
        let base = self.split.base_total.currency();
        let client = self
            .invoice
            .client_facts
            .as_ref()
            .ok_or(BackendError::DatasetDamaged)?;
        let fx = posted_rate(tx, posting)?.map(|rate| Fx {
            base_currency: rate.base_currency,
            rate: Decimal(rate.rate),
            rate_on: facts::date(rate.rate_on),
        });
        let lines = (1..)
            .zip(&self.figures.lines)
            .map(|(position, (_, description, value))| Line {
                position,
                description: description.clone(),
                quantity: None,
                unit: None,
                rate: None,
                amount: facts::money(currency, value.minor()),
            })
            .collect();
        let figures = &self.figures.calculation.calculation;
        let parts = CreditNoteParts {
            language,
            number: self.number,
            issue_on: self.issue_on,
            client,
            invoice: InvoiceReference {
                number: posting.number.text.clone(),
                issue_on: facts::date(posting.issue_on),
            },
            lines,
            figures: facts::Figures {
                currency,
                components: &self.figures.priced.components,
                net_minor: figures.net.minor(),
                tax_total_minor: figures.tax_total.minor(),
                total_minor: figures.total.minor(),
                base_total: (currency != base)
                    .then(|| facts::money(base, self.split.base_total.minor())),
                fx,
            },
            notes: self.note.notes,
        };
        Ok(facts::credit_note(issuer, parts))
    }

    fn difference(&self) -> Result<Difference> {
        Ok(settlement_difference(
            SettlementKindView::CreditReduction,
            self.target_share,
            self.split.reduction_share,
        )?)
    }

    fn plan(
        self,
        tx: &mut (impl BusinessTx + CreditTx + LedgerTx + RateTx),
        ctx: &Ctx,
    ) -> Result<PlanBody> {
        let as_of = ctx.today.max(self.issue_on);
        let preview = CreditIssuePreview {
            document: Default::default(),
            totals: calculated_totals(self.figures.currency, &self.figures.priced)?,
            base_total: amount(self.split.base_total),
            reduction: amount(self.split.reduction),
            refundable: amount(self.split.refundable),
            reduction_settlement: self.reduction_view(tx)?,
            invoice_after: self.invoice_after(tx, as_of)?,
        };
        let provisional = vec![ProvisionalNumber {
            document: note_ref(&self.note),
            number: self.number.clone(),
        }];
        Ok(PlanBody {
            affected: affected(tx, &self.note, &self.invoice)?,
            consequences: vec![
                consequence(ConsequenceCode::DocumentIssued, 1)?,
                consequence(ConsequenceCode::NumberAllocated, 1)?,
                consequence(ConsequenceCode::BalanceChanged, 1)?,
            ],
            financial: Some(FinancialPreview::CreditIssue(Box::new(preview))),
            provisional,
        })
    }

    /// The reduction settlement as it would be posted; without legs when the
    /// whole credit is refundable.
    fn reduction_view(&self, tx: &mut impl RateTx) -> Result<SettlementView> {
        let difference = self.difference()?;
        let reduces = self.split.reduction.minor() > 0;
        let base = self.split.base_total.currency();
        let posted = match difference.amount {
            Ok(Some(value)) if reduces => Availability::Available(amount(value)),
            _ => Availability::Unavailable(UnavailableReason::NotApplicable),
        };
        let mut preview_legs = Vec::new();
        if reduces {
            let sides = [
                (
                    LegRole::Target,
                    invoice_ref(&self.invoice),
                    self.invoice.ledger_seq,
                    self.target_share,
                ),
                (
                    LegRole::Source,
                    note_ref(&self.note),
                    self.note.ledger_seq,
                    self.split.reduction_share,
                ),
            ];
            for (role, record, last_seq, taken) in sides {
                let value = share(base, taken.map(Money::minor));
                preview_legs.push(LegView {
                    role,
                    record,
                    seq: u32::try_from(last_seq + 1).map_err(|_| BackendError::InvalidValue)?,
                    amount: amount(self.split.reduction),
                    posted_share: value.clone(),
                    effective_share: value,
                });
            }
        }
        Ok(SettlementView {
            id: None,
            kind: SettlementKindView::CreditReduction,
            client: self.note.client,
            effective_on: self.issue_on,
            legs: preview_legs,
            difference_kind: if reduces {
                difference.kind
            } else {
                DifferenceKind::NoDifference
            },
            posted_difference: posted.clone(),
            effective_difference: posted,
            implied_rate: None,
            rates: posted_rate(tx, &self.invoice_posting)?
                .into_iter()
                .collect(),
            policy: ALLOCATION_POLICY.to_owned(),
            reason: None,
            reversal: None,
            adjustments: Vec::new(),
        })
    }

    fn invoice_after(
        &self,
        tx: &mut (impl CreditTx + LedgerTx),
        as_of: CivilDate,
    ) -> Result<wl_backend_api::BalanceView> {
        let mut account = InvoiceAccount::read(tx, &self.invoice, as_of)?;
        if self.split.reduction.minor() > 0 {
            account.legs.push(StoredLedgerLeg {
                leg: StoredLeg {
                    id: RecordId::from_bytes([0; 16]),
                    role: LegRole::Target.code().to_owned(),
                    record: LedgerRef::Invoice(self.invoice.id),
                    seq: self.invoice.ledger_seq + 1,
                    currency: self.invoice.currency.clone(),
                    amount_minor: self.split.reduction.minor(),
                    base_minor: self.target_share.map(Money::minor),
                },
                settlement: SettlementId(RecordId::from_bytes([0; 16])),
                kind: SettlementKindView::CreditReduction.code().to_owned(),
                effective_on: self.issue_on,
                reversal: None,
                adjustments: Vec::new(),
            });
        }
        account.credits.push(CreditRefundability {
            refundable: self.split.refundable,
            unrefunded: self.split.refundable,
        });
        balance_view(&account.balance(as_of)?, as_of)
    }

    fn commit(
        self,
        tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx + NumberingTx),
        ctx: &Ctx,
    ) -> Result<()> {
        let id = self.note.id;
        let document = subject(RecordKind::CreditNote, id.0);
        let audit_seq = ctx.audit_operation(tx, document)?;
        let number = numbering::allocate(
            tx,
            ctx,
            DocumentKind::CreditNote,
            self.note.client,
            self.issue_on,
            document,
        )?;
        self.freeze_content(tx, ctx)?;
        if self.split.reduction.minor() > 0 {
            self.post_reduction(tx, ctx, audit_seq)?;
        }
        let figures = &self.figures.calculation.calculation;
        let posted = &self.invoice_posting;
        let stamp = CreditIssueStamp {
            credit_note: id,
            posting: StoredPosting {
                number: posted_number(&number.number, number.id),
                issue_on: self.issue_on,
                issued_at: ctx.now,
                lines_total_minor: figures.lines_total.minor(),
                net_minor: figures.net.minor(),
                tax_basis_minor: figures.tax_basis.minor(),
                tax_total_minor: figures.tax_total.minor(),
                total_minor: figures.total.minor(),
                base_total_minor: self.split.base_total.minor(),
                calc_policy: CALC_POLICY.to_owned(),
                ..posted.clone()
            },
            split: StoredCreditSplit {
                reduction_minor: self.split.reduction.minor(),
                refundable_minor: self.split.refundable.minor(),
                credit_seq: self.invoice.credit_seq + 1,
            },
        };
        if !tx.mark_credit_issued(&stamp)? {
            return Err(BackendError::Rule(RuleViolation::NotADraft));
        }
        bump(tx, &self.note)?;
        bump_invoice_of(tx, &self.note)
    }

    /// The lines and components the issued credit note keeps, written while it
    /// is still a draft.
    fn freeze_content(&self, tx: &mut (impl InvoiceTx + CreditTx), ctx: &Ctx) -> Result<()> {
        let id = self.note.id;
        let lines: Vec<_> = self
            .figures
            .lines
            .iter()
            .map(|(invoice_line, _, value)| StoredCreditLine {
                id: ctx.ids.next_id(),
                credit_note: id,
                invoice_line: *invoice_line,
                amount_minor: value.minor(),
            })
            .collect();
        tx.replace_credit_lines(id, &lines)?;
        let components: Vec<_> = self
            .figures
            .priced
            .components
            .iter()
            .map(|component| StoredComponent {
                id: ctx.ids.next_id(),
                ..component.clone()
            })
            .collect();
        tx.replace_components(DocumentTarget::CreditNote(id), &components)
    }

    fn post_reduction(&self, tx: &mut impl LedgerTx, ctx: &Ctx, audit_seq: AuditSeq) -> Result<()> {
        let difference = self.difference()?;
        let sides = [
            (
                LegRole::Target,
                LedgerRef::Invoice(self.invoice.id),
                self.target_share,
            ),
            (
                LegRole::Source,
                LedgerRef::CreditNote(self.note.id),
                self.split.reduction_share,
            ),
        ];
        let mut posted = Vec::with_capacity(sides.len());
        for (role, record, taken) in sides {
            posted.push(StoredLeg {
                id: ctx.ids.next_id(),
                role: role.code().to_owned(),
                record,
                seq: tx.next_seq(record)?,
                currency: self.note.currency.clone(),
                amount_minor: self.split.reduction.minor(),
                base_minor: taken.map(Money::minor),
            });
        }
        tx.insert_settlement(&StoredSettlement {
            id: SettlementId(ctx.ids.next_id()),
            kind: SettlementKindView::CreditReduction.code().to_owned(),
            client: self.note.client,
            effective_on: self.issue_on,
            base_currency: self.invoice_posting.base_currency.clone(),
            difference_kind: difference.kind.code().to_owned(),
            difference_minor: difference.amount.ok().flatten().map(Money::minor),
            implied_rate: None,
            policy: ALLOCATION_POLICY.to_owned(),
            reason: None,
            created_at: ctx.now,
            audit_seq,
            legs: posted,
        })
    }
}

/// The split of a credit total against the invoice as it stands, and the share
/// of the invoice base its reduction takes.
fn split_of(
    tx: &mut impl LedgerTx,
    invoice: &StoredInvoice,
    posting: &StoredPosting,
    figures: &Figures,
) -> Result<(CreditSplit, Option<Money>)> {
    let currency = figures.currency;
    let total = Money::from_minor(currency, posting.total_minor);
    let base_total = posted_base(posting)?;
    let stored = legs(tx, LedgerRef::Invoice(invoice.id))?;
    let entries = current_entries(&stored, currency, base_total.currency())?;
    let active = || {
        stored
            .iter()
            .zip(&entries)
            .filter(|(_, entry)| entry.active)
    };
    let consumed = Money::checked_sum(currency, active().map(|(_, entry)| entry.amount))?;
    let paid = active()
        .filter(|(leg, _)| leg.kind == SettlementKindView::PaymentAllocation.code())
        .map(|(_, entry)| entry.amount);
    let position = CreditPosition {
        invoice_total: total,
        invoice_base: base_total,
        prior_credits: sum(currency, figures.credited.total_minor.iter().copied())?,
        outstanding: total.checked_sub(consumed)?,
        cash_received: Money::checked_sum(currency, paid)?,
        refundable_granted: sum(currency, figures.credited.refundable_minor.iter().copied())?,
    };
    let split = split_credit(figures.total(), &position)?;
    let target_share = if split.reduction.minor() > 0 {
        Ledger::new(LedgerSide::Document, total, Some(base_total))?
            .append(&entries, split.reduction)?
    } else {
        None
    };
    Ok((split, target_share))
}

// Records.

fn require_creditable(invoice: &StoredInvoice) -> Result<()> {
    let rule = match status(&invoice.status)? {
        DocumentStatus::Issued => return Ok(()),
        DocumentStatus::Draft => RuleViolation::DocumentNotIssued,
        DocumentStatus::Void => RuleViolation::DocumentVoid,
    };
    Err(BackendError::Rule(rule))
}

/// The credit note named by a write, at the revision its caller read.
fn current(
    tx: &mut (impl BusinessTx + CreditTx),
    id: CreditNoteId,
    rev: i64,
) -> Result<StoredCreditNote> {
    let note = tx.credit_note(id)?.ok_or(BackendError::NotFound)?;
    if expose(tx.epoch()?, note.revision)? != rev {
        return Err(BackendError::Conflict);
    }
    Ok(note)
}

fn draft_at(
    tx: &mut (impl BusinessTx + CreditTx),
    id: CreditNoteId,
    rev: i64,
) -> Result<StoredCreditNote> {
    let note = current(tx, id, rev)?;
    if status(&note.status)? != DocumentStatus::Draft {
        return Err(BackendError::Rule(RuleViolation::NotADraft));
    }
    Ok(note)
}

/// An issued credit note that is the latest of its invoice and not refunded.
fn voidable(
    tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx),
    id: CreditNoteId,
    rev: i64,
    request: &VoidDocument,
) -> Result<(StoredCreditNote, StoredPosting)> {
    let note = current(tx, id, rev)?;
    match status(&note.status)? {
        DocumentStatus::Draft => {
            return Err(BackendError::Rule(RuleViolation::DocumentNotIssued));
        }
        DocumentStatus::Void => return Err(BackendError::Rule(RuleViolation::DocumentVoid)),
        DocumentStatus::Issued => {}
    }
    let posting = note.posting.clone().ok_or(BackendError::DatasetDamaged)?;
    let split = note.split.ok_or(BackendError::DatasetDamaged)?;
    check_reason(FieldId::DocumentVoidReason, &request.reason)?;
    if request.voided_on < posting.issue_on {
        return Err(invalid(FieldId::DocumentVoidedOn, FieldReason::DateOrder));
    }
    let invoice = tx
        .invoice(note.invoice)?
        .ok_or(BackendError::DatasetDamaged)?;
    let later = active_credits(tx, &invoice)?.iter().any(|other| {
        other
            .split
            .is_some_and(|other| other.credit_seq > split.credit_seq)
    });
    if later {
        return Err(BackendError::Rule(RuleViolation::CreditVoidOrder));
    }
    let refunded = legs(tx, LedgerRef::CreditNote(id))?.iter().any(|leg| {
        leg.kind == SettlementKindView::RefundAllocation.code() && leg.reversal.is_none()
    });
    if refunded {
        return Err(BackendError::Rule(RuleViolation::VoidBlocked));
    }
    Ok((note, posting))
}

fn bump(tx: &mut impl CreditTx, note: &StoredCreditNote) -> Result<()> {
    if tx.bump_credit(note.id, note.revision)? {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

fn bump_invoice_of(tx: &mut impl InvoiceTx, note: &StoredCreditNote) -> Result<()> {
    let invoice = tx
        .invoice(note.invoice)?
        .ok_or(BackendError::DatasetDamaged)?;
    if tx.bump_invoice(invoice.id, invoice.revision)? {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

fn affected(
    tx: &mut impl BusinessTx,
    note: &StoredCreditNote,
    invoice: &StoredInvoice,
) -> Result<Vec<PlannedRecord>> {
    let epoch = tx.epoch()?;
    Ok(vec![
        PlannedRecord {
            kind: RecordKind::CreditNote,
            id: note.id.0,
            code: Some(note.code.as_str().to_owned()),
            revision: expose(epoch, note.revision)?,
        },
        PlannedRecord {
            kind: RecordKind::Invoice,
            id: invoice.id.0,
            code: Some(invoice.code.as_str().to_owned()),
            revision: expose(epoch, invoice.revision)?,
        },
    ])
}

// Views.

fn note_ref(note: &StoredCreditNote) -> RecordRef {
    RecordRef {
        code: Some(note.code.as_str().to_owned()),
        number: number_text(note.posting.as_ref()),
        ..record_ref(RecordKind::CreditNote, note.id.0)
    }
}

fn row(
    tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx),
    ctx: &Ctx,
    note: &StoredCreditNote,
) -> Result<CreditNoteRow> {
    let currency = currency(&note.currency)?;
    let invoice = tx
        .invoice(note.invoice)?
        .ok_or(BackendError::DatasetDamaged)?;
    let posting = note.posting.as_ref();
    let total = match posting {
        Some(posting) => Some(minor(currency, posting.total_minor)),
        // A draft its invoice can no longer take is listed without a total.
        None => Figures::of_draft(tx, note)
            .ok()
            .map(|figures| amount(figures.total())),
    };
    let unrefunded = match status(&note.status)? {
        DocumentStatus::Issued => refundability(tx, note, ctx.today)?,
        _ => None,
    };
    Ok(CreditNoteRow {
        id: note_ref(note),
        invoice: invoice_ref(&invoice),
        client: note.client,
        status: status(&note.status)?,
        issue_on: posting.map(|posting| posting.issue_on),
        total,
        reduction: note
            .split
            .map(|split| minor(currency, split.reduction_minor)),
        refundable: note
            .split
            .map(|split| minor(currency, split.refundable_minor)),
        unrefunded: unrefunded.map(|credit| amount(credit.unrefunded)),
        revision: expose(tx.epoch()?, note.revision)?,
    })
}

fn view(
    tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx + RateTx),
    ctx: &Ctx,
    note: StoredCreditNote,
) -> Result<CreditNoteView> {
    let currency = currency(&note.currency)?;
    let (totals, lines) = match &note.posting {
        Some(posting) => {
            let components = tx.components(DocumentTarget::CreditNote(note.id))?;
            let billed = tx.invoice_lines(note.invoice)?;
            let lines = tx
                .credit_lines(note.id)?
                .into_iter()
                .map(|line| {
                    let billed = billed
                        .iter()
                        .find(|billed| billed.id == line.invoice_line)
                        .ok_or(BackendError::DatasetDamaged)?;
                    Ok(CreditLineView {
                        invoice_line: line.invoice_line,
                        description: billed.description.clone(),
                        amount: minor(currency, line.amount_minor),
                    })
                })
                .collect::<Result<Vec<_>>>()?;
            (posted_totals(currency, posting, &components)?, lines)
        }
        None => draft_content(tx, &note, currency)?,
    };
    let mut reduction_settlement = None;
    let mut refunds = Vec::new();
    let mut void_blockers = Vec::new();
    for leg in legs(tx, LedgerRef::CreditNote(note.id))? {
        let settlement = record_ref(RecordKind::Settlement, leg.settlement.0);
        if leg.kind == SettlementKindView::CreditReduction.code() {
            reduction_settlement = Some(settlement);
            continue;
        }
        if leg.reversal.is_none() {
            void_blockers.push(settlement);
            refunds.extend(refund_of(tx, leg.settlement)?);
        }
    }
    let posting = note.posting.as_ref();
    Ok(CreditNoteView {
        original: None,
        row: row(tx, ctx, &note)?,
        code: note.code.as_str().to_owned(),
        number: number_text(posting),
        scope: CreditScopeKind::parse_code(&note.scope).ok_or(BackendError::NeedsReview)?,
        lines,
        totals,
        base_total: posting.map(posted_base).transpose()?.map(amount),
        rate: match posting {
            Some(posting) => posted_rate(tx, posting)?,
            None => None,
        },
        reduction_settlement,
        refunds,
        void: note.void.as_ref().map(void_view),
        void_blockers,
    })
}

/// The totals and lines a draft reads with. Other credit notes issued since it
/// was written may have left it no room: it is then shown as entered, or as
/// empty when it took whatever was left, so that it can still be opened,
/// changed or discarded. Issue refuses it.
fn draft_content(
    tx: &mut (impl InvoiceTx + CreditTx),
    note: &StoredCreditNote,
    currency: Currency,
) -> Result<(InvoiceTotalsView, Vec<CreditLineView>)> {
    let figures = match Figures::of_draft(tx, note) {
        Err(BackendError::Rule(RuleViolation::CreditNothingLeft)) => {
            return Ok((empty_totals(currency), Vec::new()));
        }
        Err(BackendError::Rule(
            RuleViolation::CreditLineExceeded | RuleViolation::CreditExceedsInvoice,
        )) => Figures::against(tx, note, &[])?,
        figures => figures?,
    };
    let lines = figures
        .lines
        .iter()
        .map(|(invoice_line, description, value)| CreditLineView {
            invoice_line: *invoice_line,
            description: description.clone(),
            amount: amount(*value),
        })
        .collect();
    Ok((calculated_totals(currency, &figures.priced)?, lines))
}

fn empty_totals(currency: Currency) -> InvoiceTotalsView {
    let zero = || minor(currency, 0);
    InvoiceTotalsView {
        lines_total: zero(),
        components: Vec::new(),
        net: zero(),
        tax_basis: zero(),
        tax_total: zero(),
        total: zero(),
        calc_policy: CALC_POLICY.to_owned(),
    }
}

/// The refund a refund allocation pays from.
fn refund_of(tx: &mut impl LedgerTx, settlement: SettlementId) -> Result<Option<RecordRef>> {
    let settlement = tx
        .settlement(settlement)?
        .ok_or(BackendError::DatasetDamaged)?;
    Ok(settlement.legs.iter().find_map(|leg| match leg.record {
        LedgerRef::Refund(id) => Some(record_ref(RecordKind::Refund, id.0)),
        _ => None,
    }))
}

fn changed_view(
    tx: &mut (impl BusinessTx + InvoiceTx + CreditTx + LedgerTx + RateTx),
    ctx: &Ctx,
    id: CreditNoteId,
) -> Result<Changed<Option<CreditNoteView>>> {
    let note = tx.credit_note(id)?.ok_or(BackendError::DatasetDamaged)?;
    let view = view(tx, ctx, note)?;
    Ok(Changed::new(Some(view), RecordKind::CreditNote, id.0))
}

/// What issuing or voiding a credit note also writes or changes: its invoice
/// and the settlement of its reduction, if it reduced anything.
fn records_of(changed: &Changed<Option<CreditNoteView>>) -> Result<Vec<AuditSubject>> {
    let view = changed.view.as_ref().ok_or(BackendError::DatasetDamaged)?;
    let mut records = vec![subject(RecordKind::Invoice, view.row.invoice.id)];
    let reduction = view.reduction_settlement.iter();
    records.extend(reduction.map(|settlement| subject(RecordKind::Settlement, settlement.id)));
    Ok(records)
}

fn view_or_read<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    changed: Changed<Option<CreditNoteView>>,
) -> Result<CreditNoteView> {
    match changed.view {
        Some(view) => Ok(view),
        None => get(run, CreditNoteId(changed.subject.id)),
    }
}
