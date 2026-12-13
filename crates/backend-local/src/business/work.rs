//! Jobs and their lifecycle.

use wl_application::work;
use wl_backend_api::{
    CivilDateTime, Execution, IdempotencyKey, JobId, JobPatch, JobQuery, JobRow, JobView,
    Membership, NewJob, OperationId, Outcome, Page, PageRequest, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_jobs(
    backend: &LocalBackend,
    q: &JobQuery,
    p: &PageRequest,
) -> Result<Page<JobRow>> {
    work::list_jobs(&runner(backend, OperationId::JobList)?, q, p)
}

pub(crate) fn job(backend: &LocalBackend, id: JobId) -> Result<JobView> {
    work::job(&runner(backend, OperationId::JobGet)?, id)
}

pub(crate) fn create_job(
    backend: &LocalBackend,
    r: &NewJob,
    key: Option<&IdempotencyKey>,
) -> Result<JobView> {
    work::create_job(&runner(backend, OperationId::JobCreate)?, r, key)
}

pub(crate) fn update_job(
    backend: &LocalBackend,
    id: JobId,
    rev: i64,
    p: &JobPatch,
) -> Result<JobView> {
    work::update_job(&runner(backend, OperationId::JobUpdate)?, id, rev, p)
}

pub(crate) fn complete_job(
    backend: &LocalBackend,
    id: JobId,
    rev: i64,
    completed_at: CivilDateTime,
) -> Result<JobView> {
    work::complete_job(
        &runner(backend, OperationId::JobComplete)?,
        id,
        rev,
        completed_at,
    )
}

pub(crate) fn reopen_job(backend: &LocalBackend, id: JobId, rev: i64) -> Result<JobView> {
    work::reopen_job(&runner(backend, OperationId::JobReopen)?, id, rev)
}

pub(crate) fn reassign_job(
    backend: &LocalBackend,
    id: JobId,
    rev: i64,
    to: Membership,
) -> Result<JobView> {
    work::reassign_job(&runner(backend, OperationId::JobReassign)?, id, rev, to)
}

pub(crate) fn cancel_job(
    backend: &LocalBackend,
    id: JobId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<JobView>> {
    work::cancel_job(&runner(backend, OperationId::JobCancel)?, id, rev, ex)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use wl_application::{
        AuditActor, BusinessStore, BusinessTx, CodeSeries, DatasetFiles, ProfileCatalog,
        StoredProject, WorkTx,
    };
    use wl_backend_api::{
        AccessMode, AppliesTo, BackendError, BusinessSettingsAdmin, CivilDateTime, ClientId,
        ClientView, ContactId, CrmBackend, Cursor, Execution, ExternalInterface, IdempotencyKey,
        ItemPricing, JobId, JobPatch, JobQuery, JobView, Membership, MembershipFilter, NewClient,
        NewContact, NewJob, NewPrice, NewService, NewServiceGroup, NewSpecialStatus, NewUnit,
        Outcome, PageRequest, PartyKind, Patch, PriceSource, PricingBackend, PricingMode,
        ProjectId, RateChoice, RecordId, Result, ServiceGroupId, ServiceId, SpecialStatusId,
        StatusColour, UnitId, UnitKind, UserConfirmed, UtcTimestamp, WorkBackend, WorkStatus,
        WorkflowMode,
    };
    use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, SqliteProfileCatalog};

    use super::super::test_support::Profile;

    fn database(profile: &Profile) -> PathBuf {
        let root = profile.external(ExternalInterface::Cli).root;
        let active = SqliteProfileCatalog::new(&root).active().unwrap().unwrap();
        active.location.database()
    }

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

    /// (action, detail) of the business audit rows, without code allocations.
    fn audits(profile: &Profile) -> Vec<(String, String)> {
        dump(profile)["audit_event.csv"]
            .lines()
            .skip(1)
            .map(|line| line.split(',').collect::<Vec<_>>())
            .filter(|fields| fields[3] == "business" && fields[4] != "code.allocate")
            .map(|fields| (fields[4].to_owned(), fields[8].trim_matches('"').to_owned()))
            .collect()
    }

    /// The rows of one exported table, by column name.
    fn rows(profile: &Profile, table: &str, columns: &[&str]) -> Vec<Vec<String>> {
        let csv = dump(profile).remove(table).expect("an exported table");
        let mut lines = csv.lines().map(|line| {
            let fields = line.split(',').map(|field| field.trim_matches('"'));
            fields.map(str::to_owned).collect::<Vec<_>>()
        });
        let header = lines.next().expect("a header");
        let at = |name: &&str| header.iter().position(|column| column == name).unwrap();
        let wanted: Vec<_> = columns.iter().map(at).collect();
        lines
            .map(|line| wanted.iter().map(|&index| line[index].clone()).collect())
            .collect()
    }

    /// (job, from, to, audit sequence) of every membership change.
    fn membership_changes(profile: &Profile) -> Vec<Vec<String>> {
        let columns = ["job_id", "from_project_id", "to_project_id", "audit_seq"];
        rows(profile, "job_membership_change.csv", &columns)
    }

    /// The sequences of the reassignment audit rows, oldest first.
    fn reassignment_audits(profile: &Profile) -> Vec<String> {
        rows(profile, "audit_event.csv", &["seq", "action"])
            .into_iter()
            .filter(|row| row[1] == "job.reassign")
            .map(|row| row[0].clone())
            .collect()
    }

    /// Runs a mutation and checks it left exactly one business audit row.
    fn audited<T>(
        profile: &Profile,
        action: &str,
        detail: &str,
        run: impl FnOnce() -> Result<T>,
    ) -> T {
        let mut expected = audits(profile);
        let done = run().unwrap();
        expected.push((action.to_owned(), detail.to_owned()));
        assert_eq!(audits(profile), expected);
        done
    }

    fn untouched<T>(profile: &Profile, run: impl FnOnce() -> T) -> T {
        let before = dump(profile);
        let done = run();
        assert_eq!(dump(profile), before);
        done
    }

    /// Asserts the exact code and reason, and that nothing was written.
    fn refused<T: std::fmt::Debug>(
        profile: &Profile,
        code: &str,
        reason: Option<&str>,
        run: impl FnOnce() -> Result<T>,
    ) {
        let error = untouched(profile, run).unwrap_err();
        assert_eq!((error.code(), error.reason_code()), (code, reason));
    }

    fn rule<T: std::fmt::Debug>(profile: &Profile, reason: &str, run: impl FnOnce() -> Result<T>) {
        refused(profile, "RULE_VIOLATION", Some(reason), run);
    }

    fn owner() -> Execution {
        Execution::Owner(UserConfirmed::by_owner())
    }

    fn applied<T>(outcome: Result<Outcome<T>>) -> Result<T> {
        match outcome? {
            Outcome::Applied(value) => Ok(value),
            Outcome::Planned(_) => Err(BackendError::InvalidValue),
        }
    }

    fn unknown() -> RecordId {
        RecordId::from_bytes([9; 16])
    }

    fn at(text: &str) -> CivilDateTime {
        CivilDateTime::parse(text).unwrap()
    }

    fn client(profile: &Profile, kind: PartyKind) -> ClientView {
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
        profile.gui.create_client(&request, None).unwrap()
    }

    fn contact(profile: &Profile, client: ClientId) -> ContactId {
        let request = NewContact {
            client,
            salutation: None,
            name: "Contact".into(),
            role: None,
            notes: None,
            emails: Vec::new(),
            phones: Vec::new(),
        };
        profile.gui.create_contact(&request, None).unwrap().id
    }

    struct Catalogue {
        group: ServiceGroupId,
        service: ServiceId,
        unit: UnitId,
    }

    /// A service priced at 0.12 EUR a word.
    fn catalogue(profile: &Profile) -> Catalogue {
        let gui = &profile.gui;
        let group = NewServiceGroup {
            parent: None,
            name: "Group".into(),
        };
        let group = gui.create_service_group(&group, None).unwrap().id;
        let service = NewService {
            group,
            name: "Service".into(),
            service_type: "translation".into(),
            source_language: None,
            target_language: None,
        };
        let service = gui.create_service(&service, None).unwrap().id;
        let unit = NewUnit {
            kind: UnitKind::Words,
            name: "word".into(),
        };
        let unit = applied(gui.create_unit(&unit, None, owner())).unwrap().id;
        let price = NewPrice {
            client: None,
            service,
            unit,
            currency: "EUR".into(),
            unit_price: "0.12".into(),
        };
        applied(gui.create_price(&price, None, owner())).unwrap();
        Catalogue {
            group,
            service,
            unit,
        }
    }

    fn per_word(unit: UnitId, quantity: &str, rate: RateChoice) -> ItemPricing {
        ItemPricing {
            mode: PricingMode::PerUnit,
            unit: Some(unit),
            quantity: Some(quantity.into()),
            conversion: None,
            rate,
        }
    }

    fn free() -> ItemPricing {
        ItemPricing {
            mode: PricingMode::Free,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Resolve,
        }
    }

    fn new_job(client: ClientId) -> NewJob {
        NewJob {
            client,
            project: None,
            contact: None,
            name: "Job".into(),
            client_reference: None,
            po_number: None,
            service_group: None,
            service: None,
            currency: None,
            pricing: free(),
            assigned_at: None,
            deadline_at: None,
            work_notes: None,
            instructions: None,
            special_statuses: Vec::new(),
        }
    }

    fn job(profile: &Profile, client: ClientId) -> JobView {
        profile.gui.create_job(&new_job(client), None).unwrap()
    }

    /// A project of `client`, written without the project service.
    fn project(profile: &Profile, client: ClientId, byte: u8) -> ProjectId {
        let id = ProjectId(RecordId::from_bytes([byte; 16]));
        let created_at = UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap();
        profile
            .gui
            .0
            .store()
            .write(|tx| {
                let code = tx.allocate_code(CodeSeries::Project, created_at, AuditActor::Gui)?;
                tx.insert_project(&StoredProject {
                    id,
                    code,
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
                })
            })
            .unwrap();
        id
    }

    fn set_mode(profile: &Profile, mode: WorkflowMode) {
        let revision = profile.gui.workflow().unwrap().revision;
        profile.gui.set_workflow_mode(mode, revision).unwrap();
    }

    fn status(profile: &Profile, name: &str, applies_to: AppliesTo) -> SpecialStatusId {
        let request = NewSpecialStatus {
            name: name.into(),
            colour: StatusColour::Amber,
            applies_to,
        };
        profile.gui.define_special_status(&request).unwrap().id
    }

    fn renamed(name: &str) -> JobPatch {
        JobPatch {
            name: Some(name.into()),
            ..JobPatch::default()
        }
    }

    fn repriced(pricing: ItemPricing) -> JobPatch {
        JobPatch {
            pricing: Some(pricing),
            ..JobPatch::default()
        }
    }

    #[test]
    fn a_job_is_created_priced_audited_and_reads_back() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client);
        let catalogue = catalogue(&profile);
        let held = status(&profile, "On hold", AppliesTo::Jobs);
        let request = NewJob {
            contact: Some(contact(&profile, client.id)),
            client_reference: Some("REF".into()),
            po_number: Some("PO".into()),
            service_group: Some(catalogue.group),
            service: Some(catalogue.service),
            pricing: per_word(catalogue.unit, "1000", RateChoice::Resolve),
            assigned_at: Some(at("2026-03-10T09:00")),
            deadline_at: Some(at("2026-03-12T18:00")),
            special_statuses: vec![held],
            ..new_job(client.id)
        };

        let made = audited(&profile, "job.create", "", || {
            gui.create_job(&request, None)
        });
        let read = untouched(&profile, || gui.job(made.id)).unwrap();

        assert_eq!(read, made);
        assert_eq!(made.code, "JB-000001");
        assert_eq!(made.status.value, Some(WorkStatus::Open));
        assert_eq!(made.pricing.currency, "EUR");
        assert_eq!(made.pricing.rate.as_deref(), Some("0.12"));
        assert_eq!(made.pricing.total.amount, "120.00");
        assert_eq!(made.pricing.price_source.value, Some(PriceSource::General));
        assert_eq!(made.contact, request.contact);
        assert_eq!(made.special_statuses, [held]);
        assert_eq!(made.assigned_at, request.assigned_at);
        assert_eq!(made.origin, None);
    }

    #[test]
    fn a_keyed_create_replays_without_a_second_job() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let key = IdempotencyKey("k1".into());
        let first = gui.create_job(&new_job(client), Some(&key)).unwrap();

        let again = untouched(&profile, || gui.create_job(&new_job(client), Some(&key)));

        assert_eq!(again.unwrap(), first);
        refused(&profile, "IDEMPOTENCY_KEY_REUSED", None, || {
            let other = NewJob {
                name: "Other".into(),
                ..new_job(client)
            };
            gui.create_job(&other, Some(&key))
        });
    }

    #[test]
    fn a_new_job_needs_an_active_client_and_references_of_that_client() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let mine = client(&profile, PartyKind::Client).id;
        let other = client(&profile, PartyKind::Client).id;
        let prospect = client(&profile, PartyKind::Prospect).id;
        let their_contact = contact(&profile, other);
        let their_project = project(&profile, other, 2);
        let create = |request: NewJob| move || gui.create_job(&request, None);

        rule(&profile, "PROSPECT_NOT_ALLOWED", create(new_job(prospect)));
        rule(
            &profile,
            "CLIENT_MISMATCH",
            create(NewJob {
                contact: Some(their_contact),
                ..new_job(mine)
            }),
        );
        rule(
            &profile,
            "CLIENT_MISMATCH",
            create(NewJob {
                project: Some(their_project),
                ..new_job(mine)
            }),
        );
        refused(
            &profile,
            "NOT_FOUND",
            None,
            create(new_job(ClientId(unknown()))),
        );
        refused(
            &profile,
            "NOT_FOUND",
            None,
            create(NewJob {
                project: Some(ProjectId(unknown())),
                ..new_job(mine)
            }),
        );
        let gone = contact(&profile, mine);
        let revision = gui.contact(gone).unwrap().revision;
        gui.archive_contact(gone, revision).unwrap();
        rule(
            &profile,
            "ARCHIVED_REFERENCE",
            create(NewJob {
                contact: Some(gone),
                ..new_job(mine)
            }),
        );
        let catalogue = catalogue(&profile);
        let group = NewServiceGroup {
            parent: None,
            name: "Old".into(),
        };
        let old = gui.create_service_group(&group, None).unwrap();
        gui.archive_service_group(old.id, old.revision).unwrap();
        rule(
            &profile,
            "ARCHIVED_REFERENCE",
            create(NewJob {
                service_group: Some(old.id),
                ..new_job(mine)
            }),
        );
        let service = gui.service(catalogue.service).unwrap();
        gui.archive_service(service.id, service.revision).unwrap();
        rule(
            &profile,
            "ARCHIVED_REFERENCE",
            create(NewJob {
                service: Some(service.id),
                ..new_job(mine)
            }),
        );
        let revision = gui.client(mine).unwrap().revision;
        applied(gui.archive_client(mine, revision, owner())).unwrap();
        rule(&profile, "ARCHIVED_REFERENCE", create(new_job(mine)));
    }

    #[test]
    fn a_new_job_with_a_bad_field_is_refused() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let long_line = "n".repeat(513);
        let long_text = "n".repeat(65_537);
        let cases = [
            (
                NewJob {
                    name: "  ".into(),
                    ..new_job(client)
                },
                "REQUIRED",
            ),
            (
                NewJob {
                    name: long_line.clone(),
                    ..new_job(client)
                },
                "TOO_LONG",
            ),
            (
                NewJob {
                    po_number: Some(long_line),
                    ..new_job(client)
                },
                "TOO_LONG",
            ),
            (
                NewJob {
                    work_notes: Some(long_text),
                    ..new_job(client)
                },
                "TOO_LONG",
            ),
            (
                NewJob {
                    instructions: Some("a\0b".into()),
                    ..new_job(client)
                },
                "MALFORMED",
            ),
            (
                NewJob {
                    assigned_at: Some(at("2026-03-10T09:00")),
                    deadline_at: Some(at("2026-03-10T08:59")),
                    ..new_job(client)
                },
                "DATE_ORDER",
            ),
        ];
        for (request, reason) in cases {
            refused(&profile, "VALIDATION_FAILED", Some(reason), || {
                gui.create_job(&request, None)
            });
        }
    }

    #[test]
    fn the_mode_decides_which_membership_is_new() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let project = project(&profile, client, 2);
        let alone = job(&profile, client);
        let inside = NewJob {
            project: Some(project),
            ..new_job(client)
        };
        let bound = gui.create_job(&inside, None).unwrap();
        assert_eq!(bound.project, Some(project));

        set_mode(&profile, WorkflowMode::Project);
        rule(&profile, "MODE_REQUIRES_PROJECT", || {
            gui.create_job(&new_job(client), None)
        });
        rule(&profile, "MODE_FORBIDS_DETACH", || {
            gui.reassign_job(bound.id, bound.revision, Membership::Independent)
        });
        set_mode(&profile, WorkflowMode::Independent);
        rule(&profile, "MODE_FORBIDS_PROJECT_JOB", || {
            gui.create_job(&inside, None)
        });
        rule(&profile, "MODE_FORBIDS_PROJECT_JOB", || {
            gui.reassign_job(alone.id, alone.revision, Membership::Project(project))
        });
        // Existing work stays editable in every mode.
        gui.update_job(bound.id, bound.revision, &renamed("Still editable"))
            .unwrap();
    }

    #[test]
    fn a_reassignment_is_refused_when_it_cannot_apply() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let mine = client(&profile, PartyKind::Client).id;
        let other = client(&profile, PartyKind::Client).id;
        let theirs = project(&profile, other, 2);
        let made = job(&profile, mine);
        let (id, revision) = (made.id, made.revision);
        let to = |target| move || gui.reassign_job(id, revision, target);

        rule(&profile, "CLIENT_MISMATCH", to(Membership::Project(theirs)));
        rule(&profile, "INVALID_TRANSITION", to(Membership::Independent));
        refused(
            &profile,
            "NOT_FOUND",
            None,
            to(Membership::Project(ProjectId(unknown()))),
        );
        gui.update_job(id, revision, &renamed("Moved on")).unwrap();
        refused(
            &profile,
            "REVISION_CONFLICT",
            None,
            to(Membership::Independent),
        );
    }

    #[test]
    fn a_job_is_attached_moved_and_detached_with_a_record_of_each() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let [first, second] = [2, 3].map(|byte| project(&profile, client, byte));
        let mut held = job(&profile, client);
        let pricing = held.pricing.clone();
        let steps = [
            (Membership::Project(first), Some(first), "attach"),
            (Membership::Project(second), Some(second), "move"),
            (Membership::Independent, None, "detach"),
        ];
        let mut expected = Vec::new();
        for (to, project, detail) in steps {
            let from = held.project;
            held = audited(&profile, "job.reassign", detail, || {
                gui.reassign_job(held.id, held.revision, to)
            });
            assert_eq!(held.project, project);
            assert_eq!(held.pricing, pricing);
            assert_eq!(gui.job(held.id).unwrap(), held);
            expected.push([
                held.id.0.to_string(),
                from.map_or_else(String::new, |id| id.0.to_string()),
                project.map_or_else(String::new, |id| id.0.to_string()),
                reassignment_audits(&profile).pop().expect("an audit row"),
            ]);
        }
        let mut changes = membership_changes(&profile);
        changes.sort_by_key(|change| change[3].parse::<i64>().unwrap());
        assert_eq!(changes, expected);
    }

    #[test]
    fn a_patch_without_pricing_keeps_the_snapshot() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let catalogue = catalogue(&profile);
        let request = NewJob {
            service: Some(catalogue.service),
            pricing: per_word(catalogue.unit, "1000", RateChoice::Resolve),
            client_reference: Some("REF".into()),
            ..new_job(client)
        };
        let made = gui.create_job(&request, None).unwrap();
        // Neither the price nor the service is read again.
        let service = gui.service(catalogue.service).unwrap();
        gui.archive_service(service.id, service.revision).unwrap();
        let patch = JobPatch {
            client_reference: Patch::Clear,
            po_number: Patch::Set("PO".into()),
            service: Patch::Set(catalogue.service),
            ..renamed("Renamed")
        };

        let updated = audited(&profile, "job.update", "", || {
            gui.update_job(made.id, made.revision, &patch)
        });

        assert_eq!(updated.pricing, made.pricing);
        assert_eq!(updated.name, "Renamed");
        assert_eq!(updated.client_reference, None);
        assert_eq!(updated.po_number.as_deref(), Some("PO"));
        assert!(updated.revision > made.revision);
        assert_eq!(gui.job(made.id).unwrap(), updated);
    }

    #[test]
    fn a_pricing_patch_replaces_the_snapshot() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let catalogue = catalogue(&profile);
        let made = job(&profile, client);
        let patch = repriced(per_word(
            catalogue.unit,
            "10",
            RateChoice::Manual("0.5".into()),
        ));

        let updated = audited(&profile, "job.update", "", || {
            gui.update_job(made.id, made.revision, &patch)
        });

        assert_eq!(updated.pricing.total.amount, "5.00");
        assert_eq!(
            updated.pricing.price_source.value,
            Some(PriceSource::Manual)
        );
    }

    #[test]
    fn an_update_is_refused_and_writes_nothing() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let mine = client(&profile, PartyKind::Client).id;
        let other = client(&profile, PartyKind::Client).id;
        let theirs = contact(&profile, other);
        let wrong = status(&profile, "Projects only", AppliesTo::Projects);
        let request = NewJob {
            assigned_at: Some(at("2026-03-10T09:00")),
            ..new_job(mine)
        };
        let made = gui.create_job(&request, None).unwrap();
        let (id, revision) = (made.id, made.revision);
        let update = |patch: JobPatch| move || gui.update_job(id, revision, &patch);

        rule(
            &profile,
            "CLIENT_MISMATCH",
            update(JobPatch {
                contact: Patch::Set(theirs),
                ..renamed("Changed")
            }),
        );
        refused(
            &profile,
            "VALIDATION_FAILED",
            Some("DATE_ORDER"),
            update(JobPatch {
                deadline_at: Patch::Set(at("2026-03-09T09:00")),
                ..JobPatch::default()
            }),
        );
        refused(
            &profile,
            "VALIDATION_FAILED",
            Some("OUT_OF_RANGE"),
            update(JobPatch {
                special_statuses: Some(vec![wrong]),
                ..renamed("Changed")
            }),
        );
        refused(
            &profile,
            "VALIDATION_FAILED",
            Some("REQUIRED"),
            update(renamed("")),
        );
        refused(&profile, "NOT_FOUND", None, || {
            gui.update_job(JobId(unknown()), revision, &renamed("Changed"))
        });
        gui.update_job(id, revision, &renamed("Once")).unwrap();
        refused(
            &profile,
            "REVISION_CONFLICT",
            None,
            update(renamed("Twice")),
        );
    }

    #[test]
    fn a_job_is_completed_and_reopened() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let made = job(&profile, client);
        let finished = at("2026-03-11T12:30");

        rule(&profile, "INVALID_TRANSITION", || {
            gui.reopen_job(made.id, made.revision)
        });
        let done = audited(&profile, "job.complete", "", || {
            gui.complete_job(made.id, made.revision, finished)
        });
        assert_eq!(done.status.value, Some(WorkStatus::Completed));
        assert_eq!(done.completed_at, Some(finished));
        assert_eq!(done.pricing, made.pricing);
        refused(&profile, "REVISION_CONFLICT", None, || {
            gui.complete_job(made.id, made.revision, finished)
        });
        rule(&profile, "INVALID_TRANSITION", || {
            gui.complete_job(done.id, done.revision, finished)
        });
        rule(&profile, "INVALID_TRANSITION", || {
            applied(gui.cancel_job(done.id, done.revision, owner()))
        });
        refused(&profile, "REVISION_CONFLICT", None, || {
            gui.reopen_job(made.id, made.revision)
        });
        let open = audited(&profile, "job.reopen", "", || {
            gui.reopen_job(done.id, done.revision)
        });
        assert_eq!(open.status.value, Some(WorkStatus::Open));
        assert_eq!(open.completed_at, None);
    }

    #[test]
    fn a_job_is_cancelled_only_when_confirmed_and_then_stays_so() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let project = project(&profile, client, 2);
        let made = job(&profile, client);
        let (id, revision) = (made.id, made.revision);
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let cli = profile.external(ExternalInterface::Cli);

        refused(&profile, "CONFIRMATION_REQUIRED", None, || {
            cli.cancel_job(id, revision, Execution::Unconfirmed)
        });
        let planned = untouched(&profile, || cli.cancel_job(id, revision, Execution::DryRun));
        assert!(matches!(planned, Ok(Outcome::Planned(_))));
        let cancelled = audited(&profile, "job.cancel", "confirmed", || {
            applied(gui.cancel_job(id, revision, owner()))
        });

        assert_eq!(cancelled.status.value, Some(WorkStatus::Cancelled));
        assert!(cancelled.cancelled_at.is_some());
        assert_eq!(cancelled.pricing, made.pricing);
        let now = cancelled.revision;
        rule(&profile, "RECORD_CANCELLED", || {
            gui.update_job(id, now, &renamed("Changed"))
        });
        rule(&profile, "RECORD_CANCELLED", || {
            gui.complete_job(id, now, at("2026-03-11T12:30"))
        });
        rule(&profile, "RECORD_CANCELLED", || gui.reopen_job(id, now));
        rule(&profile, "RECORD_CANCELLED", || {
            gui.reassign_job(id, now, Membership::Project(project))
        });
        rule(&profile, "RECORD_CANCELLED", || {
            applied(gui.cancel_job(id, now, owner()))
        });
        refused(&profile, "REVISION_CONFLICT", None, || {
            applied(gui.cancel_job(id, revision, owner()))
        });
    }

    #[test]
    fn jobs_are_listed_in_pages_and_filtered_without_an_audit_row() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let project = project(&profile, client, 2);
        let alone = job(&profile, client);
        let inside = NewJob {
            project: Some(project),
            ..new_job(client)
        };
        let bound = gui.create_job(&inside, None).unwrap();
        let list = |query: JobQuery, page: PageRequest| {
            untouched(&profile, || gui.list_jobs(&query, &page)).unwrap()
        };
        let mut page = PageRequest {
            limit: Some(1),
            cursor: None,
        };
        let first = list(JobQuery::default(), page.clone());
        page.cursor = first.next.clone();
        let second = list(JobQuery::default(), page);

        let mut ids = [first.rows[0].id, second.rows[0].id];
        ids.sort_by_key(|id| id.0.to_string());
        let mut expected = [alone.id, bound.id];
        expected.sort_by_key(|id| id.0.to_string());
        assert_eq!(ids, expected);
        assert_eq!(second.next, None);
        let only = JobQuery {
            membership: Some(MembershipFilter::Project(project)),
            ..JobQuery::default()
        };
        let rows = list(only, PageRequest::default()).rows;
        assert_eq!(rows.len(), 1);
        assert_eq!((rows[0].id, rows[0].project), (bound.id, Some(project)));
        assert_eq!(rows[0].total.amount, "0.00");
        assert_eq!(rows[0].revision, bound.revision);
        refused(&profile, "INVALID_REQUEST", Some("CURSOR"), || {
            let bad = PageRequest {
                limit: None,
                cursor: Some(Cursor("altered".into())),
            };
            gui.list_jobs(&JobQuery::default(), &bad)
        });
        refused(&profile, "NOT_FOUND", None, || gui.job(JobId(unknown())));
    }

    #[test]
    fn entered_text_is_kept_verbatim() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = client(&profile, PartyKind::Client).id;
        let text = "  line one\r\nline two \u{1F600} \u{5e9}\u{5dc}\u{5d5}\u{5dd}\n  ";
        let request = NewJob {
            name: " Name \u{202e}x ".into(),
            work_notes: Some(text.into()),
            instructions: Some("n".repeat(65_536)),
            ..new_job(client)
        };

        let made = gui.create_job(&request, None).unwrap();
        let read = gui.job(made.id).unwrap();

        assert_eq!(read.name, request.name);
        assert_eq!(read.work_notes, request.work_notes);
        assert_eq!(read.instructions, request.instructions);
    }

    fn sqlite3(profile: &Profile, input: &str) -> String {
        let mut child = Command::new("sqlite3")
            .arg("-bail")
            .arg(database(profile))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("sqlite3 is missing");
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    }

    /// The codes, clients and jobs of `v3-rows.sql`, as schema 4 holds them: every
    /// column the schema added is empty or its default.
    fn load_v3_rows(profile: &Profile) {
        let script = include_str!("../../../../tests/fixtures/schema/v3-rows.sql");
        for table in ["code_allocation", "client", "job"] {
            let start = script.find(&format!("INSERT INTO {table}(")).unwrap();
            let end = start + script[start..].find(";\n").unwrap() + 2;
            sqlite3(profile, &script[start..end]);
        }
    }

    fn legacy_job(number: u8) -> JobId {
        JobId(RecordId::parse(&format!("b{number:031}")).unwrap())
    }

    /// The stored bytes of the price, status and currency of a job.
    fn raw(profile: &Profile, id: JobId) -> String {
        let query = format!(
            "SELECT hex(status), hex(currency), quote(pricing_mode), quote(price_source),
                quantity, unit_price_minor, amount_minor FROM job WHERE id='{}';",
            id.0
        );
        sqlite3(profile, &query)
    }

    #[test]
    fn a_schema_3_job_reads_as_legacy_and_keeps_its_bytes() {
        let profile = Profile::new();
        let gui = &profile.gui;
        load_v3_rows(&profile);

        let first = gui.job(legacy_job(1)).unwrap();
        let unknown = gui.job(legacy_job(4)).unwrap();

        assert_eq!(first.pricing.price_source.value, Some(PriceSource::Legacy));
        assert_eq!(first.pricing.rate.as_deref(), Some("0.12"));
        assert_eq!(first.pricing.quantity, "1000");
        assert_eq!(first.pricing.total.amount, "120.00");
        assert!(unknown.status.needs_review);
        assert_eq!(unknown.status.code, "in-r\u{e9}vision ");
        // The scale of an unknown currency is unknown, so no amount is shown.
        assert_eq!(unknown.pricing.currency, "XBT");
        assert_eq!(unknown.pricing.rate, None);
        assert_eq!(unknown.pricing.total.amount, "");
        let rows = gui.list_jobs(&JobQuery::default(), &PageRequest::default());
        assert_eq!(rows.unwrap().rows.len(), 4);

        for number in [1, 4] {
            let id = legacy_job(number);
            let before = raw(&profile, id);
            let revision = gui.job(id).unwrap().revision;
            audited(&profile, "job.update", "", || {
                gui.update_job(id, revision, &renamed("Edited"))
            });
            assert_eq!(raw(&profile, id), before);
        }
    }

    #[test]
    fn the_first_pricing_edit_of_a_schema_3_job_writes_a_full_snapshot() {
        let profile = Profile::new();
        let gui = &profile.gui;
        load_v3_rows(&profile);
        let catalogue = catalogue(&profile);
        let id = legacy_job(1);
        let revision = gui.job(id).unwrap().revision;
        let patch = repriced(per_word(
            catalogue.unit,
            "100",
            RateChoice::Manual("0.2".into()),
        ));

        let updated = gui.update_job(id, revision, &patch).unwrap();

        assert_eq!(
            updated.pricing.price_source.value,
            Some(PriceSource::Manual)
        );
        assert_eq!(updated.pricing.total.amount, "20.00");
        let stored = raw(&profile, id);
        assert!(
            stored.ends_with("|'per_unit'|'manual'|100|0|2000\n"),
            "{stored}"
        );
    }

    #[test]
    fn a_stored_code_this_version_does_not_know_is_not_written_over() {
        let profile = Profile::new();
        let gui = &profile.gui;
        load_v3_rows(&profile);
        let id = legacy_job(4);
        let revision = gui.job(id).unwrap().revision;
        let review = "NEEDS_REVIEW_READ_ONLY";

        refused(&profile, review, None, || {
            gui.update_job(id, revision, &repriced(free()))
        });
        refused(&profile, review, None, || {
            gui.complete_job(id, revision, at("2026-03-11T12:30"))
        });
        refused(&profile, review, None, || gui.reopen_job(id, revision));
        refused(&profile, review, None, || {
            applied(gui.cancel_job(id, revision, owner()))
        });
    }
}
