//! Workflow mode and special statuses.

use wl_application::settings;
use wl_backend_api::{
    CatalogQuery, NewSpecialStatus, OperationId, Page, PageRequest, Result, SpecialStatusId,
    SpecialStatusPatch, SpecialStatusView, WorkflowMode, WorkflowView,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn workflow(backend: &LocalBackend) -> Result<WorkflowView> {
    settings::workflow(&runner(backend, OperationId::WorkflowGet)?)
}

pub(crate) fn list_special_statuses(
    backend: &LocalBackend,
    q: &CatalogQuery,
    p: &PageRequest,
) -> Result<Page<SpecialStatusView>> {
    let runner = runner(backend, OperationId::SpecialStatusList)?;
    settings::list_special_statuses(&runner, q, p)
}

pub(crate) fn set_workflow_mode(
    backend: &LocalBackend,
    mode: WorkflowMode,
    rev: i64,
) -> Result<WorkflowView> {
    let runner = runner(backend, OperationId::WorkflowSet)?;
    settings::set_workflow_mode(&runner, mode, rev)
}

pub(crate) fn define_special_status(
    backend: &LocalBackend,
    r: &NewSpecialStatus,
) -> Result<SpecialStatusView> {
    let runner = runner(backend, OperationId::SpecialStatusDefine)?;
    settings::define_special_status(&runner, r)
}

pub(crate) fn update_special_status(
    backend: &LocalBackend,
    id: SpecialStatusId,
    rev: i64,
    p: &SpecialStatusPatch,
) -> Result<SpecialStatusView> {
    let runner = runner(backend, OperationId::SpecialStatusUpdate)?;
    settings::update_special_status(&runner, id, rev, p)
}

pub(crate) fn archive_special_status(
    backend: &LocalBackend,
    id: SpecialStatusId,
    rev: i64,
) -> Result<SpecialStatusView> {
    let runner = runner(backend, OperationId::SpecialStatusArchive)?;
    settings::archive_special_status(&runner, id, rev)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use wl_application::{
        AuditActor, BusinessStore, BusinessTx, CodeSeries, CrmTx, DatasetFiles, DatasetLocation,
        ProfileCatalog, SettingsTx, StoredClient, StoredJob, StoredJobPricing, StoredProject,
        StoredSettings, StoredSpecialStatus, WorkTx,
    };
    use wl_backend_api::{
        AccessMode, AppliesTo, ArchivedFilter, BusinessSettingsAdmin, ClientId, Cursor,
        ExternalInterface, JobId, NewSpecialStatus, ProjectId, RecordId, StatusColour,
        UtcTimestamp, WorkBackend,
    };
    use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, SqliteProfileCatalog};

    use super::super::test_support::Profile;
    use super::*;
    use crate::GuiBackend;

    /// The audit rows of the active dataset as (action, subject kind, outcome).
    fn audit_rows(gui: &GuiBackend) -> Vec<(String, String, String)> {
        let active = SqliteProfileCatalog::new(&gui.0.root).active();
        let dataset = active.unwrap().unwrap().location.directory().to_path_buf();
        let out = tempfile::tempdir().unwrap();
        let snapshot = out.path().join("snapshot.sqlite");
        SqliteDatasetFiles
            .snapshot(&DatasetLocation::new(&dataset), &snapshot)
            .unwrap();
        SqliteDatasetFiles
            .export(&snapshot, out.path(), SUPPORTED_SCHEMA)
            .unwrap();
        let csv = fs::read_to_string(out.path().join("export/csv/audit_event.csv")).unwrap();
        csv.lines()
            .skip(1)
            .map(|line| {
                let fields: Vec<&str> = line.split(',').collect();
                (fields[4].into(), fields[5].into(), fields[7].into())
            })
            .collect()
    }

    /// The settings, every special status and the number of audit rows.
    fn state(gui: &GuiBackend) -> (StoredSettings, Vec<StoredSpecialStatus>, usize) {
        let all = CatalogQuery {
            archived: ArchivedFilter::All,
        };
        let (settings, statuses) = gui
            .0
            .store()
            .read(|tx| {
                Ok((
                    tx.business_settings()?,
                    tx.list_special_statuses(&all, None, 500)?,
                ))
            })
            .unwrap();
        (settings, statuses, audit_rows(gui).len())
    }

    /// Asserts that `action` added exactly the audit row of `operation`.
    fn audited<T>(gui: &GuiBackend, operation: &str, kind: &str, action: impl FnOnce() -> T) -> T {
        let before = audit_rows(gui);
        let done = action();
        let after = audit_rows(gui);
        assert_eq!(after.len(), before.len() + 1);
        assert_eq!(
            after.last().unwrap(),
            &(operation.into(), kind.into(), "succeeded".into())
        );
        done
    }

    /// Asserts that `action` fails with `code` and reason, and writes nothing.
    fn refused<T: std::fmt::Debug>(
        gui: &GuiBackend,
        code: &str,
        reason: Option<&str>,
        action: impl FnOnce() -> Result<T>,
    ) {
        let before = state(gui);
        let error = action().unwrap_err();
        assert_eq!((error.code(), error.reason_code()), (code, reason));
        assert_eq!(state(gui), before);
    }

    fn new_status(name: &str) -> NewSpecialStatus {
        NewSpecialStatus {
            name: name.into(),
            colour: StatusColour::Amber,
            applies_to: AppliesTo::Both,
        }
    }

    fn rename(name: &str) -> SpecialStatusPatch {
        SpecialStatusPatch {
            name: Some(name.into()),
            ..SpecialStatusPatch::default()
        }
    }

    fn names(gui: &GuiBackend, archived: ArchivedFilter) -> Vec<String> {
        let page = gui
            .list_special_statuses(&CatalogQuery { archived }, &PageRequest::default())
            .unwrap();
        page.rows.into_iter().map(|row| row.name).collect()
    }

    /// A client with one project and one independent job.
    fn insert_work(gui: &GuiBackend) -> (ProjectId, JobId) {
        let id = |byte| RecordId::from_bytes([byte; 16]);
        let (client, project, job) = (ClientId(id(1)), ProjectId(id(2)), JobId(id(3)));
        let created_at = UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap();
        gui.0
            .store()
            .write(|tx| {
                let code = |series| tx.allocate_code(series, created_at, AuditActor::Gui);
                let codes = [CodeSeries::Client, CodeSeries::Project, CodeSeries::Job].map(code);
                let [client_code, project_code, job_code] = codes;
                tx.insert_client(&StoredClient {
                    id: client,
                    code: client_code?,
                    kind: "client".into(),
                    name: "Synthetic".into(),
                    company: None,
                    salutation: None,
                    address: None,
                    country: None,
                    website: None,
                    application_info: None,
                    vat_id: None,
                    tax_code: None,
                    notes: None,
                    locale: None,
                    currency: "EUR".into(),
                    minimum_fee_minor: None,
                    minimum_fee_scope: None,
                    invoice_threshold_minor: None,
                    invoice_period: None,
                    payment_terms_days: None,
                    pm_contact: None,
                    converted_at: None,
                    archived_at: None,
                    created_at,
                    revision: 0,
                })?;
                tx.insert_project(&StoredProject {
                    id: project,
                    code: project_code?,
                    client,
                    name: "Project".into(),
                    description: None,
                    start_at: None,
                    deadline_at: None,
                    completed_at: None,
                    cancelled_at: None,
                    status: "open".into(),
                    origin_quote: None,
                    created_at,
                    revision: 0,
                })?;
                tx.insert_job(&StoredJob {
                    id: job,
                    code: job_code?,
                    client,
                    project: None,
                    contact: None,
                    name: "Job".into(),
                    client_reference: None,
                    po_number: None,
                    service_group: None,
                    service: None,
                    currency: "EUR".into(),
                    pricing: StoredJobPricing::Legacy {
                        quantity: "1".into(),
                        unit_price_minor: 100,
                        amount_minor: 100,
                    },
                    assigned_at: None,
                    deadline_at: None,
                    completed_at: None,
                    cancelled_at: None,
                    status: "open".into(),
                    work_notes: None,
                    instructions: None,
                    origin_quote: None,
                    origin_quote_item: None,
                    created_at,
                    revision: 0,
                })
            })
            .unwrap();
        (project, job)
    }

    fn work(
        gui: &GuiBackend,
        ids: (ProjectId, JobId),
    ) -> (Option<StoredProject>, Option<StoredJob>) {
        gui.0
            .store()
            .read(|tx| Ok((tx.project(ids.0)?, tx.job(ids.1)?)))
            .unwrap()
    }

    #[test]
    fn workflow_get_reports_the_default_mode_and_counts_without_an_audit_row() {
        let profile = Profile::new();
        insert_work(&profile.gui);
        let before = state(&profile.gui);

        let view = profile.gui.workflow().unwrap();

        assert_eq!(view.mode.value, Some(WorkflowMode::Mixed));
        assert_eq!((view.projects, view.jobs), (1, 1));
        assert_eq!(state(&profile.gui), before);
    }

    #[test]
    fn workflow_get_is_denied_to_a_disabled_caller() {
        let profile = Profile::new();
        let cli = profile.external(ExternalInterface::Cli);

        refused(&profile.gui, "ACCESS_DENIED", None, || cli.workflow());
    }

    #[test]
    fn changing_the_mode_is_audited_and_changes_no_existing_record() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let ids = insert_work(gui);
        let before = work(gui, ids);

        for mode in [WorkflowMode::Project, WorkflowMode::Independent] {
            let revision = gui.workflow().unwrap().revision;
            let view = audited(gui, "workflow.set", "business_setting", || {
                gui.set_workflow_mode(mode, revision).unwrap()
            });

            assert_eq!(view.mode.value, Some(mode));
            assert!(view.revision > revision);
            assert_eq!(gui.workflow().unwrap(), view);
            assert_eq!(work(gui, ids), before);
        }
    }

    #[test]
    fn a_stale_mode_change_is_a_conflict() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let stale = gui.workflow().unwrap().revision;
        gui.set_workflow_mode(WorkflowMode::Project, stale).unwrap();

        refused(gui, "REVISION_CONFLICT", None, || {
            gui.set_workflow_mode(WorkflowMode::Mixed, stale)
        });
    }

    #[test]
    fn command_line_and_mcp_callers_cannot_change_settings() {
        let profile = Profile::new();
        let revision = profile.gui.workflow().unwrap().revision;
        for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
            profile.set_mode(interface, AccessMode::ReadWrite);
            let caller = profile.external(interface);

            refused(&profile.gui, "ACCESS_DENIED", None, || {
                set_workflow_mode(&caller, WorkflowMode::Project, revision)
            });
            refused(&profile.gui, "ACCESS_DENIED", None, || {
                define_special_status(&caller, &new_status("On hold"))
            });
            assert!(caller.workflow().is_ok());
        }
    }

    #[test]
    fn a_defined_status_is_audited_and_listed() {
        let profile = Profile::new();
        let gui = &profile.gui;

        let view = audited(gui, "special_status.define", "special_status", || {
            gui.define_special_status(&new_status("On hold")).unwrap()
        });

        assert_eq!(view.name, "On hold");
        assert_eq!(view.colour.value, Some(StatusColour::Amber));
        assert_eq!(view.applies_to.value, Some(AppliesTo::Both));
        assert_eq!(view.archived_at, None);
        let before = state(gui);
        let page = gui
            .list_special_statuses(&CatalogQuery::default(), &PageRequest::default())
            .unwrap();
        assert_eq!(page.rows, [view]);
        assert_eq!(page.next, None);
        assert_eq!(state(gui), before);
    }

    #[test]
    fn a_status_needs_a_bounded_name_no_active_status_has() {
        let profile = Profile::new();
        let gui = &profile.gui;
        gui.define_special_status(&new_status("On hold")).unwrap();
        let long = "n".repeat(513);

        for (name, code, reason) in [
            ("On hold", "RULE_VIOLATION", "DUPLICATE_NAME"),
            ("  ", "VALIDATION_FAILED", "REQUIRED"),
            (long.as_str(), "VALIDATION_FAILED", "TOO_LONG"),
        ] {
            refused(gui, code, Some(reason), || {
                gui.define_special_status(&new_status(name))
            });
        }
    }

    #[test]
    fn statuses_are_listed_in_bounded_pages_by_name() {
        let profile = Profile::new();
        let gui = &profile.gui;
        for name in ["Waiting", "On hold", "Priority"] {
            gui.define_special_status(&new_status(name)).unwrap();
        }
        let query = CatalogQuery::default();
        let page = |cursor| {
            let request = PageRequest {
                limit: Some(2),
                cursor,
            };
            gui.list_special_statuses(&query, &request).unwrap()
        };

        let first = page(None);
        let second = page(first.next.clone());

        let names: Vec<_> = first
            .rows
            .iter()
            .chain(&second.rows)
            .map(|row| &row.name)
            .collect();
        assert_eq!(names, ["On hold", "Priority", "Waiting"]);
        assert_eq!(second.next, None);
        refused(gui, "INVALID_REQUEST", Some("CURSOR"), || {
            let request = PageRequest {
                limit: None,
                cursor: Some(Cursor("altered".into())),
            };
            gui.list_special_statuses(&query, &request)
        });
    }

    #[test]
    fn an_updated_status_is_audited_and_keeps_what_the_patch_omits() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let defined = gui.define_special_status(&new_status("On hold")).unwrap();
        let patch = SpecialStatusPatch {
            name: Some("Paused".into()),
            colour: Some(StatusColour::Red),
            applies_to: None,
        };

        let view = audited(gui, "special_status.update", "special_status", || {
            gui.update_special_status(defined.id, defined.revision, &patch)
                .unwrap()
        });

        assert_eq!(view.name, "Paused");
        assert_eq!(view.colour.value, Some(StatusColour::Red));
        assert_eq!(view.applies_to, defined.applies_to);
        assert!(view.revision > defined.revision);
    }

    #[test]
    fn a_status_update_is_refused_when_stale_duplicate_or_unknown() {
        let profile = Profile::new();
        let gui = &profile.gui;
        gui.define_special_status(&new_status("Waiting")).unwrap();
        let held = gui.define_special_status(&new_status("On hold")).unwrap();
        let missing = SpecialStatusId(RecordId::from_bytes([9; 16]));

        refused(gui, "RULE_VIOLATION", Some("DUPLICATE_NAME"), || {
            gui.update_special_status(held.id, held.revision, &rename("Waiting"))
        });
        refused(gui, "NOT_FOUND", None, || {
            gui.update_special_status(missing, held.revision, &rename("Paused"))
        });
        gui.update_special_status(held.id, held.revision, &rename("Paused"))
            .unwrap();
        refused(gui, "REVISION_CONFLICT", None, || {
            gui.update_special_status(held.id, held.revision, &rename("Later"))
        });
    }

    #[test]
    fn an_archived_status_is_audited_stays_readable_and_frees_its_name() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let held = gui.define_special_status(&new_status("On hold")).unwrap();

        let view = audited(gui, "special_status.archive", "special_status", || {
            gui.archive_special_status(held.id, held.revision).unwrap()
        });

        assert!(view.archived_at.is_some());
        assert!(view.revision > held.revision);
        assert_eq!(names(gui, ArchivedFilter::Active), [""; 0]);
        assert_eq!(names(gui, ArchivedFilter::Archived), ["On hold"]);
        gui.define_special_status(&new_status("On hold")).unwrap();
    }

    #[test]
    fn a_status_is_not_archived_when_stale_or_already_archived() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let held = gui.define_special_status(&new_status("On hold")).unwrap();
        let archived = gui.archive_special_status(held.id, held.revision).unwrap();

        refused(gui, "REVISION_CONFLICT", None, || {
            gui.archive_special_status(held.id, held.revision)
        });
        refused(gui, "RULE_VIOLATION", Some("INVALID_TRANSITION"), || {
            gui.archive_special_status(held.id, archived.revision)
        });
    }
}
