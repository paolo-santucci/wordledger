//! M6 MCP safety: structured code-only errors, page bounds, the forbidden
//! operation classes and path-free results (FR-03, FR-04, FR-06, FR-07;
//! NFR-M6-04).
//!
//! The tests drive the real `wordlegger-mcp` executable over stdio. Fixtures
//! are synthetic and the expected values are written by hand.

use serde_json::{Value, json};
use wl_backend_api::{AccessMode, CapabilityClass, Exposure, OperationId};

#[allow(dead_code)]
#[path = "../../cli/tests/support/bad_dataset.rs"]
mod bad_dataset;
#[allow(dead_code)]
#[path = "support/session.rs"]
mod session;

use bad_dataset::data_files;
use session::{Session, assert_success, new_client, payload, registry_tools};

const FORBIDDEN_CLASSES: [CapabilityClass; 5] = [
    CapabilityClass::Financial,
    CapabilityClass::Destructive,
    CapabilityClass::Maintenance,
    CapabilityClass::Admin,
    CapabilityClass::Export,
];

/// The names a client could try for an operation besides its tool name.
const FORBIDDEN_KEYS: [&str; 4] = ["bytes", "path", "external_path", "content_base64"];

/// A tool error is a code, and a reason only when there is one.
fn assert_code_only(result: &Value, expected: Value) {
    assert_eq!(
        result["isError"],
        json!(true),
        "expected tool error: {result}"
    );
    assert_eq!(payload(result), expected, "{result}");
}

/// What makes a string an absolute host path: POSIX root, drive letter or UNC.
fn is_absolute_host_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    text.starts_with('/') || text.starts_with("\\\\") || drive
}

/// Every forbidden key and absolute path found anywhere in a result.
fn walk(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                if FORBIDDEN_KEYS.contains(&key.as_str()) {
                    found.push(format!("key {key}"));
                }
                walk(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| walk(item, found)),
        Value::String(text) if is_absolute_host_path(text) => found.push(format!("path {text}")),
        _ => {}
    }
}

fn violations(value: &Value) -> Vec<String> {
    let mut found = Vec::new();
    walk(value, &mut found);
    found
}

/// FR-03: 100 is the ceiling; 101 and every malformed size are refused without rows.
#[test]
fn fr_mcp_01_page_bounds() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    for index in 0..101 {
        assert_success(&session.call("client_create", new_client(&format!("bound-{index}"))));
    }

    let default = assert_success(&session.call("client_list", json!({})));
    assert_eq!(default["rows"].as_array().map(Vec::len), Some(50));
    assert!(default["next"].is_string(), "{default}");

    let largest = assert_success(&session.call("client_list", json!({ "limit": 100 })));
    assert_eq!(largest["rows"].as_array().map(Vec::len), Some(100));

    let refused = json!({ "code": "INVALID_REQUEST", "reason": "PAGE_SIZE" });
    for limit in [json!(101), json!(0), json!(-1), json!(1.5), json!("10")] {
        let result = session.call("client_list", json!({ "limit": limit }));
        assert_code_only(&result, refused.clone());
    }

    let long_cursor = "c".repeat(513);
    let result = session.call("client_list", json!({ "cursor": long_cursor }));
    assert_code_only(
        &result,
        json!({ "code": "INVALID_REQUEST", "reason": "CURSOR" }),
    );
    session.shutdown();
}

/// FR-04: a failure is a code (and a reason), the session continues, and only a revocation ends it.
#[test]
fn fr_mcp_01_error_shape() {
    let mut session = Session::spawn(AccessMode::ReadOnly);

    let missing = session.call("client_get", json!({ "id": "0".repeat(32) }));
    assert_code_only(&missing, json!({ "code": "NOT_FOUND" }));
    assert_success(&session.call("client_list", json!({})));

    // Even a call that does not fit its tool is a tool error, not free text.
    assert_code_only(
        &session.call("run_sql", json!({})),
        json!({ "code": "UNKNOWN_TOOL" }),
    );
    assert_code_only(
        &session.call("client_list", json!({ "interface": "mcp" })),
        json!({ "code": "UNKNOWN_ARGUMENT" }),
    );
    assert_code_only(
        &session.call("client_get", json!({})),
        json!({ "code": "MISSING_ARGUMENT" }),
    );
    assert_success(&session.call("client_list", json!({})));

    // Revocation: the next call is ACCESS_DENIED (if the supervisor has not
    // already closed the session) and then the session is over.
    session.set_mode(AccessMode::Disabled);
    if let Some(result) = session.call_or_end("client_list", json!({})) {
        assert_code_only(&result, json!({ "code": "ACCESS_DENIED" }));
    }
    session.expect_terminated();
}

/// FR-06, NFR-M6-04: no forbidden-class operation is advertised or callable, under any name.
#[test]
fn fr_mcp_02_property() {
    let forbidden: Vec<OperationId> = OperationId::ALL
        .iter()
        .copied()
        .filter(|op| FORBIDDEN_CLASSES.contains(&op.spec().capability))
        .collect();
    assert!(!forbidden.is_empty());

    // Registry level, every mode including Disabled.
    for op in OperationId::ALL {
        assert!(
            !op.spec().mcp.permits(AccessMode::Disabled),
            "{}",
            op.code()
        );
    }
    for op in &forbidden {
        assert_eq!(op.spec().mcp, Exposure::Hidden, "{}", op.code());
    }

    // Wire level, both modes that start a session.
    for mode in [AccessMode::ReadOnly, AccessMode::ReadWrite] {
        let profile = session::Profile::new(mode);
        let root = profile.path.clone();
        let before = data_files(&root);
        let mut session = Session::start(profile);

        let listed = session.tools();
        assert_eq!(listed, registry_tools(mode));
        for op in &forbidden {
            let name = op.code().replace('.', "_");
            assert!(!listed.contains(&name), "{mode:?}: {name} is advertised");
        }

        for op in OperationId::ALL {
            let name = op.code().replace('.', "_");
            let is_forbidden = forbidden.contains(op);
            let aliases = [
                op.code().to_owned(),
                name.to_uppercase(),
                format!("{name} "),
            ];
            let exact = is_forbidden.then(|| name.clone());
            for alias in aliases.into_iter().chain(exact) {
                if alias == name && !is_forbidden {
                    continue;
                }
                let result = session.call(&alias, json!({}));
                assert_code_only(&result, json!({ "code": "UNKNOWN_TOOL" }));
            }
        }

        assert_eq!(data_files(&root), before, "{mode:?}");
        session.shutdown();
    }
}

/// FR-07: the walker finds what it must, and passes a relative display name.
#[test]
fn fr_mcp_02_result_walker_negative_control() {
    for seeded in [
        json!({ "bytes": "AAAA" }),
        json!({ "rows": [{ "path": "x" }] }),
        json!({ "external_path": "x" }),
        json!({ "a": { "content_base64": "AAAA" } }),
        json!({ "name": "/etc/x" }),
        json!({ "list": ["C:\\x"] }),
        json!({ "name": "C:/x" }),
        json!({ "name": "\\\\srv\\x" }),
    ] {
        assert!(!violations(&seeded).is_empty(), "{seeded}");
    }
    for clean in [
        json!({ "name": "report.pdf" }),
        json!({ "name": "Report C:draft" }),
        json!({ "rows": [], "next": null }),
        json!({ "when": "2026-12-16", "ratio": "1/2" }),
    ] {
        assert_eq!(violations(&clean), Vec::<String>::new(), "{clean}");
    }
}

/// FR-07: no result of an offered read tool carries bytes or a host path.
#[test]
fn fr_mcp_02_result_walker() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    let client = assert_success(&session.call(
        "client_create",
        json!({ "kind": "client", "name": "Report C:draft", "idempotency_key": "walker" }),
    ));

    let reads: Vec<OperationId> = OperationId::ALL
        .iter()
        .copied()
        .filter(|op| op.spec().mcp == Exposure::Read)
        .collect();
    assert!(!reads.is_empty());
    for op in reads {
        let name = op.code().replace('.', "_");
        for arguments in [json!({}), json!({ "id": client["id"] })] {
            let result = session.call(&name, arguments);
            assert_eq!(
                violations(&result),
                Vec::<String>::new(),
                "{name}: {result}"
            );
        }
    }
    session.shutdown();
}
