//! Headless stdio MCP adapter for the WordLedger business record.
//!
//! The adapter is a thin, typed boundary. It owns no SQL, no filesystem paths
//! and no policy administration: every operation goes through the typed
//! backend, which re-reads the local authorization policy before acting. The
//! tool list, the input schemas and the call routing are all generated from the
//! operation registry (`tools.rs`, `schema.rs`).
//!
//! Two properties matter for the MCP contract:
//!
//! * Startup fails closed. A disabled or unreadable policy rejects the launch
//!   before any protocol request is served.
//! * A runtime disable or unreadable policy terminates the session (only
//!   `ACCESS_DENIED` does), while every individual call still re-evaluates
//!   authorization.

mod errors;
mod schema;
mod server;
mod tools;

use std::time::Duration;

use rmcp::{ServiceExt, transport::stdio};
use wl_backend_api::BackendError;
use wl_backend_local::LocalBackend;

use errors::ends_session;
use server::Server;

/// Bounded revocation poll, matching the bootstrap supervisor.
const POLICY_POLL: Duration = Duration::from_millis(500);
/// Bounded grace for transport cleanup before a revoked session is terminated.
const SHUTDOWN_GRACE: Duration = Duration::from_secs(1);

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
    // reported as `ACCESS_DENIED`, closes the session. Read-only/Read & write
    // transitions keep the session open; the per-call backend guard enforces
    // the current mode on every tool call.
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
