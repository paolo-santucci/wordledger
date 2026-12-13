//! Prices, price resolution and item preview.

use wl_application::pricing;
use wl_backend_api::{
    CopyPrices, Execution, IdempotencyKey, ItemPreview, NewPrice, OperationId, Outcome, Page,
    PageRequest, PriceId, PriceKey, PricePatch, PriceQuery, PriceResolution, PriceView,
    PricingView, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_prices(
    backend: &LocalBackend,
    q: &PriceQuery,
    p: &PageRequest,
) -> Result<Page<PriceView>> {
    pricing::list_prices(&runner(backend, OperationId::PriceList)?, q, p)
}

pub(crate) fn price(backend: &LocalBackend, id: PriceId) -> Result<PriceView> {
    pricing::price(&runner(backend, OperationId::PriceGet)?, id)
}

pub(crate) fn create_price(
    backend: &LocalBackend,
    r: &NewPrice,
    key: Option<&IdempotencyKey>,
    ex: Execution,
) -> Result<Outcome<PriceView>> {
    pricing::create_price(&runner(backend, OperationId::PriceCreate)?, r, key, ex)
}

pub(crate) fn update_price(
    backend: &LocalBackend,
    id: PriceId,
    rev: i64,
    p: &PricePatch,
    ex: Execution,
) -> Result<Outcome<PriceView>> {
    pricing::update_price(&runner(backend, OperationId::PriceUpdate)?, id, rev, p, ex)
}

pub(crate) fn archive_price(
    backend: &LocalBackend,
    id: PriceId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<PriceView>> {
    pricing::archive_price(&runner(backend, OperationId::PriceArchive)?, id, rev, ex)
}

pub(crate) fn unarchive_price(
    backend: &LocalBackend,
    id: PriceId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<PriceView>> {
    pricing::unarchive_price(&runner(backend, OperationId::PriceUnarchive)?, id, rev, ex)
}

pub(crate) fn copy_prices_to_client(
    backend: &LocalBackend,
    r: &CopyPrices,
    key: Option<&IdempotencyKey>,
    ex: Execution,
) -> Result<Outcome<Vec<PriceView>>> {
    let runner = runner(backend, OperationId::PriceCopyToClient)?;
    pricing::copy_prices_to_client(&runner, r, key, ex)
}

pub(crate) fn resolve_price(backend: &LocalBackend, r: &PriceKey) -> Result<PriceResolution> {
    pricing::resolve_price(&runner(backend, OperationId::PriceResolve)?, r)
}

pub(crate) fn preview_item(backend: &LocalBackend, r: &ItemPreview) -> Result<PricingView> {
    pricing::preview_item(&runner(backend, OperationId::PricePreviewItem)?, r)
}

#[cfg(test)]
mod tests {
    use wl_application::{
        AuditActor, BusinessStore, BusinessTx, CodeSeries, CrmTx, PricingTx, StoredClient,
        StoredPrice, StoredService, StoredServiceGroup, StoredUnit, StoredUnitRatio,
    };
    use wl_backend_api::{
        AccessMode, ArchivedFilter, BackendError, ClientId, ConsequenceCode, CopyPrices, Cursor,
        Execution, ExternalInterface, FieldError, FieldId, FieldReason, IdempotencyKey,
        ItemPreview, ItemPricing, NewPrice, Outcome, PageRequest, PriceId, PriceKey, PricePatch,
        PriceQuery, PriceScope, PricingBackend, PricingMode, PricingView, RateChoice,
        RequestProblem, ResolutionSource, Result, RuleViolation, ServiceGroupId, ServiceId,
        UnitConversion, UnitId, UnitRatioId, UserConfirmed,
    };
    use wl_domain::{DatasetSummary, PriceSource, RecordId, UtcTimestamp};

    use crate::business::test_support::Profile;

    fn record(byte: u8) -> RecordId {
        RecordId::from_bytes([byte; 16])
    }

    fn now() -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap()
    }

    const CLIENT: u8 = 1;
    const OTHER_CURRENCY_CLIENT: u8 = 2;
    const ARCHIVED_CLIENT: u8 = 3;
    const INVOICE_CLIENT: u8 = 4;
    const SERVICE: u8 = 11;
    const ARCHIVED_SERVICE: u8 = 12;
    const WORDS: u8 = 21;
    const PAGES: u8 = 22;
    const HOURS: u8 = 23;
    const PAGES_TO_WORDS: u8 = 31;

    fn client(byte: u8) -> ClientId {
        ClientId(record(byte))
    }

    fn service(byte: u8) -> ServiceId {
        ServiceId(record(byte))
    }

    fn unit(byte: u8) -> UnitId {
        UnitId(record(byte))
    }

    /// Clients with an EUR 30 minimum at job scope unless named otherwise, a
    /// service, units and a ratio of 250 words per page.
    fn seeded() -> Profile {
        let profile = Profile::new();
        profile
            .gui
            .local()
            .store()
            .write(|tx| {
                for (byte, currency, scope, archived) in [
                    (CLIENT, "EUR", "job", false),
                    (OTHER_CURRENCY_CLIENT, "USD", "job", false),
                    (ARCHIVED_CLIENT, "EUR", "job", true),
                    (INVOICE_CLIENT, "EUR", "invoice", false),
                ] {
                    let code = tx.allocate_code(CodeSeries::Client, now(), AuditActor::Gui)?;
                    tx.insert_client(&StoredClient {
                        id: client(byte),
                        code,
                        kind: "client".into(),
                        name: "Synthetic".into(),
                        company: None,
                        salutation: None,
                        address: None,
                        country: None,
                        website: None,
                        application_info: None,
                        vat_id: None,
                        tax_code: None,
                        notes: None,
                        locale: None,
                        currency: currency.into(),
                        minimum_fee_minor: Some(3000),
                        minimum_fee_scope: Some(scope.into()),
                        invoice_threshold_minor: None,
                        invoice_period: None,
                        payment_terms_days: None,
                        pm_contact: None,
                        converted_at: None,
                        archived_at: archived.then(now),
                        created_at: now(),
                        revision: 0,
                    })?;
                }
                let group = ServiceGroupId(record(10));
                tx.insert_service_group(&StoredServiceGroup {
                    id: group,
                    parent: None,
                    name: "Translation".into(),
                    archived_at: None,
                    created_at: now(),
                    revision: 0,
                })?;
                for (byte, archived) in [(SERVICE, false), (ARCHIVED_SERVICE, true)] {
                    tx.insert_service(&StoredService {
                        id: service(byte),
                        group,
                        name: format!("Service {byte}"),
                        service_type: "translation".into(),
                        source_language: None,
                        target_language: None,
                        archived_at: archived.then(now),
                        created_at: now(),
                        revision: 0,
                    })?;
                }
                for (byte, kind) in [(WORDS, "words"), (PAGES, "pages"), (HOURS, "hours")] {
                    tx.insert_unit(&StoredUnit {
                        id: unit(byte),
                        kind: kind.into(),
                        name: kind.into(),
                        archived_at: None,
                        created_at: now(),
                        revision: 0,
                    })?;
                }
                tx.insert_unit_ratio(&StoredUnitRatio {
                    id: UnitRatioId(record(PAGES_TO_WORDS)),
                    from: unit(PAGES),
                    to: unit(WORDS),
                    ratio: "250".into(),
                    archived_at: None,
                    created_at: now(),
                    revision: 0,
                })
            })
            .unwrap();
        profile
    }

    fn owner() -> Execution {
        Execution::Owner(UserConfirmed::by_owner())
    }

    fn applied<T>(outcome: Result<Outcome<T>>) -> T {
        match outcome.unwrap() {
            Outcome::Applied(done) => done,
            Outcome::Planned(_) => panic!("planned"),
        }
    }

    fn general(unit_price: &str) -> NewPrice {
        NewPrice {
            client: None,
            service: service(SERVICE),
            unit: unit(WORDS),
            currency: "EUR".into(),
            unit_price: unit_price.into(),
        }
    }

    fn create(profile: &Profile, request: &NewPrice) -> wl_backend_api::PriceView {
        applied(profile.gui.create_price(request, None, owner()))
    }

    fn state(profile: &Profile) -> (DatasetSummary, Vec<StoredPrice>) {
        profile
            .gui
            .local()
            .store()
            .read(|tx| {
                let all = PriceQuery {
                    archived: ArchivedFilter::All,
                    ..PriceQuery::default()
                };
                Ok((tx.summary()?, tx.list_prices(&all, None, 500)?))
            })
            .unwrap()
    }

    fn audits(profile: &Profile) -> u64 {
        state(profile).0.counts.audit_event
    }

    /// The call fails with `error` and leaves the dataset as it was.
    #[track_caller]
    fn refused<T: std::fmt::Debug>(
        profile: &Profile,
        error: BackendError,
        call: impl FnOnce() -> Result<T>,
    ) {
        let before = state(profile);
        assert_eq!(call().unwrap_err(), error);
        assert_eq!(state(profile), before);
    }

    fn rule(violation: RuleViolation) -> BackendError {
        BackendError::Rule(violation)
    }

    fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
        BackendError::Validation(FieldError { field, reason })
    }

    fn per_unit(quantity: &str) -> ItemPricing {
        ItemPricing {
            mode: PricingMode::PerUnit,
            unit: Some(unit(WORDS)),
            quantity: Some(quantity.into()),
            conversion: None,
            rate: RateChoice::Resolve,
        }
    }

    fn fixed(mode: PricingMode, rate: RateChoice) -> ItemPricing {
        ItemPricing {
            mode,
            unit: None,
            quantity: None,
            conversion: None,
            rate,
        }
    }

    fn item(byte: u8, currency: &str, pricing: ItemPricing) -> ItemPreview {
        ItemPreview {
            client: client(byte),
            currency: currency.into(),
            service: Some(service(SERVICE)),
            pricing,
        }
    }

    fn preview(profile: &Profile, byte: u8, pricing: ItemPricing) -> PricingView {
        profile
            .gui
            .preview_item(&item(byte, "EUR", pricing))
            .unwrap()
    }

    fn minimum(view: &PricingView) -> Option<&str> {
        view.minimum_fee_applied
            .as_ref()
            .map(|fee| fee.amount.as_str())
    }

    #[test]
    fn create_price_writes_one_audit_row_and_the_price_reads_back() {
        let profile = seeded();
        let before = audits(&profile);

        let created = create(&profile, &general("0.0855"));

        assert_eq!(audits(&profile), before + 1);
        assert_eq!(created.unit_price, "0.0855");
        assert_eq!(profile.gui.price(created.id), Ok(created.clone()));
        let page = profile
            .gui
            .list_prices(&PriceQuery::default(), &PageRequest::default())
            .unwrap();
        assert_eq!(page.rows, [created]);
        assert_eq!(page.next, None);
        assert_eq!(audits(&profile), before + 1);
    }

    #[test]
    fn create_price_refuses_bad_values_and_references() {
        let profile = seeded();
        create(&profile, &general("0.1"));
        let attempt = |change: &dyn Fn(&mut NewPrice), error: BackendError| {
            let mut request = general("0.2");
            request.unit = unit(HOURS);
            change(&mut request);
            refused(&profile, error, || {
                profile.gui.create_price(&request, None, owner())
            });
        };

        attempt(
            &|r| r.unit = unit(WORDS),
            rule(RuleViolation::DuplicateActivePrice),
        );
        attempt(
            &|r| r.unit_price = "0.1234567".into(),
            invalid(FieldId::PriceUnitPrice, FieldReason::ExcessScale),
        );
        attempt(
            &|r| r.unit_price = "-1".into(),
            invalid(FieldId::PriceUnitPrice, FieldReason::OutOfRange),
        );
        attempt(
            &|r| r.unit_price = "1e3".into(),
            invalid(FieldId::PriceUnitPrice, FieldReason::Malformed),
        );
        attempt(
            &|r| r.currency = "XXX".into(),
            BackendError::UnknownCurrency,
        );
        attempt(&|r| r.service = service(99), BackendError::NotFound);
        attempt(
            &|r| r.service = service(ARCHIVED_SERVICE),
            rule(RuleViolation::ArchivedReference),
        );
        attempt(
            &|r| r.client = Some(client(ARCHIVED_CLIENT)),
            rule(RuleViolation::ArchivedReference),
        );
    }

    #[test]
    fn a_repeated_key_returns_the_first_price_without_writing() {
        let profile = seeded();
        let key = IdempotencyKey("price-1".into());
        let first = applied(
            profile
                .gui
                .create_price(&general("0.1"), Some(&key), owner()),
        );
        let before = state(&profile);

        let again = applied(
            profile
                .gui
                .create_price(&general("0.1"), Some(&key), owner()),
        );

        assert_eq!(again, first);
        assert_eq!(state(&profile), before);
        refused(&profile, BackendError::IdempotencyMismatch, || {
            profile
                .gui
                .create_price(&general("0.2"), Some(&key), owner())
        });
    }

    #[test]
    fn update_archive_and_unarchive_advance_the_revision_with_one_audit_row() {
        let profile = seeded();
        let created = create(&profile, &general("0.1"));
        let before = audits(&profile);
        let patch = PricePatch {
            unit_price: Some("0.2".into()),
        };

        let updated = applied(profile.gui.update_price(
            created.id,
            created.revision,
            &patch,
            owner(),
        ));
        assert_eq!(updated.unit_price, "0.2");
        assert_eq!(updated.revision, created.revision + 1);
        assert_eq!(audits(&profile), before + 1);

        let archived = applied(
            profile
                .gui
                .archive_price(created.id, updated.revision, owner()),
        );
        assert!(archived.archived_at.is_some());
        assert_eq!(audits(&profile), before + 2);

        let restored = applied(
            profile
                .gui
                .unarchive_price(created.id, archived.revision, owner()),
        );
        assert_eq!(restored.archived_at, None);
        assert_eq!(restored.revision, created.revision + 3);
        assert_eq!(audits(&profile), before + 3);
    }

    #[test]
    fn stale_revisions_unknown_ids_and_repeated_archives_are_refused() {
        let profile = seeded();
        let created = create(&profile, &general("0.1"));
        let stale = created.revision + 1;
        let patch = PricePatch {
            unit_price: Some("0.2".into()),
        };
        let gui = &profile.gui;

        refused(&profile, BackendError::Conflict, || {
            gui.update_price(created.id, stale, &patch, owner())
        });
        refused(&profile, BackendError::Conflict, || {
            gui.archive_price(created.id, stale, owner())
        });
        refused(&profile, BackendError::Conflict, || {
            gui.unarchive_price(created.id, stale, owner())
        });
        refused(&profile, BackendError::NotFound, || {
            gui.price(PriceId(record(99)))
        });
        refused(&profile, BackendError::NotFound, || {
            gui.archive_price(PriceId(record(99)), 0, owner())
        });
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            gui.unarchive_price(created.id, created.revision, owner())
        });
        refused(
            &profile,
            invalid(FieldId::PriceUnitPrice, FieldReason::ExcessScale),
            || {
                let patch = PricePatch {
                    unit_price: Some("0.1234567".into()),
                };
                gui.update_price(created.id, created.revision, &patch, owner())
            },
        );
    }

    #[test]
    fn unarchiving_into_a_taken_key_is_a_duplicate() {
        let profile = seeded();
        let first = create(&profile, &general("0.1"));
        let archived = applied(profile.gui.archive_price(first.id, first.revision, owner()));
        create(&profile, &general("0.2"));

        refused(&profile, rule(RuleViolation::DuplicateActivePrice), || {
            profile
                .gui
                .unarchive_price(first.id, archived.revision, owner())
        });
    }

    #[test]
    fn a_list_is_paged_in_a_stable_order() {
        let profile = seeded();
        create(&profile, &general("0.1"));
        create(
            &profile,
            &NewPrice {
                unit: unit(HOURS),
                ..general("40")
            },
        );
        let query = PriceQuery {
            scope: PriceScope::General,
            ..PriceQuery::default()
        };
        let mut page = PageRequest {
            limit: Some(1),
            cursor: None,
        };

        let first = profile.gui.list_prices(&query, &page).unwrap();
        page.cursor = first.next.clone();
        let second = profile.gui.list_prices(&query, &page).unwrap();

        assert_eq!((first.rows.len(), second.rows.len()), (1, 1));
        assert_ne!(first.rows[0].id, second.rows[0].id);
        assert_eq!(second.next, None);
        page.cursor = Some(Cursor("x".into()));
        refused(
            &profile,
            BackendError::InvalidRequest(RequestProblem::Cursor),
            || profile.gui.list_prices(&query, &page),
        );
    }

    #[test]
    fn a_sensitive_change_needs_a_confirmation_bound_to_its_plan() {
        let profile = seeded();
        let created = create(&profile, &general("0.1"));
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
        let cli = profile.external(ExternalInterface::Cli);
        let patch = PricePatch {
            unit_price: Some("0.2".into()),
        };
        let update = |execution| cli.update_price(created.id, created.revision, &patch, execution);

        refused(&profile, BackendError::ConfirmationRequired, || {
            update(Execution::Unconfirmed)
        });
        refused(&profile, BackendError::AccessDenied, || update(owner()));
        let before = state(&profile);
        let Ok(Outcome::Planned(plan)) = update(Execution::DryRun) else {
            panic!("no plan");
        };
        assert_eq!(state(&profile), before);
        assert_eq!(plan.affected.len(), 1);
        assert_eq!(plan.affected[0].revision, created.revision);
        assert_eq!(plan.consequences[0].code, ConsequenceCode::ValueChanged);

        let done = applied(update(Execution::Confirm(plan.token.clone())));
        assert_eq!(done.unit_price, "0.2");
        refused(&profile, BackendError::Conflict, || {
            update(Execution::Confirm(plan.token.clone()))
        });
    }

    #[test]
    fn a_plan_for_another_change_is_stale() {
        let profile = seeded();
        let request = general("0.1");
        let Ok(Outcome::Planned(plan)) =
            profile.gui.create_price(&request, None, Execution::DryRun)
        else {
            panic!("no plan");
        };

        refused(&profile, BackendError::PlanStale, || {
            profile.gui.create_price(
                &general("0.2"),
                None,
                Execution::Confirm(plan.token.clone()),
            )
        });
    }

    #[test]
    fn general_prices_are_copied_to_a_client_as_overrides() {
        let profile = seeded();
        let words = create(&profile, &general("0.1"));
        let hours = create(
            &profile,
            &NewPrice {
                unit: unit(HOURS),
                ..general("40")
            },
        );
        let before = audits(&profile);
        let request = CopyPrices {
            client: client(CLIENT),
            sources: vec![words.id, hours.id],
        };
        let key = IdempotencyKey("copy-1".into());

        let copies = applied(
            profile
                .gui
                .copy_prices_to_client(&request, Some(&key), owner()),
        );

        assert_eq!(audits(&profile), before + 1);
        assert_eq!(copies.len(), 2);
        assert!(copies.iter().all(|c| c.client == Some(client(CLIENT))));
        assert_eq!(copies[0].unit_price, "0.1");
        assert_eq!(profile.gui.price(words.id), Ok(words));
        let stored = state(&profile).1;
        let copy = stored.iter().find(|p| p.id == copies[1].id).unwrap();
        assert_eq!(copy.copied_from, Some(hours.id));
        let replayed = applied(
            profile
                .gui
                .copy_prices_to_client(&request, Some(&key), owner()),
        );
        assert_eq!(replayed, copies);
        assert_eq!(audits(&profile), before + 1);
    }

    #[test]
    fn a_copy_is_refused_as_a_whole_when_one_source_fails() {
        let profile = seeded();
        let words = create(&profile, &general("0.1"));
        let hours = create(
            &profile,
            &NewPrice {
                unit: unit(HOURS),
                ..general("40")
            },
        );
        let own = create(
            &profile,
            &NewPrice {
                client: Some(client(CLIENT)),
                unit: unit(HOURS),
                ..general("41")
            },
        );
        let pages = create(
            &profile,
            &NewPrice {
                unit: unit(PAGES),
                ..general("20")
            },
        );
        applied(profile.gui.archive_price(pages.id, pages.revision, owner()));
        let copy = |byte: u8, sources: Vec<PriceId>, error: BackendError| {
            let request = CopyPrices {
                client: client(byte),
                sources,
            };
            refused(&profile, error, || {
                profile.gui.copy_prices_to_client(&request, None, owner())
            });
        };
        let duplicate = rule(RuleViolation::DuplicateActivePrice);
        let archived = rule(RuleViolation::ArchivedReference);

        copy(CLIENT, vec![words.id, hours.id], duplicate);
        copy(CLIENT, vec![words.id, words.id], duplicate);
        copy(
            CLIENT,
            vec![words.id, PriceId(record(99))],
            BackendError::NotFound,
        );
        copy(CLIENT, vec![words.id, pages.id], archived);
        copy(
            CLIENT,
            vec![words.id, own.id],
            invalid(FieldId::PriceSources, FieldReason::Malformed),
        );
        copy(
            CLIENT,
            Vec::new(),
            invalid(FieldId::PriceSources, FieldReason::Required),
        );
        copy(
            CLIENT,
            vec![words.id; 501],
            invalid(FieldId::PriceSources, FieldReason::TooLong),
        );
        copy(ARCHIVED_CLIENT, vec![words.id], archived);
    }

    #[test]
    fn resolution_takes_the_client_price_then_the_general_one_then_none() {
        let profile = seeded();
        let key = |currency: &str, unit_byte: u8| PriceKey {
            client: Some(client(CLIENT)),
            service: service(SERVICE),
            unit: unit(unit_byte),
            currency: currency.into(),
        };
        let resolved = |currency: &str, unit_byte: u8| {
            let found = profile
                .gui
                .resolve_price(&key(currency, unit_byte))
                .unwrap();
            (found.source, found.price.map(|price| price.unit_price))
        };
        create(&profile, &general("0.1"));
        let before = audits(&profile);
        assert_eq!(
            resolved("EUR", WORDS),
            (ResolutionSource::General, Some("0.1".into()))
        );

        let own = NewPrice {
            client: Some(client(CLIENT)),
            ..general("0.09")
        };
        create(&profile, &own);

        assert_eq!(
            resolved("EUR", WORDS),
            (ResolutionSource::Client, Some("0.09".into()))
        );
        assert_eq!(resolved("USD", WORDS), (ResolutionSource::None, None));
        assert_eq!(resolved("EUR", HOURS), (ResolutionSource::None, None));
        assert_eq!(audits(&profile), before + 1);
        refused(&profile, BackendError::UnknownCurrency, || {
            profile.gui.resolve_price(&key("XXX", WORDS))
        });
    }

    #[test]
    fn a_per_unit_item_records_its_resolved_source() {
        let profile = seeded();
        let price = create(&profile, &general("0.0855"));
        let before = audits(&profile);

        let view = preview(&profile, CLIENT, per_unit("1000"));

        assert_eq!(view.total.amount, "85.50");
        assert_eq!(view.rate.as_deref(), Some("0.0855"));
        assert_eq!(view.quantity, "1000");
        assert_eq!(view.price_source.value, Some(PriceSource::General));
        assert_eq!(view.price, Some(price.id));
        assert_eq!(view.unit.map(|u| u.id), Some(unit(WORDS)));
        assert_eq!(view.minimum_fee_applied, None);
        assert_eq!(audits(&profile), before);

        let own = create(
            &profile,
            &NewPrice {
                client: Some(client(CLIENT)),
                ..general("0.1")
            },
        );
        let view = preview(&profile, CLIENT, per_unit("1000"));
        assert_eq!(view.price_source.value, Some(PriceSource::Client));
        assert_eq!(view.price, Some(own.id));
    }

    #[test]
    fn free_flat_and_manual_items_record_their_source() {
        let profile = seeded();

        let free = preview(
            &profile,
            CLIENT,
            fixed(PricingMode::Free, RateChoice::Resolve),
        );
        assert_eq!(free.price_source.value, Some(PriceSource::None));
        assert_eq!((free.total.amount.as_str(), free.rate), ("0.00", None));

        let flat = preview(
            &profile,
            CLIENT,
            fixed(PricingMode::Flat, RateChoice::Manual("12".into())),
        );
        assert_eq!(flat.price_source.value, Some(PriceSource::Manual));
        assert_eq!(flat.total.amount, "12.00");
        assert_eq!(flat.rate.as_deref(), Some("12.00"));
        assert_eq!(flat.quantity, "1");
        assert_eq!(minimum(&flat), None);

        let manual = ItemPricing {
            rate: RateChoice::Manual("0.5".into()),
            ..per_unit("100")
        };
        let manual = preview(&profile, CLIENT, manual);
        assert_eq!(manual.price_source.value, Some(PriceSource::Manual));
        assert_eq!(
            (manual.total.amount.as_str(), manual.price),
            ("50.00", None)
        );
    }

    #[test]
    fn request_decimals_are_normalized_before_they_are_priced() {
        let profile = seeded();
        let created = create(&profile, &general("00.10"));
        assert_eq!(created.unit_price, "0.1");
        let patch = PricePatch {
            unit_price: Some("0.2500000".into()),
        };
        let updated = applied(profile.gui.update_price(
            created.id,
            created.revision,
            &patch,
            owner(),
        ));
        assert_eq!(updated.unit_price, "0.25");

        let manual = ItemPricing {
            rate: RateChoice::Manual("0.50".into()),
            ..per_unit("100.0")
        };
        let manual = preview(&profile, CLIENT, manual);
        assert_eq!(manual.rate.as_deref(), Some("0.5"));
        assert_eq!(manual.quantity, "100");

        let flat = preview(
            &profile,
            CLIENT,
            fixed(PricingMode::Flat, RateChoice::Manual("12.500".into())),
        );
        assert_eq!(flat.total.amount, "12.50");
    }

    #[test]
    fn a_converted_quantity_captures_the_ratio_and_source_quantity() {
        let profile = seeded();
        create(&profile, &general("0.1"));
        let converted = |unit_byte: u8, source: &str| ItemPricing {
            unit: Some(unit(unit_byte)),
            quantity: None,
            conversion: Some(UnitConversion {
                ratio: UnitRatioId(record(PAGES_TO_WORDS)),
                source_quantity: source.into(),
            }),
            ..per_unit("1")
        };

        let view = preview(&profile, CLIENT, converted(WORDS, "4.5"));

        assert_eq!(view.quantity, "1125");
        assert_eq!(view.total.amount, "112.50");
        let conversion = view.conversion.unwrap();
        assert_eq!(conversion.ratio, "250");
        assert_eq!(conversion.source_quantity, "4.5");
        assert_eq!(conversion.source_unit.id, unit(PAGES));
        let refuse = |pricing: ItemPricing, error: BackendError| {
            let request = item(CLIENT, "EUR", pricing);
            refused(&profile, error, || profile.gui.preview_item(&request));
        };
        refuse(converted(PAGES, "4"), rule(RuleViolation::UnitMismatch));
        refuse(
            converted(WORDS, "-1"),
            invalid(FieldId::JobPricing, FieldReason::OutOfRange),
        );
        let both = ItemPricing {
            quantity: Some("1".into()),
            ..converted(WORDS, "1")
        };
        refuse(both, invalid(FieldId::JobPricing, FieldReason::Malformed));
        let neither = ItemPricing {
            quantity: None,
            ..per_unit("1")
        };
        refuse(neither, invalid(FieldId::JobPricing, FieldReason::Required));
    }

    #[test]
    fn an_item_without_a_usable_price_or_shape_is_refused() {
        let profile = seeded();
        create(&profile, &general("0.1"));
        let refuse = |request: ItemPreview, error: BackendError| {
            refused(&profile, error, || profile.gui.preview_item(&request));
        };
        let eur = |pricing| item(CLIENT, "EUR", pricing);
        let missing = invalid(FieldId::JobPricing, FieldReason::Required);
        let malformed = invalid(FieldId::JobPricing, FieldReason::Malformed);

        refuse(
            item(CLIENT, "USD", per_unit("1")),
            rule(RuleViolation::NoPrice),
        );
        let mut unnamed = eur(per_unit("1"));
        unnamed.service = None;
        refuse(unnamed, rule(RuleViolation::NoPrice));
        let mut archived = eur(per_unit("1"));
        archived.service = Some(service(ARCHIVED_SERVICE));
        refuse(archived, rule(RuleViolation::ArchivedReference));
        refuse(item(99, "EUR", per_unit("1")), BackendError::NotFound);
        refuse(
            eur(ItemPricing {
                unit: None,
                ..per_unit("1")
            }),
            missing,
        );
        refuse(eur(fixed(PricingMode::Flat, RateChoice::Resolve)), missing);
        refuse(
            eur(fixed(PricingMode::Free, RateChoice::Manual("1".into()))),
            malformed,
        );
        refuse(
            eur(ItemPricing {
                mode: PricingMode::Free,
                ..per_unit("1")
            }),
            malformed,
        );
        refuse(
            eur(fixed(
                PricingMode::Flat,
                RateChoice::Manual("10.005".into()),
            )),
            invalid(FieldId::JobPricing, FieldReason::ExcessScale),
        );
        refuse(
            eur(fixed(PricingMode::Flat, RateChoice::Manual("-1".into()))),
            invalid(FieldId::JobPricing, FieldReason::OutOfRange),
        );
    }

    #[test]
    fn the_minimum_fee_raises_only_per_unit_items_at_job_scope() {
        let profile = seeded();
        create(&profile, &general("0.1"));
        let total = |byte, pricing| {
            let view = preview(&profile, byte, pricing);
            (view.total.amount.clone(), minimum(&view).map(str::to_owned))
        };
        let plain = |amount: &str| (amount.to_owned(), None);

        assert_eq!(
            total(CLIENT, per_unit("100")),
            ("30.00".into(), Some("30.00".into()))
        );
        assert_eq!(total(CLIENT, per_unit("300")), plain("30.00"));
        assert_eq!(
            total(OTHER_CURRENCY_CLIENT, per_unit("100")),
            plain("10.00")
        );
        assert_eq!(total(INVOICE_CLIENT, per_unit("100")), plain("10.00"));
        let flat = fixed(PricingMode::Flat, RateChoice::Manual("10".into()));
        assert_eq!(total(CLIENT, flat), plain("10.00"));
        let free = fixed(PricingMode::Free, RateChoice::Resolve);
        assert_eq!(total(CLIENT, free), plain("0.00"));
    }
}
