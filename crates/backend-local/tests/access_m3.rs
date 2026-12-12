//! AUTH-T02 to T06 with real processes: the command line holding the guard,
//! killed holders and policy writers, revocation under load, the read-only
//! connection, and refusals that leave the file system as it was.
//!
//! Not run here (OQ-40): the large export and file-operation cases of AUTH-T06
//! and the Windows and Flatpak repetition of AUTH-T04. The MCP session cases of
//! AUTH-T06 are in `apps/mcp/tests/stdio_protocol.rs`.

#[path = "support/profile.rs"]
mod profile;

use std::{
    env,
    fs::{self, File},
    io::Write as _,
    path::{Path, PathBuf},
    process::{Child, Command, Output, Stdio},
    sync::{
        OnceLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use profile::{Profile, isolated};
use wl_application::{
    AuditAction, AuditEntry, BusinessStore, BusinessTx, ProfileCatalog, StoredDemo,
};
use wl_backend_api::{
    AccessMode, BackendError, ClientId, ClientQuery, CrmBackend, DatasetAdmin, ExternalInterface,
    ItemPricing, JobQuery, NewClient, NewQuote, PageRequest, PartyKind, PolicyAdmin, PolicyRecord,
    PricingMode, QuoteBackend, QuoteDecision, QuoteItemInput, QuoteView, RateChoice, Result,
    UserConfirmed, WorkBackend,
};
use wl_backend_local::GuiBackend;
use wl_domain::{Clock, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};
use wl_platform::{DEVELOPMENT_PROFILE_ENV, SystemClock, development_profile_dir};

const WRITER_ROOT: &str = "WL_ACCESS_POLICY_WRITER";
const CLI: ExternalInterface = ExternalInterface::Cli;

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
        let lock = fs::File::create(profile.join("m3-cli.lock")).unwrap();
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
        let next = name("m3-cli-next");
        let linked = name("m3-cli");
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

fn status(output: &Output) -> i32 {
    output.status.code().expect("an exit status")
}

/// The active business database of the profile at `root`.
fn database(root: &Path) -> PathBuf {
    let active = SqliteProfileCatalog::new(root).active().unwrap();
    active.expect("an active dataset").location.database()
}

/// What the `sqlite3` tool prints for `input` run against `database`.
fn sqlite(database: &Path, input: &str) -> String {
    let output = Command::new("sqlite3")
        .args(["-bail", "-cmd", ".timeout 3000"])
        .arg(database)
        .arg(input)
        .output()
        .expect("sqlite3 is missing");
    assert!(output.status.success(), "sqlite3: {output:?}");
    String::from_utf8(output.stdout)
        .unwrap()
        .trim_end()
        .to_owned()
}

/// A `sqlite3` session that keeps the locks its script took until it is dropped.
struct Held(Child);

impl Held {
    fn new(database: &Path, script: &str) -> Self {
        let scratch = tempfile::tempdir().unwrap();
        let ready = scratch.path().join("ready");
        let mut child = Command::new("sqlite3")
            .arg("-bail")
            .arg(database)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .spawn()
            .expect("sqlite3 is missing");
        let input = child.stdin.as_mut().unwrap();
        writeln!(
            input,
            ".timeout 3000\n{script}\n.shell touch '{}'",
            ready.display()
        )
        .unwrap();
        input.flush().unwrap();
        wait_for(|| ready.exists());
        Self(child)
    }

    /// Takes the write lock of the business database.
    fn writer(database: &Path) -> Self {
        Self::new(database, "BEGIN IMMEDIATE;")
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
    let deadline = Instant::now() + Duration::from_secs(10);
    while !reached() {
        assert!(Instant::now() < deadline, "timed out");
        thread::sleep(Duration::from_millis(5));
    }
}

/// A request file outside the profile.
struct Input {
    _directory: tempfile::TempDir,
    path: String,
}

impl Input {
    fn new(json: &str) -> Self {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("input.json");
        fs::write(&path, json).unwrap();
        Self {
            path: path.to_str().unwrap().to_owned(),
            _directory: directory,
        }
    }
}

fn client(gui: &GuiBackend) -> ClientId {
    let request = NewClient {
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
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&request, None).unwrap().id
}

fn accepted_quote(gui: &GuiBackend, items: usize) -> QuoteView {
    let item = QuoteItemInput {
        id: None,
        name: "Item".into(),
        service_group: None,
        service: None,
        pricing: Some(ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("12.50".into()),
        }),
        notes: None,
    };
    let request = NewQuote {
        client: client(gui),
        contact: None,
        title: "Synthetic quote".into(),
        currency: None,
        requested_on: None,
        answered_on: None,
        notes: None,
        items: vec![item; items],
    };
    let quote = gui.create_quote(&request, None).unwrap();
    gui.decide_quote(quote.id, quote.revision, QuoteDecision::Accept)
        .unwrap()
}

/// The CLI conversion of `quote` into a project.
fn conversion(quote: &QuoteView, input: &Input) -> Command {
    let id = quote.id.0.to_string();
    let revision = quote.revision.to_string();
    cli(&[
        "quotes",
        "convert",
        &id,
        "--expected-revision",
        &revision,
        "--input",
        &input.path,
    ])
}

fn project_target() -> Input {
    Input::new(r#"{"project":{}}"#)
}

fn job_request(client: ClientId) -> Input {
    let id = client.0;
    Input::new(&format!(
        r#"{{"client":"{id}","name":"Synthetic job","pricing":{{"mode":"flat","rate":{{"manual":"12.50"}}}}}}"#
    ))
}

fn jobs(profile: &Profile) -> usize {
    sqlite(&database(&profile.root), "SELECT count(*) FROM job;")
        .parse()
        .unwrap()
}

/// Committed audit rows as `actor:action`, oldest first.
fn audit(profile: &Profile) -> Vec<String> {
    let query = "SELECT actor || ':' || action FROM audit_event ORDER BY seq;";
    let rows = sqlite(&database(&profile.root), query);
    rows.lines().map(str::to_owned).collect()
}

fn restrict(profile: &Profile, mode: AccessMode, revision: i64) -> Result<PolicyRecord> {
    profile.gui.set_policy(CLI, mode, revision, false)
}

/// Waits until some process keeps the policy store's shared lock, which is what
/// an operation under way does.
fn wait_for_guard(root: &Path) {
    let mut held = 0;
    wait_for(|| {
        let probe = Command::new("sqlite3")
            .arg(root.join("access.sqlite"))
            .arg("BEGIN EXCLUSIVE; ROLLBACK;")
            .stderr(Stdio::null())
            .status()
            .unwrap();
        held = if probe.success() { 0 } else { held + 1 };
        // A pre-check holds the lock only for a moment.
        held == 4
    });
}

/// Restricts the CLI while `command` is inside the guard, stopped at the
/// business write lock. With `commits` the lock is released and the operation
/// commits; otherwise it times out and rolls back. Either way the restriction
/// is acknowledged only afterwards.
fn restrict_under_guard(profile: &Profile, mut command: Command, commits: bool) {
    profile.set_mode(CLI, AccessMode::ReadWrite);
    let revision = profile.gui.policy(CLI).unwrap().revision;
    let before = audit(profile);
    let jobs_before = jobs(profile);
    let lock = Held::writer(&database(&profile.root));
    let mut writer = command.spawn().unwrap();
    wait_for_guard(&profile.root);
    if !commits {
        // Both sides give up after three seconds; the writer must do so first.
        thread::sleep(Duration::from_millis(500));
    }

    let at_acknowledgement = thread::scope(|scope| {
        let (sender, receiver) = mpsc::channel();
        scope.spawn(move || {
            let result = restrict(profile, AccessMode::ReadOnly, revision);
            sender.send((result, audit(profile))).unwrap();
        });
        assert!(
            receiver.recv_timeout(Duration::from_millis(200)).is_err(),
            "acknowledged while an operation held the guard"
        );
        // A commit needs the business lock released now, a rollback only later.
        let mut lock = Some(lock);
        if commits {
            drop(lock.take());
        }
        let answer = receiver.recv_timeout(Duration::from_secs(8)).unwrap();
        drop(lock);
        answer
    });

    let (result, seen) = at_acknowledgement;
    assert_eq!(result.unwrap().mode, AccessMode::ReadOnly);
    wait_for(|| writer.try_wait().unwrap().is_some());
    let output = writer.wait_with_output().unwrap();
    assert_eq!(status(&output), if commits { 0 } else { 7 }, "{output:?}");
    assert_eq!(audit(profile), seen, "a commit after the acknowledgement");
    assert_eq!(seen[..before.len()], before[..]);
    if commits {
        assert!(
            seen[before.len()..]
                .iter()
                .all(|row| row.starts_with("cli:"))
        );
        assert!(jobs(profile) > jobs_before);
    } else {
        assert_eq!(seen, before);
        assert_eq!(jobs(profile), jobs_before);
    }
    let next = command.output().unwrap();
    assert_eq!(status(&next), 3, "{next:?}");
    assert_eq!(audit(profile), seen);
}

#[test]
fn restriction_waits_for_a_job_creation_to_commit_or_roll_back() {
    isolated(
        "restriction_waits_for_a_job_creation_to_commit_or_roll_back",
        |profile| {
            let input = job_request(client(&profile.gui));
            let create = || cli(&["jobs", "create", "--input", &input.path]);

            restrict_under_guard(profile, create(), true);
            assert_eq!(audit(profile).last().unwrap(), "cli:job.create");
            restrict_under_guard(profile, create(), false);
            assert_eq!(jobs(profile), 1);
        },
    );
}

#[test]
fn restriction_waits_for_a_200_item_conversion_to_commit_or_roll_back() {
    isolated(
        "restriction_waits_for_a_200_item_conversion_to_commit_or_roll_back",
        |profile| {
            let input = project_target();

            let quote = accepted_quote(&profile.gui, 200);
            restrict_under_guard(profile, conversion(&quote, &input), true);
            assert_eq!(jobs(profile), 200);
            let quote = accepted_quote(&profile.gui, 200);
            restrict_under_guard(profile, conversion(&quote, &input), false);
            assert_eq!(jobs(profile), 200);
        },
    );
}

/// AUTH-T03: the holder dies inside its write transaction.
#[test]
fn a_holder_killed_mid_conversion_leaves_no_partial_rows_or_codes() {
    isolated(
        "a_holder_killed_mid_conversion_leaves_no_partial_rows_or_codes",
        |profile| {
            profile.set_mode(CLI, AccessMode::ReadWrite);
            let input = project_target();
            let store = database(&profile.root);
            let mut quote = accepted_quote(&profile.gui, 200);
            let mut rolled_back = 0;

            for delay in 0..12 {
                let before = sqlite(&store, ".dump");
                let jobs_before = jobs(profile);
                let mut holder = conversion(&quote, &input).spawn().unwrap();
                wait_for(|| {
                    holder.try_wait().unwrap().is_some() || {
                        let probe = Command::new("sqlite3")
                            .arg(&store)
                            .arg("BEGIN IMMEDIATE; ROLLBACK;")
                            .stderr(Stdio::null())
                            .status()
                            .unwrap();
                        !probe.success()
                    }
                });
                thread::sleep(Duration::from_millis(delay));
                let _ = holder.kill();
                holder.wait().unwrap();

                if jobs(profile) == jobs_before {
                    assert_eq!(sqlite(&store, ".dump"), before, "delay {delay} ms");
                    rolled_back += 1;
                } else {
                    assert_eq!(jobs(profile), jobs_before + 200, "delay {delay} ms");
                    quote = accepted_quote(&profile.gui, 200);
                }
            }

            assert!(rolled_back > 0, "no kill landed inside a transaction");
            // The guard died with its holders, and no code was consumed.
            let output = conversion(&quote, &input).output().unwrap();
            assert_eq!(status(&output), 0, "{output:?}");
            let gaps = "SELECT count(*) - max(CAST(substr(code, instr(code, '-') + 1) AS INTEGER)) \
                        FROM code_allocation WHERE series = 'job';";
            assert_eq!(sqlite(&database(&profile.root), gaps), "0");
            let revision = profile.gui.policy(CLI).unwrap().revision;
            restrict(profile, AccessMode::Disabled, revision).unwrap();
        },
    );
}

/// Not a test of its own: the policy writer that the next tests kill.
#[test]
fn policy_writer_process() {
    let Some(path) = env::var_os(WRITER_ROOT).map(PathBuf::from) else {
        return;
    };
    let path = path.join("access.sqlite");
    let mut current = wl_authorization::read_policy(&path, CLI).unwrap();
    loop {
        let next = match current.mode {
            AccessMode::ReadWrite => AccessMode::ReadOnly,
            _ => AccessMode::ReadWrite,
        };
        fs::write(path.with_extension("writing"), []).unwrap();
        let now: UtcTimestamp = SystemClock.now();
        match wl_authorization::set_policy(&path, CLI, next, current.revision, true, now) {
            Ok(changed) => current = changed,
            Err(error) => assert_eq!(error, BackendError::Storage),
        }
    }
}

fn policy_writer(root: &Path) -> Child {
    let started = root.join("access.writing");
    let _ = fs::remove_file(&started);
    let child = Command::new(env::current_exe().unwrap())
        .args(["--exact", "policy_writer_process", "--nocapture"])
        .env(WRITER_ROOT, root)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    wait_for(|| started.exists());
    child
}

fn kill(mut child: Child) {
    child.kill().unwrap();
    assert!(!child.wait().unwrap().success());
}

/// The mode, revision and history length agree: each change is there or not.
/// A half-written store is refused until the next start of the owner's interface
/// rolls it back.
fn assert_policy_is_whole(profile: &Profile) -> PolicyRecord {
    if let Err(error) = profile.gui.policy(CLI) {
        assert_eq!(error, BackendError::AccessDenied);
        let name = env::var(DEVELOPMENT_PROFILE_ENV).unwrap();
        GuiBackend::open_profile(&name).unwrap();
    }
    let current = profile.gui.policy(CLI).unwrap();
    let store = profile.root.join("access.sqlite");
    let history = "FROM policy_history WHERE interface = 'cli'";
    let changes = sqlite(&store, &format!("SELECT count(*) {history};"));
    assert_eq!(changes, current.revision.to_string());
    if current.revision > 0 {
        let last = format!("SELECT new_mode {history} ORDER BY id DESC LIMIT 1;");
        let mode = "SELECT mode FROM policy WHERE interface = 'cli';";
        assert_eq!(sqlite(&store, &last), sqlite(&store, mode));
    }
    current
}

#[test]
fn a_killed_policy_writer_leaves_the_old_or_the_new_policy() {
    isolated(
        "a_killed_policy_writer_leaves_the_old_or_the_new_policy",
        |profile| {
            for delay in 0..20 {
                let writer = policy_writer(&profile.root);
                thread::sleep(Duration::from_millis(delay));
                kill(writer);
                assert_policy_is_whole(profile);
            }

            // Killed while waiting for a reader: the old policy stays.
            let old = assert_policy_is_whole(profile);
            let reader = Held::new(
                &profile.root.join("access.sqlite"),
                "BEGIN; SELECT count(*) FROM policy;",
            );
            let writer = policy_writer(&profile.root);
            thread::sleep(Duration::from_millis(200));
            kill(writer);
            drop(reader);
            assert_eq!(assert_policy_is_whole(profile), old);
        },
    );
}

#[test]
fn a_hot_journal_on_a_read_only_policy_store_denies() {
    isolated(
        "a_hot_journal_on_a_read_only_policy_store_denies",
        |profile| {
            profile.set_mode(CLI, AccessMode::ReadWrite);
            let store = profile.root.join("access.sqlite");
            let journal = profile.root.join("access.sqlite-journal");
            let committed = fs::read(&store).unwrap();
            // A one-page cache spills the open transaction into the store.
            let mut writer = Held::new(
                &store,
                "PRAGMA cache_size=1; BEGIN EXCLUSIVE; UPDATE policy SET revision = 99;
                 WITH RECURSIVE n(i) AS (SELECT 1 UNION ALL SELECT i + 1 FROM n WHERE i < 500)
                 INSERT INTO policy_history(interface, previous_mode, new_mode)
                 SELECT 'cli', 'disabled', 'read_write' FROM n;",
            );
            writer.0.kill().unwrap();
            drop(writer);
            assert_ne!(fs::read(&store).unwrap(), committed, "nothing was spilled");
            assert!(journal.exists());
            let writable = fs::metadata(&store).unwrap().permissions();
            let mut read_only = writable.clone();
            read_only.set_readonly(true);
            fs::set_permissions(&store, read_only).unwrap();
            let before = tree(&profile.root);

            let output = cli(&["demo", "show"]).output().unwrap();

            assert_eq!(status(&output), 3, "{output:?}");
            assert_eq!(tree(&profile.root), before);
            fs::set_permissions(&store, writable).unwrap();
        },
    );
}

/// AUTH-T04: external writers in a loop while the owner keeps revoking.
#[test]
fn repeated_revocation_under_load_is_bounded_and_admits_no_late_commit() {
    isolated(
        "repeated_revocation_under_load_is_bounded_and_admits_no_late_commit",
        |profile| {
            let id = client(&profile.gui);
            let input = job_request(id);
            profile.set_mode(CLI, AccessMode::ReadWrite);
            cli_binary();
            let stop = AtomicBool::new(false);

            let exits: Vec<i32> = thread::scope(|scope| {
                let writers: Vec<_> = (0..4)
                    .map(|_| {
                        scope.spawn(|| {
                            let mut exits = Vec::new();
                            while !stop.load(Ordering::Relaxed) {
                                let mut create = cli(&["jobs", "create", "--input", &input.path]);
                                exits.push(status(&create.output().unwrap()));
                            }
                            exits
                        })
                    })
                    .collect();
                // Stops the writers even when an assertion below fails.
                let stopping = StopOnDrop(&stop);
                for round in 0..10 {
                    let before_round = jobs(profile);
                    wait_for(|| jobs(profile) > before_round);
                    let revision = profile.gui.policy(CLI).unwrap().revision;
                    let asked = Instant::now();
                    let acknowledged = restrict(profile, AccessMode::ReadOnly, revision);
                    assert!(acknowledged.is_ok(), "round {round}: {acknowledged:?}");
                    assert!(asked.elapsed() < Duration::from_secs(4), "round {round}");
                    let committed = jobs(profile);
                    thread::sleep(Duration::from_millis(150));
                    assert_eq!(jobs(profile), committed, "round {round}: a late commit");
                    profile.set_mode(CLI, AccessMode::ReadWrite);
                }
                drop(stopping);
                writers
                    .into_iter()
                    .flat_map(|writer| writer.join().unwrap())
                    .collect()
            });

            let count = |wanted| exits.iter().filter(|&&exit| exit == wanted).count();
            assert_eq!(count(0) + count(3) + count(7), exits.len(), "{exits:?}");
            assert!(count(3) > 0, "no writer met a revocation");
            // Every success is a committed job and every failure left none.
            assert_eq!(jobs(profile), count(0));
        },
    );
}

struct StopOnDrop<'a>(&'a AtomicBool);

impl Drop for StopOnDrop<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Relaxed);
    }
}

/// AUTH-T05: what reads and dry runs are given cannot write.
#[test]
fn the_read_only_connection_cannot_mutate_even_with_a_wal_present() {
    isolated(
        "the_read_only_connection_cannot_mutate_even_with_a_wal_present",
        |profile| {
            let store = database(&profile.root);
            // An open reader keeps the log and its index in place.
            let _reader = Held::new(&store, "BEGIN; SELECT count(*) FROM demo;");
            let id = client(&profile.gui);
            for suffix in ["sqlite-wal", "sqlite-shm"] {
                let companion = store.with_extension(suffix);
                assert!(fs::metadata(companion).unwrap().len() > 0, "{suffix}");
            }
            let before = sqlite(&store, ".dump");
            let business =
                SqliteBusinessStore::registered(SqliteProfileCatalog::new(&profile.root));

            let stored = business.read(|tx| {
                tx.store_demo(StoredDemo {
                    value: 9,
                    revision: 9,
                })
            });
            let audited = business.read(|tx| {
                tx.append_audit(AuditEntry::succeeded(
                    SystemClock.now(),
                    wl_application::AuditActor::Cli,
                    AuditAction::DemoIncrement,
                ))
            });

            assert!(stored.is_err(), "{stored:?}");
            assert!(audited.is_err(), "{audited:?}");
            assert_eq!(sqlite(&store, ".dump"), before);
            profile.set_mode(CLI, AccessMode::ReadWrite);
            let record = id.0.to_string();
            let dry_run = [
                "clients",
                "archive",
                &record,
                "--expected-revision",
                "0",
                "--dry-run",
            ];
            for arguments in [&["clients", "list"][..], &dry_run] {
                let output = cli(arguments).output().unwrap();
                assert_eq!(status(&output), 0, "{output:?}");
            }
            assert_eq!(sqlite(&store, ".dump"), before);
        },
    );
}

/// AUTH-T06: the restriction arrives while a page of 500 rows is being read.
#[test]
fn restriction_waits_for_a_max_page_read() {
    isolated("restriction_waits_for_a_max_page_read", |profile| {
        profile.set_mode(CLI, AccessMode::ReadWrite);
        let input = project_target();
        for _ in 0..3 {
            let quote = accepted_quote(&profile.gui, 200);
            let output = conversion(&quote, &input).output().unwrap();
            assert_eq!(status(&output), 0, "{output:?}");
        }
        let page = PageRequest {
            limit: Some(500),
            cursor: None,
        };
        let listed = profile.gui.list_jobs(&JobQuery::default(), &page).unwrap();
        assert_eq!(listed.rows.len(), 500);
        let list = || cli(&["jobs", "list", "--limit", "500", "--format", "csv"]);
        let revision = profile.gui.policy(CLI).unwrap().revision;
        // Keeps every reader of the business database waiting.
        let lock = Held::new(
            &database(&profile.root),
            "PRAGMA locking_mode=EXCLUSIVE; BEGIN EXCLUSIVE; SELECT count(*) FROM job;",
        );
        let reader = list().spawn().unwrap();
        wait_for_guard(&profile.root);

        let (acknowledged, output) = thread::scope(|scope| {
            let (sender, receiver) = mpsc::channel();
            scope.spawn(move || {
                let result = restrict(profile, AccessMode::Disabled, revision);
                sender.send(result).unwrap();
            });
            // The output is drained while the reader still runs.
            let output = scope.spawn(move || reader.wait_with_output().unwrap());
            assert!(
                receiver.recv_timeout(Duration::from_millis(200)).is_err(),
                "acknowledged while a read held the guard"
            );
            drop(lock);
            let acknowledged = receiver.recv_timeout(Duration::from_secs(8)).unwrap();
            (acknowledged, output.join().unwrap())
        });

        assert_eq!(acknowledged.unwrap().mode, AccessMode::Disabled);
        assert_eq!(status(&output), 0, "{output:?}");
        let rows = output.stdout.iter().filter(|&&byte| byte == b'\n').count();
        assert!(rows > 500, "a header and 500 rows: {rows}");
        let next = list().output().unwrap();
        assert_eq!(status(&next), 3, "{next:?}");
        assert!(next.stdout.is_empty(), "{next:?}");
    });
}

/// Every entry below `root` with its permissions, time and content.
fn tree(root: &Path) -> Vec<String> {
    let metadata = fs::symlink_metadata(root).unwrap();
    let content = metadata.is_file().then(|| match fs::read(root) {
        Ok(bytes) => format!("{bytes:?}"),
        // Windows refuses to read a locked region (error 33). The length and
        // the modification time still show a change.
        Err(error) if cfg!(windows) && error.raw_os_error() == Some(33) => {
            format!("locked, {} bytes", metadata.len())
        }
        Err(error) => panic!("{}: {error}", root.display()),
    });
    let mut entries = vec![format!(
        "{} {:?} {:?} {content:?}",
        root.display(),
        metadata.permissions(),
        metadata.modified().unwrap(),
    )];
    if metadata.is_dir() {
        for child in fs::read_dir(root).unwrap() {
            entries.extend(tree(&child.unwrap().path()));
        }
    }
    entries.sort();
    entries
}

/// Reads and writes of the named profile exit 3, not `MAINTENANCE_BUSY` or a
/// dataset error, and nothing below `watched` changes.
fn assert_cli_denied_untouched(name: &str, watched: &Path, case: &str) {
    let input = job_request(ClientId(wl_backend_api::RecordId::from_bytes([0xee; 16])));
    let commands: [&[&str]; 5] = [
        &["demo", "show"],
        &["demo", "increment", "--expected-revision", "0"],
        &["clients", "list"],
        &["jobs", "list", "--limit", "500"],
        &["jobs", "create", "--input", &input.path],
    ];
    cli_binary();
    let before = tree(watched);
    for arguments in commands {
        let output = cli(arguments)
            .env(DEVELOPMENT_PROFILE_ENV, name)
            .output()
            .unwrap();
        assert_eq!(status(&output), 3, "{case} {arguments:?}: {output:?}");
        assert!(output.stdout.is_empty(), "{case}: {output:?}");
        let error = String::from_utf8_lossy(&output.stderr);
        assert!(error.contains("ACCESS_DENIED"), "{case}: {error}");
    }
    assert_eq!(tree(watched), before, "{case}");
}

/// A schema-3 store in the profile root, as M2 left it.
fn write_schema_3_store(root: &Path) {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script: String = [
        "crates/persistence/migrations/0001_demo.sql",
        "crates/persistence/migrations/0002_ledger_identity.sql",
        "crates/persistence/migrations/0003_core_audit.sql",
        "tests/fixtures/schema/v3-rows.sql",
    ]
    .iter()
    .map(|path| fs::read_to_string(repository.join(path)).unwrap())
    .collect();
    let mut child = Command::new("sqlite3")
        .arg("-bail")
        .arg(root.join("business.sqlite"))
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .spawn()
        .expect("sqlite3 is missing");
    child
        .stdin
        .take()
        .unwrap()
        .write_all(script.as_bytes())
        .unwrap();
    assert!(child.wait().unwrap().success());
}

#[test]
fn a_refused_cli_leaves_the_file_system_identical() {
    isolated(
        "a_refused_cli_leaves_the_file_system_identical",
        |profile| {
            let profiles = profile.root.parent().unwrap();
            let own = env::var(DEVELOPMENT_PROFILE_ENV).unwrap();
            let sibling = |case: &str| format!("m3-{case}-{}", std::process::id());
            // Linux gives each test its own data directory, so all of it is
            // watched. Windows cannot: other tests change the shared one, and
            // only the profile under test is watched.
            let watched = |own: &Path| {
                let whole = if cfg!(windows) { own } else { profiles };
                whole.to_owned()
            };

            assert_cli_denied_untouched(&own, &watched(&profile.root), "disabled");

            let held: Vec<File> = ["maintenance.lock", "dataset.lock"]
                .iter()
                .map(|name| {
                    let file = File::options()
                        .create(true)
                        .truncate(false)
                        .write(true)
                        .open(profile.root.join(name))
                        .unwrap();
                    file.try_lock().unwrap();
                    file
                })
                .collect();
            assert_cli_denied_untouched(&own, &watched(&profile.root), "maintenance held");
            drop(held);

            let absent = sibling("absent");
            assert_cli_denied_untouched(&absent, &watched(&profile.root), "absent");
            assert!(!development_profile_dir(&absent).unwrap().exists());

            let old = sibling("schema3");
            let old_root = development_profile_dir(&old).unwrap();
            GuiBackend::open_profile(&old).unwrap();
            write_schema_3_store(&old_root);
            assert_cli_denied_untouched(&old, &watched(&old_root), "schema 3");

            let corrupt = sibling("corrupt");
            let gui = GuiBackend::open_profile(&corrupt).unwrap();
            gui.create_dataset(UserConfirmed::by_owner()).unwrap();
            let root = development_profile_dir(&corrupt).unwrap();
            fs::write(root.join("access.sqlite"), b"not a database").unwrap();
            assert_cli_denied_untouched(&corrupt, &watched(&root), "corrupt policy");
            let listed = profile
                .gui
                .list_clients(&ClientQuery::default(), &PageRequest::default());
            assert!(listed.unwrap().rows.is_empty());
        },
    );
}
