//! The jobs list on the shared grid (V01, C38 to C42, C73): the column
//! catalogue and the backend sort key of each column, the rows as the grid
//! reads them, and the search, status, client and date range that go into the
//! typed backend query. Nothing here sorts, filters or counts loaded rows.

use wl_backend_api::input::{ForLanguage, RegionalFormat, format_date, parse_date};
use wl_backend_api::{
    CivilDate, ClientId, ColumnId, DateRange, JobDateField, JobId, JobQuery, JobSortKey, Language,
    SearchText, WorkStatus,
};

use super::view::{status_text, when};
use super::worker::Listed;
use crate::forms::pricing_editor::localized;
use crate::i18n::Catalog;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::model::{ColumnSpec, GridModel};
use crate::widgets::grid::view::{Cell, ColumnInfo, GridRows, GroupHeader};

/// The grid of the jobs list: it asks for jobs by id and by a [`JobQuery`].
pub type JobGrid = GridModel<JobQuery, JobId>;

/// The column of a job as the grid names it, its title, its backend sort key
/// (a column the backend cannot order by has none), its widths and alignment.
struct Column {
    id: &'static str,
    title: &'static str,
    sort: Option<JobSortKey>,
    width: (u16, u16),
    numeric: bool,
}

/// The canon order of V01. The billing column of V01 is not offered: the job
/// row carries billing as a typed state with no text of the catalog yet.
const COLUMNS: [Column; 6] = [
    Column {
        id: "code",
        title: "jobs.column.code",
        sort: Some(JobSortKey::Code),
        width: (72, 96),
        numeric: false,
    },
    Column {
        id: "name",
        title: "field.job.name",
        sort: Some(JobSortKey::Name),
        width: (96, 150),
        numeric: false,
    },
    Column {
        id: "client",
        title: "field.job.client",
        sort: Some(JobSortKey::Client),
        width: (96, 130),
        numeric: false,
    },
    Column {
        id: "deadline",
        title: "field.job.deadline_at",
        sort: Some(JobSortKey::DeadlineAt),
        width: (120, 130),
        numeric: false,
    },
    Column {
        id: "status",
        title: "jobs.column.status",
        sort: Some(JobSortKey::Status),
        width: (96, 110),
        numeric: false,
    },
    Column {
        id: "total",
        title: "pricing.total",
        sort: Some(JobSortKey::Amount),
        width: (88, 100),
        numeric: true,
    },
];

fn column_id(id: &str) -> ColumnId {
    // The identifiers above are constants of this file; a test builds them all.
    ColumnId::new(id).unwrap_or_else(|| unreachable!("{id} is a valid column identifier"))
}

/// The grid of a new window: the default sort, no filter.
pub fn new_grid() -> JobGrid {
    let specs = COLUMNS
        .iter()
        .map(|column| ColumnSpec {
            def: ColumnDef {
                id: column_id(column.id),
                min_width: column.width.0,
                default_width: column.width.1,
            },
            sort: column.sort,
        })
        .collect();
    GridModel::new(specs, JobQuery::default())
        .unwrap_or_else(|_| unreachable!("the jobs columns are a valid catalogue"))
}

pub fn infos(texts: &'static Catalog) -> Vec<ColumnInfo> {
    let info = |column: &Column| ColumnInfo {
        id: column_id(column.id),
        title: texts.tr(column.title).to_owned(),
        numeric: column.numeric,
    };
    COLUMNS.iter().map(info).collect()
}

/// The loaded jobs, in the order the backend gave them.
pub struct Rows<'a> {
    pub rows: &'a [Listed],
    pub language: Language,
    pub texts: &'static Catalog,
    /// The column the list is grouped by, if it is.
    pub group: Option<&'a ColumnId>,
}

impl Rows<'_> {
    fn text(&self, index: usize, column: &ColumnId) -> Cell {
        let listed = &self.rows[index];
        let job = &listed.row;
        match column.as_str() {
            "code" => Cell::text(job.code.clone()),
            "name" => Cell::text(job.name.clone()),
            "client" => Cell::text(listed.client.clone()),
            "deadline" => Cell::text(when(job.deadline_at, self.language)),
            "status" => {
                let (tone, text) = status_text(&job.status, self.texts);
                Cell::status(tone, text)
            }
            "total" => {
                let amount = localized(self.language, &job.total.amount);
                Cell::text(format!("{amount} {}", job.total.currency))
            }
            _ => Cell::text(String::new()),
        }
    }
}

impl GridRows<JobId> for Rows<'_> {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn id(&self, index: usize) -> JobId {
        self.rows[index].row.id
    }

    fn cell(&self, index: usize, column: &ColumnId) -> Cell {
        self.text(index, column)
    }

    /// The group is the value of the grouped column; the backend sorted by it,
    /// so equal values are contiguous. The count is the backend's to give, and
    /// it gives none per group: the header states none.
    fn group(&self, index: usize) -> Option<GroupHeader> {
        let column = self.group?;
        let text = match column.as_str() {
            "deadline" => self.rows[index]
                .row
                .deadline_at
                .map(|at| format_date(RegionalFormat::for_language(self.language), at.date()))
                .unwrap_or_default(),
            _ => self.text(index, column).text,
        };
        Some(GroupHeader {
            key: text.clone(),
            label: text,
            count: None,
        })
    }
}

/// Why the dates typed in the range chip were refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateProblem {
    Malformed,
    Inverted,
}

/// The inclusive range on the deadline typed in the chip, in the regional
/// format. Either end may be open; no end at all is all time.
pub fn date_range(
    language: Language,
    from: &str,
    to: &str,
) -> Result<Option<DateRange<JobDateField>>, DateProblem> {
    let format = RegionalFormat::for_language(language);
    let read = |text: &str| -> Result<Option<CivilDate>, DateProblem> {
        let text = text.trim();
        if text.is_empty() {
            return Ok(None);
        }
        parse_date(format, text)
            .map(Some)
            .map_err(|_| DateProblem::Malformed)
    };
    let (from, to) = (read(from)?, read(to)?);
    if from.is_none() && to.is_none() {
        return Ok(None);
    }
    let key = |date: CivilDate| (date.year(), date.month(), date.day());
    if let (Some(from), Some(to)) = (from, to)
        && key(from) > key(to)
    {
        return Err(DateProblem::Inverted);
    }
    Ok(Some(DateRange {
        field: JobDateField::DeadlineAt,
        from,
        to,
    }))
}

/// What narrows the list besides the sort the grid owns: the query is the
/// grid's, and the names beside it are only what the owner reads.
pub struct Browse {
    pub grid: JobGrid,
    /// What is typed in the search entry (C23); it applies on Search.
    pub search: String,
    pub search_refused: bool,
    pub date_problem: Option<DateProblem>,
    /// The client the list is narrowed to, with its name.
    pub client: Option<(ClientId, String)>,
}

impl Default for Browse {
    fn default() -> Self {
        Self {
            grid: new_grid(),
            search: String::new(),
            search_refused: false,
            date_problem: None,
            client: None,
        }
    }
}

impl Browse {
    pub fn query(&self) -> &JobQuery {
        self.grid.query()
    }

    /// Whether a search or a filter narrows the list: an empty result then
    /// reads as no match, not as no data.
    pub fn is_filtered(&self) -> bool {
        let query = self.query();
        query.status.is_some()
            || query.client.is_some()
            || query.search.is_some()
            || query.date.is_some()
    }

    /// Each of these returns whether the query changed, so that the list is
    /// asked for again.
    pub fn set_status(&mut self, status: Option<WorkStatus>) -> bool {
        self.grid
            .edit_filters(|query| query.status = status)
            .is_some()
    }

    pub fn set_client(&mut self, client: Option<(ClientId, String)>) -> bool {
        let id = client.as_ref().map(|(id, _)| *id);
        self.client = client;
        self.grid.edit_filters(|query| query.client = id).is_some()
    }

    pub fn apply_search(&mut self) -> bool {
        let typed = self.search.trim();
        let search = if typed.is_empty() {
            Ok(None)
        } else {
            SearchText::new(typed).map(Some)
        };
        let Ok(search) = search else {
            self.search_refused = true;
            return false;
        };
        self.search_refused = false;
        self.grid
            .edit_filters(|query| query.search = search)
            .is_some()
    }

    pub fn clear_search(&mut self) -> bool {
        self.search.clear();
        self.search_refused = false;
        self.grid
            .edit_filters(|query| query.search = None)
            .is_some()
    }

    /// The dates typed in the chip; `None` clears the range.
    pub fn set_dates(&mut self, language: Language, typed: Option<(String, String)>) -> bool {
        let range = match &typed {
            Some((from, to)) => date_range(language, from, to),
            None => Ok(None),
        };
        match range {
            Ok(range) => {
                self.date_problem = None;
                self.grid.edit_filters(|query| query.date = range).is_some()
            }
            Err(problem) => {
                self.date_problem = Some(problem);
                false
            }
        }
    }

    /// The range in force, as the chip shows it.
    pub fn dates_text(&self, language: Language) -> Option<String> {
        let range = self.query().date?;
        let format = RegionalFormat::for_language(language);
        let end = |date: Option<CivilDate>| {
            date.map_or_else(|| "…".to_owned(), |date| format_date(format, date))
        };
        Some(format!("{} – {}", end(range.from), end(range.to)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_catalogue_builds_with_a_sort_key_for_every_column() {
        let grid = new_grid();
        for column in &COLUMNS {
            assert!(grid.is_sortable(&column_id(column.id)), "{}", column.id);
        }
        assert_eq!(grid.query(), &JobQuery::default());
    }
}
