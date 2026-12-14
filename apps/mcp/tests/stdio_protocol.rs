//! Process-level MCP protocol tests.
//!
//! These launch the real `wordlegger-mcp` executable, speak newline-delimited
//! JSON-RPC over its stdin/stdout, and use a dedicated development profile so
//! the tests never read or write the interactive development dataset.
//!
//! Policy is seeded through the same GUI composition root used in production
//! (`GuiBackend::open_profile` + `PolicyAdmin`); the adapter itself only ever
//! sees the `Backend` view.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread::JoinHandle;
use std::time::Duration;

use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, CivilDateTime, CrmBackend, DatasetAdmin, ExternalInterface, FinanceBackend,
    InvoiceDetail, ItemPricing, NewClient, NewInvoiceDraft, NewJob, PartyKind, PolicyAdmin,
    PricingMode, RateChoice, UserConfirmed, WorkBackend,
};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "../../cli/tests/support/bad_dataset.rs"]
mod bad_dataset;
#[path = "../../../tests/support/executable.rs"]
mod executable;

use bad_dataset::{BadDataset, data_files};

const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

struct Profile {
    name: String,
    path: PathBuf,
}

impl Profile {
    /// A profile with the MCP mode set and a dataset created by its owner.
    fn new(mode: AccessMode) -> Self {
        let profile = Self::without_dataset(mode);
        GuiBackend::open_profile(&profile.name)
            .unwrap()
            .create_dataset(UserConfirmed::by_owner())
            .unwrap();
        profile
    }

    fn without_dataset(mode: AccessMode) -> Self {
        let token = tempfile::Builder::new()
            .prefix("mcp-")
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

        // Composition-root fixture: initializes the policy store and seeds the
        // MCP mode. The child process only reads the resulting policy.
        {
            let gui = GuiBackend::open_profile(&name).unwrap();
            let current = gui.policy(ExternalInterface::Mcp).unwrap();
            gui.set_policy(ExternalInterface::Mcp, mode, current.revision, true)
                .unwrap();
        }

        Self { name, path }
    }
}

impl Drop for Profile {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.path);
    }
}

struct Session {
    profile: Profile,
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Option<String>>,
    stderr: Option<JoinHandle<String>>,
    next_id: i64,
}

impl Session {
    fn spawn(mode: AccessMode) -> Self {
        Self::start(Profile::new(mode))
    }

    fn start(profile: Profile) -> Self {
        let mut child = Command::new(executable::built_executable(env!(
            "CARGO_BIN_EXE_wordlegger-mcp"
        )))
        .env(DEVELOPMENT_PROFILE_ENV, &profile.name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch wordlegger-mcp");

        let stdin = child.stdin.take().expect("child stdin");
        let stdout = child.stdout.take().expect("child stdout");
        let stderr = child.stderr.take().expect("child stderr");

        let (sender, lines) = mpsc::channel();
        let _reader = std::thread::spawn(move || {
            let mut reader = BufReader::new(stdout);
            loop {
                let mut line = String::new();
                match reader.read_line(&mut line) {
                    Ok(0) | Err(_) => {
                        let _ = sender.send(None);
                        break;
                    }
                    Ok(_) => {
                        if sender.send(Some(line)).is_err() {
                            break;
                        }
                    }
                }
            }
        });
        let stderr = std::thread::spawn(move || {
            let mut text = String::new();
            let _ = BufReader::new(stderr).read_to_string(&mut text);
            text
        });

        let mut session = Self {
            profile,
            child,
            stdin: Some(stdin),
            lines,
            stderr: Some(stderr),
            next_id: 0,
        };
        session.initialize();
        session
    }

    fn initialize(&mut self) {
        let response = self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "wordlegger-phase0-test", "version": "0.0.0" }
            }),
        );
        assert!(
            response.get("error").is_none(),
            "initialize failed: {response}"
        );
        self.notify("notifications/initialized", json!({}));
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": method,
            "params": params
        }));
        loop {
            let line = self.recv_line();
            let message: Value = serde_json::from_str(line.trim_end()).unwrap_or_else(|_| {
                panic!("stdout carried non-protocol data instead of JSON-RPC: {line:?}")
            });
            if message.get("id") == Some(&json!(id)) {
                return message;
            }
        }
    }

    fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        }));
    }

    fn send(&mut self, message: Value) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        writeln!(stdin, "{message}").expect("write request");
        stdin.flush().expect("flush request");
    }

    fn recv_line(&self) -> String {
        match self.lines.recv_timeout(REPLY_TIMEOUT) {
            Ok(Some(line)) => line,
            Ok(None) => panic!("server closed stdout before replying"),
            Err(error) => panic!("timed out waiting for a server reply: {error}"),
        }
    }

    fn read_line(&self) -> Option<String> {
        match self.lines.recv_timeout(REPLY_TIMEOUT) {
            Ok(line) => line,
            Err(error) => panic!("timed out waiting for the session to end: {error}"),
        }
    }

    fn tools(&mut self) -> Vec<String> {
        let response = self.request("tools/list", json!({}));
        assert!(
            response.get("error").is_none(),
            "tools/list failed: {response}"
        );
        response["result"]["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
            .collect()
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let response = self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        );
        assert!(
            response.get("error").is_none(),
            "protocol error calling {name}: {response}"
        );
        response["result"].clone()
    }

    fn set_mode(&self, desired: AccessMode) {
        let gui = GuiBackend::open_profile(&self.profile.name).unwrap();
        let current = gui.policy(ExternalInterface::Mcp).unwrap();
        gui.set_policy(ExternalInterface::Mcp, desired, current.revision, true)
            .unwrap();
    }

    fn shutdown(mut self) {
        drop(self.stdin.take());
        while self.read_line().is_some() {}
        let status = self.child.wait().expect("wait for server exit");
        let stderr = self
            .stderr
            .take()
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        assert!(status.success(), "server exited with {status}: {stderr}");
    }

    fn expect_terminated(mut self) {
        // Keep stdin open: only the revocation supervisor may end the session.
        while self.read_line().is_some() {}
        let status = self.child.wait().expect("wait for server exit");
        let stderr = self
            .stderr
            .take()
            .and_then(|handle| handle.join().ok())
            .unwrap_or_default();
        assert!(status.success(), "server exited with {status}: {stderr}");
        assert!(
            self.stdin.is_some(),
            "the test must keep stdin open until the supervisor terminates"
        );
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        if let Some(handle) = self.stderr.take() {
            let _ = handle.join();
        }
    }
}

fn expect_startup_rejection(profile: Profile) {
    let mut child = Command::new(executable::built_executable(env!(
        "CARGO_BIN_EXE_wordlegger-mcp"
    )))
    .env(DEVELOPMENT_PROFILE_ENV, &profile.name)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .expect("launch wordlegger-mcp");

    let deadline = Duration::from_secs(10);
    let mut waited = Duration::ZERO;
    let status = loop {
        if let Some(status) = child.try_wait().expect("poll server") {
            break status;
        }
        if waited >= deadline {
            let _ = child.kill();
            let _ = child.wait();
            panic!("server did not reject startup");
        }
        std::thread::sleep(Duration::from_millis(50));
        waited += Duration::from_millis(50);
    };

    let mut stdout = String::new();
    child
        .stdout
        .take()
        .expect("stdout")
        .read_to_string(&mut stdout)
        .expect("read stdout");
    let mut stderr = String::new();
    child
        .stderr
        .take()
        .expect("stderr")
        .read_to_string(&mut stderr)
        .expect("read stderr");
    let _ = child.wait();

    assert!(
        !status.success(),
        "server accepted invalid startup: {status}"
    );
    assert!(
        stdout.is_empty(),
        "protocol stdout must stay clean: {stdout:?}"
    );
    assert!(
        stderr.contains("ACCESS_DENIED"),
        "unexpected startup diagnostics: {stderr:?}"
    );
}

/// Read the structured payload, tolerating a client-visible text fallback.
fn payload(result: &Value) -> Value {
    if let Some(value) = result.get("structuredContent") {
        return value.clone();
    }
    let text = result["content"][0]["text"].as_str().expect("text content");
    serde_json::from_str(text).expect("JSON payload")
}

fn assert_tool_error(result: &Value, code: &str) {
    assert_eq!(
        result["isError"],
        json!(true),
        "expected tool error: {result}"
    );
    assert_eq!(payload(result)["error"], json!(code), "{result}");
}

fn assert_success(result: &Value) -> Value {
    assert_ne!(
        result["isError"],
        json!(true),
        "unexpected tool error: {result}"
    );
    payload(result)
}

#[test]
fn disabled_policy_is_rejected_at_startup() {
    expect_startup_rejection(Profile::new(AccessMode::Disabled));
}

#[test]
fn unreadable_policy_is_rejected_at_startup() {
    let profile = Profile::new(AccessMode::ReadOnly);
    std::fs::write(profile.path.join("access.sqlite"), b"not a SQLite database").unwrap();
    expect_startup_rejection(profile);
}

#[test]
fn read_only_serves_reads_and_denies_writes() {
    let mut session = Session::spawn(AccessMode::ReadOnly);

    assert_eq!(
        assert_success(&session.call("read_demo", json!({}))),
        json!({ "value": 0, "revision": 0 })
    );
    assert_tool_error(
        &session.call("increment_demo", json!({ "expected_revision": 0 })),
        "ACCESS_DENIED",
    );

    session.shutdown();
}

#[test]
fn read_rejects_unexpected_arguments_and_identity() {
    let mut session = Session::spawn(AccessMode::ReadOnly);

    let response = session.request(
        "tools/call",
        json!({
            "name": "read_demo",
            "arguments": { "interface": "mcp" }
        }),
    );
    assert_eq!(response["error"]["message"], json!("UNKNOWN_ARGUMENT"));

    session.shutdown();
}

#[test]
fn runtime_mode_changes_apply_per_call_and_stale_discovery_is_denied() {
    let mut session = Session::spawn(AccessMode::ReadOnly);
    assert_success(&session.call("read_demo", json!({})));

    // Re-enabling takes effect without restarting the session.
    session.set_mode(AccessMode::ReadWrite);
    let first = session.call("increment_demo", json!({ "expected_revision": 0 }));
    assert_eq!(assert_success(&first), json!({ "value": 1, "revision": 1 }));

    // This catalogue is now known to the client under Read & write.
    assert_eq!(session.tools(), vec!["read_demo", "increment_demo"]);

    // Downgrade: the discovered write tool no longer has a right.
    session.set_mode(AccessMode::ReadOnly);
    assert_tool_error(
        &session.call("increment_demo", json!({ "expected_revision": 1 })),
        "ACCESS_DENIED",
    );
    assert_success(&session.call("read_demo", json!({})));

    session.shutdown();
}

#[test]
fn runtime_disable_terminates_the_session() {
    let mut session = Session::spawn(AccessMode::ReadOnly);
    assert_success(&session.call("read_demo", json!({})));

    session.set_mode(AccessMode::Disabled);
    session.expect_terminated();
}

#[test]
fn write_is_revision_checked_and_input_is_narrow() {
    let mut session = Session::spawn(AccessMode::ReadWrite);

    assert_success(&session.call("increment_demo", json!({ "expected_revision": 0 })));
    assert_tool_error(
        &session.call("increment_demo", json!({ "expected_revision": 0 })),
        "REVISION_CONFLICT",
    );

    let missing = session.request(
        "tools/call",
        json!({ "name": "increment_demo", "arguments": {} }),
    );
    assert_eq!(missing["error"]["message"], json!("MISSING_ARGUMENT"));

    let unknown = session.request(
        "tools/call",
        json!({
            "name": "increment_demo",
            "arguments": { "expected_revision": 1, "interface": "mcp" }
        }),
    );
    assert_eq!(unknown["error"]["message"], json!("UNKNOWN_ARGUMENT"));

    let unknown_tool = session.request("tools/call", json!({ "name": "run_sql", "arguments": {} }));
    assert_eq!(unknown_tool["error"]["message"], json!("UNKNOWN_TOOL"));

    session.shutdown();
}

#[test]
fn transport_close_shuts_down_cleanly() {
    let session = Session::spawn(AccessMode::ReadOnly);
    session.shutdown();
}

#[test]
fn an_absent_or_empty_store_is_never_created_or_changed() {
    for (content, code) in [
        (None, "DATASET_NOT_INITIALIZED"),
        (Some(b""), "DATASET_DAMAGED"),
    ] {
        let profile = Profile::without_dataset(AccessMode::ReadWrite);
        let root = profile.path.clone();
        let store = root.join("business.sqlite");
        if let Some(content) = content {
            std::fs::write(&store, content).unwrap();
        }
        let mut session = Session::start(profile);

        assert_tool_error(&session.call("read_demo", json!({})), code);
        assert_tool_error(
            &session.call("increment_demo", json!({ "expected_revision": 0 })),
            code,
        );

        assert_eq!(
            std::fs::read(&store).ok(),
            content.map(|bytes| bytes.to_vec())
        );
        for name in ["business.sqlite-wal", "profile.sqlite", "datasets"] {
            assert!(!root.join(name).exists(), "{name}");
        }
        session.shutdown();
    }
}

#[test]
fn every_bad_dataset_is_refused_per_call_and_left_unchanged() {
    for case in BadDataset::ALL {
        let profile = Profile::without_dataset(AccessMode::ReadWrite);
        let root = profile.path.clone();
        let gui = GuiBackend::open_profile(&profile.name).unwrap();
        case.arrange(&gui, &root);
        let before = data_files(&root);
        let mut session = Session::start(profile);

        for result in [
            session.call("read_demo", json!({})),
            session.call("increment_demo", json!({ "expected_revision": 0 })),
        ] {
            assert_eq!(result["isError"], json!(true), "{case:?}: {result}");
            assert_eq!(
                payload(&result),
                json!({ "error": case.code() }),
                "{case:?}"
            );
        }

        assert_eq!(data_files(&root), before, "{case:?}");
        session.shutdown();
    }
}

/// Takes a profile lock as a maintenance operation in another process would.
fn hold(root: &std::path::Path, lock: &str) -> std::fs::File {
    let file = std::fs::File::options()
        .create(true)
        .truncate(false)
        .read(true)
        .write(true)
        .open(root.join(lock))
        .unwrap();
    file.try_lock().unwrap();
    file
}

#[test]
fn a_busy_or_damaged_dataset_keeps_the_session_until_it_is_disabled() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    let root = session.profile.path.clone();
    let held = [hold(&root, "maintenance.lock"), hold(&root, "dataset.lock")];
    // Longer than the policy monitor's poll.
    std::thread::sleep(Duration::from_millis(1200));

    assert_tool_error(&session.call("read_demo", json!({})), "MAINTENANCE_BUSY");
    drop(held);
    assert_success(&session.call("read_demo", json!({})));

    let dataset = std::fs::read_dir(root.join("datasets"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap();
    std::fs::write(dataset.path().join("business.sqlite"), b"not a database").unwrap();
    std::thread::sleep(Duration::from_millis(1200));
    assert_tool_error(&session.call("read_demo", json!({})), "DATASET_DAMAGED");

    session.set_mode(AccessMode::Disabled);
    session.expect_terminated();
}

/// A draft invoice for one completed job, made by the owner: the record a
/// definitive finance call would act on.
fn draft_invoice(profile: &Profile) -> InvoiceDetail {
    let gui = GuiBackend::open_profile(&profile.name).unwrap();
    let client = NewClient {
        kind: PartyKind::Client,
        name: "Synthetic".into(),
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
    let client = gui.create_client(&client, None).unwrap().id;
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("12.50".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2001-02-03T04:05").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    gui.create_invoice_draft(&draft, None).unwrap()
}

/// FR-49, NFR-06, EC-43: Read & write gives MCP no way to a finance operation.
#[test]
fn no_finance_tool_is_listed_and_a_definitive_call_changes_nothing() {
    let profile = Profile::new(AccessMode::ReadWrite);
    let draft = draft_invoice(&profile);
    let root = profile.path.clone();
    let before = data_files(&root);
    let mut session = Session::start(profile);

    assert_eq!(session.tools(), ["read_demo", "increment_demo"]);
    let target = json!({ "id": draft.id, "expected_revision": draft.revision });
    for name in [
        "issue_invoice",
        "invoice.issue",
        "void_invoice",
        "record_payment",
        "record_refund",
        "allocate_payment",
        "record_adjustment",
    ] {
        let response = session.request(
            "tools/call",
            json!({ "name": name, "arguments": target.clone() }),
        );
        assert_eq!(
            response["error"]["message"],
            json!("UNKNOWN_TOOL"),
            "{name}"
        );
    }
    let generic = session.request(
        "tools/call",
        json!({
            "name": "increment_demo",
            "arguments": { "expected_revision": 0, "operation": "invoice.issue" }
        }),
    );
    assert_eq!(generic["error"]["message"], json!("UNKNOWN_ARGUMENT"));
    // Read before the session, which owns the profile, removes it.
    assert_eq!(data_files(&root), before);
    session.shutdown();
}
