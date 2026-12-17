//! The invoices list on the shared grid (V18, C38 to C42, C71, C73): the column
//! catalogue, the rows as the grid reads them, the date range typed in the chip
//! and the requests a selection makes. The grid never sees the rows it sorts:
//! the backend orders them and counts them.
// <!-- CANON GAP: C42 asks for a scoped amount total beside the count; the
// invoice list carries no total of amounts, so the footer states rows only. -->

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date, parse_date};
use wl_backend_api::{
    CivilDate, ColumnId, DateRange, InvoiceDateField, InvoiceId, InvoiceQuery, InvoiceRow,
    InvoiceSortKey, Language, RecordId,
};

use super::view::{date, money, state_text};
use crate::i18n::Catalog;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::model::ColumnSpec;
use crate::widgets::grid::selection::AllMatches;
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows, GroupHeader};

pub const NUMBER: &str = "number";
pub const CLIENT: &str = "client";
pub const ISSUE_ON: &str = "issue_on";
pub const DUE_ON: &str = "due_on";
pub const TOTAL: &str = "total";
pub const OUTSTANDING: &str = "outstanding";
pub const STATUS: &str = "status";

/// The bulk action that settles the selected invoices with payments.
pub const SETTLE: &str = "settle";

/// One column of the catalogue. The widths fit the minimum window (V18).
struct Def {
    id: &'static str,
    title: &'static str,
    /// What the backend orders it by; `None` is not sortable.
    sort: Option<InvoiceSortKey>,
    width: u16,
    numeric: bool,
}

const fn def(
    id: &'static str,
    title: &'static str,
    sort: Option<InvoiceSortKey>,
    width: u16,
    numeric: bool,
) -> Def {
    Def {
        id,
        title,
        sort,
        width,
        numeric,
    }
}

const CATALOGUE: [Def; 7] = [
    def(
        NUMBER,
        "invoices.column.invoice",
        Some(InvoiceSortKey::Number),
        96,
        false,
    ),
    def(
        CLIENT,
        "invoices.field.client",
        Some(InvoiceSortKey::Client),
        128,
        false,
    ),
    def(
        ISSUE_ON,
        "invoices.field.issue_on",
        Some(InvoiceSortKey::IssueOn),
        92,
        false,
    ),
    def(
        DUE_ON,
        "invoices.field.due_on",
        Some(InvoiceSortKey::DueOn),
        92,
        false,
    ),
    def(
        TOTAL,
        "invoices.field.total",
        Some(InvoiceSortKey::Total),
        100,
        true,
    ),
    def(OUTSTANDING, "invoices.field.outstanding", None, 100, true),
    def(
        STATUS,
        "invoices.field.status",
        Some(InvoiceSortKey::Status),
        150,
        false,
    ),
];

const MIN_WIDTH: u16 = 72;

pub fn column(name: &str) -> ColumnId {
    ColumnId::new(name).expect("a column of the invoice catalogue is a valid identifier")
}

pub fn catalogue() -> Vec<ColumnSpec<InvoiceSortKey>> {
    let spec = |found: &Def| ColumnSpec {
        def: ColumnDef {
            id: column(found.id),
            min_width: MIN_WIDTH,
            default_width: found.width,
        },
        sort: found.sort,
    };
    CATALOGUE.iter().map(spec).collect()
}

pub fn infos(texts: &'static Catalog) -> Vec<ColumnInfo> {
    let info = |found: &Def| ColumnInfo {
        id: column(found.id),
        title: texts.tr(found.title).to_owned(),
        numeric: found.numeric,
    };
    CATALOGUE.iter().map(info).collect()
}

/// The loaded rows, in the order the backend gave them.
pub struct Rows<'a> {
    pub rows: &'a [InvoiceRow],
    pub language: Language,
    pub texts: &'static Catalog,
    pub group: Option<&'a ColumnId>,
}

impl Rows<'_> {
    fn text(&self, row: &InvoiceRow, column: &ColumnId) -> Cell {
        let (language, texts) = (self.language, self.texts);
        match column.as_str() {
            NUMBER => Cell::text(
                row.id
                    .number
                    .as_ref()
                    .or(row.id.code.as_ref())
                    .cloned()
                    .unwrap_or_default(),
            ),
            CLIENT => Cell::text(row.client_name.clone()),
            ISSUE_ON => Cell::text(date(row.issue_on, language, texts)),
            DUE_ON => Cell::text(date(row.due_on, language, texts)),
            TOTAL => Cell::text(money(row.total.as_ref(), language, texts)),
            OUTSTANDING => Cell::text(money(row.outstanding.as_ref(), language, texts)),
            STATUS => {
                let (tone, state) =
                    state_text(row.status, row.settlement, row.overdue, &row.flags, texts);
                Cell::status(tone, state)
            }
            _ => Cell::text(String::new()),
        }
    }
}

impl GridRows<RecordId> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> RecordId {
        self.rows[index].id.id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        self.text(&self.rows[index], column)
    }

    fn group(&self, index: usize) -> Option<GroupHeader> {
        let column = self.group?;
        let label = self.text(&self.rows[index], column).text;
        Some(GroupHeader {
            key: label.clone(),
            label,
            count: None,
        })
    }
}

/// What an export of the list covers. It names stable record ids, or the
/// query "all matches" was chosen under; the backend counts and hashes it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExportAsk {
    Records(Vec<RecordId>),
    AllMatches {
        query: InvoiceQuery,
        scope: AllMatches,
    },
}

/// A bulk action the list hands to the batch module.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BulkAsk {
    /// Record the payments that settle these invoices.
    Settle(Vec<InvoiceId>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RangeRefusal {
    Malformed,
    Reversed,
}

impl RangeRefusal {
    pub fn context(self) -> &'static str {
        match self {
            Self::Malformed => "invoices.date.invalid",
            Self::Reversed => "invoices.date.reversed",
        }
    }
}

fn typed_date(language: Language, text: &str) -> Result<Option<CivilDate>, RangeRefusal> {
    if text.is_empty() {
        return Ok(None);
    }
    let format = RegionalFormat::for_language(language);
    parse_date(format, text)
        .map(Some)
        .map_err(|_| RangeRefusal::Malformed)
}

/// The range typed in the chip; both ends empty is no range.
pub fn parse_range(
    field: InvoiceDateField,
    language: Language,
    from: &str,
    to: &str,
) -> Result<Option<DateRange<InvoiceDateField>>, RangeRefusal> {
    let (from, to) = (typed_date(language, from)?, typed_date(language, to)?);
    if from.is_none() && to.is_none() {
        return Ok(None);
    }
    if from.zip(to).is_some_and(|(first, last)| first > last) {
        return Err(RangeRefusal::Reversed);
    }
    Ok(Some(DateRange { field, from, to }))
}

/// The range in force, as the chip shows it; an open end is words.
pub fn range_text(
    range: &DateRange<InvoiceDateField>,
    language: Language,
    texts: &'static Catalog,
) -> String {
    let format = RegionalFormat::for_language(language);
    let end = |on: Option<CivilDate>| {
        on.map_or_else(
            || texts.tr("invoices.date.open_end").to_owned(),
            |on| format_date(format, on),
        )
    };
    texts.tr_args(
        "invoices.date.range",
        &[("from", &end(range.from)), ("to", &end(range.to))],
    )
}
