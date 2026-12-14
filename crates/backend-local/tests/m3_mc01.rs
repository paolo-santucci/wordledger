//! MC-01: a job created through the graphical interface's backend reads the same
//! through the real command line binary, in each workflow mode, and both refuse
//! a forbidden creation in the same words. Synthetic data only.
//!
//! Build the binary first: `cargo build -p wordlegger-cli --locked`.

#[path = "support/profile.rs"]
mod profile;

#[path = "../../../tests/support/executable.rs"]
mod executable;

use std::{
    fmt::Debug,
    fs,
    process::{Command, Output},
};

use profile::{Profile, isolated};
use wl_backend_api::{
    AccessMode, Amount, BackendError, BusinessSettingsAdmin, CivilDateTime, ClientId, ClientView,
    Coded, ContactId, CrmBackend, Execution, ExternalInterface, ItemPricing, JobId, JobQuery,
    JobView, NewClient, NewContact, NewJob, NewPrice, NewProject, NewService, NewServiceGroup,
    NewUnit, Outcome, PageRequest, PartyKind, PriceView, PricingBackend, PricingMode, PricingView,
    ProjectId, ProjectQuery, ProjectView, RateChoice, Result, RuleViolation, ServiceGroupId,
    ServiceId, UnitId, UnitKind, UnitSnapshot, UserConfirmed, WorkBackend, WorkflowMode,
};

const MODES: [WorkflowMode; 3] = [
    WorkflowMode::Mixed,
    WorkflowMode::Project,
    WorkflowMode::Independent,
];

// The CLI writes compact JSON with the keys in the order of the contract's
// types, so the expected answer is built from the GUI's view and compared whole.

fn text(value: &str) -> String {
    let escaped = value
        .replace('\\', "\\\\")
        .replace('"', "\\\"")
        .replace('\n', "\\n");
    format!("\"{escaped}\"")
}

fn optional<T>(value: Option<T>, form: impl FnOnce(T) -> String) -> String {
    value.map_or_else(|| "null".to_owned(), form)
}

fn object(fields: &[(&str, String)]) -> String {
    let fields: Vec<String> = fields
        .iter()
        .map(|(key, value)| format!("{}:{value}", text(key)))
        .collect();
    format!("{{{}}}", fields.join(","))
}

/// `PerUnit` as `per_unit`: the serialized name of a unit variant.
fn variant(value: impl Debug) -> String {
    let mut name = String::new();
    for letter in format!("{value:?}").chars() {
        if letter.is_uppercase() && !name.is_empty() {
            name.push('_');
        }
        name.extend(letter.to_lowercase());
    }
    text(&name)
}

fn coded<T: Debug + Copy>(coded: &Coded<T>) -> String {
    object(&[
        ("value", optional(coded.value, variant)),
        ("code", text(&coded.code)),
        ("needs_review", coded.needs_review.to_string()),
    ])
}

fn amount(amount: &Amount) -> String {
    object(&[
        ("currency", text(&amount.currency)),
        ("amount", text(&amount.amount)),
    ])
}

fn date_time(value: Option<CivilDateTime>) -> String {
    optional(value, |at| text(&at.to_string()))
}

fn unit_snapshot(unit: &UnitSnapshot) -> String {
    object(&[
        ("id", text(&unit.id.0.to_string())),
        ("kind", coded(&unit.kind)),
        ("name", text(&unit.name)),
    ])
}

fn pricing_json(pricing: &PricingView) -> String {
    assert_eq!(pricing.conversion, None, "no job here converts units");
    object(&[
        ("mode", coded(&pricing.mode)),
        ("currency", text(&pricing.currency)),
        ("quantity", text(&pricing.quantity)),
        ("unit", optional(pricing.unit.as_ref(), unit_snapshot)),
        ("conversion", "null".to_owned()),
        ("rate", optional(pricing.rate.as_deref(), text)),
        ("price_source", coded(&pricing.price_source)),
        (
            "price",
            optional(pricing.price, |id| text(&id.0.to_string())),
        ),
        (
            "minimum_fee_applied",
            optional(pricing.minimum_fee_applied.as_ref(), amount),
        ),
        ("total", amount(&pricing.total)),
    ])
}

fn job_json(job: &JobView) -> String {
    assert!(job.special_statuses.is_empty() && job.origin.is_none());
    object(&[
        ("id", text(&job.id.0.to_string())),
        ("code", text(&job.code)),
        ("client", text(&job.client.0.to_string())),
        (
            "project",
            optional(job.project, |id| text(&id.0.to_string())),
        ),
        (
            "contact",
            optional(job.contact, |id| text(&id.0.to_string())),
        ),
        ("name", text(&job.name)),
        (
            "client_reference",
            optional(job.client_reference.as_deref(), text),
        ),
        ("po_number", optional(job.po_number.as_deref(), text)),
        (
            "service_group",
            optional(job.service_group, |id| text(&id.0.to_string())),
        ),
        (
            "service",
            optional(job.service, |id| text(&id.0.to_string())),
        ),
        ("pricing", pricing_json(&job.pricing)),
        ("assigned_at", date_time(job.assigned_at)),
        ("deadline_at", date_time(job.deadline_at)),
        ("completed_at", date_time(job.completed_at)),
        (
            "cancelled_at",
            optional(job.cancelled_at, |at| text(&at.to_rfc3339())),
        ),
        ("status", coded(&job.status)),
        ("work_notes", optional(job.work_notes.as_deref(), text)),
        ("instructions", optional(job.instructions.as_deref(), text)),
        ("special_statuses", "[]".to_owned()),
        ("origin", "null".to_owned()),
        ("billing", text("unbilled")),
        ("created_at", text(&job.created_at.to_rfc3339())),
        ("revision", job.revision.to_string()),
    ])
}

/// The records every job of this test names.
struct Records {
    client: ClientView,
    contact: ContactId,
    group: ServiceGroupId,
    service: ServiceId,
    unit: UnitId,
    price: PriceView,
}

fn applied<T: Debug>(outcome: Result<Outcome<T>>) -> T {
    match outcome.unwrap() {
        Outcome::Applied(value) => value,
        Outcome::Planned(plan) => panic!("not applied: {plan:?}"),
    }
}

fn owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

fn records(profile: &Profile) -> Records {
    let gui = &profile.gui;
    let client = gui
        .create_client(
            &NewClient {
                kind: PartyKind::Client,
                name: "Synthetic client".into(),
                company: None,
                salutation: None,
                address: None,
                country: None,
                website: None,
                application_info: None,
                vat_id: None,
                tax_code: None,
                categories: Vec::new(),
                notes: Some("Synthetic client note".into()),
                locale: None,
                emails: Vec::new(),
                phones: Vec::new(),
                currency: Some("EUR".into()),
                minimum_fee: None,
                invoice_threshold: None,
                invoice_period: None,
                payment_terms_days: None,
            },
            None,
        )
        .unwrap();
    let contact = gui
        .create_contact(
            &NewContact {
                client: client.id,
                salutation: None,
                name: "Synthetic contact".into(),
                role: None,
                notes: None,
                emails: Vec::new(),
                phones: Vec::new(),
            },
            None,
        )
        .unwrap();
    let group = gui
        .create_service_group(
            &NewServiceGroup {
                parent: None,
                name: "Synthetic group".into(),
            },
            None,
        )
        .unwrap();
    let service = gui
        .create_service(
            &NewService {
                group: group.id,
                name: "Synthetic service".into(),
                service_type: "translation".into(),
                source_language: None,
                target_language: None,
            },
            None,
        )
        .unwrap();
    let new_unit = NewUnit {
        kind: UnitKind::Words,
        name: "Synthetic words".into(),
    };
    let unit = applied(gui.create_unit(&new_unit, None, owner()));
    let new_price = NewPrice {
        client: None,
        service: service.id,
        unit: unit.id,
        currency: "EUR".into(),
        unit_price: "0.085".into(),
    };
    let price = applied(gui.create_price(&new_price, None, owner()));
    Records {
        client,
        contact: contact.id,
        group: group.id,
        service: service.id,
        unit: unit.id,
        price,
    }
}

fn new_project(client: ClientId) -> NewProject {
    NewProject {
        client,
        name: "Synthetic project".into(),
        description: None,
        start_at: None,
        deadline_at: None,
        special_statuses: Vec::new(),
    }
}

fn new_job(records: &Records, project: Option<ProjectId>) -> NewJob {
    let at = |value| Some(CivilDateTime::parse(value).unwrap());
    NewJob {
        client: records.client.id,
        project,
        contact: Some(records.contact),
        name: "Synthetic job".into(),
        client_reference: Some("Synthetic reference".into()),
        po_number: Some("PO-SYNTHETIC".into()),
        service_group: Some(records.group),
        service: Some(records.service),
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::PerUnit,
            unit: Some(records.unit),
            quantity: Some("1235".into()),
            conversion: None,
            rate: RateChoice::Resolve,
        },
        assigned_at: at("2026-11-02T09:00"),
        deadline_at: at("2026-11-20T18:00"),
        work_notes: Some("Synthetic note\nsecond line".into()),
        instructions: Some("Synthetic instructions".into()),
        special_statuses: Vec::new(),
    }
}

/// Creates a job through the GUI and completes it, so that its timeline is full.
fn job_through_the_gui(profile: &Profile, records: &Records, project: Option<ProjectId>) -> JobId {
    let request = new_job(records, project);
    let job = profile.gui.create_job(&request, None).unwrap();
    let completed_at = CivilDateTime::parse("2026-11-19T12:30").unwrap();
    let job = profile
        .gui
        .complete_job(job.id, job.revision, completed_at)
        .unwrap();

    // What the command line is then compared with is what was entered.
    assert_eq!(job.client, records.client.id);
    assert_eq!(job.project, project);
    assert_eq!(job.contact, Some(records.contact));
    assert_eq!(job.work_notes, request.work_notes);
    assert_eq!(job.assigned_at, request.assigned_at);
    assert_eq!(job.deadline_at, request.deadline_at);
    assert_eq!(job.completed_at, Some(completed_at));
    assert_eq!(job.pricing.rate.as_deref(), Some("0.085"));
    assert_eq!(job.pricing.price, Some(records.price.id));
    assert_eq!(job.pricing.price_source.code, "general");
    assert_eq!(job.pricing.total.amount, "104.98");
    job.id
}

fn cli(args: &[&str]) -> Output {
    let binary = format!("wordlegger-cli{}", std::env::consts::EXE_SUFFIX);
    // The profile is selected by the environment this test process carries.
    Command::new(executable::built_executable(&binary))
        .args(args)
        .output()
        .unwrap()
}

fn answer(args: &[&str]) -> String {
    let output = cli(args);
    assert!(
        output.status.success() && output.stderr.is_empty(),
        "{args:?} {output:?}"
    );
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn assert_holds(answer: &str, key: &str, value: String) {
    let field = format!("{}:{value}", text(key));
    assert!(answer.contains(&field), "{field} is not in {answer}");
}

/// Every job, with its client, contact and project, as the command line shows it.
fn assert_the_cli_agrees(profile: &Profile, records: &Records, jobs: &[JobId]) {
    let gui = &profile.gui;
    let client = gui.client(records.client.id).unwrap();
    let shown = answer(&["clients", "show", &client.id.0.to_string()]);
    assert_holds(&shown, "name", text(&client.name));
    assert_holds(&shown, "currency", text(&client.currency));
    assert_holds(&shown, "notes", optional(client.notes.as_deref(), text));
    let contact = gui.contact(records.contact).unwrap();
    let shown = answer(&["contacts", "show", &contact.id.0.to_string()]);
    assert_holds(&shown, "name", text(&contact.name));
    assert_holds(&shown, "client", text(&client.id.0.to_string()));

    let listed = answer(&["jobs", "list"]);
    let rows = gui
        .list_jobs(&JobQuery::default(), &PageRequest::default())
        .unwrap()
        .rows;
    assert_eq!(rows.len(), jobs.len());
    assert_eq!(listed.matches("\"code\":\"JB-").count(), jobs.len());

    for &id in jobs {
        let job = gui.job(id).unwrap();
        let shown = answer(&["jobs", "show", &id.0.to_string()]);
        assert_eq!(shown, job_json(&job));
        assert_holds(&listed, "total", amount(&job.pricing.total));
        if let Some(project) = job.project {
            assert_project_agrees(&gui.project(project).unwrap());
        }
    }
}

fn assert_project_agrees(project: &ProjectView) {
    let shown = answer(&["projects", "show", &project.id.0.to_string()]);
    assert_holds(&shown, "code", text(&project.code));
    assert_holds(&shown, "name", text(&project.name));
    assert_holds(&shown, "client", text(&project.client.0.to_string()));
}

fn set_mode(profile: &Profile, mode: WorkflowMode) {
    let revision = profile.gui.workflow().unwrap().revision;
    let workflow = profile.gui.set_workflow_mode(mode, revision).unwrap();
    assert_eq!(workflow.mode.value, Some(mode));
}

fn counts(profile: &Profile) -> (usize, usize) {
    let page = PageRequest::default();
    let jobs = profile.gui.list_jobs(&JobQuery::default(), &page).unwrap();
    let projects = profile
        .gui
        .list_projects(&ProjectQuery::default(), &page)
        .unwrap();
    (jobs.rows.len(), projects.rows.len())
}

/// The same request is refused by both callers with `rule`, writing nothing.
fn assert_refused_identically(
    profile: &Profile,
    rule: RuleViolation,
    gui: impl FnOnce() -> Result<()>,
    noun: &str,
    input: &str,
) {
    let expected = BackendError::Rule(rule);
    let before = counts(profile);
    assert_eq!(gui(), Err(expected), "{noun}");

    let path = profile.root.join("request.json");
    fs::write(&path, input).unwrap();
    let output = cli(&[noun, "create", "--input", path.to_str().unwrap()]);
    assert_eq!(output.status.code(), Some(5), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let error = object(&[
        ("code", text(expected.code())),
        ("reason", optional(expected.reason_code(), text)),
        ("field", "null".to_owned()),
    ]);
    let line = object(&[("error", error), ("exit", "5".to_owned())]);
    assert_eq!(String::from_utf8(output.stderr).unwrap(), line + "\n");
    assert_eq!(counts(profile), before, "{noun}");
}

fn job_input(client: ClientId, project: Option<ProjectId>) -> String {
    object(&[
        ("client", text(&client.0.to_string())),
        ("project", optional(project, |id| text(&id.0.to_string()))),
        ("name", text("Synthetic refused")),
        ("pricing", object(&[("mode", text("free"))])),
    ])
}

fn refused_job(records: &Records, project: Option<ProjectId>) -> NewJob {
    NewJob {
        contact: None,
        name: "Synthetic refused".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        pricing: ItemPricing {
            mode: PricingMode::Free,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Resolve,
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        ..new_job(records, project)
    }
}

fn assert_forbidden_creations(
    profile: &Profile,
    records: &Records,
    mode: WorkflowMode,
    existing: ProjectId,
) {
    let client = records.client.id;
    let job = |rule, project| {
        let request = refused_job(records, project);
        assert_refused_identically(
            profile,
            rule,
            || profile.gui.create_job(&request, None).map(drop),
            "jobs",
            &job_input(client, project),
        );
    };
    match mode {
        WorkflowMode::Mixed => {}
        WorkflowMode::Project => job(RuleViolation::ModeRequiresProject, None),
        WorkflowMode::Independent => {
            job(RuleViolation::ModeForbidsProjectJob, Some(existing));
            let request = new_project(client);
            let input = object(&[
                ("client", text(&client.0.to_string())),
                ("name", text(&request.name)),
            ]);
            assert_refused_identically(
                profile,
                RuleViolation::ModeForbidsProject,
                || profile.gui.create_project(&request, None).map(drop),
                "projects",
                &input,
            );
        }
    }
}

#[test]
fn a_job_created_in_the_gui_reads_the_same_through_the_cli_in_every_mode() {
    isolated(
        "a_job_created_in_the_gui_reads_the_same_through_the_cli_in_every_mode",
        |profile| {
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            let records = records(profile);
            let mut jobs = Vec::new();
            let mut existing = None;
            for mode in MODES {
                set_mode(profile, mode);
                if mode != WorkflowMode::Independent {
                    let request = new_project(records.client.id);
                    let project = profile.gui.create_project(&request, None).unwrap().id;
                    existing = Some(project);
                    jobs.push(job_through_the_gui(profile, &records, Some(project)));
                }
                if mode != WorkflowMode::Project {
                    jobs.push(job_through_the_gui(profile, &records, None));
                }

                // Earlier jobs stay as they were, whatever the mode now is.
                assert_the_cli_agrees(profile, &records, &jobs);
                let existing = existing.expect("Mixed, the first mode, made a project");
                assert_forbidden_creations(profile, &records, mode, existing);
            }
            assert_eq!(jobs.len(), 4);
        },
    );
}
