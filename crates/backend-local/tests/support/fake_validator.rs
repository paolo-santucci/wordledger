//! A stand-in for veraPDF, compiled once per test. The validator's environment
//! is cleared, so what it does is read from a file next to it.

use std::{fs, path::Path, path::PathBuf, process::Command};

const SOURCE: &str = r##"
fn main() {
    let exe = std::env::current_exe().unwrap();
    let mode = std::fs::read_to_string(exe.with_extension("mode")).unwrap_or_default();
    // Waits for a release file, so that a test can act while a run is under way.
    if mode == "gate" {
        let reached = exe.with_extension(format!("reached-{}", std::process::id()));
        std::fs::write(reached, "").unwrap();
        for _ in 0..6000 {
            if exe.with_extension("release").exists() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    let mode = if mode == "gate" { "passed".to_owned() } else { mode };
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    // What the parent must not hand down.
    if std::env::var_os("CARGO_MANIFEST_DIR").is_some() {
        std::process::exit(9);
    }
    if arguments == ["--version"] {
        println!("veraPDF 1.28.1");
        return;
    }
    let pdf = std::fs::read(arguments.last().unwrap()).unwrap();
    if arguments[..4] != ["--flavour", "2u", "--format", "json"] || !pdf.starts_with(b"%PDF") {
        std::process::exit(9);
    }
    let result = |profile: &str, compliant: bool| {
        format!(
            r#"{{"validationResult":[{{"profileName":"{profile} validation profile","compliant":{compliant}}}]}}"#
        )
    };
    let report = |jobs: &str| {
        println!(
            r#"{{"report":{{"buildInformation":{{"releaseDetails":[{{"id":"core","version":"1.28.1"}}]}},"jobs":[{jobs}]}}}}"#
        )
    };
    match mode.as_str() {
        "passed" => report(&result("PDF/A-2U", true)),
        "non_compliant" => {
            report(&result("PDF/A-2U", false));
            std::process::exit(1);
        }
        "other_profile" => report(&result("PDF/A-1B", true)),
        "two_jobs" => {
            let one = result("PDF/A-2U", true);
            report(&format!("{one},{one}"));
        }
        "junk" => println!("not a report"),
        "hang" => std::thread::sleep(std::time::Duration::from_secs(60)),
        _ => std::process::exit(1),
    }
}
"##;

pub struct Fake {
    pub executable: PathBuf,
}

impl Fake {
    pub fn compile(directory: &Path, mode: &str) -> Self {
        let source = directory.join("fake.rs");
        fs::write(&source, SOURCE).unwrap();
        let executable = directory.join(format!("fake{}", std::env::consts::EXE_SUFFIX));
        let status = Command::new("rustc")
            .args(["--edition", "2024", "-o"])
            .args([&executable, &source])
            .status()
            .unwrap();
        assert!(status.success(), "the fake validator does not compile");
        let fake = Self { executable };
        fake.set(mode);
        fake
    }

    pub fn set(&self, mode: &str) {
        fs::write(self.executable.with_extension("mode"), mode).unwrap();
    }
}
