//! Bounded keyset paging and the filters of the list operations.

use serde::{Deserialize, Serialize};
use wl_domain::{PartyKind, QuoteStatus, WorkStatus};

use crate::{
    BackendError, ClientId, DocumentStatus, ProjectId, RequestProblem, Result, ServiceGroupId,
    ServiceId,
};

pub const DEFAULT_PAGE_SIZE: u16 = 100;
pub const MAX_PAGE_SIZE: u16 = 500;
const MAX_CURSOR_BYTES: usize = 512;

/// The page a list operation is asked for.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PageRequest {
    pub limit: Option<u16>,
    pub cursor: Option<Cursor>,
}

impl PageRequest {
    /// The number of rows to return.
    pub fn limit(&self) -> Result<u16> {
        match self.limit.unwrap_or(DEFAULT_PAGE_SIZE) {
            limit @ 1..=MAX_PAGE_SIZE => Ok(limit),
            _ => Err(BackendError::InvalidRequest(RequestProblem::PageSize)),
        }
    }
}

/// Opaque position after the last row of a page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Cursor(pub String);

impl Cursor {
    /// Checks the shape only; the issuer checks the content.
    pub fn validate(&self) -> Result<()> {
        let bounded = (1..=MAX_CURSOR_BYTES).contains(&self.0.len());
        if bounded && self.0.is_ascii() {
            Ok(())
        } else {
            Err(BackendError::InvalidRequest(RequestProblem::Cursor))
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Page<T> {
    pub rows: Vec<T>,
    /// `None` on the last page.
    pub next: Option<Cursor>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ArchivedFilter {
    #[default]
    Active,
    Archived,
    All,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ClientQuery {
    pub kind: Option<PartyKind>,
    pub archived: ArchivedFilter,
    /// Case-insensitive substring of code, name or company; at most 100 characters.
    pub search: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ContactQuery {
    pub client: ClientId,
    #[serde(default)]
    pub archived: ArchivedFilter,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HistoryQuery {
    pub client: ClientId,
    #[serde(default)]
    pub open_follow_ups_only: bool,
}

/// Filter of the service group, unit, ratio and special status lists.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CatalogQuery {
    pub archived: ArchivedFilter,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ServiceQuery {
    pub group: Option<ServiceGroupId>,
    pub archived: ArchivedFilter,
    pub search: Option<String>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PriceScope {
    #[default]
    All,
    General,
    Client(ClientId),
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct PriceQuery {
    pub scope: PriceScope,
    pub service: Option<ServiceId>,
    pub archived: ArchivedFilter,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct ProjectQuery {
    pub client: Option<ClientId>,
    pub status: Option<WorkStatus>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MembershipFilter {
    Project(ProjectId),
    Independent,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct JobQuery {
    pub client: Option<ClientId>,
    pub membership: Option<MembershipFilter>,
    pub status: Option<WorkStatus>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct QuoteQuery {
    pub client: Option<ClientId>,
    pub status: Option<QuoteStatus>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct InvoiceQuery {
    pub client: Option<ClientId>,
    pub status: Option<DocumentStatus>,
    pub overdue_only: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CreditNoteQuery {
    pub client: Option<ClientId>,
    pub status: Option<DocumentStatus>,
}

/// Filter of the payment and the refund list.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct CashQuery {
    pub client: Option<ClientId>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct RateQuery {
    pub currency: Option<String>,
}
