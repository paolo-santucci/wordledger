use std::{
    path::PathBuf,
    process::{Command, Output},
    time::{Duration, Instant},
};
use wl_backend_api::{
    AccessMode, Backend, DatasetAdmin, DemoRecord, ExternalInterface, PolicyAdmin, UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "support/bad_dataset.rs"]
mod bad_dataset;
#[path = "../../../tests/support/executable.rs"]
mod executable;

use bad_dataset::{BadDataset, data_files};

fn cli() -> Command {
    Command::new(executable::built_executable(env!(
        "CARGO_BIN_EXE_wordlegger-cli"
    )))
}

struct Profile {
    name: String,
    path: PathBuf,
}

impl Profile {
    fn new() -> Self {
        let token = tempfile::Builder::new()
            .prefix("cli-")
            .rand_bytes(20)
            .tempdir()
            .unwrap();
        let name = token
            .path()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .to_ascii_lowercase();
        let path = development_profile_dir(&name).unwrap();
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::create_dir(&path).unwrap();
        Self { name, path }
    }

    fn run(&self, args: &[&str]) -> Output {
        cli()
            .env(DEVELOPMENT_PROFILE_ENV, &self.name)
            .args(args)
            .output()
            .unwrap()
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

fn assert_error(output: Output, exit: i32, identifier: &str) {
    assert_eq!(output.status.code(), Some(exit), "{output:?}");
    assert!(output.stdout.is_empty(), "{output:?}");
    let stderr = String::from_utf8(output.stderr).unwrap();
    let line = format!(
        "{{\"error\":{{\"code\":\"{identifier}\",\"reason\":null,\"field\":null}},\"exit\":{exit}}}\n"
    );
    assert_eq!(stderr, line);
}

fn assert_record(output: Output, value: i64, revision: i64) {
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    let record: DemoRecord = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(record, DemoRecord { value, revision });
}

#[test]
fn actual_cli_supports_help_and_version_without_a_database() {
    let profile = Profile::new();
    let version = concat!("wordlegger-cli ", env!("CARGO_PKG_VERSION"));
    for (argument, expected) in [("--help", "Usage:"), ("--version", version)] {
        let output = cli()
            .env(DEVELOPMENT_PROFILE_ENV, "../invalid-profile")
            .arg(argument)
            .output()
            .unwrap();
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        assert!(String::from_utf8_lossy(&output.stdout).contains(expected));
    }
    assert_error(profile.run(&["demo", "show"]), 3, "ACCESS_DENIED");
    assert!(!profile.path.join("access.sqlite").exists());
}

#[test]
fn locates_cli_when_cargo_embeds_an_unusable_host_path() {
    let cargo_path = env!("CARGO_BIN_EXE_wordlegger-cli");
    let name = std::path::Path::new(cargo_path).file_name().unwrap();
    let unavailable = tempfile::tempdir().unwrap().path().join(name);
    let from_host_path = executable::built_executable(unavailable.to_str().unwrap());
    assert_eq!(
        from_host_path.canonicalize().unwrap(),
        executable::built_executable(cargo_path)
            .canonicalize()
            .unwrap()
    );
}

#[test]
fn actual_cli_never_creates_or_changes_an_absent_or_empty_store() {
    let profile = Profile::new();
    let store = profile.path.join("business.sqlite");
    let gui = GuiBackend::open_profile(&profile.name).unwrap();
    let policy = gui.policy(ExternalInterface::Cli).unwrap();
    gui.set_policy(
        ExternalInterface::Cli,
        AccessMode::ReadWrite,
        policy.revision,
        true,
    )
    .unwrap();
    let show = ["demo", "show"];
    let increment = ["demo", "increment", "--expected-revision", "0"];

    for arguments in [&show[..], &increment[..]] {
        assert_error(profile.run(arguments), 1, "DATASET_NOT_INITIALIZED");
    }
    for name in ["business.sqlite", "profile.sqlite", "datasets"] {
        assert!(!profile.path.join(name).exists(), "{name}");
    }

    std::fs::write(&store, b"").unwrap();
    GuiBackend::open_profile(&profile.name).unwrap();
    for arguments in [&show[..], &increment[..]] {
        assert_error(profile.run(arguments), 8, "DATASET_DAMAGED");
    }
    assert_eq!(std::fs::read(&store).unwrap(), b"");
    for name in ["business.sqlite-wal", "profile.sqlite", "datasets"] {
        assert!(!profile.path.join(name).exists(), "{name}");
    }
}

#[test]
fn actual_cli_fails_closed_with_corrupt_policy() {
    let profile = Profile::new();
    let authorization = profile.path.join("access.sqlite");
    let corrupt = b"not a SQLite database";
    std::fs::write(&authorization, corrupt).unwrap();
    assert_error(profile.run(&["demo", "show"]), 3, "ACCESS_DENIED");
    assert_eq!(std::fs::read(authorization).unwrap(), corrupt);
    assert!(!profile.path.join("business.sqlite").exists());
}

#[test]
fn actual_cli_reports_invalid_value_and_storage_errors_on_stderr() {
    let output = cli()
        .env(DEVELOPMENT_PROFILE_ENV, "../other")
        .args(["demo", "show"])
        .output()
        .unwrap();
    assert_error(output, 5, "INVALID_VALUE");

    let profile = Profile::new();
    let gui = GuiBackend::open_profile(&profile.name).unwrap();
    gui.create_dataset(UserConfirmed::by_owner()).unwrap();
    let policy = gui.policy(ExternalInterface::Cli).unwrap();
    gui.set_policy(
        ExternalInterface::Cli,
        AccessMode::ReadOnly,
        policy.revision,
        true,
    )
    .unwrap();
    let dataset = std::fs::read_dir(profile.path.join("datasets"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    std::fs::write(dataset.path().join("business.sqlite"), b"not a database").unwrap();
    assert_error(profile.run(&["demo", "show"]), 8, "DATASET_DAMAGED");
}

#[test]
fn actual_cli_enforces_live_policy_and_revision_with_the_gui_closed() {
    use AccessMode::{Disabled, ReadOnly, ReadWrite};
    use ExternalInterface::Cli;

    let profile = Profile::new();
    let show = ["demo", "show"];
    let increment = ["demo", "increment", "--expected-revision", "0"];
    {
        let gui = GuiBackend::open_profile(&profile.name).unwrap();
        gui.create_dataset(UserConfirmed::by_owner()).unwrap();
        assert_error(profile.run(&show), 3, "ACCESS_DENIED");

        gui.set_policy(Cli, ReadOnly, gui.policy(Cli).unwrap().revision, true)
            .unwrap();
        assert_record(profile.run(&show), 0, 0);
        assert_error(profile.run(&increment), 3, "ACCESS_DENIED");

        gui.set_policy(Cli, ReadWrite, gui.policy(Cli).unwrap().revision, true)
            .unwrap();
    }
    assert_record(profile.run(&increment), 1, 1);
    assert_error(profile.run(&increment), 6, "REVISION_CONFLICT");
    let attempt = profile.run(&["policy", "set", "cli", "read_write"]);
    assert_eq!(attempt.status.code(), Some(2), "{attempt:?}");
    assert!(attempt.stdout.is_empty(), "{attempt:?}");
    assert!(!attempt.stderr.is_empty(), "{attempt:?}");

    let gui = GuiBackend::open_profile(&profile.name).unwrap();
    assert_eq!(
        gui.read_demo().unwrap(),
        DemoRecord {
            value: 1,
            revision: 1
        }
    );
    gui.set_policy(Cli, Disabled, gui.policy(Cli).unwrap().revision, false)
        .unwrap();
    assert_error(profile.run(&show), 3, "ACCESS_DENIED");
}

/// A profile whose CLI may read and write, opened by its owner.
fn open_for_writing(profile: &Profile) -> GuiBackend {
    let gui = GuiBackend::open_profile(&profile.name).unwrap();
    let policy = gui.policy(ExternalInterface::Cli).unwrap();
    gui.set_policy(
        ExternalInterface::Cli,
        AccessMode::ReadWrite,
        policy.revision,
        true,
    )
    .unwrap();
    gui
}

const SHOW: [&str; 2] = ["demo", "show"];
const INCREMENT: [&str; 4] = ["demo", "increment", "--expected-revision", "0"];

fn exit_code(case: BadDataset) -> i32 {
    match case {
        BadDataset::Absent => 1,
        _ => 8,
    }
}

#[test]
fn every_bad_dataset_is_refused_by_gui_and_cli_and_left_unchanged() {
    for case in BadDataset::ALL {
        let profile = Profile::new();
        let gui = open_for_writing(&profile);
        case.arrange(&gui, &profile.path);
        let before = data_files(&profile.path);

        // A new start inspects the store too.
        let gui = GuiBackend::open_profile(&profile.name).unwrap();
        for refused in [gui.read_demo(), gui.increment_demo(0)] {
            assert_eq!(refused.unwrap_err().code(), case.code(), "{case:?}");
        }
        for arguments in [&SHOW[..], &INCREMENT[..]] {
            assert_error(profile.run(arguments), exit_code(case), case.code());
        }

        assert_eq!(data_files(&profile.path), before, "{case:?}");
    }
}

/// Takes a profile lock as a maintenance operation in another process would.
fn hold(profile: &Profile, lock: &str) -> std::fs::File {
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(profile.path.join(lock))
        .unwrap();
    // Another process can still hold the lock for a moment as it exits.
    let deadline = Instant::now() + Duration::from_secs(5);
    while let Err(refused) = file.try_lock() {
        assert!(
            matches!(refused, std::fs::TryLockError::WouldBlock) && Instant::now() < deadline,
            "cannot lock {lock}: {refused}"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    file
}

#[test]
fn actual_cli_is_busy_within_five_seconds_while_maintenance_holds_the_locks() {
    let profile = Profile::new();
    open_for_writing(&profile)
        .create_dataset(UserConfirmed::by_owner())
        .unwrap();
    let held = [
        hold(&profile, "maintenance.lock"),
        hold(&profile, "dataset.lock"),
    ];

    for arguments in [&SHOW[..], &INCREMENT[..]] {
        let start = Instant::now();
        assert_error(profile.run(arguments), 7, "MAINTENANCE_BUSY");
        assert!(start.elapsed() < Duration::from_secs(5));
    }

    drop(held);
    assert_record(profile.run(&INCREMENT), 1, 1);
}

#[test]
fn actual_cli_has_no_profile_or_database_path_option() {
    let profile = Profile::new();
    let store = profile.path.join("business.sqlite");
    let store = store.to_str().unwrap();
    for arguments in [
        &["--profile", "other", "demo", "show"][..],
        &["demo", "show", "--profile", "other"],
        &["demo", "show", "--database", store],
        &["demo", "show", store],
    ] {
        assert_error(profile.run(arguments), 2, "INVALID_REQUEST");
    }
}

#[test]
fn actual_cli_refuses_an_unusable_input_file_before_the_operation() {
    let profile = Profile::new();
    open_for_writing(&profile);
    let input = profile.path.join("request.json");
    let path = input.to_str().unwrap();
    let arguments = ["clients", "create", "--input", path];

    assert_error(profile.run(&arguments), 2, "INVALID_REQUEST");
    for text in [
        "{",
        r#"{"kind":"client","name":1}"#,
        r#"{"kind":"client","name":"Synthetic","actor":"gui"}"#,
    ] {
        std::fs::write(&input, text).unwrap();
        assert_error(profile.run(&arguments), 2, "INVALID_REQUEST");
    }
}

#[test]
fn actual_cli_reports_access_before_it_reads_the_input() {
    let profile = Profile::new();
    let arguments = ["clients", "create", "--input", "absent.json"];
    assert_error(profile.run(&arguments), 3, "ACCESS_DENIED");
}

#[test]
fn actual_cli_prints_the_same_keys_as_json_csv_and_table() {
    let profile = Profile::new();
    open_for_writing(&profile)
        .create_dataset(UserConfirmed::by_owner())
        .unwrap();
    for (format, expected) in [
        ("json", "{\"value\":0,\"revision\":0}\n"),
        ("csv", "revision,value\n0,0\n"),
        ("table", "revision  value\n0         0\n"),
    ] {
        let output = profile.run(&["demo", "show", "--format", format]);
        assert!(output.status.success(), "{output:?}");
        assert!(output.stderr.is_empty(), "{output:?}");
        assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
    }
}
