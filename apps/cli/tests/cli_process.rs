use std::{
    path::PathBuf,
    process::{Command, Output},
};
use wl_backend_api::{AccessMode, Backend, DemoRecord, ExternalInterface, PolicyAdmin};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "../../../tests/support/executable.rs"]
mod executable;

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
    assert_eq!(
        String::from_utf8_lossy(&output.stderr).trim_end(),
        identifier
    );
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
    let policy = gui.policy(ExternalInterface::Cli).unwrap();
    gui.set_policy(
        ExternalInterface::Cli,
        AccessMode::ReadOnly,
        policy.revision,
        true,
    )
    .unwrap();
    std::fs::write(profile.path.join("business.sqlite"), b"not a database").unwrap();
    assert_error(profile.run(&["demo", "show"]), 8, "STORAGE_UNAVAILABLE");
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
