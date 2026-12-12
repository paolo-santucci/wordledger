//! Projects and their lifecycle.
//!
//! The workflow mode is checked only for a new project: updates, completion,
//! reopening and cancelling work in every mode (FR-16). A cancelled project is
//! final.

use wl_backend_api::{
    BackendError, CivilDateTime, ClientId, Coded, Consequence, ConsequenceCode, Execution,
    FieldError, FieldId, FieldReason, Fields, IdempotencyKey, NewProject, OperationId, Outcome,
    Page, PageRequest, Patch, PlannedRecord, ProjectId, ProjectPatch, ProjectQuery, ProjectRow,
    ProjectView, RecordKind, Result, RuleViolation, SpecialStatusId, WorkStatus,
};
use wl_domain::{CodeSet, RecordId};

use crate::query::{Keyset, decode_cursor, encode_cursor};
use crate::revision::expose;
use crate::runner::{Audited, Ctx, PlanBody, UseCase};
use crate::settings::{WorkRecord, check_assignment};
use crate::work_rules::{check_new_project, check_new_work_client, workflow_mode};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, CodeSeries, Fingerprinter, ProfileLock,
    ReferenceTx, SettingsTx, StatusOwner, StoredProject, WorkTx,
};

const NAME_CHARS: usize = 512;
const DESCRIPTION_CHARS: usize = 65_536;

pub fn list_projects<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    query: &ProjectQuery,
    page: &PageRequest,
) -> Result<Page<ProjectRow>> {
    let op = OperationId::ProjectList;
    run.read(op, |tx, _| {
        let limit = page.limit()?;
        let after = page
            .cursor
            .as_ref()
            .map(|cursor| decode_cursor(op, cursor))
            .transpose()?;
        // One row more than the page tells whether another page follows.
        let mut projects = tx.list_projects(query, after.as_ref(), limit + 1)?;
        let more = projects.len() > usize::from(limit);
        projects.truncate(usize::from(limit));
        let next = projects
            .last()
            .filter(|_| more)
            .map(|last| encode_cursor(op, &position(last)))
            .transpose()?;
        let epoch = tx.epoch()?;
        let rows = projects
            .into_iter()
            .map(|project| project_row(project, epoch))
            .collect::<Result<_>>()?;
        Ok(Page { rows, next })
    })
}

pub fn project<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ProjectId,
) -> Result<ProjectView> {
    run.read(OperationId::ProjectGet, |tx, _| {
        let stored = stored_project(tx, id)?;
        project_view(tx, stored)
    })
}

pub fn create_project<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    request: &NewProject,
    key: Option<&IdempotencyKey>,
) -> Result<ProjectView> {
    run.write_keyed(
        OperationId::ProjectCreate,
        &request.fields(),
        key,
        request,
        |tx, ctx| insert_project(tx, ctx, request),
        |tx, ids| {
            let id = ids.first().copied().ok_or(BackendError::Storage)?;
            let stored = stored_project(tx, ProjectId(id))?;
            project_view(tx, stored)
        },
    )
}

pub fn update_project<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ProjectId,
    revision: i64,
    patch: &ProjectPatch,
) -> Result<ProjectView> {
    run.write(OperationId::ProjectUpdate, &patch.fields(), |tx, _| {
        let mut project = current_project(tx, id, revision)?;
        require_not_cancelled(&project)?;
        apply_patch(&mut project, patch)?;
        if let Some(statuses) = &patch.special_statuses {
            assign_statuses(tx, id, statuses)?;
        }
        save_project(tx, project)
    })
}

pub fn complete_project<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ProjectId,
    revision: i64,
    completed_at: CivilDateTime,
) -> Result<ProjectView> {
    let fields = [FieldId::ProjectCompletedAt];
    run.write(OperationId::ProjectComplete, &fields, |tx, _| {
        let mut project = current_project(tx, id, revision)?;
        require_status(&project, WorkStatus::Open)?;
        project.status = WorkStatus::Completed.code().to_owned();
        project.completed_at = Some(completed_at);
        save_project(tx, project)
    })
}

pub fn reopen_project<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ProjectId,
    revision: i64,
) -> Result<ProjectView> {
    run.write(OperationId::ProjectReopen, &[], |tx, _| {
        let mut project = current_project(tx, id, revision)?;
        require_status(&project, WorkStatus::Completed)?;
        project.status = WorkStatus::Open.code().to_owned();
        project.completed_at = None;
        save_project(tx, project)
    })
}

/// Keeps the record and everything in it; a completed project is reopened
/// first (OQ-34).
pub fn cancel_project<S: BusinessStore>(
    run: &UseCase<S, impl ProfileLock, impl AccessGate, impl Fingerprinter>,
    id: ProjectId,
    revision: i64,
    execution: Execution,
) -> Result<Outcome<ProjectView>> {
    // Without a confirmation, that refusal comes before the state rule.
    let confirming = !matches!(execution, Execution::Unconfirmed);
    run.sensitive(
        OperationId::ProjectCancel,
        &[],
        execution,
        &(id, revision),
        |tx, _| {
            let project = current_project(tx, id, revision)?;
            if confirming && known_status(&project)? != WorkStatus::Open {
                return Err(BackendError::Rule(RuleViolation::InvalidTransition));
            }
            Ok(PlanBody {
                affected: vec![PlannedRecord {
                    kind: RecordKind::Project,
                    id: id.0,
                    code: Some(project.code.as_str().to_owned()),
                    revision,
                }],
                consequences: vec![Consequence {
                    code: ConsequenceCode::RecordCancelled,
                    count: 1,
                }],
            })
        },
        |tx, ctx| {
            let mut project = current_project(tx, id, revision)?;
            project.status = WorkStatus::Cancelled.code().to_owned();
            project.cancelled_at = Some(ctx.now);
            save_project(tx, project)
        },
    )
}

impl Audited for ProjectView {
    fn subject(&self) -> AuditSubject {
        AuditSubject {
            kind: RecordKind::Project.code(),
            id: self.id.0,
        }
    }

    fn result_ids(&self) -> Vec<RecordId> {
        vec![self.id.0]
    }
}

fn insert_project(
    tx: &mut (impl WorkTx + BusinessTx + ReferenceTx + SettingsTx),
    ctx: &Ctx,
    request: &NewProject,
) -> Result<ProjectView> {
    check_new_project(workflow_mode(&tx.business_settings()?)?)?;
    check_client(tx, request.client)?;
    check_name(&request.name)?;
    if let Some(description) = &request.description {
        check_description(description)?;
    }
    check_date_order(request.start_at, request.deadline_at)?;
    let project = StoredProject {
        id: ProjectId(ctx.ids.next_id()),
        code: tx.allocate_code(CodeSeries::Project, ctx.now, ctx.actor)?,
        client: request.client,
        name: request.name.clone(),
        description: request.description.clone(),
        start_at: request.start_at,
        deadline_at: request.deadline_at,
        completed_at: None,
        cancelled_at: None,
        status: WorkStatus::Open.code().to_owned(),
        origin_quote: None,
        created_at: ctx.now,
        revision: 0,
    };
    tx.insert_project(&project)?;
    assign_statuses(tx, project.id, &request.special_statuses)?;
    project_view(tx, project)
}

fn check_client(tx: &mut impl ReferenceTx, id: ClientId) -> Result<()> {
    let party = tx.party(id)?.ok_or(BackendError::NotFound)?;
    check_new_work_client(&party)
}

/// Replaces the special statuses of the project with `requested`.
fn assign_statuses(
    tx: &mut (impl WorkTx + ReferenceTx),
    id: ProjectId,
    requested: &[SpecialStatusId],
) -> Result<()> {
    let owner = StatusOwner::Project(id);
    let held = tx.special_statuses_of(owner)?;
    check_assignment(WorkRecord::Project, &held, requested, |status| {
        tx.special_status_ref(status)
    })?;
    tx.replace_special_statuses(owner, requested)
}

/// The fields of the project row a patch carries. Stored dates are compared
/// only when one of them is changed.
fn apply_patch(project: &mut StoredProject, patch: &ProjectPatch) -> Result<()> {
    if let Some(name) = &patch.name {
        check_name(name)?;
        project.name.clone_from(name);
    }
    if let Patch::Set(description) = &patch.description {
        check_description(description)?;
    }
    apply(&patch.description, &mut project.description);
    apply(&patch.start_at, &mut project.start_at);
    apply(&patch.deadline_at, &mut project.deadline_at);
    if !patch.start_at.is_keep() || !patch.deadline_at.is_keep() {
        check_date_order(project.start_at, project.deadline_at)?;
    }
    Ok(())
}

fn apply<T: Clone>(change: &Patch<T>, target: &mut Option<T>) {
    match change {
        Patch::Keep => {}
        Patch::Clear => *target = None,
        Patch::Set(value) => *target = Some(value.clone()),
    }
}

fn check_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(invalid(FieldId::ProjectName, FieldReason::Required));
    }
    check_text(FieldId::ProjectName, NAME_CHARS, name)
}

fn check_description(description: &str) -> Result<()> {
    check_text(FieldId::ProjectDescription, DESCRIPTION_CHARS, description)
}

/// Text is stored verbatim; only its length in characters and NUL are checked.
fn check_text(field: FieldId, limit: usize, text: &str) -> Result<()> {
    if text.contains('\0') {
        return Err(invalid(field, FieldReason::Malformed));
    }
    if text.chars().count() > limit {
        return Err(invalid(field, FieldReason::TooLong));
    }
    Ok(())
}

fn check_date_order(start: Option<CivilDateTime>, deadline: Option<CivilDateTime>) -> Result<()> {
    if let (Some(start), Some(deadline)) = (start, deadline)
        && deadline < start
    {
        return Err(invalid(FieldId::ProjectDeadlineAt, FieldReason::DateOrder));
    }
    Ok(())
}

fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError { field, reason })
}

fn stored_project(tx: &mut impl WorkTx, id: ProjectId) -> Result<StoredProject> {
    tx.project(id)?.ok_or(BackendError::NotFound)
}

/// The project, if the caller read it at its current revision.
fn current_project(
    tx: &mut (impl WorkTx + BusinessTx),
    id: ProjectId,
    revision: i64,
) -> Result<StoredProject> {
    let project = stored_project(tx, id)?;
    if expose(tx.epoch()?, project.revision)? != revision {
        return Err(BackendError::Conflict);
    }
    Ok(project)
}

/// The stored status, which a lifecycle change is about to rely on.
fn known_status(project: &StoredProject) -> Result<WorkStatus> {
    WorkStatus::parse_code(&project.status).ok_or(BackendError::NeedsReview)
}

fn require_not_cancelled(project: &StoredProject) -> Result<()> {
    if WorkStatus::parse_code(&project.status) == Some(WorkStatus::Cancelled) {
        return Err(BackendError::Rule(RuleViolation::RecordCancelled));
    }
    Ok(())
}

/// Completion and reopening each start from one status.
fn require_status(project: &StoredProject, from: WorkStatus) -> Result<()> {
    require_not_cancelled(project)?;
    if known_status(project)? != from {
        return Err(BackendError::Rule(RuleViolation::InvalidTransition));
    }
    Ok(())
}

fn save_project(
    tx: &mut (impl WorkTx + BusinessTx),
    mut project: StoredProject,
) -> Result<ProjectView> {
    project.revision =
        wl_domain::checked_increment(project.revision).ok_or(BackendError::InvalidValue)?;
    tx.update_project(&project)?;
    project_view(tx, project)
}

/// Lists are ordered by creation.
fn position(project: &StoredProject) -> Keyset {
    Keyset {
        key: project.created_at.to_rfc3339(),
        id: project.id.0,
    }
}

fn coded_status(code: String) -> Coded<WorkStatus> {
    let value = WorkStatus::parse_code(&code);
    Coded {
        needs_review: value.is_none(),
        value,
        code,
    }
}

fn project_row(project: StoredProject, epoch: u32) -> Result<ProjectRow> {
    Ok(ProjectRow {
        id: project.id,
        code: project.code.as_str().to_owned(),
        name: project.name,
        client: project.client,
        deadline_at: project.deadline_at,
        status: coded_status(project.status),
        revision: expose(epoch, project.revision)?,
    })
}

fn project_view(
    tx: &mut (impl WorkTx + BusinessTx),
    project: StoredProject,
) -> Result<ProjectView> {
    Ok(ProjectView {
        special_statuses: tx.special_statuses_of(StatusOwner::Project(project.id))?,
        revision: expose(tx.epoch()?, project.revision)?,
        id: project.id,
        code: project.code.as_str().to_owned(),
        client: project.client,
        name: project.name,
        description: project.description,
        start_at: project.start_at,
        deadline_at: project.deadline_at,
        completed_at: project.completed_at,
        cancelled_at: project.cancelled_at,
        status: coded_status(project.status),
        origin_quote: project.origin_quote,
        created_at: project.created_at,
    })
}
