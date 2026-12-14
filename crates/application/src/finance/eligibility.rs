//! Which jobs an invoice may bill (ALG-12), and why the others are left out.

use wl_backend_api::{
    Amount, BackendError, BillableJob, BillableQuery, ClientId, ExclusionReason, JobBilling, JobId,
    OperationId, Page, PageRequest, Result, RuleViolation,
};
use wl_domain::{CodeSet, CurrencyTable, JobStatus};

use crate::runner::UseCase;
use crate::{
    AccessGate, BusinessStore, CrmTx, Fingerprinter, InvoiceTx, LegacyFinanceTx, ProfileLock,
    StoredInvoice, StoredInvoiceLine, StoredJob, StoredJobPricing, WorkTx,
};

use super::views::{created_position, filtered_page, minor};

/// Every job the filter names, with its reason when it cannot be billed. Only
/// eligible jobs are listed unless the filter includes the excluded ones.
pub fn billable_jobs<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &BillableQuery,
    page: &PageRequest,
) -> Result<Page<BillableJob>> {
    let op = OperationId::InvoiceBillableJobs;
    run.read(op, |tx, _| {
        filtered_page(
            tx,
            op,
            page,
            |tx, after, limit| {
                if query.include_excluded {
                    tx.billable_candidates(query, after, limit)
                } else {
                    tx.open_billable_candidates(query, after, limit)
                }
            },
            |job| created_position(job.created_at, job.id.0),
            |tx, job| {
                let row = billable_job(tx, job)?;
                Ok((row.eligible || query.include_excluded).then_some(row))
            },
        )
    })
}

/// The first reason, if any, that keeps `job` off an invoice of `client` in
/// `currency`. Cancellation is told before completion, which it undoes.
pub(crate) fn exclusion(
    tx: &mut (impl InvoiceTx + LegacyFinanceTx),
    job: &StoredJob,
    client: ClientId,
    currency: &str,
) -> Result<Option<ExclusionReason>> {
    use ExclusionReason as Reason;
    let status = JobStatus::parse_code(&job.status);
    let reason = if job.cancelled_at.is_some() || status == Some(JobStatus::Cancelled) {
        Reason::Cancelled
    } else if status != Some(JobStatus::Delivered) {
        Reason::NotCompleted
    } else if tx.job_billing(job.id)?.is_some() {
        Reason::AlreadyBilled
    } else if !tx.legacy_billing(job.id)?.is_empty() {
        Reason::LegacyBilled
    } else if CurrencyTable::builtin().get(&job.currency).is_err() {
        Reason::UnknownCurrency
    } else if stored_amount(job) < 0 {
        Reason::NoAmount
    } else if job.client != client {
        Reason::ClientMismatch
    } else if job.currency != currency {
        Reason::CurrencyMismatch
    } else {
        return Ok(None);
    };
    Ok(Some(reason))
}

/// The refusal of a job that was put on a draft although it cannot be billed.
pub(crate) fn refusal(reason: ExclusionReason) -> BackendError {
    use ExclusionReason as Reason;
    let rule = match reason {
        Reason::NotCompleted => RuleViolation::JobNotCompleted,
        Reason::Cancelled => RuleViolation::RecordCancelled,
        Reason::AlreadyBilled => RuleViolation::JobAlreadyBilled,
        Reason::LegacyBilled => RuleViolation::JobLegacyBilled,
        Reason::UnknownCurrency => return BackendError::UnknownCurrency,
        Reason::NoAmount => RuleViolation::JobHasNoAmount,
        Reason::ClientMismatch => RuleViolation::ClientMismatch,
        Reason::CurrencyMismatch => return BackendError::CurrencyMismatch,
        // Only a batch item can lack an amount the user has to enter.
        Reason::AmountRequired => return BackendError::InvalidValue,
    };
    BackendError::Rule(rule)
}

/// The jobs of the invoice a draft corrects that it could not take over.
pub(crate) fn left_out_of(
    tx: &mut (impl InvoiceTx + LegacyFinanceTx + WorkTx),
    draft: &StoredInvoice,
    lines: &[StoredInvoiceLine],
) -> Result<Vec<(JobId, ExclusionReason)>> {
    let Some(original) = draft.corrects.filter(|_| draft.posting.is_none()) else {
        return Ok(Vec::new());
    };
    let mut left_out = Vec::new();
    for line in tx.invoice_lines(original)? {
        if lines.iter().any(|kept| kept.job == line.job) {
            continue;
        }
        let job = tx.job(line.job)?.ok_or(BackendError::DatasetDamaged)?;
        if let Some(reason) = exclusion(tx, &job, draft.client, &draft.currency)? {
            left_out.push((job.id, reason));
        }
    }
    Ok(left_out)
}

pub(crate) fn stored_amount(job: &StoredJob) -> i64 {
    match &job.pricing {
        StoredJobPricing::Legacy { amount_minor, .. } => *amount_minor,
        StoredJobPricing::Snapshot(snapshot) => snapshot.amount_minor,
    }
}

fn billable_job(
    tx: &mut (impl CrmTx + InvoiceTx + LegacyFinanceTx),
    job: StoredJob,
) -> Result<BillableJob> {
    let reason = exclusion(tx, &job, job.client, &job.currency)?;
    let client = tx.client(job.client)?.ok_or(BackendError::DatasetDamaged)?;
    // An unknown currency has no scale to show minor units at.
    let amount: Option<Amount> = CurrencyTable::builtin()
        .get(&job.currency)
        .ok()
        .map(|currency| minor(currency, stored_amount(&job)));
    Ok(BillableJob {
        billing: billing_of(tx, job.id)?,
        job: job.id,
        code: job.code.as_str().to_owned(),
        client: job.client,
        client_name: client.name,
        project: job.project,
        currency: job.currency,
        amount,
        eligible: reason.is_none(),
        reason,
    })
}

/// The document that bills the job `id`, if any.
fn billing_of(tx: &mut (impl InvoiceTx + LegacyFinanceTx), id: JobId) -> Result<JobBilling> {
    if let Some(billing) = tx.job_billing(id)? {
        let invoice = billing.invoice;
        let posting = tx
            .invoice(invoice)?
            .ok_or(BackendError::DatasetDamaged)?
            .posting;
        return Ok(match posting {
            None => JobBilling::Draft { invoice },
            Some(posting) => JobBilling::Issued {
                invoice,
                number: posting.number.text,
            },
        });
    }
    let Some(invoice) = tx.legacy_billing(id)?.into_iter().next() else {
        return Ok(JobBilling::Unbilled);
    };
    let legacy = tx
        .legacy_invoice(invoice)?
        .ok_or(BackendError::DatasetDamaged)?;
    Ok(JobBilling::Legacy {
        invoice,
        code: legacy.code.as_str().to_owned(),
    })
}
