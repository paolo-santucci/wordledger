//! The folders and files calls, run off the drawing thread. A request that
//! confirms something carries the confirmation the owner gave in the window; the
//! backend refuses it from anywhere else.

use wl_backend_api::{
    Associate, AssociateResult, BulkRename, CancelToken, CleanupReport, DeleteReport,
    DesktopAction, DesktopOutcome, Execution, FileAdmin, FileBackend, FileEntryId, FileEntryRow,
    FileEntryView, FileQuery, FileResolution, FolderSettingsAdmin, FolderSettingsView,
    FolderTemplateView, FsOperationId, FsOperationReport, IdempotencyKey, IncidentQuery,
    IncidentSubject, IncidentView, Outcome, Page, Plan, PlanToken, ReconcileReport,
    RecordFolderView, RecordRef, RescanReport, RescanScope, UserChosenPath, UserConfirmed,
};

use crate::messages::Failure;

/// The most entries read by name for one report or one list of incidents: a
/// longer one shows its first ones and says so.
pub const MAX_ENTRIES: usize = 200;

/// What the views ask for.
#[derive(Debug)]
pub enum Request {
    Settings,
    Templates,
    List(FileQuery),
    Detail(FileEntryId),
    /// The rows behind the identifiers of a rescan report.
    Entries(Vec<FileEntryId>),
    Incidents,
    Associate(Associate),
    Adopt {
        record: RecordRef,
        folder: UserChosenPath,
    },
    Rescan {
        cancel: CancelToken,
    },
    Reconcile(Vec<FileResolution>),
    RemoveReference {
        id: FileEntryId,
        revision: i64,
    },
    /// Trash first; `permanent` only after the owner answered the second
    /// question.
    Delete {
        id: FileEntryId,
        revision: i64,
        confirmed: UserConfirmed,
        permanent: Option<UserConfirmed>,
    },
    SetInclusion {
        id: FileEntryId,
        revision: i64,
        include: bool,
    },
    RestoreCopy {
        id: FileEntryId,
        revision: i64,
    },
    Open(FileEntryId),
    PlanRelocation {
        target: UserChosenPath,
        key: IdempotencyKey,
    },
    Relocate {
        target: UserChosenPath,
        token: PlanToken,
        key: IdempotencyKey,
        cancel: CancelToken,
    },
    PlanRename {
        rename: BulkRename,
        key: IdempotencyKey,
    },
    Rename {
        rename: BulkRename,
        token: PlanToken,
        key: IdempotencyKey,
        cancel: CancelToken,
    },
    PlanCleanup(FsOperationId),
    Cleanup {
        operation: FsOperationId,
        token: PlanToken,
    },
    Recover,
}

/// An open incident and, for a file, the entry it is about.
#[derive(Debug, Clone)]
pub struct IncidentRow {
    pub incident: IncidentView,
    pub entry: Option<FileEntryRow>,
}

/// What the backend answered.
pub enum Reply {
    Settings(FolderSettingsView),
    Templates(Vec<FolderTemplateView>),
    List(Page<FileEntryRow>),
    Detail(Box<FileEntryView>),
    Entries(Vec<FileEntryRow>),
    Incidents {
        rows: Vec<IncidentRow>,
        /// More incidents are open than the rows show.
        more: bool,
    },
    Associated(AssociateResult),
    #[allow(
        dead_code,
        reason = "the reply carries what the backend answered; the view reacts to its arrival and reads nothing from it"
    )]
    Adopted(RecordFolderView),
    Rescanned(RescanReport),
    Reconciled(ReconcileReport),
    ReferenceRemoved,
    Deleted(DeleteReport),
    Opened(DesktopOutcome),
    RelocationPlan(Plan),
    Relocated(FsOperationReport),
    RenamePlan(Plan),
    Renamed(FsOperationReport),
    CleanupPlan(Plan),
    CleanedUp(CleanupReport),
    Recovered(Vec<FsOperationReport>),
}

pub fn handle(
    backend: &(impl FileBackend + FileAdmin + FolderSettingsAdmin),
    request: Request,
) -> Result<Reply, Failure> {
    Ok(match request {
        Request::Settings => Reply::Settings(backend.folder_settings()?),
        Request::Templates => Reply::Templates(backend.folder_templates()?),
        Request::List(query) => Reply::List(backend.files_list(&query)?),
        Request::Detail(id) => Reply::Detail(Box::new(backend.file_get(id)?)),
        Request::Entries(ids) => Reply::Entries(entries(backend, &ids)?),
        Request::Incidents => incidents(backend)?,
        Request::Associate(associate) => Reply::Associated(backend.files_associate(&associate)?),
        Request::Adopt { record, folder } => Reply::Adopted(backend.folder_adopt(record, &folder)?),
        Request::Rescan { cancel } => {
            Reply::Rescanned(backend.files_rescan(RescanScope::All, &cancel)?)
        }
        Request::Reconcile(resolutions) => {
            Reply::Reconciled(backend.files_reconcile(&resolutions)?)
        }
        Request::RemoveReference { id, revision } => {
            backend.file_remove_reference(id, revision)?;
            Reply::ReferenceRemoved
        }
        Request::Delete {
            id,
            revision,
            confirmed,
            permanent,
        } => {
            let execution = Execution::Owner(confirmed);
            applied(backend.file_delete(id, revision, permanent, execution)?).map(Reply::Deleted)?
        }
        Request::SetInclusion {
            id,
            revision,
            include,
        } => Reply::Detail(Box::new(
            backend.file_set_backup_inclusion(id, revision, include)?,
        )),
        Request::RestoreCopy { id, revision } => {
            Reply::Detail(Box::new(backend.file_restore_working_copy(id, revision)?))
        }
        Request::Open(id) => Reply::Opened(backend.file_open(id, DesktopAction::Open)?),
        Request::PlanRelocation { target, key } => {
            let run =
                backend.relocation_run(&target, Execution::DryRun, &key, &CancelToken::default());
            Reply::RelocationPlan(planned(run?)?)
        }
        Request::Relocate {
            target,
            token,
            key,
            cancel,
        } => {
            let run = backend.relocation_run(&target, Execution::Confirm(token), &key, &cancel);
            Reply::Relocated(applied(run?)?)
        }
        Request::PlanRename { rename, key } => {
            let run = backend.folders_bulk_rename(
                &rename,
                Execution::DryRun,
                &key,
                &CancelToken::default(),
            );
            Reply::RenamePlan(planned(run?)?)
        }
        Request::Rename {
            rename,
            token,
            key,
            cancel,
        } => {
            let run =
                backend.folders_bulk_rename(&rename, Execution::Confirm(token), &key, &cancel);
            Reply::Renamed(applied(run?)?)
        }
        Request::PlanCleanup(operation) => Reply::CleanupPlan(planned(
            backend.relocation_cleanup(operation, Execution::DryRun)?,
        )?),
        Request::Cleanup { operation, token } => {
            let run = backend.relocation_cleanup(operation, Execution::Confirm(token));
            Reply::CleanedUp(applied(run?)?)
        }
        Request::Recover => Reply::Recovered(backend.files_recover()?),
    })
}

/// A dry run that applied something broke the contract.
fn planned<T>(outcome: Outcome<T>) -> Result<Plan, Failure> {
    match outcome {
        Outcome::Planned(plan) => Ok(plan),
        Outcome::Applied(_) => Err(Failure::BackendUnavailable),
    }
}

/// A confirmed run that only planned changed nothing, and is not believed.
fn applied<T>(outcome: Outcome<T>) -> Result<T, Failure> {
    match outcome {
        Outcome::Applied(done) => Ok(done),
        Outcome::Planned(_) => Err(Failure::BackendUnavailable),
    }
}

/// The rows of the entries a report names. An entry that is gone is left out.
fn entries(backend: &impl FileBackend, ids: &[FileEntryId]) -> Result<Vec<FileEntryRow>, Failure> {
    let mut rows = Vec::new();
    for id in ids.iter().take(MAX_ENTRIES) {
        match backend.file_get(*id) {
            Ok(view) => rows.push(view.row),
            Err(wl_backend_api::BackendError::NotFound) => {}
            Err(error) => return Err(error.into()),
        }
    }
    Ok(rows)
}

fn incidents(backend: &impl FileBackend) -> Result<Reply, Failure> {
    let query = IncidentQuery {
        open_only: true,
        ..IncidentQuery::default()
    };
    let page = backend.file_incidents(&query)?;
    let more = page.next.is_some() || page.rows.len() > MAX_ENTRIES;
    let mut rows = Vec::new();
    for incident in page.rows.into_iter().take(MAX_ENTRIES) {
        let entry = match incident.subject {
            IncidentSubject::FileEntry(id) => Some(backend.file_get(id)?.row),
            IncidentSubject::Blob => None,
        };
        rows.push(IncidentRow { incident, entry });
    }
    Ok(Reply::Incidents { rows, more })
}
