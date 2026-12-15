//! EC-05 to EC-10 with two processes over one profile: the real command line
//! against itself or against the graphical backend of this process (FR-03,
//! FR-14, FR-22, FR-47, NFR-03). All data is synthetic.

#[path = "support/profile.rs"]
mod profile;

use std::{
    env, fs,
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::OnceLock,
    thread,
    time::{Duration, Instant},
};

use profile::{Profile, isolated};
use wl_application::ProfileCatalog;
use wl_backend_api::{
    AccessMode, AllocationInput, BackendError, CashAmounts, CivilDate, CivilDateTime, ClientId,
    CrmBackend, DocumentTarget, Execution, ExternalInterface, FinanceBackend, InvoiceDetail, JobId,
    NewCashMovement, NewClient, NewInvoiceDraft, NewJob, Outcome, PageRequest, PartyKind,
    PaymentId, PolicyAdmin, PricingMode, RateChoice, WorkBackend,
};
use wl_backend_local::GuiBackend;
use wl_persistence::SqliteProfileCatalog;

/// Races per scenario (NFR-03).
const ITERATIONS: usize = 100;
/// Every such race starts from a shared write lock, so that both processes are
/// certainly under way.
const HELD_EVERY: usize = 10;
const PAST: &str = "2026-01-10";
const PAID_ON: &str = "2026-02-01";

// Processes and the stored dataset.

/// The real command line. It belongs to another package, so it is built here to
/// rule out a stale or missing binary. Cargo replaces its output at each build,
/// and tests build in parallel: the build is serialized and the binary is run
/// through a second link that is only ever replaced atomically.
fn cli_binary() -> &'static Path {
    static BINARY: OnceLock<PathBuf> = OnceLock::new();
    BINARY.get_or_init(|| {
        let test = env::current_exe().unwrap();
        // Where the test binary sits below it depends on the Cargo version.
        let profile = test
            .ancestors()
            .find(|path| path.ends_with("debug") || path.ends_with("release"))
            .expect("a Cargo profile directory");
        let lock = fs::File::create(profile.join("m4-cli.lock")).unwrap();
        lock.lock().unwrap();
        let mut build = Command::new(env!("CARGO"));
        build
            .args(["build", "--locked", "-p", "wordlegger-cli", "--target-dir"])
            .arg(profile.parent().unwrap());
        if profile.ends_with("release") {
            build.arg("--release");
        }
        assert!(build.status().unwrap().success(), "the CLI did not build");
        let name = |stem: &str| profile.join(format!("{stem}{}", env::consts::EXE_SUFFIX));
        let next = name("m4-cli-next");
        let linked = name("m4-cli");
        let _ = fs::remove_file(&next);
        fs::hard_link(name("wordlegger-cli"), &next).unwrap();
        fs::rename(next, &linked).unwrap();
        linked
    })
}

fn cli(args: &[&str]) -> Command {
    let mut command = Command::new(cli_binary());
    command
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    command
}

/// A change the command line has planned and can confirm.
struct Planned(Vec<String>);

impl Planned {
    /// Runs `args` with `--dry-run` and keeps the token of the plan.
    fn new(args: &[&str]) -> Self {
        let output = cli(args).arg("--dry-run").output().unwrap();
        assert!(output.status.success(), "{args:?} {output:?}");
        let answer = String::from_utf8(output.stdout).unwrap();
        let (_, after) = answer.split_once("\"token\":\"").expect("a plan token");
        let token = &after[..64];
        let mut confirm: Vec<String> = args.iter().map(|&arg| arg.to_owned()).collect();
        confirm.extend(["--confirm".to_owned(), token.to_owned()]);
        Self(confirm)
    }

    fn confirm(&self) -> Command {
        cli(&self.0.iter().map(String::as_str).collect::<Vec<_>>())
    }
}

/// The exit status and, of a failure, the error line.
fn answer(output: &Output) -> (i32, String) {
    let status = output.status.code().expect("an exit status");
    (status, String::from_utf8_lossy(&output.stderr).into_owned())
}

/// The command succeeded or was refused with one of `refusals`.
fn refused_as(output: &Output, refusals: &[(i32, &str)]) {
    let (status, error) = answer(output);
    let named = |&(exit, code): &(i32, &str)| status == exit && error.contains(code);
    assert!(refusals.iter().any(named), "{status} {error}");
}

fn database(root: &Path) -> PathBuf {
    let active = SqliteProfileCatalog::new(root).active().unwrap();
    active.expect("an active dataset").location.database()
}

/// What the `sqlite3` tool prints for `query` over the profile.
fn sqlite(root: &Path, query: &str) -> String {
    let output = Command::new("sqlite3")
        .args(["-bail", "-cmd", ".timeout 3000"])
        .arg(database(root))
        .arg(query)
        .output()
        .expect("sqlite3 is missing");
    assert!(output.status.success(), "sqlite3: {output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

fn count(root: &Path, from: &str) -> usize {
    sqlite(root, &format!("SELECT count(*) FROM {from};"))
        .parse()
        .unwrap()
}

/// A `sqlite3` session that holds the write lock until it is dropped.
struct Held(Child);

impl Held {
    fn writer(root: &Path) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let ready = scratch.path().join("ready");
        let mut child = Command::new("sqlite3")
            .arg("-bail")
            .arg(database(root))
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("sqlite3 is missing");
        let input = child.stdin.as_mut().unwrap();
        let script = format!(
            ".timeout 3000\nBEGIN IMMEDIATE;\n.shell touch '{}'",
            ready.display()
        );
        writeln!(input, "{script}").unwrap();
        input.flush().unwrap();
        wait_for(|| ready.exists());
        Self(child)
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // Closing the input ends the session, which rolls back.
        drop(self.0.stdin.take());
        let _ = self.0.wait();
    }
}

fn wait_for(mut reached: impl FnMut() -> bool) {
    // Revocation waits for a whole batch, which takes minutes on a slow runner.
    let deadline = Instant::now() + Duration::from_secs(180);
    while !reached() {
        assert!(Instant::now() < deadline, "timed out");
        thread::sleep(Duration::from_millis(2));
    }
}

/// Starts both commands and returns what each answered.
fn race(root: &Path, iteration: usize, mut commands: [Command; 2]) -> [Output; 2] {
    let lock = iteration
        .is_multiple_of(HELD_EVERY)
        .then(|| Held::writer(root));
    let children = commands.each_mut().map(|command| command.spawn().unwrap());
    if lock.is_some() {
        thread::sleep(Duration::from_millis(250));
    }
    drop(lock);
    children.map(|child| child.wait_with_output().unwrap())
}

/// Request files outside the profile.
struct Inputs(tempfile::TempDir);

impl Inputs {
    fn new() -> Self {
        Self(tempfile::tempdir().unwrap())
    }

    fn write(&self, name: &str, json: &str) -> String {
        let path = self.0.path().join(format!("{name}.json"));
        fs::write(&path, json).unwrap();
        path.to_str().unwrap().to_owned()
    }
}

// Records made through the graphical backend.

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

/// Plans, then confirms what the plan showed.
fn confirmed<T: std::fmt::Debug>(run: impl Fn(Execution) -> Result<Outcome<T>, BackendError>) -> T {
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(value)) => value,
        other => panic!("not applied: {other:?}"),
    }
}

fn client(gui: &GuiBackend) -> ClientId {
    let client = NewClient {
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
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: Some("EUR".into()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&client, None).unwrap().id
}

/// A completed job of 100.00.
fn job(gui: &GuiBackend, client: ClientId) -> (JobId, i64) {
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
        pricing: wl_backend_api::ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("100.00".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let at = CivilDateTime::parse("2025-12-15T09:00").unwrap();
    let done = gui.complete_job(job.id, job.revision, at).unwrap();
    (done.id, done.revision)
}

fn draft(gui: &GuiBackend, client: ClientId) -> InvoiceDetail {
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job(gui, client).0],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

/// An issued invoice of 100.00.
fn invoice(gui: &GuiBackend, client: ClientId) -> InvoiceDetail {
    let draft = draft(gui, client);
    let request = wl_backend_api::IssueInvoice {
        document: profile::issuing::options(),
        issue_on: day(PAST),
        due_on: None,
        rate: None,
    };
    confirmed(|ex| {
        gui.issue_invoice(
            draft.id,
            draft.revision,
            &request,
            None,
            ex,
            &wl_backend_api::CancelToken::default(),
        )
    })
}

fn movement(client: ClientId, allocations: Vec<AllocationInput>) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: "EUR".into(),
        date: day(PAID_ON),
        amounts: CashAmounts::Gross("100.00".into()),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations,
    }
}

fn all_of(invoice: &InvoiceDetail) -> AllocationInput {
    AllocationInput {
        document: DocumentTarget::Invoice(invoice.id),
        document_amount: "100.00".into(),
        cash_amount: None,
        effective_on: None,
    }
}

/// The JSON of [`all_of`].
fn allocation_json(invoice: &InvoiceDetail) -> String {
    let id = invoice.id.0;
    format!(r#"{{"document":{{"invoice":"{id}"}},"document_amount":"100.00"}}"#)
}

fn movement_json(client: ClientId, allocations: &str) -> String {
    let id = client.0;
    format!(
        r#"{{"client":"{id}","currency":"EUR","date":"{PAID_ON}","amounts":{{"gross":"100.00"}},"allocations":[{allocations}]}}"#
    )
}

fn paid_in_full(gui: &GuiBackend, invoice: &InvoiceDetail) {
    let balance = gui.invoice(invoice.id).unwrap().balance.expect("a balance");
    assert_eq!(balance.outstanding.amount, "0.00");
    assert_eq!(balance.paid.amount, "100.00");
}

fn writable(profile: &Profile) -> ClientId {
    profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
    client(&profile.gui)
}

// EC-05 to EC-09.

#[test]
fn ec_06_one_job_on_two_drafts_is_billed_once() {
    isolated("ec_06_one_job_on_two_drafts_is_billed_once", |profile| {
        let client = writable(profile);
        let inputs = Inputs::new();
        for iteration in 0..ITERATIONS {
            let (job, _) = job(&profile.gui, client);
            let request = format!(
                r#"{{"client":"{}","currency":"EUR","jobs":["{}"],"components":[]}}"#,
                client.0, job.0
            );
            let input = inputs.write("draft", &request);
            let command = || cli(&["invoices", "draft", "create", "--input", &input]);

            let outputs = race(&profile.root, iteration, [command(), command()]);

            let mut exits = outputs.each_ref().map(|output| answer(output).0);
            exits.sort_unstable();
            assert_eq!(exits, [0, 5], "iteration {iteration}: {outputs:?}");
            for loser in outputs.iter().filter(|output| !output.status.success()) {
                refused_as(loser, &[(5, "JOB_ALREADY_BILLED")]);
            }
            // The refused draft left nothing behind.
            assert_eq!(count(&profile.root, "fin_invoice"), iteration + 1);
            assert_eq!(count(&profile.root, "fin_invoice_line"), iteration + 1);
            assert_eq!(count(&profile.root, "fin_job_billing"), iteration + 1);
        }
    });
}

#[test]
fn ec_07_fr_fin_03_two_processes_issuing_take_consecutive_numbers() {
    isolated(
        "ec_07_fr_fin_03_two_processes_issuing_take_consecutive_numbers",
        |profile| {
            let client = writable(profile);
            for iteration in 0..ITERATIONS {
                let plans = [(); 2].map(|()| {
                    let draft = draft(&profile.gui, client);
                    let (id, at) = (draft.id.0.to_string(), draft.revision.to_string());
                    Planned::new(&[
                        "invoices",
                        "issue",
                        &id,
                        "--expected-revision",
                        &at,
                        "--issue-on",
                        PAST,
                        "--ordinary-pdf",
                        "--language",
                        "en",
                    ])
                });
                let commands = plans.each_ref().map(Planned::confirm);

                let outputs = race(&profile.root, iteration, commands);

                // Both plans showed one number; the later issue takes the next.
                let exits = outputs.each_ref().map(|output| answer(output).0);
                assert_eq!(exits, [0, 0], "iteration {iteration}: {outputs:?}");
            }
            let numbers = sqlite(
                &profile.root,
                "SELECT count(*), count(DISTINCT number), count(DISTINCT value), \
                 min(value), max(value), count(DISTINCT sequence_id) \
                 FROM fin_document_number;",
            );
            let all = 2 * ITERATIONS;
            assert_eq!(numbers, format!("{all}|{all}|{all}|1|{all}|1"));
            let unnumbered = "fin_invoice WHERE status <> 'issued' OR number_id IS NULL";
            assert_eq!(count(&profile.root, unnumbered), 0);
        },
    );
}

#[test]
fn ec_08_the_last_hundred_of_an_invoice_is_allocated_once() {
    isolated(
        "ec_08_the_last_hundred_of_an_invoice_is_allocated_once",
        |profile| {
            let client = writable(profile);
            let inputs = Inputs::new();
            for iteration in 0..ITERATIONS {
                let invoice = invoice(&profile.gui, client);
                let request = movement_json(client, &allocation_json(&invoice));
                let input = inputs.write("payment", &request);
                let plans =
                    [(); 2].map(|()| Planned::new(&["payments", "record", "--input", &input]));
                let commands = plans.each_ref().map(Planned::confirm);

                let outputs = race(&profile.root, iteration, commands);

                let winners = outputs.iter().filter(|output| output.status.success());
                assert_eq!(winners.count(), 1, "iteration {iteration}: {outputs:?}");
                for loser in outputs.iter().filter(|output| !output.status.success()) {
                    refused_as(loser, &[(6, "PLAN_STALE"), (5, "OVER_ALLOCATED")]);
                }
                paid_in_full(&profile.gui, &invoice);
                // The refused payment was not recorded either.
                assert_eq!(count(&profile.root, "fin_payment"), iteration + 1);
            }
        },
    );
}

// Only an open job can be cancelled and only a completed one billed, so the
// other process reopens the job and then cancels it.
#[test]
fn ec_05_a_job_is_either_reserved_or_reopened_and_cancelled() {
    isolated(
        "ec_05_a_job_is_either_reserved_or_reopened_and_cancelled",
        |profile| {
            let gui = &profile.gui;
            let client = writable(profile);
            let inputs = Inputs::new();
            for iteration in 0..ITERATIONS {
                let (job, revision) = job(gui, client);
                let (id, at) = (job.0.to_string(), revision.to_string());
                let request = format!(
                    r#"{{"client":"{}","currency":"EUR","jobs":["{id}"],"components":[]}}"#,
                    client.0
                );
                let input = inputs.write("draft", &request);
                let draft = || cli(&["invoices", "draft", "create", "--input", &input]);
                let reopen = cli(&["jobs", "reopen", &id, "--expected-revision", &at]);

                let [reopened, drafted] = race(&profile.root, iteration, [reopen, draft()]);

                let of_job = format!("fin_job_billing WHERE job_id = '{id}'");
                if reopened.status.success() {
                    refused_as(&drafted, &[(5, "JOB_NOT_COMPLETED")]);
                    let at = gui.job(job).unwrap().revision;
                    confirmed(|ex| gui.cancel_job(job, at, ex));
                    let late = draft().output().unwrap();
                    // TASK-16: a cancelled job reports that it is cancelled.
                    refused_as(&late, &[(5, "RECORD_CANCELLED")]);
                    assert_eq!(count(&profile.root, &of_job), 0, "iteration {iteration}");
                } else {
                    assert!(drafted.status.success(), "{reopened:?} {drafted:?}");
                    refused_as(&reopened, &[(5, "JOB_BILLED"), (6, "REVISION_CONFLICT")]);
                    let at = gui.job(job).unwrap().revision;
                    let cancel = gui.cancel_job(job, at, Execution::DryRun);
                    assert_eq!(code(cancel), "JOB_BILLED", "iteration {iteration}");
                    assert_eq!(count(&profile.root, &of_job), 1, "iteration {iteration}");
                }
            }
        },
    );
}

#[test]
fn ec_05_each_order_of_cancel_and_draft_save_refuses_the_later_one() {
    isolated(
        "ec_05_each_order_of_cancel_and_draft_save_refuses_the_later_one",
        |profile| {
            let gui = &profile.gui;
            let client = client(gui);
            let request = |job| NewInvoiceDraft {
                client,
                currency: "EUR".into(),
                jobs: vec![job],
                components: Vec::new(),
                notes: None,
                due_on: None,
            };
            let (cancelled, revision) = job(gui, client);
            let open = gui.reopen_job(cancelled, revision).unwrap();
            confirmed(|ex| gui.cancel_job(cancelled, open.revision, ex));
            let (reserved, _) = job(gui, client);
            gui.create_invoice_draft(&request(reserved), None).unwrap();

            let too_late = gui.create_invoice_draft(&request(cancelled), None);
            let revision = gui.job(reserved).unwrap().revision;
            let billed = gui.reopen_job(reserved, revision);

            assert_eq!(code(too_late), "RECORD_CANCELLED");
            assert_eq!(code(billed), "JOB_BILLED");
        },
    );
}

fn code<T: std::fmt::Debug>(refused: Result<T, BackendError>) -> &'static str {
    let error = refused.expect_err("a refusal");
    error.reason_code().unwrap_or_else(|| error.code())
}

#[test]
fn ec_09_a_reviewed_allocation_is_stale_after_a_command_line_one() {
    isolated(
        "ec_09_a_reviewed_allocation_is_stale_after_a_command_line_one",
        |profile| {
            let gui = &profile.gui;
            let client = writable(profile);
            let inputs = Inputs::new();
            for iteration in 0..ITERATIONS {
                let invoice = invoice(gui, client);
                let request = movement(client, Vec::new());
                let payment = confirmed(|ex| gui.record_payment(&request, None, ex));
                let id = PaymentId(payment.row.id.id);
                let (record, at) = (id.0.to_string(), payment.row.revision);
                let allocations = [all_of(&invoice)];
                let allocate = |ex| gui.allocate_payment(id, at, &allocations, None, ex);
                let Ok(Outcome::Planned(reviewed)) = allocate(Execution::DryRun) else {
                    panic!("no plan");
                };
                let input = inputs.write("allocation", &format!("[{}]", allocation_json(&invoice)));
                let at = at.to_string();
                let other = Planned::new(&[
                    "payments",
                    "allocate",
                    &record,
                    "--expected-revision",
                    &at,
                    "--input",
                    &input,
                ]);

                // Half the time the command line commits before the review is
                // confirmed; otherwise the two confirm at once.
                let (mine, theirs) = if iteration.is_multiple_of(2) {
                    let theirs = other.confirm().output().unwrap();
                    assert!(theirs.status.success(), "{theirs:?}");
                    (allocate(Execution::Confirm(reviewed.token)), theirs)
                } else {
                    let child = other.confirm().spawn().unwrap();
                    let mine = allocate(Execution::Confirm(reviewed.token));
                    (mine, child.wait_with_output().unwrap())
                };

                assert_ne!(
                    mine.is_ok(),
                    theirs.status.success(),
                    "iteration {iteration}: {mine:?} {theirs:?}"
                );
                match mine {
                    Ok(_) => refused_as(&theirs, &[(6, "PLAN_STALE"), (6, "REVISION_CONFLICT")]),
                    Err(error) => assert!(
                        matches!(error, BackendError::PlanStale | BackendError::Conflict),
                        "iteration {iteration}: {error:?}"
                    ),
                }
                paid_in_full(gui, &invoice);
                let spent = gui.payment(id).unwrap();
                assert_eq!(spent.row.unallocated.amount, "0.00");
                assert_eq!(spent.settlements.len(), 1, "iteration {iteration}");
            }
        },
    );
}

// EC-10.

/// Payments of one batch; enough to still be running when access is revoked.
const BATCH: usize = 100;

/// The arguments that commit a batch of [`BATCH`] payments under one key.
fn batch_commit(client: ClientId, inputs: &Inputs) -> Vec<String> {
    let movement = movement_json(client, "");
    let item = format!(r#"{{"new":{{"movement":{movement}}}}}"#);
    let request = format!(r#"{{"items":[{}]}}"#, vec![item; BATCH].join(","));
    let input = inputs.write("batch", &request);
    [
        "batch",
        "payments",
        "commit",
        "--input",
        &input,
        "--idempotency-key",
        "synthetic-batch",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn disable(gui: &GuiBackend) -> Result<(), BackendError> {
    let revision = gui.policy(ExternalInterface::Cli)?.revision;
    gui.set_policy(ExternalInterface::Cli, AccessMode::Disabled, revision, true)
        .map(drop)
}

/// Disables the command line, trying again while an operation of it holds the
/// policy longer than one wait.
fn revoke(gui: &GuiBackend) {
    wait_for(|| match disable(gui) {
        Ok(()) => true,
        Err(BackendError::Busy) => false,
        Err(other) => panic!("revocation: {other:?}"),
    });
}

fn denied(output: &Output) {
    refused_as(output, &[(3, "ACCESS_DENIED")]);
}

#[test]
fn ec_10_revocation_waits_for_a_running_batch_then_denies_the_resume() {
    isolated(
        "ec_10_revocation_waits_for_a_running_batch_then_denies_the_resume",
        |profile| {
            let client = writable(profile);
            let inputs = Inputs::new();
            let args = batch_commit(client, &inputs);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let plan = Planned::new(&args);
            let child = plan.confirm().spawn().unwrap();
            let payments = || count(&profile.root, "fin_payment");
            wait_for(|| payments() > 0);
            assert!(payments() < BATCH, "the batch ended before the revocation");

            revoke(&profile.gui);

            assert_eq!(payments(), BATCH, "access was revoked during the batch");
            let output = child.wait_with_output().unwrap();
            assert!(output.status.success(), "{output:?}");
            denied(&plan.confirm().output().unwrap());
            assert_eq!(payments(), BATCH);
        },
    );
}

#[test]
fn ec_10_the_resume_of_a_killed_batch_is_denied_after_revocation() {
    isolated(
        "ec_10_the_resume_of_a_killed_batch_is_denied_after_revocation",
        |profile| {
            let client = writable(profile);
            let inputs = Inputs::new();
            let args = batch_commit(client, &inputs);
            let args: Vec<&str> = args.iter().map(String::as_str).collect();
            let plan = Planned::new(&args);
            let mut child = plan.confirm().spawn().unwrap();
            let payments = || count(&profile.root, "fin_payment");
            wait_for(|| payments() > 0);
            child.kill().unwrap();
            child.wait().unwrap();
            let applied = payments();
            assert!(applied < BATCH, "the batch ended before the kill");

            revoke(&profile.gui);
            denied(&plan.confirm().output().unwrap());

            assert_eq!(payments(), applied);
            let pending = "fin_batch_item WHERE status = 'pending'";
            assert_eq!(count(&profile.root, pending), BATCH - applied);
        },
    );
}

// Reads.

#[test]
fn reads_write_nothing() {
    isolated("reads_write_nothing", |profile| {
        let gui = &profile.gui;
        let client = writable(profile);
        let invoice = invoice(gui, client);
        let request = movement(client, vec![all_of(&invoice)]);
        let payment = confirmed(|ex| gui.record_payment(&request, None, ex));
        let (invoice_id, payment_id) = (invoice.id.0.to_string(), payment.row.id.id.to_string());
        let dump = || sqlite(&profile.root, ".dump");
        let before = dump();
        let commands: [&[&str]; 9] = [
            &["invoices", "list"],
            &["invoices", "show", &invoice_id],
            &["invoices", "billable"],
            &["payments", "list"],
            &["payments", "show", &payment_id],
            &["finance", "today"],
            &["rates", "list"],
            &["numbering", "list"],
            &["finance", "export", "account", &client.0.to_string()],
        ];

        for command in commands {
            let output = cli(command).output().unwrap();
            assert!(output.status.success(), "{command:?} {output:?}");
        }
        // A plan is a read too.
        let inputs = Inputs::new();
        let input = inputs.write("payment", &movement_json(client, ""));
        Planned::new(&["payments", "record", "--input", &input]);
        gui.invoice(invoice.id).unwrap();
        gui.list_payments(&Default::default(), &PageRequest::default())
            .unwrap();

        assert_eq!(dump(), before);
    });
}
