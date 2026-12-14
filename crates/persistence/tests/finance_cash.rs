//! The repositories of cash, ledgers, reports, batches and legacy evidence on a
//! schema-5 store. Synthetic data only.

use std::{fs, path::Path};

use rusqlite::{Connection, types::Value};
use wl_application::{
    Activation, AuditAction, AuditActor, AuditEntry, AuditSeq, BatchTx, BusinessStore, BusinessTx,
    CashKind, CashRef, CashTx, CodeSeries, CreditIssueStamp, CreditTx, DatasetFiles,
    DatasetLocation, DatasetOrigin, DifferencePosition, FinanceReportTx, InvoiceTx, IssueStamp,
    LedgerRef, LedgerTx, LegacyFinanceTx, LegacyOwner, NumberingTx, ProfileCatalog,
    StoredBatchItem, StoredBatchRun, StoredCash, StoredCashReversal, StoredClientFacts,
    StoredCreditNote, StoredCreditSplit, StoredDocument, StoredDocumentNumber, StoredFee,
    StoredInvoice, StoredLeg, StoredNumberRef, StoredPosting, StoredReversal, StoredSettlement,
    StoredSettlementRow, StoredShareAdjustment, StoredVoid, VoidStamp, query::Keyset,
};
use wl_backend_api::{
    BackendError, BatchId, CashQuery, ClientId, CreditNoteId, InvoiceId, JobId, LegacyInvoiceId,
    LegacyPaymentId, PaymentId, RefundId, Result, SettlementId,
};
use wl_domain::{CivilDate, RecordId, UtcTimestamp};
use wl_persistence::{
    SqliteBusinessStore, SqliteBusinessTx, SqliteDatasetFiles, SqliteProfileCatalog,
};

const CHAIN_V4: [&str; 4] = [
    include_str!("../migrations/0001_demo.sql"),
    include_str!("../migrations/0002_ledger_identity.sql"),
    include_str!("../migrations/0003_core_audit.sql"),
    include_str!("../migrations/0004_business_core.sql"),
];
const V4_ROWS: &str = include_str!("../../../tests/fixtures/schema/v4-rows.sql");
const LEGACY_TABLES: [&str; 4] = ["invoice", "invoice_line", "payment", "allocation"];

const CLIENT: &str = "c0000000000000000000000000000001";
const OTHER_CLIENT: &str = "c0000000000000000000000000000002";

// ---------------------------------------------------------------------------
// Fixture

/// The schema-4 rows of `v4-rows.sql`, upgraded to schema 5 and registered.
struct Dataset {
    _root: tempfile::TempDir,
    location: DatasetLocation,
    store: SqliteBusinessStore,
}

impl Dataset {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = upgraded_v4(root.path());
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location: location.clone(),
                lineage_id: RecordId::parse("5eed0000000000000000000000000004").unwrap(),
                synthetic: true,
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: now(),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        Self {
            _root: root,
            location,
            store,
        }
    }

    fn read<T>(&self, work: impl FnOnce(&mut SqliteBusinessTx<'_>) -> Result<T>) -> T {
        self.store.read(work).unwrap()
    }

    fn write<T>(&self, work: impl FnOnce(&mut SqliteBusinessTx<'_>) -> Result<T>) -> T {
        self.store.write(work).unwrap()
    }

    fn count(&self, table: &str) -> i64 {
        Connection::open(self.location.database())
            .unwrap()
            .query_row(&format!("SELECT count(*) FROM {table}"), [], |row| {
                row.get(0)
            })
            .unwrap()
    }

    /// Every legacy row, as text that keeps the type of every value.
    fn legacy_dump(&self) -> Vec<String> {
        let database = Connection::open(self.location.database()).unwrap();
        let mut dump = Vec::new();
        for table in LEGACY_TABLES {
            let mut statement = database
                .prepare(&format!("SELECT * FROM {table} ORDER BY id"))
                .unwrap();
            let width = statement.column_count();
            let mut rows = statement.query([]).unwrap();
            while let Some(row) = rows.next().unwrap() {
                let values: Vec<Value> = (0..width).map(|index| row.get(index).unwrap()).collect();
                dump.push(format!("{table} {values:?}"));
            }
        }
        dump
    }
}

fn upgraded_v4(root: &Path) -> DatasetLocation {
    let location = DatasetLocation::new(root.join("datasets").join(id(1).to_string()));
    fs::create_dir_all(location.directory()).unwrap();
    let database = Connection::open(location.database()).unwrap();
    for step in CHAIN_V4 {
        database.execute_batch(&step.replace("\r\n", "\n")).unwrap();
    }
    database.execute_batch(V4_ROWS).unwrap();
    drop(database);
    let audit = AuditEntry::succeeded(now(), AuditActor::Gui, AuditAction::SchemaMigrate);
    SqliteDatasetFiles.migrate(&location, audit).unwrap();
    location
}

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn now() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2027-03-01T10:00:00.000Z").unwrap()
}

fn later(minute: u8) -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339(&format!("2027-03-01T10:{minute:02}:00.000Z")).unwrap()
}

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn client(text: &str) -> ClientId {
    ClientId(RecordId::parse(text).unwrap())
}

fn job(number: u8) -> JobId {
    JobId(RecordId::parse(&format!("b{number:0>31}")).unwrap())
}

fn legacy_invoice(number: u8) -> LegacyInvoiceId {
    LegacyInvoiceId(RecordId::parse(&format!("d{number:0>31}")).unwrap())
}

fn legacy_payment(number: u8) -> LegacyPaymentId {
    LegacyPaymentId(RecordId::parse(&format!("f{number:0>31}")).unwrap())
}

fn audit(tx: &mut SqliteBusinessTx<'_>) -> Result<AuditSeq> {
    tx.append_audit(AuditEntry::succeeded(
        now(),
        AuditActor::Gui,
        AuditAction::SchemaMigrate,
    ))
}

fn posting(tx: &mut SqliteBusinessTx<'_>, byte: u8, kind: &str, on: &str) -> Result<StoredPosting> {
    let text = format!("T-{byte}");
    let audit_seq = audit(tx)?;
    tx.insert_document_number(&StoredDocumentNumber {
        id: id(byte),
        kind: kind.into(),
        number: text.clone(),
        origin: "issued".into(),
        sequence: None,
        period: None,
        value: None,
        allocated_at: now(),
        audit_seq,
    })?;
    Ok(StoredPosting {
        number: StoredNumberRef { id: id(byte), text },
        issue_on: day(on),
        issued_at: now(),
        scale: 2,
        base_currency: "EUR".into(),
        base_scale: 2,
        fx_snapshot: None,
        lines_total_minor: 100,
        net_minor: 100,
        tax_basis_minor: 100,
        tax_total_minor: 0,
        total_minor: 100,
        base_total_minor: 92,
        calc_policy: "fin-calc/1".into(),
    })
}

fn draft(tx: &mut SqliteBusinessTx<'_>, byte: u8, owner: &str) -> Result<()> {
    let invoice = StoredInvoice {
        id: InvoiceId(id(byte)),
        code: tx.allocate_code(CodeSeries::Invoice, now(), AuditActor::Gui)?,
        client: client(owner),
        status: "draft".into(),
        currency: "EUR".into(),
        corrects: None,
        notes: None,
        due_on: None,
        posting: None,
        client_facts: None,
        void: None,
        ledger_seq: 0,
        credit_seq: 0,
        created_at: now(),
        revision: 0,
    };
    tx.insert_invoice_draft(&invoice)
}

/// An invoice of total 1.00 and base total 0.92.
fn issue(
    tx: &mut SqliteBusinessTx<'_>,
    byte: u8,
    number: u8,
    owner: &str,
    on: &str,
) -> Result<InvoiceId> {
    draft(tx, byte, owner)?;
    let stamp = IssueStamp {
        invoice: InvoiceId(id(byte)),
        due_on: day("2027-12-31"),
        posting: posting(tx, number, "invoice", on)?,
        client_facts: StoredClientFacts {
            name: "Synthetic Client".into(),
            company: None,
            address: None,
            country: None,
            vat_id: None,
            tax_code: None,
            payment_terms_days: None,
        },
    };
    assert!(tx.mark_issued(&stamp)?);
    Ok(stamp.invoice)
}

fn issue_credit(
    tx: &mut SqliteBusinessTx<'_>,
    byte: u8,
    number: u8,
    invoice: InvoiceId,
    on: &str,
) -> Result<CreditNoteId> {
    let note = StoredCreditNote {
        id: CreditNoteId(id(byte)),
        code: tx.allocate_code(CodeSeries::CreditNote, now(), AuditActor::Gui)?,
        invoice,
        client: client(CLIENT),
        status: "draft".into(),
        scope: "remainder".into(),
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
    let stamp = CreditIssueStamp {
        credit_note: note.id,
        posting: posting(tx, number, "credit_note", on)?,
        split: StoredCreditSplit {
            reduction_minor: 100,
            refundable_minor: 0,
            credit_seq: 1,
        },
    };
    assert!(tx.mark_credit_issued(&stamp)?);
    Ok(note.id)
}

fn cash(
    tx: &mut SqliteBusinessTx<'_>,
    movement: CashRef,
    owner: &str,
    on: &str,
    created_at: UtcTimestamp,
) -> Result<StoredCash> {
    let series = match movement {
        CashRef::Payment(_) => CodeSeries::Payment,
        CashRef::Refund(_) => CodeSeries::Refund,
    };
    let stored = StoredCash {
        movement,
        code: tx.allocate_code(series, now(), AuditActor::Gui)?,
        client: client(owner),
        currency: "USD".into(),
        scale: 2,
        completeness: "complete".into(),
        gross_minor: Some(100),
        observed_net_minor: None,
        base_currency: "EUR".into(),
        base_scale: 2,
        base_gross_minor: Some(92),
        fx_snapshot: None,
        date: day(on),
        method: Some("bank".into()),
        reference: Some("synthetic".into()),
        notes: None,
        ledger_seq: 0,
        created_at,
        revision: 0,
    };
    match movement {
        CashRef::Payment(_) => tx.insert_payment(&stored)?,
        CashRef::Refund(_) => tx.insert_refund(&stored)?,
    }
    Ok(stored)
}

fn payment_ref(byte: u8) -> CashRef {
    CashRef::Payment(PaymentId(id(byte)))
}

fn refund_ref(byte: u8) -> CashRef {
    CashRef::Refund(RefundId(id(byte)))
}

fn leg(byte: u8, role: &str, record: LedgerRef, seq: i64, amount_minor: i64) -> StoredLeg {
    StoredLeg {
        id: id(byte),
        role: role.into(),
        record,
        seq,
        currency: "EUR".into(),
        amount_minor,
        base_minor: Some(amount_minor - 1),
    }
}

fn settlement(
    tx: &mut SqliteBusinessTx<'_>,
    byte: u8,
    on: &str,
    legs: Vec<StoredLeg>,
) -> Result<StoredSettlement> {
    Ok(StoredSettlement {
        id: SettlementId(id(byte)),
        kind: "payment_allocation".into(),
        client: client(CLIENT),
        effective_on: day(on),
        base_currency: "EUR".into(),
        difference_kind: "realized_fx".into(),
        difference_minor: Some(3),
        implied_rate: Some("1.25".into()),
        policy: "fin-alloc/1".into(),
        reason: None,
        created_at: now(),
        audit_seq: audit(tx)?,
        legs,
    })
}

/// Allocates `amount` of the payment to the invoice, at the next positions.
fn allocate(
    tx: &mut SqliteBusinessTx<'_>,
    byte: u8,
    on: &str,
    invoice: InvoiceId,
    payment: PaymentId,
    amount: i64,
) -> Result<StoredSettlement> {
    let target = LedgerRef::Invoice(invoice);
    let source = LedgerRef::Payment(payment);
    let legs = vec![
        leg(byte + 1, "target", target, tx.next_seq(target)?, amount),
        leg(byte + 2, "source", source, tx.next_seq(source)?, amount),
    ];
    let stored = settlement(tx, byte, on, legs)?;
    tx.insert_settlement(&stored)?;
    Ok(stored)
}

fn reversal(
    tx: &mut SqliteBusinessTx<'_>,
    byte: u8,
    of: &StoredSettlement,
    on: &str,
) -> Result<StoredReversal> {
    let stored = StoredReversal {
        id: id(byte),
        settlement: of.id,
        cause: "reversal".into(),
        reason: "synthetic".into(),
        effective_on: day(on),
        created_at: now(),
        audit_seq: audit(tx)?,
    };
    tx.insert_reversal(&stored)?;
    Ok(stored)
}

/// The invoice `0x10` and the payment `0x20`, both of the first client.
fn owners(dataset: &Dataset) -> (InvoiceId, PaymentId) {
    dataset.write(|tx| {
        let invoice = issue(tx, 0x10, 0x11, CLIENT, "2027-03-05")?;
        cash(tx, payment_ref(0x20), CLIENT, "2027-03-06", now())?;
        Ok((invoice, PaymentId(id(0x20))))
    })
}

// ---------------------------------------------------------------------------
// Ledger

#[test]
fn next_seq_counts_on_each_record_that_keeps_a_ledger() {
    let dataset = Dataset::new();
    let (invoice, payment) = owners(&dataset);

    dataset.write(|tx| {
        let note = issue_credit(tx, 0x30, 0x31, invoice, "2027-03-07")?;
        cash(tx, refund_ref(0x32), CLIENT, "2027-03-08", now())?;
        for owner in [
            LedgerRef::Invoice(invoice),
            LedgerRef::CreditNote(note),
            LedgerRef::Payment(payment),
            LedgerRef::Refund(RefundId(id(0x32))),
        ] {
            assert_eq!(tx.next_seq(owner)?, 1, "{owner:?}");
            assert_eq!(tx.next_seq(owner)?, 2, "{owner:?}");
        }
        let missing = tx.next_seq(LedgerRef::Invoice(InvoiceId(id(0xee))));
        assert_eq!(missing, Err(BackendError::NotFound));
        Ok(())
    });
}

#[test]
fn a_position_taken_on_a_ledger_is_refused_and_leaves_no_row() {
    let dataset = Dataset::new();
    let (invoice, payment) = owners(&dataset);
    dataset.write(|tx| allocate(tx, 0x40, "2027-03-10", invoice, payment, 33));

    let refused = dataset.store.write(|tx| {
        let taken = vec![
            leg(0x51, "target", LedgerRef::Invoice(invoice), 2, 10),
            leg(0x52, "source", LedgerRef::Payment(payment), 1, 10),
        ];
        let stored = settlement(tx, 0x50, "2027-03-11", taken)?;
        let outcome = tx.insert_settlement(&stored);
        // The failed statement is kept out even if the caller goes on.
        assert!(tx.settlement(stored.id)?.is_none());
        outcome
    });

    assert_eq!(refused, Err(BackendError::Storage));
    assert_eq!(dataset.count("fin_settlement"), 1);
    assert_eq!(dataset.count("fin_settlement_leg"), 2);
}

#[test]
fn a_ledger_lists_its_legs_in_position_order_with_reversal_and_adjustments() {
    let dataset = Dataset::new();
    let (invoice, payment) = owners(&dataset);
    let owner = LedgerRef::Invoice(invoice);

    let (first, second, third, undone, adjustments) = dataset.write(|tx| {
        let first = allocate(tx, 0x40, "2027-03-10", invoice, payment, 33)?;
        let second = allocate(tx, 0x50, "2027-03-11", invoice, payment, 33)?;
        let third = allocate(tx, 0x60, "2027-03-12", invoice, payment, 34)?;
        let undone = reversal(tx, 0x70, &second, "2027-03-13")?;
        let adjustment = |byte, leg, delta| StoredShareAdjustment {
            id: id(byte),
            leg,
            reversal: undone.id,
            base_delta_minor: delta,
            difference_delta_minor: Some(-delta),
            effective_on: day("2027-03-13"),
            created_at: now(),
            audit_seq: undone.audit_seq,
        };
        let adjustments = vec![
            adjustment(0x71, second.legs[0].id, -31),
            adjustment(0x72, third.legs[0].id, 1),
        ];
        tx.insert_share_adjustments(&adjustments)?;
        Ok((first, second, third, undone, adjustments))
    });

    let ledger = dataset.read(|tx| tx.ledger(owner)).unwrap();
    assert_eq!(ledger.owner, owner);
    assert_eq!(
        (ledger.currency.as_str(), ledger.base_currency.as_str()),
        ("EUR", "EUR")
    );
    assert_eq!(
        (ledger.total_minor, ledger.base_total_minor),
        (100, Some(92))
    );
    let legs: Vec<_> = ledger.legs.iter().map(|entry| entry.leg.clone()).collect();
    let expected = [&first, &second, &third].map(|stored| stored.legs[0].clone());
    assert_eq!(legs, expected);
    assert_eq!(ledger.legs[0].settlement, first.id);
    assert_eq!(ledger.legs[0].kind, "payment_allocation");
    assert_eq!(ledger.legs[2].effective_on, day("2027-03-12"));
    assert_eq!(ledger.legs[0].reversal, None);
    assert_eq!(ledger.legs[1].reversal, Some(undone));
    assert!(ledger.legs[0].adjustments.is_empty());
    assert_eq!(ledger.legs[1].adjustments, adjustments[..1]);
    assert_eq!(ledger.legs[2].adjustments, adjustments[1..]);

    let source = dataset
        .read(|tx| tx.ledger(LedgerRef::Payment(payment)))
        .unwrap();
    assert_eq!((source.currency.as_str(), source.total_minor), ("USD", 100));
    assert_eq!(source.legs.len(), 3);
    assert_eq!(dataset.read(|tx| tx.settlement(third.id)), Some(third));
}

#[test]
fn a_draft_or_an_unknown_record_has_no_ledger() {
    let dataset = Dataset::new();
    dataset.write(|tx| draft(tx, 0x10, CLIENT));

    for owner in [
        LedgerRef::Invoice(InvoiceId(id(0x10))),
        LedgerRef::Payment(PaymentId(id(0x99))),
    ] {
        assert_eq!(dataset.read(|tx| tx.ledger(owner)), None, "{owner:?}");
    }
}

// ---------------------------------------------------------------------------
// Cash

#[test]
fn cash_movements_read_back_with_fee_reversal_and_revision() {
    let dataset = Dataset::new();
    let (payment, refund) = dataset.write(|tx| {
        let payment = cash(tx, payment_ref(0x20), CLIENT, "2027-03-06", now())?;
        let refund = cash(tx, refund_ref(0x21), CLIENT, "2027-03-07", now())?;
        Ok((payment, refund))
    });
    let fee = StoredFee {
        id: id(0x22),
        movement: payment.movement,
        currency: "EUR".into(),
        scale: 2,
        amount_minor: 5,
        base_currency: "EUR".into(),
        base_minor: 5,
        fx_snapshot: None,
        fee_on: day("2027-03-06"),
        created_at: now(),
    };
    let undone = dataset.write(|tx| {
        tx.insert_fee(&fee)?;
        let undone = StoredCashReversal {
            id: id(0x23),
            movement: refund.movement,
            reason: "synthetic".into(),
            effective_on: day("2027-03-09"),
            created_at: now(),
            audit_seq: audit(tx)?,
        };
        tx.insert_cash_reversal(&undone)?;
        assert!(tx.bump_cash(payment.movement, 0)?);
        assert!(!tx.bump_cash(payment.movement, 0)?);
        Ok(undone)
    });

    dataset.read(|tx| {
        let bumped = StoredCash {
            revision: 1,
            ..payment.clone()
        };
        assert_eq!(tx.payment(PaymentId(id(0x20)))?, Some(bumped));
        assert_eq!(tx.refund(RefundId(id(0x21)))?, Some(refund.clone()));
        assert_eq!(tx.payment(PaymentId(id(0x21)))?, None);
        assert_eq!(tx.fee_of(payment.movement)?, Some(fee.clone()));
        assert_eq!(tx.fee_of(refund.movement)?, None);
        assert_eq!(tx.cash_reversal_of(refund.movement)?, Some(undone.clone()));
        assert_eq!(tx.cash_reversal_of(payment.movement)?, None);
        Ok(())
    });
}

#[test]
fn cash_is_paged_by_creation_and_filtered_by_client() {
    let dataset = Dataset::new();
    dataset.write(|tx| {
        cash(tx, payment_ref(0x22), CLIENT, "2027-03-01", later(2))?;
        cash(tx, payment_ref(0x21), OTHER_CLIENT, "2027-03-02", later(1))?;
        cash(tx, payment_ref(0x20), CLIENT, "2027-03-03", later(1))?;
        cash(tx, refund_ref(0x30), CLIENT, "2027-03-04", later(1))
    });
    let page = |kind, filter: CashQuery, after: Option<Keyset>, limit| {
        dataset
            .read(|tx| tx.list_cash(kind, &filter, after.as_ref(), limit))
            .into_iter()
            .map(|stored| stored.movement)
            .collect::<Vec<_>>()
    };

    let all = CashQuery::default();
    assert_eq!(
        page(CashKind::Payment, all.clone(), None, 2),
        [payment_ref(0x20), payment_ref(0x21)]
    );
    let after = Keyset {
        key: later(1).to_rfc3339(),
        id: id(0x21),
    };
    assert_eq!(
        page(CashKind::Payment, all.clone(), Some(after), 2),
        [payment_ref(0x22)]
    );
    let theirs = CashQuery {
        client: Some(client(OTHER_CLIENT)),
    };
    assert_eq!(
        page(CashKind::Payment, theirs, None, 10),
        [payment_ref(0x21)]
    );
    assert_eq!(page(CashKind::Refund, all, None, 10), [refund_ref(0x30)]);
}

// ---------------------------------------------------------------------------
// Reports

fn documents(found: Vec<StoredDocument>) -> Vec<RecordId> {
    found
        .into_iter()
        .map(|document| match document {
            StoredDocument::Invoice(invoice) => invoice.id.0,
            StoredDocument::CreditNote(note) => note.id.0,
        })
        .collect()
}

#[test]
fn report_documents_are_the_posted_ones_of_the_period_and_the_open_ones_at_a_date() {
    let dataset = Dataset::new();
    dataset.write(|tx| {
        let march = issue(tx, 0x10, 0x11, CLIENT, "2027-03-05")?;
        issue(tx, 0x12, 0x13, OTHER_CLIENT, "2027-03-20")?;
        let voided = issue(tx, 0x14, 0x15, CLIENT, "2027-03-10")?;
        assert!(tx.mark_void(&VoidStamp {
            invoice: voided,
            void: StoredVoid {
                voided_on: day("2027-04-02"),
                voided_at: now(),
                reason: "synthetic".into(),
            },
        })?);
        issue_credit(tx, 0x30, 0x31, march, "2027-04-01")?;
        draft(tx, 0x16, CLIENT)
    });
    let (march, other, voided, note) = (id(0x10), id(0x12), id(0x14), id(0x30));
    let within = |from: &str, to: &str, owner: Option<ClientId>| {
        documents(dataset.read(|tx| tx.documents_in(day(from), day(to), owner)))
    };
    let open = |as_of: &str, owner: Option<ClientId>| {
        documents(dataset.read(|tx| tx.open_documents(day(as_of), owner)))
    };

    assert_eq!(within("2027-03-05", "2027-03-10", None), [march, voided]);
    assert_eq!(
        within("2027-03-01", "2027-04-30", None),
        [march, voided, other, note]
    );
    assert_eq!(
        within("2027-03-01", "2027-04-30", Some(client(OTHER_CLIENT))),
        [other]
    );
    assert_eq!(open("2027-03-31", None), [march, voided, other]);
    assert_eq!(open("2027-04-02", None), [march, other, note]);
    assert_eq!(open("2027-04-02", Some(client(CLIENT))), [march, note]);
}

#[test]
fn report_movements_are_those_with_a_date_a_fee_or_a_reversal_in_the_period() {
    let dataset = Dataset::new();
    dataset.write(|tx| {
        cash(tx, payment_ref(0x20), CLIENT, "2027-03-05", later(1))?;
        cash(tx, payment_ref(0x21), CLIENT, "2027-01-05", later(2))?;
        cash(tx, refund_ref(0x22), CLIENT, "2027-01-06", later(3))?;
        cash(tx, payment_ref(0x23), OTHER_CLIENT, "2027-03-07", later(4))?;
        cash(tx, payment_ref(0x24), CLIENT, "2027-01-07", later(5))?;
        tx.insert_fee(&StoredFee {
            id: id(0x25),
            movement: payment_ref(0x21),
            currency: "EUR".into(),
            scale: 2,
            amount_minor: 5,
            base_currency: "EUR".into(),
            base_minor: 5,
            fx_snapshot: None,
            fee_on: day("2027-03-08"),
            created_at: now(),
        })?;
        let undone = StoredCashReversal {
            id: id(0x26),
            movement: refund_ref(0x22),
            reason: "synthetic".into(),
            effective_on: day("2027-03-09"),
            created_at: now(),
            audit_seq: audit(tx)?,
        };
        tx.insert_cash_reversal(&undone)
    });
    let within = |owner: Option<ClientId>| {
        dataset
            .read(|tx| tx.movements_in(day("2027-03-01"), day("2027-03-31"), owner))
            .into_iter()
            .map(|stored| stored.movement)
            .collect::<Vec<_>>()
    };

    assert_eq!(
        within(Some(client(CLIENT))),
        [payment_ref(0x20), payment_ref(0x21), refund_ref(0x22)]
    );
    assert_eq!(within(None).len(), 4);
}

#[test]
fn report_settlement_rows_carry_their_own_effective_date() {
    let dataset = Dataset::new();
    let (invoice, payment) = owners(&dataset);
    let (february, march, undone, adjustment) = dataset.write(|tx| {
        let february = allocate(tx, 0x40, "2027-02-10", invoice, payment, 33)?;
        let march = allocate(tx, 0x50, "2027-03-11", invoice, payment, 33)?;
        let undone = reversal(tx, 0x70, &february, "2027-03-13")?;
        let adjustment = StoredShareAdjustment {
            id: id(0x71),
            leg: march.legs[0].id,
            reversal: undone.id,
            base_delta_minor: 1,
            difference_delta_minor: None,
            effective_on: day("2027-03-14"),
            created_at: now(),
            audit_seq: undone.audit_seq,
        };
        tx.insert_share_adjustments(std::slice::from_ref(&adjustment))?;
        Ok((february, march, undone, adjustment))
    });
    let within = |from: &str, to: &str, owner: Option<ClientId>| {
        dataset.read(|tx| tx.settlement_rows_in(day(from), day(to), owner))
    };

    assert_eq!(
        within("2027-02-01", "2027-02-28", None),
        [StoredSettlementRow::Posting(february.clone())]
    );
    assert_eq!(
        within("2027-03-01", "2027-03-31", Some(client(CLIENT))),
        [
            StoredSettlementRow::Posting(march.clone()),
            StoredSettlementRow::Reversal {
                reversal: undone,
                of: february,
            },
            StoredSettlementRow::Adjustment {
                adjustment,
                of: march,
            },
        ]
    );
    assert!(within("2027-03-01", "2027-03-31", Some(client(OTHER_CLIENT))).is_empty());
}

/// Two reversals of one operation each change the later settlement: they differ
/// only by reversal, and paging one position at a time loses neither.
#[test]
fn difference_positions_are_paged_in_order_with_their_rows() {
    let dataset = Dataset::new();
    let (invoice, payment) = owners(&dataset);
    let (first, second, later_one, reversals) = dataset.write(|tx| {
        let first = allocate(tx, 0x40, "2027-03-10", invoice, payment, 20)?;
        let second = allocate(tx, 0x50, "2027-03-11", invoice, payment, 20)?;
        let later_one = allocate(tx, 0x60, "2027-03-12", invoice, payment, 20)?;
        let audit_seq = audit(tx)?;
        let mut reversals = Vec::new();
        for (byte, of) in [(0x70, &first), (0x72, &second)] {
            let reversal = StoredReversal {
                id: id(byte),
                settlement: of.id,
                cause: "reversal".into(),
                reason: "synthetic".into(),
                effective_on: day("2027-03-13"),
                created_at: now(),
                audit_seq,
            };
            tx.insert_reversal(&reversal)?;
            let adjustment = StoredShareAdjustment {
                id: id(byte + 1),
                leg: later_one.legs[0].id,
                reversal: reversal.id,
                base_delta_minor: 1,
                difference_delta_minor: Some(1),
                effective_on: day("2027-03-13"),
                created_at: now(),
                audit_seq,
            };
            tx.insert_share_adjustments(std::slice::from_ref(&adjustment))?;
            reversals.push((reversal, adjustment));
        }
        Ok((first, second, later_one, reversals))
    });
    let next = |after: Option<&DifferencePosition>, owner: Option<ClientId>| {
        let (from, to) = (day("2027-03-01"), day("2027-03-31"));
        dataset.read(|tx| tx.difference_positions("realized_fx", from, to, owner, after, 1))
    };

    let mut found: Vec<DifferencePosition> = Vec::new();
    while let Some(at) = next(found.last(), None).pop() {
        found.push(at);
    }

    let places: Vec<_> = found
        .iter()
        .map(|at| (at.settlement, at.reversal))
        .collect();
    assert_eq!(
        places,
        [
            (first.id, None),
            (second.id, None),
            (later_one.id, None),
            (later_one.id, Some(reversals[0].0.id)),
            (later_one.id, Some(reversals[1].0.id)),
        ]
    );
    assert_eq!(next(None, Some(client(OTHER_CLIENT))), []);
    let (reversal, adjustment) = reversals[1].clone();
    assert_eq!(
        dataset.read(|tx| tx.difference_rows(&found[4])),
        [
            StoredSettlementRow::Reversal {
                reversal,
                of: second
            },
            StoredSettlementRow::Adjustment {
                adjustment,
                of: later_one
            },
        ]
    );
}

// ---------------------------------------------------------------------------
// Batches

fn item(run: BatchId, position: u32) -> StoredBatchItem {
    StoredBatchItem {
        run,
        position,
        status: "pending".into(),
        request: "{}".into(),
        result_ids: None,
        outcome_code: None,
        finished_at: None,
    }
}

#[test]
fn pending_items_leave_out_those_already_marked_and_a_run_finishes_once() {
    let dataset = Dataset::new();
    let run = BatchId(id(0x80));
    let stored = dataset.write(|tx| {
        let stored = StoredBatchRun {
            id: run,
            code: tx.allocate_code(CodeSeries::Batch, now(), AuditActor::Cli)?,
            kind: "payments".into(),
            actor: AuditActor::Cli,
            status: "running".into(),
            item_count: 3,
            plan_token: "a".repeat(64),
            created_at: now(),
            finished_at: None,
            revision: 0,
        };
        tx.insert_run(&stored)?;
        tx.insert_items(&[item(run, 2), item(run, 1), item(run, 3)])?;
        Ok(stored)
    });
    let applied = StoredBatchItem {
        status: "applied".into(),
        result_ids: Some(vec![id(0x81), id(0x82)]),
        finished_at: Some(later(1)),
        ..item(run, 1)
    };
    let failed = StoredBatchItem {
        status: "failed".into(),
        outcome_code: Some("CONFLICT".into()),
        finished_at: Some(later(2)),
        ..item(run, 3)
    };

    dataset.write(|tx| {
        tx.mark_item(&applied)?;
        tx.mark_item(&failed)
    });

    assert_eq!(dataset.read(|tx| tx.pending_items(run)), [item(run, 2)]);
    let again = dataset.store.write(|tx| tx.mark_item(&applied));
    assert_eq!(again, Err(BackendError::Conflict));

    dataset.write(|tx| tx.finish_run(run, later(3)));
    let found = dataset.read(|tx| tx.run(run)).unwrap();
    let finished = StoredBatchRun {
        status: "finished".into(),
        finished_at: Some(later(3)),
        revision: 1,
        ..stored
    };
    assert_eq!(found.run, finished);
    assert_eq!(found.items, [applied, item(run, 2), failed]);
    let twice = dataset.store.write(|tx| tx.finish_run(run, later(4)));
    assert_eq!(twice, Err(BackendError::Conflict));
    assert_eq!(dataset.read(|tx| tx.run(BatchId(id(0x99)))), None);
}

// ---------------------------------------------------------------------------
// Legacy evidence

#[test]
fn a_job_on_two_legacy_invoices_is_reported_once_with_both() {
    let dataset = Dataset::new();
    let before = dataset.legacy_dump();
    let both = vec![legacy_invoice(1), legacy_invoice(2)];

    dataset.read(|tx| {
        assert_eq!(tx.legacy_billing(job(1))?, both);
        assert_eq!(tx.legacy_billing(job(2))?, [legacy_invoice(2)]);
        assert!(tx.legacy_billing(job(5))?.is_empty());
        assert_eq!(
            tx.duplicate_billed_jobs(None, 10)?,
            [(job(1), both.clone())]
        );
        assert!(tx.duplicate_billed_jobs(Some(job(1)), 10)?.is_empty());
        assert!(tx.duplicate_billed_jobs(None, 0)?.is_empty());
        Ok(())
    });

    assert_eq!(dataset.legacy_dump(), before);
}

#[test]
fn legacy_records_read_as_stored_and_stay_unchanged() {
    let dataset = Dataset::new();
    let before = dataset.legacy_dump();

    // New postings next to the legacy rows leave them alone.
    let (invoice, payment) = owners(&dataset);
    dataset.write(|tx| allocate(tx, 0x40, "2027-03-10", invoice, payment, 33));

    dataset.read(|tx| {
        let paid = tx.legacy_invoice(legacy_invoice(1))?.unwrap();
        assert_eq!(
            (paid.code.as_str(), paid.status.as_str()),
            ("IV-000001", "paid")
        );
        assert_eq!((paid.total_minor, paid.base_total_minor), (12000, 12000));
        assert_eq!(
            (paid.issue_on, paid.fx_rate, paid.revision),
            (day("2027-02-02"), None, 1)
        );
        let lines = tx.legacy_lines(legacy_invoice(1))?;
        assert_eq!(lines.len(), 2);
        assert_eq!((lines[0].position, lines[0].job), (1, Some(job(1))));
        assert_eq!((lines[1].job, lines[1].amount_minor), (None, 2000));
        let applied = tx.legacy_allocations(LegacyOwner::Invoice(legacy_invoice(1)))?;
        assert_eq!(applied.len(), 1);
        assert_eq!(applied[0].payment, legacy_payment(1));
        let from_payment = tx.legacy_allocations(LegacyOwner::Payment(legacy_payment(1)))?;
        assert_eq!(from_payment, applied);
        let money = tx.legacy_payment(legacy_payment(1))?.unwrap();
        assert_eq!((money.amount_minor, money.fee_minor), (12000, Some(150)));
        assert_eq!(money.fee_kind.as_deref(), Some("bank"));
        assert_eq!(tx.legacy_invoice(legacy_invoice(9))?, None);
        assert_eq!(tx.legacy_payment(legacy_payment(9))?, None);
        Ok(())
    });

    assert_eq!(dataset.legacy_dump(), before);
}

#[test]
fn legacy_lists_are_paged_and_filtered_by_client() {
    let dataset = Dataset::new();
    let after = Keyset {
        key: "2027-02-01T09:00:00.000Z".into(),
        id: legacy_invoice(1).0,
    };

    dataset.read(|tx| {
        let ids = |found: Vec<_>| -> Vec<LegacyInvoiceId> {
            found
                .into_iter()
                .map(|invoice: wl_application::StoredLegacyInvoice| invoice.id)
                .collect()
        };
        assert_eq!(
            ids(tx.list_legacy_invoices(None, Some(&after), 1)?),
            [legacy_invoice(2)]
        );
        let theirs = tx.list_legacy_invoices(Some(client(OTHER_CLIENT)), None, 10)?;
        assert_eq!(ids(theirs), [legacy_invoice(3)]);
        let payments = tx.list_legacy_payments(Some(client(OTHER_CLIENT)), None, 10)?;
        let payments: Vec<_> = payments.iter().map(|payment| payment.id).collect();
        assert_eq!(payments, [legacy_payment(2), legacy_payment(3)]);
        Ok(())
    });
}
