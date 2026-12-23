//! Shared harness of the MCP process tests: a profile, a session over the real
//! `wordledger-mcp` executable, and the helpers that read its replies.
//!
//! These launch the executable, speak newline-delimited JSON-RPC over its
//! stdin/stdout, and use a dedicated development profile so the tests never
//! read or write the interactive development dataset.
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
    AccessMode, DatasetAdmin, ExternalInterface, OperationId, PolicyAdmin, UserConfirmed,
};
use wl_backend_local::GuiBackend;
use wl_platform::{DEVELOPMENT_PROFILE_ENV, development_profile_dir};

#[path = "../../../../tests/support/executable.rs"]
mod executable;

const REPLY_TIMEOUT: Duration = Duration::from_secs(10);

pub struct Profile {
    pub name: String,
    pub path: PathBuf,
}

impl Profile {
    /// A profile with the MCP mode set and a dataset created by its owner.
    pub fn new(mode: AccessMode) -> Self {
        let profile = Self::without_dataset(mode);
        GuiBackend::open_profile(&profile.name)
            .unwrap()
            .create_dataset(UserConfirmed::by_owner())
            .unwrap();
        profile
    }

    pub fn without_dataset(mode: AccessMode) -> Self {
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

pub struct Session {
    pub profile: Profile,
    child: Child,
    stdin: Option<ChildStdin>,
    lines: Receiver<Option<String>>,
    stderr: Option<JoinHandle<String>>,
    next_id: i64,
}

impl Session {
    pub fn spawn(mode: AccessMode) -> Self {
        Self::start(Profile::new(mode))
    }

    pub fn start(profile: Profile) -> Self {
        let mut child = Command::new(executable::built_executable(env!(
            "CARGO_BIN_EXE_wordledger-mcp"
        )))
        .env(DEVELOPMENT_PROFILE_ENV, &profile.name)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("launch wordledger-mcp");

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

    pub fn initialize(&mut self) {
        let response = self.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "wordledger-phase0-test", "version": "0.0.0" }
            }),
        );
        assert!(
            response.get("error").is_none(),
            "initialize failed: {response}"
        );
        self.notify("notifications/initialized", json!({}));
    }

    pub fn request(&mut self, method: &str, params: Value) -> Value {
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

    pub fn notify(&mut self, method: &str, params: Value) {
        self.send(json!({
            "jsonrpc": "2.0",
            "method": method,
            "params": params
        }));
    }

    pub fn send(&mut self, message: Value) {
        let stdin = self.stdin.as_mut().expect("stdin is open");
        writeln!(stdin, "{message}").expect("write request");
        stdin.flush().expect("flush request");
    }

    pub fn recv_line(&self) -> String {
        match self.lines.recv_timeout(REPLY_TIMEOUT) {
            Ok(Some(line)) => line,
            Ok(None) => panic!("server closed stdout before replying"),
            Err(error) => panic!("timed out waiting for a server reply: {error}"),
        }
    }

    pub fn read_line(&self) -> Option<String> {
        match self.lines.recv_timeout(REPLY_TIMEOUT) {
            Ok(line) => line,
            Err(error) => panic!("timed out waiting for the session to end: {error}"),
        }
    }

    pub fn tools(&mut self) -> Vec<String> {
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

    pub fn call(&mut self, name: &str, arguments: Value) -> Value {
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

    /// Like `call`, but a session that ended before replying gives `None`.
    pub fn call_or_end(&mut self, name: &str, arguments: Value) -> Option<Value> {
        self.next_id += 1;
        let id = self.next_id;
        self.send(json!({
            "jsonrpc": "2.0",
            "id": id,
            "method": "tools/call",
            "params": { "name": name, "arguments": arguments }
        }));
        loop {
            let line = self.lines.recv_timeout(REPLY_TIMEOUT).ok()??;
            let message: Value = serde_json::from_str(line.trim_end()).ok()?;
            if message.get("id") == Some(&json!(id)) {
                return Some(message["result"].clone());
            }
        }
    }

    pub fn set_mode(&self, desired: AccessMode) {
        let gui = GuiBackend::open_profile(&self.profile.name).unwrap();
        let current = gui.policy(ExternalInterface::Mcp).unwrap();
        gui.set_policy(ExternalInterface::Mcp, desired, current.revision, true)
            .unwrap();
    }

    pub fn shutdown(mut self) {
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

    pub fn expect_terminated(mut self) {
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

pub fn expect_startup_rejection(profile: Profile) {
    let mut child = Command::new(executable::built_executable(env!(
        "CARGO_BIN_EXE_wordledger-mcp"
    )))
    .env(DEVELOPMENT_PROFILE_ENV, &profile.name)
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()
    .expect("launch wordledger-mcp");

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
pub fn payload(result: &Value) -> Value {
    if let Some(value) = result.get("structuredContent") {
        return value.clone();
    }
    let text = result["content"][0]["text"].as_str().expect("text content");
    serde_json::from_str(text).expect("JSON payload")
}

pub fn assert_tool_error(result: &Value, code: &str) {
    assert_eq!(
        result["isError"],
        json!(true),
        "expected tool error: {result}"
    );
    assert_eq!(payload(result)["code"], json!(code), "{result}");
}

/// The `result` of a successful call.
pub fn assert_success(result: &Value) -> Value {
    assert_ne!(
        result["isError"],
        json!(true),
        "unexpected tool error: {result}"
    );
    payload(result)["result"].clone()
}

/// The tool names the registry offers to MCP in `mode`, in registry order.
pub fn registry_tools(mode: AccessMode) -> Vec<String> {
    OperationId::ALL
        .iter()
        .filter(|op| op.spec().mcp.permits(mode))
        .map(|op| op.code().replace('.', "_"))
        .collect()
}

pub fn new_client(key: &str) -> Value {
    json!({ "kind": "client", "name": "Synthetic", "idempotency_key": key })
}
