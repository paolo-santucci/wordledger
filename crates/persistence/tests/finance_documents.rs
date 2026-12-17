//! The repositories of documents, numbering and exchange rates on a schema-5
//! store. Synthetic data only.

use std::{fmt::Debug, fs};

use rusqlite::Connection;
use wl_application::{
    Activation, AuditAction, AuditActor, AuditEntry, BusinessStore, BusinessTx, CodeSeries,
    CreditIssueStamp, CreditTx, CreditVoidStamp, DatasetFiles, DatasetLocation, DatasetOrigin,
    InvoiceTx, IssueStamp, NewDatasetInfo, NumberingTx, ProfileCatalog, RateTx, StoredClientFacts,
    StoredComponent, StoredCounter, StoredCreditLine, StoredCreditNote, StoredCreditSplit,
    StoredDocumentNumber, StoredInvoice, StoredInvoiceLine, StoredJobBilling, StoredNumberRef,
    StoredPosting, StoredRate, StoredRateSnapshot, StoredSequence, StoredVoid, VoidStamp,
    query::Keyset,
};
use wl_backend_api::{
    BackendError, BillableQuery, ClientId, CreditNoteId, CreditNoteQuery, DocumentKind,
    DocumentStatus, DocumentTarget, ExchangeRateId, InvoiceId, InvoiceLineId, InvoiceQuery, JobId,
    NumberingId, RateQuery, Result, RuleViolation,
};
use wl_domain::{CivilDate, RecordId, UtcTimestamp};
use wl_persistence::{
    SqliteBusinessStore, SqliteBusinessTx, SqliteDatasetFiles, SqliteProfileCatalog,
};

const CLIENT: u8 = 0xc1;
const OTHER_CLIENT: u8 = 0xc2;
const JOB: u8 = 0xb1;
const SECOND_JOB: u8 = 0xb2;

// ---------------------------------------------------------------------------
// Fixture

struct Dataset {
    _root: tempfile::TempDir,
    location: DatasetLocation,
    store: SqliteBusinessStore,
}

impl Dataset {
    /// A registered store with two clients and two completed jobs of the first.
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = DatasetLocation::new(root.path().join("datasets").join(id(1).to_string()));
        fs::create_dir_all(location.directory()).unwrap();
        let info = NewDatasetInfo {
            lineage_id: id(200),
            synthetic: true,
            created_at: now(),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Gui,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location: location.clone(),
                lineage_id: id(200),
                synthetic: true,
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: now(),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        let dataset = Self {
            _root: root,
            location,
            store,
        };
        dataset.seed();
        dataset
    }

    fn raw(&self) -> Connection {
        Connection::open(self.location.database()).unwrap()
    }

    fn seed(&self) {
        let database = self.raw();
        let allocate = |code: &str, series: &str| {
            database
                .execute(
                    "INSERT INTO code_allocation VALUES (?1, ?2, ?3, 1)",
                    [code, series, &now().to_rfc3339()],
                )
                .unwrap();
        };
        for (byte, code) in [(CLIENT, "CL-900001"), (OTHER_CLIENT, "CL-900002")] {
            allocate(code, "client");
            database
                .execute(
                    "INSERT INTO client(id, code, display_name, default_currency, created_at)
                        VALUES (?1, ?2, 'Synthetic Client', 'EUR', ?3)",
                    [&id(byte).to_string(), code, &now().to_rfc3339()],
                )
                .unwrap();
        }
        for (byte, code) in [(JOB, "JB-900001"), (SECOND_JOB, "JB-900002")] {
            allocate(code, "job");
            database
                .execute(
                    "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                        unit_price_minor, amount_minor, created_at)
                        VALUES (?1, ?2, ?3, 'Synthetic job', 'delivered', 'EUR', '1', 100, 100, ?4)",
                    [
                        &id(byte).to_string(),
                        code,
                        &id(CLIENT).to_string(),
                        &now().to_rfc3339(),
                    ],
                )
                .unwrap();
        }
    }

    /// One more job of the first client, after the seeded ones in id order.
    fn job(&self, byte: u8, code: &str, status: &str, cancelled_at: Option<UtcTimestamp>) {
        let database = self.raw();
        let at = now().to_rfc3339();
        database
            .execute(
                "INSERT INTO code_allocation VALUES (?1, 'job', ?2, 1)",
                [code, &at],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO job(id, code, client_id, title, status, currency, quantity,
                    unit_price_minor, amount_minor, cancelled_at, created_at)
                    VALUES (?1, ?2, ?3, 'Synthetic job', ?4, 'EUR', '1', 100, 100, ?5, ?6)",
                rusqlite::params![
                    id(byte).to_string(),
                    code,
                    id(CLIENT).to_string(),
                    status,
                    cancelled_at.map(UtcTimestamp::to_rfc3339),
                    at,
                ],
            )
            .unwrap();
    }

    /// A schema-3 invoice of `status` with one line for the job.
    fn legacy_invoice(&self, byte: u8, code: &str, status: &str, job: u8) {
        let database = self.raw();
        let at = now().to_rfc3339();
        database
            .execute(
                "INSERT INTO code_allocation VALUES (?1, 'invoice', ?2, 1)",
                [code, &at],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO invoice(id, code, client_id, status, currency, issue_date,
                    total_minor, base_currency, base_total_minor, created_at)
                    VALUES (?1, ?2, ?3, ?4, 'EUR', '2027-03-01', 100, 'EUR', 100, ?5)",
                [
                    &id(byte).to_string(),
                    code,
                    &id(CLIENT).to_string(),
                    status,
                    &at,
                ],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO invoice_line(id, invoice_id, line_no, job_id, description, quantity,
                    unit_price_minor, amount_minor)
                    VALUES (?1, ?2, 1, ?3, 'Synthetic line', '1', 100, 100)",
                [id(byte + 8), id(byte), id(job)].map(|id| id.to_string()),
            )
            .unwrap();
    }

    fn read<T>(&self, work: impl FnOnce(&mut SqliteBusinessTx<'_>) -> Result<T>) -> T {
        self.store.read(work).unwrap()
    }

    fn write<T>(&self, work: impl FnOnce(&mut SqliteBusinessTx<'_>) -> Result<T>) -> T {
        self.store.write(work).unwrap()
    }

    fn refusal<T: Debug>(
        &self,
        work: impl FnOnce(&mut SqliteBusinessTx<'_>) -> Result<T>,
    ) -> BackendError {
        self.store.write(work).unwrap_err()
    }
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn numbered_id(number: u16) -> RecordId {
    let mut bytes = [0x77; 16];
    bytes[..2].copy_from_slice(&number.to_be_bytes());
    RecordId::from_bytes(bytes)
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap()
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn client(byte: u8) -> ClientId {
    ClientId(id(byte))
}

fn invoice_id(byte: u8) -> InvoiceId {
    InvoiceId(id(byte))
}

fn job_id(byte: u8) -> JobId {
    JobId(id(byte))
}

fn draft(tx: &mut SqliteBusinessTx<'_>, record: RecordId) -> Result<StoredInvoice> {
    let invoice = StoredInvoice {
        id: InvoiceId(record),
        code: tx.allocate_code(CodeSeries::Invoice, now(), AuditActor::Gui)?,
        client: client(CLIENT),
        status: "draft".into(),
        currency: "EUR".into(),
        corrects: None,
        notes: Some("synthetic".into()),
        due_on: None,
        posting: None,
        client_facts: None,
        void: None,
        ledger_seq: 0,
        credit_seq: 0,
        created_at: now(),
        revision: 0,
    };
    tx.insert_invoice_draft(&invoice)?;
    Ok(invoice)
}

fn line(byte: u8, invoice: u8, job: u8, position: u16) -> StoredInvoiceLine {
    StoredInvoiceLine {
        id: InvoiceLineId(id(byte)),
        invoice: invoice_id(invoice),
        position,
        job: job_id(job),
        job_code: "JB-900001".into(),
        description: "Synthetic line".into(),
        pricing_mode: None,
        rate: Some("0.085".into()),
        quantity: "1000".into(),
        unit_kind: Some("word".into()),
        unit_name: Some("Word".into()),
        price_source: "legacy".into(),
        amount_minor: 8500,
    }
}

fn billing(job: u8, invoice: u8, line: u8) -> StoredJobBilling {
    StoredJobBilling {
        job: job_id(job),
        invoice: invoice_id(invoice),
        line: InvoiceLineId(id(line)),
        since: now(),
    }
}

fn component(byte: u8, owner: DocumentTarget, position: u16) -> StoredComponent {
    StoredComponent {
        id: id(byte),
        owner,
        position,
        kind: "tax".into(),
        label: "Synthetic tax".into(),
        percent: Some("22".into()),
        fixed_minor: None,
        taxable: false,
        basis_minor: Some(8500),
        amount_minor: Some(1870),
        source: None,
    }
}

/// Records a legal number and returns what a document needs to be posted.
fn posting(
    tx: &mut SqliteBusinessTx<'_>,
    byte: u8,
    kind: &str,
    text: &str,
) -> Result<StoredPosting> {
    let audit_seq = tx.append_audit(AuditEntry::succeeded(
        now(),
        AuditActor::Gui,
        AuditAction::SchemaMigrate,
    ))?;
    tx.insert_document_number(&StoredDocumentNumber {
        id: id(byte),
        kind: kind.into(),
        number: text.into(),
        origin: "issued".into(),
        sequence: None,
        period: None,
        value: None,
        allocated_at: now(),
        audit_seq,
    })?;
    Ok(StoredPosting {
        number: StoredNumberRef {
            id: id(byte),
            text: text.into(),
        },
        issue_on: day("2027-03-01"),
        issued_at: now(),
        scale: 2,
        base_currency: "EUR".into(),
        base_scale: 2,
        fx_snapshot: None,
        lines_total_minor: 8500,
        net_minor: 8500,
        tax_basis_minor: 8500,
        tax_total_minor: 1870,
        total_minor: 10370,
        base_total_minor: 10370,
        calc_policy: "fin-calc/1".into(),
    })
}

fn facts() -> StoredClientFacts {
    StoredClientFacts {
        name: "Synthetic Client".into(),
        company: Some("Synthetic Ltd".into()),
        address: Some("1 Example Street".into()),
        country: Some("IT".into()),
        vat_id: Some("IT00000000000".into()),
        tax_code: None,
        payment_terms_days: Some(60),
    }
}

/// An issued invoice `0x10` with one line `0x11` that bills `JOB`.
fn issued_invoice(dataset: &Dataset) -> IssueStamp {
    dataset.write(|tx| {
        draft(tx, id(0x10))?;
        tx.replace_draft_lines(invoice_id(0x10), &[line(0x11, 0x10, JOB, 1)])?;
        tx.insert_job_billing(&billing(JOB, 0x10, 0x11))?;
        let owner = DocumentTarget::Invoice(invoice_id(0x10));
        tx.replace_components(owner, &[component(0x12, owner, 1)])?;
        let stamp = IssueStamp {
            invoice: invoice_id(0x10),
            due_on: day("2027-04-30"),
            posting: posting(tx, 0x13, "invoice", "2027-0001")?,
            client_facts: facts(),
        };
        assert!(tx.mark_issued(&stamp)?);
        Ok(stamp)
    })
}

fn void_facts() -> StoredVoid {
    StoredVoid {
        voided_on: day("2027-03-02"),
        voided_at: now(),
        reason: "synthetic".into(),
    }
}

// ---------------------------------------------------------------------------
// Numbering

fn sequence(byte: u8, client: Option<ClientId>) -> StoredSequence {
    StoredSequence {
        id: NumberingId(id(byte)),
        kind: "invoice".into(),
        client,
        prefix: "{YYYY}-".into(),
        suffix: String::new(),
        min_digits: 4,
        reset: "yearly".into(),
        archived_at: None,
        created_at: now(),
        revision: 0,
    }
}

#[test]
fn take_number_counts_per_period_and_a_rollback_consumes_nothing() {
    let dataset = Dataset::new();
    let global = NumberingId(id(0x20));
    dataset.write(|tx| tx.insert_sequence(&sequence(0x20, None)));

    let rolled_back = dataset.refusal(|tx| -> Result<()> {
        assert_eq!(tx.take_number(global, "2027")?, 1);
        Err(BackendError::InvalidValue)
    });
    assert_eq!(rolled_back, BackendError::InvalidValue);

    assert_eq!(dataset.write(|tx| tx.take_number(global, "2027")), 1);
    assert_eq!(dataset.write(|tx| tx.take_number(global, "2027")), 2);
    assert_eq!(dataset.write(|tx| tx.take_number(global, "2028")), 1);
    let counter = dataset.read(|tx| tx.counter(global, "2027")).unwrap();
    assert_eq!(counter.next_value, 3);
    assert_eq!(dataset.read(|tx| tx.counter(global, "2029")), None);
}

#[test]
fn a_counter_can_be_set_before_and_after_it_exists() {
    let dataset = Dataset::new();
    let global = NumberingId(id(0x20));
    dataset.write(|tx| tx.insert_sequence(&sequence(0x20, None)));

    dataset.write(|tx| tx.set_counter(global, "2027", 40));
    assert_eq!(dataset.write(|tx| tx.take_number(global, "2027")), 40);
    dataset.write(|tx| tx.set_counter(global, "2027", 100));
    assert_eq!(
        dataset.read(|tx| tx.counter(global, "2027")),
        Some(StoredCounter {
            sequence: global,
            period: "2027".into(),
            next_value: 100,
            revision: 2,
        })
    );
}

#[test]
fn the_client_sequence_and_the_global_one_are_read_apart_and_can_be_updated() {
    let dataset = Dataset::new();
    let global = sequence(0x20, None);
    let own = sequence(0x21, Some(client(CLIENT)));
    dataset.write(|tx| {
        tx.insert_sequence(&global)?;
        tx.insert_sequence(&own)
    });

    let active = |client| dataset.read(|tx| tx.active_sequence(DocumentKind::Invoice, client));
    assert_eq!(active(None), Some(global.clone()));
    assert_eq!(active(Some(client(CLIENT))), Some(own.clone()));
    assert_eq!(active(Some(client(OTHER_CLIENT))), None);

    let archived = StoredSequence {
        prefix: "A-".into(),
        archived_at: Some(now()),
        revision: 1,
        ..own
    };
    dataset.write(|tx| tx.update_sequence(&archived));
    assert_eq!(active(Some(client(CLIENT))), None);
    assert_eq!(dataset.read(|tx| tx.sequences()), [global, archived]);
    let missing = sequence(0x2f, None);
    assert_eq!(
        dataset.refusal(|tx| tx.update_sequence(&missing)),
        BackendError::NotFound
    );
}

#[test]
fn legal_numbers_and_internal_codes_are_found() {
    let dataset = Dataset::new();
    let global = NumberingId(id(0x20));
    dataset.write(|tx| {
        tx.insert_sequence(&sequence(0x20, None))?;
        let audit_seq = tx.append_audit(AuditEntry::succeeded(
            now(),
            AuditActor::Gui,
            AuditAction::SchemaMigrate,
        ))?;
        for (byte, value) in [(0x30, 7), (0x31, 3)] {
            tx.insert_document_number(&StoredDocumentNumber {
                id: id(byte),
                kind: "invoice".into(),
                number: format!("2027-{value:04}"),
                origin: "issued".into(),
                sequence: Some(global),
                period: Some("2027".into()),
                value: Some(value),
                allocated_at: now(),
                audit_seq,
            })?;
        }
        Ok(())
    });

    assert_eq!(dataset.read(|tx| tx.max_used(global, "2027")), Some(7));
    assert_eq!(dataset.read(|tx| tx.max_used(global, "2028")), None);
    let taken = |kind, text| dataset.read(|tx| tx.number_taken(kind, text));
    assert!(taken(DocumentKind::Invoice, "2027-0007"));
    assert!(!taken(DocumentKind::CreditNote, "2027-0007"));
    assert!(dataset.read(|tx| tx.code_exists("CL-900001")));
    assert!(!dataset.read(|tx| tx.code_exists("2027-0007")));
}

// ---------------------------------------------------------------------------
// Invoices

#[test]
fn a_job_is_billed_once_on_a_draft_and_on_an_issued_invoice() {
    let dataset = Dataset::new();
    dataset.write(|tx| {
        draft(tx, id(0x10))?;
        draft(tx, id(0x40))?;
        tx.replace_draft_lines(invoice_id(0x10), &[line(0x11, 0x10, JOB, 1)])?;
        tx.replace_draft_lines(invoice_id(0x40), &[line(0x41, 0x40, JOB, 1)])?;
        tx.insert_job_billing(&billing(JOB, 0x10, 0x11))
    });
    let second = billing(JOB, 0x40, 0x41);
    let billed = BackendError::Rule(RuleViolation::JobAlreadyBilled);
    assert_eq!(dataset.refusal(|tx| tx.insert_job_billing(&second)), billed);
    assert_eq!(
        dataset.read(|tx| tx.job_billing(job_id(JOB))),
        Some(billing(JOB, 0x10, 0x11))
    );

    dataset.write(|tx| {
        let stamp = IssueStamp {
            invoice: invoice_id(0x10),
            due_on: day("2027-03-31"),
            posting: posting(tx, 0x13, "invoice", "2027-0001")?,
            client_facts: facts(),
        };
        tx.mark_issued(&stamp)
    });
    assert_eq!(dataset.refusal(|tx| tx.insert_job_billing(&second)), billed);
}

#[test]
fn replacing_draft_lines_keeps_the_reservation_of_the_jobs_that_stay() {
    let dataset = Dataset::new();
    dataset.write(|tx| {
        draft(tx, id(0x10))?;
        let lines = [line(0x11, 0x10, JOB, 1), line(0x12, 0x10, SECOND_JOB, 2)];
        tx.replace_draft_lines(invoice_id(0x10), &lines)?;
        tx.insert_job_billing(&billing(JOB, 0x10, 0x11))?;
        tx.insert_job_billing(&billing(SECOND_JOB, 0x10, 0x12))
    });

    let replaced = [line(0x14, 0x10, JOB, 1)];
    dataset.write(|tx| tx.replace_draft_lines(invoice_id(0x10), &replaced));

    assert_eq!(
        dataset.read(|tx| tx.invoice_lines(invoice_id(0x10))),
        replaced
    );
    assert_eq!(
        dataset.read(|tx| tx.job_billing(job_id(JOB))),
        Some(billing(JOB, 0x10, 0x14))
    );
    assert_eq!(dataset.read(|tx| tx.job_billing(job_id(SECOND_JOB))), None);
    dataset.write(|tx| tx.delete_job_billing(job_id(JOB)));
    assert_eq!(dataset.read(|tx| tx.job_billing(job_id(JOB))), None);
}

#[test]
fn a_draft_header_is_rewritten_and_only_bump_moves_the_revision() {
    let dataset = Dataset::new();
    let inserted = dataset.write(|tx| draft(tx, id(0x10)));
    let edited = StoredInvoice {
        client: client(OTHER_CLIENT),
        currency: "USD".into(),
        notes: None,
        due_on: Some(day("2027-05-01")),
        revision: 9,
        ..inserted
    };
    dataset.write(|tx| tx.update_draft_header(&edited));

    let stored = dataset.read(|tx| tx.invoice(invoice_id(0x10)));
    assert_eq!(
        stored,
        Some(StoredInvoice {
            revision: 0,
            ..edited
        })
    );
    assert!(dataset.write(|tx| tx.bump_invoice(invoice_id(0x10), 0)));
    assert!(!dataset.write(|tx| tx.bump_invoice(invoice_id(0x10), 0)));
    assert_eq!(
        dataset
            .read(|tx| tx.invoice(invoice_id(0x10)))
            .unwrap()
            .revision,
        1
    );
    assert_eq!(dataset.read(|tx| tx.invoice(invoice_id(0x4f))), None);
}

#[test]
fn an_issued_invoice_reads_back_frozen_and_is_voided_once() {
    let dataset = Dataset::new();
    let void = VoidStamp {
        invoice: invoice_id(0x10),
        void: void_facts(),
    };
    let stamp = issued_invoice(&dataset);
    let owner = DocumentTarget::Invoice(invoice_id(0x10));

    let issued = dataset.read(|tx| tx.invoice(invoice_id(0x10))).unwrap();
    assert_eq!(issued.status, "issued");
    assert_eq!(issued.due_on, Some(stamp.due_on));
    assert_eq!(issued.posting, Some(stamp.posting.clone()));
    assert_eq!(issued.client_facts, Some(stamp.client_facts.clone()));
    assert_eq!(issued.void, None);
    assert_eq!(
        dataset.read(|tx| tx.components(owner)),
        [component(0x12, owner, 1)]
    );
    assert!(!dataset.write(|tx| tx.mark_issued(&stamp)));

    assert!(dataset.write(|tx| tx.mark_void(&void)));
    assert!(!dataset.write(|tx| tx.mark_void(&void)));
    let voided = dataset.read(|tx| tx.invoice(invoice_id(0x10))).unwrap();
    assert_eq!(voided.status, "void");
    assert_eq!(voided.void, Some(void_facts()));
    assert_eq!(voided.posting, Some(stamp.posting));
    dataset.write(|tx| tx.delete_job_billing(job_id(JOB)));
    assert_eq!(dataset.read(|tx| tx.job_billing(job_id(JOB))), None);
}

#[test]
fn only_a_draft_is_deleted_and_it_takes_lines_components_and_billing_with_it() {
    let dataset = Dataset::new();
    let not_a_draft = BackendError::Rule(RuleViolation::NotADraft);
    issued_invoice(&dataset);
    let draft_row = dataset.write(|tx| {
        let row = draft(tx, id(0x40))?;
        tx.replace_draft_lines(row.id, &[line(0x41, 0x40, SECOND_JOB, 1)])?;
        tx.insert_job_billing(&billing(SECOND_JOB, 0x40, 0x41))?;
        let owner = DocumentTarget::Invoice(row.id);
        tx.replace_components(owner, &[component(0x42, owner, 1)])?;
        Ok(row)
    });
    assert!(!dataset.write(|tx| tx.mark_void(&VoidStamp {
        invoice: draft_row.id,
        void: void_facts(),
    })));

    dataset.write(|tx| tx.delete_draft(draft_row.id));
    let owner = DocumentTarget::Invoice(draft_row.id);
    assert_eq!(dataset.read(|tx| tx.invoice(draft_row.id)), None);
    assert_eq!(dataset.read(|tx| tx.invoice_lines(draft_row.id)), []);
    assert_eq!(dataset.read(|tx| tx.components(owner)), []);
    assert_eq!(dataset.read(|tx| tx.job_billing(job_id(SECOND_JOB))), None);
    assert!(dataset.read(|tx| tx.code_exists(draft_row.code.as_str())));
    assert_eq!(
        dataset.refusal(|tx| tx.delete_draft(draft_row.id)),
        BackendError::NotFound
    );

    let posted = invoice_id(0x10);
    assert_eq!(dataset.refusal(|tx| tx.delete_draft(posted)), not_a_draft);
    assert_eq!(
        dataset.refusal(|tx| tx.replace_draft_lines(posted, &[])),
        not_a_draft
    );
    let row = dataset.read(|tx| tx.invoice(posted)).unwrap();
    assert_eq!(
        dataset.refusal(|tx| tx.update_draft_header(&row)),
        not_a_draft
    );
    assert_eq!(dataset.read(|tx| tx.invoice_lines(posted)).len(), 1);
}

#[test]
fn an_unknown_status_code_is_returned_raw() {
    let dataset = Dataset::new();
    dataset.write(|tx| draft(tx, id(0x10)));
    let database = dataset.raw();
    let trigger: String = database
        .query_row(
            "SELECT sql FROM sqlite_schema WHERE name = 'fin_invoice_status_forward'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    database
        .execute_batch(&format!(
            "DROP TRIGGER fin_invoice_status_forward;
             UPDATE fin_invoice SET status = 'archived-by-v9';
             {trigger};"
        ))
        .unwrap();
    drop(database);

    let stored = dataset.read(|tx| tx.invoice(invoice_id(0x10))).unwrap();
    assert_eq!(stored.status, "archived-by-v9");
}

#[test]
fn invoices_that_tie_on_every_sort_key_page_in_creation_order() {
    use wl_application::query::ListAfter;

    let dataset = Dataset::new();
    let created = [900, 20, 700, 10, 500];
    dataset.write(|tx| {
        for number in created {
            draft(tx, numbered_id(number))?;
        }
        Ok(())
    });
    // One creation instant for all, so only the insertion order is left to tell them apart.
    dataset
        .raw()
        .execute(
            "UPDATE fin_invoice SET created_at = '2026-12-01T00:00:00.000Z'",
            [],
        )
        .unwrap();

    let all = InvoiceQuery::default();
    let mut walked = Vec::new();
    let mut after: Option<ListAfter> = None;
    loop {
        let page = dataset.read(|tx| tx.list_invoices_sorted(&all, after.as_ref(), 2));
        let Some(last) = page.rows.last() else { break };
        after = Some(ListAfter {
            id: last.id,
            position: Some(last.position.clone()),
        });
        walked.extend(page.rows.iter().map(|row| row.id));
    }
    let expected: Vec<_> = created.map(numbered_id).into();
    assert_eq!(walked, expected);
}

#[test]
fn invoices_are_paged_by_creation_and_filtered() {
    let dataset = Dataset::new();
    dataset.write(|tx| {
        for number in 0..501 {
            draft(tx, numbered_id(number))?;
        }
        Ok(())
    });
    let all = InvoiceQuery::default();
    let first = dataset.read(|tx| tx.list_invoices(&all, None, 500));
    assert_eq!(first.len(), 500);
    let last = first.last().unwrap();
    let after = Keyset {
        key: last.created_at.to_rfc3339(),
        id: last.id.0,
    };
    let rest = dataset.read(|tx| tx.list_invoices(&all, Some(&after), 500));
    assert_eq!(rest.len(), 1);
    assert_eq!(rest[0].id, InvoiceId(numbered_id(500)));

    let count = |query: InvoiceQuery| dataset.read(|tx| tx.list_invoices(&query, None, 500)).len();
    let of = |client| InvoiceQuery {
        client: Some(client),
        ..InvoiceQuery::default()
    };
    assert_eq!(count(of(client(OTHER_CLIENT))), 0);
    let issued = InvoiceQuery {
        status: Some(DocumentStatus::Issued),
        ..InvoiceQuery::default()
    };
    assert_eq!(count(issued), 0);
    // Only an issued invoice can be overdue; the date is the caller's to apply.
    let overdue = InvoiceQuery {
        overdue_only: true,
        ..InvoiceQuery::default()
    };
    assert_eq!(count(overdue), 0);
}

#[test]
fn billable_candidates_are_paged_and_filtered_without_judging_eligibility() {
    let dataset = Dataset::new();
    issued_invoice(&dataset);
    let list = |query: BillableQuery, after: Option<Keyset>, limit| {
        dataset.read(|tx| tx.billable_candidates(&query, after.as_ref(), limit))
    };
    let all = BillableQuery::default();
    let first = list(all.clone(), None, 1);
    assert_eq!(first.len(), 1);
    assert_eq!(first[0].id, job_id(JOB));
    let after = Keyset {
        key: first[0].created_at.to_rfc3339(),
        id: first[0].id.0,
    };
    let rest = list(all.clone(), Some(after), 500);
    assert_eq!(
        rest.iter().map(|job| job.id).collect::<Vec<_>>(),
        [job_id(SECOND_JOB)]
    );

    let other_currency = BillableQuery {
        currency: Some("USD".into()),
        ..all.clone()
    };
    assert_eq!(list(other_currency, None, 500), []);
    let other_client = BillableQuery {
        client: Some(client(OTHER_CLIENT)),
        ..all
    };
    assert_eq!(list(other_client, None, 500), []);
}

#[test]
fn open_billable_candidates_leave_out_only_jobs_that_cannot_be_billed() {
    const OPEN: u8 = 0xb3;
    const CANCELLED: u8 = 0xb4;
    const UNDONE: u8 = 0xb5;
    const LEGACY: u8 = 0xb6;
    const LEGACY_VOID: u8 = 0xb7;
    let dataset = Dataset::new();
    issued_invoice(&dataset);
    for (job, code, status, cancelled) in [
        (OPEN, "JB-900003", "open", false),
        (CANCELLED, "JB-900004", "cancelled", false),
        (UNDONE, "JB-900005", "delivered", true),
        (LEGACY, "JB-900006", "delivered", false),
        (LEGACY_VOID, "JB-900007", "delivered", false),
    ] {
        dataset.job(job, code, status, cancelled.then(now));
    }
    dataset.legacy_invoice(0xd1, "IN-900001", "issued", LEGACY);
    dataset.legacy_invoice(0xd2, "IN-900002", "void", LEGACY_VOID);

    let all = BillableQuery::default();
    let first = dataset.read(|tx| tx.open_billable_candidates(&all, None, 1));
    let after = Keyset {
        key: first[0].created_at.to_rfc3339(),
        id: first[0].id.0,
    };
    let rest = dataset.read(|tx| tx.open_billable_candidates(&all, Some(&after), 500));
    let found: Vec<_> = first.iter().chain(&rest).map(|job| job.id).collect();
    assert_eq!(found, [job_id(SECOND_JOB), job_id(LEGACY_VOID)]);

    let other_client = BillableQuery {
        client: Some(client(OTHER_CLIENT)),
        ..all
    };
    let none = dataset.read(|tx| tx.open_billable_candidates(&other_client, None, 500));
    assert_eq!(none, []);
}

// ---------------------------------------------------------------------------
// Credit notes

fn credit_draft(tx: &mut SqliteBusinessTx<'_>, byte: u8) -> Result<StoredCreditNote> {
    let note = StoredCreditNote {
        id: CreditNoteId(id(byte)),
        code: tx.allocate_code(CodeSeries::CreditNote, now(), AuditActor::Gui)?,
        invoice: invoice_id(0x10),
        client: client(CLIENT),
        status: "draft".into(),
        scope: "lines".into(),
        currency: "EUR".into(),
        notes: None,
        posting: None,
        split: None,
        ledger_seq: 0,
        void: None,
        created_at: now(),
        revision: 0,
    };
    tx.insert_credit_draft(&note)?;
    Ok(note)
}

fn credit_line(byte: u8, note: u8) -> StoredCreditLine {
    StoredCreditLine {
        id: id(byte),
        credit_note: CreditNoteId(id(note)),
        invoice_line: InvoiceLineId(id(0x11)),
        amount_minor: 100,
    }
}

#[test]
fn a_credit_note_is_issued_once_advancing_its_invoice_and_then_voided() {
    let dataset = Dataset::new();
    let invoice = issued_invoice(&dataset);
    let note = CreditNoteId(id(0x50));
    let owner = DocumentTarget::CreditNote(note);
    let reversed = StoredComponent {
        source: Some(id(0x12)),
        ..component(0x52, owner, 1)
    };
    let inserted = dataset.write(|tx| {
        let inserted = credit_draft(tx, 0x50)?;
        tx.replace_credit_lines(note, &[credit_line(0x51, 0x50)])?;
        tx.replace_components(owner, std::slice::from_ref(&reversed))?;
        Ok(inserted)
    });
    assert_eq!(
        dataset.read(|tx| tx.credit_lines(note)),
        [credit_line(0x51, 0x50)]
    );
    assert_eq!(dataset.read(|tx| tx.components(owner)), [reversed]);

    let edited = StoredCreditNote {
        scope: "remainder".into(),
        notes: Some("synthetic".into()),
        ..inserted
    };
    dataset.write(|tx| tx.update_credit_header(&edited));
    assert_eq!(dataset.read(|tx| tx.credit_note(note)), Some(edited));
    assert!(dataset.write(|tx| tx.bump_credit(note, 0)));
    assert!(!dataset.write(|tx| tx.bump_credit(note, 0)));

    let void = CreditVoidStamp {
        credit_note: note,
        void: void_facts(),
    };
    assert!(!dataset.write(|tx| tx.mark_credit_void(&void)));
    let stamp = dataset.write(|tx| {
        let stamp = CreditIssueStamp {
            credit_note: note,
            posting: StoredPosting {
                number: posting(tx, 0x53, "credit_note", "NC-2027-0001")?.number,
                ..invoice.posting.clone()
            },
            split: StoredCreditSplit {
                reduction_minor: 100,
                refundable_minor: 0,
                credit_seq: 1,
            },
        };
        assert!(tx.mark_credit_issued(&stamp)?);
        assert!(!tx.mark_credit_issued(&stamp)?);
        Ok(stamp)
    });
    let stored = dataset.read(|tx| tx.credit_note(note)).unwrap();
    assert_eq!(stored.status, "issued");
    assert_eq!(stored.posting, Some(stamp.posting));
    assert_eq!(stored.split, Some(stamp.split));
    let credited = dataset.read(|tx| tx.invoice(invoice_id(0x10))).unwrap();
    assert_eq!((credited.credit_seq, credited.revision), (1, 0));

    assert!(dataset.write(|tx| tx.mark_credit_void(&void)));
    assert!(!dataset.write(|tx| tx.mark_credit_void(&void)));
    let voided = dataset.read(|tx| tx.credit_note(note)).unwrap();
    assert_eq!(voided.void, Some(void_facts()));
    assert_eq!(
        dataset.refusal(|tx| tx.delete_credit_draft(note)),
        BackendError::Rule(RuleViolation::NotADraft)
    );
}

#[test]
fn credit_notes_are_listed_and_a_draft_is_deleted_with_its_parts() {
    let dataset = Dataset::new();
    issued_invoice(&dataset);
    let note = CreditNoteId(id(0x50));
    let owner = DocumentTarget::CreditNote(note);
    let (first, second) = dataset.write(|tx| {
        let first = credit_draft(tx, 0x50)?;
        let second = credit_draft(tx, 0x60)?;
        tx.replace_credit_lines(note, &[credit_line(0x51, 0x50)])?;
        tx.replace_components(owner, &[component(0x52, owner, 1)])?;
        Ok((first, second))
    });
    assert_eq!(
        dataset.read(|tx| tx.credits_of_invoice(invoice_id(0x10))),
        [first.clone(), second.clone()]
    );
    let query = CreditNoteQuery {
        client: Some(client(CLIENT)),
        status: Some(DocumentStatus::Draft),
    };
    let after = Keyset {
        key: first.created_at.to_rfc3339(),
        id: first.id.0,
    };
    let page = dataset.read(|tx| tx.list_credit_notes(&query, Some(&after), 500));
    assert_eq!(page, std::slice::from_ref(&second));

    dataset.write(|tx| tx.delete_credit_draft(note));
    assert_eq!(dataset.read(|tx| tx.credit_note(note)), None);
    assert_eq!(dataset.read(|tx| tx.credit_lines(note)), []);
    assert_eq!(dataset.read(|tx| tx.components(owner)), []);
    assert_eq!(
        dataset.refusal(|tx| tx.delete_credit_draft(note)),
        BackendError::NotFound
    );
}

// ---------------------------------------------------------------------------
// Exchange rates

fn rate(byte: u8, currency: &str, on: &str) -> StoredRate {
    StoredRate {
        id: ExchangeRateId(id(byte)),
        currency: currency.into(),
        base_currency: "EUR".into(),
        rate: "0.920000".into(),
        rate_on: day(on),
        note: Some("synthetic".into()),
        supersedes: None,
        superseded_at: None,
        created_at: now(),
        revision: 0,
    }
}

#[test]
fn the_latest_active_rate_not_after_the_date_is_suggested() {
    let dataset = Dataset::new();
    let older = rate(0x70, "USD", "2027-02-01");
    let superseded = rate(0x71, "USD", "2027-03-01");
    let same_day = StoredRate {
        rate: "0.930000".into(),
        supersedes: Some(superseded.id),
        ..rate(0x72, "USD", "2027-03-01")
    };
    let later = rate(0x73, "USD", "2027-03-02");
    let other = rate(0x74, "GBP", "2027-03-01");
    dataset.write(|tx| {
        tx.insert_rate(&older)?;
        tx.insert_rate(&superseded)?;
        assert!(tx.mark_superseded(superseded.id, same_day.id, now())?);
        assert!(!tx.mark_superseded(superseded.id, same_day.id, now())?);
        tx.insert_rate(&same_day)?;
        tx.insert_rate(&later)?;
        tx.insert_rate(&other)
    });

    let latest = |on| dataset.read(|tx| tx.latest_rate("USD", "EUR", day(on)));
    assert_eq!(latest("2027-03-01"), Some(same_day.clone()));
    assert_eq!(latest("2027-02-28"), Some(older.clone()));
    assert_eq!(latest("2027-01-31"), None);
    let old = dataset.read(|tx| tx.rate(superseded.id)).unwrap();
    assert_eq!((old.superseded_at, old.revision), (Some(now()), 1));

    let usd = RateQuery {
        currency: Some("USD".into()),
    };
    let page = dataset.read(|tx| tx.list_rates(&usd, None, 2));
    assert_eq!(
        page.iter().map(|rate| rate.id).collect::<Vec<_>>(),
        [older.id, superseded.id]
    );
    let after = Keyset {
        key: page[1].created_at.to_rfc3339(),
        id: page[1].id.0,
    };
    let rest = dataset.read(|tx| tx.list_rates(&usd, Some(&after), 500));
    assert_eq!(rest, [same_day, later]);
}

#[test]
fn a_rate_snapshot_reads_back() {
    let dataset = Dataset::new();
    let catalogue = rate(0x70, "USD", "2027-02-01");
    let snapshot = StoredRateSnapshot {
        id: id(0x80),
        currency: "USD".into(),
        base_currency: "EUR".into(),
        rate: "0.920000".into(),
        direction: "base_per_unit".into(),
        rate_on: day("2027-02-01"),
        source: "catalogue".into(),
        catalogue_rate: Some(catalogue.id),
        created_at: now(),
    };
    dataset.write(|tx| {
        tx.insert_rate(&catalogue)?;
        tx.insert_snapshot(&snapshot)
    });
    assert_eq!(dataset.read(|tx| tx.snapshot(snapshot.id)), Some(snapshot));
    assert_eq!(dataset.read(|tx| tx.snapshot(id(0x81))), None);
    assert_eq!(dataset.read(|tx| tx.rate(ExchangeRateId(id(0x7f)))), None);
}
