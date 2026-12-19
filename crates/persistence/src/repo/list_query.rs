//! Keyset paging over a typed sort, a search text and a date range, evaluated
//! in the store (FR-23, FR-24, FR-26, FR-31, FR-34).
//!
//! SQL text is made from the fixed expressions of the caller's tables and from
//! `?` placeholders only; every value a request supplies is bound. A row is
//! ordered by an optional group key, then the sort key in the requested
//! direction, then the creation order ascending, so a page boundary never repeats or
//! skips a row. A missing date sorts before any date.
//!
//! The final tie-break is the insertion order of the row (`Source::tie`), not
//! its random id, so rows that tie on every sort key keep the order they were
//! created in. The tie value of the cursor row is read from the store, so a
//! cursor needs no extra field.
//!
//! The sort position of a row is kept as text in the cursor: `k<key>` without a
//! group key, `g<bytes>:<group><key>` with one, where `<bytes>` is the length of the
//! group text. A cursor is not authenticated, so a position that does not parse
//! for the order of its list is the cursor request error.

use rusqlite::{Connection, OptionalExtension, Row, params_from_iter, types::Value};
use wl_application::query::{ListAfter, Listed, Listing};
use wl_backend_api::{BackendError, Direction, RequestProblem, Result, SearchText};
use wl_domain::RecordId;

use crate::error::sql;

const BAD_CURSOR: BackendError = BackendError::InvalidRequest(RequestProblem::Cursor);

/// How a sort key compares: as text or as a whole number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Text,
    Integer,
}

/// A sortable SQL expression of a table. It is written in this crate, never
/// taken from a request.
#[derive(Debug, Clone, Copy)]
pub(super) struct Column {
    pub expr: &'static str,
    pub kind: Kind,
}

impl Column {
    pub(super) const fn text(expr: &'static str) -> Self {
        Self {
            expr,
            kind: Kind::Text,
        }
    }

    pub(super) const fn integer(expr: &'static str) -> Self {
        Self {
            expr,
            kind: Kind::Integer,
        }
    }

    fn bind(self, text: &str) -> Option<Value> {
        match self.kind {
            Kind::Text => Some(Value::Text(text.to_owned())),
            Kind::Integer => text.parse().ok().map(Value::Integer),
        }
    }
}

/// The table a list reads and the columns of one of its rows.
#[derive(Debug, Clone, Copy)]
pub(super) struct Source {
    pub table: &'static str,
    /// The column list of the row reader, without a `SELECT`.
    pub columns: &'static str,
    /// The primary key, a 32-digit hex text.
    pub id: &'static str,
    /// An expression that grows with the insertion of a row and differs for
    /// every row of the table: `rowid`, or a text that ends in it. It breaks
    /// the ties of the sort in creation order.
    pub tie: &'static str,
}

/// The order of a list.
#[derive(Debug, Clone, Copy)]
pub(super) struct Order {
    pub group: Option<Column>,
    pub key: Column,
    pub direction: Direction,
}

/// The sort position of a row, typed for its order.
#[derive(Debug, Clone, PartialEq)]
struct Position {
    group: Option<Value>,
    key: Value,
}

impl Order {
    fn order_by(&self, source: &Source) -> String {
        let direction = match self.direction {
            Direction::Asc => "ASC",
            Direction::Desc => "DESC",
        };
        let group = self
            .group
            .map(|group| format!("{} ASC, ", group.expr))
            .unwrap_or_default();
        format!("{group}{} {direction}, {} ASC", self.key.expr, source.tie)
    }

    /// The text of the sort position of a row, as the store reads it.
    fn encode(&self, group: Option<&str>, key: &str) -> String {
        match group {
            Some(group) if self.group.is_some() => format!("g{}:{group}{key}", group.len()),
            _ => format!("k{key}"),
        }
    }

    fn decode(&self, text: &str) -> Option<Position> {
        let Some(group) = self.group else {
            let key = text.strip_prefix('k')?;
            return Some(Position {
                group: None,
                key: self.key.bind(key)?,
            });
        };
        let (length, rest) = text.strip_prefix('g')?.split_once(':')?;
        let length: usize = length.parse().ok()?;
        let (value, key) = (rest.get(..length)?, rest.get(length..)?);
        Some(Position {
            group: Some(group.bind(value)?),
            key: self.key.bind(key)?,
        })
    }

    /// The rows strictly after `after` in this order, and what to bind. `tie`
    /// is the tie value of the row the position belongs to.
    fn after(&self, source: &Source, after: &Position, tie: Value) -> (String, Vec<Value>) {
        let op = match self.direction {
            Direction::Asc => ">",
            Direction::Desc => "<",
        };
        let key = self.key.expr;
        let on_key = format!("({key} {op} ? OR ({key} = ? AND {} > ?))", source.tie);
        let mut values = vec![after.key.clone(), after.key.clone(), tie];
        match (self.group, &after.group) {
            (Some(group), Some(value)) => {
                let group = group.expr;
                values.splice(0..0, [value.clone(), value.clone()]);
                (
                    format!("({group} > ? OR ({group} = ? AND {on_key}))"),
                    values,
                )
            }
            _ => (on_key, values),
        }
    }

    /// The sort position the store holds for row `id`; `None` if it has none.
    fn position_of(
        &self,
        connection: &Connection,
        source: &Source,
        id: &RecordId,
    ) -> Result<Option<String>> {
        let group = self.group.map_or("NULL", |group| group.expr);
        let select = format!(
            "SELECT CAST({group} AS TEXT), CAST({} AS TEXT) FROM {} WHERE {} = ?",
            self.key.expr, source.table, source.id
        );
        let mut statement = connection.prepare(&select).map_err(sql)?;
        let mut rows = statement.query([id.to_string()]).map_err(sql)?;
        let Some(row) = rows.next().map_err(sql)? else {
            return Ok(None);
        };
        Ok(Some(self.encode(
            row.get::<_, Option<String>>(0).map_err(sql)?.as_deref(),
            &row.get::<_, String>(1).map_err(sql)?,
        )))
    }

    /// The tie value the store holds for row `id`; a row that is gone has none.
    fn tie_of(&self, connection: &Connection, source: &Source, id: &RecordId) -> Result<Value> {
        let select = format!(
            "SELECT {} FROM {} WHERE {} = ?",
            source.tie, source.table, source.id
        );
        connection
            .query_row(&select, [id.to_string()], |row| row.get(0))
            .optional()
            .map_err(sql)?
            .ok_or(BAD_CURSOR)
    }

    /// The position a cursor names, read back from its row when it left it out.
    fn resolve(
        &self,
        connection: &Connection,
        source: &Source,
        after: &ListAfter,
    ) -> Result<Position> {
        let text = match &after.position {
            Some(text) => text.clone(),
            None => self
                .position_of(connection, source, &after.id)?
                .ok_or(BAD_CURSOR)?,
        };
        self.decode(&text).ok_or(BAD_CURSOR)
    }
}

/// The conditions every row of a list meets, whichever page it is on.
#[derive(Debug, Default)]
pub(super) struct Filter {
    clauses: Vec<String>,
    values: Vec<Value>,
}

impl Filter {
    /// `column = value`; the column is a fixed name of the caller.
    pub(super) fn equals(&mut self, column: &str, value: String) {
        self.clauses.push(format!("{column} = ?"));
        self.values.push(Value::Text(value));
    }

    /// A condition without a value, from the caller's own text.
    pub(super) fn fixed(&mut self, clause: &str) {
        self.clauses.push(clause.to_owned());
    }

    /// Every term of the text appears, in any case for ASCII letters, in at
    /// least one of `columns`. `%`, `_` and the escape character in the text
    /// are themselves, not wildcards.
    pub(super) fn search(&mut self, columns: &[&str], text: &SearchText) {
        for term in text.as_str().split_whitespace() {
            let any = columns
                .iter()
                .map(|column| format!("{column} LIKE ? ESCAPE '\\'"))
                .collect::<Vec<_>>()
                .join(" OR ");
            self.clauses.push(format!("({any})"));
            let pattern = like_pattern(term);
            self.values
                .extend(columns.iter().map(|_| Value::Text(pattern.clone())));
        }
    }

    /// The date part of `column` lies between the bounds, both included. A
    /// row with no date is outside any range. Bounds are `YYYY-MM-DD`.
    pub(super) fn date_range(&mut self, column: &str, from: Option<String>, to: Option<String>) {
        for (bound, op) in [(from, ">="), (to, "<=")] {
            if let Some(date) = bound {
                self.clauses.push(format!("substr({column}, 1, 10) {op} ?"));
                self.values.push(Value::Text(date));
            }
        }
    }

    fn where_clause(clauses: &[String]) -> String {
        if clauses.is_empty() {
            String::new()
        } else {
            format!(" WHERE {}", clauses.join(" AND "))
        }
    }
}

/// `%term%` with the wildcards and the escape character of `term` escaped.
fn like_pattern(term: &str) -> String {
    let mut pattern = String::with_capacity(term.len() + 2);
    pattern.push('%');
    for character in term.chars() {
        if matches!(character, '%' | '_' | '\\') {
            pattern.push('\\');
        }
        pattern.push(character);
    }
    pattern.push('%');
    pattern
}

/// One page of rows after `after`, at most `limit`, and the count of every row
/// that meets `filter`. `read` builds a row from the columns of `source`.
pub(super) fn list<T>(
    connection: &Connection,
    source: &Source,
    filter: &Filter,
    order: &Order,
    after: Option<&ListAfter>,
    limit: u16,
    read: impl Fn(&Row<'_>) -> Result<T>,
) -> Result<Listing<T>> {
    let total = count(connection, source, filter)?;
    let mut clauses = filter.clauses.clone();
    let mut values = filter.values.clone();
    if let Some(after) = after {
        let position = order.resolve(connection, source, after)?;
        let tie = order.tie_of(connection, source, &after.id)?;
        let (clause, bound) = order.after(source, &position, tie);
        clauses.push(clause);
        values.extend(bound);
    }
    values.push(Value::Integer(i64::from(limit)));
    let group = order.group.map_or("NULL", |group| group.expr);
    let select = format!(
        "SELECT {}, CAST({group} AS TEXT) AS sort_group, CAST({} AS TEXT) AS sort_key
            FROM {}{} ORDER BY {} LIMIT ?",
        source.columns,
        order.key.expr,
        source.table,
        Filter::where_clause(&clauses),
        order.order_by(source),
    );
    let mut statement = connection.prepare(&select).map_err(sql)?;
    let mut found = statement.query(params_from_iter(values)).map_err(sql)?;
    let mut rows = Vec::new();
    while let Some(row) = found.next().map_err(sql)? {
        let id: String = row.get(source.id).map_err(sql)?;
        let id = RecordId::parse(&id).map_err(|_| BackendError::DatasetDamaged)?;
        let group: Option<String> = row.get("sort_group").map_err(sql)?;
        let key: String = row.get("sort_key").map_err(sql)?;
        rows.push(Listed {
            id,
            row: read(row)?,
            position: order.encode(group.as_deref(), &key),
        });
    }
    Ok(Listing { rows, total })
}

fn count(connection: &Connection, source: &Source, filter: &Filter) -> Result<u64> {
    let select = format!(
        "SELECT count(*) FROM {}{}",
        source.table,
        Filter::where_clause(&filter.clauses)
    );
    let rows: i64 = connection
        .query_row(&select, params_from_iter(filter.values.iter()), |row| {
            row.get(0)
        })
        .map_err(sql)?;
    u64::try_from(rows).map_err(|_| BackendError::DatasetDamaged)
}

#[cfg(test)]
mod tests {
    use super::*;

    const JOBS: Source = Source {
        table: "job",
        columns: "id",
        id: "id",
        tie: "rowid",
    };

    fn order(group: Option<Column>, direction: Direction) -> Order {
        Order {
            group,
            key: Column::integer("amount"),
            direction,
        }
    }

    #[test]
    fn like_pattern_escapes_every_wildcard_and_the_escape_character() {
        assert_eq!(like_pattern("100%_[a]"), "%100\\%\\_[a]%");
        assert_eq!(like_pattern("a\\b"), "%a\\\\b%");
        assert_eq!(like_pattern("x' OR 1=1 --"), "%x' OR 1=1 --%");
    }

    #[test]
    fn a_position_round_trips_with_and_without_a_group() {
        let plain = order(None, Direction::Asc);
        let text = plain.encode(None, "1250");
        assert_eq!(text, "k1250");
        assert_eq!(plain.decode(&text).unwrap().key, Value::Integer(1250));

        let grouped = order(Some(Column::text("name")), Direction::Desc);
        // The group may hold the separator and digits; its length says where it ends.
        let text = grouped.encode(Some("a:12"), "-7");
        assert_eq!(text, "g4:a:12-7");
        let position = grouped.decode(&text).unwrap();
        assert_eq!(position.group, Some(Value::Text("a:12".into())));
        assert_eq!(position.key, Value::Integer(-7));
    }

    #[test]
    fn a_position_that_does_not_fit_the_order_is_refused() {
        let plain = order(None, Direction::Asc);
        let grouped = order(Some(Column::text("name")), Direction::Asc);
        assert_eq!(plain.decode("g1:a5"), None);
        assert_eq!(plain.decode("kabc"), None, "an integer key is not text");
        assert_eq!(grouped.decode("k5"), None);
        assert_eq!(grouped.decode("g9:a5"), None, "longer than the text");
        assert_eq!(grouped.decode("gx:a5"), None);
        assert_eq!(grouped.decode("g1:é5"), None, "not on a character boundary");
    }

    #[test]
    fn the_keyset_predicate_binds_values_and_breaks_ties_by_creation_order() {
        let tie = Value::Integer(9);
        let position = Position {
            group: None,
            key: Value::Integer(5),
        };
        let (sql, values) = order(None, Direction::Desc).after(&JOBS, &position, tie.clone());
        assert_eq!(sql, "(amount < ? OR (amount = ? AND rowid > ?))");
        assert_eq!(values.len(), 3);

        let position = Position {
            group: Some(Value::Text("g".into())),
            key: Value::Integer(5),
        };
        let grouped = order(Some(Column::text("name")), Direction::Asc);
        let (sql, values) = grouped.after(&JOBS, &position, tie);
        assert_eq!(
            sql,
            "(name > ? OR (name = ? AND (amount > ? OR (amount = ? AND rowid > ?))))"
        );
        assert_eq!(values.len(), 5);
        assert_eq!(
            grouped.order_by(&JOBS),
            "name ASC, amount ASC, rowid ASC",
            "the group first, the creation order last"
        );
    }

    /// Every row ties on the sort key and the ids are not in creation order:
    /// a walk must still return the rows as they were inserted.
    #[test]
    fn rows_that_tie_on_every_key_page_in_creation_order() {
        let connection = Connection::open_in_memory().unwrap();
        connection
            .execute_batch("CREATE TABLE job(id TEXT PRIMARY KEY, amount INTEGER NOT NULL)")
            .unwrap();
        let ids = [[9u8; 16], [1; 16], [5; 16], [3; 16], [7; 16]].map(RecordId::from_bytes);
        for id in &ids {
            connection
                .execute(
                    "INSERT INTO job(id, amount) VALUES (?, 0)",
                    [id.to_string()],
                )
                .unwrap();
        }
        let source = Source {
            table: "job",
            columns: "id",
            id: "id",
            tie: "rowid",
        };
        for direction in [Direction::Asc, Direction::Desc] {
            let order = order(None, direction);
            let mut walked = Vec::new();
            let mut after: Option<ListAfter> = None;
            loop {
                let page = list(
                    &connection,
                    &source,
                    &Filter::default(),
                    &order,
                    after.as_ref(),
                    2,
                    |_| Ok(()),
                )
                .unwrap();
                let Some(last) = page.rows.last() else { break };
                after = Some(ListAfter {
                    id: last.id,
                    position: Some(last.position.clone()),
                });
                walked.extend(page.rows.iter().map(|row| row.id));
            }
            assert_eq!(walked, ids, "{direction:?} keeps the insertion order");
        }
    }
}
