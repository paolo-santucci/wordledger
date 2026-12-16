//! MC-02 and AUTH-T01: every operation, as each external caller, in the nine
//! CLI and MCP mode pairs; the MCP field allowlist, the order of checks and the
//! paging of every list.

#[path = "support/profile.rs"]
mod profile;
#[path = "support/samples.rs"]
mod samples;

use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

use profile::{Profile, isolated};
use samples::{Call, Refusal, World, sample, unknown};
use wl_backend_api::{
    AccessMode, Amount, ArchivedFilter, Backend, BackendError, CapabilityClass, CatalogQuery,
    ClientPatch, ClientQuery, ContactQuery, CrmBackend, Cursor, Execution, Exposure,
    ExternalInterface, HistoryQuery, IdempotencyKey, InvoicePeriod, JobQuery, MinimumFee,
    MinimumFeeScope, OperationId, Outcome, Page, PageRequest, Patch, PlanToken, PricePatch,
    PriceQuery, PricingBackend, ProjectQuery, QuoteBackend, QuoteQuery, RequestProblem, Result,
    ServiceQuery, UserConfirmed, WorkBackend,
};
use wl_backend_local::LocalBackend;

const MODES: [AccessMode; 3] = [
    AccessMode::Disabled,
    AccessMode::ReadOnly,
    AccessMode::ReadWrite,
];
const INTERFACES: [ExternalInterface; 2] = [ExternalInterface::Cli, ExternalInterface::Mcp];

fn exposure(op: OperationId, interface: ExternalInterface) -> Exposure {
    match interface {
        ExternalInterface::Cli => op.spec().cli,
        ExternalInterface::Mcp => op.spec().mcp,
    }
}

/// Every operation. Setting the base currency comes first: the first posted
/// record locks it.
fn operations() -> impl Iterator<Item = OperationId> {
    let first = OperationId::SettingsSetBaseCurrency;
    let others = OperationId::ALL.iter().copied();
    let sampled = others.filter(move |op| *op != first && !samples::is_exempt(*op));
    std::iter::once(first).chain(sampled)
}

/// Whether the interface offers the operation to a caller in `mode`.
fn offered(op: OperationId, interface: ExternalInterface, mode: AccessMode) -> bool {
    exposure(op, interface).permits(mode)
}

fn caller(interface: ExternalInterface) -> LocalBackend {
    let composed = match interface {
        ExternalInterface::Cli => LocalBackend::cli(),
        ExternalInterface::Mcp => LocalBackend::mcp(),
    };
    composed.expect("an external backend")
}

/// Every file of the profile with its bytes: the database, its audit trail and
/// the policy. Locks, shared memory and an empty write-ahead log, which a reader
/// creates, hold no data.
fn snapshot(directory: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(directory).unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy();
        if name.ends_with(".lock") || name.ends_with("-shm") {
            continue;
        }
        if path.is_dir() {
            found.append(&mut snapshot(&path));
            continue;
        }
        let bytes = fs::read(&path).unwrap();
        if !(name.ends_with("-wal") && bytes.is_empty()) {
            found.insert(path.clone(), bytes);
        }
    }
    found
}

/// Runs `attempt`, which must be refused with `expected` and leave every file of
/// the profile (database, audit and policy) as it was.
fn refused(
    profile: &Profile,
    expected: BackendError,
    what: &str,
    attempt: impl FnOnce() -> Result<()>,
) {
    let before = snapshot(&profile.root);
    assert_eq!(attempt(), Err(expected), "{what}");
    let after = snapshot(&profile.root);
    let changed: Vec<_> = before
        .keys()
        .chain(after.keys())
        .filter(|path| before.get(*path) != after.get(*path))
        .collect();
    assert!(
        changed.is_empty(),
        "{what}: the profile changed: {changed:?}"
    );
}

#[test]
fn every_operation_has_a_success_and_a_refusal() {
    isolated("every_operation_has_a_success_and_a_refusal", |profile| {
        let world = World::new(&profile.gui);
        for op in operations() {
            let sample = sample(op, &world);
            let code = op.code();
            // The owner is allowed everything although both interfaces are Disabled.
            match sample.success {
                // Only an external interface has a session to check.
                Call::Session => assert_eq!(op, OperationId::SessionCheck),
                Call::External(run) => assert_eq!(run(&profile.gui), Ok(()), "{code}"),
                Call::Owner(run) => assert_eq!(run(&profile.gui), Ok(()), "{code}"),
            }
            match sample.refusal {
                // Nothing in the request can be wrong; the mode matrix refuses these.
                Refusal::AccessOnly => assert!(matches!(
                    op,
                    OperationId::SessionCheck
                        | OperationId::DemoRead
                        | OperationId::WorkflowGet
                        | OperationId::FinanceToday
                        | OperationId::FxRateSuggest
                        | OperationId::NumberingList
                        | OperationId::SettingsGetBaseCurrency
                        | OperationId::IssuerGet
                        | OperationId::TemplateVariables
                        | OperationId::TemplateResolve
                        | OperationId::ValidatorStatus
                        | OperationId::ValidatorSet
                        | OperationId::FolderTemplateList
                        | OperationId::FilesRecover
                        | OperationId::FilesReconcile
                        | OperationId::FilesSweepOrphans
                )),
                Refusal::Request(Call::External(run), expected) => {
                    refused(profile, expected, code, || run(&profile.gui));
                }
                Refusal::Request(Call::Owner(run), expected) => {
                    refused(profile, expected, code, || run(&profile.gui));
                }
                Refusal::Request(Call::Session, _) => panic!("{code}: a session takes no request"),
            }
        }
    });
}

#[test]
fn every_mode_pair_follows_the_exposure_of_the_callers_own_mode() {
    isolated(
        "every_mode_pair_follows_the_exposure_of_the_callers_own_mode",
        |profile| {
            let world = World::new(&profile.gui);
            for cli_mode in MODES {
                for mcp_mode in MODES {
                    profile.set_mode(ExternalInterface::Cli, cli_mode);
                    profile.set_mode(ExternalInterface::Mcp, mcp_mode);
                    for (interface, mode) in INTERFACES.into_iter().zip([cli_mode, mcp_mode]) {
                        for op in operations() {
                            let case = format!(
                                "{} as {interface:?} in CLI {cli_mode:?}, MCP {mcp_mode:?}",
                                op.code()
                            );
                            attempt(profile, &world, op, interface, mode, &case);
                        }
                    }
                }
            }
        },
    );
}

fn attempt(
    profile: &Profile,
    world: &World,
    op: OperationId,
    interface: ExternalInterface,
    mode: AccessMode,
    case: &str,
) {
    let exposure = exposure(op, interface);
    let permitted = exposure.permits(mode);
    // Prepared by the owner before the snapshot, so the request itself is valid.
    let run: Box<dyn FnOnce() -> Result<()>> = match sample(op, world).success {
        Call::Session => Box::new(move || caller(interface).check_read_access()),
        Call::External(run) => Box::new(move || run(&caller(interface))),
        // No external backend has these methods: only the registry can offer them.
        Call::Owner(_) => {
            assert_eq!(exposure, Exposure::Hidden, "{case}");
            return;
        }
    };
    if permitted {
        assert_eq!(run(), Ok(()), "{case}");
    } else {
        refused(profile, BackendError::AccessDenied, case, run);
    }
}

/// No operation is offered to a caller whose interface is Disabled, and none
/// that changes anything to one that is Read-only. This covers the operations
/// that have no external method at all, which the two tests above cannot call.
#[test]
fn nothing_is_offered_when_disabled_and_no_write_when_read_only() {
    for op in OperationId::ALL.iter().copied() {
        let reads = matches!(
            op.spec().capability,
            CapabilityClass::Read | CapabilityClass::Export
        );
        for interface in INTERFACES {
            let case = format!("{} for {interface:?}", op.code());
            assert!(!offered(op, interface, AccessMode::Disabled), "{case}");
            assert!(
                reads || !offered(op, interface, AccessMode::ReadOnly),
                "{case} is a change offered Read-only"
            );
        }
    }
}

/// An exempt operation has no sample, so no external interface may offer it.
#[test]
fn an_exempt_operation_is_offered_to_no_external_interface() {
    assert!(!samples::EXEMPT.is_empty());
    for (op, reason) in samples::EXEMPT {
        for interface in INTERFACES {
            for mode in MODES {
                let case = format!("{} ({reason:?}) for {interface:?} in {mode:?}", op.code());
                assert!(!offered(*op, interface, mode), "{case}");
            }
        }
    }
}

#[test]
fn a_financial_field_is_refused_to_mcp_alone_or_mixed() {
    isolated(
        "a_financial_field_is_refused_to_mcp_alone_or_mixed",
        |profile| {
            let world = World::new(&profile.gui);
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
            let cli = caller(ExternalInterface::Cli);
            let mcp = caller(ExternalInterface::Mcp);
            let money = || Amount {
                currency: "EUR".into(),
                amount: "10.00".into(),
            };
            let fee = || MinimumFee {
                amount: money(),
                scope: MinimumFeeScope::Job,
            };
            type Edit<'a, T> = &'a dyn Fn(&mut T);
            let new_fields: [Edit<wl_backend_api::NewClient>; 5] = [
                &|r| r.currency = Some("EUR".into()),
                &|r| r.minimum_fee = Some(fee()),
                &|r| r.invoice_threshold = Some(money()),
                &|r| r.invoice_period = Some(InvoicePeriod::Monthly),
                &|r| r.payment_terms_days = Some(30),
            ];
            let patch_fields: [Edit<ClientPatch>; 5] = [
                &|p| p.currency = Some("EUR".into()),
                &|p| p.minimum_fee = Patch::Set(fee()),
                &|p| p.invoice_threshold = Patch::Set(money()),
                &|p| p.invoice_period = Patch::Set(InvoicePeriod::Monthly),
                &|p| p.payment_terms_days = Patch::Set(30),
            ];
            let client = world.client();

            for (index, edit) in new_fields.iter().enumerate() {
                let mut alone = samples::new_client("Synthetic financial");
                edit(&mut alone);
                let mut mixed = alone.clone();
                mixed.notes = Some("allowed".into());
                for request in [alone, mixed] {
                    let case = format!("client.create, financial field {index}");
                    refused(profile, BackendError::AccessDenied, &case, || {
                        mcp.create_client(&request, None).map(drop)
                    });
                    assert!(cli.create_client(&request, None).is_ok(), "{case}");
                }
            }
            for (index, edit) in patch_fields.iter().enumerate() {
                let mut alone = ClientPatch::default();
                edit(&mut alone);
                let mut mixed = alone.clone();
                mixed.name = Some("Synthetic renamed".into());
                for patch in [alone, mixed] {
                    let case = format!("client.update, financial field {index}");
                    let revision = profile.gui.client(client.id).unwrap().revision;
                    refused(profile, BackendError::AccessDenied, &case, || {
                        mcp.update_client(client.id, revision, &patch).map(drop)
                    });
                    assert!(
                        cli.update_client(client.id, revision, &patch).is_ok(),
                        "{case}"
                    );
                }
            }
        },
    );
}

/// Each request breaks two of the ordered checks and reports the earlier:
/// access 3, shape 2, existence 4, revision 6, confirmation 9, validation 5.
#[test]
fn a_request_breaking_two_checks_reports_the_earlier() {
    isolated(
        "a_request_breaking_two_checks_reports_the_earlier",
        |profile| {
            let world = World::new(&profile.gui);
            let client = world.client();
            let stale = client.revision + 1;
            let bad_key = IdempotencyKey("not a key".into());
            let bad_token = PlanToken("not a token".into());
            let invalid = ClientPatch {
                name: Some(String::new()),
                ..ClientPatch::default()
            };
            let no_name = samples::new_client("");
            let cli = caller(ExternalInterface::Cli);
            let shape = BackendError::InvalidRequest;

            refused(profile, BackendError::AccessDenied, "access, shape", || {
                cli.create_client(&no_name, Some(&bad_key)).map(drop)
            });
            refused(
                profile,
                BackendError::AccessDenied,
                "access, existence",
                || cli.client(unknown()).map(drop),
            );

            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            refused(
                profile,
                shape(RequestProblem::IdempotencyKey),
                "shape, validation",
                || cli.create_client(&no_name, Some(&bad_key)).map(drop),
            );
            refused(
                profile,
                shape(RequestProblem::PlanToken),
                "shape, existence",
                || {
                    cli.archive_client(unknown(), 0, Execution::Confirm(bad_token.clone()))
                        .map(drop)
                },
            );
            refused(
                profile,
                BackendError::NotFound,
                "existence, revision",
                || cli.update_client(unknown(), stale, &invalid).map(drop),
            );
            refused(
                profile,
                BackendError::NotFound,
                "existence, confirmation",
                || {
                    cli.archive_client(unknown(), stale, Execution::Unconfirmed)
                        .map(drop)
                },
            );
            refused(
                profile,
                BackendError::Conflict,
                "revision, confirmation",
                || {
                    cli.archive_client(client.id, stale, Execution::Unconfirmed)
                        .map(drop)
                },
            );
            refused(
                profile,
                BackendError::Conflict,
                "revision, validation",
                || cli.update_client(client.id, stale, &invalid).map(drop),
            );
        },
    );
}

#[test]
fn confirmation_is_reported_before_validation() {
    isolated("confirmation_is_reported_before_validation", |profile| {
        let world = World::new(&profile.gui);
        let price = world.new_price("-1");
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let cli = caller(ExternalInterface::Cli);

        refused(
            profile,
            BackendError::ConfirmationRequired,
            "confirmation, validation",
            || {
                cli.create_price(&price, None, Execution::Unconfirmed)
                    .map(drop)
            },
        );

        let mut orphan = price.clone();
        orphan.service = unknown();
        refused(
            profile,
            BackendError::NotFound,
            "existence, confirmation",
            || {
                cli.create_price(&orphan, None, Execution::Unconfirmed)
                    .map(drop)
            },
        );

        let request = world.new_price("0.1");
        let Ok(Outcome::Applied(stored)) =
            profile
                .gui
                .create_price(&request, None, Execution::Owner(UserConfirmed::by_owner()))
        else {
            panic!("the price was not created");
        };
        let invalid = PricePatch {
            unit_price: Some("-1".into()),
        };
        let update = |revision| {
            cli.update_price(stored.id, revision, &invalid, Execution::Unconfirmed)
                .map(drop)
        };
        refused(
            profile,
            BackendError::Conflict,
            "revision, confirmation, validation",
            || update(stored.revision + 1),
        );
        refused(
            profile,
            BackendError::ConfirmationRequired,
            "confirmation, validation of an update",
            || update(stored.revision),
        );
    });
}

/// Lists one list operation; only the number of rows and the cursor matter.
type List<'a> = Box<dyn Fn(&PageRequest) -> Result<(usize, Option<Cursor>)> + 'a>;

fn counted<T>(page: Result<Page<T>>) -> Result<(usize, Option<Cursor>)> {
    page.map(|page| (page.rows.len(), page.next))
}

fn request(limit: Option<u16>, cursor: Option<Cursor>) -> PageRequest {
    PageRequest { limit, cursor }
}

/// Every list operation over `backend`; contacts and history are those of
/// `client`.
fn lists<'a>(
    backend: &'a LocalBackend,
    client: wl_backend_api::ClientId,
) -> Vec<(OperationId, List<'a>)> {
    let all = ArchivedFilter::All;
    let catalog = CatalogQuery { archived: all };
    vec![
        (
            OperationId::ClientList,
            Box::new(move |p| counted(backend.list_clients(&ClientQuery::default(), p))),
        ),
        (
            OperationId::ContactList,
            Box::new(move |p| {
                let query = ContactQuery {
                    client,
                    archived: all,
                };
                counted(backend.list_contacts(&query, p))
            }),
        ),
        (
            OperationId::HistoryList,
            Box::new(move |p| {
                let query = HistoryQuery {
                    client,
                    open_follow_ups_only: false,
                };
                counted(backend.list_history(&query, p))
            }),
        ),
        (
            OperationId::ServiceGroupList,
            Box::new({
                let catalog = catalog.clone();
                move |p| counted(backend.list_service_groups(&catalog, p))
            }),
        ),
        (
            OperationId::ServiceList,
            Box::new(move |p| counted(backend.list_services(&ServiceQuery::default(), p))),
        ),
        (
            OperationId::UnitList,
            Box::new({
                let catalog = catalog.clone();
                move |p| counted(backend.list_units(&catalog, p))
            }),
        ),
        (
            OperationId::RatioList,
            Box::new({
                let catalog = catalog.clone();
                move |p| counted(backend.list_ratios(&catalog, p))
            }),
        ),
        (
            OperationId::PriceList,
            Box::new(move |p| counted(backend.list_prices(&PriceQuery::default(), p))),
        ),
        (
            OperationId::SpecialStatusList,
            Box::new(move |p| counted(backend.list_special_statuses(&catalog, p))),
        ),
        (
            OperationId::ProjectList,
            Box::new(move |p| counted(backend.list_projects(&ProjectQuery::default(), p))),
        ),
        (
            OperationId::JobList,
            Box::new(move |p| counted(backend.list_jobs(&JobQuery::default(), p))),
        ),
        (
            OperationId::QuoteList,
            Box::new(move |p| counted(backend.list_quotes(&QuoteQuery::default(), p))),
        ),
    ]
}

/// The page sizes met walking a list to its end.
fn walk(list: &List, limit: Option<u16>) -> Vec<usize> {
    let mut sizes = Vec::new();
    let mut cursor = None;
    loop {
        let (rows, next) = list(&request(limit, cursor)).unwrap();
        sizes.push(rows);
        match next {
            Some(next) => cursor = Some(next),
            None => return sizes,
        }
    }
}

#[test]
fn every_list_is_empty_bounded_and_pageable() {
    isolated("every_list_is_empty_bounded_and_pageable", |profile| {
        let world = World::new(&profile.gui);
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
        let cli = caller(ExternalInterface::Cli);

        for (op, list) in lists(&cli, unknown()) {
            // Contacts and history belong to a client, which does not exist yet.
            if !matches!(op, OperationId::ContactList | OperationId::HistoryList) {
                assert_eq!(
                    list(&PageRequest::default()),
                    Ok((0, None)),
                    "{}",
                    op.code()
                );
            }
        }
        let client = world.client().id;
        for (op, list) in lists(&cli, client) {
            assert_eq!(
                list(&PageRequest::default()).map(|p| p.0).map(|n| n.min(1)),
                Ok(usize::from(op == OperationId::ClientList)),
                "{}",
                op.code()
            );
        }

        // Three records of every kind; the client above is one of the clients.
        for _ in 0..3 {
            world.one_of_each(client);
        }
        let problem = BackendError::InvalidRequest;
        let mut foreign: Option<Cursor> = None;
        for (op, list) in lists(&cli, client) {
            let code = op.code();
            let total: usize = walk(&list, None).iter().sum();
            assert!(total >= 3, "{code}: {total} rows");
            let sizes = walk(&list, Some(2));
            assert_eq!(sizes.len(), total.div_ceil(2), "{code}");
            assert_eq!(sizes.iter().sum::<usize>(), total, "{code}");
            for limit in [0, 501] {
                let bounded = list(&request(Some(limit), None));
                assert_eq!(bounded, Err(problem(RequestProblem::PageSize)), "{code}");
            }
            assert!(list(&request(Some(500), None)).is_ok(), "{code}");
            let own = list(&request(Some(1), None))
                .unwrap()
                .1
                .expect("a next page");
            let mut bad = vec![Cursor("tampered".into()), Cursor(format!("{}x", own.0))];
            bad.extend(foreign.replace(own));
            for cursor in bad {
                let answer = list(&request(None, Some(cursor.clone())));
                assert_eq!(
                    answer,
                    Err(problem(RequestProblem::Cursor)),
                    "{code}: {cursor:?}"
                );
            }
        }
    });
}

#[test]
fn two_hundred_and_fifty_jobs_page_by_the_default_size() {
    isolated(
        "two_hundred_and_fifty_jobs_page_by_the_default_size",
        |profile| {
            let world = World::new(&profile.gui);
            let client = world.client().id;
            for _ in 0..250 {
                world.job(client);
            }
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
            let cli = caller(ExternalInterface::Cli);
            let jobs: List = Box::new(|p| counted(cli.list_jobs(&JobQuery::default(), p)));

            assert_eq!(walk(&jobs, None), [100, 100, 50]);
            assert_eq!(cli.read_demo().map(|demo| demo.revision), Ok(0));
        },
    );
}
