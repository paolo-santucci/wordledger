//! NFR-M6-03: a 100k-row dry run is bounded in time and memory.
//!
//! Run in the release profile to record the figure:
//! cargo test --release --locked -p wl-migration --test dry_run_scale -- --nocapture

use std::time::{Duration, Instant};

use wl_backend_api::{CancelToken, SourceFile, TableDisposition};
use wl_migration::dry_run::dry_run;
use wl_migration::mapping::Mapping;

const ROWS: usize = 100_000;
const BUDGET: Duration = Duration::from_secs(60);
/// Generous ceiling for a ~10 MB file held several times over; a regression to
/// whole-file duplication per stage would exceed it.
const PEAK_RSS_KIB: u64 = 512 * 1024;

fn synthetic_csv() -> Vec<u8> {
    let mut text = String::from("ID;NAME;TOTAL;CREATED;STATUS\r\n");
    for n in 1..=ROWS {
        text.push_str(&format!(
            "C-{n:06};Cliente sintetico {n};{n},50;01/01/2020;A\r\n"
        ));
    }
    text.into_bytes()
}

fn peak_rss_kib() -> Option<u64> {
    let status = std::fs::read_to_string("/proc/self/status").ok()?;
    let line = status.lines().find(|l| l.starts_with("VmHWM:"))?;
    line.split_whitespace().nth(1)?.parse().ok()
}

#[test]
fn fr_mig_02_dry_run_100k_rows_within_budget() {
    let mapping = Mapping::from_json(
        r#"{"version":1,"tables":[{"source":"CCLIENT","target":"client","key":["ID"],
        "columns":[{"source":"ID","target":"source_id","type":"text"},
                   {"source":"TOTAL","target":"total","type":"decimal"}]}]}"#,
    )
    .unwrap();
    let files = [SourceFile {
        name: "CCLIENT.csv".to_owned(),
        bytes: synthetic_csv(),
    }];
    let started = Instant::now();
    let run = dry_run(&files, &mapping, None, &CancelToken::default()).unwrap();
    let elapsed = started.elapsed();
    let peak = peak_rss_kib();
    println!(
        "dry run of {ROWS} rows: {elapsed:?}, peak RSS {peak:?} KiB, input {} bytes",
        files[0].bytes.len()
    );
    assert_eq!(run.report.tables[0].disposition, TableDisposition::Mapped);
    assert_eq!(run.report.tables[0].rows, ROWS as u64);
    assert!(run.report.problems.is_empty());
    assert!(elapsed <= BUDGET, "{elapsed:?}");
    if let Some(peak) = peak {
        assert!(peak <= PEAK_RSS_KIB, "peak RSS {peak} KiB");
    }
}

#[test]
fn fr_mig_02_dry_run_problem_list_is_bounded() {
    let mapping = Mapping::from_json(
        r#"{"version":1,"tables":[{"source":"CCLIENT","target":"client","key":["ID"],
        "columns":[{"source":"ID","target":"source_id","type":"text"}]}]}"#,
    )
    .unwrap();
    let mut text = String::from("ID\r\n");
    for _ in 0..20_000 {
        text.push_str("NULL\r\n");
    }
    let files = [SourceFile {
        name: "CCLIENT.csv".to_owned(),
        bytes: text.into_bytes(),
    }];
    let run = dry_run(&files, &mapping, None, &CancelToken::default()).unwrap();
    assert_eq!(
        run.report.problems.len(),
        wl_migration::report::MAX_PROBLEMS
    );
    assert_eq!(run.report.problems[0].row, 1);
}
