//! The reminder repository and the dated-record read of schema 7 through the
//! application ports only (FR-80..FR-83): the calendar range with its filters,
//! revision-checked reminder writes, the due boundary and the one-time
//! `notified_at`.

use std::fs;

use wl_application::{
    Activation, AuditAction, AuditActor, AuditEntry, AuditSubject, DatasetFiles, DatasetLocation,
    DatasetOrigin, NewDatasetInfo, ProfileCatalog,
    calendar::{CalendarSource, ReminderRecord, ReminderStore},
};
use wl_backend_api::{
    BackendError, CalendarKind, CalendarQuery, CalendarStatus, CivilDate, OperationId, PageRequest,
    RecordKind, RecordRef, ReminderId, ReminderQuery, ReminderState, RuleViolation,
};
use wl_domain::{RecordId, UtcTimestamp};
use wl_persistence::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn at(text: &str) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(text).unwrap()
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

struct Profile {
    root: tempfile::TempDir,
    store: SqliteBusinessStore,
}

impl Profile {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = DatasetLocation::new(root.path().join("datasets").join(id(1).to_string()));
        fs::create_dir_all(location.directory()).unwrap();
        let info = NewDatasetInfo {
            lineage_id: id(200),
            synthetic: true,
            created_at: at("2026-03-01T08:00:00.000Z"),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Gui,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location,
                lineage_id: id(200),
                synthetic: true,
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: at("2026-03-01T08:00:00.000Z"),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        Self { root, store }
    }

    /// A direct connection, to seed the records the calendar reads.
    fn database(&self) -> rusqlite::Connection {
        let path = self
            .root
            .path()
            .join("datasets")
            .join(id(1).to_string())
            .join("business.sqlite");
        let connection = rusqlite::Connection::open(path).unwrap();
        // The seeds are bare rows: no client, code allocation or audit row behind them.
        connection
            .pragma_update(None, "foreign_keys", "OFF")
            .unwrap();
        connection
    }

    fn audit_rows(&self) -> i64 {
        self.database()
            .query_row("SELECT COUNT(*) FROM audit_event", [], |row| row.get(0))
            .unwrap()
    }

    fn seed_job(&self, n: u8, deadline: &str, status: &str) {
        self.database()
            .execute(
                "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                    unit_price_minor, amount_minor, created_at, deadline_at)
                 VALUES (?1, ?2, ?3, 'Translate', ?4, 'EUR', '1', 0, 0, '2026-03-01T08:00:00.000Z', ?5)",
                rusqlite::params![
                    id(n).to_string(),
                    format!("JB-{n:06}"),
                    id(2).to_string(),
                    status,
                    deadline
                ],
            )
            .unwrap();
    }

    fn seed_quote(&self, n: u8, requested_on: &str) {
        self.database()
            .execute(
                "INSERT INTO quote(id, code, client_id, title, currency, status, requested_on,
                    total_minor, created_at)
                 VALUES (?1, ?2, ?3, 'Offer', 'EUR', 'unknown', ?4, 0, '2026-03-01T08:00:00.000Z')",
                rusqlite::params![
                    id(n).to_string(),
                    format!("QT-{n:06}"),
                    id(2).to_string(),
                    requested_on
                ],
            )
            .unwrap();
    }

    fn seed_follow_up(&self, n: u8, due_on: &str) {
        self.database()
            .execute(
                "INSERT INTO client_history(id, client_id, kind, occurred_on, text, due_on, created_at)
                 VALUES (?1, ?2, 'note', '2026-03-01', 'Call back', ?3, '2026-03-01T08:00:00.000Z')",
                rusqlite::params![id(n).to_string(), id(2).to_string(), due_on],
            )
            .unwrap();
    }

    /// An issued invoice: it is born a draft and issued by an update.
    fn seed_invoice(&self, n: u8, due_on: &str, total_minor: i64) {
        let connection = self.database();
        connection
            .execute(
                "INSERT INTO fin_document_number(id, document_kind, number, origin, allocated_at, audit_seq)
                 VALUES (?1, 'invoice', ?2, 'issued', '2026-03-01T08:00:00.000Z', 1)",
                rusqlite::params![id(n + 100).to_string(), format!("2026/{n}")],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO fin_invoice(id, code, client_id, status, currency, created_at)
                 VALUES (?1, ?2, ?3, 'draft', 'EUR', '2026-03-01T08:00:00.000Z')",
                rusqlite::params![id(n).to_string(), format!("IV-{n:06}"), id(2).to_string()],
            )
            .unwrap();
        connection
            .execute(
                "UPDATE fin_invoice SET status='issued', number_id=?2, issue_on='2026-03-01',
                    issued_at='2026-03-01T08:00:00.000Z', due_on=?3, total_minor=?4,
                    base_total_minor=?4, calc_policy='test' WHERE id=?1",
                rusqlite::params![
                    id(n).to_string(),
                    id(n + 100).to_string(),
                    due_on,
                    total_minor
                ],
            )
            .unwrap();
    }
}

fn audit(reminder: RecordId, second: u8) -> AuditEntry {
    AuditEntry {
        subject: Some(AuditSubject {
            kind: RecordKind::Reminder.code(),
            id: reminder,
        }),
        ..AuditEntry::succeeded(
            at(&format!("2026-03-02T09:00:{second:02}.000Z")),
            AuditActor::Cli,
            AuditAction::Business(OperationId::ReminderSave),
        )
    }
}

fn job_ref(n: u8) -> RecordRef {
    RecordRef {
        kind: RecordKind::Job,
        id: id(n),
        code: None,
        number: None,
    }
}

fn record(subject: RecordRef, due_at: &str) -> ReminderRecord {
    ReminderRecord {
        subject,
        due_at: at(due_at),
        note: Some("call".into()),
    }
}

fn query(from: &str, to: &str) -> CalendarQuery {
    CalendarQuery {
        from: day(from),
        to: day(to),
        kinds: vec![],
        statuses: vec![],
    }
}

fn seeded() -> Profile {
    let profile = Profile::new();
    profile.seed_job(10, "2026-03-10T09:30", "open");
    profile.seed_invoice(11, "2026-03-10", 10_000);
    profile.seed_follow_up(12, "2026-03-12");
    profile.seed_quote(13, "2026-04-01");
    profile
}

#[test]
fn fr_other_05_range() {
    let profile = seeded();
    let as_of = day("2026-03-11");

    let month = profile
        .store
        .dated(&query("2026-03-01", "2026-03-31"), as_of, 100)
        .unwrap();
    let shape: Vec<_> = month
        .iter()
        .map(|e| (e.kind, e.on.to_string(), e.status))
        .collect();
    assert_eq!(
        shape,
        [
            (
                CalendarKind::InvoiceDue,
                "2026-03-10".into(),
                CalendarStatus::Overdue
            ),
            (
                CalendarKind::JobDeadline,
                "2026-03-10".into(),
                CalendarStatus::Overdue
            ),
            (
                CalendarKind::FollowUp,
                "2026-03-12".into(),
                CalendarStatus::Open
            ),
        ]
    );
    let invoice = &month[0];
    assert_eq!(invoice.record.kind, RecordKind::Invoice);
    assert_eq!(invoice.record.id, id(11));
    assert_eq!(invoice.record.number.as_deref(), Some("2026/11"));
    assert_eq!(month[1].record.code.as_deref(), Some("JB-000010"));

    let mut only_invoices = query("2026-03-01", "2026-03-31");
    only_invoices.kinds = vec![CalendarKind::InvoiceDue];
    let invoices = profile.store.dated(&only_invoices, as_of, 100).unwrap();
    assert_eq!(invoices.len(), 1);

    let mut only_open = query("2026-03-01", "2026-04-30");
    only_open.statuses = vec![CalendarStatus::Open];
    let open = profile.store.dated(&only_open, as_of, 100).unwrap();
    let kinds: Vec<_> = open.iter().map(|e| e.kind).collect();
    assert_eq!(
        kinds,
        [CalendarKind::FollowUp, CalendarKind::QuoteRequested]
    );

    let capped = profile
        .store
        .dated(&query("2026-03-01", "2026-04-30"), as_of, 2)
        .unwrap();
    assert_eq!(capped.len(), 2);
}

#[test]
fn fr_other_05_range_status_follows_completion_and_settlement() {
    let profile = seeded();
    profile.seed_job(20, "2026-03-05T10:00", "delivered");
    let connection = profile.database();
    connection
        .execute(
            "UPDATE client_history SET done_at='2026-03-12T10:00:00.000Z' WHERE id=?1",
            [id(12).to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO fin_settlement(id, kind, client_id, effective_on, base_currency,
                difference_kind, policy, created_at, audit_seq)
             VALUES (?1, 'payment_allocation', ?2, '2026-03-09', 'EUR', 'none', 'p', 't', 1)",
            rusqlite::params![id(60).to_string(), id(2).to_string()],
        )
        .unwrap();
    connection
        .execute(
            "INSERT INTO fin_settlement_leg(id, settlement_id, role, invoice_id, seq, currency, amount_minor)
             VALUES (?1, ?2, 'target', ?3, 1, 'EUR', 10000)",
            rusqlite::params![id(61).to_string(), id(60).to_string(), id(11).to_string()],
        )
        .unwrap();

    let mut done = query("2026-03-01", "2026-03-31");
    done.statuses = vec![CalendarStatus::Done];
    let entries = profile.store.dated(&done, day("2026-03-11"), 100).unwrap();
    let mut kinds: Vec<_> = entries.iter().map(|e| (e.record.id, e.kind)).collect();
    kinds.sort_by_key(|(record, _)| *record);
    assert_eq!(
        kinds,
        [
            (id(11), CalendarKind::InvoiceDue),
            (id(12), CalendarKind::FollowUp),
            (id(20), CalendarKind::JobDeadline),
        ]
    );
}

#[test]
fn fr_other_05_reminders_are_calendar_entries() {
    let profile = seeded();
    let reminder = ReminderId(id(50));
    profile
        .store
        .insert(
            reminder,
            &record(job_ref(10), "2026-03-10T10:00:00.000Z"),
            audit(id(50), 0),
        )
        .unwrap();
    let mut only = query("2026-03-10", "2026-03-10");
    only.kinds = vec![CalendarKind::Reminder];
    let entries = profile.store.dated(&only, day("2026-03-09"), 10).unwrap();
    assert_eq!(entries.len(), 1);
    assert_eq!(entries[0].at, Some(at("2026-03-10T10:00:00.000Z")));
    assert_eq!(entries[0].record.kind, RecordKind::Reminder);
    assert_eq!(entries[0].status, CalendarStatus::Open);
}

#[test]
fn fr_other_05_reminder_writes_are_revision_checked_and_audited() {
    let profile = seeded();
    let reminder = ReminderId(id(50));
    let before = profile.audit_rows();
    let created = profile
        .store
        .insert(
            reminder,
            &record(job_ref(10), "2026-03-10T10:00:00.000Z"),
            audit(id(50), 0),
        )
        .unwrap();
    assert_eq!(
        (created.revision, created.state),
        (0, ReminderState::Pending)
    );
    assert_eq!(profile.audit_rows(), before + 1);

    let stale = profile.store.replace(
        reminder,
        3,
        &record(job_ref(10), "2026-03-10T11:00:00.000Z"),
        audit(id(50), 1),
    );
    assert_eq!(stale, Err(BackendError::Conflict));
    assert_eq!(
        profile.audit_rows(),
        before + 1,
        "a refused write leaves no audit row"
    );

    let moved = profile
        .store
        .replace(
            reminder,
            0,
            &record(job_ref(10), "2026-03-10T11:00:00.000Z"),
            audit(id(50), 2),
        )
        .unwrap();
    assert_eq!(
        (moved.revision, moved.record.due_at),
        (1, at("2026-03-10T11:00:00.000Z"))
    );

    let dismissed = profile
        .store
        .dismiss(reminder, 1, audit(id(50), 3))
        .unwrap();
    assert_eq!(
        (dismissed.revision, dismissed.state),
        (2, ReminderState::Dismissed)
    );
    assert_eq!(
        profile.store.dismiss(reminder, 2, audit(id(50), 4)),
        Err(BackendError::Rule(RuleViolation::InvalidTransition))
    );
    assert_eq!(
        profile.store.replace(
            reminder,
            2,
            &record(job_ref(10), "2026-03-11T11:00:00.000Z"),
            audit(id(50), 5)
        ),
        Err(BackendError::Rule(RuleViolation::InvalidTransition))
    );
}

#[test]
fn fr_other_05_reminder_subject_must_exist_and_be_dated() {
    let profile = seeded();
    let missing = profile.store.insert(
        ReminderId(id(51)),
        &record(job_ref(99), "2026-03-10T10:00:00.000Z"),
        audit(id(51), 0),
    );
    assert_eq!(missing, Err(BackendError::NotFound));
    let not_dated = RecordRef {
        kind: RecordKind::Proposal,
        ..job_ref(10)
    };
    assert_eq!(
        profile.store.insert(
            ReminderId(id(51)),
            &record(not_dated, "2026-03-10T10:00:00.000Z"),
            audit(id(51), 1)
        ),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn fr_other_05_due_boundary_and_notified_once() {
    let profile = seeded();
    let reminder = ReminderId(id(50));
    profile
        .store
        .insert(
            reminder,
            &record(job_ref(10), "2026-03-10T10:00:00.000Z"),
            audit(id(50), 0),
        )
        .unwrap();

    assert!(
        profile
            .store
            .due(at("2026-03-10T09:59:59.000Z"), 10)
            .unwrap()
            .is_empty()
    );
    let due = profile
        .store
        .due(at("2026-03-10T10:00:00.000Z"), 10)
        .unwrap();
    assert_eq!(due.len(), 1, "the boundary is inclusive");

    assert_eq!(
        profile
            .store
            .mark_notified(reminder, at("2026-03-10T10:00:01.000Z")),
        Ok(true)
    );
    assert_eq!(
        profile
            .store
            .mark_notified(reminder, at("2026-03-10T10:01:00.000Z")),
        Ok(false)
    );
    let stored = profile.store.get(reminder).unwrap();
    assert_eq!(stored.notified_at, Some(at("2026-03-10T10:00:01.000Z")));
    assert_eq!(stored.revision, 0, "the owner did not edit it");
    assert!(
        profile
            .store
            .due(at("2026-03-11T00:00:00.000Z"), 10)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        profile
            .store
            .mark_notified(ReminderId(id(77)), at("2026-03-10T10:00:01.000Z")),
        Err(BackendError::NotFound)
    );

    // Moving the time asks the desktop again.
    profile
        .store
        .replace(
            reminder,
            0,
            &record(job_ref(10), "2026-03-12T10:00:00.000Z"),
            audit(id(50), 1),
        )
        .unwrap();
    assert_eq!(profile.store.get(reminder).unwrap().notified_at, None);
}

#[test]
fn fr_other_05_list_is_paged_by_due_time_and_filtered() {
    let profile = seeded();
    for (n, due) in [
        (50, "2026-03-10T12:00:00.000Z"),
        (51, "2026-03-10T10:00:00.000Z"),
        (52, "2026-03-10T11:00:00.000Z"),
    ] {
        profile
            .store
            .insert(
                ReminderId(id(n)),
                &record(job_ref(10), due),
                audit(id(n), 0),
            )
            .unwrap();
    }
    profile
        .store
        .dismiss(ReminderId(id(52)), 0, audit(id(52), 1))
        .unwrap();

    let first = profile
        .store
        .list(
            &ReminderQuery::default(),
            &PageRequest {
                limit: Some(2),
                cursor: None,
            },
        )
        .unwrap();
    let order: Vec<_> = first.rows.iter().map(|r| r.id.0).collect();
    assert_eq!(order, [id(51), id(52)]);
    let second = profile
        .store
        .list(
            &ReminderQuery::default(),
            &PageRequest {
                limit: Some(2),
                cursor: first.next,
            },
        )
        .unwrap();
    assert_eq!(
        second.rows.iter().map(|r| r.id.0).collect::<Vec<_>>(),
        [id(50)]
    );
    assert!(second.next.is_none());

    let pending_by_eleven = ReminderQuery {
        due_before: Some(at("2026-03-10T11:00:00.000Z")),
        state: Some(ReminderState::Pending),
    };
    let rows = profile
        .store
        .list(&pending_by_eleven, &PageRequest::default())
        .unwrap()
        .rows;
    assert_eq!(rows.iter().map(|r| r.id.0).collect::<Vec<_>>(), [id(51)]);
}

impl Profile {
    /// One settlement with one target leg on invoice `n`; `reversed` also
    /// reverses the settlement.
    fn seed_target_leg(&self, n: u8, leg: u8, amount_minor: i64, reversed: bool) {
        let connection = self.database();
        let settlement = id(150 + leg).to_string();
        connection
            .execute(
                "INSERT INTO fin_settlement(id, kind, client_id, effective_on, base_currency,
                    difference_kind, policy, created_at, audit_seq)
                 VALUES (?1, 'payment_allocation', ?2, '2026-03-09', 'EUR', 'none', 'p', 't', 1)",
                rusqlite::params![settlement, id(2).to_string()],
            )
            .unwrap();
        connection
            .execute(
                "INSERT INTO fin_settlement_leg(id, settlement_id, role, invoice_id, seq, currency, amount_minor)
                 VALUES (?1, ?2, 'target', ?3, ?5, 'EUR', ?4)",
                rusqlite::params![id(180 + leg).to_string(), settlement, id(n).to_string(), amount_minor, leg],
            )
            .unwrap();
        if reversed {
            connection
                .execute(
                    "INSERT INTO fin_reversal(id, settlement_id, cause, reason, effective_on, created_at, audit_seq)
                     VALUES (?1, ?2, 'reversal', 'r', '2026-03-10', 't', 2)",
                    rusqlite::params![id(210 + leg).to_string(), settlement],
                )
                .unwrap();
        }
    }

    fn invoice_status(&self, n: u8) -> Result<CalendarStatus, BackendError> {
        let entries =
            self.store
                .dated(&query("2026-03-01", "2026-03-31"), day("2026-03-20"), 100)?;
        Ok(entries
            .iter()
            .find(|e| e.record.id == id(n) && e.kind == CalendarKind::InvoiceDue)
            .unwrap()
            .status)
    }
}

#[test]
fn fr_other_05_invoice_settlement_is_totalled_over_every_unreversed_leg() {
    let profile = Profile::new();
    profile.seed_invoice(11, "2026-03-10", 10_000);
    profile.seed_target_leg(11, 1, 6_000, false);
    assert_eq!(profile.invoice_status(11).unwrap(), CalendarStatus::Overdue);
    profile.seed_target_leg(11, 2, 3_999, false);
    assert_eq!(profile.invoice_status(11).unwrap(), CalendarStatus::Overdue);
    profile.seed_target_leg(11, 3, 1, false);
    assert_eq!(profile.invoice_status(11).unwrap(), CalendarStatus::Done);
}

#[test]
fn fr_other_05_reversed_legs_do_not_settle_an_invoice() {
    let profile = Profile::new();
    profile.seed_invoice(11, "2026-03-10", 10_000);
    profile.seed_target_leg(11, 1, 10_000, true);
    assert_eq!(profile.invoice_status(11).unwrap(), CalendarStatus::Overdue);
}

#[test]
fn fr_other_05_settlement_totals_that_overflow_are_an_error_not_a_wrapped_figure() {
    let profile = Profile::new();
    profile.seed_invoice(11, "2026-03-10", 10_000);
    profile.seed_target_leg(11, 1, i64::MAX, false);
    profile.seed_target_leg(11, 2, i64::MAX, false);
    assert_eq!(
        profile.invoice_status(11).unwrap_err(),
        BackendError::DatasetDamaged
    );
}
