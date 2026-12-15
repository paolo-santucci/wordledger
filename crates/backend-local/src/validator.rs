//! The external veraPDF validator (AD-13). Nothing is bundled or downloaded:
//! the owner names an executable, and anything it does not clearly pass is not
//! passed.

use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    thread,
    time::{Duration, Instant},
};

use serde_json::Value;
use wl_application::documents::{ValidationOutcome, ValidationReport, ValidatorPort};
use wl_backend_api::{CancelToken, UnavailableValidator, ValidatorState, ValidatorStatus};
use wl_domain::IdSource;
use wl_platform::RandomIdSource;

const DEADLINE: Duration = Duration::from_secs(120);
const VERSION_DEADLINE: Duration = Duration::from_secs(20);
const MAX_REPORT: u64 = 8 << 20;
const POLL: Duration = Duration::from_millis(10);
const TOOL: &str = "veraPDF";
const PROFILE: &str = "PDF/A-2U";
/// All the validator inherits: enough to find Java and a temporary directory.
const ENVIRONMENT: [&str; 7] = [
    "PATH",
    "JAVA_HOME",
    "HOME",
    "USERPROFILE",
    "SystemRoot",
    "TEMP",
    "TMP",
];

pub(crate) struct VeraPdfValidator {
    executable: Option<PathBuf>,
    deadline: Duration,
    /// Where the owner-only files of one run are made and removed.
    scratch: PathBuf,
}

/// What a run that ended in time left behind.
struct Finished {
    status: ExitStatus,
    stdout: Vec<u8>,
}

enum Stopped {
    TimedOut,
    /// It could not be run, was cancelled or wrote more than a report may hold.
    Unusable,
}

/// The owner-only directory of one run, removed when dropped.
struct RunDirectory(PathBuf);

impl Drop for RunDirectory {
    fn drop(&mut self) {
        // Best effort: what stays behind is readable by the owner only.
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl RunDirectory {
    fn create(scratch: &Path) -> io::Result<Self> {
        let path = scratch.join(format!("validate-{}", RandomIdSource.next_id()));
        let mut builder = fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        builder.create(&path)?;
        Ok(Self(path))
    }

    fn file(&self, name: &str) -> io::Result<(PathBuf, File)> {
        let path = self.0.join(name);
        let mut options = OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options.open(&path)?;
        Ok((path, file))
    }
}

impl VeraPdfValidator {
    pub(crate) fn new(executable: Option<PathBuf>, scratch: PathBuf) -> Self {
        Self {
            executable,
            deadline: DEADLINE,
            scratch,
        }
    }

    fn executable(&self) -> Result<&Path, UnavailableValidator> {
        let path = self
            .executable
            .as_deref()
            .ok_or(UnavailableValidator::NotConfigured)?;
        let runnable = path.is_absolute() && fs::metadata(path).is_ok_and(|found| found.is_file());
        runnable
            .then_some(path)
            .ok_or(UnavailableValidator::NotRunnable)
    }

    /// Runs the executable with its output in a file, so that no child it
    /// leaves behind can hold a pipe open.
    fn run(
        &self,
        executable: &Path,
        directory: &RunDirectory,
        arguments: &[&std::ffi::OsStr],
        deadline: Duration,
        cancel: &CancelToken,
    ) -> Result<Finished, Stopped> {
        let (output, file) = directory.file("stdout").map_err(|_| Stopped::Unusable)?;
        let mut command = Command::new(executable);
        command
            .args(arguments)
            .env_clear()
            .envs(
                ENVIRONMENT
                    .iter()
                    .filter_map(|name| std::env::var_os(name).map(|value| (name, value))),
            )
            .stdin(Stdio::null())
            .stdout(file)
            .stderr(Stdio::null());
        let mut child = command.spawn().map_err(|_| Stopped::Unusable)?;
        let status = supervise(&mut child, &output, deadline, cancel)?;
        let mut stdout = Vec::new();
        File::open(&output)
            .and_then(|file| file.take(MAX_REPORT + 1).read_to_end(&mut stdout))
            .map_err(|_| Stopped::Unusable)?;
        if stdout.len() as u64 > MAX_REPORT {
            return Err(Stopped::Unusable);
        }
        Ok(Finished { status, stdout })
    }

    fn check(&self, pdf: &[u8], cancel: &CancelToken) -> ValidationOutcome {
        use ValidationOutcome::Unavailable;
        let not_runnable = Unavailable(UnavailableValidator::NotRunnable);
        let executable = match self.executable() {
            Ok(path) => path,
            Err(why) => return Unavailable(why),
        };
        let Ok(directory) = RunDirectory::create(&self.scratch) else {
            return not_runnable;
        };
        let written = directory
            .file("document.pdf")
            .and_then(|(path, mut file)| file.write_all(pdf).map(|()| path));
        let Ok(input) = written else {
            return not_runnable;
        };
        let arguments = ["--flavour", "2u", "--format", "json"].map(std::ffi::OsStr::new);
        let arguments: Vec<_> = arguments.into_iter().chain([input.as_os_str()]).collect();
        match self.run(executable, &directory, &arguments, self.deadline, cancel) {
            Ok(finished) => outcome(finished),
            Err(Stopped::TimedOut) => ValidationOutcome::TimedOut,
            Err(Stopped::Unusable) => not_runnable,
        }
    }

    fn version(&self, executable: &Path) -> Option<String> {
        let directory = RunDirectory::create(&self.scratch).ok()?;
        let arguments = [std::ffi::OsStr::new("--version")];
        let cancel = CancelToken::default();
        let finished = self
            .run(
                executable,
                &directory,
                &arguments,
                VERSION_DEADLINE,
                &cancel,
            )
            .ok()?;
        let text = String::from_utf8(finished.stdout).ok()?;
        let line = text.lines().map(str::trim).find(|line| !line.is_empty())?;
        finished
            .status
            .success()
            .then(|| line.chars().take(100).collect())
    }
}

fn supervise(
    child: &mut Child,
    output: &Path,
    deadline: Duration,
    cancel: &CancelToken,
) -> Result<ExitStatus, Stopped> {
    let started = Instant::now();
    loop {
        let stop = match child.try_wait() {
            Ok(Some(status)) => return Ok(status),
            Ok(None) if started.elapsed() >= deadline => Stopped::TimedOut,
            Ok(None)
                if cancel.is_cancelled()
                    || fs::metadata(output).is_ok_and(|found| found.len() > MAX_REPORT) =>
            {
                Stopped::Unusable
            }
            Ok(None) => {
                thread::sleep(POLL);
                continue;
            }
            Err(_) => Stopped::Unusable,
        };
        // Failures to kill or wait mean the child is already gone.
        let _ = child.kill();
        let _ = child.wait();
        return Err(stop);
    }
}

/// Passed only for exactly one job with one compliant PDF/A-2U result. A tool
/// that failed without a report, as without Java, could not be run.
fn outcome(finished: Finished) -> ValidationOutcome {
    let parsed: Option<Value> = serde_json::from_slice(&finished.stdout).ok();
    if parsed.is_none() && !finished.status.success() {
        return ValidationOutcome::Unavailable(UnavailableValidator::NotRunnable);
    }
    let report = parsed.as_ref().map(|json| &json["report"]);
    let result = report.and_then(only_result);
    let profile = result
        .and_then(|result| result["profileName"].as_str())
        .unwrap_or_default();
    let passed = result.is_some_and(|result| result["compliant"] == Value::Bool(true))
        && profile.to_ascii_uppercase().contains(PROFILE);
    let run = ValidationReport {
        tool: TOOL.to_owned(),
        version: report
            .and_then(release)
            .unwrap_or_else(|| "unknown".to_owned()),
        profile: profile.to_owned(),
        report: finished.stdout,
    };
    if passed {
        ValidationOutcome::Passed(run)
    } else {
        ValidationOutcome::Failed(run)
    }
}

/// The validation result of the only job, written as an object or as a list of
/// one by different releases.
fn only_result(report: &Value) -> Option<&Value> {
    let [job] = report["jobs"].as_array()?.as_slice() else {
        return None;
    };
    match &job["validationResult"] {
        Value::Array(results) => match results.as_slice() {
            [result] => Some(result),
            _ => None,
        },
        result @ Value::Object(_) => Some(result),
        _ => None,
    }
}

fn release(report: &Value) -> Option<String> {
    let releases = report["buildInformation"]["releaseDetails"].as_array()?;
    let core = releases.iter().find(|release| release["id"] == "core");
    let release = core.or_else(|| releases.first())?;
    release["version"].as_str().map(str::to_owned)
}

impl ValidatorPort for VeraPdfValidator {
    fn validate(&self, pdf: &[u8], cancel: &CancelToken) -> ValidationOutcome {
        self.check(pdf, cancel)
    }

    fn status(&self) -> ValidatorStatus {
        let display = self
            .executable
            .as_ref()
            .map(|path| path.display().to_string());
        let found = self.executable().and_then(|path| {
            self.version(path)
                .ok_or(UnavailableValidator::VersionUnreadable)
        });
        let (state, version) = match found {
            Ok(version) => (ValidatorState::Ready, Some(version)),
            Err(why) => (ValidatorState::Unavailable(why), None),
        };
        ValidatorStatus {
            state,
            executable_display: display,
            version,
        }
    }
}

#[cfg(test)]
#[path = "../tests/support/fake_validator.rs"]
mod fake_validator;

#[cfg(test)]
mod tests {
    use super::{fake_validator::Fake, *};

    #[test]
    fn fr_tpl_11_fake_validator() {
        use UnavailableValidator::{NotConfigured, NotRunnable};
        use ValidationOutcome::{Failed, Passed, TimedOut, Unavailable};
        let work = tempfile::tempdir().unwrap();
        let fake = Fake::compile(work.path(), "passed");
        let scratch = work.path().join("scratch");
        let configured = |path: Option<PathBuf>| VeraPdfValidator::new(path, scratch.clone());
        let run =
            |validator: &VeraPdfValidator| validator.validate(b"%PDF-1.7", &CancelToken::default());
        let validator = configured(Some(fake.executable.clone()));

        let Passed(report) = run(&validator) else {
            panic!("a compliant PDF/A-2u is passed");
        };
        assert_eq!(report.version, "1.28.1");
        assert!(report.profile.contains("PDF/A-2U"));
        assert!(report.report.starts_with(b"{"));
        assert_eq!(validator.status().state, ValidatorState::Ready);

        for mode in ["non_compliant", "other_profile", "two_jobs", "junk"] {
            fake.set(mode);
            assert!(matches!(run(&validator), Failed(_)), "{mode}");
        }
        fake.set("crash");
        assert_eq!(run(&validator), Unavailable(NotRunnable));
        fake.set("hang");
        let hasty = VeraPdfValidator {
            deadline: Duration::from_millis(200),
            ..configured(Some(fake.executable.clone()))
        };
        assert_eq!(run(&hasty), TimedOut);

        assert_eq!(run(&configured(None)), Unavailable(NotConfigured));
        let missing = configured(Some(work.path().join("missing")));
        assert_eq!(run(&missing), Unavailable(NotRunnable));
        assert_eq!(
            missing.status().state,
            ValidatorState::Unavailable(NotRunnable)
        );
        // Nothing of a run stays behind.
        assert_eq!(fs::read_dir(&scratch).unwrap().count(), 0);
    }
}
