//! The calendar of schema 7: `cal_reminder` behind the application's
//! `ReminderStore` port, and the dated records behind `CalendarSource`.
//!
//! Reminders:
//! - every write is one immediate transaction with its audit row;
//! - a new reminder is stored at revision 0 and every replacement or dismissal
//!   adds 1; its `created_at` is the time of the audit row that created it;
//! - the subject must exist (`NOT_FOUND`) and be one of the dated record kinds
//!   (`INVALID_VALUE`); a dismissed reminder is closed (`INVALID_TRANSITION`);
//! - moving `due_at` clears `notified_at`, so the desktop is told again about the
//!   new time; `mark_notified` writes it once and does not change the revision,
//!   because the owner did not edit the reminder;
//! - reminders are listed by `due_at` then id, with the keyset cursor of
//!   `wl_application::query`.
//!
//! Calendar entries are read, never copied: one query unions the dated columns of
//! jobs, quotes, issued invoices, follow-ups and pending or dismissed
//! reminders. The calendar day of a civil date is its first ten characters; a
//! reminder's is the UTC date of its instant. A record is `done` when it has been
//! completed, cancelled, answered, converted, fully settled or dismissed; an
//! undone one before `as_of` is `overdue`. An invoice is settled when the
//! unreversed settlement legs that target it cover its total.

use rusqlite::{Row, params, params_from_iter, types::Value};
use wl_application::calendar::{CalendarSource, ReminderRecord, ReminderStore, StoredReminder};
use wl_application::query::{Keyset, decode_cursor, encode_cursor};
use wl_application::{AuditEntry, BusinessStore, BusinessTx};
use wl_backend_api::{
    BackendError, CalendarEntry, CalendarKind, CalendarQuery, CalendarStatus, CivilDate, Page,
    PageRequest, RecordKind, RecordRef, ReminderId, ReminderQuery, ReminderState, Result,
    RuleViolation,
};
use wl_domain::UtcTimestamp;

use super::row::{column, id, optional, optional_time, record_kind, time};
use crate::{SqliteBusinessStore, SqliteBusinessTx};

const COLUMNS: &str =
    "id, subject_kind, subject_id, due_at, note, state, notified_at, created_at, revision";

const INVALID_TRANSITION: BackendError = BackendError::Rule(RuleViolation::InvalidTransition);

impl ReminderStore for SqliteBusinessStore {
    fn get(&self, id: ReminderId) -> Result<StoredReminder> {
        self.read(|tx| load(tx, id))
    }

    fn list(&self, query: &ReminderQuery, page: &PageRequest) -> Result<Page<StoredReminder>> {
        self.read(|tx| list(tx, query, page))
    }

    fn insert(
        &self,
        id: ReminderId,
        record: &ReminderRecord,
        audit: AuditEntry,
    ) -> Result<StoredReminder> {
        self.write(|tx| {
            require_subject(tx, &record.subject)?;
            let created_at = audit.occurred_at;
            tx.append_audit(audit)?;
            tx.exec(
                "INSERT INTO cal_reminder(id, subject_kind, subject_id, due_at, note, state,
                    notified_at, created_at, revision)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'pending', NULL, ?6, 0)",
                params![
                    id.0.to_string(),
                    record.subject.kind.code(),
                    record.subject.id.to_string(),
                    record.due_at.to_rfc3339(),
                    record.note,
                    created_at.to_rfc3339(),
                ],
            )?;
            load(tx, id)
        })
    }

    fn replace(
        &self,
        id: ReminderId,
        expected_revision: i64,
        record: &ReminderRecord,
        audit: AuditEntry,
    ) -> Result<StoredReminder> {
        self.write(|tx| {
            let current = load_checked(tx, id, expected_revision)?;
            if current.state == ReminderState::Dismissed {
                return Err(INVALID_TRANSITION);
            }
            require_subject(tx, &record.subject)?;
            tx.append_audit(audit)?;
            let changed = tx.exec(
                "UPDATE cal_reminder SET subject_kind=?1, subject_id=?2, due_at=?3, note=?4,
                    notified_at=CASE WHEN due_at=?3 THEN notified_at ELSE NULL END,
                    revision=revision+1
                 WHERE id=?5 AND revision=?6",
                params![
                    record.subject.kind.code(),
                    record.subject.id.to_string(),
                    record.due_at.to_rfc3339(),
                    record.note,
                    id.0.to_string(),
                    expected_revision,
                ],
            )?;
            expect_one(changed)?;
            load(tx, id)
        })
    }

    fn dismiss(
        &self,
        id: ReminderId,
        expected_revision: i64,
        audit: AuditEntry,
    ) -> Result<StoredReminder> {
        self.write(|tx| {
            let current = load_checked(tx, id, expected_revision)?;
            if current.state == ReminderState::Dismissed {
                return Err(INVALID_TRANSITION);
            }
            tx.append_audit(audit)?;
            let changed = tx.exec(
                "UPDATE cal_reminder SET state='dismissed', revision=revision+1
                 WHERE id=?1 AND revision=?2",
                params![id.0.to_string(), expected_revision],
            )?;
            expect_one(changed)?;
            load(tx, id)
        })
    }

    fn due(&self, now: UtcTimestamp, limit: u32) -> Result<Vec<StoredReminder>> {
        self.read(|tx| {
            let sql = format!(
                "SELECT {COLUMNS} FROM cal_reminder
                    WHERE state='pending' AND notified_at IS NULL AND due_at<=?1
                    ORDER BY due_at, id LIMIT ?2"
            );
            tx.fetch_all(&sql, params![now.to_rfc3339(), limit], read_reminder)
        })
    }

    fn mark_notified(&self, id: ReminderId, at: UtcTimestamp) -> Result<bool> {
        self.write(|tx| {
            let changed = tx.exec(
                "UPDATE cal_reminder SET notified_at=?1
                 WHERE id=?2 AND notified_at IS NULL AND state='pending'",
                params![at.to_rfc3339(), id.0.to_string()],
            )?;
            if changed == 0 {
                load(tx, id)?;
            }
            Ok(changed == 1)
        })
    }
}

fn list(
    tx: &SqliteBusinessTx<'_>,
    query: &ReminderQuery,
    page: &PageRequest,
) -> Result<Page<StoredReminder>> {
    let limit = usize::from(page.limit()?);
    let after = page
        .cursor
        .as_ref()
        .map(|cursor| decode_cursor(wl_backend_api::OperationId::ReminderList, cursor))
        .transpose()?;
    let (after_time, after_id) = match &after {
        Some(position) => (Some(position.key.clone()), Some(position.id.to_string())),
        None => (None, None),
    };
    let sql = format!(
        "SELECT {COLUMNS} FROM cal_reminder
            WHERE (?1 IS NULL OR state=?1) AND (?2 IS NULL OR due_at<=?2)
              AND (?3 IS NULL OR due_at>?3 OR (due_at=?3 AND id>?4))
            ORDER BY due_at, id LIMIT ?5"
    );
    let fetch = i64::try_from(limit + 1).map_err(|_| BackendError::InvalidValue)?;
    let mut rows = tx.fetch_all(
        &sql,
        params![
            query.state.map(state_word),
            query.due_before.map(|at| at.to_rfc3339()),
            after_time,
            after_id,
            fetch
        ],
        read_reminder,
    )?;
    let more = rows.len() > limit;
    rows.truncate(limit);
    let next = match (more, rows.last()) {
        (true, Some(last)) => Some(encode_cursor(
            wl_backend_api::OperationId::ReminderList,
            &Keyset {
                key: last.record.due_at.to_rfc3339(),
                id: last.id.0,
            },
        )?),
        _ => None,
    };
    Ok(Page {
        rows,
        next,
        total: None,
    })
}

fn expect_one(changed: usize) -> Result<()> {
    match changed {
        1 => Ok(()),
        _ => Err(BackendError::Conflict),
    }
}

fn load_checked(
    tx: &SqliteBusinessTx<'_>,
    id: ReminderId,
    expected_revision: i64,
) -> Result<StoredReminder> {
    let current = load(tx, id)?;
    if current.revision == expected_revision {
        Ok(current)
    } else {
        Err(BackendError::Conflict)
    }
}

fn load(tx: &SqliteBusinessTx<'_>, id: ReminderId) -> Result<StoredReminder> {
    let sql = format!("SELECT {COLUMNS} FROM cal_reminder WHERE id=?1");
    tx.fetch_one(&sql, [id.0.to_string()], read_reminder)?
        .ok_or(BackendError::NotFound)
}

/// The table that holds the records of a kind a reminder may name.
fn subject_table(kind: RecordKind) -> Result<&'static str> {
    Ok(match kind {
        RecordKind::Client => "client",
        RecordKind::Project => "project",
        RecordKind::Job => "job",
        RecordKind::Quote => "quote",
        RecordKind::Invoice => "fin_invoice",
        RecordKind::LegacyInvoice => "invoice",
        RecordKind::HistoryEntry => "client_history",
        _ => return Err(BackendError::InvalidValue),
    })
}

fn require_subject(tx: &SqliteBusinessTx<'_>, subject: &RecordRef) -> Result<()> {
    let table = subject_table(subject.kind)?;
    let found = tx.fetch_one(
        &format!("SELECT 1 FROM {table} WHERE id=?1"),
        [subject.id.to_string()],
        |_| Ok(()),
    )?;
    found.ok_or(BackendError::NotFound)
}

fn read_reminder(row: &Row<'_>) -> Result<StoredReminder> {
    let state: String = column(row, 5)?;
    Ok(StoredReminder {
        id: ReminderId(id(row, 0)?),
        record: ReminderRecord {
            subject: RecordRef {
                kind: record_kind(row, 1)?,
                id: id(row, 2)?,
                code: None,
                number: None,
            },
            due_at: time(row, 3)?,
            note: column(row, 4)?,
        },
        state: state_of(&state)?,
        notified_at: optional_time(row, 6)?,
        revision: column(row, 8)?,
    })
}

fn state_word(state: ReminderState) -> &'static str {
    match state {
        ReminderState::Pending => "pending",
        ReminderState::Dismissed => "dismissed",
    }
}

fn state_of(word: &str) -> Result<ReminderState> {
    [ReminderState::Pending, ReminderState::Dismissed]
        .into_iter()
        .find(|state| state_word(*state) == word)
        .ok_or(BackendError::DatasetDamaged)
}

// ---------------------------------------------------------------- the calendar

/// Every dated thing as (kind, record kind, id, code, number, day, at, title,
/// done). The text of a follow-up is cut so a long note is not a title.
const DATED: &str = "
    SELECT 'job_deadline' AS kind, 'job' AS record_kind, id, code, NULL AS number,
           substr(deadline_at, 1, 10) AS day, NULL AS at, title,
           (completed_at IS NOT NULL OR cancelled_at IS NOT NULL
            OR status IN ('delivered', 'cancelled')) AS done
      FROM job WHERE deadline_at IS NOT NULL
    UNION ALL
    SELECT 'job_assigned', 'job', id, code, NULL, substr(assigned_at, 1, 10), NULL, title,
           (completed_at IS NOT NULL OR cancelled_at IS NOT NULL
            OR status IN ('delivered', 'cancelled'))
      FROM job WHERE assigned_at IS NOT NULL
    UNION ALL
    SELECT 'quote_requested', 'quote', id, code, NULL, substr(requested_on, 1, 10), NULL, title,
           (answered_on IS NOT NULL OR converted_at IS NOT NULL)
      FROM quote WHERE requested_on IS NOT NULL
    UNION ALL
    SELECT 'invoice_due', 'invoice', i.id, i.code, n.number, substr(i.due_on, 1, 10), NULL,
           COALESCE(n.number, i.code),
           (i.id IN (SELECT value FROM json_each(?)))
      FROM fin_invoice i LEFT JOIN fin_document_number n ON n.id = i.number_id
     WHERE i.status = 'issued' AND i.due_on IS NOT NULL
    UNION ALL
    SELECT 'follow_up', 'history_entry', id, NULL, NULL, substr(due_on, 1, 10), NULL,
           substr(text, 1, 200), done_at IS NOT NULL
      FROM client_history WHERE due_on IS NOT NULL
    UNION ALL
    SELECT 'reminder', 'reminder', id, NULL, NULL, substr(due_at, 1, 10), due_at,
           COALESCE(note, subject_kind), state = 'dismissed'
      FROM cal_reminder";

impl CalendarSource for SqliteBusinessStore {
    fn dated(
        &self,
        query: &CalendarQuery,
        as_of: CivilDate,
        limit: usize,
    ) -> Result<Vec<CalendarEntry>> {
        let text = |word: &str| Value::Text(word.to_owned());
        // The placeholders are in statement order: the day the status is judged
        // by, the settled invoices (a JSON array of ids), the bounds, the
        // filters, the limit. The settled invoices are totalled in Rust.
        let mut values = vec![
            text(&as_of.to_string()),
            Value::Null, // the settled invoices, read in the same snapshot
            text(&query.from.to_string()),
            text(&query.to.to_string()),
        ];
        let mut conditions = vec!["day >= ?".to_owned(), "day <= ?".to_owned()];
        if !query.kinds.is_empty() {
            conditions.push(format!("kind IN ({})", marks(query.kinds.len())));
            values.extend(query.kinds.iter().map(|kind| text(kind_word(*kind))));
        }
        if !query.statuses.is_empty() {
            conditions.push(format!("status IN ({})", marks(query.statuses.len())));
            values.extend(
                query
                    .statuses
                    .iter()
                    .map(|status| text(status_word(*status))),
            );
        }
        let limit = i64::try_from(limit).map_err(|_| BackendError::InvalidValue)?;
        values.push(Value::Integer(limit));
        let sql = format!(
            "SELECT kind, record_kind, id, code, number, day, at, title, status FROM (
                SELECT *, CASE WHEN done THEN 'done' WHEN day < ? THEN 'overdue' ELSE 'open' END
                       AS status
                  FROM ({DATED}))
             WHERE {} ORDER BY day, COALESCE(at, ''), kind, id LIMIT ?",
            conditions.join(" AND ")
        );
        self.read(|tx| {
            let settled = settled_invoices(tx, query)?;
            values[1] =
                text(&serde_json::to_string(&settled).map_err(|_| BackendError::InvalidValue)?);
            tx.fetch_all(&sql, params_from_iter(values), read_entry)
        })
    }
}

/// What the settlement legs of one issued invoice add up to.
struct Coverage {
    total_minor: Option<i64>,
    settled_minor: i64,
}

/// The ids of the issued invoices due inside the query range whose unreversed
/// target legs cover their total. The legs are added here, with checked integer
/// minor arithmetic, never in SQL: a sum past `i64` is a damaged dataset, not a
/// wrapped or saturated figure. An invoice without a total is not settled.
fn settled_invoices(tx: &SqliteBusinessTx<'_>, query: &CalendarQuery) -> Result<Vec<String>> {
    let rows = tx.fetch_all(
        "SELECT i.id, i.total_minor, l.amount_minor
           FROM fin_invoice i
           LEFT JOIN fin_settlement_leg l
             ON l.invoice_id = i.id AND l.role = 'target'
            AND NOT EXISTS (SELECT 1 FROM fin_reversal r WHERE r.settlement_id = l.settlement_id)
          WHERE i.status = 'issued' AND i.due_on IS NOT NULL
            AND substr(i.due_on, 1, 10) >= ?1 AND substr(i.due_on, 1, 10) <= ?2
          ORDER BY i.id",
        params![query.from.to_string(), query.to.to_string()],
        |row| {
            Ok((
                column::<String>(row, 0)?,
                column::<Option<i64>>(row, 1)?,
                column::<Option<i64>>(row, 2)?,
            ))
        },
    )?;
    let mut coverage = std::collections::BTreeMap::new();
    for (invoice, total_minor, leg_minor) in rows {
        let entry = coverage.entry(invoice).or_insert(Coverage {
            total_minor,
            settled_minor: 0,
        });
        if let Some(leg_minor) = leg_minor {
            entry.settled_minor = entry
                .settled_minor
                .checked_add(leg_minor)
                .ok_or(BackendError::DatasetDamaged)?;
        }
    }
    Ok(coverage
        .into_iter()
        .filter(|(_, c)| c.total_minor.is_some_and(|total| total <= c.settled_minor))
        .map(|(invoice, _)| invoice)
        .collect())
}

fn marks(count: usize) -> String {
    vec!["?"; count].join(", ")
}

fn read_entry(row: &Row<'_>) -> Result<CalendarEntry> {
    let kind: String = column(row, 0)?;
    let status: String = column(row, 8)?;
    Ok(CalendarEntry {
        kind: kind_of(&kind)?,
        record: RecordRef {
            kind: record_kind(row, 1)?,
            id: id(row, 2)?,
            code: column(row, 3)?,
            number: column(row, 4)?,
        },
        on: optional(row, 5, CivilDate::parse)?.ok_or(BackendError::DatasetDamaged)?,
        at: optional_time(row, 6)?,
        title: column(row, 7)?,
        status: status_of(&status)?,
    })
}

const KINDS: [(CalendarKind, &str); 6] = [
    (CalendarKind::JobDeadline, "job_deadline"),
    (CalendarKind::JobAssigned, "job_assigned"),
    (CalendarKind::QuoteRequested, "quote_requested"),
    (CalendarKind::InvoiceDue, "invoice_due"),
    (CalendarKind::FollowUp, "follow_up"),
    (CalendarKind::Reminder, "reminder"),
];

const STATUSES: [(CalendarStatus, &str); 3] = [
    (CalendarStatus::Open, "open"),
    (CalendarStatus::Overdue, "overdue"),
    (CalendarStatus::Done, "done"),
];

fn kind_word(kind: CalendarKind) -> &'static str {
    KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or("", |(_, w)| w)
}

fn kind_of(word: &str) -> Result<CalendarKind> {
    KINDS
        .iter()
        .find(|(_, w)| *w == word)
        .map(|(k, _)| *k)
        .ok_or(BackendError::DatasetDamaged)
}

fn status_word(status: CalendarStatus) -> &'static str {
    STATUSES
        .iter()
        .find(|(s, _)| *s == status)
        .map_or("", |(_, w)| w)
}

fn status_of(word: &str) -> Result<CalendarStatus> {
    STATUSES
        .iter()
        .find(|(_, w)| *w == word)
        .map(|(s, _)| *s)
        .ok_or(BackendError::DatasetDamaged)
}
