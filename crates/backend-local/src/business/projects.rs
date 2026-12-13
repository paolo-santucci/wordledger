//! Projects and their lifecycle.

use wl_application::projects;
use wl_backend_api::{
    CivilDateTime, Execution, IdempotencyKey, NewProject, OperationId, Outcome, Page, PageRequest,
    ProjectId, ProjectPatch, ProjectQuery, ProjectRow, ProjectView, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_projects(
    backend: &LocalBackend,
    q: &ProjectQuery,
    p: &PageRequest,
) -> Result<Page<ProjectRow>> {
    projects::list_projects(&runner(backend, OperationId::ProjectList)?, q, p)
}

pub(crate) fn project(backend: &LocalBackend, id: ProjectId) -> Result<ProjectView> {
    projects::project(&runner(backend, OperationId::ProjectGet)?, id)
}

pub(crate) fn create_project(
    backend: &LocalBackend,
    r: &NewProject,
    key: Option<&IdempotencyKey>,
) -> Result<ProjectView> {
    projects::create_project(&runner(backend, OperationId::ProjectCreate)?, r, key)
}

pub(crate) fn update_project(
    backend: &LocalBackend,
    id: ProjectId,
    rev: i64,
    p: &ProjectPatch,
) -> Result<ProjectView> {
    projects::update_project(&runner(backend, OperationId::ProjectUpdate)?, id, rev, p)
}

pub(crate) fn complete_project(
    backend: &LocalBackend,
    id: ProjectId,
    rev: i64,
    completed_at: CivilDateTime,
) -> Result<ProjectView> {
    let runner = runner(backend, OperationId::ProjectComplete)?;
    projects::complete_project(&runner, id, rev, completed_at)
}

pub(crate) fn reopen_project(
    backend: &LocalBackend,
    id: ProjectId,
    rev: i64,
) -> Result<ProjectView> {
    projects::reopen_project(&runner(backend, OperationId::ProjectReopen)?, id, rev)
}

pub(crate) fn cancel_project(
    backend: &LocalBackend,
    id: ProjectId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<ProjectView>> {
    projects::cancel_project(&runner(backend, OperationId::ProjectCancel)?, id, rev, ex)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use wl_application::{DatasetFiles, ProfileCatalog};
    use wl_backend_api::{
        AccessMode, AppliesTo, BackendError, BusinessSettingsAdmin, CivilDateTime, ClientId,
        CrmBackend, Execution, ExternalInterface, FieldError, FieldId, FieldReason, IdempotencyKey,
        NewClient, NewProject, NewSpecialStatus, Outcome, PageRequest, PartyKind, Patch, Plan,
        ProjectId, ProjectPatch, ProjectQuery, ProjectView, RecordId, Result, RuleViolation,
        SpecialStatusId, StatusColour, UserConfirmed, WorkBackend, WorkStatus, WorkflowMode,
    };
    use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, SqliteProfileCatalog};

    use super::super::test_support::Profile;

    /// Every table of the dataset, as exported.
    fn dump(profile: &Profile) -> BTreeMap<String, String> {
        let root = profile.external(ExternalInterface::Cli).root;
        let active = SqliteProfileCatalog::new(&root).active().unwrap().unwrap();
        let out = tempfile::tempdir().unwrap();
        let snapshot = out.path().join("snapshot.sqlite");
        SqliteDatasetFiles
            .snapshot(&active.location, &snapshot)
            .unwrap();
        SqliteDatasetFiles
            .export(&snapshot, out.path(), SUPPORTED_SCHEMA)
            .unwrap();
        fs::read_dir(out.path().join("export/csv"))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().into_string().unwrap();
                (name, fs::read_to_string(entry.path()).unwrap())
            })
            .collect()
    }

    /// Actions of the business audit rows, oldest first, apart from the code
    /// allocations that accompany a create.
    fn business_audits(profile: &Profile) -> Vec<String> {
        dump(profile)["audit_event.csv"]
            .lines()
            .skip(1)
            .map(|line| line.split(',').collect::<Vec<_>>())
            .filter(|fields| fields[3] == "business" && fields[4] != "code.allocate")
            .map(|fields| fields[4].to_owned())
            .collect()
    }

    /// Runs a mutation and checks it left exactly one business audit row.
    fn audited<T>(profile: &Profile, action: &str, run: impl FnOnce() -> Result<T>) -> T {
        let mut expected = business_audits(profile);
        let done = run().unwrap();
        expected.push(action.to_owned());
        assert_eq!(business_audits(profile), expected);
        done
    }

    /// Runs a call and checks that nothing at all was written.
    fn untouched<T>(profile: &Profile, run: impl FnOnce() -> T) -> T {
        let before = dump(profile);
        let done = run();
        assert_eq!(dump(profile), before);
        done
    }

    fn refused<T: std::fmt::Debug>(
        profile: &Profile,
        expected: BackendError,
        run: impl FnOnce() -> Result<T>,
    ) {
        assert_eq!(untouched(profile, run).unwrap_err(), expected);
    }

    fn rule(violation: RuleViolation) -> BackendError {
        BackendError::Rule(violation)
    }

    fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
        BackendError::Validation(FieldError { field, reason })
    }

    fn owner() -> Execution {
        Execution::Owner(UserConfirmed::by_owner())
    }

    fn unknown() -> RecordId {
        RecordId::from_bytes([9; 16])
    }

    fn at(text: &str) -> CivilDateTime {
        CivilDateTime::parse(text).unwrap()
    }

    fn page(limit: u16) -> PageRequest {
        PageRequest {
            limit: Some(limit),
            cursor: None,
        }
    }

    fn party(profile: &Profile, kind: PartyKind) -> ClientId {
        let request = NewClient {
            kind,
            name: "Synthetic".into(),
            company: None,
            salutation: None,
            address: None,
            country: None,
            website: None,
            application_info: None,
            vat_id: None,
            tax_code: None,
            categories: Vec::new(),
            notes: None,
            locale: None,
            emails: Vec::new(),
            phones: Vec::new(),
            currency: None,
            minimum_fee: None,
            invoice_threshold: None,
            invoice_period: None,
            payment_terms_days: None,
        };
        profile.gui.create_client(&request, None).unwrap().id
    }

    fn client(profile: &Profile) -> ClientId {
        party(profile, PartyKind::Client)
    }

    fn new_project(client: ClientId) -> NewProject {
        NewProject {
            client,
            name: "Manual".into(),
            description: None,
            start_at: None,
            deadline_at: None,
            special_statuses: Vec::new(),
        }
    }

    fn project(profile: &Profile, client: ClientId) -> ProjectView {
        profile
            .gui
            .create_project(&new_project(client), None)
            .unwrap()
    }

    fn special(profile: &Profile, name: &str, applies_to: AppliesTo) -> SpecialStatusId {
        let request = NewSpecialStatus {
            name: name.into(),
            colour: StatusColour::Amber,
            applies_to,
        };
        profile.gui.define_special_status(&request).unwrap().id
    }

    fn set_mode(profile: &Profile, mode: WorkflowMode) {
        let revision = profile.gui.workflow().unwrap().revision;
        profile.gui.set_workflow_mode(mode, revision).unwrap();
    }

    fn applied(outcome: Outcome<ProjectView>) -> ProjectView {
        match outcome {
            Outcome::Applied(view) => view,
            Outcome::Planned(plan) => panic!("only planned: {plan:?}"),
        }
    }

    fn planned(outcome: Outcome<ProjectView>) -> Plan {
        match outcome {
            Outcome::Planned(plan) => plan,
            Outcome::Applied(view) => panic!("applied: {view:?}"),
        }
    }

    #[test]
    fn a_project_is_created_read_and_listed_with_every_field() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let owned_by = client(&profile);
        let status = special(&profile, "On hold", AppliesTo::Projects);
        let request = NewProject {
            description: Some("Line 1\r\nLine 2".into()),
            start_at: Some(at("2026-03-10T09:00")),
            deadline_at: Some(at("2026-03-10T09:00")),
            special_statuses: vec![status],
            ..new_project(owned_by)
        };

        let made = audited(&profile, "project.create", || {
            work.create_project(&request, None)
        });
        let read = untouched(&profile, || work.project(made.id)).unwrap();
        let listed = untouched(&profile, || {
            work.list_projects(&ProjectQuery::default(), &page(10))
        })
        .unwrap();

        assert_eq!(read, made);
        assert_eq!(made.code, "PJ-000001");
        assert_eq!(made.client, owned_by);
        assert_eq!(made.description, request.description);
        assert_eq!(made.start_at, request.start_at);
        assert_eq!(made.deadline_at, request.deadline_at);
        assert_eq!(made.status.value, Some(WorkStatus::Open));
        assert_eq!(made.special_statuses, [status]);
        assert_eq!((made.completed_at, made.cancelled_at), (None, None));
        assert_eq!(made.origin_quote, None);
        let row = &listed.rows[0];
        assert_eq!(
            (row.id, &row.code, row.revision),
            (made.id, &made.code, made.revision)
        );
        assert_eq!((row.client, row.deadline_at), (owned_by, made.deadline_at));
        assert_eq!((listed.rows.len(), listed.next), (1, None));
    }

    #[test]
    fn a_keyed_create_replays_without_a_second_write() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let key = IdempotencyKey("p1".into());
        let request = new_project(client(&profile));
        let first = work.create_project(&request, Some(&key)).unwrap();

        let again = untouched(&profile, || work.create_project(&request, Some(&key))).unwrap();

        assert_eq!(again, first);
        let other = NewProject {
            name: "Other".into(),
            ..request
        };
        refused(&profile, BackendError::IdempotencyMismatch, || {
            work.create_project(&other, Some(&key))
        });
    }

    #[test]
    fn a_project_is_created_only_in_project_or_mixed_mode() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let request = new_project(client(&profile));

        set_mode(&profile, WorkflowMode::Independent);
        refused(&profile, rule(RuleViolation::ModeForbidsProject), || {
            work.create_project(&request, None)
        });
        for mode in [WorkflowMode::Project, WorkflowMode::Mixed] {
            set_mode(&profile, mode);
            work.create_project(&request, None).unwrap();
        }
    }

    #[test]
    fn update_and_lifecycle_work_in_every_mode() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let owned_by = client(&profile);
        let made = project(&profile, owned_by);
        set_mode(&profile, WorkflowMode::Independent);
        let patch = ProjectPatch {
            name: Some("Renamed".into()),
            ..ProjectPatch::default()
        };

        let changed = work.update_project(made.id, made.revision, &patch).unwrap();
        let done = work
            .complete_project(made.id, changed.revision, at("2026-04-01T10:00"))
            .unwrap();
        let reopened = work.reopen_project(made.id, done.revision).unwrap();
        applied(
            work.cancel_project(made.id, reopened.revision, owner())
                .unwrap(),
        );
    }

    #[test]
    fn a_create_with_a_bad_field_or_reference_writes_nothing() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let owned_by = client(&profile);
        let prospect = party(&profile, PartyKind::Prospect);
        let gone = client(&profile);
        let revision = profile.gui.client(gone).unwrap().revision;
        profile.gui.archive_client(gone, revision, owner()).unwrap();
        let jobs_only = special(&profile, "Jobs only", AppliesTo::Jobs);
        let base = || new_project(owned_by);
        let cases = [
            (
                NewProject {
                    name: " ".into(),
                    ..base()
                },
                invalid(FieldId::ProjectName, FieldReason::Required),
            ),
            (
                NewProject {
                    name: "n".repeat(513),
                    ..base()
                },
                invalid(FieldId::ProjectName, FieldReason::TooLong),
            ),
            (
                NewProject {
                    description: Some("\0".into()),
                    ..base()
                },
                invalid(FieldId::ProjectDescription, FieldReason::Malformed),
            ),
            (
                NewProject {
                    start_at: Some(at("2026-03-10T09:00")),
                    deadline_at: Some(at("2026-03-10T08:59")),
                    ..base()
                },
                invalid(FieldId::ProjectDeadlineAt, FieldReason::DateOrder),
            ),
            (new_project(ClientId(unknown())), BackendError::NotFound),
            (
                new_project(prospect),
                rule(RuleViolation::ProspectNotAllowed),
            ),
            (new_project(gone), rule(RuleViolation::ArchivedReference)),
            (
                NewProject {
                    special_statuses: vec![jobs_only],
                    ..base()
                },
                invalid(FieldId::ProjectSpecialStatuses, FieldReason::OutOfRange),
            ),
        ];

        for (request, expected) in cases {
            refused(&profile, expected, || work.create_project(&request, None));
        }
    }

    #[test]
    fn an_update_changes_the_patched_fields_at_the_current_revision_only() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let status = special(&profile, "On hold", AppliesTo::Both);
        let request = NewProject {
            description: Some("Old".into()),
            start_at: Some(at("2026-03-10T09:00")),
            ..new_project(client(&profile))
        };
        let made = work.create_project(&request, None).unwrap();
        let patch = ProjectPatch {
            name: Some("Renamed".into()),
            description: Patch::Clear,
            deadline_at: Patch::Set(at("2026-03-20T18:00")),
            special_statuses: Some(vec![status]),
            ..ProjectPatch::default()
        };

        let changed = audited(&profile, "project.update", || {
            work.update_project(made.id, made.revision, &patch)
        });

        assert_eq!(
            (changed.name.as_str(), changed.description.as_ref()),
            ("Renamed", None)
        );
        assert_eq!(changed.start_at, made.start_at);
        assert_eq!(changed.deadline_at, Some(at("2026-03-20T18:00")));
        assert_eq!(changed.special_statuses, [status]);
        assert_eq!(
            untouched(&profile, || work.project(made.id)).unwrap(),
            changed
        );
        refused(&profile, BackendError::Conflict, || {
            work.update_project(made.id, made.revision, &patch)
        });
        let early = ProjectPatch {
            deadline_at: Patch::Set(at("2026-03-09T18:00")),
            ..ProjectPatch::default()
        };
        refused(
            &profile,
            invalid(FieldId::ProjectDeadlineAt, FieldReason::DateOrder),
            || work.update_project(made.id, changed.revision, &early),
        );
        let blank = ProjectPatch {
            name: Some(String::new()),
            ..ProjectPatch::default()
        };
        refused(
            &profile,
            invalid(FieldId::ProjectName, FieldReason::Required),
            || work.update_project(made.id, changed.revision, &blank),
        );
    }

    #[test]
    fn a_project_is_completed_and_reopened_once_each() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let made = project(&profile, client(&profile));
        let when = at("2026-04-01T10:00");

        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            work.reopen_project(made.id, made.revision)
        });
        refused(&profile, BackendError::Conflict, || {
            work.complete_project(made.id, made.revision + 1, when)
        });
        let done = audited(&profile, "project.complete", || {
            work.complete_project(made.id, made.revision, when)
        });
        assert_eq!(done.completed_at, Some(when));
        assert_eq!(done.status.value, Some(WorkStatus::Completed));
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            work.complete_project(made.id, done.revision, when)
        });
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            work.cancel_project(made.id, done.revision, owner())
        });
        refused(&profile, BackendError::Conflict, || {
            work.reopen_project(made.id, made.revision)
        });
        let reopened = audited(&profile, "project.reopen", || {
            work.reopen_project(made.id, done.revision)
        });
        assert_eq!(reopened.completed_at, None);
        assert_eq!(reopened.status.value, Some(WorkStatus::Open));
    }

    #[test]
    fn an_external_cancel_needs_a_plan_and_its_confirmation() {
        let profile = Profile::new();
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let cli = profile.external(ExternalInterface::Cli);
        let work: &dyn WorkBackend = &cli;
        let made = project(&profile, client(&profile));
        let cancel = |execution| work.cancel_project(made.id, made.revision, execution);

        refused(&profile, BackendError::ConfirmationRequired, || {
            cancel(Execution::Unconfirmed)
        });
        refused(&profile, BackendError::AccessDenied, || cancel(owner()));
        refused(&profile, BackendError::Conflict, || {
            work.cancel_project(made.id, made.revision + 1, Execution::DryRun)
        });
        let plan = planned(untouched(&profile, || cancel(Execution::DryRun)).unwrap());
        assert_eq!(plan.affected[0].id, made.id.0);
        assert_eq!(plan.affected[0].code.as_deref(), Some(made.code.as_str()));

        let cancelled = applied(audited(&profile, "project.cancel", || {
            cancel(Execution::Confirm(plan.token.clone()))
        }));

        assert_eq!(cancelled.status.value, Some(WorkStatus::Cancelled));
        assert!(cancelled.cancelled_at.is_some());
        assert_eq!((&cancelled.name, &cancelled.code), (&made.name, &made.code));
    }

    #[test]
    fn a_plan_of_an_older_record_is_stale() {
        let profile = Profile::new();
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let cli = profile.external(ExternalInterface::Cli);
        let work: &dyn WorkBackend = &cli;
        let made = project(&profile, client(&profile));
        let plan = planned(
            work.cancel_project(made.id, made.revision, Execution::DryRun)
                .unwrap(),
        );
        let patch = ProjectPatch {
            name: Some("Renamed".into()),
            ..ProjectPatch::default()
        };
        let changed = work.update_project(made.id, made.revision, &patch).unwrap();

        refused(&profile, BackendError::Conflict, || {
            work.cancel_project(
                made.id,
                made.revision,
                Execution::Confirm(plan.token.clone()),
            )
        });
        refused(&profile, BackendError::PlanStale, || {
            work.cancel_project(
                made.id,
                changed.revision,
                Execution::Confirm(plan.token.clone()),
            )
        });
    }

    #[test]
    fn a_cancelled_project_accepts_no_further_change() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let made = project(&profile, client(&profile));
        let gone = applied(audited(&profile, "project.cancel", || {
            work.cancel_project(made.id, made.revision, owner())
        }));
        let cancelled = rule(RuleViolation::RecordCancelled);

        refused(&profile, cancelled, || {
            work.update_project(made.id, gone.revision, &ProjectPatch::default())
        });
        refused(&profile, cancelled, || {
            work.complete_project(made.id, gone.revision, at("2026-04-01T10:00"))
        });
        refused(&profile, cancelled, || {
            work.reopen_project(made.id, gone.revision)
        });
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            work.cancel_project(made.id, gone.revision, owner())
        });
        assert_eq!(untouched(&profile, || work.project(made.id)).unwrap(), gone);
    }

    #[test]
    fn unknown_projects_are_not_found_and_list_bounds_hold() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let id = ProjectId(unknown());

        refused(&profile, BackendError::NotFound, || work.project(id));
        refused(&profile, BackendError::NotFound, || {
            work.update_project(id, 0, &ProjectPatch::default())
        });
        refused(&profile, BackendError::NotFound, || {
            work.complete_project(id, 0, at("2026-04-01T10:00"))
        });
        refused(&profile, BackendError::NotFound, || {
            work.reopen_project(id, 0)
        });
        refused(&profile, BackendError::NotFound, || {
            work.cancel_project(id, 0, Execution::Unconfirmed)
        });
        let too_many = untouched(&profile, || {
            work.list_projects(&ProjectQuery::default(), &page(501))
        });
        assert_eq!(too_many.unwrap_err().code(), "INVALID_REQUEST");
    }

    #[test]
    fn a_list_is_filtered_and_continues_from_its_cursor() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let [first_client, other_client] = [client(&profile), client(&profile)];
        let open = project(&profile, first_client);
        let done = project(&profile, other_client);
        work.complete_project(done.id, done.revision, at("2026-04-01T10:00"))
            .unwrap();
        let ids = |query: ProjectQuery| -> Vec<ProjectId> {
            let rows = work.list_projects(&query, &page(10)).unwrap().rows;
            rows.iter().map(|row| row.id).collect()
        };

        let first = work
            .list_projects(&ProjectQuery::default(), &page(1))
            .unwrap();
        let rest = PageRequest {
            limit: Some(1),
            cursor: first.next.clone(),
        };
        let second = work.list_projects(&ProjectQuery::default(), &rest).unwrap();

        let mut seen = [first.rows[0].id, second.rows[0].id];
        seen.sort();
        let mut expected = [open.id, done.id];
        expected.sort();
        assert_eq!((seen, second.next), (expected, None));
        let of_client = ProjectQuery {
            client: Some(first_client),
            ..ProjectQuery::default()
        };
        assert_eq!(ids(of_client), [open.id]);
        let completed = ProjectQuery {
            status: Some(WorkStatus::Completed),
            ..ProjectQuery::default()
        };
        assert_eq!(ids(completed), [done.id]);
    }

    #[test]
    fn a_read_only_caller_cannot_create() {
        let profile = Profile::new();
        let request = new_project(client(&profile));
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
        let cli = profile.external(ExternalInterface::Cli);

        refused(&profile, BackendError::AccessDenied, || {
            cli.create_project(&request, None)
        });
    }

    /// Property: whatever creates are rolled back after their code was
    /// allocated, the codes of the projects that exist are unique and
    /// increase. Every interleaving of five creates is tried.
    #[test]
    fn codes_are_unique_and_increasing_across_rolled_back_creates() {
        const CREATES: u32 = 5;
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let good = new_project(client(&profile));
        // The missing status is found only after the code is taken.
        let rolled_back = NewProject {
            special_statuses: vec![SpecialStatusId(unknown())],
            ..good.clone()
        };
        let mut codes = Vec::new();

        for interleaving in 0..1u32 << CREATES {
            for step in 0..CREATES {
                if interleaving & (1 << step) == 0 {
                    codes.push(work.create_project(&good, None).unwrap().code);
                } else {
                    let error = work.create_project(&rolled_back, None).unwrap_err();
                    assert_eq!(error, BackendError::NotFound);
                }
            }
        }

        assert_eq!(codes.len(), 80);
        assert!(codes.windows(2).all(|pair| pair[0] < pair[1]), "{codes:?}");
    }
}
