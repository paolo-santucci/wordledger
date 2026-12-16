//! FR-49, NFR-06 and AD-10 over the local profile: finance operations are
//! authorized before anything is read, a lifecycle runs end to end on SQLite,
//! and only the owner saves an export, outside the profile.

#[path = "support/profile.rs"]
mod profile;

use std::{
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

use profile::{Profile, isolated};
use wl_application::ProfileCatalog;
use wl_backend_api::{
    AccessMode, AccountQuery, AllocationInput, BackendError, CashAmounts, CivilDate, CivilDateTime,
    ClientId, ClientPatch, CrmBackend, DocumentTarget, Execution, ExportFormat, ExportRequest,
    ExternalInterface, FinanceBackend, FinanceSettingsAdmin, IdempotencyKey, InvoiceId,
    InvoiceQuery, IssueInvoice, ItemPricing, NewCashMovement, NewClient, NewInvoiceDraft, NewJob,
    NumberingState, Outcome, PageRequest, PartyKind, PathRejection, PricingMode, RateChoice,
    RecordId, RequestProblem, Result, SettlementProposal, SettlementState, SummaryQuery,
    UserConfirmed, VoidDocument, WorkBackend,
};
use wl_backend_local::LocalBackend;
use wl_persistence::SqliteProfileCatalog;

fn date() -> CivilDate {
    CivilDate::parse("2001-02-03").unwrap()
}

fn key(name: &str) -> IdempotencyKey {
    IdempotencyKey(name.to_owned())
}

fn caller(interface: ExternalInterface) -> LocalBackend {
    let composed = match interface {
        ExternalInterface::Cli => LocalBackend::cli(),
        ExternalInterface::Mcp => LocalBackend::mcp(),
    };
    composed.expect("an external backend")
}

/// A completed job of 12.50 EUR for a new client.
fn billable_job(profile: &Profile) -> NewInvoiceDraft {
    let gui = &profile.gui;
    let client = NewClient {
        kind: PartyKind::Client,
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
    let client: ClientId = gui.create_client(&client, None).unwrap().id;
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("12.50".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2001-02-03T04:05").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    }
}

fn issue_request() -> IssueInvoice {
    IssueInvoice {
        document: profile::issuing::options(),
        issue_on: date(),
        due_on: None,
        rate: None,
    }
}

/// Plans, then confirms what the plan showed.
fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> T {
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

#[test]
fn a_refused_caller_learns_nothing_about_the_records() {
    isolated(
        "a_refused_caller_learns_nothing_about_the_records",
        |profile| {
            let unknown = InvoiceId(RecordId::from_bytes([0xee; 16]));
            let void = VoidDocument {
                voided_on: date(),
                reason: "Synthetic".into(),
            };
            let bad_page = PageRequest {
                limit: Some(0),
                cursor: None,
            };
            for mode in [AccessMode::Disabled, AccessMode::ReadOnly] {
                for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
                    profile.set_mode(interface, mode);
                    let external = caller(interface);
                    let denied = Err(BackendError::AccessDenied);
                    assert_eq!(
                        external
                            .issue_invoice(
                                unknown,
                                0,
                                &issue_request(),
                                None,
                                Execution::DryRun,
                                &wl_backend_api::CancelToken::default()
                            )
                            .map(drop),
                        denied
                    );
                    assert_eq!(
                        external
                            .void_invoice(unknown, 0, &void, Execution::DryRun)
                            .map(drop),
                        denied
                    );
                    assert_eq!(external.discard_invoice_draft(unknown, 0).map(drop), denied);
                    if mode == AccessMode::Disabled {
                        assert_eq!(external.invoice(unknown).map(drop), denied);
                        let listed = external.list_invoices(&InvoiceQuery::default(), &bad_page);
                        assert_eq!(listed.map(drop), denied);
                        assert_eq!(external.finance_today().map(drop), denied);
                    }
                }
            }
        },
    );
}

#[test]
fn a_read_only_caller_simulates_but_cannot_plan_an_issue() {
    isolated(
        "a_read_only_caller_simulates_but_cannot_plan_an_issue",
        |profile| {
            let request = billable_job(profile);
            let gui = &profile.gui;
            let draft = gui.create_invoice_draft(&request, None).unwrap();
            let other = billable_job(profile);
            let other = gui.create_invoice_draft(&other, None).unwrap();
            let issued = confirmed(|ex| {
                gui.issue_invoice(
                    other.id,
                    other.revision,
                    &issue_request(),
                    None,
                    ex,
                    &wl_backend_api::CancelToken::default(),
                )
            });
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
            let cli = caller(ExternalInterface::Cli);

            let planned = cli.issue_invoice(
                draft.id,
                draft.revision,
                &issue_request(),
                None,
                Execution::DryRun,
                &wl_backend_api::CancelToken::default(),
            );
            let proposal = SettlementProposal::Allocate {
                cash: wl_backend_api::CashSource::ProposedPayment(Box::new(payment(
                    issued.client,
                    issued.id,
                ))),
                allocations: Vec::new(),
            };
            let simulated = cli.simulate_settlement(&proposal);

            assert_eq!(planned.map(drop), Err(BackendError::AccessDenied));
            assert_eq!(simulated.map(|preview| preview.settlements.len()), Ok(1));
        },
    );
}

fn payment(client: ClientId, invoice: InvoiceId) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: "EUR".into(),
        date: date(),
        amounts: CashAmounts::Gross("12.50".into()),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: vec![AllocationInput {
            document: DocumentTarget::Invoice(invoice),
            document_amount: "12.50".into(),
            cash_amount: None,
            effective_on: None,
        }],
    }
}

#[test]
fn a_draft_issued_and_paid_through_the_cli_is_settled() {
    isolated(
        "a_draft_issued_and_paid_through_the_cli_is_settled",
        |profile| {
            let request = billable_job(profile);
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            let cli = caller(ExternalInterface::Cli);

            let draft = cli
                .create_invoice_draft(&request, Some(&key("draft")))
                .unwrap();
            let issued = confirmed(|ex| {
                let key = key("issue");
                cli.issue_invoice(
                    draft.id,
                    draft.revision,
                    &issue_request(),
                    Some(&key),
                    ex,
                    &wl_backend_api::CancelToken::default(),
                )
            });
            let paid = confirmed(|ex| {
                let key = key("payment");
                cli.record_payment(&payment(request.client, draft.id), Some(&key), ex)
            });

            assert_eq!(issued.number.as_deref(), Some("2001-0001"));
            assert_eq!(paid.settlements.len(), 1);
            let settled = cli.invoice(draft.id).unwrap();
            assert_eq!(settled.settlement, Some(SettlementState::Settled));
            let numbering = cli.list_numbering().unwrap();
            assert!(
                numbering
                    .iter()
                    .any(|sequence| sequence.state == NumberingState::Active)
            );
            let account = AccountQuery {
                client: request.client,
                as_of: None,
            };
            let activity = cli.account_activity(&account, &PageRequest::default());
            assert_eq!(activity.map(|page| page.rows.len()), Ok(2));
        },
    );
}

fn summary() -> ExportRequest {
    ExportRequest {
        report: wl_backend_api::ReportKind::Summary(SummaryQuery {
            from: date(),
            to: date(),
            client: None,
        }),
        format: ExportFormat::Csv,
    }
}

fn entries(folder: &Path) -> usize {
    fs::read_dir(folder).unwrap().count()
}

#[test]
fn an_export_is_saved_whole_and_only_outside_the_profile() {
    isolated(
        "an_export_is_saved_whole_and_only_outside_the_profile",
        |profile| {
            let gui = &profile.gui;
            let outside = tempfile::tempdir().unwrap();
            let refused = |destination: &Path, reason| {
                assert_eq!(
                    gui.save_export(&summary(), destination),
                    Err(BackendError::DestinationRejected(reason)),
                    "{destination:?}"
                );
            };
            let before = entries(&profile.root);

            refused(
                &profile.root.join("export.csv"),
                PathRejection::InsideProfile,
            );
            refused(Path::new("export.csv"), PathRejection::NotAbsolute);
            refused(
                &outside.path().join("absent").join("export.csv"),
                PathRejection::Missing,
            );
            assert_eq!(entries(&profile.root), before);
            assert_eq!(entries(outside.path()), 0);

            let destination = outside.path().join("export.csv");
            let saved = gui.save_export(&summary(), &destination).unwrap();

            let written = fs::read_to_string(&destination).unwrap();
            assert_eq!(saved.file_name, "export.csv");
            assert_eq!(saved.bytes, written.len() as u64);
            assert_eq!(entries(outside.path()), 1, "no partial file is left");
            refused(&destination, PathRejection::AlreadyExists);
            assert_eq!(fs::read_to_string(&destination).unwrap(), written);
        },
    );
}

#[test]
fn a_definitive_operation_takes_no_owner_shortcut() {
    isolated(
        "a_definitive_operation_takes_no_owner_shortcut",
        |profile| {
            let request = billable_job(profile);
            let gui = &profile.gui;
            let draft = gui.create_invoice_draft(&request, None).unwrap();

            let shortcut = gui.issue_invoice(
                draft.id,
                draft.revision,
                &issue_request(),
                None,
                Execution::Owner(UserConfirmed::by_owner()),
                &wl_backend_api::CancelToken::default(),
            );

            assert_eq!(
                shortcut.map(drop),
                Err(BackendError::InvalidRequest(RequestProblem::Confirmation))
            );
        },
    );
}

/// Every business text and amount the leak test enters starts with this, apart
/// from the amounts, which are these two digit strings.
const SENTINEL: &str = "Zq7Sentinel";
const AMOUNT: &str = "48179.31";
const AMOUNT_MINOR: &str = "4817931";
const OVER_AMOUNT: &str = "48179.32";
/// Set in the child whose whole output is read back.
const CAPTURED: &str = "WL_M4_CAPTURED";

fn assert_no_payload(what: &str, text: &str) {
    for secret in [SENTINEL, AMOUNT, AMOUNT_MINOR, OVER_AMOUNT] {
        assert!(!text.contains(secret), "{what} holds {secret}: {text}");
    }
}

/// What the `sqlite3` tool prints for `input` run against the profile's store.
fn sqlite3(profile: &Profile, input: &str) -> String {
    let active = SqliteProfileCatalog::new(profile.root.clone()).active();
    let database = active.unwrap().unwrap().location.database();
    let output = Command::new("sqlite3")
        .arg("-bail")
        .arg(database)
        .arg(input)
        .output()
        .expect("sqlite3 is missing");
    assert!(output.status.success(), "sqlite3: {output:?}");
    String::from_utf8(output.stdout).unwrap()
}

/// Every file of the profile but its databases and stored documents: whatever
/// could act as a log.
fn loose_files(folder: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            // The content-addressed store of a dataset holds business data.
            if !(path.ends_with("files")
                && folder.parent().is_some_and(|p| p.ends_with("datasets")))
            {
                loose_files(&path, found);
            }
        } else if !path.to_string_lossy().contains(".sqlite") {
            found.push(path);
        }
    }
}

/// A completed job and its draft, every business text a sentinel.
fn sentinel_draft(profile: &Profile) -> (NewInvoiceDraft, NewJob) {
    let mut request = billable_job(profile);
    let gui = &profile.gui;
    let patch = ClientPatch {
        name: Some(format!("{SENTINEL} client")),
        ..ClientPatch::default()
    };
    let client = gui.client(request.client).unwrap();
    gui.update_client(client.id, client.revision, &patch)
        .unwrap();
    let job = NewJob {
        client: client.id,
        project: None,
        contact: None,
        name: format!("{SENTINEL} job"),
        client_reference: Some(format!("{SENTINEL} reference")),
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(AMOUNT.into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let created = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2001-02-03T04:05").unwrap();
    gui.complete_job(created.id, created.revision, completed)
        .unwrap();
    request.jobs = vec![created.id];
    request.notes = Some(format!("{SENTINEL} notes"));
    (request, job)
}

fn sentinel_payment(client: ClientId, invoice: InvoiceId, amount: &str) -> NewCashMovement {
    let mut movement = payment(client, invoice);
    movement.amounts = CashAmounts::Gross(amount.into());
    movement.reference = Some(format!("{SENTINEL} transfer"));
    movement.allocations[0].document_amount = amount.into();
    movement
}

/// Provokes one refusal of each class and returns what each one says, then
/// checks the audit trail and the files of the profile.
fn provoke_refusals(profile: &Profile) {
    let (request, job) = sentinel_draft(profile);
    let client = request.client;
    let gui = &profile.gui;
    let draft = gui.create_invoice_draft(&request, None).unwrap();
    let issued = confirmed(|ex| {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &issue_request(),
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    });
    let reason = format!("{SENTINEL} reason'); DROP TABLE fin_invoice;--");
    let void = VoidDocument {
        voided_on: date(),
        reason: reason.clone(),
    };
    let mut errors = Vec::new();
    let mut refusal = |class: &str, result: Result<()>| {
        let error = result.expect_err(class);
        errors.push((class.to_owned(), format!("{error} {error:?}")));
        error
    };

    let paying = |amount: &str| {
        let movement = sentinel_payment(client, issued.id, amount);
        gui.record_payment(&movement, None, Execution::DryRun)
            .map(drop)
    };
    refusal("invalid amount", paying(&format!("{AMOUNT}{SENTINEL}")));
    refusal("over-allocation", paying(OVER_AMOUNT));
    let stale = gui.void_invoice(issued.id, issued.revision + 1, &void, Execution::DryRun);
    assert_eq!(refusal("conflict", stale.map(drop)), BackendError::Conflict);
    let unknown = InvoiceId(RecordId::from_bytes([0xee; 16]));
    let missing = gui.void_invoice(unknown, 0, &void, Execution::DryRun);
    assert_eq!(
        refusal("not found", missing.map(drop)),
        BackendError::NotFound
    );
    let billed = gui.create_invoice_draft(&request, None);
    refusal("job already billed", billed.map(drop));
    let keyed = key("sentinel");
    gui.create_job(&job, Some(&keyed)).unwrap();
    let mut other = job.clone();
    other.name = format!("{SENTINEL} other job");
    let mismatch = gui.create_job(&other, Some(&keyed));
    refusal("idempotency mismatch", mismatch.map(drop));
    let denied = caller(ExternalInterface::Cli)
        .record_payment(
            &sentinel_payment(client, issued.id, AMOUNT),
            None,
            Execution::DryRun,
        )
        .map(drop);
    assert_eq!(refusal("denied", denied), BackendError::AccessDenied);

    // A write that the store itself aborts, after its plan was accepted.
    let movement = sentinel_payment(client, issued.id, AMOUNT);
    let Ok(Outcome::Planned(plan)) = gui.record_payment(&movement, None, Execution::DryRun) else {
        panic!("no plan");
    };
    let before = sqlite3(profile, "SELECT count(*) FROM audit_event;");
    sqlite3(
        profile,
        &format!(
            "CREATE TRIGGER sabotage BEFORE INSERT ON fin_payment
             BEGIN SELECT RAISE(ABORT, '{SENTINEL} SELECT /secret/path'); END;"
        ),
    );
    let aborted = gui.record_payment(&movement, None, Execution::Confirm(plan.token));
    let aborted = refusal("trigger abort", aborted.map(drop));
    sqlite3(profile, "DROP TRIGGER sabotage;");
    assert_eq!(
        sqlite3(profile, "SELECT count(*) FROM fin_payment;"),
        "0\n",
        "{aborted}"
    );
    assert_eq!(
        sqlite3(profile, "SELECT count(*) FROM audit_event;"),
        before
    );

    let current = gui.invoice(issued.id).unwrap();
    confirmed(|ex| gui.void_invoice(issued.id, current.revision, &void, ex));
    let stored = gui.invoice(issued.id).unwrap().void.unwrap();
    assert_eq!(stored.reason, reason, "stored verbatim");

    for (class, text) in &errors {
        assert_no_payload(class, text);
        let root = profile.root.to_string_lossy();
        for internal in ["SELECT", "INSERT", "fin_", "sqlite", root.as_ref()] {
            assert!(!text.contains(internal), "{class} holds {internal}: {text}");
        }
    }
    let audit = sqlite3(profile, "SELECT * FROM audit_event;");
    assert!(audit.contains("invoice.void"), "{audit}");
    assert_no_payload("audit_event", &audit);
    let mut files = Vec::new();
    loose_files(&profile.root, &mut files);
    for path in files {
        let bytes = fs::read(&path).unwrap();
        assert_no_payload(&path.to_string_lossy(), &String::from_utf8_lossy(&bytes));
    }
}

#[test]
fn errors_output_logs_and_audit_hold_no_business_payload() {
    let test = "errors_output_logs_and_audit_hold_no_business_payload";
    if env::var_os(CAPTURED).is_some() {
        return isolated(test, provoke_refusals);
    }
    let output = Command::new(env::current_exe().unwrap())
        .args(["--exact", test, "--nocapture"])
        .env(CAPTURED, "1")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(output.status.success(), "{stdout}\n{stderr}");
    assert_no_payload("stdout", &stdout);
    assert_no_payload("stderr", &stderr);
}
