//! Structured, code-only tool failures and the session rule (FR-04, AD-24).
//!
//! Every failure of a tool call is one `CallToolResult::structured_error` whose
//! payload is `{ "code": ..., "reason"?: ... }` and nothing else: no message
//! text, path, SQL fragment or business content. Only `ACCESS_DENIED` ends the
//! session; every other failure is reported per call and the session continues.

use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use wl_backend_api::BackendError;

use crate::tools::{CallError, UNKNOWN_TOOL};

const WORKER_FAILED: &str = "WORKER_FAILED";
const SERIALIZATION_FAILED: &str = "SERIALIZATION_FAILED";

/// The whole failure payload: a code, and a reason only when there is one.
fn payload(code: &str, reason: Option<&str>) -> Value {
    match reason {
        Some(reason) => json!({ "code": code, "reason": reason }),
        None => json!({ "code": code }),
    }
}

fn failure(code: &str, reason: Option<&str>) -> CallToolResult {
    CallToolResult::structured_error(payload(code, reason))
}

/// A tool name the registry never offers to MCP.
pub fn unknown_tool() -> CallToolResult {
    failure(UNKNOWN_TOOL, None)
}

/// The blocking worker of a call did not complete.
pub fn worker_failed() -> CallToolResult {
    failure(WORKER_FAILED, None)
}

/// The caller-visible failure of a call. No policy state, path or business
/// content is disclosed (MCP-04).
pub fn call_failure(error: CallError) -> CallToolResult {
    match error {
        CallError::Backend(error) => failure(error.code(), error.reason_code()),
        CallError::Protocol(code) => failure(code, None),
        CallError::Serialization => failure(SERIALIZATION_FAILED, None),
    }
}

/// Only a revocation closes the session. A busy or unusable dataset is reported
/// per call and may recover while the client stays connected.
pub fn ends_session(error: BackendError) -> bool {
    error == BackendError::AccessDenied
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::PathRejection;

    fn body(error: CallError) -> Value {
        call_failure(error)
            .structured_content
            .expect("a structured failure")
    }

    #[test]
    fn only_revocation_ends_the_session() {
        assert!(ends_session(BackendError::AccessDenied));
        for error in [
            BackendError::Busy,
            BackendError::DatasetDamaged,
            BackendError::Storage,
            BackendError::PermissionDenied,
        ] {
            assert!(!ends_session(error), "{error}");
        }
    }

    #[test]
    fn tool_errors_carry_the_code_and_the_reason_when_present() {
        assert_eq!(
            body(CallError::Backend(BackendError::Busy)),
            json!({ "code": "MAINTENANCE_BUSY" })
        );
        assert_eq!(
            body(CallError::Backend(BackendError::DestinationRejected(
                PathRejection::NotWritable
            ))),
            json!({ "code": "DESTINATION_REJECTED", "reason": "NOT_WRITABLE" })
        );
    }

    #[test]
    fn protocol_problems_and_worker_failures_are_codes_too() {
        assert_eq!(
            body(CallError::Protocol("UNKNOWN_ARGUMENT")),
            json!({ "code": "UNKNOWN_ARGUMENT" })
        );
        assert_eq!(
            body(CallError::Serialization),
            json!({ "code": "SERIALIZATION_FAILED" })
        );
        assert_eq!(
            unknown_tool().structured_content,
            Some(json!({ "code": "UNKNOWN_TOOL" }))
        );
        assert_eq!(
            worker_failed().structured_content,
            Some(json!({ "code": "WORKER_FAILED" }))
        );
    }
}
