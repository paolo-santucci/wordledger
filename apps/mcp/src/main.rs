//! Headless stdio MCP adapter for the synthetic WordLegger development record.
//!
//! The adapter is a thin, typed boundary. It owns no SQL, no filesystem paths
//! and no policy administration: every operation goes through `Backend`, whose
//! implementation re-reads the local authorization policy before acting.
//!
//! Two properties matter for the MCP contract:
//!
//! * Startup fails closed. A disabled or unreadable policy rejects the launch
//!   before any protocol request is served.
//! * A runtime disable or unreadable policy terminates the session (only
//!   `ACCESS_DENIED` does), while every individual call still re-evaluates
//!   authorization. The advertised
//!   catalogue is the implemented operation registry, not a grant: a tool
//!   discovered while a mode was enabled cannot be used after that mode is
//!   revoked.

use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, JsonObject, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig, Tool,
    },
    service::RequestContext,
    transport::stdio,
};
use std::sync::Arc;
use std::time::Duration;

use wl_backend_api::{Backend, BackendError, DemoRecord};
use wl_backend_local::LocalBackend;

/// Bounded revocation poll, matching the bootstrap supervisor.
const POLICY_POLL: Duration = Duration::from_millis(500);
/// Bounded grace for transport cleanup before a revoked session is terminated.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(1);

struct Server {
    backend: LocalBackend,
}

impl Server {
    fn new(backend: LocalBackend) -> Self {
        Self { backend }
    }

    async fn read_demo(&self) -> Result<CallToolResult, ErrorData> {
        let backend = self.backend.clone();
        match tokio::task::spawn_blocking(move || backend.read_demo()).await {
            Ok(Ok(record)) => record_result(record),
            Ok(Err(error)) => Ok(backend_failure(error)),
            Err(_) => Err(ErrorData::internal_error("WORKER_FAILED", None)),
        }
    }

    async fn increment_demo(&self, expected_revision: i64) -> Result<CallToolResult, ErrorData> {
        let backend = self.backend.clone();
        match tokio::task::spawn_blocking(move || backend.increment_demo(expected_revision)).await {
            Ok(Ok(record)) => record_result(record),
            Ok(Err(error)) => Ok(backend_failure(error)),
            Err(_) => Err(ErrorData::internal_error("WORKER_FAILED", None)),
        }
    }
}

/// Structured success payload: the record is the complete authorized result.
fn record_result(record: DemoRecord) -> Result<CallToolResult, ErrorData> {
    match serde_json::to_value(record) {
        Ok(value) => Ok(CallToolResult::structured(value)),
        Err(_) => Err(ErrorData::internal_error("SERIALIZATION_FAILED", None)),
    }
}

/// Build an input schema object without a fallible conversion.
fn schema(value: serde_json::Value) -> Arc<JsonObject> {
    match value {
        serde_json::Value::Object(map) => Arc::new(map),
        _ => Arc::new(JsonObject::new()),
    }
}

/// The implemented operation registry. Only tools that are actually wired to a
/// typed backend operation are advertised (MCP-01, CAP-04).
fn implemented_tools() -> Vec<Tool> {
    vec![
        Tool::new(
            "read_demo",
            "Read the synthetic WordLegger development counter. Requires read access.",
            schema(serde_json::json!({
                "type": "object",
                "properties": {},
                "additionalProperties": false
            })),
        ),
        Tool::new(
            "increment_demo",
            "Increment the synthetic development counter only if expected_revision still matches. Requires Read & write.",
            schema(serde_json::json!({
                "type": "object",
                "properties": {
                    "expected_revision": {
                        "type": "integer",
                        "description": "Revision the caller last observed; the write fails if it changed."
                    }
                },
                "required": ["expected_revision"],
                "additionalProperties": false
            })),
        ),
    ]
}

/// Turn a backend failure into a caller-visible, code-only tool error. No
/// policy state, paths or business content are disclosed (MCP-04).
fn backend_failure(error: BackendError) -> CallToolResult {
    CallToolResult::structured_error(failure_payload(error))
}

fn failure_payload(error: BackendError) -> serde_json::Value {
    match error.reason_code() {
        Some(reason) => serde_json::json!({ "error": error.code(), "reason": reason }),
        None => serde_json::json!({ "error": error.code() }),
    }
}

/// Only a revocation closes the session. A busy or unusable dataset is reported
/// per call and may recover while the client stays connected.
fn ends_session(error: BackendError) -> bool {
    error == BackendError::AccessDenied
}

fn revision_argument(arguments: Option<JsonObject>) -> Result<i64, ErrorData> {
    let mut arguments = arguments.unwrap_or_default();
    let value = arguments
        .remove("expected_revision")
        .ok_or_else(|| ErrorData::invalid_params("MISSING_ARGUMENT", None))?;
    let revision = value
        .as_i64()
        .ok_or_else(|| ErrorData::invalid_params("INVALID_ARGUMENT", None))?;
    if !arguments.is_empty() {
        return Err(ErrorData::invalid_params("UNKNOWN_ARGUMENT", None));
    }
    Ok(revision)
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Synthetic development records only. Authorization is evaluated on every call.",
        )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        // The catalogue is static; it is the implemented registry, not a grant.
        // A stale list cannot authorize a call because `call_tool` re-checks
        // policy through the backend on every request. Per-mode filtering of
        // `increment_demo` needs a backend access-mode accessor; until that
        // exists the call-time guard is the enforcement point.
        Ok(ListToolsResult::with_all_items(implemented_tools()))
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let name = request.name;
        let arguments = request.arguments;
        match &*name {
            "read_demo" => {
                if arguments.is_some_and(|arguments| !arguments.is_empty()) {
                    return Err(ErrorData::invalid_params("UNKNOWN_ARGUMENT", None));
                }
                Ok(self.read_demo().await?.into())
            }
            "increment_demo" => {
                let expected_revision = revision_argument(arguments)?;
                Ok(self.increment_demo(expected_revision).await?.into())
            }
            _ => Err(ErrorData::invalid_params("UNKNOWN_TOOL", None)),
        }
    }
}

/// Run the blocking policy probe off the async executor. A probe that does not
/// complete cannot vouch for the grant, so it counts as a denial.
async fn check_access(backend: LocalBackend) -> Result<(), BackendError> {
    match tokio::task::spawn_blocking(move || backend.check_read_access()).await {
        Ok(result) => result,
        Err(_) => Err(BackendError::AccessDenied),
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    // Instruction 13: reject a disabled or unreadable interface at startup.
    let backend = LocalBackend::mcp()?;
    check_access(backend.clone()).await?;

    let mut service = Server::new(backend).serve(stdio()).await?;

    // Bounded supervisor: a runtime disable or an unreadable policy, both
    // reported as `ACCESS_DENIED`, closes the session. Read-only/Read & write transitions keep the session open; the
    // per-call backend guard enforces the current mode on every tool call.
    //
    // `stdio()` reads from Tokio's blocking stdin, which cancellation cannot
    // interrupt. `close_with_timeout` bounds cleanup; the explicit exit then
    // terminates the session even if that read is still pending.
    let monitor = LocalBackend::mcp()?;
    loop {
        if service.is_transport_closed() {
            service.close_with_timeout(SHUTDOWN_GRACE).await?;
            return Ok(());
        }

        if check_access(monitor.clone()).await.is_err_and(ends_session) {
            let _ = service.close_with_timeout(SHUTDOWN_GRACE).await;
            std::process::exit(0);
        }

        tokio::time::sleep(POLICY_POLL).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wl_backend_api::PathRejection;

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
            failure_payload(BackendError::Busy),
            serde_json::json!({ "error": "MAINTENANCE_BUSY" })
        );
        assert_eq!(
            failure_payload(BackendError::DestinationRejected(
                PathRejection::NotWritable
            )),
            serde_json::json!({ "error": "DESTINATION_REJECTED", "reason": "NOT_WRITABLE" })
        );
    }
}
