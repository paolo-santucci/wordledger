//! Snapshot helper, not a test of the product. `capture.py` copies this file to
//! `apps/mcp/tests/` of a throwaway copy of the sources and runs it there; it is
//! never compiled from this directory.
//!
//! It asks the real `wordledger-mcp` executable for `tools/list` in each mode
//! that offers tools, and writes the replies to `WL_MCP_DUMP`.

use serde_json::{Map, Value, json};
use wl_backend_api::AccessMode;

#[allow(dead_code)]
#[path = "support/session.rs"]
mod session;

use session::Session;

#[test]
fn dump_mcp_tools() {
    let target = std::env::var_os("WL_MCP_DUMP").expect("WL_MCP_DUMP names the output file");
    let mut modes = Map::new();
    for (name, mode) in [
        ("read_only", AccessMode::ReadOnly),
        ("read_write", AccessMode::ReadWrite),
    ] {
        let mut server = Session::spawn(mode);
        let response = server.request("tools/list", json!({}));
        let tools = response["result"]["tools"].clone();
        assert!(
            tools.as_array().is_some_and(|tools| !tools.is_empty()),
            "tools/list in {name}: {response}"
        );
        modes.insert(name.to_owned(), tools);
        server.shutdown();
    }
    std::fs::write(target, Value::Object(modes).to_string()).expect("write the dump");
}
