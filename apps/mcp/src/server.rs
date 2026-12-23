//! The MCP server: the protocol handler over the generated catalogue.
//!
//! The handler owns no SQL, no filesystem path and no policy administration:
//! every call goes through `LocalBackend`, which re-reads the local policy
//! before acting. The advertised catalogue is the registry's offer for the
//! current mode, not a grant: a tool discovered while a mode was enabled cannot
//! be used after that mode is revoked, because every call is checked again.

use rmcp::{
    ErrorData, RoleServer, ServerHandler,
    model::{
        CallToolRequestParams, CallToolResponse, CallToolResult, ListToolsResult,
        PaginatedRequestParams, ServerCapabilities, ServerConfig,
    },
    service::RequestContext,
};
use serde_json::{Value, json};
use wl_backend_api::{BackendError, ExternalInterface};
use wl_backend_local::LocalBackend;

use crate::errors::{call_failure, unknown_tool, worker_failed};
use crate::tools;

pub struct Server {
    backend: LocalBackend,
}

impl Server {
    pub fn new(backend: LocalBackend) -> Self {
        Self { backend }
    }
}

/// A successful tool result: the value is the complete authorized result.
fn success(value: Value) -> CallToolResult {
    CallToolResult::structured(json!({ "result": value }))
}

impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build()).with_instructions(
            "Business tools for the WordLedger owner. Authorization is evaluated on every call; \
             changes that move money or destroy data are prepared as proposals for the owner.",
        )
    }

    async fn list_tools(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListToolsResult, ErrorData> {
        // The policy is read on every list: the catalogue follows the mode as it
        // stands now and `Disabled` offers nothing.
        let backend = self.backend.clone();
        let offered = tokio::task::spawn_blocking(move || backend.offered(ExternalInterface::Mcp))
            .await
            .map_err(|_| ErrorData::internal_error("WORKER_FAILED", None))?;
        match offered {
            Ok(offered) => Ok(ListToolsResult::with_all_items(tools::advertised(&offered))),
            Err(error) if error == BackendError::AccessDenied => {
                Err(ErrorData::invalid_request(error.code(), None))
            }
            Err(error) => Err(ErrorData::internal_error(error.code(), None)),
        }
    }

    async fn call_tool(
        &self,
        request: CallToolRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<CallToolResponse, ErrorData> {
        let Some(op) = tools::operation_for(&request.name) else {
            return Ok(unknown_tool().into());
        };
        let arguments = request.arguments.unwrap_or_default();

        let backend = self.backend.clone();
        let outcome =
            tokio::task::spawn_blocking(move || tools::call(&backend, op, arguments)).await;
        Ok(match outcome {
            Ok(Ok(value)) => success(value),
            Ok(Err(error)) => call_failure(error),
            Err(_) => worker_failed(),
        }
        .into())
    }
}
