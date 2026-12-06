use rmcp::{ErrorData, ServiceExt, handler::server::router::tool::ToolRouter,
    model::*, tool, tool_handler, tool_router, transport::stdio};
use wl_backend_api::Backend;
use wl_backend_local::LocalBackend;

#[derive(Clone)]
struct Server { backend: LocalBackend, tool_router: ToolRouter<Self> }
#[tool_router]
impl Server {
    fn new(backend: LocalBackend) -> Self {
        Self { backend, tool_router: Self::tool_router() }
    }
    #[tool(description = "Read the synthetic WordLegger development counter")]
    async fn read_demo(&self) -> Result<CallToolResult, ErrorData> {
        let b = self.backend.clone();
        let result = tokio::task::spawn_blocking(move || b.read_demo()).await;
        match result {
            Ok(Ok(value)) => Ok(CallToolResult::success(vec![Content::text(
                serde_json::to_string(&value).map_err(|_| ErrorData::internal_error("SERIALIZATION_FAILED", None))?
            )])),
            Ok(Err(e)) => Ok(CallToolResult::error(vec![Content::text(e.to_string())])),
            Err(_) => Err(ErrorData::internal_error("WORKER_FAILED", None)),
        }
    }
}
#[tool_handler]
impl rmcp::ServerHandler for Server {
    fn get_info(&self) -> ServerInfo {
        ServerInfo {
            instructions: Some("Synthetic development records only.".into()),
            capabilities: ServerCapabilities::builder().enable_tools().build(),
            ..Default::default()
        }
    }
}
#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let b = LocalBackend::mcp()?;
    b.check_read_access()?;
    let service = Server::new(b).serve(stdio()).await?;
    // Revocation is enforced for every tool invocation independently of polling.
    // Terminate on disabled policy or unreadable policy.
    let monitor = LocalBackend::mcp()?;
    tokio::select! {
        result = service.waiting() => { result?; }
        _ = async {
            loop {
                tokio::time::sleep(std::time::Duration::from_millis(500)).await;
                let b = monitor.clone();
                if !matches!(tokio::task::spawn_blocking(move || b.check_read_access()).await, Ok(Ok(()))) { break; }
            }
        } => {}
    }
    Ok(())
}
