//! Checks every backend and the mock apply the same way.

use wl_domain::ExternalInterface;

use crate::{BackendError, CursorV2, Exposure, OperationId, PageRequest, QueryHash, Result};

/// The row count of a page, after the limit and the cursor shape are checked.
pub fn page_bounds(page: &PageRequest) -> Result<u16> {
    let limit = page.limit()?;
    if let Some(cursor) = &page.cursor {
        cursor.validate()?;
    }
    Ok(limit)
}

/// A cursor continues the list that issued it and no other: the operation and
/// the hash of the query without paging must both be the request's.
pub fn verify_cursor(cursor: &CursorV2, op: OperationId, query: &QueryHash) -> Result<()> {
    let own = cursor.v == CursorV2::VERSION && cursor.op == op.code() && cursor.qh == *query;
    if own {
        Ok(())
    } else {
        Err(BackendError::CursorMismatch)
    }
}

/// No record has the requested identifier.
pub fn not_found<T>() -> Result<T> {
    Err(BackendError::NotFound)
}

/// The caller's revision must be the stored one: `REVISION_CONFLICT` otherwise.
pub fn check_revision(current: i64, expected: i64) -> Result<()> {
    if current == expected {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

/// An operation the interface is never offered is refused, whatever the mode.
pub fn deny_hidden(op: OperationId, interface: ExternalInterface) -> Result<()> {
    let spec = op.spec();
    let exposure = match interface {
        ExternalInterface::Cli => spec.cli,
        ExternalInterface::Mcp => spec.mcp,
    };
    if exposure == Exposure::Hidden {
        Err(BackendError::AccessDenied)
    } else {
        Ok(())
    }
}
