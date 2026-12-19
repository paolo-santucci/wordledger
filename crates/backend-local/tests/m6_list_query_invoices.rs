//! The invoice list under typed sort, search, date range and keyset paging,
//! through the backend the graphical interface uses (FR-23, FR-24, FR-26,
//! FR-27, FR-31). Every expectation is derived here from the seeded vector,
//! never from the list under test.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use profile::{isolated, issuing};
use wl_backend_api::{
    BackendError, CancelToken, CivilDate, CivilDateTime, ClientId, CrmBackend, Cursor, DateRange,
    Direction, DocumentStatus, Execution, FinanceBackend, InvoiceDateField, InvoiceId,
    InvoiceQuery, InvoiceSortKey, IssueInvoice, ItemPricing, JobQuery, NewClient, NewInvoiceDraft,
    NewJob, Outcome, PageRequest, PartyKind, PricingMode, RateChoice, SearchText, SortSpec,
    WorkBackend,
};
use wl_backend_local::GuiBackend;

/// Totals in cents, chosen so that their text order differs from their
/// numeric order ("9.50" sorts after "10.00" as text).
const TOTALS: [(&str, u32); 6] = [
    ("9.50", 950),
    ("10.00", 1_000),
    ("100.00", 10_000),
    ("99.99", 9_999),
    ("2.05", 205),
    ("1000.00", 100_000),
];
const INVOICES: usize = 150;

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn client(gui: &GuiBackend, name: &str) -> ClientId {
    let request = NewClient {
        kind: PartyKind::Client,
        name: name.into(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: Some(wl_backend_api::Locale::En),
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    };
    gui.create_client(&request, None).unwrap().id
}

/// One issued invoice of one completed job priced flat at `rate`.
fn issued(
    gui: &GuiBackend,
    owner: ClientId,
    rate: &str,
    issue_on: &str,
    due_on: &str,
) -> InvoiceId {
    let job = NewJob {
        client: owner,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some("EUR".into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(rate.into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    let completed = CivilDateTime::parse("2025-12-15T09:00").unwrap();
    gui.complete_job(job.id, job.revision, completed).unwrap();
    let draft = NewInvoiceDraft {
        client: owner,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        issue_on: day(issue_on),
        due_on: Some(day(due_on)),
        rate: None,
        document: issuing::options(),
    };
    let cancel = CancelToken::default();
    let issue = |execution| {
        gui.issue_invoice(draft.id, draft.revision, &request, None, execution, &cancel)
            .unwrap()
    };
    let Outcome::Planned(plan) = issue(Execution::DryRun) else {
        panic!("no plan");
    };
    let Outcome::Applied(done) = issue(Execution::Confirm(plan.token)) else {
        panic!("not applied");
    };
    done.id
}

fn page(limit: u16, cursor: Option<Cursor>) -> PageRequest {
    PageRequest {
        limit: Some(limit),
        cursor,
    }
}

fn sorted_by(key: InvoiceSortKey, direction: Direction) -> InvoiceQuery {
    InvoiceQuery {
        sort: SortSpec {
            group: None,
            key,
            direction,
        },
        ..InvoiceQuery::default()
    }
}

/// What walking every page of a query returned.
struct Walk {
    ids: Vec<InvoiceId>,
    sizes: Vec<usize>,
    totals: Vec<Option<u64>>,
}

fn walk(gui: &GuiBackend, query: &InvoiceQuery, limit: u16) -> Walk {
    let mut walked = Walk {
        ids: Vec::new(),
        sizes: Vec::new(),
        totals: Vec::new(),
    };
    let mut cursor = None;
    loop {
        let found = gui.list_invoices(query, &page(limit, cursor)).unwrap();
        walked
            .ids
            .extend(found.rows.iter().map(|row| InvoiceId(row.id.id)));
        walked.sizes.push(found.rows.len());
        walked.totals.push(found.total);
        match found.next {
            Some(next) => cursor = Some(next),
            None => return walked,
        }
    }
}

/// Compares two id lists and names the first difference, not both lists.
fn assert_same_ids(actual: &[InvoiceId], expected: &[InvoiceId]) {
    let first = actual.iter().zip(expected).position(|(a, b)| a != b);
    assert_eq!(
        (actual.len(), first),
        (expected.len(), None),
        "lengths and the index of the first difference"
    );
}

/// The ids ordered by key. `rows` are in creation order and the sort is stable,
/// which is how a tie breaks: the invoice created first comes first.
fn oracle<K: Ord>(rows: &[(InvoiceId, K)]) -> Vec<InvoiceId> {
    let mut sorted: Vec<_> = rows.iter().collect();
    sorted.sort_by(|a, b| a.1.cmp(&b.1));
    sorted.into_iter().map(|row| row.0).collect()
}

struct Seeded {
    id: InvoiceId,
    cents: u32,
    due_day: u32,
    aster: bool,
}

fn seed(gui: &GuiBackend) -> Vec<Seeded> {
    let owners = [client(gui, "Aster Studio"), client(gui, "Borealis")];
    (0..INVOICES)
        .map(|index| {
            let (rate, cents) = TOTALS[index % TOTALS.len()];
            let due_day = 1 + u32::try_from(index % 28).unwrap();
            let aster = index % 3 == 0;
            let due_on = format!("2026-03-{due_day:02}");
            let id = issued(
                gui,
                owners[usize::from(!aster)],
                rate,
                "2026-02-01",
                &due_on,
            );
            Seeded {
                id,
                cents,
                due_day,
                aster,
            }
        })
        .collect()
}

#[test]
fn fr_ux_02_invoice_sort() {
    isolated("fr_ux_02_invoice_sort", |profile| {
        let gui = &profile.gui;
        let seeded = seed(gui);

        // Total, largest first, by the value of the decimal and not by its
        // text; equal totals keep the creation order.
        let by_total = sorted_by(InvoiceSortKey::Total, Direction::Desc);
        let expected = oracle(
            &seeded
                .iter()
                .map(|row| (row.id, std::cmp::Reverse(row.cents)))
                .collect::<Vec<_>>(),
        );
        let walked = walk(gui, &by_total, 40);
        assert_same_ids(&walked.ids, &expected);
        assert_eq!(walked.sizes, [40, 40, 40, 30]);
        assert_eq!(walked.totals, [Some(150); 4]);
        let ascending = oracle(
            &seeded
                .iter()
                .map(|row| (row.id, row.cents))
                .collect::<Vec<_>>(),
        );
        let by_total_up = sorted_by(InvoiceSortKey::Total, Direction::Asc);
        assert_same_ids(&walk(gui, &by_total_up, 64).ids, &ascending);

        // The due date, both bounds included.
        let range = |from: &str, to: &str| InvoiceQuery {
            date: Some(DateRange {
                field: InvoiceDateField::DueOn,
                from: Some(day(from)),
                to: Some(day(to)),
            }),
            sort: SortSpec {
                group: None,
                key: InvoiceSortKey::DueOn,
                direction: Direction::Asc,
            },
            ..InvoiceQuery::default()
        };
        let inside = |row: &&Seeded| (10..=12).contains(&row.due_day);
        let expected = oracle(
            &seeded
                .iter()
                .filter(inside)
                .map(|row| (row.id, row.due_day))
                .collect::<Vec<_>>(),
        );
        let walked = walk(gui, &range("2026-03-10", "2026-03-12"), 7);
        assert_same_ids(&walked.ids, &expected);
        let count = u64::try_from(expected.len()).unwrap();
        assert!(count > 10, "the range is not trivial");
        assert!(walked.totals.iter().all(|total| *total == Some(count)));
        let one_day = walk(gui, &range("2026-03-28", "2026-03-28"), 100);
        let last_day = seeded.iter().filter(|row| row.due_day == 28).count();
        assert_eq!(one_day.ids.len(), last_day);

        // The text search and the status filter count the same predicate.
        let query = InvoiceQuery {
            search: Some(SearchText::new("aster").unwrap()),
            ..by_total.clone()
        };
        let asters = seeded.iter().filter(|row| row.aster).count();
        let found = gui.list_invoices(&query, &page(10, None)).unwrap();
        assert_eq!((found.rows.len(), found.total), (10, Some(asters as u64)));
        let none = InvoiceQuery {
            search: Some(SearchText::new("%").unwrap()),
            ..InvoiceQuery::default()
        };
        assert_eq!(
            gui.list_invoices(&none, &PageRequest::default())
                .unwrap()
                .total,
            Some(0)
        );
        let drafts = InvoiceQuery {
            status: Some(DocumentStatus::Draft),
            ..InvoiceQuery::default()
        };
        let none = gui.list_invoices(&drafts, &PageRequest::default()).unwrap();
        assert_eq!((none.rows.len(), none.total), (0, Some(0)));

        // Every key in both directions pages to the unpaged order.
        for key in [
            InvoiceSortKey::Number,
            InvoiceSortKey::IssueOn,
            InvoiceSortKey::DueOn,
            InvoiceSortKey::Client,
            InvoiceSortKey::Total,
            InvoiceSortKey::Status,
        ] {
            for direction in [Direction::Asc, Direction::Desc] {
                let query = sorted_by(key, direction);
                let unpaged = walk(gui, &query, 200).ids;
                let mut distinct = unpaged.clone();
                distinct.sort_by_key(|id| id.0.to_string());
                distinct.dedup();
                assert_eq!(distinct.len(), INVOICES, "{key:?} {direction:?}");
                assert_same_ids(&walk(gui, &query, 13).ids, &unpaged);
            }
        }

        // A cursor is bound to its operation and to its query.
        let jobs = gui.list_jobs(&JobQuery::default(), &page(1, None)).unwrap();
        let from_jobs = jobs.next.expect("more than one job");
        assert_eq!(
            gui.list_invoices(&by_total, &page(40, Some(from_jobs)))
                .unwrap_err(),
            BackendError::CursorMismatch
        );
        let first = gui.list_invoices(&by_total, &page(40, None)).unwrap();
        assert_eq!(
            gui.list_invoices(&by_total_up, &page(40, first.next))
                .unwrap_err(),
            BackendError::CursorMismatch
        );
    });
}
