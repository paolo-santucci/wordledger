//! NFR-01 (M6): the 500-job invoice batch preview, through the backend the graphical interface uses, over a synthetic
//! medium dataset (500 clients, 10 000 jobs). The M4 run over the 100k-job
//! fixture and also measures the payment preview (`nfr01_m4`); this one keeps the
//! invoice preview on its own and pins what it returns.
//!
//! Run it in release mode and record what it prints:
//! `cargo test -p wl-backend-local --release --locked --test nfr01_m6_batch -- --ignored --nocapture`
//!
//! In a debug build the previews are measured and printed, and the budget is
//! not asserted. The data directory is redirected through `XDG_DATA_HOME` by
//! running the test again in a child process, so it runs on Linux only.

use std::{
    collections::HashSet,
    env,
    path::Path,
    process::Command,
    time::{Duration, Instant},
};

use wl_backend_api::{
    BatchSelection, BillableJob, BillableQuery, BuildInfo, FinanceBackend, FixtureAdmin,
    FixtureSize, InvoiceBatchRequest, JobId, MAX_PAGE_SIZE, PageRequest,
};
use wl_backend_local::{DiagnosticsBackend, GuiBackend};

const TEST: &str = "nfr_01_batch_preview_500";
const CHILD: &str = "WL_NFR01_M6_CHILD";
const PROFILE: &str = "nfr01-m6";
const SEED: u64 = 20_261_216;
const BATCH: usize = 500;
const RUNS: usize = 20;
const BUDGET: Duration = Duration::from_secs(2);
/// FNV-1a over the debug text of the invoice preview, measured on this seed.
/// A change of an amount, a group or an exclusion changes it.
const INVOICE_PREVIEW_ORACLE: u64 = 0x8507_b9b5_85f0_7ac1;

fn digest(text: &str) -> u64 {
    text.bytes().fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// The slowest of the sorted samples at the 95th percentile, nearest rank.
fn p95(samples: &mut [Duration]) -> Duration {
    samples.sort_unstable();
    samples[(samples.len() * 95).div_ceil(100) - 1]
}

fn billable(gui: &GuiBackend) -> Vec<BillableJob> {
    let mut request = PageRequest {
        limit: Some(MAX_PAGE_SIZE),
        cursor: None,
    };
    let mut jobs = Vec::new();
    loop {
        let page = gui
            .billable_jobs(&BillableQuery::default(), &request)
            .unwrap();
        jobs.extend(page.rows);
        request.cursor = page.next;
        if request.cursor.is_none() || jobs.len() >= 4 * BATCH {
            return jobs;
        }
    }
}

/// 500 eligible jobs, one per client and currency first, so the preview makes
/// as many drafts as it can.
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
    assert_eq!(chosen.len(), BATCH, "eligible jobs in the dataset");
    chosen
}

fn measure(work: &Path) {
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
    DiagnosticsBackend::open(PROFILE, build)
        .unwrap()
        .seed(FixtureSize::Medium, SEED)
        .unwrap();
    println!(
        "dataset: medium, seed {SEED}, seeded in {:.1?}",
        started.elapsed()
    );
    let gui = GuiBackend::open_profile(PROFILE).unwrap();

    let request = InvoiceBatchRequest {
        selection: BatchSelection {
            jobs: batch_jobs(&billable(&gui)),
            ..BatchSelection::default()
        },
        components: Vec::new(),
    };
    let first = gui.preview_invoice_batch(&request).unwrap();
    let grouped: usize = first.groups.iter().map(|group| group.jobs.len()).sum();
    assert_eq!(grouped, BATCH, "excluded: {}", first.excluded.len());
    let oracle = digest(&format!("{first:?}"));
    println!(
        "invoice preview: {} drafts, digest {oracle:#018x}",
        first.groups.len()
    );
    let mut times = Vec::with_capacity(RUNS);
    for _ in 0..RUNS {
        let started = Instant::now();
        let again = gui.preview_invoice_batch(&request).unwrap();
        times.push(started.elapsed());
        assert_eq!(digest(&format!("{again:?}")), oracle, "the preview changed");
    }
    let invoices = p95(&mut times);
    println!(
        "batch preview, 500 jobs to invoice: runs={RUNS} p95={invoices:.2?} budget={BUDGET:?}"
    );

    if cfg!(debug_assertions) {
        println!("debug build: the budget is asserted in release mode only");
        return;
    }
    assert_eq!(oracle, INVOICE_PREVIEW_ORACLE, "invoice preview oracle");
    assert!(invoices < BUDGET, "invoice batch preview p95 {invoices:?}");
}

#[test]
#[ignore = "synthetic dataset: run explicitly, in release mode"]
fn nfr_01_batch_preview_500() {
    // Compiled everywhere, so that the traceability check finds it on Windows.
    if !cfg!(target_os = "linux") {
        panic!("NFR-01 is measured on Linux only");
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
