//! FR-01, FR-11 and FR-12: what an external interface is offered is read from
//! the policy store on every call, and an unreadable store offers nothing.

#[path = "support/profile.rs"]
mod profile;

use std::fs;

use profile::{Profile, isolated};
use wl_backend_api::{AccessMode, BackendError, ExternalInterface, OperationId};
use wl_backend_local::LocalBackend;

const MCP: ExternalInterface = ExternalInterface::Mcp;

fn mcp() -> LocalBackend {
    LocalBackend::mcp().expect("an MCP backend")
}

/// The set the registry allows, computed without the backend.
fn expected(mode: AccessMode) -> Vec<OperationId> {
    OperationId::ALL
        .iter()
        .copied()
        .filter(|op| op.spec().mcp.permits(mode))
        .collect()
}

fn policy_file(profile: &Profile) -> std::path::PathBuf {
    profile.root.join("access.sqlite")
}

#[test]
fn fr_mcp_01_offered_matches_registry() {
    isolated("fr_mcp_01_offered_matches_registry", |profile| {
        let backend = mcp();
        for mode in [
            AccessMode::Disabled,
            AccessMode::ReadOnly,
            AccessMode::ReadWrite,
        ] {
            profile.set_mode(MCP, mode);
            let offered = backend.offered(MCP).unwrap();
            assert_eq!(offered, expected(mode), "{mode:?}");
            // Hand-built samples: a read, a write and a hidden operation.
            let has = |op| offered.contains(&op);
            assert!(!has(OperationId::PaymentAllocate), "{mode:?}");
            assert_eq!(
                has(OperationId::ClientCreate),
                mode == AccessMode::ReadWrite
            );
            assert_eq!(has(OperationId::ClientList), mode != AccessMode::Disabled);
        }
        profile.set_mode(MCP, AccessMode::Disabled);
        assert!(backend.offered(MCP).unwrap().is_empty());
    });
}

#[test]
fn fr_mcp_01_policy_rewrite_changes_the_next_answer() {
    isolated(
        "fr_mcp_01_policy_rewrite_changes_the_next_answer",
        |profile| {
            let backend = mcp();
            profile.set_mode(MCP, AccessMode::ReadOnly);
            let before = backend.offered(MCP).unwrap();
            profile.set_mode(MCP, AccessMode::ReadWrite);
            let after = backend.offered(MCP).unwrap();
            assert_ne!(before, after);
            assert_eq!(after, expected(AccessMode::ReadWrite));
        },
    );
}

#[test]
fn fr_mcp_01_corrupt_policy_offers_nothing() {
    isolated("fr_mcp_01_corrupt_policy_offers_nothing", |profile| {
        profile.set_mode(MCP, AccessMode::ReadWrite);
        fs::write(policy_file(profile), b"not a database").unwrap();
        assert_eq!(mcp().offered(MCP), Err(BackendError::AccessDenied));
    });
}
