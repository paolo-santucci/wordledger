//! M6 MCP ancillary tools: the advertised set per mode, page bounds, the
//! forbidden classes and the shape of results (FR-01, FR-03, FR-06, FR-07;
//! NFR-M6-04).
//!
//! The tests drive the real `wordlegger-mcp` executable over stdio. Which tools
//! are offered in a mode is read from the operation registry, never from a hand
//! list, and the plan's named tools are checked against the registry too.
//! Fixtures are synthetic.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use wl_backend_api::{
    AccessMode, ArticleId, CapabilityClass, Exposure, FileAdmin, KnowledgeAdmin, KnowledgeBackend,
    OperationId, SaveArticle, UserChosenPath,
};
use wl_backend_local::GuiBackend;

#[allow(dead_code)]
#[path = "support/session.rs"]
mod session;

use session::{Profile, Session, assert_success, payload, registry_tools};

/// The families the ancillary wave added to the registry, by operation code prefix.
const ANCILLARY_PREFIXES: [&str; 9] = [
    "search.",
    "dashboard.",
    "calendar.",
    "reminder.",
    "timer.",
    "time_entry.",
    "kb.",
    "export.",
    "import.",
];

/// The keys no result may carry, and the shapes of an absolute host path.
const FORBIDDEN_KEYS: [&str; 4] = ["bytes", "path", "external_path", "content_base64"];

fn tool_name(op: OperationId) -> String {
    op.code().replace('.', "_")
}

fn ancillary_ops() -> Vec<OperationId> {
    OperationId::ALL
        .iter()
        .copied()
        .filter(|op| {
            ANCILLARY_PREFIXES
                .iter()
                .any(|prefix| op.code().starts_with(prefix))
        })
        .collect()
}

fn op_named(name: &str) -> OperationId {
    *OperationId::ALL
        .iter()
        .find(|op| tool_name(**op) == name)
        .unwrap_or_else(|| panic!("{name} is not in the registry"))
}

fn is_absolute_host_path(text: &str) -> bool {
    let bytes = text.as_bytes();
    let drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && matches!(bytes[2], b'\\' | b'/');
    text.starts_with('/') || text.starts_with("\\\\") || drive
}

fn violations(value: &Value, found: &mut Vec<String>) {
    match value {
        Value::Object(map) => {
            for (key, inner) in map {
                if FORBIDDEN_KEYS.contains(&key.as_str()) {
                    found.push(format!("key {key}"));
                }
                violations(inner, found);
            }
        }
        Value::Array(items) => items.iter().for_each(|item| violations(item, found)),
        Value::String(text) if is_absolute_host_path(text) => found.push(format!("path {text}")),
        _ => {}
    }
}

fn assert_code_only(result: &Value, expected: Value) {
    assert_eq!(
        result["isError"],
        json!(true),
        "expected tool error: {result}"
    );
    assert_eq!(payload(result), expected, "{result}");
}

/// A profile with a Business root and one article that has one attachment.
/// Returns the profile, the article id and the host strings that must not leak.
fn profile_with_attached_article(scratch: &Path) -> (Profile, ArticleId, Vec<String>) {
    let profile = Profile::new(AccessMode::ReadWrite);
    let root = scratch.join("business");
    fs::create_dir(&root).unwrap();
    let root = root.canonicalize().unwrap();
    let attachment = scratch.join("synthetic-attachment-name.txt");
    fs::write(&attachment, b"synthetic attachment\n").unwrap();

    let gui = GuiBackend::open_profile(&profile.name).unwrap();
    gui.business_root_set(&UserChosenPath::new(root.clone()))
        .unwrap();
    let article = gui
        .save_article(&SaveArticle {
            id: None,
            expected_revision: None,
            parent: None,
            title: "Guide".to_owned(),
            body: "# Guide\n".to_owned(),
        })
        .unwrap();
    let attached = gui
        .attach(
            article.id,
            &UserChosenPath::new(attachment.clone()),
            article.revision,
        )
        .unwrap();
    assert_eq!(attached.attachments.len(), 1);
    drop(gui);

    let hosts = vec![
        root.to_string_lossy().into_owned(),
        attachment.to_string_lossy().into_owned(),
        "synthetic-attachment-name".to_owned(),
    ];
    (profile, article.id, hosts)
}

/// FR-01, FR-06: the ancillary tools offered over the wire are those the
/// registry gives to MCP in the mode, and the named ones are where the plan puts them.
#[test]
fn fr_mcp_01_ancillary_list() {
    let ancillary = ancillary_ops();
    assert!(!ancillary.is_empty());

    let must_offer = [
        "search_records",
        "dashboard_get",
        "calendar_range",
        "reminder_save",
        "timer_start",
        "kb_save",
    ];
    let never_offered = [
        "export_records",
        "import_run",
        "kb_delete",
        "time_entry_correct",
        "time_entry_apply",
        "timer_recover",
        "search_rebuild",
    ];
    let writes = ["reminder_save", "timer_start", "kb_save"];

    for mode in [AccessMode::ReadOnly, AccessMode::ReadWrite] {
        let mut session = Session::spawn(mode);
        let listed = session.tools();
        assert_eq!(listed, registry_tools(mode), "{mode:?}");

        for op in &ancillary {
            assert_eq!(
                listed.contains(&tool_name(*op)),
                op.spec().mcp.permits(mode),
                "{mode:?}: {}",
                op.code()
            );
        }
        for name in must_offer {
            let expected = mode == AccessMode::ReadWrite || !writes.contains(&name);
            assert_eq!(
                listed.contains(&name.to_owned()),
                expected,
                "{mode:?}: {name}"
            );
        }
        for name in never_offered {
            assert!(!listed.contains(&name.to_owned()), "{mode:?}: {name}");
            assert_eq!(op_named(name).spec().mcp, Exposure::Hidden, "{name}");
        }
        session.shutdown();
    }
}

/// FR-06, NFR-M6-04: whatever the ancillary registry rows are, no operation of a
/// restricted class is offered, and a read-only mode offers no write.
#[test]
fn fr_mcp_01_ancillary_classes() {
    let restricted = [
        CapabilityClass::Financial,
        CapabilityClass::Destructive,
        CapabilityClass::Maintenance,
        CapabilityClass::Admin,
        CapabilityClass::Export,
    ];
    let read_only = registry_tools(AccessMode::ReadOnly);
    for op in ancillary_ops() {
        if restricted.contains(&op.spec().capability) {
            assert_eq!(op.spec().mcp, Exposure::Hidden, "{}", op.code());
        }
        if op.spec().capability != CapabilityClass::Read {
            assert!(
                !read_only.contains(&tool_name(op)),
                "{} is offered in read-only",
                op.code()
            );
        }
    }
}

/// FR-03: 100 is the ceiling for every paged ancillary tool; 101 is refused as PAGE_SIZE.
#[test]
fn fr_mcp_01_ancillary_page_bounds() {
    let mut session = Session::spawn(AccessMode::ReadWrite);

    let refused = json!({ "code": "INVALID_REQUEST", "reason": "PAGE_SIZE" });
    assert_code_only(
        &session.call("kb_list", json!({ "limit": 101 })),
        refused.clone(),
    );

    let listing = session.request("tools/list", json!({}));
    let paged: Vec<String> = listing["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter(|tool| tool["inputSchema"]["properties"].get("limit").is_some())
        .filter_map(|tool| tool["name"].as_str().map(str::to_owned))
        .collect();
    let ancillary: Vec<String> = ancillary_ops().into_iter().map(tool_name).collect();
    let paged_ancillary: Vec<&String> = paged
        .iter()
        .filter(|name| ancillary.contains(name))
        .collect();
    assert!(
        paged_ancillary.iter().any(|name| *name == "kb_list"),
        "kb_list takes a limit: {paged:?}"
    );

    for name in paged_ancillary {
        for limit in [json!(101), json!(0), json!(-1), json!(1.5), json!("10")] {
            // A tool with a required argument still needs it to reach the page check.
            let arguments = match name.as_str() {
                "search_records" => json!({ "text": "guide", "limit": limit }),
                _ => json!({ "limit": limit }),
            };
            let result = session.call(name, arguments);
            assert_code_only(&result, refused.clone());
        }
    }
    session.shutdown();
}

/// FR-06: a tool the registry never gives to MCP is unknown by name in every mode,
/// the session goes on, and nothing in the dataset changes.
#[test]
fn fr_mcp_02_hidden_ancillary_tools_are_unknown() {
    let hidden: Vec<OperationId> = ancillary_ops()
        .into_iter()
        .filter(|op| op.spec().mcp == Exposure::Hidden)
        .collect();
    assert!(hidden.iter().any(|op| op.code() == "export.records"));

    for mode in [AccessMode::ReadOnly, AccessMode::ReadWrite] {
        let mut session = Session::spawn(mode);
        for op in &hidden {
            for alias in [tool_name(*op), op.code().to_owned()] {
                let result = session.call(&alias, json!({}));
                assert_code_only(&result, json!({ "code": "UNKNOWN_TOOL" }));
            }
        }
        // A refusal by name is per call: the session still answers.
        assert_eq!(session.tools(), registry_tools(mode));
        session.shutdown();
    }
}

/// FR-04, FR-06: a write tool in read-only is refused with ACCESS_DENIED before its
/// arguments are read, and revoking the interface ends the session on the next call.
#[test]
fn fr_mcp_02_write_in_read_only_and_revocation() {
    let mut session = Session::spawn(AccessMode::ReadOnly);
    let writes: Vec<String> = ancillary_ops()
        .into_iter()
        .filter(|op| op.spec().mcp == Exposure::Write)
        .map(tool_name)
        .collect();
    assert!(writes.contains(&"kb_save".to_owned()));
    for name in &writes {
        let result = session.call(name, json!({ "not_an_argument": true }));
        assert_code_only(&result, json!({ "code": "ACCESS_DENIED" }));
    }

    session.set_mode(AccessMode::Disabled);
    if let Some(result) = session.call_or_end("kb_list", json!({})) {
        assert_code_only(&result, json!({ "code": "ACCESS_DENIED" }));
    }
    session.expect_terminated();
}

/// FR-07: a knowledgebase article with an attachment is shown by identity only:
/// no path, no bytes, no host name anywhere in its get, list or save results.
#[test]
fn fr_mcp_02_ancillary_results() {
    let scratch = tempfile::tempdir().unwrap();
    let (profile, article, hosts) = profile_with_attached_article(scratch.path());
    let id = json!(article.0.to_string());
    let mut session = Session::start(profile);

    let got = assert_success(&session.call("kb_get", json!({ "id": id })));
    assert_eq!(
        got["attachments"].as_array().map(Vec::len),
        Some(1),
        "{got}"
    );

    let listed = assert_success(&session.call("kb_list", json!({})));
    assert_eq!(listed["rows"].as_array().map(Vec::len), Some(1), "{listed}");
    let saved = assert_success(&session.call(
        "kb_save",
        json!({
            "id": id,
            "expected_revision": got["revision"],
            "title": "Guide",
            "body": "# Guide\nchanged\n"
        }),
    ));

    for (what, result) in [("kb_get", &got), ("kb_list", &listed), ("kb_save", &saved)] {
        let mut found = Vec::new();
        violations(result, &mut found);
        assert_eq!(found, Vec::<String>::new(), "{what}: {result}");
        let shown = result.to_string();
        for host in &hosts {
            assert!(!shown.contains(host.as_str()), "{what} leaks {host}");
        }
    }
    session.shutdown();
}

/// FR-07: no result of an offered ancillary read tool carries bytes or a host path.
#[test]
fn fr_mcp_02_ancillary_read_walker() {
    let mut session = Session::spawn(AccessMode::ReadWrite);
    let reads: Vec<OperationId> = ancillary_ops()
        .into_iter()
        .filter(|op| op.spec().mcp == Exposure::Read)
        .collect();
    assert!(reads.len() >= 6, "the ancillary reads: {reads:?}");
    for op in reads {
        let name = tool_name(op);
        for arguments in [json!({}), json!({ "id": "0".repeat(32) })] {
            let result = session.call(&name, arguments);
            let mut found = Vec::new();
            violations(&result, &mut found);
            assert_eq!(found, Vec::<String>::new(), "{name}: {result}");
        }
    }
    session.shutdown();
}
