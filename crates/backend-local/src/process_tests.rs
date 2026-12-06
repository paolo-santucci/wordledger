use super::*;
use std::{
    fs,
    process::{Child, Command, Stdio},
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

const CHILD_ACTION: &str = "WL_AUTHORIZATION_TEST_ACTION";
const CHILD_ROOT: &str = "WL_AUTHORIZATION_TEST_ROOT";

fn wait_for<T>(mut probe: impl FnMut() -> Option<T>) -> T {
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(result) = probe() {
            return result;
        }
        assert!(Instant::now() < deadline, "test subprocess timed out");
        thread::sleep(Duration::from_millis(10));
    }
}

struct TestChild(Child);

impl TestChild {
    fn spawn(root: &Path, action: &str) -> Self {
        Self(
            Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "process_tests::child_operation", "--nocapture"])
                .env(CHILD_ACTION, action)
                .env(CHILD_ROOT, root)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .spawn()
                .unwrap(),
        )
    }

    fn finish(&mut self) {
        let status = wait_for(|| self.0.try_wait().unwrap());
        assert!(status.success(), "child operation failed: {status}");
    }
}

impl Drop for TestChild {
    fn drop(&mut self) {
        if matches!(self.0.try_wait(), Ok(None)) {
            let _ = self.0.kill();
        }
        let _ = self.0.wait();
    }
}

// The dispatcher and its synchronization hooks are compiled only into the Rust
// test executable. No shipped adapter can run these fixture commands.
#[test]
fn child_operation() {
    let Ok(action) = std::env::var(CHILD_ACTION) else {
        return;
    };
    let root = PathBuf::from(std::env::var_os(CHILD_ROOT).unwrap());
    match action.as_str() {
        "hold-write" => {
            let cli = LocalBackend::external(root.clone(), ExternalInterface::Cli);
            let result = cli.invoke(Capability::Write, |service| {
                fs::write(root.join("guard-held"), []).unwrap();
                wait_for(|| root.join("commit-now").exists().then_some(()));
                service.increment(0)
            });
            assert_eq!(
                result.unwrap(),
                DemoRecord {
                    value: 1,
                    revision: 1
                }
            );
        }
        "read-mcp" => {
            let mcp = LocalBackend::external(root, ExternalInterface::Mcp);
            assert_eq!(
                mcp.read_demo().unwrap(),
                DemoRecord {
                    value: 0,
                    revision: 0
                }
            );
        }
        "denied-write" => {
            let cli = LocalBackend::external(root, ExternalInterface::Cli);
            assert!(matches!(
                cli.increment_demo(1),
                Err(BackendError::AccessDenied)
            ));
        }
        _ => panic!("unknown test subprocess action"),
    }
}

#[test]
fn restrictive_acknowledgement_waits_for_an_external_mutation_in_another_process() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = GuiBackend::initialize(root).unwrap();
    let cli = ExternalInterface::Cli;
    let allowed = gui.set_policy(cli, AccessMode::ReadWrite, 0, true).unwrap();
    gui.set_policy(ExternalInterface::Mcp, AccessMode::ReadOnly, 0, true)
        .unwrap();

    let mut writer = TestChild::spawn(root, "hold-write");
    wait_for(|| root.join("guard-held").exists().then_some(()));
    assert_eq!(gui.read_demo().unwrap().revision, 0);
    TestChild::spawn(root, "read-mcp").finish();

    thread::scope(|scope| {
        let (started_tx, started_rx) = mpsc::channel();
        let (ack_tx, ack_rx) = mpsc::channel();
        let gui = &gui;
        scope.spawn(move || {
            started_tx.send(()).unwrap();
            let result = gui.set_policy(cli, AccessMode::ReadOnly, allowed.revision, false);
            ack_tx.send((result, gui.read_demo())).unwrap();
        });
        started_rx.recv_timeout(Duration::from_secs(2)).unwrap();
        assert!(matches!(
            ack_rx.recv_timeout(Duration::from_millis(150)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ));
        fs::write(root.join("commit-now"), []).unwrap();
        let (policy, record_at_ack) = ack_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        assert_eq!(policy.unwrap().mode, AccessMode::ReadOnly);
        assert_eq!(record_at_ack.unwrap().revision, 1);
    });

    writer.finish();
    TestChild::spawn(root, "denied-write").finish();
    assert_eq!(gui.read_demo().unwrap().revision, 1);
}

#[test]
fn terminating_the_process_holding_authorization_releases_its_guard() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = GuiBackend::initialize(root).unwrap();
    let cli = ExternalInterface::Cli;
    let allowed = gui.set_policy(cli, AccessMode::ReadWrite, 0, true).unwrap();
    let mut writer = TestChild::spawn(root, "hold-write");
    wait_for(|| root.join("guard-held").exists().then_some(()));

    writer.0.kill().unwrap();
    assert!(!writer.0.wait().unwrap().success());
    gui.set_policy(cli, AccessMode::Disabled, allowed.revision, false)
        .unwrap();
    TestChild::spawn(root, "denied-write").finish();
    assert_eq!(
        gui.read_demo().unwrap(),
        DemoRecord {
            value: 0,
            revision: 0
        }
    );
}

#[test]
fn restrictive_update_times_out_without_acknowledging_a_change() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let gui = GuiBackend::initialize(root).unwrap();
    let cli = ExternalInterface::Cli;
    let allowed = gui.set_policy(cli, AccessMode::ReadWrite, 0, true).unwrap();
    let writer = TestChild::spawn(root, "hold-write");
    wait_for(|| root.join("guard-held").exists().then_some(()));

    let start = Instant::now();
    let result = gui.set_policy(cli, AccessMode::Disabled, allowed.revision, false);
    assert!(matches!(result, Err(BackendError::Storage)));
    assert!(start.elapsed() < Duration::from_secs(8));
    assert_eq!(gui.policy(cli).unwrap(), allowed);
    drop(writer);
}
