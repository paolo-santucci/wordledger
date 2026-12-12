//! AUTH-T07: the same contract cases give the same results from the mock and
//! from the local backend, with no graphical interface involved (OQ-31).

#[path = "support/profile.rs"]
mod profile;

use std::{thread, time::Duration};

use profile::isolated;
use wl_backend_api::{
    AccessMode, BackendError, BusinessBackend, ClientId, ClientPatch, ClientQuery, ClientView,
    Cursor, ExternalInterface, IdempotencyKey, ItemPricing, JobId, JobPatch, JobQuery, JobView,
    NewClient, NewJob, Page, PageRequest, PartyKind, Patch, PricingMode, RateChoice, RecordId,
    RequestProblem, Result, UtcTimestamp, mock::MockBackend,
};
use wl_backend_local::LocalBackend;

/// Identifiers, codes and times differ by backend; everything else must not.
const BLANK: &str = "-";

fn blank_time() -> UtcTimestamp {
    UtcTimestamp::parse_rfc3339("2001-01-01T00:00:00.000Z").unwrap()
}

fn nobody<T: From<RecordIdOf>>() -> T {
    T::from(RecordIdOf(RecordId::from_bytes([0xee; 16])))
}

struct RecordIdOf(RecordId);

impl From<RecordIdOf> for ClientId {
    fn from(id: RecordIdOf) -> Self {
        Self(id.0)
    }
}

impl From<RecordIdOf> for JobId {
    fn from(id: RecordIdOf) -> Self {
        Self(id.0)
    }
}

fn client_shape(mut view: ClientView) -> ClientView {
    view.id = nobody();
    view.code = BLANK.into();
    view.created_at = blank_time();
    view
}

fn job_shape(mut view: JobView) -> JobView {
    view.id = nobody();
    view.client = nobody();
    view.code = BLANK.into();
    view.created_at = blank_time();
    view
}

fn client(name: &str) -> NewClient {
    NewClient {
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

fn job(client: ClientId, name: &str) -> NewJob {
    NewJob {
        client,
        project: None,
        contact: None,
        name: name.into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: None,
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("12.50".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    }
}

/// Lists are keyed by creation time, which has millisecond resolution.
fn tick() {
    thread::sleep(Duration::from_millis(3));
}

/// The names on each page, walking a list to its end.
fn walk<T>(
    limit: u16,
    name: impl Fn(&T) -> String,
    list: impl Fn(&PageRequest) -> Result<Page<T>>,
) -> Vec<Vec<String>> {
    let mut request = PageRequest {
        limit: Some(limit),
        cursor: None,
    };
    let mut pages = Vec::new();
    loop {
        let page = list(&request).unwrap();
        pages.push(page.rows.iter().map(&name).collect());
        match page.next {
            Some(next) => request.cursor = Some(next),
            None => return pages,
        }
    }
}

fn demo(backend: &dyn BusinessBackend) -> impl PartialEq + std::fmt::Debug {
    let before = backend.read_demo();
    let stale = backend.increment_demo(7);
    let after = backend.increment_demo(0);
    assert_eq!(stale, Err(BackendError::Conflict));
    assert_eq!(after.as_ref().map(|demo| demo.revision), Ok(1));
    (before, stale, after)
}

fn empty_lists(backend: &dyn BusinessBackend) -> impl PartialEq + std::fmt::Debug {
    let page = PageRequest::default();
    let clients = backend.list_clients(&ClientQuery::default(), &page);
    let jobs = backend.list_jobs(&JobQuery::default(), &page);
    let empty = Page {
        rows: Vec::new(),
        next: None,
    };
    assert_eq!(clients, Ok(empty));
    assert_eq!(jobs.as_ref().map(|jobs| jobs.rows.len()), Ok(0));
    (clients, jobs)
}

fn not_found(backend: &dyn BusinessBackend) -> impl PartialEq + std::fmt::Debug {
    let errors = [
        backend.client(nobody()).map(drop),
        backend.job(nobody()).map(drop),
        backend
            .update_client(nobody(), 0, &ClientPatch::default())
            .map(drop),
        backend
            .update_job(nobody(), 0, &JobPatch::default())
            .map(drop),
        backend.create_job(&job(nobody(), "Orphan"), None).map(drop),
    ];
    assert_eq!(errors, [const { Err(BackendError::NotFound) }; 5]);
    errors
}

fn revisions(backend: &dyn BusinessBackend) -> impl PartialEq + std::fmt::Debug {
    let created = backend.create_client(&client("Revised"), None).unwrap();
    let rename = ClientPatch {
        name: Some("Renamed".into()),
        notes: Patch::Set("note".into()),
        ..ClientPatch::default()
    };
    let updated = backend
        .update_client(created.id, created.revision, &rename)
        .unwrap();
    assert!(updated.revision > created.revision);
    let stale = backend.update_client(created.id, created.revision, &rename);
    assert_eq!(stale, Err(BackendError::Conflict));

    let first = backend.create_job(&job(created.id, "Job"), None).unwrap();
    let patch = JobPatch {
        name: Some("Job, revised".into()),
        ..JobPatch::default()
    };
    let second = backend
        .update_job(first.id, first.revision, &patch)
        .unwrap();
    let late = backend.update_job(first.id, first.revision, &patch);
    assert_eq!(late, Err(BackendError::Conflict));
    assert_eq!(backend.job(first.id), Ok(second.clone()));
    (
        client_shape(created),
        client_shape(updated),
        job_shape(first),
        job_shape(second),
    )
}

fn replay(backend: &dyn BusinessBackend) -> impl PartialEq + std::fmt::Debug {
    let key = IdempotencyKey("client-key".into());
    let first = backend.create_client(&client("Keyed"), Some(&key)).unwrap();
    let again = backend.create_client(&client("Keyed"), Some(&key));
    assert_eq!(again, Ok(first.clone()));
    let changed = backend.create_client(&client("Other"), Some(&key));
    assert_eq!(changed, Err(BackendError::IdempotencyMismatch));

    let key = IdempotencyKey("job-key".into());
    let request = job(first.id, "Keyed job");
    let original = backend.create_job(&request, Some(&key)).unwrap();
    assert_eq!(
        backend.create_job(&request, Some(&key)),
        Ok(original.clone())
    );
    let changed = backend.create_job(&job(first.id, "Other job"), Some(&key));
    assert_eq!(changed, Err(BackendError::IdempotencyMismatch));

    let bad = IdempotencyKey("not a key".into());
    let refused = backend
        .create_client(&client("Bad key"), Some(&bad))
        .map(drop);
    assert_eq!(
        refused,
        Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
    );
    let all = PageRequest::default();
    let clients = backend.list_clients(&ClientQuery::default(), &all).unwrap();
    let jobs = backend.list_jobs(&JobQuery::default(), &all).unwrap();
    assert_eq!((clients.rows.len(), jobs.rows.len()), (1, 1));
    (client_shape(first), job_shape(original), refused)
}

fn paging(backend: &dyn BusinessBackend) -> impl PartialEq + std::fmt::Debug {
    let clients = ClientQuery::default();
    let jobs = JobQuery::default();
    let mut first = None;
    for name in ["One", "Two", "Three"] {
        let created = backend.create_client(&client(name), None).unwrap();
        first.get_or_insert(created.id);
        tick();
    }
    for name in ["A", "B", "C"] {
        backend
            .create_job(&job(first.unwrap(), name), None)
            .unwrap();
        tick();
    }
    let client_pages = walk(
        2,
        |row: &wl_backend_api::ClientRow| row.name.clone(),
        |page| backend.list_clients(&clients, page),
    );
    let job_pages = walk(
        2,
        |row: &wl_backend_api::JobRow| row.name.clone(),
        |page| backend.list_jobs(&jobs, page),
    );
    assert_eq!(client_pages, [vec!["One", "Two"], vec!["Three"]]);
    assert_eq!(job_pages, [vec!["A", "B"], vec!["C"]]);

    let page = |limit, cursor| PageRequest { limit, cursor };
    let foreign = backend
        .list_clients(&clients, &page(Some(1), None))
        .unwrap()
        .next;
    let refusals = [
        page(Some(0), None),
        page(Some(501), None),
        page(None, Some(Cursor("tampered".into()))),
        page(None, Some(Cursor("x".repeat(513)))),
        page(None, Some(Cursor("é".into()))),
        page(None, foreign),
    ]
    .map(|page| backend.list_jobs(&jobs, &page).map(drop));
    let problem = |problem| Err(BackendError::InvalidRequest(problem));
    assert_eq!(refusals[0], problem(RequestProblem::PageSize));
    assert_eq!(refusals[1], problem(RequestProblem::PageSize));
    for refusal in &refusals[2..] {
        assert_eq!(*refusal, problem(RequestProblem::Cursor));
    }
    assert!(backend.list_jobs(&jobs, &page(Some(500), None)).is_ok());
    (client_pages, job_pages, refusals)
}

/// Runs `case` against a fresh mock and a fresh local profile reached as the
/// command line does, and requires identical outcomes.
fn conforms<T: PartialEq + std::fmt::Debug>(test: &str, case: fn(&dyn BusinessBackend) -> T) {
    isolated(test, |profile| {
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let local = LocalBackend::cli().unwrap();
        assert_eq!(case(&MockBackend::new()), case(&local));
    });
}

#[test]
fn the_demo_counter_conforms() {
    conforms("the_demo_counter_conforms", |backend| {
        format!("{:?}", demo(backend))
    });
}

#[test]
fn empty_lists_conform() {
    conforms("empty_lists_conform", |backend| {
        format!("{:?}", empty_lists(backend))
    });
}

#[test]
fn unknown_records_conform() {
    conforms("unknown_records_conform", |backend| {
        format!("{:?}", not_found(backend))
    });
}

#[test]
fn revision_conflicts_conform() {
    conforms("revision_conflicts_conform", |backend| {
        format!("{:?}", revisions(backend))
    });
}

#[test]
fn keyed_replay_and_mismatch_conform() {
    conforms("keyed_replay_and_mismatch_conform", |backend| {
        format!("{:?}", replay(backend))
    });
}

#[test]
fn paging_and_cursor_errors_conform() {
    conforms("paging_and_cursor_errors_conform", |backend| {
        format!("{:?}", paging(backend))
    });
}
