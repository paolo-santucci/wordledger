//! The job list under typed sort, search, date range and keyset paging, through
//! the backend the graphical interface uses (FR-23, FR-24, FR-26, FR-31, FR-34;
//! NFR-M6-03). Every expectation is derived here from the seeded vector, never
//! from the list under test.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::{
    env,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use profile::isolated;
use wl_backend_api::{
    BackendError, BuildInfo, CivilDate, CivilDateTime, ClientId, CrmBackend, Cursor, DateRange,
    Direction, FixtureAdmin, FixtureSize, ItemPricing, JobDateField, JobId, JobQuery, JobSortKey,
    NewClient, NewJob, PageRequest, PartyKind, PricingMode, RateChoice, SearchText, SortSpec,
    WorkBackend,
};
use wl_backend_local::{DiagnosticsBackend, GuiBackend};

fn client(gui: &GuiBackend, name: &str) -> ClientId {
    let request = NewClient {
        kind: PartyKind::Client,
        name: name.into(),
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
        locale: Some(wl_backend_api::Locale::En),
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&request, None).unwrap().id
}

/// A job priced flat at `rate` euros.
fn job(gui: &GuiBackend, client: ClientId, name: &str, rate: u32, deadline: Option<&str>) -> JobId {
    let request = NewJob {
        client,
        project: None,
        contact: None,
        name: name.into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some("EUR".into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(format!("{rate}.00")),
        },
        assigned_at: None,
        deadline_at: deadline.map(|text| CivilDateTime::parse(text).unwrap()),
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    gui.create_job(&request, None).unwrap().id
}

fn by_amount(key: JobSortKey, direction: Direction) -> JobQuery {
    JobQuery {
        sort: SortSpec {
            group: None,
            key,
            direction,
        },
        ..JobQuery::default()
    }
}

fn page(limit: u16, cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: Some(limit),
        cursor,
    }
}

fn search(text: &str) -> Option<SearchText> {
    Some(SearchText::new(text).unwrap())
}

/// What walking every page of a query returned.
struct Walk {
    ids: Vec<JobId>,
    sizes: Vec<usize>,
    totals: Vec<Option<u64>>,
}

fn walk(gui: &GuiBackend, query: &JobQuery, limit: u16) -> Walk {
    let mut walked = Walk {
        ids: Vec::new(),
        sizes: Vec::new(),
        totals: Vec::new(),
    };
    let mut cursor = None;
    loop {
        let found = gui.list_jobs(query, &page(limit, cursor)).unwrap();
        walked.ids.extend(found.rows.iter().map(|row| row.id));
        walked.sizes.push(found.rows.len());
        walked.totals.push(found.total);
        match found.next {
            Some(next) => cursor = Some(next),
            None => return walked,
        }
    }
}

/// Compares two id lists and names the first difference, not both lists.
fn assert_same_ids(actual: &[JobId], expected: &[JobId]) {
    let first = actual.iter().zip(expected).position(|(a, b)| a != b);
    assert_eq!(
        (actual.len(), first),
        (expected.len(), None),
        "lengths and the index of the first difference"
    );
}

/// The ids ordered by key. `rows` are in creation order and the sort is stable,
/// which is how a tie breaks: the job created first comes first.
fn oracle<K: Ord>(rows: &[(JobId, K)]) -> Vec<JobId> {
    let mut sorted: Vec<_> = rows.iter().collect();
    sorted.sort_by(|a, b| a.1.cmp(&b.1));
    sorted.into_iter().map(|row| row.0).collect()
}

#[test]
fn fr_ux_02_job_sort_pages() {
    isolated("fr_ux_02_job_sort_pages", |profile| {
        let gui = &profile.gui;
        let owner = client(gui, "Pages");
        // Rates 1..=40 repeat, so about six jobs tie on every amount.
        let seeded: Vec<(JobId, u32)> = (0..250_u32)
            .map(|index| {
                let rate = 1 + index * 7 % 40;
                (
                    job(gui, owner, &format!("Job {index:03}"), rate, None),
                    rate,
                )
            })
            .collect();
        let query = by_amount(JobSortKey::Amount, Direction::Desc);
        // Amount descending; creation order breaks a tie.
        let expected = oracle(
            &seeded
                .iter()
                .map(|&(id, rate)| (id, std::cmp::Reverse(rate)))
                .collect::<Vec<_>>(),
        );
        let walked = walk(gui, &query, 100);
        assert_same_ids(&walked.ids, &expected);
        assert_eq!(walked.sizes, [100, 100, 50]);
        assert_eq!(walked.totals, [Some(250); 3]);

        // The page size is not part of the query a cursor is bound to.
        let first = gui.list_jobs(&query, &page(100, None)).unwrap();
        let resumed = gui
            .list_jobs(&query, &page(50, first.next.clone()))
            .unwrap();
        let resumed: Vec<_> = resumed.rows.iter().map(|row| row.id).collect();
        assert_same_ids(&resumed, &expected[100..150]);

        // Another search, another sort or another range is another query.
        let searched = JobQuery {
            search: search("Job"),
            ..query.clone()
        };
        assert_eq!(
            gui.list_jobs(&searched, &page(100, first.next.clone()))
                .unwrap_err(),
            BackendError::CursorMismatch
        );
        let resorted = by_amount(JobSortKey::Amount, Direction::Asc);
        assert_eq!(
            gui.list_jobs(&resorted, &page(100, first.next.clone()))
                .unwrap_err(),
            BackendError::CursorMismatch
        );
        let dated = JobQuery {
            date: Some(DateRange {
                field: JobDateField::DeadlineAt,
                from: None,
                to: None,
            }),
            ..query
        };
        assert_eq!(
            gui.list_jobs(&dated, &page(100, first.next)).unwrap_err(),
            BackendError::CursorMismatch
        );
    });
}

#[test]
fn fr_ux_02_job_group_pages_stay_contiguous() {
    isolated("fr_ux_02_job_group_pages_stay_contiguous", |profile| {
        let gui = &profile.gui;
        let owners = [
            client(gui, "Beta"),
            client(gui, "Alpha"),
            client(gui, "Gamma"),
        ];
        let seeded: Vec<(JobId, (usize, std::cmp::Reverse<u32>))> = (0..45_u32)
            .map(|index| {
                let group = usize::try_from(index % 3).unwrap();
                let rate = 1 + index * 5 % 11;
                let id = job(gui, owners[group], &format!("Job {index:02}"), rate, None);
                // Alpha, Beta, Gamma: the order of the client names.
                let rank = [1, 0, 2][group];
                (id, (rank, std::cmp::Reverse(rate)))
            })
            .collect();
        let query = JobQuery {
            sort: SortSpec {
                group: Some(JobSortKey::Client),
                key: JobSortKey::Amount,
                direction: Direction::Desc,
            },
            ..JobQuery::default()
        };
        let walked = walk(gui, &query, 7);
        assert_same_ids(&walked.ids, &oracle(&seeded));
        assert!(walked.totals.iter().all(|total| *total == Some(45)));
    });
}

#[test]
fn fr_ux_02_job_search_escape() {
    isolated("fr_ux_02_job_search_escape", |profile| {
        let gui = &profile.gui;
        let owner = client(gui, "Search");
        let literal = job(gui, owner, "Job 100%_[a]", 5, None);
        // Each would match 100%_[a] if its wildcards were live.
        job(gui, owner, "Job 100xx[a]", 5, None);
        job(gui, owner, "Job 100", 5, None);
        job(gui, owner, "Plain job", 5, None);
        let find = |text: &str| {
            let query = JobQuery {
                search: search(text),
                ..JobQuery::default()
            };
            gui.list_jobs(&query, &PageRequest::default()).unwrap()
        };
        let found = find("100%_[a]");
        assert_eq!(
            found.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            [literal]
        );
        assert_eq!(found.total, Some(1));
        let injected = find("x' OR 1=1 --");
        assert!(injected.rows.is_empty());
        assert_eq!(injected.total, Some(0));
        // A backslash is no escape of its own, and a lone wildcard is text.
        assert!(find("\\").rows.is_empty());
        assert!(find("%").rows.iter().all(|row| row.name.contains('%')));
        // Case does not matter for ASCII, and every term must match.
        assert_eq!(find("PLAIN").rows.len(), 1);
        assert_eq!(find("job 100").rows.len(), 3);
        assert_eq!(find("plain 100").rows.len(), 0);
        // The total counts the predicate, not the page.
        let query = JobQuery {
            search: search("job"),
            ..JobQuery::default()
        };
        let one = gui.list_jobs(&query, &page(1, None)).unwrap();
        assert_eq!((one.rows.len(), one.total), (1, Some(4)));
    });
}

#[test]
fn fr_ux_02_job_date() {
    isolated("fr_ux_02_job_date", |profile| {
        let gui = &profile.gui;
        let owner = client(gui, "Dates");
        let deadlines = [
            ("Before", Some("2026-02-28T23:59")),
            ("First day", Some("2026-03-01T00:00")),
            ("Middle", Some("2026-03-15T12:00")),
            ("Last day", Some("2026-03-31T23:59")),
            ("After", Some("2026-04-01T00:00")),
            ("Undated", None),
        ];
        let ids: Vec<_> = deadlines
            .iter()
            .map(|(name, at)| job(gui, owner, name, 1, *at))
            .collect();
        let range = |from: Option<&str>, to: Option<&str>| JobQuery {
            date: Some(DateRange {
                field: JobDateField::DeadlineAt,
                from: from.map(|text| CivilDate::parse(text).unwrap()),
                to: to.map(|text| CivilDate::parse(text).unwrap()),
            }),
            sort: SortSpec {
                group: None,
                key: JobSortKey::DeadlineAt,
                direction: Direction::Asc,
            },
            ..JobQuery::default()
        };
        let listed = |query: &JobQuery| {
            let found = gui.list_jobs(query, &PageRequest::default()).unwrap();
            (
                found.rows.iter().map(|row| row.id).collect::<Vec<_>>(),
                found.total,
            )
        };
        let march = range(Some("2026-03-01"), Some("2026-03-31"));
        assert_eq!(listed(&march), (ids[1..4].to_vec(), Some(3)));
        let from_march = range(Some("2026-03-01"), None);
        assert_eq!(listed(&from_march), (ids[1..5].to_vec(), Some(4)));
        let until_march = range(None, Some("2026-03-31"));
        assert_eq!(listed(&until_march), (ids[0..4].to_vec(), Some(4)));
        let one_day = range(Some("2026-03-15"), Some("2026-03-15"));
        assert_eq!(listed(&one_day), (vec![ids[2]], Some(1)));
        // An inverted range is refused, not read as empty.
        let inverted = range(Some("2026-03-31"), Some("2026-03-01"));
        assert!(gui.list_jobs(&inverted, &PageRequest::default()).is_err());
    });
}

#[test]
fn fr_ux_02_job_names_too_long_for_a_cursor_still_page() {
    isolated(
        "fr_ux_02_job_names_too_long_for_a_cursor_still_page",
        |profile| {
            let gui = &profile.gui;
            let owner = client(gui, "Long");
            // A 400-character sort key cannot travel in the 512-byte cursor.
            let seeded: Vec<(JobId, String)> = (0..7_u32)
                .map(|index| {
                    let name = format!("{}{index}", "n".repeat(400));
                    (job(gui, owner, &name, 1, None), name)
                })
                .collect();
            let query = by_amount(JobSortKey::Name, Direction::Desc);
            let walked = walk(gui, &query, 3);
            assert_eq!(walked.sizes, [3, 3, 1]);
            let mut expected = seeded;
            expected.sort_by(|a, b| b.1.cmp(&a.1));
            let expected: Vec<_> = expected.into_iter().map(|row| row.0).collect();
            assert_same_ids(&walked.ids, &expected);
        },
    );
}

#[test]
fn fr_ux_02_job_cursors_that_are_not_ours_are_refused() {
    isolated(
        "fr_ux_02_job_cursors_that_are_not_ours_are_refused",
        |profile| {
            let gui = &profile.gui;
            let owner = client(gui, "Cursors");
            for index in 0..3_u32 {
                job(gui, owner, &format!("Job {index}"), 1, None);
            }
            let query = JobQuery::default();
            let first = gui.list_jobs(&query, &page(1, None)).unwrap();
            let good = first.next.unwrap();
            for bad in [
                "",
                "Zg==",
                "not a cursor",
                "e30",
                // Valid JSON of another version.
                "eyJ2IjoxLCJvcCI6ImpvYi5saXN0In0",
            ] {
                let refused = gui.list_jobs(&query, &page(1, Some(Cursor(bad.into()))));
                assert!(
                    matches!(refused, Err(BackendError::InvalidRequest(_))),
                    "{bad}: {refused:?}"
                );
            }
            // A cursor altered after issue is not accepted as another position.
            let mut forged = good.0.clone();
            forged.pop();
            forged.push('A');
            assert!(
                gui.list_jobs(&query, &page(1, Some(Cursor(forged))))
                    .is_err()
            );
            assert!(gui.list_jobs(&query, &page(1, Some(good))).is_ok());
        },
    );
}

const BENCH: &str = "nfr_m6_03_job_first_page_100k";
const BENCH_CHILD: &str = "WL_M6_LIST_BENCH_CHILD";
const BENCH_PROFILE: &str = "m6-list-100k";
const BENCH_SEED: u64 = 20_261_216;
const BENCH_RUNS: usize = 10;
const FIRST_PAGE_BUDGET: Duration = Duration::from_millis(500);

fn measure_first_pages(work: &Path) {
    let build = BuildInfo {
        git_sha: "unrecorded".to_owned(),
        toolchain: "unrecorded".to_owned(),
        profile: if cfg!(debug_assertions) {
            "debug"
        } else {
            "release"
        }
        .to_owned(),
    };
    println!("data directory: {}", work.display());
    let started = Instant::now();
    DiagnosticsBackend::open(BENCH_PROFILE, build)
        .unwrap()
        .seed(FixtureSize::Large, BENCH_SEED)
        .unwrap();
    println!(
        "dataset: large, seed {BENCH_SEED}, seeded in {:.1?}",
        started.elapsed()
    );
    let gui = GuiBackend::open_profile(BENCH_PROFILE).unwrap();
    let sorted = |key, direction| by_amount(key, direction);
    let queries = [
        ("default (deadline asc)", JobQuery::default()),
        ("amount desc", sorted(JobSortKey::Amount, Direction::Desc)),
        ("name asc", sorted(JobSortKey::Name, Direction::Asc)),
        (
            "client group, amount desc",
            JobQuery {
                sort: SortSpec {
                    group: Some(JobSortKey::Client),
                    key: JobSortKey::Amount,
                    direction: Direction::Desc,
                },
                ..JobQuery::default()
            },
        ),
        (
            "search \"job\"",
            JobQuery {
                search: search("job"),
                ..JobQuery::default()
            },
        ),
    ];
    let mut slowest = Duration::ZERO;
    for (label, query) in &queries {
        let mut times = Vec::with_capacity(BENCH_RUNS);
        let mut total = None;
        for _ in 0..BENCH_RUNS {
            let started = Instant::now();
            let found = gui.list_jobs(query, &page(100, None)).unwrap();
            times.push(started.elapsed());
            total = found.total;
        }
        times.sort_unstable();
        let p95 = times[(times.len() * 95).div_ceil(100) - 1];
        println!("first page of 100, {label}: total={total:?} runs={BENCH_RUNS} p95={p95:.2?}");
        slowest = slowest.max(p95);
    }
    if cfg!(debug_assertions) {
        println!("debug build: the budget is asserted in release mode only");
        return;
    }
    assert!(
        slowest < FIRST_PAGE_BUDGET,
        "slowest p95 {slowest:?} over {FIRST_PAGE_BUDGET:?}"
    );
}

/// NFR-M6-03: the first page of the job list over the 100k-job synthetic
/// dataset. Run it in release mode and record what it prints:
/// `cargo test -p wl-backend-local --release --locked --test m6_list_query_jobs -- --ignored --nocapture`
#[test]
#[ignore = "synthetic dataset: run explicitly, in release mode"]
fn nfr_m6_03_job_first_page_100k() {
    // Compiled everywhere, so that the traceability check finds it on Windows.
    if !cfg!(target_os = "linux") {
        panic!("this measurement runs on Linux only");
    }
    if let Some(work) = env::var_os(BENCH_CHILD) {
        return measure_first_pages(Path::new(&work));
    }
    // On the disk of the build, not on a temporary directory that may be RAM.
    let work = tempfile::tempdir_in(env!("CARGO_TARGET_TMPDIR")).unwrap();
    let status = Command::new(env::current_exe().unwrap())
        .args(["--exact", BENCH, "--ignored", "--nocapture"])
        .env(BENCH_CHILD, work.path())
        .env("XDG_DATA_HOME", work.path().join("data"))
        .status()
        .unwrap();
    assert!(
        status.success(),
        "the measurement failed in its child process"
    );
}
