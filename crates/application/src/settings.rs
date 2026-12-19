//! The business settings of a dataset: the workflow mode and the special
//! statuses, and which of those a project or job may be given.

use wl_backend_api::{
    AppliesTo, ArchivedFilter, BackendError, CatalogQuery, Coded, FieldError, FieldId, FieldReason,
    Fields, NewSpecialStatus, OperationId, Page, PageRequest, RecordKind, Result, RuleViolation,
    SpecialStatusId, SpecialStatusPatch, SpecialStatusView, StatusColour, WorkflowMode,
    WorkflowView,
};
use wl_domain::{CodeSet, RecordId};

use crate::query::{Keyset, decode_row_cursor, encode_row_cursor};
use crate::revision;
use crate::runner::{Audited, UseCase};
use crate::work_rules::workflow_mode;
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, Fingerprinter, ProfileLock, ReferenceTx,
    SettingsTx, SpecialStatusRef, StoredSettings, StoredSpecialStatus, WorkTx,
};

/// The audit subject of the settings row, identified by its dataset.
const SETTINGS_SUBJECT: &str = "business_setting";
const MAX_NAME_CHARS: usize = 512;

const COLOURS: [(StatusColour, &str); 6] = [
    (StatusColour::Amber, "amber"),
    (StatusColour::Blue, "blue"),
    (StatusColour::Green, "green"),
    (StatusColour::Red, "red"),
    (StatusColour::Violet, "violet"),
    (StatusColour::Grey, "grey"),
];
const APPLIES_TO: [(AppliesTo, &str); 3] = [
    (AppliesTo::Jobs, "jobs"),
    (AppliesTo::Projects, "projects"),
    (AppliesTo::Both, "both"),
];

/// The kind of record special statuses are being assigned to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkRecord {
    Project,
    Job,
}

impl WorkRecord {
    fn field(self) -> FieldId {
        match self {
            Self::Project => FieldId::ProjectSpecialStatuses,
            Self::Job => FieldId::JobSpecialStatuses,
        }
    }

    fn accepts(self, applies_to: AppliesTo) -> bool {
        match applies_to {
            AppliesTo::Both => true,
            AppliesTo::Jobs => self == Self::Job,
            AppliesTo::Projects => self == Self::Project,
        }
    }

    fn invalid(self, reason: FieldReason) -> BackendError {
        BackendError::Validation(FieldError {
            field: self.field(),
            reason,
        })
    }
}

/// Checks the statuses `requested` for a record that already has `held`. Those
/// it holds stay, archived or not; only new ones are checked (EC-33).
pub fn check_assignment(
    record: WorkRecord,
    held: &[SpecialStatusId],
    requested: &[SpecialStatusId],
    mut status_ref: impl FnMut(SpecialStatusId) -> Result<Option<SpecialStatusRef>>,
) -> Result<()> {
    for (position, id) in requested.iter().enumerate() {
        if requested[..position].contains(id) {
            return Err(record.invalid(FieldReason::Duplicate));
        }
        if held.contains(id) {
            continue;
        }
        let status = status_ref(*id)?.ok_or(BackendError::NotFound)?;
        if status.archived {
            return Err(BackendError::Rule(RuleViolation::ArchivedReference));
        }
        let applies_to = known(&APPLIES_TO, &status.applies_to).ok_or(BackendError::NeedsReview)?;
        if !record.accepts(applies_to) {
            return Err(record.invalid(FieldReason::OutOfRange));
        }
    }
    Ok(())
}

pub fn workflow<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
) -> Result<WorkflowView> {
    runner.read(OperationId::WorkflowGet, |tx, _| {
        let settings = tx.business_settings()?;
        workflow_view(tx, &settings)
    })
}

/// Changes which new work is allowed; no existing record is touched (FR-14).
pub fn set_workflow_mode<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    mode: WorkflowMode,
    rev: i64,
) -> Result<WorkflowView> {
    runner
        .write(
            OperationId::WorkflowSet,
            &[FieldId::WorkflowMode],
            |tx, _| {
                let mut settings = tx.business_settings()?;
                require_revision(tx.epoch()?, settings.revision, rev)?;
                // A mode this version does not know is never written over.
                workflow_mode(&settings)?;
                settings.workflow_mode = mode.code().to_owned();
                settings.revision += 1;
                tx.update_business_settings(&settings)?;
                Ok(ModeChange {
                    dataset: tx.lineage_id()?,
                    view: workflow_view(tx, &settings)?,
                })
            },
        )
        .map(|change| change.view)
}

pub fn list_special_statuses<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    query: &CatalogQuery,
    page: &PageRequest,
) -> Result<Page<SpecialStatusView>> {
    let op = OperationId::SpecialStatusList;
    runner.read(op, |tx, _| {
        let limit = page.limit()?;
        let after = match &page.cursor {
            Some(cursor) => Some(decode_row_cursor(op, cursor, |id| {
                let status = tx.special_status(SpecialStatusId(id))?;
                Ok(status.map(|status| status.name))
            })?),
            None => None,
        };
        // One row more than the page tells whether another page follows.
        let mut rows = tx.list_special_statuses(query, after.as_ref(), limit + 1)?;
        let more = rows.len() > usize::from(limit);
        rows.truncate(usize::from(limit));
        let next = match rows.last() {
            Some(last) if more => Some(encode_row_cursor(
                op,
                &name_position(&last.name, last.id.0),
            )?),
            _ => None,
        };
        let epoch = tx.epoch()?;
        let rows = rows
            .into_iter()
            .map(|status| status_view(status, epoch))
            .collect::<Result<_>>()?;
        Ok(Page {
            rows,
            next,
            total: None,
        })
    })
}

pub fn define_special_status<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    request: &NewSpecialStatus,
) -> Result<SpecialStatusView> {
    runner.write(
        OperationId::SpecialStatusDefine,
        &request.fields(),
        |tx, ctx| {
            check_name(&request.name)?;
            require_free_name(tx, &request.name)?;
            let status = StoredSpecialStatus {
                id: SpecialStatusId(ctx.ids.next_id()),
                name: request.name.clone(),
                colour: code_of(&COLOURS, request.colour)?,
                applies_to: code_of(&APPLIES_TO, request.applies_to)?,
                archived_at: None,
                created_at: ctx.now,
                revision: 0,
            };
            tx.insert_special_status(&status)?;
            status_view(status, tx.epoch()?)
        },
    )
}

pub fn update_special_status<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    id: SpecialStatusId,
    rev: i64,
    patch: &SpecialStatusPatch,
) -> Result<SpecialStatusView> {
    runner.write(
        OperationId::SpecialStatusUpdate,
        &patch.fields(),
        |tx, _| {
            let mut status = current_status(tx, id, rev)?;
            if let Some(name) = &patch.name
                && *name != status.name
            {
                check_name(name)?;
                if status.archived_at.is_none() {
                    require_free_name(tx, name)?;
                }
                status.name.clone_from(name);
            }
            if let Some(colour) = patch.colour {
                replace_code(&mut status.colour, &COLOURS, colour)?;
            }
            if let Some(applies_to) = patch.applies_to {
                replace_code(&mut status.applies_to, &APPLIES_TO, applies_to)?;
            }
            save(tx, status)
        },
    )
}

/// An archived status stays on the records that have it (EC-33).
pub fn archive_special_status<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter>(
    runner: &UseCase<S, L, G, F>,
    id: SpecialStatusId,
    rev: i64,
) -> Result<SpecialStatusView> {
    runner.write(OperationId::SpecialStatusArchive, &[], |tx, ctx| {
        let mut status = current_status(tx, id, rev)?;
        if status.archived_at.is_some() {
            return Err(BackendError::Rule(RuleViolation::InvalidTransition));
        }
        status.archived_at = Some(ctx.now);
        save(tx, status)
    })
}

struct ModeChange {
    dataset: RecordId,
    view: WorkflowView,
}

impl Audited for ModeChange {
    fn subject(&self) -> AuditSubject {
        AuditSubject {
            kind: SETTINGS_SUBJECT,
            id: self.dataset,
        }
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.dataset]
    }
}

impl Audited for SpecialStatusView {
    fn subject(&self) -> AuditSubject {
        AuditSubject {
            kind: RecordKind::SpecialStatus.code(),
            id: self.id.0,
        }
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

fn workflow_view(
    tx: &mut (impl BusinessTx + WorkTx),
    settings: &StoredSettings,
) -> Result<WorkflowView> {
    let mode: Option<WorkflowMode> = CodeSet::parse_code(&settings.workflow_mode);
    Ok(WorkflowView {
        mode: coded(mode, &settings.workflow_mode),
        revision: revision::expose(tx.epoch()?, settings.revision)?,
        projects: tx.count_projects()?,
        jobs: tx.count_jobs()?,
    })
}

fn status_view(status: StoredSpecialStatus, epoch: u32) -> Result<SpecialStatusView> {
    Ok(SpecialStatusView {
        id: status.id,
        colour: coded(known(&COLOURS, &status.colour), &status.colour),
        applies_to: coded(known(&APPLIES_TO, &status.applies_to), &status.applies_to),
        name: status.name,
        archived_at: status.archived_at,
        revision: revision::expose(epoch, status.revision)?,
    })
}

fn coded<T>(value: Option<T>, stored: &str) -> Coded<T> {
    Coded {
        needs_review: value.is_none(),
        value,
        code: stored.to_owned(),
    }
}

fn known<T: Copy>(codes: &[(T, &str)], stored: &str) -> Option<T> {
    codes
        .iter()
        .find(|(_, code)| *code == stored)
        .map(|(value, _)| *value)
}

/// The stored text of `value`, which the tables above always list.
fn code_of<T: PartialEq>(codes: &[(T, &str)], value: T) -> Result<String> {
    codes
        .iter()
        .find(|(listed, _)| *listed == value)
        .map(|(_, code)| (*code).to_owned())
        .ok_or(BackendError::InvalidValue)
}

/// Writes `value` over a stored code this version knows; an unknown one is kept.
fn replace_code<T: Copy + PartialEq>(
    stored: &mut String,
    codes: &[(T, &str)],
    value: T,
) -> Result<()> {
    known(codes, stored).ok_or(BackendError::NeedsReview)?;
    *stored = code_of(codes, value)?;
    Ok(())
}

fn require_revision(epoch: u32, stored: i64, expected: i64) -> Result<()> {
    if revision::expose(epoch, stored)? == expected {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

/// Stored verbatim: only a blank or oversize name is refused.
fn check_name(name: &str) -> Result<()> {
    let reason = if name.trim().is_empty() {
        FieldReason::Required
    } else if name.chars().count() > MAX_NAME_CHARS {
        FieldReason::TooLong
    } else {
        return Ok(());
    };
    Err(BackendError::Validation(FieldError {
        field: FieldId::SpecialStatusName,
        reason,
    }))
}

fn name_position(name: &str, id: RecordId) -> Keyset {
    Keyset {
        key: name.to_owned(),
        id,
    }
}

fn require_free_name(tx: &mut impl WorkTx, name: &str) -> Result<()> {
    let active = CatalogQuery {
        archived: ArchivedFilter::Active,
    };
    // Rows are ordered by (name, id), so the first one past the lowest id of
    // this name is its holder, if it has one.
    let from = name_position(name, RecordId::from_bytes([0; 16]));
    let next = tx.list_special_statuses(&active, Some(&from), 1)?;
    if next.iter().any(|status| status.name == name) {
        return Err(BackendError::Rule(RuleViolation::DuplicateName));
    }
    Ok(())
}

/// The status to change, if the caller saw its current revision.
fn current_status(
    tx: &mut (impl BusinessTx + WorkTx),
    id: SpecialStatusId,
    rev: i64,
) -> Result<StoredSpecialStatus> {
    let status = tx.special_status(id)?.ok_or(BackendError::NotFound)?;
    require_revision(tx.epoch()?, status.revision, rev)?;
    Ok(status)
}

fn save(
    tx: &mut (impl BusinessTx + WorkTx),
    mut status: StoredSpecialStatus,
) -> Result<SpecialStatusView> {
    status.revision += 1;
    tx.update_special_status(&status)?;
    status_view(status, tx.epoch()?)
}

#[cfg(test)]
mod tests {
    use wl_backend_api::{
        BackendError, FieldError, FieldId, FieldReason, RecordId, Result, RuleViolation,
        SpecialStatusId,
    };

    use super::*;
    use crate::SpecialStatusRef;

    const BOTH: u8 = 1;
    const JOBS: u8 = 2;
    const PROJECTS: u8 = 3;
    const ARCHIVED: u8 = 4;
    const UNKNOWN: u8 = 5;

    fn id(byte: u8) -> SpecialStatusId {
        SpecialStatusId(RecordId::from_bytes([byte; 16]))
    }

    fn stored(wanted: SpecialStatusId) -> Result<Option<SpecialStatusRef>> {
        let status = |applies_to: &str, archived| SpecialStatusRef {
            applies_to: applies_to.into(),
            archived,
        };
        let known = [BOTH, JOBS, PROJECTS, ARCHIVED, UNKNOWN];
        let byte = known.into_iter().find(|&byte| id(byte) == wanted);
        Ok(match byte.unwrap_or_default() {
            BOTH => Some(status("both", false)),
            JOBS => Some(status("jobs", false)),
            PROJECTS => Some(status("projects", false)),
            ARCHIVED => Some(status("both", true)),
            UNKNOWN => Some(status("from-the-future", false)),
            _ => None,
        })
    }

    fn check(owner: WorkRecord, held: &[u8], requested: &[u8]) -> Result<()> {
        let ids = |bytes: &[u8]| bytes.iter().copied().map(id).collect::<Vec<_>>();
        check_assignment(owner, &ids(held), &ids(requested), stored)
    }

    fn invalid(field: FieldId, reason: FieldReason) -> Result<()> {
        Err(BackendError::Validation(FieldError { field, reason }))
    }

    #[test]
    fn a_status_is_assigned_to_the_records_it_applies_to() {
        assert_eq!(check(WorkRecord::Job, &[], &[BOTH, JOBS]), Ok(()));
        assert_eq!(check(WorkRecord::Project, &[], &[BOTH, PROJECTS]), Ok(()));
        assert_eq!(
            check(WorkRecord::Job, &[], &[PROJECTS]),
            invalid(FieldId::JobSpecialStatuses, FieldReason::OutOfRange)
        );
        assert_eq!(
            check(WorkRecord::Project, &[], &[JOBS]),
            invalid(FieldId::ProjectSpecialStatuses, FieldReason::OutOfRange)
        );
    }

    #[test]
    fn an_archived_status_is_kept_but_not_newly_assigned() {
        assert_eq!(
            check(WorkRecord::Job, &[ARCHIVED], &[ARCHIVED, BOTH]),
            Ok(())
        );
        assert_eq!(
            check(WorkRecord::Job, &[], &[ARCHIVED]),
            Err(BackendError::Rule(RuleViolation::ArchivedReference))
        );
    }

    #[test]
    fn a_repeated_missing_or_unknown_status_is_refused() {
        assert_eq!(
            check(WorkRecord::Job, &[], &[BOTH, BOTH]),
            invalid(FieldId::JobSpecialStatuses, FieldReason::Duplicate)
        );
        assert_eq!(
            check(WorkRecord::Job, &[], &[99]),
            Err(BackendError::NotFound)
        );
        assert_eq!(
            check(WorkRecord::Job, &[], &[UNKNOWN]),
            Err(BackendError::NeedsReview)
        );
    }
}
