//! AUTH-T07: the same contract cases give the same results from the mock and
//! from the local backend, with no graphical interface involved (OQ-31).
//!
//! `fr_arch_06_contract_suite` (TASK-28) runs one generic suite over
//! `BusinessBackend + DocumentBackend + TemplateBackend`, and a file suite
//! over `FileBackend`, against the mock and the local backend (FR-19, FR-05).
//! Every row names an operation and a case; a backend that answers differently
//! from the contract fails the suite naming both. The mock holds no business
//! rule, so a row the mock only scripts is flagged `scripted`: the mock must
//! then answer `Unsupported`, which also keeps the flag from going stale.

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
        total: None,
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

/// The generic contract suite (TASK-28).
mod contract_suite {
    use super::*;
    use wl_backend_api::{
        ArticleId, BillableQuery, CalendarQuery, CancelToken, CashQuery, CatalogQuery, ColumnId,
        CorrectTimeEntry, CreditNoteQuery, CrmBackend, DateOrder, DocumentBackend, DocumentQuery,
        Execution, ExportQuery, ExportRecords as ExportRequest, FieldMapping, FileBackend,
        FileEntryId, FileQuery, ImportRequest, ImportRunId, ImportScenario, ImportSource,
        IncidentQuery, InvoiceId, InvoiceQuery, MigrationRunId, MigrationSource, NewQuote,
        NewService, NewServiceGroup, NumberLocale, OperationId, OperationStage, PriceId,
        PriceQuery, PricingBackend, ProgressSink, ProjectId, ProjectQuery, ProposalId,
        ProposalQuery, QuoteBackend, QuoteDecision, QuoteId, QuotePatch, QuoteQuery, RateQuery,
        ReminderId, ReminderQuery, RenditionId, SaveArticle, SaveReminder, SearchQuery, SearchText,
        ServiceId, ServicePatch, ServiceQuery, SourceFile, TabularFormat, TemplateBackend,
        TemplateId, TemplateQuery, TimeEntryId, TimeEntryQuery, contract::deny_hidden,
    };
    use wl_backend_api::{DeserializeOwned, Serialize};
    use wl_domain::ExternalInterface;

    const PAGE_SIZE: &str = "InvalidRequest(PageSize)";
    const CURSOR: &str = "InvalidRequest(Cursor)";
    const NOT_FOUND: &str = "NotFound";
    const CONFLICT: &str = "Conflict";
    const DENIED: &str = "AccessDenied";
    const OK: &str = "ok";

    /// One observed case of one operation.
    #[derive(Debug, Clone, PartialEq, Eq)]
    pub struct Observation {
        pub op: OperationId,
        pub case: &'static str,
        /// What the contract says every backend answers.
        pub expect: &'static str,
        /// The mock holds no rule here and only answers what a test queued.
        pub scripted: bool,
        pub got: String,
    }

    /// Where a divergent backend is simulated: it sees each outcome first.
    pub trait Divergence {
        fn outcome(&self, op: OperationId, case: &str, observed: String) -> String;
    }

    /// The backend as it is.
    pub struct Faithful;

    impl Divergence for Faithful {
        fn outcome(&self, _: OperationId, _: &str, observed: String) -> String {
            observed
        }
    }

    /// A backend that returns Ok where the contract refuses.
    pub struct Lenient {
        pub op: OperationId,
        pub case: &'static str,
    }

    impl Divergence for Lenient {
        fn outcome(&self, op: OperationId, case: &str, observed: String) -> String {
            if (op, case) == (self.op, self.case) {
                OK.to_owned()
            } else {
                observed
            }
        }
    }

    pub struct Run<'a> {
        divergence: &'a dyn Divergence,
        pub rows: Vec<Observation>,
    }

    impl<'a> Run<'a> {
        pub fn new(divergence: &'a dyn Divergence) -> Self {
            Self {
                divergence,
                rows: Vec::new(),
            }
        }

        fn add<T>(
            &mut self,
            op: OperationId,
            case: &'static str,
            expect: &'static str,
            scripted: bool,
            result: Result<T>,
        ) {
            let observed = match result {
                Ok(_) => OK.to_owned(),
                Err(error) => format!("{error:?}"),
            };
            let got = self.divergence.outcome(op, case, observed);
            self.rows.push(Observation {
                op,
                case,
                expect,
                scripted,
                got,
            });
        }

        /// A case every backend decides alike.
        fn record<T>(
            &mut self,
            op: OperationId,
            case: &'static str,
            expect: &'static str,
            result: Result<T>,
        ) {
            self.add(op, case, expect, false, result);
        }

        /// A case the mock only scripts: it answers `Unsupported`.
        fn scripted<T>(
            &mut self,
            op: OperationId,
            case: &'static str,
            expect: &'static str,
            result: Result<T>,
        ) {
            self.add(op, case, expect, true, result);
        }

        /// The page bounds and the cursor shape of one list.
        fn pages<T>(&mut self, op: OperationId, list: impl Fn(&PageRequest) -> Result<Page<T>>) {
            let page = |limit, cursor| PageRequest { limit, cursor };
            self.record(op, "page_limit_zero", PAGE_SIZE, list(&page(Some(0), None)));
            self.record(
                op,
                "page_limit_501",
                PAGE_SIZE,
                list(&page(Some(501), None)),
            );
            let foreign = Some(Cursor("é".into()));
            self.record(op, "cursor_not_ascii", CURSOR, list(&page(None, foreign)));
            let long = Some(Cursor("x".repeat(513)));
            self.record(op, "cursor_too_long", CURSOR, list(&page(None, long)));
        }

        /// A list the mock answers from its own state.
        fn pages_answered<T>(
            &mut self,
            op: OperationId,
            list: impl Fn(&PageRequest) -> Result<Page<T>>,
        ) {
            self.pages(op, &list);
            // Only a list with a cursor codec of its own can tell a forged
            // cursor of the right shape; the mock scripts the others.
            let tampered = PageRequest {
                limit: None,
                cursor: Some(Cursor("tampered".into())),
            };
            self.record(op, "cursor_tampered", CURSOR, list(&tampered));
            let largest = PageRequest {
                limit: Some(500),
                cursor: None,
            };
            self.record(op, "page_limit_500", OK, list(&largest));
        }
    }

    /// Records the mock and the local backend can both be told about.
    pub struct Seeds {
        pub client: (ClientId, i64),
        pub quote: (QuoteId, i64),
        pub service: (ServiceId, i64),
    }

    /// What the generic suite needs beyond the traits: records to act on.
    pub trait Subject: BusinessBackend + DocumentBackend + TemplateBackend {
        fn seed(&self) -> Seeds;
    }

    impl Subject for MockBackend {
        fn seed(&self) -> Seeds {
            let created = self.create_client(&client("Seed"), None).unwrap();
            let quote = QuoteId(RecordId::from_bytes([0x51; 16]));
            let service = ServiceId(RecordId::from_bytes([0x52; 16]));
            self.know(quote.0, 3);
            self.know(service.0, 2);
            Seeds {
                client: (created.id, created.revision),
                quote: (quote, 3),
                service: (service, 2),
            }
        }
    }

    impl Subject for LocalBackend {
        fn seed(&self) -> Seeds {
            let created = self.create_client(&client("Seed"), None).unwrap();
            let quote = self
                .create_quote(
                    &NewQuote {
                        client: created.id,
                        contact: None,
                        title: "Seed quote".into(),
                        currency: None,
                        requested_on: None,
                        answered_on: None,
                        notes: None,
                        items: Vec::new(),
                    },
                    None,
                )
                .unwrap();
            let group = self
                .create_service_group(
                    &NewServiceGroup {
                        parent: None,
                        name: "Seed group".into(),
                    },
                    None,
                )
                .unwrap();
            let service = self
                .create_service(
                    &NewService {
                        group: group.id,
                        name: "Seed service".into(),
                        service_type: "translation".into(),
                        source_language: None,
                        target_language: None,
                    },
                    None,
                )
                .unwrap();
            Seeds {
                client: (created.id, created.revision),
                quote: (quote.id, quote.revision),
                service: (service.id, service.revision),
            }
        }
    }

    /// The not-found, revision-conflict and page-bound cases of every family.
    pub fn suite<B: Subject>(backend: &B, divergence: &dyn Divergence) -> Vec<Observation> {
        let seeds = backend.seed();
        let mut run = Run::new(divergence);
        clients(backend, &seeds, &mut run);
        quotes(backend, &seeds, &mut run);
        pricing(backend, &seeds, &mut run);
        finance(backend, &mut run);
        documents(backend, &mut run);
        templates(backend, &mut run);
        proposals(backend, &mut run);
        search(backend, &mut run);
        time(backend, &seeds, &mut run);
        knowledge(backend, &mut run);
        calendar(backend, &mut run);
        transfer(backend, &mut run);
        migration(backend, &mut run);
        run.rows
    }

    fn stale(revision: i64) -> i64 {
        revision + 1
    }

    fn clients<B: Subject>(b: &B, seeds: &Seeds, run: &mut Run<'_>) {
        use OperationId::*;
        let (client_id, client_rev) = seeds.client;
        run.pages_answered(ClientList, |p| b.list_clients(&ClientQuery::default(), p));
        run.record(ClientGet, "not_found", NOT_FOUND, b.client(nobody()));
        let rename = ClientPatch {
            name: Some("Renamed".into()),
            ..ClientPatch::default()
        };
        run.record(
            ClientUpdate,
            "not_found",
            NOT_FOUND,
            b.update_client(nobody(), 0, &rename),
        );
        let late = b.update_client(client_id, stale(client_rev), &rename);
        run.record(ClientUpdate, "revision_conflict", CONFLICT, late);

        let job = b.create_job(&job(client_id, "Contract job"), None).unwrap();
        run.pages_answered(JobList, |p| b.list_jobs(&JobQuery::default(), p));
        run.record(JobGet, "not_found", NOT_FOUND, b.job(nobody()));
        let patch = JobPatch::default();
        run.record(
            JobUpdate,
            "not_found",
            NOT_FOUND,
            b.update_job(nobody(), 0, &patch),
        );
        let late = b.update_job(job.id, stale(job.revision), &patch);
        run.record(JobUpdate, "revision_conflict", CONFLICT, late);
        run.pages(ProjectList, |p| {
            b.list_projects(&ProjectQuery::default(), p)
        });
        run.record(
            ProjectGet,
            "not_found",
            NOT_FOUND,
            b.project(ProjectId(missing_id())),
        );
    }

    fn quotes<B: Subject>(b: &B, seeds: &Seeds, run: &mut Run<'_>) {
        use OperationId::*;
        let (quote_id, quote_rev) = seeds.quote;
        run.pages(QuoteList, |p| b.list_quotes(&QuoteQuery::default(), p));
        run.record(
            QuoteGet,
            "not_found",
            NOT_FOUND,
            b.quote(QuoteId(missing_id())),
        );
        let patch = QuotePatch::default();
        run.record(
            QuoteUpdate,
            "not_found",
            NOT_FOUND,
            b.update_quote(QuoteId(missing_id()), 0, &patch),
        );
        let late = b.update_quote(quote_id, stale(quote_rev), &patch);
        run.record(QuoteUpdate, "revision_conflict", CONFLICT, late);
    }

    fn pricing<B: Subject>(b: &B, seeds: &Seeds, run: &mut Run<'_>) {
        use OperationId::*;
        let (service_id, service_rev) = seeds.service;
        let catalog = CatalogQuery::default();
        run.pages(ServiceGroupList, |p| b.list_service_groups(&catalog, p));
        run.pages(ServiceList, |p| {
            b.list_services(&ServiceQuery::default(), p)
        });
        run.pages(UnitList, |p| b.list_units(&catalog, p));
        run.pages(RatioList, |p| b.list_ratios(&catalog, p));
        run.pages(PriceList, |p| b.list_prices(&PriceQuery::default(), p));
        run.record(
            ServiceGet,
            "not_found",
            NOT_FOUND,
            b.service(ServiceId(missing_id())),
        );
        run.record(
            PriceGet,
            "not_found",
            NOT_FOUND,
            b.price(PriceId(missing_id())),
        );
        let patch = ServicePatch::default();
        let late = b.update_service(service_id, stale(service_rev), &patch);
        run.record(ServiceUpdate, "revision_conflict", CONFLICT, late);
    }

    fn finance<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        run.pages(InvoiceList, |p| {
            b.list_invoices(&InvoiceQuery::default(), p)
        });
        run.pages(CreditNoteList, |p| {
            b.list_credit_notes(&CreditNoteQuery::default(), p)
        });
        run.pages(PaymentList, |p| b.list_payments(&CashQuery::default(), p));
        run.pages(RefundList, |p| b.list_refunds(&CashQuery::default(), p));
        run.pages(FxRateList, |p| b.list_rates(&RateQuery::default(), p));
        let billable = BillableQuery {
            client: None,
            project: None,
            currency: None,
            include_excluded: false,
        };
        run.pages(InvoiceBillableJobs, |p| b.billable_jobs(&billable, p));
        let unknown = b.invoice(InvoiceId(missing_id()));
        run.scripted(InvoiceGet, "not_found", NOT_FOUND, unknown);
    }

    fn documents<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        run.pages(DocumentList, |page| {
            b.document_list(&DocumentQuery {
                page: page.clone(),
                ..DocumentQuery::default()
            })
        });
        let unknown = b.document_get(RenditionId(missing_id()));
        run.record(DocumentGet, "not_found", NOT_FOUND, unknown);
    }

    fn templates<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        run.pages(TemplateList, |page| {
            b.template_list(&TemplateQuery {
                page: page.clone(),
                ..TemplateQuery::default()
            })
        });
        let unknown = b.template_get(TemplateId(missing_id()));
        run.scripted(TemplateGet, "not_found", NOT_FOUND, unknown);
    }

    fn proposals<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        run.pages_answered(ProposalList, |page| {
            b.list_proposals(&ProposalQuery {
                page: page.clone(),
                ..ProposalQuery::default()
            })
        });
        let unknown = b.get_proposal(ProposalId(missing_id()));
        run.record(ProposalGet, "not_found", NOT_FOUND, unknown);
    }

    const INVALID_VALUE: &str = "InvalidValue";
    const DATE_RANGE: &str = "InvalidRequest(DateRange)";
    const KEY_REQUIRED: &str = "InvalidRequest(IdempotencyKey)";
    const TITLE_REQUIRED: &str = "Validation(FieldError { field: KbTitle, reason: Required })";
    const NOTE_TOO_LONG: &str = "Validation(FieldError { field: ReminderNote, reason: TooLong })";
    const MAPPING_REQUIRED: &str =
        "Validation(FieldError { field: ImportMapping, reason: Required })";

    struct Silent;

    impl ProgressSink for Silent {
        fn stage(&self, _: OperationStage) {}
    }

    fn search<B: Subject>(b: &B, run: &mut Run<'_>) {
        let query = SearchQuery {
            text: SearchText::new("synthetic").unwrap(),
            kinds: Vec::new(),
            include_archived: false,
            limit: Some(0),
        };
        let refused = b.search(&query);
        run.record(OperationId::SearchRecords, "limit_zero", PAGE_SIZE, refused);
    }

    fn time<B: Subject>(b: &B, seeds: &Seeds, run: &mut Run<'_>) {
        use OperationId::*;
        run.record(TimerGet, "none_active", OK, b.active_timer());
        run.record(TimerStart, "not_found", NOT_FOUND, b.start_timer(nobody()));
        run.pages(TimeEntryList, |p| {
            b.list_time_entries(&TimeEntryQuery::default(), p)
        });
        let correction = CorrectTimeEntry {
            entry: TimeEntryId(missing_id()),
            seconds: 60,
            reason: "Synthetic correction".into(),
            expected_revision: 0,
            execution: Execution::DryRun,
        };
        let unknown = b.correct_time_entry(&correction);
        run.record(TimeEntryCorrect, "not_found", NOT_FOUND, unknown);

        // A session that lives is judged by its revision.
        let job = b
            .create_job(&job(seeds.client.0, "Timed job"), None)
            .unwrap();
        let timer = b.start_timer(job.id).unwrap();
        let late = b.pause_timer(timer.session, stale(timer.revision));
        run.record(TimerPause, "revision_conflict", CONFLICT, late);
        let late = b.stop_timer(timer.session, stale(timer.revision));
        run.record(TimerStop, "revision_conflict", CONFLICT, late);
    }

    fn knowledge<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        run.pages(KbList, |p| b.list_articles(None, p));
        let unknown = b.get_article(ArticleId(missing_id()));
        run.record(KbGet, "not_found", NOT_FOUND, unknown);
        let untitled = SaveArticle {
            id: None,
            expected_revision: None,
            parent: None,
            title: String::new(),
            body: String::new(),
        };
        run.record(
            KbSave,
            "title_required",
            TITLE_REQUIRED,
            b.save_article(&untitled),
        );
        let gone = b.delete_article(ArticleId(missing_id()), 0, Execution::DryRun);
        run.record(KbDelete, "not_found", NOT_FOUND, gone);
    }

    fn calendar<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        let day = |text| wl_backend_api::CivilDate::parse(text).unwrap();
        let backwards = CalendarQuery {
            from: day("2001-02-03"),
            to: day("2001-02-02"),
            kinds: Vec::new(),
            statuses: Vec::new(),
        };
        run.record(
            CalendarRange,
            "range_backwards",
            DATE_RANGE,
            b.calendar(&backwards),
        );
        run.pages(ReminderList, |p| {
            b.list_reminders(&ReminderQuery::default(), p)
        });
        let long = SaveReminder {
            id: None,
            expected_revision: None,
            subject: wl_backend_api::RecordRef {
                kind: wl_backend_api::RecordKind::Client,
                id: missing_id(),
                code: None,
                number: None,
            },
            due_at: UtcTimestamp::parse_rfc3339("2031-02-03T04:05:00.000Z").unwrap(),
            note: Some("x".repeat(wl_backend_api::MAX_REMINDER_NOTE_CHARS + 1)),
        };
        run.record(
            ReminderSave,
            "note_too_long",
            NOTE_TOO_LONG,
            b.save_reminder(&long),
        );
        let gone = b.dismiss_reminder(ReminderId(missing_id()), 0);
        run.record(ReminderDismiss, "not_found", NOT_FOUND, gone);
        // The mock holds no dated record and only scripts the dashboard.
        run.scripted(DashboardGet, "answers", OK, b.dashboard());
    }

    fn import(mapped: bool, key: Option<&str>) -> ImportRequest {
        let mapping = FieldMapping {
            column: "Name".into(),
            target: "name".into(),
        };
        ImportRequest {
            scenario: ImportScenario::Clients,
            format: TabularFormat::Csv,
            source: ImportSource::Inline(b"Name\nSynthetic\n".to_vec()),
            sheet: None,
            mapping: if mapped { vec![mapping] } else { Vec::new() },
            numbers: NumberLocale {
                decimal: ',',
                group: Some('.'),
            },
            dates: DateOrder::Dmy,
            idempotency_key: key.map(|key| IdempotencyKey(key.into())),
        }
    }

    fn transfer<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        let cancel = CancelToken::default();
        let name = ColumnId::new("name").unwrap();
        let twice = ExportRequest {
            format: TabularFormat::Csv,
            query: ExportQuery::Clients(ClientQuery::default()),
            columns: vec![name.clone(), name],
        };
        let repeated = b.export_records(&twice, &cancel);
        run.record(ExportRecords, "duplicate_column", INVALID_VALUE, repeated);
        let unmapped = b.import_dry_run(&import(false, None), &cancel);
        run.record(ImportDryRun, "mapping_required", MAPPING_REQUIRED, unmapped);
        let unkeyed = b.import_run(&import(true, None), &cancel, &Silent);
        run.record(ImportRun, "key_required", KEY_REQUIRED, unkeyed);
        let gone = b.import_get(ImportRunId(missing_id()));
        run.record(ImportGet, "not_found", NOT_FOUND, gone);
    }

    /// A source of the right shape whose files nothing reads: only the shape of
    /// the request and the run id decide these cases.
    fn migration_source() -> MigrationSource {
        MigrationSource::Inline(vec![SourceFile {
            name: "CCLIENT.csv".to_owned(),
            bytes: Vec::new(),
        }])
    }

    fn migration<B: Subject>(b: &B, run: &mut Run<'_>) {
        use OperationId::*;
        let cancel = CancelToken::default();
        let no_files = MigrationSource::Inline(Vec::new());
        let inventory = b.migration_inventory(&no_files);
        run.record(MigrationInventory, "no_files", INVALID_VALUE, inventory);
        let dry_run = b.migration_dry_run(&no_files, &cancel);
        run.record(MigrationDryRun, "no_files", INVALID_VALUE, dry_run);
        let unkeyed = b.migration_stage(
            &migration_source(),
            IdempotencyKey(String::new()),
            Execution::DryRun,
            &cancel,
            &Silent,
        );
        run.record(MigrationStage, "key_required", KEY_REQUIRED, unkeyed);
        let gone = b.migration_report(MigrationRunId(missing_id()));
        run.record(MigrationReport, "not_found", NOT_FOUND, gone);
    }

    /// The folder and file reads, over the backend that has them.
    pub fn file_suite<B: FileBackend>(b: &B, divergence: &dyn Divergence) -> Vec<Observation> {
        use OperationId::*;
        let mut run = Run::new(divergence);
        run.pages(FilesList, |page| {
            b.files_list(&FileQuery {
                page: page.clone(),
                ..FileQuery::default()
            })
        });
        run.pages(FileIncidentList, |page| {
            b.file_incidents(&IncidentQuery {
                open_only: false,
                page: page.clone(),
            })
        });
        let unknown = b.file_get(FileEntryId(missing_id()));
        run.scripted(FileGet, "not_found", NOT_FOUND, unknown);
        run.rows
    }

    /// What the MCP interface is never offered, whatever the policy says.
    /// `gate` is how the backend under test learns the interface: the local
    /// backend composed for MCP refuses by itself, the mock through the shared
    /// helper, because it models no interface of its own.
    pub fn hidden_for_mcp<B: Subject>(
        b: &B,
        gate: &dyn Fn(OperationId) -> Result<()>,
        divergence: &dyn Divergence,
    ) -> Vec<Observation> {
        use OperationId::*;
        let case = "hidden_for_mcp";
        let mut run = Run::new(divergence);
        let id = missing_id;
        run.record(
            DemoRead,
            case,
            DENIED,
            gate(DemoRead).and_then(|()| b.read_demo()),
        );
        let archive = |()| b.archive_client(nobody(), 0, Execution::DryRun);
        run.record(
            ClientArchive,
            case,
            DENIED,
            gate(ClientArchive).and_then(archive),
        );
        let archive = |()| b.archive_service(ServiceId(id()), 0);
        run.record(
            ServiceArchive,
            case,
            DENIED,
            gate(ServiceArchive).and_then(archive),
        );
        let cancel = |()| b.cancel_job(nobody(), 0, Execution::DryRun);
        run.record(JobCancel, case, DENIED, gate(JobCancel).and_then(cancel));
        let decide = |()| b.decide_quote(QuoteId(id()), 0, QuoteDecision::Accept);
        run.record(
            QuoteDecide,
            case,
            DENIED,
            gate(QuoteDecide).and_then(decide),
        );
        let discard = |()| b.discard_invoice_draft(InvoiceId(id()), 0);
        let op = InvoiceDiscardDraft;
        run.record(op, case, DENIED, gate(op).and_then(discard));
        let list = |()| b.document_list(&DocumentQuery::default());
        run.record(
            DocumentList,
            case,
            DENIED,
            gate(DocumentList).and_then(list),
        );
        let list = |()| b.template_list(&TemplateQuery::default());
        run.record(
            TemplateList,
            case,
            DENIED,
            gate(TemplateList).and_then(list),
        );
        let cancel = CancelToken::default();
        let correct = |()| {
            let request = CorrectTimeEntry {
                entry: TimeEntryId(id()),
                seconds: 60,
                reason: "Synthetic correction".into(),
                expected_revision: 0,
                execution: Execution::DryRun,
            };
            b.correct_time_entry(&request)
        };
        let op = TimeEntryCorrect;
        run.record(op, case, DENIED, gate(op).and_then(correct));
        let delete = |()| b.delete_article(ArticleId(id()), 0, Execution::DryRun);
        run.record(KbDelete, case, DENIED, gate(KbDelete).and_then(delete));
        let columns = ExportRequest {
            format: TabularFormat::Csv,
            query: ExportQuery::Clients(ClientQuery::default()),
            columns: Vec::new(),
        };
        let export = |()| b.export_records(&columns, &cancel);
        let op = ExportRecords;
        run.record(op, case, DENIED, gate(op).and_then(export));
        let dry = |()| b.import_dry_run(&import(true, None), &cancel);
        run.record(ImportDryRun, case, DENIED, gate(ImportDryRun).and_then(dry));
        let get = |()| b.import_get(ImportRunId(id()));
        run.record(ImportGet, case, DENIED, gate(ImportGet).and_then(get));
        let import_run = |()| b.import_run(&import(true, Some("denied")), &cancel, &Silent);
        let op = ImportRun;
        run.record(op, case, DENIED, gate(op).and_then(import_run));
        let source = migration_source();
        let op = MigrationInventory;
        run.record(
            op,
            case,
            DENIED,
            gate(op).and_then(|()| b.migration_inventory(&source)),
        );
        let op = MigrationDryRun;
        run.record(
            op,
            case,
            DENIED,
            gate(op).and_then(|()| b.migration_dry_run(&source, &cancel)),
        );
        let op = MigrationStage;
        let stage = |()| {
            let key = IdempotencyKey("denied".into());
            b.migration_stage(&source, key, Execution::DryRun, &cancel, &Silent)
        };
        run.record(op, case, DENIED, gate(op).and_then(stage));
        let op = MigrationReport;
        let report = |()| b.migration_report(MigrationRunId(id()));
        run.record(op, case, DENIED, gate(op).and_then(report));
        run.rows
    }

    /// Review, files and folders are on neither external backend at all, so
    /// the registry is the contract for both interfaces.
    pub fn never_offered(
        interface: ExternalInterface,
        divergence: &dyn Divergence,
    ) -> Vec<Observation> {
        use OperationId::*;
        let case = match interface {
            ExternalInterface::Cli => "hidden_for_cli",
            ExternalInterface::Mcp => "hidden_for_mcp",
        };
        let mut run = Run::new(divergence);
        for op in [
            ProposalApprove,
            ProposalReject,
            ProposalExecute,
            TimerRecover,
            TimeEntryApply,
            SearchRebuild,
            KbResolveConflict,
            KbAttach,
            MigrationSignoff,
            MigrationAbandon,
            FilesList,
            FileGet,
            FoldersGet,
        ] {
            run.record(op, case, DENIED, deny_hidden(op, interface));
        }
        run.rows
    }

    /// Everything a backend answered that the contract does not say. Each line
    /// names the operation and the case.
    pub fn violations(backend: &str, mock: bool, rows: &[Observation]) -> Vec<String> {
        rows.iter()
            .filter_map(|row| {
                let want = if mock && row.scripted {
                    "Unsupported"
                } else {
                    row.expect
                };
                (row.got != want).then(|| {
                    format!(
                        "{backend}: {} / {}: expected {want}, got {}",
                        row.op.code(),
                        row.case,
                        row.got
                    )
                })
            })
            .collect()
    }

    /// The operation and case of every row, in order.
    pub fn names(rows: &[Observation]) -> Vec<(&'static str, &'static str)> {
        rows.iter().map(|row| (row.op.code(), row.case)).collect()
    }

    /// Every request type refuses a field it does not know.
    pub fn refuses_unknown_field<T: Serialize + DeserializeOwned>(request: &T) -> bool {
        let mut value = serde_json::to_value(request).unwrap();
        if serde_json::from_value::<T>(value.clone()).is_err() {
            return false;
        }
        value
            .as_object_mut()
            .unwrap()
            .insert("unexpected_field".into(), 1.into());
        serde_json::from_value::<T>(value).is_err()
    }

    fn missing_id() -> RecordId {
        RecordId::from_bytes([0xee; 16])
    }
}

use contract_suite as suite;
use suite::{Faithful, Lenient};

fn report(label: &str, mock: bool, rows: &[suite::Observation]) -> Vec<String> {
    suite::violations(label, mock, rows)
}

/// The rows of the whole suite against one backend pair.
struct Rows {
    local: Vec<suite::Observation>,
    mock: Vec<suite::Observation>,
}

fn run_everything(profile: &profile::Profile, mock_divergence: &dyn suite::Divergence) -> Rows {
    use wl_backend_api::{FileAdmin, UserChosenPath};
    // The knowledgebase keeps its articles under the Business root, which the
    // owner sets before any article is read or written.
    let work = tempfile::tempdir().unwrap();
    let root = work.path().join("business");
    std::fs::create_dir(&root).unwrap();
    let chosen = UserChosenPath::new(root.canonicalize().unwrap());
    profile.gui.business_root_set(&chosen).unwrap();
    profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
    profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
    let cli = LocalBackend::cli().unwrap();
    let mcp = LocalBackend::mcp().unwrap();
    let mock = MockBackend::new();
    let mock_gate = |op| wl_backend_api::contract::deny_hidden(op, ExternalInterface::Mcp);

    let mut local = suite::suite(&cli, &Faithful);
    local.extend(suite::file_suite(&profile.gui, &Faithful));
    local.extend(suite::hidden_for_mcp(&mcp, &|_| Ok(()), &Faithful));
    let mut mocked = suite::suite(&mock, mock_divergence);
    mocked.extend(suite::file_suite(&mock, mock_divergence));
    mocked.extend(suite::hidden_for_mcp(&mock, &mock_gate, mock_divergence));
    for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
        local.extend(suite::never_offered(interface, &Faithful));
        mocked.extend(suite::never_offered(interface, mock_divergence));
    }
    Rows {
        local,
        mock: mocked,
    }
}

#[test]
fn fr_arch_06_contract_suite() {
    isolated("fr_arch_06_contract_suite", |profile| {
        let rows = run_everything(profile, &Faithful);
        assert_eq!(suite::names(&rows.local), suite::names(&rows.mock));
        let mut failures = report("local", false, &rows.local);
        failures.extend(report("mock", true, &rows.mock));
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    });
}

#[test]
fn fr_arch_06_the_suite_covers_every_family() {
    isolated("fr_arch_06_the_suite_covers_every_family", |profile| {
        let rows = run_everything(profile, &Faithful);
        let covered = |prefix: &str| {
            rows.local
                .iter()
                .any(|row| row.op.code().starts_with(prefix))
        };
        let families = [
            "client.",
            "job.",
            "project.",
            "quote.",
            "service",
            "unit.",
            "ratio.",
            "price.",
            "invoice.",
            "credit_note.",
            "payment.",
            "refund.",
            "fx_rate.",
            "document.",
            "template.",
            "files.",
            "file.",
            "proposal.",
            "search.",
            "dashboard.",
            "calendar.",
            "reminder.",
            "timer.",
            "time_entry.",
            "kb.",
            "export.",
            "import.",
            "migration.",
        ];
        let missing: Vec<_> = families
            .into_iter()
            .filter(|family| !covered(family))
            .collect();
        assert!(missing.is_empty(), "no case for {missing:?}");
    });
}

#[test]
fn fr_arch_06_a_divergent_mock_fails_naming_operation_and_case() {
    isolated(
        "fr_arch_06_a_divergent_mock_fails_naming_operation_and_case",
        |profile| {
            let lenient = Lenient {
                op: wl_backend_api::OperationId::ClientGet,
                case: "not_found",
            };
            let rows = run_everything(profile, &lenient);
            assert_eq!(
                report("mock", true, &rows.mock),
                ["mock: client.get / not_found: expected NotFound, got ok"]
            );
            assert!(report("local", false, &rows.local).is_empty());
        },
    );
}

#[test]
fn fr_arch_06_a_mock_that_answers_where_it_only_scripts_fails_too() {
    isolated(
        "fr_arch_06_a_mock_that_answers_where_it_only_scripts_fails_too",
        |profile| {
            let lenient = Lenient {
                op: wl_backend_api::OperationId::InvoiceGet,
                case: "not_found",
            };
            let rows = run_everything(profile, &lenient);
            assert_eq!(
                report("mock", true, &rows.mock),
                ["mock: invoice.get / not_found: expected Unsupported, got ok"]
            );
        },
    );
}

#[test]
fn fr_arch_06_a_divergent_hidden_denial_is_reported() {
    isolated(
        "fr_arch_06_a_divergent_hidden_denial_is_reported",
        |profile| {
            let lenient = Lenient {
                op: wl_backend_api::OperationId::DocumentList,
                case: "hidden_for_mcp",
            };
            let rows = run_everything(profile, &lenient);
            assert_eq!(
                report("mock", true, &rows.mock),
                ["mock: document.list / hidden_for_mcp: expected AccessDenied, got ok"]
            );
        },
    );
}

#[test]
fn fr_arch_06_the_mock_is_unsupported_only_where_the_suite_says_so() {
    isolated(
        "fr_arch_06_the_mock_is_unsupported_only_where_the_suite_says_so",
        |profile| {
            let rows = run_everything(profile, &Faithful).mock;
            let unexpected: Vec<_> = rows
                .iter()
                .filter(|row| row.got == "Unsupported" && !row.scripted)
                .map(|row| (row.op.code(), row.case))
                .collect();
            assert_eq!(unexpected, Vec::<(&str, &str)>::new());
        },
    );
}

#[test]
fn fr_arch_06_every_request_refuses_an_unknown_field() {
    use wl_backend_api::{
        BillableQuery, CatalogQuery, DocumentQuery, ExportQuery, ExportRecords, FileQuery,
        IncidentQuery, InvoiceQuery, NewQuote, NewServiceGroup, ProposalQuery, QuoteQuery,
        ReminderQuery, SaveArticle, SearchQuery, SearchText, ServiceQuery, TabularFormat,
        TemplateQuery, TimeEntryQuery,
    };
    let refused = [
        (
            "client.list",
            suite::refuses_unknown_field(&ClientQuery::default()),
        ),
        (
            "client.create",
            suite::refuses_unknown_field(&client("Strict")),
        ),
        (
            "job.list",
            suite::refuses_unknown_field(&JobQuery::default()),
        ),
        (
            "job.create",
            suite::refuses_unknown_field(&job(nobody(), "Strict")),
        ),
        (
            "quote.list",
            suite::refuses_unknown_field(&QuoteQuery::default()),
        ),
        (
            "quote.create",
            suite::refuses_unknown_field(&NewQuote {
                client: nobody(),
                contact: None,
                title: "Strict".into(),
                currency: None,
                requested_on: None,
                answered_on: None,
                notes: None,
                items: Vec::new(),
            }),
        ),
        (
            "service.list",
            suite::refuses_unknown_field(&ServiceQuery::default()),
        ),
        (
            "unit.list",
            suite::refuses_unknown_field(&CatalogQuery::default()),
        ),
        (
            "service_group.create",
            suite::refuses_unknown_field(&NewServiceGroup {
                parent: None,
                name: "Strict".into(),
            }),
        ),
        (
            "invoice.list",
            suite::refuses_unknown_field(&InvoiceQuery::default()),
        ),
        (
            "invoice.billable_jobs",
            suite::refuses_unknown_field(&BillableQuery {
                client: None,
                project: None,
                currency: None,
                include_excluded: false,
            }),
        ),
        (
            "document.list",
            suite::refuses_unknown_field(&DocumentQuery::default()),
        ),
        (
            "template.list",
            suite::refuses_unknown_field(&TemplateQuery::default()),
        ),
        (
            "files.list",
            suite::refuses_unknown_field(&FileQuery::default()),
        ),
        (
            "file_incident.list",
            suite::refuses_unknown_field(&IncidentQuery::default()),
        ),
        (
            "proposal.list",
            suite::refuses_unknown_field(&ProposalQuery::default()),
        ),
        (
            "search.records",
            suite::refuses_unknown_field(&SearchQuery {
                text: SearchText::new("Strict").unwrap(),
                kinds: Vec::new(),
                include_archived: false,
                limit: None,
            }),
        ),
        (
            "time_entry.list",
            suite::refuses_unknown_field(&TimeEntryQuery::default()),
        ),
        (
            "kb.save",
            suite::refuses_unknown_field(&SaveArticle {
                id: None,
                expected_revision: None,
                parent: None,
                title: "Strict".into(),
                body: String::new(),
            }),
        ),
        (
            "reminder.list",
            suite::refuses_unknown_field(&ReminderQuery::default()),
        ),
        (
            "export.records",
            suite::refuses_unknown_field(&ExportRecords {
                format: TabularFormat::Csv,
                query: ExportQuery::Clients(ClientQuery::default()),
                columns: Vec::new(),
            }),
        ),
    ];
    let lenient: Vec<_> = refused
        .iter()
        .filter(|(_, strict)| !strict)
        .map(|(op, _)| *op)
        .collect();
    assert_eq!(lenient, Vec::<&str>::new());
}

/// Cursor v2 binds a cursor to the query that produced it (TASK-30), for the
/// lists whose queries are typed: a cursor of one query is refused with
/// another. Only the local backend issues cursors; the mock scripts its lists
/// and judges the shape of a cursor, which the page cases above cover.
mod cursor_binding {
    use super::*;
    use wl_backend_api::FileAdmin;
    use wl_backend_api::{
        ArticleId, CancelToken, CivilDateTime, CreateProposal, CrmBackend, FinanceBackend,
        InvoiceQuery, KnowledgeBackend, NewInvoiceDraft, ProposalBackend, ProposalQuery,
        ProposedAction, RecordTarget, SearchText, TimeBackend, TimeEntryQuery, UserChosenPath,
        WorkBackend,
    };
    use wl_backend_local::GuiBackend;

    fn page(cursor: Option<wl_backend_api::Cursor>) -> PageRequest {
        PageRequest {
            limit: Some(1),
            cursor,
        }
    }

    /// Lists `first` with a one-row page, then lists `other` from its cursor.
    fn foreign_cursor<T>(
        what: &'static str,
        list: impl Fn(&PageRequest) -> Result<Page<T>>,
        other: impl Fn(&PageRequest) -> Result<Page<T>>,
    ) -> (&'static str, String) {
        let first = list(&page(None)).unwrap();
        let cursor = first
            .next
            .unwrap_or_else(|| panic!("{what}: one page only"));
        (what, format!("{:?}", other(&page(Some(cursor))).map(drop)))
    }

    fn billable_draft(gui: &GuiBackend, owner: ClientId, name: &str) {
        let jobs = vec![{
            let created = gui.create_job(&job(owner, name), None).unwrap();
            let done = CivilDateTime::parse("2001-02-03T04:05").unwrap();
            gui.complete_job(created.id, created.revision, done)
                .unwrap()
                .id
        }];
        let request = NewInvoiceDraft {
            client: owner,
            currency: "EUR".into(),
            jobs,
            components: Vec::new(),
            notes: None,
            due_on: None,
        };
        gui.create_invoice_draft(&request, None).unwrap();
    }

    fn proposal(cli: &LocalBackend, client: &ClientView, name: &str) {
        let request = CreateProposal {
            action: ProposedAction::ClientArchive(RecordTarget {
                id: client.id,
                expected_revision: client.revision,
            }),
            note: None,
            idempotency_key: IdempotencyKey(name.into()),
        };
        cli.create_proposal(&request).unwrap();
    }

    fn article(gui: &GuiBackend, parent: Option<ArticleId>, title: &str) -> ArticleId {
        let request = wl_backend_api::SaveArticle {
            id: None,
            expected_revision: None,
            parent,
            title: title.into(),
            body: "# Synthetic\n".into(),
        };
        gui.save_article(&request).unwrap().id
    }

    fn timed_entry(gui: &GuiBackend, job: JobId) {
        let timer = gui.start_timer(job).unwrap();
        gui.stop_timer(timer.session, timer.revision).unwrap();
    }

    fn seed(profile: &profile::Profile) -> (ClientId, JobId) {
        let gui = &profile.gui;
        let owner = gui.create_client(&client("Cursors"), None).unwrap().id;
        let jobs: Vec<JobId> = ["One", "Two", "Three"]
            .map(|name| gui.create_job(&job(owner, name), None).unwrap().id)
            .into();
        (owner, jobs[0])
    }

    /// What each list answers to a cursor of another query.
    pub fn outcomes(profile: &profile::Profile) -> Vec<(&'static str, String)> {
        let gui = &profile.gui;
        let (owner, job_id) = seed(profile);
        let search = SearchText::new("Two").unwrap();
        let mut found = Vec::new();

        let jobs = JobQuery::default();
        let other = JobQuery {
            search: Some(search.clone()),
            ..JobQuery::default()
        };
        found.push(foreign_cursor(
            "job.list",
            |p| gui.list_jobs(&jobs, p),
            |p| gui.list_jobs(&other, p),
        ));

        billable_draft(gui, owner, "Billed one");
        billable_draft(gui, owner, "Billed two");
        let invoices = InvoiceQuery::default();
        let other = InvoiceQuery {
            search: Some(search),
            ..InvoiceQuery::default()
        };
        found.push(foreign_cursor(
            "invoice.list",
            |p| gui.list_invoices(&invoices, p),
            |p| gui.list_invoices(&other, p),
        ));

        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let cli = LocalBackend::cli().unwrap();
        for name in ["proposal-one", "proposal-two"] {
            let target = gui.create_client(&client(name), None).unwrap();
            proposal(&cli, &target, name);
        }
        let proposals = ProposalQuery::default();
        let other = ProposalQuery {
            source: Some(ExternalInterface::Mcp),
            ..ProposalQuery::default()
        };
        found.push(foreign_cursor(
            "proposal.list",
            |p| {
                gui.list_proposals(&ProposalQuery {
                    page: p.clone(),
                    ..proposals.clone()
                })
            },
            |p| {
                gui.list_proposals(&ProposalQuery {
                    page: p.clone(),
                    ..other.clone()
                })
            },
        ));

        let work = tempfile::tempdir().unwrap();
        let root = work.path().join("business");
        std::fs::create_dir(&root).unwrap();
        gui.business_root_set(&UserChosenPath::new(root.canonicalize().unwrap()))
            .unwrap();
        let top = article(gui, None, "Top");
        article(gui, None, "Sibling");
        article(gui, Some(top), "Child");
        found.push(foreign_cursor(
            "kb.list",
            |p| gui.list_articles(None, p),
            |p| gui.list_articles(Some(top), p),
        ));

        timed_entry(gui, job_id);
        timed_entry(gui, job_id);
        let entries = TimeEntryQuery::default();
        let other = TimeEntryQuery {
            applied: Some(false),
            ..TimeEntryQuery::default()
        };
        found.push(foreign_cursor(
            "time_entry.list",
            |p| gui.list_time_entries(&entries, p),
            |p| gui.list_time_entries(&other, p),
        ));
        let _ = CancelToken::default();
        found
    }
}

/// The lists whose cursors carry the hash of their query (TASK-30).
#[test]
fn fr_arch_06_a_cursor_is_bound_to_its_query() {
    isolated("fr_arch_06_a_cursor_is_bound_to_its_query", |profile| {
        let outcomes = cursor_binding::outcomes(profile);
        for (list, outcome) in &outcomes {
            if matches!(*list, "job.list" | "invoice.list") {
                assert_eq!(outcome, "Err(CursorMismatch)", "{list}");
            }
        }
    });
}

/// The same case for the lists TASK-30 left on plain keyset cursors: today a
/// cursor of one query is accepted with another (plan section 6, TASK-89).
#[test]
#[ignore = "proposal, kb and time-entry cursors are not bound to their query (TASK-89 observation)"]
fn fr_arch_06_a_cursor_is_bound_to_its_query_for_every_list() {
    isolated(
        "fr_arch_06_a_cursor_is_bound_to_its_query_for_every_list",
        |profile| {
            let outcomes = cursor_binding::outcomes(profile);
            let unbound: Vec<_> = outcomes
                .iter()
                .filter(|(_, outcome)| outcome != "Err(CursorMismatch)")
                .collect();
            assert_eq!(unbound, Vec::<&(&str, String)>::new(), "{outcomes:?}");
        },
    );
}
