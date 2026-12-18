//! Native performance harness (NFR-M6-01, FR-104; test row MC-02).
//!
//! It seeds the synthetic 100k-job dataset of the fixtures crate in a private
//! data directory, reads it through the local backend the window uses, draws
//! the shared grid over the rows it got and writes one JSON file with the
//! times: first page, sort, filter, selection to detail, scroll frames, the
//! longest frame and the idle cost.
//!
//! * `mc_02_perf_json_shape` runs the smoke profile (the small dataset) in
//!   every test run, to keep the harness compiling and the JSON shape stable.
//! * `mc_02_perf_100k_native` is ignored. The native-perf job runs it in release
//!   mode with `WL_PERF_JSON` naming the file; thresholds are asserted only when
//!   `WL_PERF_ENFORCE=1`.
//!
//! The figures are headless: egui lays out and tessellates on the CPU, with no
//! GPU, no compositor and no display. A run here, in a container or under Wine
//! is not a native result; the requirement stays PARTIAL until the job ran.
//! The backend reads are timed on the calling thread, where the window runs
//! them on its executor, so `max_ui_block_ms` is the longest frame, not the
//! longest read.
//!
//! The data directory comes from `XDG_DATA_HOME`, so the measurement runs in a
//! child process of the test binary (no `set_var`) and on Linux only.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};
use std::{env, fs, thread};

use eframe::egui;
use wl_backend_api::{
    BuildInfo, ColumnId, FixtureAdmin, FixtureSize, JobId, JobQuery, JobRow, JobSortKey, Language,
    Page, PageRequest, WorkBackend, WorkStatus,
};
use wl_backend_local::{DiagnosticsBackend, GuiBackend};

use crate::i18n::catalog;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::model::{ColumnSpec, GridModel};
use crate::widgets::grid::view::{self, Cell, ColumnInfo, GridRows, GridSpec};

/// The thresholds of NFR-M6-01 and NFR-M6-07 for the 100k-row dataset.
const FIRST_PAGE_BUDGET_MS: f64 = 500.0;
const SORT_BUDGET_MS: f64 = 300.0;
const FILTER_BUDGET_MS: f64 = 500.0;
const SELECTION_BUDGET_MS: f64 = 150.0;
const MIN_FRAME_P50_FPS: f64 = 50.0;
const MAX_UI_BLOCK_BUDGET_MS: f64 = 150.0;
const MAX_IDLE_CPU_PCT: f64 = 2.0;

const SEED: u64 = 20_261_217;
const CHILD: &str = "WL_PERF_M6_CHILD";
const DESTINATION: &str = "WL_PERF_M6_OUT";
const JSON_PATH: &str = "WL_PERF_JSON";
const ENFORCE: &str = "WL_PERF_ENFORCE";
const SMOKE_TEST: &str = "perf_m6::mc_02_perf_json_shape";
const FULL_TEST: &str = "perf_m6::mc_02_perf_100k_native";
/// The longest wait for an animation and the tooltip delay to end before the
/// idle window. A wait counted in frames ends too soon when a frame is short.
const SETTLE_LIMIT: Duration = Duration::from_secs(3);
const WINDOW: egui::Vec2 = egui::vec2(1440.0, 900.0);

/// One run of the harness: which dataset, how many runs per operation.
struct Profile {
    /// The development profile (data directory) the dataset is seeded in.
    name: &'static str,
    size: FixtureSize,
    size_name: &'static str,
    runs: usize,
    scroll_frames: usize,
    idle_window: Duration,
    /// Whether `WL_PERF_ENFORCE=1` applies: the thresholds are those of 100k rows.
    enforceable: bool,
}

const SMOKE: Profile = Profile {
    name: "perf-m6-smoke",
    size: FixtureSize::Small,
    size_name: "small",
    runs: 3,
    scroll_frames: 30,
    idle_window: Duration::from_millis(300),
    enforceable: false,
};

const FULL: Profile = Profile {
    name: "perf-m6",
    size: FixtureSize::Large,
    size_name: "large",
    runs: 20,
    scroll_frames: 120,
    idle_window: Duration::from_secs(3),
    enforceable: true,
};

/// What one run measured. Times are milliseconds; the four operation times are
/// the 95th percentile (nearest rank) over the runs.
#[derive(Debug, Clone)]
struct Measured {
    first_page_ms: f64,
    sort_ms: f64,
    filter_ms: f64,
    selection_ms: f64,
    frame_p50_fps: f64,
    max_ui_block_ms: f64,
    idle_cpu_pct: f64,
    rows: u64,
    runs: usize,
    size: &'static str,
    git_sha: String,
    profile: &'static str,
    hardware: String,
}

impl Measured {
    fn numbers(&self) -> [(&'static str, f64); 7] {
        [
            ("first_page_ms", self.first_page_ms),
            ("sort_ms", self.sort_ms),
            ("filter_ms", self.filter_ms),
            ("selection_ms", self.selection_ms),
            ("frame_p50_fps", self.frame_p50_fps),
            ("max_ui_block_ms", self.max_ui_block_ms),
            ("idle_cpu_pct", self.idle_cpu_pct),
        ]
    }

    fn to_json(&self) -> String {
        let mut fields: Vec<(&str, String)> = self
            .numbers()
            .into_iter()
            .map(|(key, value)| (key, format!("{value:.3}")))
            .collect();
        fields.extend([
            ("rows", self.rows.to_string()),
            ("runs", self.runs.to_string()),
            ("size", json_string(self.size)),
            ("git_sha", json_string(&self.git_sha)),
            ("profile", json_string(self.profile)),
            ("hardware", json_string(&self.hardware)),
            (
                "renderer",
                json_string("headless egui, CPU layout and tessellation"),
            ),
        ]);
        let lines: Vec<String> = fields
            .iter()
            .map(|(key, value)| format!("  \"{key}\": {value}"))
            .collect();
        format!("{{\n{}\n}}\n", lines.join(",\n"))
    }

    /// Every figure over its threshold, as a line each.
    fn breaches(&self) -> Vec<String> {
        let over = |name: &str, value: f64, budget: f64| {
            (value > budget).then(|| format!("{name} {value:.3} is over {budget}"))
        };
        let under = |name: &str, value: f64, floor: f64| {
            (value < floor).then(|| format!("{name} {value:.3} is under {floor}"))
        };
        [
            over("first_page_ms", self.first_page_ms, FIRST_PAGE_BUDGET_MS),
            over("sort_ms", self.sort_ms, SORT_BUDGET_MS),
            over("filter_ms", self.filter_ms, FILTER_BUDGET_MS),
            over("selection_ms", self.selection_ms, SELECTION_BUDGET_MS),
            under("frame_p50_fps", self.frame_p50_fps, MIN_FRAME_P50_FPS),
            over(
                "max_ui_block_ms",
                self.max_ui_block_ms,
                MAX_UI_BLOCK_BUDGET_MS,
            ),
            over("idle_cpu_pct", self.idle_cpu_pct, MAX_IDLE_CPU_PCT),
        ]
        .into_iter()
        .flatten()
        .collect()
    }

    fn all_finite(&self) -> bool {
        self.numbers().iter().all(|(_, value)| value.is_finite())
    }
}

fn enforcing(value: Option<&str>) -> bool {
    value == Some("1")
}

/// A JSON string literal. Shared with the AccessKit dump.
pub(crate) fn json_string(text: &str) -> String {
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for c in text.chars() {
        match c {
            '"' => quoted.push_str("\\\""),
            '\\' => quoted.push_str("\\\\"),
            '\n' => quoted.push_str("\\n"),
            '\r' => quoted.push_str("\\r"),
            '\t' => quoted.push_str("\\t"),
            c if u32::from(c) < 0x20 => {
                quoted.push('\\');
                quoted.push('u');
                quoted.push_str(&format!("{:04x}", u32::from(c)));
            }
            c => quoted.push(c),
        }
    }
    quoted.push('"');
    quoted
}

// --- the shared grid over the rows of the local backend ----------------------

type JobGrid = GridModel<JobQuery, JobId>;

const COLUMNS: [(&str, JobSortKey, bool); 4] = [
    ("code", JobSortKey::Code, false),
    ("name", JobSortKey::Name, false),
    ("status", JobSortKey::Status, false),
    ("total", JobSortKey::Amount, true),
];

fn column(id: &str) -> ColumnId {
    ColumnId::new(id).unwrap_or_else(|| unreachable!("{id} is a column identifier"))
}

fn new_model() -> JobGrid {
    let specs = COLUMNS
        .iter()
        .map(|(id, key, _)| ColumnSpec {
            def: ColumnDef {
                id: column(id),
                min_width: 72,
                default_width: 140,
            },
            sort: Some(*key),
        })
        .collect();
    GridModel::new(specs, JobQuery::default())
        .unwrap_or_else(|_| unreachable!("the columns are a valid catalogue"))
}

fn infos() -> Vec<ColumnInfo> {
    COLUMNS
        .iter()
        .map(|(id, _, numeric)| ColumnInfo {
            id: column(id),
            title: (*id).to_owned(),
            numeric: *numeric,
        })
        .collect()
}

#[derive(Default)]
struct Loaded(Vec<JobRow>);

impl GridRows<JobId> for Loaded {
    fn len(&self) -> usize {
        self.0.len()
    }

    fn id(&self, index: usize) -> JobId {
        self.0[index].id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        let job = &self.0[index];
        Cell::text(match column.as_str() {
            "code" => job.code.clone(),
            "name" => job.name.clone(),
            "status" => job.status.code.clone(),
            "total" => format!("{} {}", job.total.amount, job.total.currency),
            _ => String::new(),
        })
    }
}

/// A headless window around the grid, timing each frame it draws.
struct Bench {
    ctx: egui::Context,
    model: JobGrid,
    infos: Vec<ColumnInfo>,
    rows: Loaded,
    has_more: bool,
    started: Instant,
    /// What the last frame asked: when to draw again.
    repaint: Duration,
    /// Milliseconds of every frame drawn since the last `take_frames`.
    frames: Vec<f64>,
}

impl Bench {
    fn new() -> Self {
        Self {
            ctx: egui::Context::default(),
            model: new_model(),
            infos: infos(),
            rows: Loaded::default(),
            has_more: false,
            started: Instant::now(),
            repaint: Duration::MAX,
            frames: Vec::new(),
        }
    }

    /// A page arrived: the model learns the counts and the grid draws it.
    fn load(&mut self, page: Page<JobRow>) -> f64 {
        self.model.loaded(page.rows.len(), page.total);
        self.has_more = page.next.is_some();
        self.rows = Loaded(page.rows);
        self.frame(Vec::new())
    }

    /// Lays out and tessellates one frame; returns its milliseconds.
    fn frame(&mut self, events: Vec<egui::Event>) -> f64 {
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, WINDOW)),
            time: Some(self.started.elapsed().as_secs_f64()),
            events,
            ..Default::default()
        };
        let (model, rows, infos, more) = (&mut self.model, &self.rows, &self.infos, self.has_more);
        let began = Instant::now();
        let mut output = self.ctx.run(input, |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                let spec = GridSpec {
                    id_salt: "perf",
                    columns: infos,
                    has_more: more,
                    loading: false,
                    date: None,
                    bulk: &[],
                    texts: catalog(Language::En),
                };
                let _ = view::show(ui, model, rows, &spec);
            });
        });
        let shapes = std::mem::take(&mut output.shapes);
        let _ = self.ctx.tessellate(shapes, output.pixels_per_point);
        let milliseconds = began.elapsed().as_secs_f64() * 1000.0;
        self.repaint = output
            .viewport_output
            .get(&egui::ViewportId::ROOT)
            .map_or(Duration::MAX, |root| root.repaint_delay);
        self.frames.push(milliseconds);
        milliseconds
    }

    fn take_frames(&mut self) -> Vec<f64> {
        std::mem::take(&mut self.frames)
    }

    /// Wheel frames down and up the loaded page, the pointer over the grid.
    fn scroll(&mut self, frames: usize) -> Vec<f64> {
        let wheel = |down: bool| egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, if down { -4.0 } else { 4.0 }),
            modifiers: egui::Modifiers::NONE,
        };
        let over = egui::pos2(WINDOW.x / 2.0, WINDOW.y / 2.0);
        self.frame(vec![egui::Event::PointerMoved(over)]);
        let mut times = Vec::with_capacity(frames);
        for step in 0..frames {
            times.push(self.frame(vec![wheel(step < frames / 2)]));
        }
        times
    }

    /// Draws until the last frame no longer asks for another one soon (the
    /// scroll animation has ended); a grid that never stops asking is then
    /// measured as it is: busy.
    fn settle(&mut self) {
        let began = Instant::now();
        while began.elapsed() < SETTLE_LIMIT {
            if self.repaint >= Duration::from_secs(1) {
                return;
            }
            thread::sleep(
                self.repaint
                    .clamp(Duration::from_millis(1), Duration::from_millis(20)),
            );
            self.frame(Vec::new());
        }
    }

    /// The share of the wall clock that frames take while nothing happens, as
    /// the window draws: again only when the last frame asked for it.
    fn idle_cpu_pct(&mut self, window: Duration) -> f64 {
        self.settle();
        let (began, mut busy) = (Instant::now(), 0.0);
        while began.elapsed() < window {
            let left = window.saturating_sub(began.elapsed());
            thread::sleep(self.repaint.min(left));
            if began.elapsed() < window {
                busy += self.frame(Vec::new());
            }
        }
        busy / (window.as_secs_f64() * 1000.0) * 100.0
    }
}

fn percentile(samples: &[f64], percent: usize) -> f64 {
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let rank = (sorted.len() * percent).div_ceil(100).max(1);
    sorted[rank.min(sorted.len()) - 1]
}

fn milliseconds(since: Instant) -> f64 {
    since.elapsed().as_secs_f64() * 1000.0
}

fn failed(error: impl std::fmt::Debug) -> String {
    format!("{error:?}")
}

// --- the measurement --------------------------------------------------------

fn measure(profile: &Profile) -> Result<Measured, String> {
    let git_sha = git_sha();
    let build = BuildInfo {
        git_sha: git_sha.clone(),
        toolchain: "unrecorded".to_owned(),
        profile: build_profile().to_owned(),
    };
    let seeded = DiagnosticsBackend::open(profile.name, build)
        .map_err(failed)?
        .seed(profile.size, SEED)
        .map_err(failed)?;
    let gui = GuiBackend::open_profile(profile.name).map_err(failed)?;
    let first = PageRequest::default();
    let list = |query: &JobQuery| gui.list_jobs(query, &first).map_err(failed);

    let mut bench = Bench::new();
    let mut first_page = Vec::new();
    for _ in 0..profile.runs {
        bench = Bench::new();
        let began = Instant::now();
        let page = list(&JobQuery::default())?;
        bench.load(page);
        first_page.push(milliseconds(began));
    }
    bench.take_frames();

    let mut sort = Vec::new();
    for run in 0..profile.runs {
        let (id, _, _) = COLUMNS[run % COLUMNS.len()];
        let began = Instant::now();
        let query = bench.model.toggle_sort(&column(id)).map_err(failed)?;
        let page = list(&query)?;
        bench.load(page);
        sort.push(milliseconds(began));
    }

    let mut filter = Vec::new();
    for _ in 0..profile.runs {
        let began = Instant::now();
        let narrowed = bench
            .model
            .edit_filters(|q| q.status = Some(WorkStatus::Open));
        let query = narrowed.ok_or("the status filter did not change the query")?;
        let page = list(&query)?;
        bench.load(page);
        filter.push(milliseconds(began));
        let cleared = bench.model.edit_filters(|q| q.status = None);
        let query = cleared.ok_or("clearing the status filter did not change the query")?;
        let page = list(&query)?;
        bench.load(page);
    }

    let mut selection = Vec::new();
    for run in 0..profile.runs {
        let held = bench.rows.0.len();
        if held == 0 {
            return Err("the first page is empty".to_owned());
        }
        let id = bench.rows.0[run % held].id;
        let began = Instant::now();
        let _ = bench.model.selection_mut().select(id);
        gui.job(id).map_err(failed)?;
        bench.frame(Vec::new());
        selection.push(milliseconds(began));
        bench.model.selection_mut().clear();
    }

    let scroll = bench.scroll(profile.scroll_frames);
    let longest = bench.take_frames().into_iter().fold(0.0, f64::max);
    let idle_cpu_pct = bench.idle_cpu_pct(profile.idle_window);
    let p50 = percentile(&scroll, 50).max(f64::EPSILON);
    let measured = Measured {
        first_page_ms: percentile(&first_page, 95),
        sort_ms: percentile(&sort, 95),
        filter_ms: percentile(&filter, 95),
        selection_ms: percentile(&selection, 95),
        frame_p50_fps: 1000.0 / p50,
        max_ui_block_ms: longest,
        idle_cpu_pct,
        rows: seeded.counts.job,
        runs: profile.runs,
        size: profile.size_name,
        git_sha,
        profile: build_profile(),
        hardware: hardware(),
    };
    if !measured.all_finite() {
        return Err(format!("a figure is not finite: {measured:?}"));
    }
    Ok(measured)
}

fn build_profile() -> &'static str {
    if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    }
}

fn git_sha() -> String {
    if let Ok(sha) = env::var("GITHUB_SHA")
        && !sha.is_empty()
    {
        return sha;
    }
    let output = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .output();
    output
        .ok()
        .filter(|output| output.status.success())
        .map(|output| String::from_utf8_lossy(&output.stdout).trim().to_owned())
        .filter(|sha| !sha.is_empty())
        .unwrap_or_else(|| "unknown".to_owned())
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

fn hardware() -> String {
    format!(
        "{}, {} CPUs available, memory {}, {} on {}",
        system_value("/proc/cpuinfo", "model name"),
        thread::available_parallelism().map_or(1, |count| count.get()),
        system_value("/proc/meminfo", "MemTotal"),
        env::consts::ARCH,
        system_value("/etc/os-release", "PRETTY_NAME"),
    )
}

// --- the child process -------------------------------------------------------

/// Runs the measurement of `profile` in a child process of this binary with a
/// data directory of its own, and returns the JSON it wrote. Inside the child
/// it measures, writes the file, enforces the thresholds when asked and
/// returns `None`; so does a platform where the data directory cannot be moved.
/// `test` is the exact name of the calling test; a wrong name runs no test in
/// the child, writes no file, and fails here.
fn isolated(
    profile: &Profile,
    test: &str,
    ignored: bool,
    destination: Option<PathBuf>,
) -> Option<String> {
    if let Some(out) = env::var_os(DESTINATION) {
        measure_into(profile, Path::new(&out));
        return None;
    }
    // Windows cannot move its data directory through the environment, so only
    // the full run writes there, and only on a CI runner, which is discarded.
    let discarded_runner = ignored && cfg!(windows) && env::var_os("CI").is_some();
    if !cfg!(target_os = "linux") && !discarded_runner {
        eprintln!("the performance harness moves its data directory on Linux only");
        return None;
    }
    let work = env::temp_dir().join(format!(
        "wl-perf-m6-{}-{}",
        std::process::id(),
        profile.name
    ));
    let destination = destination.unwrap_or_else(|| work.join("perf_m6_output"));
    let _ = fs::remove_dir_all(&work);
    fs::create_dir_all(&work).expect("a work directory");
    let mut child = Command::new(env::current_exe().expect("the test binary"));
    child.args(["--exact", test, "--nocapture"]);
    if ignored {
        child.arg("--ignored");
    }
    let status = child
        .env(CHILD, &work)
        .env(DESTINATION, &destination)
        .env("XDG_DATA_HOME", work.join("data"))
        .status()
        .expect("the child process starts");
    let json = fs::read_to_string(&destination);
    let _ = fs::remove_dir_all(&work);
    assert!(
        status.success(),
        "the measurement failed in its child process"
    );
    Some(json.unwrap_or_else(|error| panic!("the child wrote no JSON: {error}")))
}

fn measure_into(profile: &Profile, destination: &Path) {
    let measured =
        measure(profile).unwrap_or_else(|error| panic!("the measurement failed: {error}"));
    if let Some(parent) = destination.parent() {
        fs::create_dir_all(parent).expect("the output directory");
    }
    fs::write(destination, measured.to_json()).expect("the JSON file");
    println!("{}", measured.to_json());
    let wanted = enforcing(env::var(ENFORCE).ok().as_deref());
    if profile.enforceable && wanted {
        let breaches = measured.breaches();
        assert!(
            breaches.is_empty(),
            "thresholds missed:\n{}",
            breaches.join("\n")
        );
    }
}

// --- the shape of the file ---------------------------------------------------

const NUMBER_KEYS: [&str; 8] = [
    "first_page_ms",
    "sort_ms",
    "filter_ms",
    "selection_ms",
    "frame_p50_fps",
    "max_ui_block_ms",
    "idle_cpu_pct",
    "rows",
];

fn value_after<'a>(json: &'a str, key: &str) -> Option<&'a str> {
    let marker = format!("\"{key}\": ");
    let rest = &json[json.find(&marker)? + marker.len()..];
    let end = rest.find([',', '\n', '}']).unwrap_or(rest.len());
    Some(rest[..end].trim())
}

fn check_shape(json: &str) -> Result<(), String> {
    for key in NUMBER_KEYS {
        let text = value_after(json, key).ok_or(format!("no {key}"))?;
        let number: f64 = text
            .parse()
            .map_err(|_| format!("{key} is not a number: {text}"))?;
        if !number.is_finite() {
            return Err(format!("{key} is not finite"));
        }
    }
    let text = |key: &str| value_after(json, key).map(|value| value.trim_matches('"'));
    if text("git_sha").is_none_or(str::is_empty) {
        return Err("no git_sha".to_owned());
    }
    if !matches!(text("profile"), Some("debug" | "release")) {
        return Err("profile is neither debug nor release".to_owned());
    }
    Ok(())
}

#[test]
fn mc_02_perf_json_shape() {
    let Some(json) = isolated(&SMOKE, SMOKE_TEST, false, None) else {
        return;
    };
    check_shape(&json).unwrap_or_else(|problem| panic!("{problem}: {json}"));
    let rows: f64 = value_after(&json, "rows")
        .and_then(|rows| rows.parse().ok())
        .unwrap_or(0.0);
    assert!(rows > 0.0, "the dataset has jobs: {json}");
    assert_eq!(
        value_after(&json, "profile"),
        Some(json_string(build_profile()).as_str())
    );
}

#[test]
#[ignore = "100k-job dataset: run in release mode by the native-perf job with WL_PERF_JSON set"]
fn mc_02_perf_100k_native() {
    let destination = env::var_os(JSON_PATH).expect("WL_PERF_JSON names the file to write");
    let Some(json) = isolated(&FULL, FULL_TEST, true, Some(PathBuf::from(destination))) else {
        return;
    };
    check_shape(&json).unwrap_or_else(|problem| panic!("{problem}: {json}"));
}

#[test]
fn mc_02_thresholds_are_constants_asserted_only_on_request() {
    let within = Measured {
        first_page_ms: 499.0,
        sort_ms: 299.0,
        filter_ms: 499.0,
        selection_ms: 149.0,
        frame_p50_fps: 50.0,
        max_ui_block_ms: 150.0,
        idle_cpu_pct: 2.0,
        rows: 100_000,
        runs: 1,
        size: "large",
        git_sha: "abc".to_owned(),
        profile: "release",
        hardware: "test".to_owned(),
    };
    assert!(within.breaches().is_empty(), "{:?}", within.breaches());
    let over = Measured {
        first_page_ms: 501.0,
        sort_ms: 301.0,
        filter_ms: 501.0,
        selection_ms: 151.0,
        frame_p50_fps: 49.0,
        max_ui_block_ms: 151.0,
        idle_cpu_pct: 2.1,
        ..within
    };
    assert_eq!(over.breaches().len(), 7);
    assert!(enforcing(Some("1")));
    for off in [None, Some(""), Some("0"), Some("true")] {
        assert!(!enforcing(off), "{off:?}");
    }
}

#[test]
fn mc_02_json_text_is_escaped_and_numbers_are_checked() {
    assert_eq!(json_string("a\"b\\c\nd"), "\"a\\\"b\\\\c\\nd\"");
    let control = json_string("\u{1}");
    assert_eq!(control, format!("\"\\{}0001\"", 'u'));
    let good = "{\n  \"first_page_ms\": 1.000,\n  \"sort_ms\": 1.0,\n  \"filter_ms\": 1.0,\n  \"selection_ms\": 1.0,\n  \"frame_p50_fps\": 60.0,\n  \"max_ui_block_ms\": 2.0,\n  \"idle_cpu_pct\": 0.1,\n  \"rows\": 200,\n  \"git_sha\": \"abc\",\n  \"profile\": \"debug\"\n}\n";
    assert_eq!(check_shape(good), Ok(()));
    assert!(check_shape(&good.replace("0.1,", "NaN,")).is_err());
    assert!(check_shape(&good.replace("\"sort_ms\"", "\"sorted\"")).is_err());
    assert!(check_shape(&good.replace("\"debug\"", "\"fast\"")).is_err());
}
