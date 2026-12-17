//! NFR-01 (M4): latency of the finance reads and batch previews over the
//! 100k-job synthetic fixture, through the backend the graphical interface uses.
//!
//! Run it in release mode and record what it prints:
//! `cargo test -p wl-backend-local --release --locked --test nfr01_m4 -- --ignored --nocapture`
//!
//! The data directory is redirected through `XDG_DATA_HOME` by running the test
//! again in a child process, so it runs on Linux only.

use std::{
    cell::Cell,
    collections::HashSet,
    env, fs,
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use wl_backend_api::{
    AccountQuery, AllocationInput, Amount, BackendError, BatchItemPlan, BatchSelection,
    BillableJob, BillableQuery, BuildInfo, CashAmounts, CashQuery, CashRow, ClientId, CreditNoteId,
    CreditNoteQuery, DocumentStatus, DocumentTarget, ExportFormat, ExportRequest, FinanceBackend,
    FixtureAdmin, FixtureSize, InvoiceBatchRequest, InvoiceId, InvoiceQuery, InvoiceRow, JobId,
    MAX_PAGE_SIZE, NewCashMovementDraft, Page, PageRequest, PaymentBatchItem, PaymentBatchRequest,
    PaymentId, RateQuery, RecordKind, RefundId, ReportKind, RequestProblem, Result, SettlementId,
    SummaryQuery, ValuationQuery,
};
use wl_backend_local::{DiagnosticsBackend, GuiBackend};
use wl_domain::CivilDate;

const TEST: &str = "nfr01_m4_finance_reads_stay_bounded_on_100k_jobs";
const CHILD: &str = "WL_NFR01_M4_CHILD";
const PROFILE: &str = "nfr01-m4";
const SEED: u64 = 20_261_212;
const BATCH: usize = 500;
/// The fixture creates nothing before this date and nothing after the other.
const FROM: &str = "2025-01-01";
const TO: &str = "2030-12-31";

const RUNS: usize = 100;
/// A slow operation stops early, never below this many runs.
const MIN_RUNS: usize = 20;
const SAMPLING_TIME: Duration = Duration::from_secs(60);

const LIST_BUDGET: Duration = Duration::from_millis(500);
const DETAIL_BUDGET: Duration = Duration::from_millis(150);
const ACCOUNT_BUDGET: Duration = Duration::from_secs(1);
const PREVIEW_BUDGET: Duration = Duration::from_secs(2);
const REPORT_BUDGET: Duration = Duration::from_secs(5);

/// The latencies of every measured operation, judged once all are printed.
#[derive(Default)]
struct Report {
    over_budget: Vec<String>,
}

impl Report {
    /// Times `run`, which receives the number of the run.
    fn time(&mut self, name: &str, budget: Duration, mut run: impl FnMut(usize)) {
        let mut samples = Vec::with_capacity(RUNS);
        let sampling = Instant::now();
        while samples.len() < RUNS
            && (samples.len() < MIN_RUNS || sampling.elapsed() < SAMPLING_TIME)
        {
            let started = Instant::now();
            run(samples.len());
            samples.push(started.elapsed());
        }
        samples.sort_unstable();
        // Nearest rank.
        let rank = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
        let verdict = if rank(95) > budget { "MISS" } else { "ok" };
        let line = format!(
            "{name}: runs={} p50={:.2?} p95={:.2?} max={:.2?} budget={budget:?} {verdict}",
            samples.len(),
            rank(50),
            rank(95),
            rank(100),
        );
        println!("{line}");
        if rank(95) > budget {
            self.over_budget.push(line);
        }
    }

    /// Times the first page of one list and returns the last one read.
    fn list<T>(
        &mut self,
        name: &str,
        limit: Option<u16>,
        read: impl Fn(&PageRequest) -> Result<Page<T>>,
    ) -> Vec<T> {
        let request = PageRequest {
            limit,
            cursor: None,
        };
        let most = usize::from(request.limit().unwrap());
        let returned = Cell::new(0);
        let mut rows = Vec::new();
        self.time(&format!("list {name}"), LIST_BUDGET, |_| {
            let page = read(&request).unwrap();
            assert!(page.rows.len() <= most, "{name}: {} rows", page.rows.len());
            returned.set(page.rows.len());
            rows = page.rows;
        });
        println!("list {name}: {} rows on the first page", returned.get());
        // An empty page would measure nothing.
        assert!(!rows.is_empty(), "{name}: no rows");
        rows
    }

    /// Times the detail of records taken by turns from `ids`.
    fn detail<I: Copy, T>(&mut self, name: &str, ids: &[I], read: impl Fn(I) -> Result<T>) {
        assert!(!ids.is_empty(), "detail {name}: no records");
        self.time(&format!("detail {name}"), DETAIL_BUDGET, |run| {
            read(ids[run % ids.len()]).unwrap();
        });
    }
}

/// Every page of one list at the largest size, none of them above it.
fn walk<T>(name: &str, read: impl Fn(&PageRequest) -> Result<Page<T>>) -> Vec<T> {
    let mut request = PageRequest {
        limit: Some(MAX_PAGE_SIZE),
        cursor: None,
    };
    let (mut pages, mut largest, mut rows) = (0, 0, Vec::new());
    let started = Instant::now();
    loop {
        let page = read(&request).unwrap();
        largest = largest.max(page.rows.len());
        pages += 1;
        rows.extend(page.rows);
        request.cursor = page.next;
        if request.cursor.is_none() {
            break;
        }
    }
    println!(
        "walk {name}: {} rows in {pages} pages, largest {largest}, {:.1?}",
        rows.len(),
        started.elapsed()
    );
    assert!(largest <= usize::from(MAX_PAGE_SIZE), "{name}: {largest}");
    rows
}

fn oversized_pages_are_refused(gui: &GuiBackend) {
    let request = PageRequest {
        limit: Some(MAX_PAGE_SIZE + 1),
        cursor: None,
    };
    let refused = gui.list_invoices(&InvoiceQuery::default(), &request);
    assert_eq!(
        refused.unwrap_err(),
        BackendError::InvalidRequest(RequestProblem::PageSize)
    );
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

/// Ids spread evenly over `rows`.
fn spread<T, I>(rows: &[T], id: impl Fn(&T) -> I) -> Vec<I> {
    let step = (rows.len() / RUNS).max(1);
    rows.iter().step_by(step).take(RUNS).map(id).collect()
}

/// The rows the finance measurements pick their records from.
struct Records {
    invoices: Vec<InvoiceRow>,
    payments: Vec<CashRow>,
    refunds: Vec<CashRow>,
    jobs: Vec<BillableJob>,
    /// Distinct clients that have invoices.
    clients: Vec<ClientId>,
}

fn measure_invoices(report: &mut Report, gui: &GuiBackend, client: ClientId) -> Vec<InvoiceRow> {
    let every = InvoiceQuery::default();
    report.list("invoices", None, |p| gui.list_invoices(&every, p));
    report.list("invoices, largest page", Some(MAX_PAGE_SIZE), |p| {
        gui.list_invoices(&every, p)
    });
    let filtered = [
        ("by client", Some(client), None, false),
        ("drafts", None, Some(DocumentStatus::Draft), false),
        ("issued", None, Some(DocumentStatus::Issued), false),
        ("void", None, Some(DocumentStatus::Void), false),
        ("overdue", None, None, true),
    ];
    for (name, client, status, overdue_only) in filtered {
        let query = InvoiceQuery {
            client,
            status,
            overdue_only,
            ..Default::default()
        };
        report.list(&format!("invoices {name}"), None, |p| {
            gui.list_invoices(&query, p)
        });
    }
    walk("invoices", |p| gui.list_invoices(&every, p))
}

fn measure_lists(report: &mut Report, gui: &GuiBackend) -> Records {
    let first = gui
        .list_invoices(&InvoiceQuery::default(), &PageRequest::default())
        .unwrap();
    let client = first.rows[0].client;
    let invoices = measure_invoices(report, gui, client);

    let notes = CreditNoteQuery::default();
    report.list("credit notes", None, |p| gui.list_credit_notes(&notes, p));
    let by_client = CreditNoteQuery {
        client: Some(client),
        status: None,
    };
    let of_client = gui.list_credit_notes(&by_client, &PageRequest::default());
    if !of_client.unwrap().rows.is_empty() {
        report.list("credit notes by client", None, |p| {
            gui.list_credit_notes(&by_client, p)
        });
    }

    let cash = CashQuery::default();
    let cash_of_client = CashQuery {
        client: Some(client),
    };
    report.list("payments", None, |p| gui.list_payments(&cash, p));
    report.list("payments by client", None, |p| {
        gui.list_payments(&cash_of_client, p)
    });
    report.list("refunds", None, |p| gui.list_refunds(&cash, p));

    let billable = BillableQuery::default();
    report.list("billable jobs", None, |p| gui.billable_jobs(&billable, p));
    let billable_of_client = BillableQuery {
        client: Some(client),
        ..BillableQuery::default()
    };
    report.list("billable jobs by client", None, |p| {
        gui.billable_jobs(&billable_of_client, p)
    });
    report.list("exchange rates", None, |p| {
        gui.list_rates(&RateQuery::default(), p)
    });
    report.time("list numbering", LIST_BUDGET, |_| {
        assert!(gui.list_numbering().unwrap().len() <= usize::from(MAX_PAGE_SIZE));
    });

    let mut seen = HashSet::new();
    let clients = (invoices.iter())
        .map(|row| row.client)
        .filter(|client| seen.insert(*client))
        .collect();
    Records {
        payments: walk("payments", |p| gui.list_payments(&cash, p)),
        refunds: walk("refunds", |p| gui.list_refunds(&cash, p)),
        jobs: walk("billable jobs", |p| gui.billable_jobs(&billable, p)),
        invoices,
        clients,
    }
}

fn measure_details(report: &mut Report, gui: &GuiBackend, records: &Records) {
    let current: Vec<_> = (records.invoices.iter())
        .filter(|row| row.id.kind == RecordKind::Invoice)
        .collect();
    let ids = spread(&current, |row| InvoiceId(row.id.id));
    report.detail("invoice", &ids, |id| gui.invoice(id));
    let notes = walk("credit notes", |p| {
        gui.list_credit_notes(&CreditNoteQuery::default(), p)
    });
    let ids = spread(&notes, |row| CreditNoteId(row.id.id));
    report.detail("credit note", &ids, |id| gui.credit_note(id));
    let ids = spread(&records.payments, |row| PaymentId(row.id.id));
    report.detail("payment", &ids, |id| gui.payment(id));
    let settlements: Vec<SettlementId> = (ids.iter())
        .flat_map(|&id| gui.payment(id).unwrap().settlements)
        .filter_map(|settlement| settlement.id)
        .collect();
    report.detail("settlement", &settlements, |id| gui.settlement(id));
    let ids = spread(&records.refunds, |row| RefundId(row.id.id));
    report.detail("refund", &ids, |id| gui.refund(id));
}

/// The fixture dates documents past today, and balances as of today leave them
/// out: the measurements "as of the end" cover every record.
fn measure_accounts(report: &mut Report, gui: &GuiBackend, clients: &[ClientId]) {
    let ids = spread(clients, |id| *id);
    for (when, as_of) in [("today", None), ("the end", Some(day(TO)))] {
        let account = |run: usize| AccountQuery {
            client: ids[run % ids.len()],
            as_of,
        };
        let name = format!("account statement as of {when}");
        report.time(&name, ACCOUNT_BUDGET, |run| {
            let view = gui.client_account(&account(run)).unwrap();
            assert!(view.counts.invoices > 0);
        });
        let name = format!("account activity as of {when}, first page");
        report.time(&name, LIST_BUDGET, |run| {
            let page = gui
                .account_activity(&account(run), &PageRequest::default())
                .unwrap();
            assert!(!page.rows.is_empty() && page.rows.len() <= usize::from(MAX_PAGE_SIZE));
        });
    }
}

/// 500 eligible jobs, at most one per client as long as there are clients, so
/// that the preview makes as many drafts as it can.
fn batch_jobs(jobs: &[BillableJob]) -> Vec<JobId> {
    let mut seen = HashSet::new();
    let eligible = || jobs.iter().filter(|job| job.eligible);
    let mut chosen: Vec<JobId> = eligible()
        .filter(|job| seen.insert((job.client, job.currency.clone())))
        .map(|job| job.job)
        .take(BATCH)
        .collect();
    let taken: HashSet<JobId> = chosen.iter().copied().collect();
    let more = eligible()
        .map(|job| job.job)
        .filter(|job| !taken.contains(job));
    chosen.extend(more.take(BATCH - chosen.len()));
    assert_eq!(chosen.len(), BATCH);
    chosen
}

/// 500 new payments, each allocated to a different open invoice in the base
/// currency, dated today.
fn batch_payments(invoices: &[InvoiceRow], base: &str, today: CivilDate) -> Vec<PaymentBatchItem> {
    let open = |total: &Option<Amount>| {
        (total.as_ref()).is_some_and(|due| due.amount.bytes().any(|b| (b'1'..=b'9').contains(&b)))
    };
    let items: Vec<_> = (invoices.iter())
        .filter(|row| row.id.kind == RecordKind::Invoice && row.currency == base)
        .filter(|row| row.status == DocumentStatus::Issued && open(&row.outstanding))
        .filter(|row| row.issue_on.is_some_and(|issued| issued <= today))
        .take(BATCH)
        .map(|row| {
            let due = row.outstanding.as_ref().unwrap().amount.clone();
            PaymentBatchItem::New {
                movement: Box::new(NewCashMovementDraft {
                    client: row.client,
                    currency: row.currency.clone(),
                    date: today,
                    amounts: Some(CashAmounts::Gross(due.clone())),
                    rate: None,
                    fee: None,
                    method: None,
                    reference: None,
                    allocations: vec![AllocationInput {
                        document: DocumentTarget::Invoice(InvoiceId(row.id.id)),
                        document_amount: due,
                        cash_amount: None,
                        effective_on: None,
                    }],
                }),
            }
        })
        .collect();
    assert_eq!(items.len(), BATCH, "open invoices issued up to {today}");
    items
}

fn measure_previews(report: &mut Report, gui: &GuiBackend, records: &Records) {
    let request = InvoiceBatchRequest {
        selection: BatchSelection {
            jobs: batch_jobs(&records.jobs),
            ..BatchSelection::default()
        },
        components: Vec::new(),
    };
    let mut drafts = 0;
    report.time("batch preview, 500 jobs to invoice", PREVIEW_BUDGET, |_| {
        let preview = gui.preview_invoice_batch(&request).unwrap();
        let grouped: usize = preview.groups.iter().map(|group| group.jobs.len()).sum();
        assert_eq!(grouped, BATCH, "excluded: {}", preview.excluded.len());
        drafts = preview.groups.len();
    });
    println!("invoice batch: {BATCH} jobs in {drafts} drafts");

    let account = gui.client_account(&AccountQuery {
        client: records.clients[0],
        as_of: None,
    });
    let base = account.unwrap().base_currency;
    let request = PaymentBatchRequest {
        items: batch_payments(&records.invoices, &base, gui.finance_today().unwrap()),
    };
    report.time("batch preview, 500 payments", PREVIEW_BUDGET, |_| {
        let preview = gui.preview_payment_batch(&request).unwrap();
        let planned = (preview.items.iter())
            .filter(|(_, plan)| matches!(plan, BatchItemPlan::Planned(_)))
            .count();
        assert_eq!(planned, BATCH);
    });
}

fn valuation_query(gui: &GuiBackend) -> ValuationQuery {
    ValuationQuery {
        as_of: gui.finance_today().unwrap(),
        client: None,
        overrides: Vec::new(),
    }
}

fn measure_reports(report: &mut Report, gui: &GuiBackend, client: ClientId) {
    let whole = SummaryQuery {
        from: day(FROM),
        to: day(TO),
        client: None,
    };
    let of_client = SummaryQuery {
        client: Some(client),
        ..whole.clone()
    };
    let one_day = SummaryQuery {
        from: day(FROM),
        to: day(FROM),
        client: None,
    };
    for (name, query) in [
        ("summary, whole period", &whole),
        ("summary, whole period of a client", &of_client),
        ("summary, one day", &one_day),
    ] {
        report.time(name, REPORT_BUDGET, |_| {
            gui.financial_summary(query).unwrap();
        });
    }

    let valuation = valuation_query(gui);
    let at_the_end = ValuationQuery {
        as_of: day(TO),
        ..valuation.clone()
    };
    for (when, query) in [("today", &valuation), ("the end", &at_the_end)] {
        let mut positions = (0, 0, false);
        let name = format!("valuation as of {when}, every client");
        report.time(&name, REPORT_BUDGET, |_| {
            let view = gui.valuation(query).unwrap();
            assert!(view.positions.len() <= usize::from(MAX_PAGE_SIZE));
            positions = (view.totals.valued, view.totals.unavailable, view.truncated);
        });
        let (valued, unavailable, truncated) = positions;
        println!("{name}: {valued} valued, {unavailable} unavailable, truncated {truncated}");
        assert!(valued > 0, "nothing was valued");
    }

    report.list("realized FX, whole period", None, |p| {
        gui.realized_fx(&whole, p)
    });
    for (name, kind) in [
        ("export summary", ReportKind::Summary(whole.clone())),
        ("export valuation", ReportKind::Valuation(valuation.clone())),
    ] {
        let request = ExportRequest {
            report: kind,
            format: ExportFormat::Json,
        };
        report.time(name, REPORT_BUDGET, |_| {
            gui.export_report(&request).unwrap();
        });
    }
}

/// The first line of `path` that starts with `label`, without it.
fn system_value(path: &str, label: &str) -> String {
    let text = fs::read_to_string(path).unwrap_or_default();
    let found = text.lines().find_map(|line| line.strip_prefix(label));
    found.map_or_else(
        || "unknown".to_owned(),
        |rest| rest.trim_matches([' ', '\t', ':', '=', '"']).to_owned(),
    )
}

fn git(arguments: &[&str]) -> String {
    let output = Command::new("git")
        .args(arguments)
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output()
        .expect("git");
    assert!(output.status.success(), "git {arguments:?} failed");
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
}

fn print_load(when: &str) {
    let load = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    println!("load average {when}: {}", load.trim());
}

fn print_environment() {
    println!(
        "git sha: {} (uncommitted tracked changes: {})",
        git(&["rev-parse", "HEAD"]),
        !git(&["status", "--porcelain", "--untracked-files=no"]).is_empty(),
    );
    println!(
        "hardware: {}, {} CPUs available, memory {}, {} on {}",
        system_value("/proc/cpuinfo", "model name"),
        thread::available_parallelism().map_or(1, |count| count.get()),
        system_value("/proc/meminfo", "MemTotal"),
        env::consts::ARCH,
        system_value("/etc/os-release", "PRETTY_NAME"),
    );
}

fn measure(work: &Path) {
    print_environment();
    println!("data directory: {}", work.display());
    let build = BuildInfo {
        git_sha: git(&["rev-parse", "HEAD"]),
        toolchain: "unrecorded".to_owned(),
        profile: "release".to_owned(),
    };
    let started = Instant::now();
    let fixture = DiagnosticsBackend::open(PROFILE, build)
        .unwrap()
        .seed(FixtureSize::Large, SEED)
        .unwrap();
    println!(
        "dataset: large, seed {SEED}, seeded in {:.1?}",
        started.elapsed()
    );
    println!("dataset counts: {:?}", fixture.counts);

    let gui = GuiBackend::open_profile(PROFILE).unwrap();
    let mut report = Report::default();
    print_load("before");
    let records = measure_lists(&mut report, &gui);
    measure_details(&mut report, &gui, &records);
    measure_accounts(&mut report, &gui, &records.clients);
    measure_previews(&mut report, &gui, &records);
    measure_reports(&mut report, &gui, records.clients[0]);
    oversized_pages_are_refused(&gui);
    print_load("after");
    assert!(
        report.over_budget.is_empty(),
        "NFR-01 p95 over budget:\n{}",
        report.over_budget.join("\n")
    );
}

#[test]
#[ignore = "100k-job fixture: run explicitly, in release mode"]
fn nfr01_m4_finance_reads_stay_bounded_on_100k_jobs() {
    // Compiled everywhere, so that the traceability check finds it on Windows.
    if !cfg!(target_os = "linux") {
        panic!("NFR-01 is measured on Linux only");
    }
    if cfg!(debug_assertions) {
        panic!("NFR-01 is measured in release mode");
    }
    if let Some(work) = env::var_os(CHILD) {
        return measure(Path::new(&work));
    }
    // On the disk of the build, not on a temporary directory that may be RAM.
    let work = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", TEST, "--ignored", "--nocapture"])
        .env(CHILD, work.path())
        .env("XDG_DATA_HOME", work.path().join("data"))
        .status()
        .unwrap();
    assert!(
        status.success(),
        "the measurement failed in its child process"
    );
}
