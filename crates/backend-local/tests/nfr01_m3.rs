//! NFR-01 (M3): first list page and record detail latency over the 100k-job
//! synthetic fixture, through the backend the graphical interface uses.
//!
//! Run it in release mode and record what it prints:
//! `cargo test -p wl-backend-local --release --locked --test nfr01_m3 -- --ignored --nocapture`
//!
//! The data directory is redirected through `XDG_DATA_HOME` by running the test
//! again in a child process, so it runs on Linux only.

use std::{
    env, fs,
    path::Path,
    process::Command,
    thread,
    time::{Duration, Instant},
};

use wl_backend_api::{
    BackendError, BuildInfo, CatalogQuery, ClientQuery, ContactQuery, CrmBackend, FixtureAdmin,
    FixtureSize, HistoryQuery, JobQuery, MAX_PAGE_SIZE, MembershipFilter, Page, PageRequest,
    PriceQuery, PricingBackend, ProjectQuery, QuoteBackend, QuoteQuery, QuoteStatus,
    RequestProblem, Result, ServiceQuery, WorkBackend, WorkStatus,
};
use wl_backend_local::{DiagnosticsBackend, GuiBackend};

const CHILD: &str = "WL_NFR01_CHILD";
const PROFILE: &str = "nfr01";
const SEED: u64 = 20_261_212;
const RUNS: usize = 100;
const FIXTURE_JOBS: usize = 100_000;
const LIST_BUDGET: Duration = Duration::from_millis(500);
const DETAIL_BUDGET: Duration = Duration::from_millis(150);

/// The latencies of every measured operation, judged once all are printed.
#[derive(Default)]
struct Report {
    over_budget: Vec<String>,
}

impl Report {
    fn record(&mut self, name: &str, budget: Duration, mut samples: Vec<Duration>) {
        assert!(samples.len() >= RUNS, "{name}: too few runs");
        samples.sort_unstable();
        // Nearest rank.
        let rank = |percent: usize| samples[(samples.len() * percent).div_ceil(100) - 1];
        let line = format!(
            "{name}: runs={} p50={:.2?} p95={:.2?} max={:.2?} budget={budget:?}",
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
        let mut samples = Vec::with_capacity(RUNS);
        let mut rows = Vec::new();
        for _ in 0..RUNS {
            let started = Instant::now();
            let page = read(&request).unwrap();
            samples.push(started.elapsed());
            assert!(page.rows.len() <= most, "{name}: {} rows", page.rows.len());
            rows = page.rows;
        }
        // An empty page would measure nothing.
        assert!(!rows.is_empty(), "{name}: no rows");
        self.record(
            &format!("list {name} ({} rows)", rows.len()),
            LIST_BUDGET,
            samples,
        );
        rows
    }

    /// Times the detail of records taken by turns from `ids`.
    fn detail<I: Copy, T>(&mut self, name: &str, ids: &[I], read: impl Fn(I) -> Result<T>) {
        let samples = (ids.iter().cycle().take(RUNS))
            .map(|&id| {
                let started = Instant::now();
                read(id).unwrap();
                started.elapsed()
            })
            .collect();
        self.record(&format!("detail {name}"), DETAIL_BUDGET, samples);
    }
}

/// Every page of the job list at the largest size; returns ids spread over it.
fn walk_jobs(gui: &GuiBackend) -> Vec<wl_backend_api::JobId> {
    let mut request = PageRequest {
        limit: Some(MAX_PAGE_SIZE),
        cursor: None,
    };
    let (mut total, mut pages, mut largest, mut ids) = (0, 0, 0, Vec::new());
    loop {
        let page = gui.list_jobs(&JobQuery::default(), &request).unwrap();
        largest = largest.max(page.rows.len());
        total += page.rows.len();
        pages += 1;
        ids.extend(page.rows.iter().step_by(250).map(|job| job.id));
        request.cursor = page.next;
        if request.cursor.is_none() {
            break;
        }
    }
    println!("job walk: {total} rows in {pages} pages, largest {largest}");
    assert!(largest <= usize::from(MAX_PAGE_SIZE));
    assert_eq!(total, FIXTURE_JOBS);
    ids
}

fn oversized_pages_are_refused(gui: &GuiBackend) {
    let request = PageRequest {
        limit: Some(MAX_PAGE_SIZE + 1),
        cursor: None,
    };
    let refused = gui.list_jobs(&JobQuery::default(), &request);
    assert_eq!(
        refused.unwrap_err(),
        BackendError::InvalidRequest(RequestProblem::PageSize)
    );
}

fn measure_crm(report: &mut Report, gui: &GuiBackend) {
    let clients = report.list("clients", None, |p| {
        gui.list_clients(&ClientQuery::default(), p)
    });
    let search = ClientQuery {
        search: Some(clients[clients.len() - 1].code.clone()),
        ..ClientQuery::default()
    };
    report.list("clients by search", None, |p| gui.list_clients(&search, p));
    let ids: Vec<_> = clients.iter().map(|client| client.id).collect();
    report.detail("client", &ids, |id| gui.client(id));

    let contact_query = ContactQuery {
        client: ids[0],
        archived: Default::default(),
    };
    let contacts = report.list("contacts of a client", None, |p| {
        gui.list_contacts(&contact_query, p)
    });
    let contact_ids: Vec<_> = contacts.iter().map(|contact| contact.id).collect();
    report.detail("contact", &contact_ids, |id| gui.contact(id));
    let history_query = HistoryQuery {
        client: ids[0],
        open_follow_ups_only: false,
    };
    report.list("history of a client", None, |p| {
        gui.list_history(&history_query, p)
    });
}

fn measure_pricing(report: &mut Report, gui: &GuiBackend) {
    let all = CatalogQuery::default();
    report.list("service groups", None, |p| gui.list_service_groups(&all, p));
    report.list("units", None, |p| gui.list_units(&all, p));
    report.list("unit ratios", None, |p| gui.list_ratios(&all, p));
    let services = report.list("services", None, |p| {
        gui.list_services(&ServiceQuery::default(), p)
    });
    let service_ids: Vec<_> = services.iter().map(|service| service.id).collect();
    report.detail("service", &service_ids, |id| gui.service(id));
    let prices = report.list("prices", None, |p| {
        gui.list_prices(&PriceQuery::default(), p)
    });
    let price_ids: Vec<_> = prices.iter().map(|price| price.id).collect();
    report.detail("price", &price_ids, |id| gui.price(id));
}

fn measure_work(report: &mut Report, gui: &GuiBackend) {
    report.list("special statuses", None, |p| {
        gui.list_special_statuses(&CatalogQuery::default(), p)
    });

    let projects = report.list("projects", None, |p| {
        gui.list_projects(&ProjectQuery::default(), p)
    });
    let project = &projects[0];
    let by_client = ProjectQuery {
        client: Some(project.client),
        status: None,
    };
    report.list("projects by client", None, |p| {
        gui.list_projects(&by_client, p)
    });
    let completed = ProjectQuery {
        client: None,
        status: Some(WorkStatus::Completed),
    };
    report.list("projects by status", None, |p| {
        gui.list_projects(&completed, p)
    });
    let project_ids: Vec<_> = projects.iter().map(|project| project.id).collect();
    report.detail("project", &project_ids, |id| gui.project(id));

    let every = JobQuery::default();
    report.list("jobs", None, |p| gui.list_jobs(&every, p));
    report.list("jobs, largest page", Some(MAX_PAGE_SIZE), |p| {
        gui.list_jobs(&every, p)
    });
    let filtered = [
        ("client", Some(project.client), None, None),
        (
            "project",
            None,
            Some(MembershipFilter::Project(project.id)),
            None,
        ),
        (
            "independent",
            None,
            Some(MembershipFilter::Independent),
            None,
        ),
        ("status open", None, None, Some(WorkStatus::Open)),
        ("status completed", None, None, Some(WorkStatus::Completed)),
        ("status cancelled", None, None, Some(WorkStatus::Cancelled)),
        (
            "client and status",
            Some(project.client),
            None,
            Some(WorkStatus::Open),
        ),
    ];
    for (name, client, membership, status) in filtered {
        let query = JobQuery {
            client,
            membership,
            status,
            ..Default::default()
        };
        report.list(&format!("jobs by {name}"), None, |p| {
            gui.list_jobs(&query, p)
        });
    }
    report.detail("job", &walk_jobs(gui), |id| gui.job(id));
}

fn measure_quotes(report: &mut Report, gui: &GuiBackend) {
    let quotes = report.list("quotes", None, |p| {
        gui.list_quotes(&QuoteQuery::default(), p)
    });
    let by_client = QuoteQuery {
        client: Some(quotes[0].client),
        status: None,
    };
    report.list("quotes by client", None, |p| gui.list_quotes(&by_client, p));
    let accepted = QuoteQuery {
        client: None,
        status: Some(QuoteStatus::Accepted),
    };
    report.list("quotes by status", None, |p| gui.list_quotes(&accepted, p));
    let ids: Vec<_> = quotes.iter().map(|quote| quote.id).collect();
    report.detail("quote", &ids, |id| gui.quote(id));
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
    measure_crm(&mut report, &gui);
    measure_pricing(&mut report, &gui);
    measure_work(&mut report, &gui);
    measure_quotes(&mut report, &gui);
    oversized_pages_are_refused(&gui);
    assert!(
        report.over_budget.is_empty(),
        "NFR-01 p95 over budget:\n{}",
        report.over_budget.join("\n")
    );
}

#[test]
#[ignore = "100k-job fixture: run explicitly, in release mode"]
fn nfr01_m3_business_queries_stay_bounded_on_100k_jobs() {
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
        .args([
            "--exact",
            "nfr01_m3_business_queries_stay_bounded_on_100k_jobs",
        ])
        .args(["--ignored", "--nocapture"])
        .env(CHILD, work.path())
        .env("XDG_DATA_HOME", work.path().join("data"))
        .status()
        .unwrap();
    assert!(
        status.success(),
        "the measurement failed in its child process"
    );
}
