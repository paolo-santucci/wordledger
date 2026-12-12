//! The in-memory backend behind the `mock` feature (FR-26, EC-32).
#![cfg(feature = "mock")]

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

fn new_client(name: &str) -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: name.to_owned(),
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
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

fn flat(total: &str) -> ItemPricing {
    ItemPricing {
        mode: PricingMode::Flat,
        unit: None,
        quantity: None,
        conversion: None,
        rate: RateChoice::Manual(total.to_owned()),
    }
}

fn new_job(client: ClientId, name: &str) -> NewJob {
    NewJob {
        client,
        project: None,
        contact: None,
        name: name.to_owned(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: flat("12.50"),
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    }
}

fn unknown_id() -> RecordId {
    RecordId::from_bytes([0xff; 16])
}

fn key(text: &str) -> IdempotencyKey {
    IdempotencyKey(text.to_owned())
}

fn page(limit: Option<u16>, cursor: Option<Cursor>) -> PageRequest {
    PageRequest { limit, cursor }
}

fn bad_cursor() -> BackendError {
    BackendError::InvalidRequest(RequestProblem::Cursor)
}

fn with_clients(count: usize) -> MockBackend {
    let backend = MockBackend::new();
    for index in 0..count {
        backend
            .create_client(&new_client(&format!("Client {index}")), None)
            .unwrap();
    }
    backend
}

#[test]
fn clients_page_in_a_stable_order_without_gaps() {
    let backend = with_clients(250);
    let query = ClientQuery::default();
    let mut sizes = Vec::new();
    let mut names = Vec::new();
    let mut cursor = None;
    loop {
        let found = backend.list_clients(&query, &page(None, cursor)).unwrap();
        sizes.push(found.rows.len());
        names.extend(found.rows.into_iter().map(|row| row.name));
        cursor = found.next;
        if cursor.is_none() {
            break;
        }
    }
    let expected: Vec<_> = (0..250).map(|index| format!("Client {index}")).collect();
    assert_eq!(sizes, [100, 100, 50]);
    assert_eq!(names, expected);
}

#[test]
fn paging_refuses_bad_limits_and_foreign_cursors() {
    let backend = with_clients(2);
    let query = ClientQuery::default();
    for limit in [0, 501] {
        assert_eq!(
            backend.list_clients(&query, &page(Some(limit), None)),
            Err(BackendError::InvalidRequest(RequestProblem::PageSize))
        );
    }
    let cursor = backend
        .list_clients(&query, &page(Some(1), None))
        .unwrap()
        .next
        .unwrap();
    assert_eq!(
        backend.list_jobs(&JobQuery::default(), &page(None, Some(cursor.clone()))),
        Err(bad_cursor())
    );
    for tampered in [format!("{}0", cursor.0), "client-\u{e8}".to_owned()] {
        assert_eq!(
            backend.list_clients(&query, &page(None, Some(Cursor(tampered)))),
            Err(bad_cursor())
        );
    }
}

#[test]
fn client_filters_apply() {
    let backend = with_clients(3);
    let search = ClientQuery {
        search: Some("CLIENT 1".to_owned()),
        ..ClientQuery::default()
    };
    let prospects = ClientQuery {
        kind: Some(PartyKind::Prospect),
        ..ClientQuery::default()
    };
    let found = backend.list_clients(&search, &page(None, None)).unwrap();
    assert_eq!(found.rows.len(), 1);
    let none = backend.list_clients(&prospects, &page(None, None)).unwrap();
    assert_eq!((none.rows.len(), none.next), (0, None));
}

#[test]
fn unknown_ids_are_not_found() {
    let backend = MockBackend::new();
    let client = ClientId(unknown_id());
    assert_eq!(backend.client(client), Err(BackendError::NotFound));
    assert_eq!(
        backend.update_client(client, 0, &ClientPatch::default()),
        Err(BackendError::NotFound)
    );
    assert_eq!(
        backend.job(JobId(unknown_id())),
        Err(BackendError::NotFound)
    );
    assert_eq!(
        backend.create_job(&new_job(client, "Orphan"), None),
        Err(BackendError::NotFound)
    );
}

#[test]
fn client_updates_require_the_current_revision() {
    let backend = MockBackend::new();
    let created = backend.create_client(&new_client("Acme"), None).unwrap();
    let patch = ClientPatch {
        company: Patch::Set("Acme SpA".to_owned()),
        ..ClientPatch::default()
    };
    let updated = backend
        .update_client(created.id, created.revision, &patch)
        .unwrap();
    assert_eq!(updated.company.as_deref(), Some("Acme SpA"));
    assert_eq!(updated.name, "Acme");
    assert!(updated.revision > created.revision);
    assert_eq!(
        backend.update_client(created.id, created.revision, &patch),
        Err(BackendError::Conflict)
    );
    assert_eq!(backend.client(created.id), Ok(updated));
}

#[test]
fn a_key_replays_the_current_record_and_refuses_another_payload() {
    let backend = MockBackend::new();
    let request = new_client("Acme");
    let first = backend.create_client(&request, Some(&key("k1"))).unwrap();
    let rename = ClientPatch {
        name: Some("Renamed".to_owned()),
        ..ClientPatch::default()
    };
    let renamed = backend
        .update_client(first.id, first.revision, &rename)
        .unwrap();
    assert_eq!(
        backend.create_client(&request, Some(&key("k1"))),
        Ok(renamed)
    );
    assert_eq!(
        backend.create_client(&new_client("Other"), Some(&key("k1"))),
        Err(BackendError::IdempotencyMismatch)
    );
    assert_eq!(
        backend.create_client(&request, Some(&key("not valid"))),
        Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
    );
    let all = backend.list_clients(&ClientQuery::default(), &page(None, None));
    assert_eq!(all.unwrap().rows.len(), 1);
}

#[test]
fn jobs_are_created_listed_and_updated() {
    let backend = with_clients(2);
    let clients = backend
        .list_clients(&ClientQuery::default(), &page(None, None))
        .unwrap()
        .rows;
    let request = new_job(clients[0].id, "Manual");
    let job = backend.create_job(&request, Some(&key("k1"))).unwrap();
    backend
        .create_job(&new_job(clients[1].id, "Other"), None)
        .unwrap();
    assert_eq!(job.pricing.total.currency, "EUR");
    assert_eq!(job.pricing.total.amount, "12.50");
    assert_eq!(backend.job(job.id), Ok(job.clone()));
    assert_eq!(
        backend.create_job(&request, Some(&key("k1"))),
        Ok(job.clone())
    );
    assert_eq!(
        backend.create_job(&new_job(clients[0].id, "Changed"), Some(&key("k1"))),
        Err(BackendError::IdempotencyMismatch)
    );

    let query = JobQuery {
        client: Some(clients[0].id),
        membership: Some(MembershipFilter::Independent),
        status: Some(WorkStatus::Open),
    };
    let found = backend.list_jobs(&query, &page(None, None)).unwrap();
    assert_eq!(found.rows.len(), 1);
    assert_eq!(found.rows[0].total, job.pricing.total);

    let patch = JobPatch {
        po_number: Patch::Set("PO-1".to_owned()),
        ..JobPatch::default()
    };
    let updated = backend.update_job(job.id, job.revision, &patch).unwrap();
    assert_eq!(updated.po_number.as_deref(), Some("PO-1"));
    assert_eq!(updated.pricing, job.pricing);
    assert_eq!(
        backend.update_job(job.id, job.revision, &patch),
        Err(BackendError::Conflict)
    );
}

#[test]
fn a_refused_job_update_changes_nothing() {
    let backend = with_clients(1);
    let client = backend
        .list_clients(&ClientQuery::default(), &page(None, None))
        .unwrap()
        .rows[0]
        .id;
    let job = backend.create_job(&new_job(client, "Job"), None).unwrap();
    let patch = JobPatch {
        name: Some("Renamed".to_owned()),
        service: Patch::Set(ServiceId(unknown_id())),
        ..JobPatch::default()
    };
    assert_eq!(
        backend.update_job(job.id, job.revision, &patch),
        Err(BackendError::NotFound)
    );
    assert_eq!(backend.job(job.id), Ok(job));
}

#[test]
fn the_demo_record_requires_the_current_revision() {
    let backend = MockBackend::new();
    let before = backend.read_demo().unwrap();
    let after = backend.increment_demo(before.revision).unwrap();
    assert_eq!(after.value, before.value + 1);
    assert_eq!(backend.read_demo(), Ok(after));
    assert_eq!(
        backend.increment_demo(before.revision),
        Err(BackendError::Conflict)
    );
}

#[test]
fn other_operations_are_unsupported() {
    fn whole_contract<B: BusinessBackend>() {}
    whole_contract::<MockBackend>();

    let backend = MockBackend::new();
    let price = PriceKey {
        client: None,
        service: ServiceId(unknown_id()),
        unit: UnitId(unknown_id()),
        currency: "EUR".to_owned(),
    };
    assert_eq!(
        backend.resolve_price(&price),
        Err(BackendError::Unsupported)
    );
    assert_eq!(backend.workflow(), Err(BackendError::Unsupported));
    assert_eq!(
        backend.quote(QuoteId(unknown_id())),
        Err(BackendError::Unsupported)
    );
}
