//! Bounded keyset paging and the filters of the list operations.

use std::fmt;
use std::str::FromStr;

use serde::de::{Deserializer, Error as _};
use serde::{Deserialize, Serialize, Serializer};
use wl_domain::{CivilDate, PartyKind, QuoteStatus, WorkStatus};

use crate::{
    BackendError, ClientId, DocumentStatus, OperationId, ProjectId, RequestProblem, Result,
    ServiceGroupId, ServiceId,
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
    /// Rows matching the whole query, not the page. `None` where a list does
    /// not count; the job and invoice lists fill it with the same predicate.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub total: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Direction {
    Asc,
    Desc,
}

/// How a list is ordered: an optional group key first, then one typed key.
/// The record id breaks every tie, so a page boundary never repeats or skips
/// a row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "K: Deserialize<'de>"))]
pub struct SortSpec<K> {
    #[serde(default)]
    pub group: Option<K>,
    pub key: K,
    pub direction: Direction,
}

/// An inclusive range of civil dates on one declared date field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DateRange<F> {
    pub field: F,
    #[serde(default)]
    pub from: Option<CivilDate>,
    #[serde(default)]
    pub to: Option<CivilDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobSortKey {
    Code,
    Name,
    Client,
    Status,
    AssignedAt,
    DeadlineAt,
    Amount,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobDateField {
    DeadlineAt,
    AssignedAt,
    CompletedAt,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceSortKey {
    Number,
    IssueOn,
    DueOn,
    Client,
    Total,
    Status,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum InvoiceDateField {
    IssueOn,
    DueOn,
}

impl Default for SortSpec<JobSortKey> {
    fn default() -> Self {
        Self {
            group: None,
            key: JobSortKey::DeadlineAt,
            direction: Direction::Asc,
        }
    }
}

impl Default for SortSpec<InvoiceSortKey> {
    fn default() -> Self {
        Self {
            group: None,
            key: InvoiceSortKey::IssueOn,
            direction: Direction::Desc,
        }
    }
}

const MAX_SEARCH_CHARS: usize = 256;
const MAX_SEARCH_TERMS: usize = 16;

/// Text a user searches for: trimmed, 1..=256 characters, at most 16 terms.
///
/// It names no SQL or full-text syntax; the store that runs the search owns
/// the escaping. NFC normalisation joins this type with the domain's search
/// text (TASK-59), which replaces it.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct SearchText(String);

impl SearchText {
    pub fn new(text: &str) -> Result<Self> {
        let text = text.trim();
        let bounded = (1..=MAX_SEARCH_CHARS).contains(&text.chars().count())
            && text.split_whitespace().count() <= MAX_SEARCH_TERMS;
        if bounded {
            Ok(Self(text.to_owned()))
        } else {
            Err(BackendError::SearchQueryInvalid)
        }
    }

    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl TryFrom<String> for SearchText {
    type Error = BackendError;

    fn try_from(text: String) -> Result<Self> {
        Self::new(&text)
    }
}

impl From<SearchText> for String {
    fn from(text: SearchText) -> Self {
        text.0
    }
}

/// A list the cursor of which is bound to the query that issued it.
pub trait ListQuery {
    const OPERATION: OperationId;

    /// Every field that changes which rows come back or in what order, in a
    /// fixed layout, and nothing about the page. Hashing it gives
    /// [`QueryHash`]; a field added to the query must be added here.
    fn canonical(&self) -> String;
}

impl ListQuery for JobQuery {
    const OPERATION: OperationId = OperationId::JobList;

    fn canonical(&self) -> String {
        format!(
            "job.list/1|client={:?}|membership={:?}|status={:?}|sort={:?}|search={:?}|date={:?}",
            self.client, self.membership, self.status, self.sort, self.search, self.date
        )
    }
}

impl ListQuery for InvoiceQuery {
    const OPERATION: OperationId = OperationId::InvoiceList;

    fn canonical(&self) -> String {
        format!(
            "invoice.list/1|client={:?}|status={:?}|overdue_only={}|sort={:?}|search={:?}|date={:?}",
            self.client, self.status, self.overdue_only, self.sort, self.search, self.date
        )
    }
}

const QUERY_HASH_BYTES: usize = 16;

/// The first 16 bytes of the SHA-256 of a query's canonical text, as 32
/// lowercase hex digits. The digest is computed where the cursor is issued.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct QueryHash([u8; QUERY_HASH_BYTES]);

impl QueryHash {
    /// Keeps the first 16 bytes; `None` for a digest that is shorter.
    pub fn from_digest(digest: &[u8]) -> Option<Self> {
        let head = digest.get(..QUERY_HASH_BYTES)?;
        head.try_into().ok().map(Self)
    }
}

impl fmt::Display for QueryHash {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(formatter, "{byte:02x}"))
    }
}

impl FromStr for QueryHash {
    type Err = BackendError;

    fn from_str(text: &str) -> Result<Self> {
        let lowercase_hex = |byte: &u8| matches!(byte, b'0'..=b'9' | b'a'..=b'f');
        if text.len() != 2 * QUERY_HASH_BYTES || !text.bytes().all(|b| lowercase_hex(&b)) {
            return Err(BackendError::CursorMismatch);
        }
        let mut bytes = [0u8; QUERY_HASH_BYTES];
        for (index, byte) in bytes.iter_mut().enumerate() {
            let pair = &text[2 * index..2 * index + 2];
            *byte = u8::from_str_radix(pair, 16).map_err(|_| BackendError::CursorMismatch)?;
        }
        Ok(Self(bytes))
    }
}

impl Serialize for QueryHash {
    fn serialize<S: Serializer>(&self, serializer: S) -> std::result::Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for QueryHash {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> std::result::Result<Self, D::Error> {
        let text = String::deserialize(deserializer)?;
        text.parse().map_err(D::Error::custom)
    }
}

/// The payload inside a v2 cursor. The issuer encodes it as base64url JSON of
/// at most 512 ASCII bytes (see [`Cursor::validate`]); this crate holds no
/// JSON, hash or base64 code, so encoding and hashing live with the issuer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CursorV2 {
    pub v: u16,
    /// The code of the operation that issued the cursor.
    pub op: String,
    pub qh: QueryHash,
    /// The sort value of the last row, as text.
    pub key: String,
    /// The record id of the last row, as text.
    pub id: String,
}

impl CursorV2 {
    pub const VERSION: u16 = 2;

    pub fn new(
        op: OperationId,
        qh: QueryHash,
        key: impl Into<String>,
        id: impl Into<String>,
    ) -> Self {
        Self {
            v: Self::VERSION,
            op: op.code().to_owned(),
            qh,
            key: key.into(),
            id: id.into(),
        }
    }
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
    /// Deadline, ascending, unless the caller says otherwise.
    pub sort: SortSpec<JobSortKey>,
    pub search: Option<SearchText>,
    pub date: Option<DateRange<JobDateField>>,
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
    /// Issue date, newest first, unless the caller says otherwise.
    pub sort: SortSpec<InvoiceSortKey>,
    pub search: Option<SearchText>,
    pub date: Option<DateRange<InvoiceDateField>>,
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
