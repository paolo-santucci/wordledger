//! A stored proposal as the contract shows it: the effective state, the stored
//! plan and the stored result.
//!
//! The plan and the result are kept as canonical JSON and are read back field
//! by field. The typed financial previews of a plan are written, never read, by
//! this version (they do not implement `Deserialize`), so a stored plan comes
//! back without them: `financial` is `None`. The owner's review compares with
//! a fresh dry run, which has them.

use serde_json::Value;
use wl_application::proposals::{Effective, ProposalRecord};
use wl_backend_api::{
    AuditEventId, BackendError, Consequence, ConsequenceCode, DeserializeOwned, OperationId, Plan,
    PlanToken, PlannedRecord, ProposalResult, ProposalView, ProvisionalNumber, RecordKind,
    RecordRef, Result,
};
use wl_domain::RecordId;

/// `record` as a view, given its effective state.
pub(super) fn view_of(record: &ProposalRecord, effective: Effective) -> Result<ProposalView> {
    let prepared = &record.prepared;
    Ok(ProposalView {
        id: prepared.id,
        revision: record.revision,
        kind: prepared.kind,
        state: effective.state,
        reason: effective.reason,
        source: prepared.source,
        created_at: prepared.created_at,
        expires_at: prepared.expires_at,
        reviewed_at: record.reviewed_at,
        executed_at: record.executed_at,
        targets: prepared.targets.clone(),
        preview: restore_plan(&prepared.plan)?,
        last_failure: record.last_failure.clone(),
        result: record.result.as_deref().map(restore_result).transpose()?,
    })
}

fn damaged<T>(value: Option<T>) -> Result<T> {
    value.ok_or(BackendError::DatasetDamaged)
}

fn operation(code: &Value) -> Result<OperationId> {
    let code = damaged(code.as_str())?;
    damaged(
        OperationId::ALL
            .iter()
            .copied()
            .find(|op| op.code() == code),
    )
}

fn field<T: DeserializeOwned>(value: &Value) -> Result<T> {
    serde_json::from_value(value.clone()).map_err(|_| BackendError::DatasetDamaged)
}

/// Every consequence a plan or a result can name, to read one back by its
/// stored name.
const CONSEQUENCES: [ConsequenceCode; 26] = [
    ConsequenceCode::RecordArchived,
    ConsequenceCode::RecordUnarchived,
    ConsequenceCode::RecordCancelled,
    ConsequenceCode::RecordCreated,
    ConsequenceCode::ValueChanged,
    ConsequenceCode::OpenItemsReferencing,
    ConsequenceCode::NumberAllocated,
    ConsequenceCode::DocumentIssued,
    ConsequenceCode::DocumentVoided,
    ConsequenceCode::JobsReserved,
    ConsequenceCode::JobsReleased,
    ConsequenceCode::BalanceChanged,
    ConsequenceCode::SharesAdjusted,
    ConsequenceCode::DraftsCreated,
    ConsequenceCode::MovementRecorded,
    ConsequenceCode::MovementReversed,
    ConsequenceCode::RateSuperseded,
    ConsequenceCode::DocumentRendered,
    ConsequenceCode::FilesCopied,
    ConsequenceCode::FilesMoved,
    ConsequenceCode::FilesLinked,
    ConsequenceCode::FoldersRenamed,
    ConsequenceCode::FilesTrashed,
    ConsequenceCode::FilesDeletedPermanently,
    ConsequenceCode::ProposalPrepared,
    ConsequenceCode::ProposalExecuted,
];

fn consequence_code(value: &Value) -> Result<ConsequenceCode> {
    let name = damaged(value.as_str())?;
    let found = CONSEQUENCES
        .iter()
        .copied()
        .find(|code| serde_json::to_value(code).is_ok_and(|stored| stored == *name));
    damaged(found)
}

fn items(value: &Value) -> Result<&Vec<Value>> {
    damaged(value.as_array())
}

pub(super) fn restore_plan(text: &str) -> Result<Plan> {
    let plan: Value = serde_json::from_str(text).map_err(|_| BackendError::DatasetDamaged)?;
    let affected = items(&plan["affected"])?
        .iter()
        .map(|record| {
            Ok(PlannedRecord {
                kind: field::<RecordKind>(&record["kind"])?,
                id: field::<RecordId>(&record["id"])?,
                code: field(&record["code"])?,
                revision: damaged(record["revision"].as_i64())?,
            })
        })
        .collect::<Result<_>>()?;
    let consequences = items(&plan["consequences"])?
        .iter()
        .map(|consequence| {
            Ok(Consequence {
                code: consequence_code(&consequence["code"])?,
                count: u32::try_from(damaged(consequence["count"].as_u64())?)
                    .map_err(|_| BackendError::DatasetDamaged)?,
            })
        })
        .collect::<Result<_>>()?;
    let provisional = items(&plan["provisional"])?
        .iter()
        .map(|number| {
            Ok(ProvisionalNumber {
                document: field::<RecordRef>(&number["document"])?,
                number: field(&number["number"])?,
            })
        })
        .collect::<Result<_>>()?;
    Ok(Plan {
        operation: operation(&plan["operation"])?,
        affected,
        consequences,
        financial: None,
        provisional,
        token: field::<PlanToken>(&plan["token"])?,
    })
}

pub(super) fn restore_result(text: &str) -> Result<ProposalResult> {
    let result: Value = serde_json::from_str(text).map_err(|_| BackendError::DatasetDamaged)?;
    Ok(ProposalResult {
        operation: operation(&result["operation"])?,
        records: field::<Vec<RecordRef>>(&result["records"])?,
        consequences: items(&result["consequences"])?
            .iter()
            .map(consequence_code)
            .collect::<Result<_>>()?,
        audit_event: field::<AuditEventId>(&result["audit_event"])?,
    })
}
