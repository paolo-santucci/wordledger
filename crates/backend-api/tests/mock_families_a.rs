//! The CRM, pricing, work and quote families of the mock answer through the
//! shared contract helpers only (FR-19, SP-spec M6 5.1.2).
#![cfg(feature = "mock")]

use wl_backend_api::contract::deny_hidden;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

fn id() -> RecordId {
    RecordId::from_bytes([0xee; 16])
}

fn page(limit: Option<u16>) -> PageRequest {
    PageRequest {
        limit,
        cursor: None,
    }
}

fn at() -> CivilDateTime {
    CivilDateTime::parse("2027-01-02T10:00").unwrap()
}

fn key() -> IdempotencyKey {
    IdempotencyKey("key-1".to_owned())
}

type Outcomes = Vec<(&'static str, Result<()>)>;

fn done<T>(result: Result<T>) -> Result<()> {
    result.map(drop)
}

/// Every by-id read of the four families.
fn reads(b: &MockBackend) -> Outcomes {
    vec![
        ("contact", done(b.contact(ContactId(id())))),
        ("service", done(b.service(ServiceId(id())))),
        ("price", done(b.price(PriceId(id())))),
        ("project", done(b.project(ProjectId(id())))),
        ("quote", done(b.quote(QuoteId(id())))),
        ("clone_quote", done(b.clone_quote(QuoteId(id()), None))),
    ]
}

/// Every change of one record of the four families, at revision `rev`.
fn changes(b: &MockBackend, rev: i64) -> Outcomes {
    let ex = || Execution::Unconfirmed;
    vec![
        (
            "convert_prospect",
            done(b.convert_prospect(ClientId(id()), rev)),
        ),
        (
            "archive_client",
            done(b.archive_client(ClientId(id()), rev, ex())),
        ),
        (
            "unarchive_client",
            done(b.unarchive_client(ClientId(id()), rev)),
        ),
        (
            "update_contact",
            done(b.update_contact(ContactId(id()), rev, &ContactPatch::default())),
        ),
        (
            "archive_contact",
            done(b.archive_contact(ContactId(id()), rev)),
        ),
        (
            "unarchive_contact",
            done(b.unarchive_contact(ContactId(id()), rev)),
        ),
        (
            "update_history_entry",
            done(b.update_history_entry(HistoryEntryId(id()), rev, &HistoryPatch::default())),
        ),
        (
            "update_service_group",
            done(b.update_service_group(ServiceGroupId(id()), rev, &ServiceGroupPatch::default())),
        ),
        (
            "archive_service_group",
            done(b.archive_service_group(ServiceGroupId(id()), rev)),
        ),
        (
            "unarchive_service_group",
            done(b.unarchive_service_group(ServiceGroupId(id()), rev)),
        ),
        (
            "update_service",
            done(b.update_service(ServiceId(id()), rev, &ServicePatch::default())),
        ),
        (
            "archive_service",
            done(b.archive_service(ServiceId(id()), rev)),
        ),
        (
            "unarchive_service",
            done(b.unarchive_service(ServiceId(id()), rev)),
        ),
        (
            "update_unit",
            done(b.update_unit(UnitId(id()), rev, &UnitPatch::default(), ex())),
        ),
        (
            "archive_unit",
            done(b.archive_unit(UnitId(id()), rev, ex())),
        ),
        (
            "unarchive_unit",
            done(b.unarchive_unit(UnitId(id()), rev, ex())),
        ),
        (
            "update_ratio",
            done(b.update_ratio(UnitRatioId(id()), rev, &UnitRatioPatch::default(), ex())),
        ),
        (
            "archive_ratio",
            done(b.archive_ratio(UnitRatioId(id()), rev, ex())),
        ),
        (
            "update_price",
            done(b.update_price(PriceId(id()), rev, &PricePatch::default(), ex())),
        ),
        (
            "archive_price",
            done(b.archive_price(PriceId(id()), rev, ex())),
        ),
        (
            "unarchive_price",
            done(b.unarchive_price(PriceId(id()), rev, ex())),
        ),
        (
            "update_project",
            done(b.update_project(ProjectId(id()), rev, &ProjectPatch::default())),
        ),
        (
            "complete_project",
            done(b.complete_project(ProjectId(id()), rev, at())),
        ),
        (
            "reopen_project",
            done(b.reopen_project(ProjectId(id()), rev)),
        ),
        (
            "cancel_project",
            done(b.cancel_project(ProjectId(id()), rev, ex())),
        ),
        ("complete_job", done(b.complete_job(JobId(id()), rev, at()))),
        ("reopen_job", done(b.reopen_job(JobId(id()), rev))),
        (
            "reassign_job",
            done(b.reassign_job(JobId(id()), rev, Membership::Independent)),
        ),
        ("cancel_job", done(b.cancel_job(JobId(id()), rev, ex()))),
        (
            "update_quote",
            done(b.update_quote(QuoteId(id()), rev, &QuotePatch::default())),
        ),
        (
            "decide_quote",
            done(b.decide_quote(QuoteId(id()), rev, QuoteDecision::Accept)),
        ),
        (
            "convert_quote",
            done(b.convert_quote(
                QuoteId(id()),
                rev,
                ConversionTarget::Independent,
                Some(&key()),
            )),
        ),
    ]
}

/// Every list of the four families, for one page request.
fn lists(b: &MockBackend, p: &PageRequest) -> Outcomes {
    let client = ClientId(id());
    vec![
        (
            "list_clients",
            done(b.list_clients(&ClientQuery::default(), p)),
        ),
        (
            "list_contacts",
            done(b.list_contacts(
                &ContactQuery {
                    client,
                    archived: ArchivedFilter::default(),
                },
                p,
            )),
        ),
        (
            "list_history",
            done(b.list_history(
                &HistoryQuery {
                    client,
                    open_follow_ups_only: false,
                },
                p,
            )),
        ),
        (
            "list_service_groups",
            done(b.list_service_groups(&CatalogQuery::default(), p)),
        ),
        (
            "list_services",
            done(b.list_services(&ServiceQuery::default(), p)),
        ),
        (
            "list_units",
            done(b.list_units(&CatalogQuery::default(), p)),
        ),
        (
            "list_ratios",
            done(b.list_ratios(&CatalogQuery::default(), p)),
        ),
        (
            "list_prices",
            done(b.list_prices(&PriceQuery::default(), p)),
        ),
        (
            "list_special_statuses",
            done(b.list_special_statuses(&CatalogQuery::default(), p)),
        ),
        (
            "list_projects",
            done(b.list_projects(&ProjectQuery::default(), p)),
        ),
        ("list_jobs", done(b.list_jobs(&JobQuery::default(), p))),
        (
            "list_quotes",
            done(b.list_quotes(&QuoteQuery::default(), p)),
        ),
    ]
}

fn assert_all(found: Outcomes, expected: Result<()>) {
    for (method, result) in found {
        assert_eq!(result, expected, "{method}");
    }
}

#[test]
fn fr_arch_06_mock_a_unknown_id_is_not_found() {
    let backend = MockBackend::new();
    assert_all(reads(&backend), Err(BackendError::NotFound));
    assert_all(changes(&backend, 0), Err(BackendError::NotFound));
    assert_eq!(BackendError::NotFound.code(), "NOT_FOUND");
}

#[test]
fn fr_arch_06_mock_a_stale_revision_conflicts() {
    let backend = MockBackend::new();
    backend.know(id(), 3);
    assert_all(changes(&backend, 2), Err(BackendError::Conflict));
    assert_eq!(BackendError::Conflict.code(), "REVISION_CONFLICT");
}

#[test]
fn fr_arch_06_mock_a_current_revision_reaches_the_script() {
    let backend = MockBackend::new();
    backend.know(id(), 3);
    // Nothing is queued: the guards pass and the mock has nothing to answer.
    assert_all(changes(&backend, 3), Err(BackendError::Unsupported));
    assert_all(reads(&backend), Err(BackendError::Unsupported));

    backend.queue::<ContactView>("archive_contact", Err(BackendError::Storage));
    assert_eq!(
        backend.archive_contact(ContactId(id()), 3),
        Err(BackendError::Storage)
    );
    assert_eq!(
        backend.archive_contact(ContactId(id()), 3),
        Err(BackendError::Unsupported)
    );
}

#[test]
fn fr_arch_06_mock_a_page_limit_is_refused() {
    let backend = MockBackend::new();
    let refused = Err(BackendError::InvalidRequest(RequestProblem::PageSize));
    assert_all(lists(&backend, &page(Some(501))), refused);
    assert_all(lists(&backend, &page(Some(0))), refused);
}

#[test]
fn fr_arch_06_mock_a_a_valid_page_reaches_the_script() {
    let backend = MockBackend::new();
    let found = lists(&backend, &page(Some(500)));
    for (method, result) in found {
        match method {
            "list_clients" | "list_jobs" => assert_eq!(result, Ok(()), "{method}"),
            _ => assert_eq!(result, Err(BackendError::Unsupported), "{method}"),
        }
    }
}

#[test]
fn fr_arch_06_mock_a_scripted_methods_are_not_unsupported_when_queued() {
    let backend = MockBackend::new();
    backend.queue::<WorkflowView>("workflow", Err(BackendError::Storage));
    backend.queue::<PriceResolution>("resolve_price", Err(BackendError::Storage));
    let price = PriceKey {
        client: None,
        service: ServiceId(id()),
        unit: UnitId(id()),
        currency: "EUR".to_owned(),
    };
    assert_eq!(backend.workflow(), Err(BackendError::Storage));
    assert_eq!(backend.resolve_price(&price), Err(BackendError::Storage));
    let methods: Vec<_> = backend.calls().iter().map(|call| call.method).collect();
    assert_eq!(methods, ["workflow", "resolve_price"]);
}

#[test]
fn fr_arch_06_mock_a_hidden_denial_matches_the_registry() {
    let families = [
        "client.",
        "contact.",
        "history.",
        "service_group.",
        "service.",
        "unit.",
        "ratio.",
        "price.",
        "workflow.",
        "special_status.",
        "project.",
        "job.",
        "quote.",
    ];
    let mut hidden = 0;
    for op in OperationId::ALL {
        let spec = op.spec();
        if !families.iter().any(|family| spec.code.starts_with(family)) {
            continue;
        }
        for (interface, exposure) in [
            (ExternalInterface::Cli, spec.cli),
            (ExternalInterface::Mcp, spec.mcp),
        ] {
            let denied = deny_hidden(*op, interface).is_err();
            assert_eq!(denied, exposure == Exposure::Hidden, "{}", spec.code);
            hidden += usize::from(denied);
        }
    }
    assert!(hidden > 0);
}

#[test]
fn the_four_families_are_in_the_business_contract() {
    fn families<B: CrmBackend + PricingBackend + WorkBackend + QuoteBackend>() {}
    families::<MockBackend>();
}
