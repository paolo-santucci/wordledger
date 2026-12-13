//! The diagnostics binary as a process: one JSON line, fixed keys, contract exit
//! codes. The data directory is redirected through `XDG_DATA_HOME`, so only
//! Linux runs these.
#![cfg(target_os = "linux")]

use std::{
    fs::{self, File, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    process::{Command, Output},
};
use wl_backend_api::{DatasetAdmin, UserConfirmed};
use wl_backend_local::GuiBackend;

const PROFILE: &str = "diag";
const REAL_DATASET_ENV: &str = "WL_DIAGNOSTICS_TEST_CREATE_REAL_DATASET";

/// An isolated data directory, removed on drop.
struct DataHome(PathBuf);

impl DataHome {
    fn new(name: &str) -> Self {
        let id = format!("diagnostics-{name}-{}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(id);
        let _ = fs::remove_dir_all(&path);
        fs::create_dir_all(&path).unwrap();
        Self(path)
    }

    fn profile(&self) -> PathBuf {
        self.0.join("wordleggerdev/profiles/dev-diag")
    }

    fn is_empty(&self) -> bool {
        fs::read_dir(&self.0).unwrap().next().is_none()
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_wordlegger-diagnostics"))
            .args(args)
            .env("XDG_DATA_HOME", &self.0)
            .output()
            .unwrap()
    }

    /// Runs `command` on the test profile.
    fn on(&self, command: &str, rest: &[&str]) -> (i32, String) {
        let mut args = vec![command, "--profile", PROFILE];
        args.extend_from_slice(rest);
        outcome(&self.run(&args))
    }

    fn seed(&self) -> (i32, String) {
        self.on("seed", &["--size", "small"])
    }
}

impl Drop for DataHome {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The exit code and the single line of stdout.
fn outcome(output: &Output) -> (i32, String) {
    let stdout = String::from_utf8(output.stdout.clone()).unwrap();
    let line = stdout.strip_suffix('\n').expect("a trailing newline");
    assert!(!line.contains('\n'), "more than one line: {line}");
    serde_json::from_str::<serde_json::Value>(line).expect("a JSON object");
    (output.status.code().unwrap(), line.to_owned())
}

/// Every key of the line, in order, after checking each appears.
fn assert_keys(line: &str, keys: &[&str]) {
    let positions: Vec<usize> = keys
        .iter()
        .map(|key| line.find(&format!("\"{key}\":")).expect(key))
        .collect();
    assert!(positions.is_sorted(), "key order: {line}");
    let object: serde_json::Value = serde_json::from_str(line).unwrap();
    assert_eq!(object.as_object().unwrap().len(), keys.len(), "{line}");
}

fn refusal(command: &str, error: &str) -> String {
    format!(r#"{{"ok":false,"command":"{command}","error":"{error}","reason":null,"failures":[]}}"#)
}

/// Each of the four commands, as one invocation each.
const COMMANDS: [(&str, &[&str]); 4] = [
    ("seed", &["--size", "small"]),
    ("check", &[]),
    ("info", &[]),
    ("benchmark", &["--operation", "check", "--size", "small"]),
];

fn assert_all_refused(home: &DataHome, commands: &[(&str, &[&str])], exit: i32, error: &str) {
    for (command, rest) in commands {
        let expected = (exit, refusal(command, error));
        assert_eq!(home.on(command, rest), expected);
    }
}

#[test]
fn seed_check_and_info_succeed_with_fixed_key_order() {
    let home = DataHome::new("happy");
    let (code, seeded) = home.seed();
    assert_eq!(code, 0, "{seeded}");
    assert!(seeded.starts_with(r#"{"ok":true,"command":"seed","size":"small","seed":"20261212","#));
    assert!(home.profile().is_dir());
    let keys = [
        "ok",
        "command",
        "size",
        "seed",
        "schema_version",
        "lineage_id",
    ];
    let keys = keys
        .iter()
        .chain(&["counts", "unknown_values", "manifest_sha256"]);
    let positions: Vec<_> = keys
        .map(|key| seeded.find(&format!("\"{key}\":")).expect(key))
        .collect();
    assert!(positions.is_sorted(), "{seeded}");

    let checked = r#"{"ok":true,"command":"check","size":"small","seed":"20261212","failures":[]}"#;
    assert_eq!(home.on("check", &[]), (0, checked.to_owned()));

    let (code, info) = home.on("info", &[]);
    assert_eq!(code, 0, "{info}");
    let head =
        r#"{"ok":true,"command":"info","schema_version":"4","synthetic":true,"counts":{"client":""#;
    assert!(info.starts_with(head), "{info}");

    assert_eq!(home.seed(), (5, refusal("seed", "DATASET_NOT_EMPTY")));
}

#[test]
fn benchmark_output_describes_the_run_and_the_build() {
    let home = DataHome::new("benchmark");
    let (code, line) = home.on("benchmark", &["--operation", "seed", "--size", "small"]);
    assert_eq!(code, 0, "{line}");
    assert_keys(
        &line,
        &[
            "ok",
            "command",
            "operation",
            "elapsed_ms",
            "rows",
            "seed",
            "size",
            "git_sha",
            "toolchain",
            "profile",
            "os",
            "arch",
            "cpus",
        ],
    );
    let report: serde_json::Value = serde_json::from_str(&line).unwrap();
    let text = |key: &str| report[key].as_str().expect(key).to_owned();
    assert_eq!(text("seed"), "20261212");
    let git_sha = option_env!("WORDLEGGER_GIT_SHA").unwrap_or("unknown");
    assert_eq!(text("git_sha"), git_sha);
    assert_eq!(text("toolchain"), "1.100.0");
    let profile = if cfg!(debug_assertions) {
        "debug"
    } else {
        "release"
    };
    assert_eq!(text("profile"), profile);
    assert_eq!(text("os"), "linux");
    assert_eq!(text("arch"), std::env::consts::ARCH);
    for key in ["elapsed_ms", "rows", "cpus"] {
        text(key).parse::<u64>().expect(key);
    }

    for operation in ["backup", "restore"] {
        let (code, line) = home.on("benchmark", &["--operation", operation, "--size", "small"]);
        assert_eq!(code, 0, "{line}");
        let head = format!(r#"{{"ok":true,"command":"benchmark","operation":"{operation}","#);
        assert!(line.starts_with(&head), "{line}");
    }
    // The throwaway profile, archives and identity are gone.
    let left = fs::read_dir(home.0.join("wordleggerdev/profiles")).unwrap();
    let left: Vec<_> = left.map(|entry| entry.unwrap().file_name()).collect();
    assert_eq!(left, ["dev-diag"]);
}

#[test]
fn backup_and_restore_report_names_and_counts_but_no_paths() {
    let home = DataHome::new("archive");
    assert_eq!(home.seed().0, 0);
    let destination = home.0.join("copies");
    fs::create_dir(&destination).unwrap();
    let destination = destination.to_str().unwrap();

    let (code, line) = home.on("backup", &["--destination", destination, "--plaintext"]);
    assert_eq!(code, 0, "{line}");
    assert_keys(&line, &["ok", "command", "file", "encrypted"]);
    let report: serde_json::Value = serde_json::from_str(&line).unwrap();
    assert_eq!(report["encrypted"], false);
    let archive = Path::new(destination).join(report["file"].as_str().unwrap());
    let archive = archive.to_str().unwrap();

    let restore = ["restore", "--profile", "second", "--archive", archive];
    let unconfirmed = home.run(&restore);
    assert_eq!(unconfirmed.status.code(), Some(2));
    assert!(unconfirmed.stdout.is_empty());
    assert!(!home.0.join("wordleggerdev/profiles/dev-second").exists());

    let mut confirmed = restore.to_vec();
    confirmed.push("--confirm");
    let (code, line) = outcome(&home.run(&confirmed));
    assert_eq!(code, 0, "{line}");
    assert!(line.starts_with(r#"{"ok":true,"command":"restore","schema_version":"4","encrypted":false,"replaced_previous":false,"summary":{"counts":{"client":""#));
    assert!(!line.contains(home.0.to_str().unwrap()), "{line}");
    let (code, line) = outcome(&home.run(&["check", "--profile", "second"]));
    assert_eq!(code, 0, "{line}");
}

#[test]
fn bad_archive_arguments_are_refused_without_creating_anything() {
    let home = DataHome::new("arguments");
    let backup = ["backup", "--profile", PROFILE, "--destination", "/nowhere"];
    let both = ["--plaintext", "--recipient", "age1x"];
    for protection in [&both[..], &[]] {
        let output = home.run(&[&backup[..], protection].concat());
        assert_eq!(output.status.code(), Some(2));
        assert!(output.stdout.is_empty());
    }
    assert!(home.is_empty());
    let missing = home.on("backup", &["--destination", "/nowhere", "--plaintext"]);
    assert_eq!(missing, (4, refusal("backup", "DATASET_NOT_INITIALIZED")));
    assert!(!home.profile().exists());
}

#[test]
fn an_oracle_mismatch_exits_20_and_names_the_oracle() {
    let home = DataHome::new("mismatch");
    assert_eq!(home.seed().0, 0);
    let mut file = OpenOptions::new()
        .append(true)
        .open(a_content_file(&home.profile()))
        .unwrap();
    file.write_all(b"x").unwrap();

    let (code, line) = home.on("check", &[]);
    assert_eq!(code, 20, "{line}");
    let head = r#"{"ok":false,"command":"check","error":"ORACLE_MISMATCH","reason":null,"failures":[{"oracle":""#;
    assert!(line.starts_with(head), "{line}");
    assert!(line.contains(r#"","expected":""#) && line.contains(r#"","actual":""#));
}

fn a_content_file(profile: &Path) -> PathBuf {
    let first = |path: PathBuf| fs::read_dir(path).unwrap().next().unwrap().unwrap().path();
    first(first(first(profile.join("datasets")).join("files")))
}

#[test]
fn a_profile_name_leaving_the_data_directory_creates_nothing() {
    let home = DataHome::new("escape");
    for (command, rest) in COMMANDS {
        let mut args = vec![command, "--profile", "../x"];
        args.extend_from_slice(rest);
        let expected = (5, refusal(command, "INVALID_VALUE"));
        assert_eq!(outcome(&home.run(&args)), expected);
    }
    assert!(home.is_empty());
}

#[test]
fn a_missing_profile_exits_4_and_stays_missing() {
    let home = DataHome::new("missing");
    assert_all_refused(&home, &COMMANDS[1..], 4, "DATASET_NOT_INITIALIZED");
    assert!(home.is_empty());
}

#[test]
fn bad_arguments_exit_2_without_output_or_files() {
    let home = DataHome::new("arguments");
    for args in [
        &["drop", "--profile", PROFILE][..],
        &["seed", "--profile", PROFILE],
        &["seed", "--profile", PROFILE, "--size", "huge"],
        &["check"],
    ] {
        let output = home.run(args);
        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
    }
    assert!(home.is_empty());
}

/// Not a test of its own: the child of the next one, with its own data directory.
#[test]
fn helper_creates_a_real_dataset() {
    if std::env::var_os(REAL_DATASET_ENV).is_none() {
        return;
    }
    GuiBackend::open_profile(PROFILE)
        .unwrap()
        .create_dataset(UserConfirmed::by_owner())
        .unwrap();
}

#[test]
fn a_dataset_not_marked_synthetic_exits_5() {
    let home = DataHome::new("real");
    let created = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "helper_creates_a_real_dataset"])
        .env("XDG_DATA_HOME", &home.0)
        .env(REAL_DATASET_ENV, "1")
        .output()
        .unwrap();
    assert!(created.status.success(), "{created:?}");
    assert!(home.profile().is_dir());
    assert_all_refused(&home, &COMMANDS, 5, "SYNTHETIC_DATASET_REQUIRED");
    let archives: [(&str, &[&str]); 2] = [
        ("backup", &["--destination", "/nowhere", "--plaintext"]),
        ("restore", &["--archive", "/nowhere", "--confirm"]),
    ];
    assert_all_refused(&home, &archives, 5, "SYNTHETIC_DATASET_REQUIRED");
}

#[test]
fn a_held_profile_lock_exits_7() {
    let home = DataHome::new("busy");
    assert_eq!(home.seed().0, 0);
    let held: Vec<File> = ["maintenance.lock", "dataset.lock"]
        .map(|name| {
            let path = home.profile().join(name);
            let file = OpenOptions::new()
                .read(true)
                .write(true)
                .create(true)
                .truncate(false)
                .open(path)
                .unwrap();
            file.try_lock().unwrap();
            file
        })
        .into();
    assert_all_refused(&home, &COMMANDS, 7, "MAINTENANCE_BUSY");
    drop(held);
}
