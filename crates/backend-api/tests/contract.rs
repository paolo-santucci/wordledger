//! The contract helpers shared by the backends and the mock (SP-spec M6 5.1.2).

use wl_backend_api::contract::{check_revision, deny_hidden, not_found, page_bounds};
use wl_backend_api::{
    BackendError, CONTRACT_VERSION, Cursor, ExternalInterface, MAX_PAGE_SIZE, OperationId,
    PageRequest, RequestProblem,
};

fn page(limit: Option<u16>) -> PageRequest {
    PageRequest {
        limit,
        cursor: None,
    }
}

#[test]
fn contract_version_is_four() {
    assert_eq!(CONTRACT_VERSION, 4);
}

#[test]
fn fr_arch_06_contract_helpers_page_limit() {
    assert_eq!(page_bounds(&page(Some(MAX_PAGE_SIZE))), Ok(500));
    assert_eq!(
        page_bounds(&page(Some(501))),
        Err(BackendError::InvalidRequest(RequestProblem::PageSize))
    );
    assert_eq!(
        page_bounds(&page(Some(0))),
        Err(BackendError::InvalidRequest(RequestProblem::PageSize))
    );
    assert_eq!(
        page_bounds(&page(None)),
        Ok(wl_backend_api::DEFAULT_PAGE_SIZE)
    );
}

#[test]
fn fr_arch_06_contract_helpers_cursor_shape() {
    let request = PageRequest {
        limit: Some(10),
        cursor: Some(Cursor(String::new())),
    };
    assert_eq!(
        page_bounds(&request),
        Err(BackendError::InvalidRequest(RequestProblem::Cursor))
    );
}

#[test]
fn fr_arch_06_contract_helpers_revision_conflict() {
    assert_eq!(check_revision(7, 7), Ok(()));
    let conflict = check_revision(7, 6).unwrap_err();
    assert_eq!(conflict.code(), "REVISION_CONFLICT");
}

#[test]
fn fr_arch_06_contract_helpers_not_found() {
    let missing: Result<(), BackendError> = not_found();
    assert_eq!(missing.unwrap_err().code(), "NOT_FOUND");
}

#[test]
fn fr_arch_06_contract_helpers_hidden_for_interface() {
    // client.archive: CLI confirms, MCP never sees it.
    assert_eq!(
        deny_hidden(OperationId::ClientArchive, ExternalInterface::Cli),
        Ok(())
    );
    assert_eq!(
        deny_hidden(OperationId::ClientArchive, ExternalInterface::Mcp),
        Err(BackendError::AccessDenied)
    );
    // proposal.approve is offered to neither.
    for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
        assert_eq!(
            deny_hidden(OperationId::ProposalApprove, interface),
            Err(BackendError::AccessDenied)
        );
    }
    assert_eq!(
        deny_hidden(OperationId::ProposalCreate, ExternalInterface::Mcp),
        Ok(())
    );
}
