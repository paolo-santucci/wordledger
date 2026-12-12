//! Quotations and their conversion into work.

use wl_application::quotes;
use wl_backend_api::{
    ConversionTarget, ConversionView, IdempotencyKey, NewQuote, OperationId, Page, PageRequest,
    QuoteDecision, QuoteId, QuotePatch, QuoteQuery, QuoteRow, QuoteView, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_quotes(
    backend: &LocalBackend,
    q: &QuoteQuery,
    p: &PageRequest,
) -> Result<Page<QuoteRow>> {
    quotes::list_quotes(&runner(backend, OperationId::QuoteList)?, q, p)
}

pub(crate) fn quote(backend: &LocalBackend, id: QuoteId) -> Result<QuoteView> {
    quotes::quote(&runner(backend, OperationId::QuoteGet)?, id)
}

pub(crate) fn create_quote(
    backend: &LocalBackend,
    r: &NewQuote,
    key: Option<&IdempotencyKey>,
) -> Result<QuoteView> {
    quotes::create_quote(&runner(backend, OperationId::QuoteCreate)?, r, key)
}

pub(crate) fn update_quote(
    backend: &LocalBackend,
    id: QuoteId,
    rev: i64,
    p: &QuotePatch,
) -> Result<QuoteView> {
    quotes::update_quote(&runner(backend, OperationId::QuoteUpdate)?, id, rev, p)
}

pub(crate) fn decide_quote(
    backend: &LocalBackend,
    id: QuoteId,
    rev: i64,
    d: QuoteDecision,
) -> Result<QuoteView> {
    quotes::decide_quote(&runner(backend, OperationId::QuoteDecide)?, id, rev, d)
}

pub(crate) fn clone_quote(
    backend: &LocalBackend,
    id: QuoteId,
    key: Option<&IdempotencyKey>,
) -> Result<QuoteView> {
    quotes::clone_quote(&runner(backend, OperationId::QuoteClone)?, id, key)
}

pub(crate) fn convert_quote(
    backend: &LocalBackend,
    id: QuoteId,
    rev: i64,
    to: ConversionTarget,
    key: Option<&IdempotencyKey>,
) -> Result<ConversionView> {
    let runner = runner(backend, OperationId::QuoteConvert)?;
    quotes::convert_quote(&runner, id, rev, to, key)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::io::Write as _;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    use wl_application::{DatasetFiles, ProfileCatalog};
    use wl_backend_api::{
        BackendError, BusinessSettingsAdmin, CivilDate, ClientId, ClientView, ContactView,
        ConversionKind, ConversionTarget, ConversionView, CrmBackend, Execution, ExternalInterface,
        FieldError, FieldId, FieldReason, IdempotencyKey, ItemPricing, JobId, JobView, NewClient,
        NewContact, NewPrice, NewQuote, NewService, NewServiceGroup, NewUnit, NewUnitRatio,
        OpenQuoteStatus, Outcome, PageRequest, PartyKind, Patch, PriceId, PriceQuery,
        PricingBackend, PricingMode, QuoteBackend, QuoteDecision, QuoteId, QuoteItemId,
        QuoteItemInput, QuotePatch, QuoteQuery, QuoteStatus, QuoteView, RateChoice, RecordId,
        Result, RuleViolation, ServiceGroupId, ServiceId, UnitConversion, UnitId, UnitKind,
        UnitRatioId, UserConfirmed, WorkBackend, WorkStatus, WorkflowMode,
    };
    use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, SqliteProfileCatalog};

    use super::super::test_support::Profile;

    fn database(profile: &Profile) -> PathBuf {
        let root = profile.external(ExternalInterface::Cli).root;
        let active = SqliteProfileCatalog::new(&root).active().unwrap().unwrap();
        active.location.database()
    }

    /// Every table of the dataset, as exported.
    fn dump(profile: &Profile) -> BTreeMap<String, String> {
        let root = profile.external(ExternalInterface::Cli).root;
        let active = SqliteProfileCatalog::new(&root).active().unwrap().unwrap();
        let out = tempfile::tempdir().unwrap();
        let snapshot = out.path().join("snapshot.sqlite");
        SqliteDatasetFiles
            .snapshot(&active.location, &snapshot)
            .unwrap();
        SqliteDatasetFiles
            .export(&snapshot, out.path(), SUPPORTED_SCHEMA)
            .unwrap();
        fs::read_dir(out.path().join("export/csv"))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().into_string().unwrap();
                (name, fs::read_to_string(entry.path()).unwrap())
            })
            .collect()
    }

    fn sqlite3(profile: &Profile, input: &str) -> String {
        let mut child = Command::new("sqlite3")
            .arg("-bail")
            .arg(database(profile))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("sqlite3 is missing");
        let mut stdin = child.stdin.take().unwrap();
        stdin.write_all(input.as_bytes()).unwrap();
        drop(stdin);
        let output = child.wait_with_output().unwrap();
        assert!(output.status.success());
        String::from_utf8(output.stdout).unwrap()
    }

    /// Actions of the business audit rows, oldest first, apart from the code
    /// allocations that accompany a create.
    fn audits(profile: &Profile) -> Vec<String> {
        dump(profile)["audit_event.csv"]
            .lines()
            .skip(1)
            .map(|line| line.split(',').collect::<Vec<_>>())
            .filter(|fields| fields[3] == "business" && fields[4] != "code.allocate")
            .map(|fields| fields[4].to_owned())
            .collect()
    }

    /// Runs a mutation and checks it left exactly one business audit row.
    fn audited<T>(profile: &Profile, action: &str, run: impl FnOnce() -> Result<T>) -> T {
        let mut expected = audits(profile);
        let done = run().unwrap();
        expected.push(action.to_owned());
        assert_eq!(audits(profile), expected);
        done
    }

    /// Runs a call and checks that nothing at all was written.
    fn untouched<T>(profile: &Profile, run: impl FnOnce() -> T) -> T {
        let before = dump(profile);
        let done = run();
        assert_eq!(dump(profile), before);
        done
    }

    fn refused<T: std::fmt::Debug>(
        profile: &Profile,
        expected: BackendError,
        run: impl FnOnce() -> Result<T>,
    ) {
        assert_eq!(untouched(profile, run).unwrap_err(), expected);
    }

    fn rule<T: std::fmt::Debug>(
        profile: &Profile,
        violation: RuleViolation,
        run: impl FnOnce() -> Result<T>,
    ) {
        refused(profile, BackendError::Rule(violation), run);
    }

    fn invalid<T: std::fmt::Debug>(
        profile: &Profile,
        field: FieldId,
        reason: FieldReason,
        run: impl FnOnce() -> Result<T>,
    ) {
        let expected = BackendError::Validation(FieldError { field, reason });
        refused(profile, expected, run);
    }

    fn owner() -> Execution {
        Execution::Owner(UserConfirmed::by_owner())
    }

    fn applied<T: std::fmt::Debug>(outcome: Result<Outcome<T>>) -> T {
        match outcome.unwrap() {
            Outcome::Applied(value) => value,
            Outcome::Planned(plan) => panic!("only planned: {plan:?}"),
        }
    }

    fn unknown() -> RecordId {
        RecordId::from_bytes([9; 16])
    }

    fn date(text: &str) -> CivilDate {
        CivilDate::parse(text).unwrap()
    }

    fn key(text: &str) -> IdempotencyKey {
        IdempotencyKey(text.into())
    }

    fn party(profile: &Profile, kind: PartyKind) -> ClientView {
        let request = NewClient {
            kind,
            name: "Synthetic".into(),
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
        };
        profile.gui.create_client(&request, None).unwrap()
    }

    fn client(profile: &Profile) -> ClientId {
        party(profile, PartyKind::Client).id
    }

    fn contact(profile: &Profile, client: ClientId) -> ContactView {
        let request = NewContact {
            client,
            salutation: None,
            name: "Contact".into(),
            role: None,
            notes: None,
            emails: Vec::new(),
            phones: Vec::new(),
        };
        profile.gui.create_contact(&request, None).unwrap()
    }

    struct Catalogue {
        group: ServiceGroupId,
        service: ServiceId,
        unit: UnitId,
        price: PriceId,
        ratio: UnitRatioId,
    }

    /// A service priced at 0.12 EUR a word, and 250 words to the page.
    fn catalogue(profile: &Profile) -> Catalogue {
        let gui = &profile.gui;
        let group = NewServiceGroup {
            parent: None,
            name: "Group".into(),
        };
        let group = gui.create_service_group(&group, None).unwrap().id;
        let service = NewService {
            group,
            name: "Service".into(),
            service_type: "translation".into(),
            source_language: None,
            target_language: None,
        };
        let service = gui.create_service(&service, None).unwrap().id;
        let [unit, page] =
            [(UnitKind::Words, "word"), (UnitKind::Pages, "page")].map(|(kind, name)| {
                let unit = NewUnit {
                    kind,
                    name: name.into(),
                };
                applied(gui.create_unit(&unit, None, owner())).id
            });
        let ratio = NewUnitRatio {
            from: page,
            to: unit,
            ratio: "250".into(),
        };
        let ratio = applied(gui.create_ratio(&ratio, None, owner())).id;
        let price = NewPrice {
            client: None,
            service,
            unit,
            currency: "EUR".into(),
            unit_price: "0.12".into(),
        };
        let price = applied(gui.create_price(&price, None, owner())).id;
        Catalogue {
            group,
            service,
            unit,
            price,
            ratio,
        }
    }

    fn flat(total: &str) -> ItemPricing {
        ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual(total.into()),
        }
    }

    /// Four pages, priced per word at the list price.
    fn per_word(catalogue: &Catalogue) -> ItemPricing {
        ItemPricing {
            mode: PricingMode::PerUnit,
            unit: Some(catalogue.unit),
            quantity: None,
            conversion: Some(UnitConversion {
                ratio: catalogue.ratio,
                source_quantity: "4".into(),
            }),
            rate: RateChoice::Resolve,
        }
    }

    fn item(name: &str, pricing: ItemPricing) -> QuoteItemInput {
        QuoteItemInput {
            id: None,
            name: name.into(),
            service_group: None,
            service: None,
            pricing: Some(pricing),
            notes: None,
        }
    }

    fn priced(catalogue: &Catalogue) -> QuoteItemInput {
        QuoteItemInput {
            service_group: Some(catalogue.group),
            service: Some(catalogue.service),
            notes: Some("Two\r\nlines".into()),
            ..item("Manual", per_word(catalogue))
        }
    }

    fn kept(id: QuoteItemId, name: &str) -> QuoteItemInput {
        QuoteItemInput {
            id: Some(id),
            name: name.into(),
            service_group: None,
            service: None,
            pricing: None,
            notes: None,
        }
    }

    fn new_quote(client: ClientId, items: Vec<QuoteItemInput>) -> NewQuote {
        NewQuote {
            client,
            contact: None,
            title: "Website".into(),
            currency: None,
            requested_on: None,
            answered_on: None,
            notes: None,
            items,
        }
    }

    fn quote(profile: &Profile, client: ClientId, items: Vec<QuoteItemInput>) -> QuoteView {
        let request = new_quote(client, items);
        profile.gui.create_quote(&request, None).unwrap()
    }

    fn decided(profile: &Profile, quote: &QuoteView, decision: QuoteDecision) -> QuoteView {
        profile
            .gui
            .decide_quote(quote.id, quote.revision, decision)
            .unwrap()
    }

    fn accepted(profile: &Profile, client: ClientId, items: Vec<QuoteItemInput>) -> QuoteView {
        let made = quote(profile, client, items);
        decided(profile, &made, QuoteDecision::Accept)
    }

    fn one_item() -> Vec<QuoteItemInput> {
        vec![item("One", flat("10"))]
    }

    fn replaced(items: Vec<QuoteItemInput>) -> QuotePatch {
        QuotePatch {
            items: Some(items),
            ..QuotePatch::default()
        }
    }

    fn moved_to(status: OpenQuoteStatus) -> QuotePatch {
        QuotePatch {
            status: Some(status),
            ..QuotePatch::default()
        }
    }

    fn retitled() -> QuotePatch {
        QuotePatch {
            title: Some("Renamed".into()),
            ..QuotePatch::default()
        }
    }

    fn set_mode(profile: &Profile, mode: WorkflowMode) {
        let revision = profile.gui.workflow().unwrap().revision;
        profile.gui.set_workflow_mode(mode, revision).unwrap();
    }

    fn into_project() -> ConversionTarget {
        ConversionTarget::Project { name: None }
    }

    fn convert(
        profile: &Profile,
        quote: &QuoteView,
        to: ConversionTarget,
    ) -> Result<ConversionView> {
        profile
            .gui
            .convert_quote(quote.id, quote.revision, to, None)
    }

    fn jobs(profile: &Profile, ids: &[JobId]) -> Vec<JobView> {
        ids.iter().map(|id| profile.gui.job(*id).unwrap()).collect()
    }

    fn read(profile: &Profile, id: QuoteId) -> QuoteView {
        profile.gui.quote(id).unwrap()
    }

    fn archive_service(profile: &Profile, id: ServiceId) {
        let revision = profile.gui.service(id).unwrap().revision;
        profile.gui.archive_service(id, revision).unwrap();
    }

    #[test]
    fn a_quote_is_created_read_and_listed() {
        let profile = Profile::new();
        let prospect = party(&profile, PartyKind::Prospect).id;
        let listed_prices = catalogue(&profile);
        let request = NewQuote {
            contact: Some(contact(&profile, prospect).id),
            requested_on: Some(date("2026-03-10")),
            answered_on: Some(date("2026-03-10")),
            notes: Some("Note".into()),
            ..new_quote(
                prospect,
                vec![priced(&listed_prices), item("Extra", flat("5.50"))],
            )
        };

        let made = audited(&profile, "quote.create", || {
            profile.gui.create_quote(&request, Some(&key("create")))
        });
        let again = untouched(&profile, || {
            profile.gui.create_quote(&request, Some(&key("create")))
        });
        let got = untouched(&profile, || profile.gui.quote(made.id)).unwrap();
        let page = untouched(&profile, || {
            profile
                .gui
                .list_quotes(&QuoteQuery::default(), &PageRequest::default())
        })
        .unwrap();

        assert_eq!(again.unwrap(), made);
        assert_eq!(got, made);
        assert_eq!(made.code, "QT-000001");
        assert_eq!(made.status.value, Some(QuoteStatus::Unknown));
        assert_eq!(made.currency, "EUR");
        assert_eq!(made.total.amount, "125.50");
        assert_eq!(made.conversion, None);
        assert_eq!(made.cloned_from, None);
        let positions: Vec<_> = made.items.iter().map(|item| item.position).collect();
        assert_eq!(positions, [1, 2]);
        assert_eq!(made.items[0].notes, request.items[0].notes);
        assert_eq!(made.items[0].pricing.quantity, "1000");
        assert_eq!(page.rows.len(), 1);
        assert_eq!(page.rows[0].total, made.total);
        assert_eq!(page.next, None);
    }

    #[test]
    fn quotes_are_listed_in_pages_and_filtered() {
        let profile = Profile::new();
        let [first, second] = [client(&profile), client(&profile)];
        let one = quote(&profile, first, Vec::new());
        let two = accepted(&profile, second, Vec::new());
        let list = |query: &QuoteQuery, page: &PageRequest| {
            untouched(&profile, || profile.gui.list_quotes(query, page))
        };
        let mut page = PageRequest {
            limit: Some(1),
            cursor: None,
        };

        let head = list(&QuoteQuery::default(), &page).unwrap();
        page.cursor = head.next.clone();
        let tail = list(&QuoteQuery::default(), &page).unwrap();
        let of_client = QuoteQuery {
            client: Some(second),
            status: None,
        };
        let unknown_status = QuoteQuery {
            client: None,
            status: Some(QuoteStatus::Unknown),
        };

        assert_eq!(head.rows[0].id, one.id);
        assert_eq!(tail.rows[0].id, two.id);
        assert_eq!(tail.next, None);
        let all = PageRequest::default();
        assert_eq!(list(&of_client, &all).unwrap().rows[0].id, two.id);
        assert_eq!(list(&unknown_status, &all).unwrap().rows.len(), 1);
        let oversize = PageRequest {
            limit: Some(501),
            cursor: None,
        };
        assert_eq!(
            list(&QuoteQuery::default(), &oversize).unwrap_err().code(),
            "INVALID_REQUEST"
        );
        let missing = QuoteId(unknown());
        refused(&profile, BackendError::NotFound, || {
            profile.gui.quote(missing)
        });
    }

    #[test]
    fn the_total_is_the_item_sum_and_201_items_are_refused() {
        let profile = Profile::new();
        let owned_by = client(&profile);
        let many = |count: usize| vec![item("Item", flat("0.01")); count];

        for (count, total) in [(0, "0.00"), (1, "0.01"), (200, "2.00")] {
            let made = quote(&profile, owned_by, many(count));
            assert_eq!(made.items.len(), count);
            assert_eq!(made.total.amount, total);
        }

        let request = new_quote(owned_by, many(201));
        invalid(&profile, FieldId::QuoteItems, FieldReason::TooLong, || {
            profile.gui.create_quote(&request, None)
        });
        let made = quote(&profile, owned_by, Vec::new());
        invalid(&profile, FieldId::QuoteItems, FieldReason::TooLong, || {
            let patch = replaced(many(201));
            profile.gui.update_quote(made.id, made.revision, &patch)
        });
    }

    #[test]
    fn a_new_quote_that_breaks_a_rule_is_refused() {
        let profile = Profile::new();
        let owned_by = client(&profile);
        let other = contact(&profile, client(&profile)).id;
        let gone = party(&profile, PartyKind::Client);
        applied(profile.gui.archive_client(gone.id, gone.revision, owner()));
        let create =
            |request: NewQuote| move |profile: &Profile| profile.gui.create_quote(&request, None);
        let base = || new_quote(owned_by, one_item());
        let check = |expected: BackendError, request: NewQuote| {
            refused(&profile, expected, || create(request)(&profile));
        };
        let field = |field, reason| BackendError::Validation(FieldError { field, reason });

        check(
            BackendError::NotFound,
            new_quote(ClientId(unknown()), Vec::new()),
        );
        check(
            BackendError::Rule(RuleViolation::ArchivedReference),
            new_quote(gone.id, Vec::new()),
        );
        check(
            BackendError::Rule(RuleViolation::ClientMismatch),
            NewQuote {
                contact: Some(other),
                ..base()
            },
        );
        check(
            field(FieldId::QuoteTitle, FieldReason::Required),
            NewQuote {
                title: " ".into(),
                ..base()
            },
        );
        check(
            field(FieldId::QuoteAnsweredOn, FieldReason::DateOrder),
            NewQuote {
                requested_on: Some(date("2026-03-10")),
                answered_on: Some(date("2026-03-09")),
                ..base()
            },
        );
        check(
            field(FieldId::QuoteItems, FieldReason::Required),
            new_quote(
                owned_by,
                vec![QuoteItemInput {
                    pricing: None,
                    ..item("One", flat("1"))
                }],
            ),
        );
        check(
            field(FieldId::QuoteItems, FieldReason::ExcessScale),
            new_quote(owned_by, vec![item("One", flat("1.005"))]),
        );
        check(
            BackendError::NotFound,
            new_quote(owned_by, vec![kept(QuoteItemId(unknown()), "One")]),
        );
    }

    #[test]
    fn an_update_replaces_the_ordered_items_and_keeps_snapshots() {
        let profile = Profile::new();
        let listed_prices = catalogue(&profile);
        let made = quote(
            &profile,
            client(&profile),
            vec![
                priced(&listed_prices),
                item("Dropped", flat("2")),
                item("Last", flat("3")),
            ],
        );
        let [first, dropped, last] = [0, 1, 2].map(|at| made.items[at].id);
        let list = profile.gui.price(listed_prices.price).unwrap();
        let dearer = wl_backend_api::PricePatch {
            unit_price: Some("0.5".into()),
        };
        applied(
            profile
                .gui
                .update_price(list.id, list.revision, &dearer, owner()),
        );
        let mut same = priced(&listed_prices);
        same.id = Some(first);
        same.pricing = None;
        let patch = replaced(vec![
            kept(last, "Now first"),
            item("Added", flat("4")),
            same,
        ]);

        let changed = audited(&profile, "quote.update", || {
            profile.gui.update_quote(made.id, made.revision, &patch)
        });

        let names: Vec<_> = changed
            .items
            .iter()
            .map(|item| item.name.as_str())
            .collect();
        assert_eq!(names, ["Now first", "Added", "Manual"]);
        assert_eq!(changed.items[0].id, last);
        assert_eq!(changed.items[2].id, first);
        assert_eq!(changed.items[2].pricing, made.items[0].pricing);
        assert!(changed.items.iter().all(|item| item.id != dropped));
        assert_eq!(changed.total.amount, "127.00");
        assert_eq!(read(&profile, made.id), changed);
        refused(&profile, BackendError::Conflict, || {
            profile
                .gui
                .update_quote(made.id, made.revision, &retitled())
        });
        let twice = replaced(vec![kept(first, "A"), kept(first, "B")]);
        invalid(
            &profile,
            FieldId::QuoteItems,
            FieldReason::Duplicate,
            || profile.gui.update_quote(made.id, changed.revision, &twice),
        );
        refused(&profile, BackendError::NotFound, || {
            let gone = replaced(vec![kept(dropped, "Back")]);
            profile.gui.update_quote(made.id, changed.revision, &gone)
        });
    }

    #[test]
    fn an_update_of_the_header_checks_dates_and_the_contact() {
        let profile = Profile::new();
        let owned_by = client(&profile);
        let request = NewQuote {
            requested_on: Some(date("2026-03-10")),
            ..new_quote(owned_by, one_item())
        };
        let made = profile.gui.create_quote(&request, None).unwrap();
        let other = contact(&profile, client(&profile)).id;
        let update = |patch: &QuotePatch| profile.gui.update_quote(made.id, made.revision, patch);

        invalid(
            &profile,
            FieldId::QuoteAnsweredOn,
            FieldReason::DateOrder,
            || {
                update(&QuotePatch {
                    answered_on: Patch::Set(date("2026-03-09")),
                    ..QuotePatch::default()
                })
            },
        );
        rule(&profile, RuleViolation::ClientMismatch, || {
            update(&QuotePatch {
                contact: Patch::Set(other),
                ..QuotePatch::default()
            })
        });
        let changed = update(&QuotePatch {
            requested_on: Patch::Clear,
            status: Some(OpenQuoteStatus::Corrected),
            ..retitled()
        })
        .unwrap();
        assert_eq!(changed.title, "Renamed");
        assert_eq!(changed.requested_on, None);
        assert_eq!(changed.status.value, Some(QuoteStatus::Corrected));
        assert_eq!(changed.items, made.items);
    }

    #[test]
    fn a_decision_locks_the_items_until_the_quote_returns_to_received() {
        let profile = Profile::new();
        let made = quote(&profile, client(&profile), one_item());

        let refused_by_client = audited(&profile, "quote.decide", || {
            profile
                .gui
                .decide_quote(made.id, made.revision, QuoteDecision::Reject)
        });
        rule(&profile, RuleViolation::QuoteNotEditable, || {
            let patch = replaced(Vec::new());
            profile
                .gui
                .update_quote(made.id, refused_by_client.revision, &patch)
        });
        let agreed = decided(&profile, &refused_by_client, QuoteDecision::Accept);

        assert_eq!(refused_by_client.status.value, Some(QuoteStatus::Rejected));
        assert_eq!(agreed.status.value, Some(QuoteStatus::Accepted));
        refused(&profile, BackendError::Conflict, || {
            profile
                .gui
                .decide_quote(made.id, made.revision, QuoteDecision::Reject)
        });
        let update = |patch: QuotePatch| profile.gui.update_quote(made.id, agreed.revision, &patch);
        rule(&profile, RuleViolation::QuoteNotEditable, || {
            update(replaced(Vec::new()))
        });
        rule(&profile, RuleViolation::InvalidTransition, || {
            update(moved_to(OpenQuoteStatus::Corrected))
        });
        let header = update(retitled()).unwrap();
        assert_eq!(header.status.value, Some(QuoteStatus::Accepted));

        let reopened = profile
            .gui
            .update_quote(
                made.id,
                header.revision,
                &QuotePatch {
                    status: Some(OpenQuoteStatus::Received),
                    ..replaced(Vec::new())
                },
            )
            .unwrap();
        assert_eq!(reopened.status.value, Some(QuoteStatus::Received));
        assert!(reopened.items.is_empty());
    }

    #[test]
    fn an_accepted_quote_becomes_a_project_and_one_job_per_item() {
        let profile = Profile::new();
        let owned_by = client(&profile);
        let listed_prices = catalogue(&profile);
        let person = contact(&profile, owned_by).id;
        let request = NewQuote {
            contact: Some(person),
            ..new_quote(
                owned_by,
                vec![priced(&listed_prices), item("Extra", flat("5"))],
            )
        };
        let made = profile.gui.create_quote(&request, None).unwrap();
        let agreed = decided(&profile, &made, QuoteDecision::Accept);
        // Archived price, unit and ratio do not block a copied snapshot.
        let price = profile.gui.price(listed_prices.price).unwrap();
        applied(profile.gui.archive_price(price.id, price.revision, owner()));
        let ratio = profile
            .gui
            .list_ratios(&Default::default(), &PageRequest::default())
            .unwrap()
            .rows
            .remove(0);
        applied(profile.gui.archive_ratio(ratio.id, ratio.revision, owner()));
        for unit in profile
            .gui
            .list_units(&Default::default(), &PageRequest::default())
            .unwrap()
            .rows
        {
            applied(profile.gui.archive_unit(unit.id, unit.revision, owner()));
        }
        assert!(
            profile
                .gui
                .list_prices(&PriceQuery::default(), &PageRequest::default())
                .unwrap()
                .rows
                .is_empty()
        );

        let done = audited(&profile, "quote.convert", || {
            profile.gui.convert_quote(
                agreed.id,
                agreed.revision,
                into_project(),
                Some(&key("convert")),
            )
        });

        assert_eq!(done.quote, agreed.id);
        assert_eq!(done.target.value, Some(ConversionKind::Project));
        let project = profile.gui.project(done.project.unwrap()).unwrap();
        assert_eq!(project.code, "PJ-000001");
        assert_eq!(project.name, "Website");
        assert_eq!(project.client, owned_by);
        assert_eq!(project.origin_quote, Some(agreed.id));
        let made_jobs = jobs(&profile, &done.jobs);
        assert_eq!(made_jobs.len(), 2);
        for (job, source) in made_jobs.iter().zip(&agreed.items) {
            assert_eq!(job.name, source.name);
            assert_eq!(job.pricing, source.pricing);
            assert_eq!(job.client, owned_by);
            assert_eq!(job.contact, Some(person));
            assert_eq!(job.project, done.project);
            assert_eq!(job.service_group, source.service_group);
            assert_eq!(job.service, source.service);
            assert_eq!(job.work_notes, source.notes);
            assert_eq!(job.status.value, Some(WorkStatus::Open));
            let origin = job.origin.as_ref().unwrap();
            assert_eq!((origin.quote, origin.item), (agreed.id, source.id));
        }
        let snapshot = "pricing_mode, rate, quantity, unit_id, unit_kind, unit_name, \
            source_quantity, source_unit_id, source_unit_kind, source_unit_name, \
            conversion_ratio, price_source, price_id, minimum_fee_minor, amount_minor";
        let stored = |table: &str, order: &str| {
            sqlite3(
                &profile,
                &format!("SELECT {snapshot} FROM {table} {order};"),
            )
        };
        assert_eq!(
            stored("job", "ORDER BY code"),
            stored("quote_item", "ORDER BY position")
        );
        let after = read(&profile, agreed.id);
        assert_eq!(after.conversion, Some(done.clone()));
        assert_eq!(after.revision, agreed.revision + 1);
        assert_eq!(after.items, agreed.items);

        let replayed = untouched(&profile, || {
            profile.gui.convert_quote(
                agreed.id,
                agreed.revision,
                into_project(),
                Some(&key("convert")),
            )
        });
        assert_eq!(replayed.unwrap(), done);
        refused(&profile, BackendError::IdempotencyMismatch, || {
            profile.gui.convert_quote(
                agreed.id,
                agreed.revision,
                ConversionTarget::Independent,
                Some(&key("convert")),
            )
        });
        rule(&profile, RuleViolation::QuoteAlreadyConverted, || {
            convert(&profile, &agreed, into_project())
        });
        rule(&profile, RuleViolation::QuoteAlreadyConverted, || {
            convert(&profile, &after, ConversionTarget::Independent)
        });
        rule(&profile, RuleViolation::InvalidTransition, || {
            let back = moved_to(OpenQuoteStatus::Received);
            profile.gui.update_quote(after.id, after.revision, &back)
        });
        rule(&profile, RuleViolation::InvalidTransition, || {
            profile
                .gui
                .decide_quote(after.id, after.revision, QuoteDecision::Reject)
        });
        rule(&profile, RuleViolation::QuoteNotEditable, || {
            let patch = replaced(Vec::new());
            profile.gui.update_quote(after.id, after.revision, &patch)
        });
        rule(&profile, RuleViolation::QuoteNotEditable, || {
            profile
                .gui
                .update_quote(after.id, after.revision, &retitled())
        });
    }

    #[test]
    fn an_accepted_quote_becomes_independent_jobs() {
        let profile = Profile::new();
        set_mode(&profile, WorkflowMode::Independent);
        let agreed = accepted(&profile, client(&profile), one_item());

        rule(&profile, RuleViolation::ModeForbidsProject, || {
            convert(&profile, &agreed, into_project())
        });
        let done = audited(&profile, "quote.convert", || {
            convert(&profile, &agreed, ConversionTarget::Independent)
        });

        assert_eq!(done.target.value, Some(ConversionKind::Independent));
        assert_eq!(done.project, None);
        assert_eq!(jobs(&profile, &done.jobs)[0].project, None);
    }

    #[test]
    fn a_conversion_that_breaks_a_rule_creates_nothing() {
        let profile = Profile::new();
        let owned_by = client(&profile);
        let attempt = |quote: &QuoteView, violation| {
            rule(&profile, violation, || {
                convert(&profile, quote, into_project())
            });
        };

        let open = quote(&profile, owned_by, one_item());
        attempt(&open, RuleViolation::QuoteNotAccepted);
        let empty = accepted(&profile, owned_by, Vec::new());
        attempt(&empty, RuleViolation::QuoteEmpty);
        let prospect = party(&profile, PartyKind::Prospect).id;
        let hopeful = accepted(&profile, prospect, one_item());
        attempt(&hopeful, RuleViolation::ProspectNotAllowed);

        let agreed = accepted(&profile, owned_by, one_item());
        refused(&profile, BackendError::Conflict, || {
            profile
                .gui
                .convert_quote(agreed.id, open.revision, into_project(), None)
        });
        set_mode(&profile, WorkflowMode::Project);
        rule(&profile, RuleViolation::ModeRequiresProject, || {
            convert(&profile, &agreed, ConversionTarget::Independent)
        });
        invalid(
            &profile,
            FieldId::QuoteTarget,
            FieldReason::Required,
            || {
                let unnamed = ConversionTarget::Project {
                    name: Some(" ".into()),
                };
                convert(&profile, &agreed, unnamed)
            },
        );
    }

    #[test]
    fn a_failure_part_way_through_a_conversion_leaves_nothing() {
        let profile = Profile::new();
        let owned_by = client(&profile);
        let listed_prices = catalogue(&profile);
        let items = vec![item("One", flat("10")), priced(&listed_prices)];
        let agreed = accepted(&profile, owned_by, items);

        // The second job code is already taken.
        let taken = sqlite3(
            &profile,
            "SELECT printf('%s-%06d', prefix, next_value + 1) FROM code_series \
             WHERE series = 'job';",
        );
        let taken = taken.trim();
        sqlite3(
            &profile,
            &format!(
                "INSERT INTO code_allocation(code, series, allocated_at, audit_seq) \
                 SELECT '{taken}', 'job', '2026-01-01T00:00:00.000Z', min(seq) FROM audit_event;"
            ),
        );
        refused(&profile, BackendError::Storage, || {
            convert(&profile, &agreed, into_project())
        });
        sqlite3(
            &profile,
            &format!("DELETE FROM code_allocation WHERE code = '{taken}';"),
        );

        // The service of the second item is archived.
        archive_service(&profile, listed_prices.service);
        rule(&profile, RuleViolation::ArchivedReference, || {
            convert(&profile, &agreed, into_project())
        });
        assert_eq!(read(&profile, agreed.id), agreed);
    }

    #[test]
    fn an_archived_client_or_contact_blocks_conversion_and_clone() {
        let profile = Profile::new();
        let gone = party(&profile, PartyKind::Client);
        let of_gone = accepted(&profile, gone.id, one_item());
        let owned_by = client(&profile);
        let person = contact(&profile, owned_by);
        let request = NewQuote {
            contact: Some(person.id),
            ..new_quote(owned_by, one_item())
        };
        let made = profile.gui.create_quote(&request, None).unwrap();
        let of_person = decided(&profile, &made, QuoteDecision::Accept);
        applied(profile.gui.archive_client(gone.id, gone.revision, owner()));
        profile
            .gui
            .archive_contact(person.id, person.revision)
            .unwrap();

        for quote in [of_gone, of_person] {
            rule(&profile, RuleViolation::ArchivedReference, || {
                convert(&profile, &quote, into_project())
            });
            rule(&profile, RuleViolation::ArchivedReference, || {
                profile.gui.clone_quote(quote.id, None)
            });
        }
    }

    #[test]
    fn a_clone_is_a_new_open_quote_with_the_same_snapshots() {
        let profile = Profile::new();
        let listed_prices = catalogue(&profile);
        let agreed = accepted(&profile, client(&profile), vec![priced(&listed_prices)]);
        convert(&profile, &agreed, into_project()).unwrap();
        let price = profile.gui.price(listed_prices.price).unwrap();
        applied(profile.gui.archive_price(price.id, price.revision, owner()));

        let copy = audited(&profile, "quote.clone", || {
            profile.gui.clone_quote(agreed.id, Some(&key("clone")))
        });
        let again = untouched(&profile, || {
            profile.gui.clone_quote(agreed.id, Some(&key("clone")))
        });

        assert_eq!(again.unwrap(), copy);
        assert_eq!(copy.code, "QT-000002");
        assert_eq!(copy.status.value, Some(QuoteStatus::Unknown));
        assert_eq!(copy.cloned_from, Some(agreed.id));
        assert_eq!(copy.conversion, None);
        assert_eq!(copy.title, agreed.title);
        assert_eq!(copy.total, agreed.total);
        assert_ne!(copy.items[0].id, agreed.items[0].id);
        assert_eq!(copy.items[0].pricing, agreed.items[0].pricing);
        assert_eq!(copy.items[0].notes, agreed.items[0].notes);
        refused(&profile, BackendError::NotFound, || {
            profile.gui.clone_quote(QuoteId(unknown()), None)
        });
        archive_service(&profile, listed_prices.service);
        rule(&profile, RuleViolation::ArchivedReference, || {
            profile.gui.clone_quote(agreed.id, None)
        });
    }
}
