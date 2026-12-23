//! FR-36 and FR-21 across processes: two command lines updating one record,
//! and two converting one quotation.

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
    AccessMode, CrmBackend, ExternalInterface, ItemPricing, NewClient, NewQuote, PartyKind,
    PricingMode, QuoteBackend, QuoteDecision, QuoteItemInput, QuoteView, RateChoice,
};
use wl_persistence::SqliteProfileCatalog;

/// Races per variant. Every fifth one is released from a shared write lock, so
/// that both processes are certainly under way.
const ITERATIONS: usize = 30;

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
            .args(["build", "--locked", "-p", "wordledger-cli", "--target-dir"])
            .arg(profile.parent().unwrap());
        if profile.ends_with("release") {
            build.arg("--release");
        }
        assert!(build.status().unwrap().success(), "the CLI did not build");
        let name = |stem: &str| profile.join(format!("{stem}{}", env::consts::EXE_SUFFIX));
        let next = name("m3-cli-next");
        let linked = name("m3-cli");
        let _ = fs::remove_file(&next);
        fs::hard_link(name("wordledger-cli"), &next).unwrap();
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

/// Starts both commands and returns what each answered.
fn race(profile: &Profile, iteration: usize, mut commands: [Command; 2]) -> [Output; 2] {
    let lock = (iteration.is_multiple_of(5)).then(|| Held::writer(&database(&profile.root)));
    let children = commands.each_mut().map(|command| command.spawn().unwrap());
    if lock.is_some() {
        thread::sleep(Duration::from_millis(250));
    }
    drop(lock);
    children.map(|child| child.wait_with_output().unwrap())
}

fn new_client() -> NewClient {
    NewClient {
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
    }
}

#[test]
fn two_processes_updating_one_revision_commit_once() {
    isolated(
        "two_processes_updating_one_revision_commit_once",
        |profile| {
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            let client = profile.gui.create_client(&new_client(), None).unwrap().id;
            let id = client.0.to_string();
            let names = ["First", "Second"];
            let inputs = names.map(|name| Input::new(&format!(r#"{{"name":"{name}"}}"#)));

            for iteration in 0..ITERATIONS {
                let revision = profile.gui.client(client).unwrap().revision;
                let expected = revision.to_string();
                let commands = inputs.each_ref().map(|input| {
                    cli(&[
                        "clients",
                        "update",
                        &id,
                        "--expected-revision",
                        &expected,
                        "--input",
                        &input.path,
                    ])
                });

                let outputs = race(profile, iteration, commands);

                let exits = outputs.each_ref().map(status);
                let winner = match exits {
                    [0, 6] => 0,
                    [6, 0] => 1,
                    _ => panic!("iteration {iteration}: {outputs:?}"),
                };
                let stored = profile.gui.client(client).unwrap();
                assert_eq!(stored.revision, revision + 1, "iteration {iteration}");
                assert_eq!(stored.name, names[winner], "iteration {iteration}");
            }
        },
    );
}

fn accepted_quote(profile: &Profile) -> QuoteView {
    let client = profile.gui.create_client(&new_client(), None).unwrap().id;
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
        client,
        contact: None,
        title: "Synthetic quote".into(),
        currency: None,
        requested_on: None,
        answered_on: None,
        notes: None,
        items: vec![item; 3],
    };
    let quote = profile.gui.create_quote(&request, None).unwrap();
    profile
        .gui
        .decide_quote(quote.id, quote.revision, QuoteDecision::Accept)
        .unwrap()
}

/// Projects, jobs and the codes allocated to them.
fn work(profile: &Profile) -> [usize; 3] {
    let query = "SELECT (SELECT count(*) FROM project), (SELECT count(*) FROM job), \
                 (SELECT count(*) FROM code_allocation WHERE series IN ('project', 'job'));";
    let row = sqlite(&database(&profile.root), query);
    let counts: Vec<usize> = row.split('|').map(|count| count.parse().unwrap()).collect();
    counts.try_into().unwrap()
}

/// Races two conversions of one new quotation per iteration, with the keys of
/// `keys`, and checks that each makes exactly one set of jobs.
fn race_conversions(
    profile: &Profile,
    keys: impl Fn(usize) -> [Option<String>; 2],
    check: impl Fn(&[Output; 2], usize),
) {
    profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
    let input = Input::new(r#"{"project":{}}"#);
    for iteration in 0..ITERATIONS {
        let quote = accepted_quote(profile);
        let id = quote.id.0.to_string();
        let revision = quote.revision.to_string();
        let commands = keys(iteration).map(|key| {
            let mut command = cli(&[
                "quotes",
                "convert",
                &id,
                "--expected-revision",
                &revision,
                "--input",
                &input.path,
            ]);
            if let Some(key) = key {
                command.args(["--idempotency-key", &key]);
            }
            command
        });
        let [projects, jobs, codes] = work(profile);

        let outputs = race(profile, iteration, commands);

        check(&outputs, iteration);
        let made = [projects + 1, jobs + 3, codes + 4];
        assert_eq!(work(profile), made, "iteration {iteration}");
        let converted = profile.gui.quote(quote.id).unwrap().conversion.unwrap();
        for output in outputs.iter().filter(|output| status(output) == 0) {
            let answer = String::from_utf8_lossy(&output.stdout);
            for job in &converted.jobs {
                assert!(answer.contains(&job.0.to_string()), "{answer}");
            }
        }
    }
}

/// One conversion succeeded and the other learnt that it came second.
fn assert_one_winner(outputs: &[Output; 2], iteration: usize) {
    let mut exits = outputs.each_ref().map(status);
    exits.sort_unstable();
    assert_eq!(exits, [0, 5], "iteration {iteration}: {outputs:?}");
    for loser in outputs.iter().filter(|output| status(output) == 5) {
        let error = String::from_utf8_lossy(&loser.stderr);
        assert!(error.contains("QUOTE_ALREADY_CONVERTED"), "{error}");
    }
}

#[test]
fn concurrent_conversions_with_one_key_replay_the_same_jobs() {
    isolated(
        "concurrent_conversions_with_one_key_replay_the_same_jobs",
        |profile| {
            race_conversions(
                profile,
                |iteration| [(); 2].map(|()| Some(format!("same-{iteration}"))),
                |outputs, iteration| {
                    let exits = outputs.each_ref().map(status);
                    assert_eq!(exits, [0, 0], "iteration {iteration}: {outputs:?}");
                    assert_eq!(outputs[0].stdout, outputs[1].stdout);
                },
            );
        },
    );
}

#[test]
fn concurrent_conversions_with_different_keys_make_one_set_of_jobs() {
    isolated(
        "concurrent_conversions_with_different_keys_make_one_set_of_jobs",
        |profile| {
            race_conversions(
                profile,
                |iteration| ["one", "two"].map(|key| Some(format!("{key}-{iteration}"))),
                assert_one_winner,
            );
        },
    );
}

#[test]
fn concurrent_conversions_without_a_key_make_one_set_of_jobs() {
    isolated(
        "concurrent_conversions_without_a_key_make_one_set_of_jobs",
        |profile| race_conversions(profile, |_| [None, None], assert_one_winner),
    );
}
