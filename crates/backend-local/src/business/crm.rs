//! Clients, contacts and marketing history.

use wl_application::crm;
use wl_backend_api::{
    ClientId, ClientPatch, ClientQuery, ClientRow, ClientView, ContactId, ContactPatch,
    ContactQuery, ContactView, Execution, HistoryEntryId, HistoryEntryView, HistoryPatch,
    HistoryQuery, IdempotencyKey, NewClient, NewContact, NewHistoryEntry, OperationId, Outcome,
    Page, PageRequest, Result,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_clients(
    backend: &LocalBackend,
    q: &ClientQuery,
    p: &PageRequest,
) -> Result<Page<ClientRow>> {
    crm::list_clients(&runner(backend, OperationId::ClientList)?, q, p)
}

pub(crate) fn client(backend: &LocalBackend, id: ClientId) -> Result<ClientView> {
    crm::client(&runner(backend, OperationId::ClientGet)?, id)
}

pub(crate) fn create_client(
    backend: &LocalBackend,
    r: &NewClient,
    key: Option<&IdempotencyKey>,
) -> Result<ClientView> {
    crm::create_client(&runner(backend, OperationId::ClientCreate)?, r, key)
}

pub(crate) fn update_client(
    backend: &LocalBackend,
    id: ClientId,
    rev: i64,
    p: &ClientPatch,
) -> Result<ClientView> {
    crm::update_client(&runner(backend, OperationId::ClientUpdate)?, id, rev, p)
}

pub(crate) fn convert_prospect(
    backend: &LocalBackend,
    id: ClientId,
    rev: i64,
) -> Result<ClientView> {
    crm::convert_prospect(
        &runner(backend, OperationId::ClientConvertProspect)?,
        id,
        rev,
    )
}

pub(crate) fn archive_client(
    backend: &LocalBackend,
    id: ClientId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<ClientView>> {
    crm::archive_client(&runner(backend, OperationId::ClientArchive)?, id, rev, ex)
}

pub(crate) fn unarchive_client(
    backend: &LocalBackend,
    id: ClientId,
    rev: i64,
) -> Result<ClientView> {
    crm::unarchive_client(&runner(backend, OperationId::ClientUnarchive)?, id, rev)
}

pub(crate) fn list_contacts(
    backend: &LocalBackend,
    q: &ContactQuery,
    p: &PageRequest,
) -> Result<Page<ContactView>> {
    crm::list_contacts(&runner(backend, OperationId::ContactList)?, q, p)
}

pub(crate) fn contact(backend: &LocalBackend, id: ContactId) -> Result<ContactView> {
    crm::contact(&runner(backend, OperationId::ContactGet)?, id)
}

pub(crate) fn create_contact(
    backend: &LocalBackend,
    r: &NewContact,
    key: Option<&IdempotencyKey>,
) -> Result<ContactView> {
    crm::create_contact(&runner(backend, OperationId::ContactCreate)?, r, key)
}

pub(crate) fn update_contact(
    backend: &LocalBackend,
    id: ContactId,
    rev: i64,
    p: &ContactPatch,
) -> Result<ContactView> {
    crm::update_contact(&runner(backend, OperationId::ContactUpdate)?, id, rev, p)
}

pub(crate) fn archive_contact(
    backend: &LocalBackend,
    id: ContactId,
    rev: i64,
) -> Result<ContactView> {
    crm::archive_contact(&runner(backend, OperationId::ContactArchive)?, id, rev)
}

pub(crate) fn unarchive_contact(
    backend: &LocalBackend,
    id: ContactId,
    rev: i64,
) -> Result<ContactView> {
    crm::unarchive_contact(&runner(backend, OperationId::ContactUnarchive)?, id, rev)
}

pub(crate) fn list_history(
    backend: &LocalBackend,
    q: &HistoryQuery,
    p: &PageRequest,
) -> Result<Page<HistoryEntryView>> {
    crm::list_history(&runner(backend, OperationId::HistoryList)?, q, p)
}

pub(crate) fn create_history_entry(
    backend: &LocalBackend,
    r: &NewHistoryEntry,
    key: Option<&IdempotencyKey>,
) -> Result<HistoryEntryView> {
    crm::create_history_entry(&runner(backend, OperationId::HistoryCreate)?, r, key)
}

pub(crate) fn update_history_entry(
    backend: &LocalBackend,
    id: HistoryEntryId,
    rev: i64,
    p: &HistoryPatch,
) -> Result<HistoryEntryView> {
    crm::update_history_entry(&runner(backend, OperationId::HistoryUpdate)?, id, rev, p)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;

    use wl_application::{DatasetFiles, ProfileCatalog};
    use wl_backend_api::{
        AccessMode, Amount, ArchivedFilter, BackendError, ChannelInput, CivilDate, ClientId,
        ClientPatch, ClientQuery, ClientView, ConsequenceCode, ContactId, ContactPatch,
        ContactQuery, ContactView, CrmBackend, Execution, ExternalInterface, FieldId, FieldReason,
        HistoryEntryId, HistoryEntryView, HistoryKind, HistoryPatch, HistoryQuery, IdempotencyKey,
        MinimumFee, MinimumFeeScope, NewClient, NewContact, NewHistoryEntry, Outcome, PageRequest,
        PartyKind, Patch, RecordId, Result, RuleViolation, UserConfirmed,
    };
    use wl_persistence::{SUPPORTED_SCHEMA, SqliteDatasetFiles, SqliteProfileCatalog};

    use super::super::test_support::Profile;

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

    /// Actions of the business audit rows, oldest first, apart from the code
    /// allocations that accompany a create.
    fn business_audits(profile: &Profile) -> Vec<String> {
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
        let mut expected = business_audits(profile);
        let done = run().unwrap();
        expected.push(action.to_owned());
        assert_eq!(business_audits(profile), expected);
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

    fn rule(violation: RuleViolation) -> BackendError {
        BackendError::Rule(violation)
    }

    fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
        BackendError::Validation(wl_backend_api::FieldError { field, reason })
    }

    fn owner() -> Execution {
        Execution::Owner(UserConfirmed::by_owner())
    }

    fn unknown() -> RecordId {
        RecordId::from_bytes([9; 16])
    }

    fn channel(value: &str, primary: bool) -> ChannelInput {
        ChannelInput {
            value: value.into(),
            label: None,
            primary,
        }
    }

    fn eur(amount: &str) -> Amount {
        Amount {
            currency: "EUR".into(),
            amount: amount.into(),
        }
    }

    fn date(text: &str) -> CivilDate {
        CivilDate::parse(text).unwrap()
    }

    fn new_client(kind: PartyKind) -> NewClient {
        NewClient {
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
        }
    }

    fn client(crm: &dyn CrmBackend) -> ClientView {
        crm.create_client(&new_client(PartyKind::Client), None)
            .unwrap()
    }

    fn new_contact(client: ClientId) -> NewContact {
        NewContact {
            client,
            salutation: None,
            name: "Contact".into(),
            role: None,
            notes: None,
            emails: Vec::new(),
            phones: Vec::new(),
        }
    }

    fn contact(crm: &dyn CrmBackend, client: ClientId) -> ContactView {
        crm.create_contact(&new_contact(client), None).unwrap()
    }

    fn new_entry(client: ClientId, kind: HistoryKind) -> NewHistoryEntry {
        NewHistoryEntry {
            client,
            kind,
            occurred_on: date("2026-03-10"),
            text: "Called".into(),
            due_on: None,
        }
    }

    fn entry(crm: &dyn CrmBackend, client: ClientId) -> HistoryEntryView {
        crm.create_history_entry(&new_entry(client, HistoryKind::FollowUp), None)
            .unwrap()
    }

    fn history_of(client: ClientId) -> HistoryQuery {
        HistoryQuery {
            client,
            open_follow_ups_only: false,
        }
    }

    fn contacts_of(client: ClientId) -> ContactQuery {
        ContactQuery {
            client,
            archived: ArchivedFilter::Active,
        }
    }

    fn page(limit: u16) -> PageRequest {
        PageRequest {
            limit: Some(limit),
            cursor: None,
        }
    }

    #[test]
    fn a_client_is_created_with_every_field_and_reads_back_identically() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let request = NewClient {
            company: Some("Company".into()),
            salutation: Some("Dr".into()),
            address: Some("Line 1\r\nLine 2".into()),
            country: Some("IT".into()),
            website: Some("https://example.invalid".into()),
            application_info: Some("Portal".into()),
            vat_id: Some("IT000".into()),
            tax_code: Some("TC".into()),
            categories: vec!["legal".into(), "medical".into()],
            notes: Some("\u{1F600} notes".into()),
            locale: Some(wl_backend_api::Locale::It),
            emails: vec![
                channel("a@example.invalid", false),
                channel("b@example.invalid", true),
            ],
            phones: vec![channel("+39 (0)2 1234-56", true)],
            minimum_fee: Some(MinimumFee {
                amount: eur("10"),
                scope: MinimumFeeScope::Job,
            }),
            invoice_threshold: Some(eur("100.50")),
            invoice_period: Some(wl_backend_api::InvoicePeriod::Monthly),
            payment_terms_days: Some(30),
            ..new_client(PartyKind::Prospect)
        };

        let made = audited(&profile, "client.create", || {
            crm.create_client(&request, None)
        });
        let read = untouched(&profile, || crm.client(made.id)).unwrap();

        assert_eq!(read, made);
        assert_eq!(made.code, "CL-000001");
        assert_eq!(made.kind.value, Some(PartyKind::Prospect));
        assert_eq!(made.currency, "EUR");
        assert_eq!(made.address.as_deref(), Some("Line 1\r\nLine 2"));
        assert_eq!(made.categories, request.categories);
        assert_eq!(made.emails, request.emails);
        assert_eq!(made.phones, request.phones);
        assert_eq!(made.minimum_fee.unwrap().amount, eur("10.00"));
        assert_eq!(made.invoice_threshold, Some(eur("100.50")));
        assert_eq!(made.payment_terms_days, Some(30));
        assert_eq!(made.pm_contact, None);
    }

    #[test]
    fn a_keyed_create_replays_without_a_second_write() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let key = IdempotencyKey("k1".into());
        let request = new_client(PartyKind::Client);
        let first = crm.create_client(&request, Some(&key)).unwrap();

        let again = untouched(&profile, || crm.create_client(&request, Some(&key))).unwrap();

        assert_eq!(again, first);
        refused(&profile, BackendError::IdempotencyMismatch, || {
            crm.create_client(&new_client(PartyKind::Prospect), Some(&key))
        });
    }

    #[test]
    fn a_client_with_a_bad_field_is_refused_and_nothing_is_written() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let base = || new_client(PartyKind::Client);
        let fee = |amount: Amount| {
            Some(MinimumFee {
                amount,
                scope: MinimumFeeScope::Job,
            })
        };
        let cases = [
            (
                NewClient {
                    name: "  ".into(),
                    ..base()
                },
                invalid(FieldId::ClientName, FieldReason::Required),
            ),
            (
                NewClient {
                    country: Some("Italy".into()),
                    ..base()
                },
                invalid(FieldId::ClientCountry, FieldReason::Malformed),
            ),
            (
                NewClient {
                    categories: vec!["a".into(), "a".into()],
                    ..base()
                },
                invalid(FieldId::ClientCategories, FieldReason::Duplicate),
            ),
            (
                NewClient {
                    currency: Some("XXX".into()),
                    ..base()
                },
                BackendError::UnknownCurrency,
            ),
            (
                NewClient {
                    currency: Some("USD".into()),
                    minimum_fee: fee(eur("1")),
                    ..base()
                },
                BackendError::CurrencyMismatch,
            ),
            (
                NewClient {
                    minimum_fee: fee(eur("1.001")),
                    ..base()
                },
                invalid(FieldId::ClientMinimumFee, FieldReason::ExcessScale),
            ),
            (
                NewClient {
                    invoice_threshold: Some(eur("-1")),
                    ..base()
                },
                invalid(FieldId::ClientInvoiceThreshold, FieldReason::OutOfRange),
            ),
            (
                NewClient {
                    payment_terms_days: Some(366),
                    ..base()
                },
                invalid(FieldId::ClientPaymentTerms, FieldReason::OutOfRange),
            ),
        ];

        for (request, expected) in cases {
            refused(&profile, expected, || crm.create_client(&request, None));
        }
    }

    #[test]
    fn channel_lists_need_exactly_one_primary_and_well_formed_values() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let emails = |emails| NewClient {
            emails,
            ..new_client(PartyKind::Client)
        };
        let phones = |phones| NewClient {
            phones,
            ..new_client(PartyKind::Client)
        };
        let primary_required = rule(RuleViolation::PrimaryChannelRequired);
        let long_email = format!("{}@x", "a".repeat(253));
        let cases = [
            (emails(vec![channel("a@x", false)]), primary_required),
            (
                emails(vec![channel("a@x", true), channel("b@x", true)]),
                primary_required,
            ),
            (
                emails(vec![channel("a@@x", true)]),
                invalid(FieldId::ClientEmails, FieldReason::Malformed),
            ),
            (
                emails(vec![channel(&long_email, true)]),
                invalid(FieldId::ClientEmails, FieldReason::TooLong),
            ),
            (
                phones(vec![channel("12a", true)]),
                invalid(FieldId::ClientPhones, FieldReason::Malformed),
            ),
            (
                phones(vec![channel(&"1".repeat(33), true)]),
                invalid(FieldId::ClientPhones, FieldReason::TooLong),
            ),
        ];

        for (request, expected) in cases {
            refused(&profile, expected, || crm.create_client(&request, None));
        }
    }

    #[test]
    fn text_limits_are_counted_in_characters() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let request = |name: String, notes: String| NewClient {
            name,
            notes: Some(notes),
            ..new_client(PartyKind::Client)
        };
        let line = "\u{e8}".repeat(512);
        let block = "\u{e8}".repeat(65_536);

        let made = crm
            .create_client(&request(line.clone(), block.clone()), None)
            .unwrap();

        assert_eq!((made.name, made.notes), (line.clone(), Some(block.clone())));
        let cases = [
            (
                request(format!("{line}x"), String::new()),
                invalid(FieldId::ClientName, FieldReason::TooLong),
            ),
            (
                request("n".into(), format!("{block}x")),
                invalid(FieldId::ClientNotes, FieldReason::TooLong),
            ),
            (
                request("n\0".into(), String::new()),
                invalid(FieldId::ClientName, FieldReason::Malformed),
            ),
        ];
        for (request, expected) in cases {
            refused(&profile, expected, || crm.create_client(&request, None));
        }
    }

    #[test]
    fn an_update_changes_only_the_patched_fields_and_advances_the_revision() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let made = client(crm);
        let pm = contact(crm, made.id);
        let patch = ClientPatch {
            company: Patch::Set("Company".into()),
            emails: Some(vec![channel("a@x", true)]),
            categories: Some(vec!["legal".into()]),
            pm_contact: Patch::Set(pm.id),
            ..ClientPatch::default()
        };

        let changed = audited(&profile, "client.update", || {
            crm.update_client(made.id, made.revision, &patch)
        });

        assert_eq!(changed.revision, made.revision + 1);
        assert_eq!(changed.name, made.name);
        assert_eq!(changed.company.as_deref(), Some("Company"));
        assert_eq!(changed.pm_contact, Some(pm.id));
        assert_eq!(crm.client(made.id).unwrap(), changed);
        refused(&profile, BackendError::Conflict, || {
            crm.update_client(made.id, made.revision, &patch)
        });
    }

    #[test]
    fn a_pm_contact_must_be_an_active_contact_of_the_client() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let made = client(crm);
        let foreign = contact(crm, client(crm).id);
        let archived = contact(crm, made.id);
        crm.archive_contact(archived.id, archived.revision).unwrap();
        let cases = [
            (foreign.id, rule(RuleViolation::ClientMismatch)),
            (archived.id, rule(RuleViolation::ArchivedReference)),
            (ContactId(unknown()), BackendError::NotFound),
        ];

        for (pm, expected) in cases {
            let patch = ClientPatch {
                pm_contact: Patch::Set(pm),
                ..ClientPatch::default()
            };
            refused(&profile, expected, || {
                crm.update_client(made.id, made.revision, &patch)
            });
        }
    }

    #[test]
    fn a_currency_change_restates_or_clears_the_money_of_the_client() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let request = NewClient {
            invoice_threshold: Some(eur("5")),
            ..new_client(PartyKind::Client)
        };
        let made = crm.create_client(&request, None).unwrap();
        let usd = ClientPatch {
            currency: Some("USD".into()),
            ..ClientPatch::default()
        };

        refused(
            &profile,
            rule(RuleViolation::FinancialRestatementRequired),
            || crm.update_client(made.id, made.revision, &usd),
        );
        let cleared = ClientPatch {
            invoice_threshold: Patch::Clear,
            ..usd
        };
        let changed = crm.update_client(made.id, made.revision, &cleared).unwrap();

        assert_eq!(changed.currency, "USD");
        assert_eq!(changed.invoice_threshold, None);
    }

    #[test]
    fn converting_a_prospect_keeps_its_id_contacts_and_history() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let prospect = crm
            .create_client(&new_client(PartyKind::Prospect), None)
            .unwrap();
        let person = contact(crm, prospect.id);
        let call = entry(crm, prospect.id);

        refused(&profile, BackendError::Conflict, || {
            crm.convert_prospect(prospect.id, prospect.revision + 1)
        });
        let converted = audited(&profile, "client.convert_prospect", || {
            crm.convert_prospect(prospect.id, prospect.revision)
        });

        assert_eq!(
            (converted.id, &converted.code),
            (prospect.id, &prospect.code)
        );
        assert_eq!(converted.kind.value, Some(PartyKind::Client));
        assert!(converted.converted_at.is_some());
        let contacts = crm.list_contacts(&contacts_of(prospect.id), &page(10));
        assert_eq!(contacts.unwrap().rows, [person]);
        let history = crm.list_history(&history_of(prospect.id), &page(10));
        assert_eq!(history.unwrap().rows, [call]);
        refused(&profile, rule(RuleViolation::NotAProspect), || {
            crm.convert_prospect(prospect.id, converted.revision)
        });
    }

    #[test]
    fn archiving_a_client_needs_a_confirmation() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let made = client(crm);

        refused(&profile, BackendError::ConfirmationRequired, || {
            crm.archive_client(made.id, made.revision, Execution::Unconfirmed)
        });
        refused(&profile, BackendError::Conflict, || {
            crm.archive_client(made.id, made.revision + 1, Execution::Unconfirmed)
        });
        let planned = untouched(&profile, || {
            crm.archive_client(made.id, made.revision, Execution::DryRun)
        });
        let Ok(Outcome::Planned(plan)) = planned else {
            panic!("a dry run returns the plan");
        };
        assert_eq!(plan.affected[0].code.as_deref(), Some(made.code.as_str()));
        assert_eq!(plan.consequences[0].code, ConsequenceCode::RecordArchived);

        let applied = audited(&profile, "client.archive", || {
            crm.archive_client(made.id, made.revision, Execution::Confirm(plan.token))
        });

        let Outcome::Applied(archived) = applied else {
            panic!("a confirmation applies the plan");
        };
        assert!(archived.archived_at.is_some());
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            crm.archive_client(made.id, archived.revision, owner())
        });
    }

    #[test]
    fn an_archived_client_can_be_unarchived() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let made = client(crm);
        let Ok(Outcome::Applied(archived)) = crm.archive_client(made.id, made.revision, owner())
        else {
            panic!("the owner archives");
        };

        refused(&profile, BackendError::Conflict, || {
            crm.unarchive_client(made.id, made.revision)
        });
        let restored = audited(&profile, "client.unarchive", || {
            crm.unarchive_client(made.id, archived.revision)
        });

        assert_eq!(restored.archived_at, None);
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            crm.unarchive_client(made.id, restored.revision)
        });
    }

    #[test]
    fn the_client_list_is_paged_filtered_and_searched() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let named = |name: &str, kind| {
            let request = NewClient {
                name: name.into(),
                ..new_client(kind)
            };
            crm.create_client(&request, None).unwrap()
        };
        let alpha = named("Alpha", PartyKind::Client);
        let beta = named("Beta", PartyKind::Prospect);
        let gone = named("Gone", PartyKind::Client);
        crm.archive_client(gone.id, gone.revision, owner()).unwrap();
        let ids = |query: ClientQuery| -> Vec<ClientId> {
            let rows = crm.list_clients(&query, &page(10)).unwrap().rows;
            rows.iter().map(|row| row.id).collect()
        };

        let first = untouched(&profile, || {
            crm.list_clients(&ClientQuery::default(), &page(1))
        })
        .unwrap();
        let rest = PageRequest {
            limit: Some(1),
            cursor: first.next.clone(),
        };
        let second = crm.list_clients(&ClientQuery::default(), &rest).unwrap();

        let mut seen = [first.rows[0].id, second.rows[0].id];
        seen.sort();
        let mut active = [alpha.id, beta.id];
        active.sort();
        assert_eq!(seen, active);
        assert_eq!(second.next, None);
        let prospects = ClientQuery {
            kind: Some(PartyKind::Prospect),
            ..ClientQuery::default()
        };
        assert_eq!(ids(prospects), [beta.id]);
        let archived = ClientQuery {
            archived: ArchivedFilter::Archived,
            ..ClientQuery::default()
        };
        assert_eq!(ids(archived), [gone.id]);
        let search = ClientQuery {
            search: Some("ALPH".into()),
            ..ClientQuery::default()
        };
        assert_eq!(ids(search), [alpha.id]);
    }

    #[test]
    fn a_list_request_out_of_bounds_is_refused() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let long = ClientQuery {
            search: Some("a".repeat(101)),
            ..ClientQuery::default()
        };

        refused(&profile, BackendError::InvalidValue, || {
            crm.list_clients(&long, &page(1))
        });
        let too_many = crm.list_clients(&ClientQuery::default(), &page(501));
        assert_eq!(too_many.unwrap_err().code(), "INVALID_REQUEST");
    }

    #[test]
    fn unknown_ids_are_not_found() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let client = ClientId(unknown());

        refused(&profile, BackendError::NotFound, || crm.client(client));
        refused(&profile, BackendError::NotFound, || {
            crm.update_client(client, 0, &ClientPatch::default())
        });
        refused(&profile, BackendError::NotFound, || {
            crm.convert_prospect(client, 0)
        });
        refused(&profile, BackendError::NotFound, || {
            crm.archive_client(client, 0, Execution::Unconfirmed)
        });
        refused(&profile, BackendError::NotFound, || {
            crm.unarchive_client(client, 0)
        });
        refused(&profile, BackendError::NotFound, || {
            crm.list_contacts(&contacts_of(client), &page(1))
        });
        refused(&profile, BackendError::NotFound, || {
            crm.contact(ContactId(unknown()))
        });
        refused(&profile, BackendError::NotFound, || {
            crm.create_contact(&new_contact(client), None)
        });
        refused(&profile, BackendError::NotFound, || {
            crm.update_contact(ContactId(unknown()), 0, &ContactPatch::default())
        });
        refused(&profile, BackendError::NotFound, || {
            crm.archive_contact(ContactId(unknown()), 0)
        });
        refused(&profile, BackendError::NotFound, || {
            crm.unarchive_contact(ContactId(unknown()), 0)
        });
        refused(&profile, BackendError::NotFound, || {
            crm.list_history(&history_of(client), &page(1))
        });
        refused(&profile, BackendError::NotFound, || {
            crm.create_history_entry(&new_entry(client, HistoryKind::Note), None)
        });
        refused(&profile, BackendError::NotFound, || {
            crm.update_history_entry(HistoryEntryId(unknown()), 0, &HistoryPatch::default())
        });
    }

    #[test]
    fn contacts_are_created_read_updated_and_listed() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let owner = client(crm);
        let request = NewContact {
            role: Some("PM".into()),
            emails: vec![channel("c@x", true)],
            phones: vec![channel("123", true)],
            ..new_contact(owner.id)
        };

        let made = audited(&profile, "contact.create", || {
            crm.create_contact(&request, None)
        });
        assert_eq!(untouched(&profile, || crm.contact(made.id)).unwrap(), made);
        assert_eq!(
            (&made.emails, &made.phones),
            (&request.emails, &request.phones)
        );
        let patch = ContactPatch {
            name: Some("Renamed".into()),
            role: Patch::Clear,
            phones: Some(Vec::new()),
            ..ContactPatch::default()
        };
        let changed = audited(&profile, "contact.update", || {
            crm.update_contact(made.id, made.revision, &patch)
        });

        assert_eq!(changed.name, "Renamed");
        assert_eq!((changed.role.as_ref(), changed.phones.len()), (None, 0));
        assert_eq!(changed.emails, made.emails);
        let listed = untouched(&profile, || {
            crm.list_contacts(&contacts_of(owner.id), &page(10))
        });
        assert_eq!(listed.unwrap().rows, [changed]);
        refused(&profile, BackendError::Conflict, || {
            crm.update_contact(made.id, made.revision, &patch)
        });
        let unnamed = NewContact {
            name: String::new(),
            ..new_contact(owner.id)
        };
        refused(
            &profile,
            invalid(FieldId::ContactName, FieldReason::Required),
            || crm.create_contact(&unnamed, None),
        );
    }

    #[test]
    fn a_contact_is_archived_and_unarchived() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let made = contact(crm, client(crm).id);

        refused(&profile, BackendError::Conflict, || {
            crm.archive_contact(made.id, made.revision + 1)
        });
        let archived = audited(&profile, "contact.archive", || {
            crm.archive_contact(made.id, made.revision)
        });
        assert!(archived.archived_at.is_some());
        let active = crm.list_contacts(&contacts_of(made.client), &page(10));
        assert_eq!(active.unwrap().rows, []);
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            crm.archive_contact(made.id, archived.revision)
        });
        refused(&profile, BackendError::Conflict, || {
            crm.unarchive_contact(made.id, made.revision)
        });
        let restored = audited(&profile, "contact.unarchive", || {
            crm.unarchive_contact(made.id, archived.revision)
        });
        assert_eq!(restored.archived_at, None);
    }

    #[test]
    fn a_follow_up_is_created_done_and_reopened() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let owner = client(crm);
        let request = NewHistoryEntry {
            due_on: Some(date("2026-03-10")),
            ..new_entry(owner.id, HistoryKind::FollowUp)
        };
        let open = HistoryQuery {
            open_follow_ups_only: true,
            ..history_of(owner.id)
        };
        let done = |done| HistoryPatch {
            done: Some(done),
            ..HistoryPatch::default()
        };

        let made = audited(&profile, "history.create", || {
            crm.create_history_entry(&request, None)
        });
        let finished = audited(&profile, "history.update", || {
            crm.update_history_entry(made.id, made.revision, &done(true))
        });

        assert_eq!(made.due_on, request.due_on);
        assert!(finished.done_at.is_some());
        let remaining = untouched(&profile, || crm.list_history(&open, &page(10)));
        assert_eq!(remaining.unwrap().rows, []);
        refused(&profile, BackendError::Conflict, || {
            crm.update_history_entry(made.id, made.revision, &done(false))
        });
        let reopened = crm
            .update_history_entry(made.id, finished.revision, &done(false))
            .unwrap();
        assert_eq!(reopened.done_at, None);
    }

    #[test]
    fn history_entries_keep_their_date_and_kind_rules() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let owner = client(crm);
        let due = |kind, day| NewHistoryEntry {
            due_on: Some(date(day)),
            ..new_entry(owner.id, kind)
        };
        let not_allowed = invalid(FieldId::HistoryDueOn, FieldReason::Malformed);
        let date_order = invalid(FieldId::HistoryDueOn, FieldReason::DateOrder);

        refused(&profile, not_allowed, || {
            crm.create_history_entry(&due(HistoryKind::Note, "2026-03-11"), None)
        });
        refused(&profile, date_order, || {
            crm.create_history_entry(&due(HistoryKind::FollowUp, "2026-03-09"), None)
        });
        let empty = NewHistoryEntry {
            text: String::new(),
            ..new_entry(owner.id, HistoryKind::Note)
        };
        refused(
            &profile,
            invalid(FieldId::HistoryText, FieldReason::Required),
            || crm.create_history_entry(&empty, None),
        );
        let follow_up = crm
            .create_history_entry(&due(HistoryKind::FollowUp, "2026-03-11"), None)
            .unwrap();
        let later = HistoryPatch {
            occurred_on: Some(date("2026-03-12")),
            ..HistoryPatch::default()
        };
        refused(&profile, date_order, || {
            crm.update_history_entry(follow_up.id, follow_up.revision, &later)
        });
        let note = crm
            .create_history_entry(&new_entry(owner.id, HistoryKind::Note), None)
            .unwrap();
        let done = HistoryPatch {
            done: Some(true),
            ..HistoryPatch::default()
        };
        refused(
            &profile,
            invalid(FieldId::HistoryDone, FieldReason::Malformed),
            || crm.update_history_entry(note.id, note.revision, &done),
        );
    }

    #[test]
    fn contact_and_history_pages_continue_from_their_cursor() {
        let profile = Profile::new();
        let crm: &dyn CrmBackend = &profile.gui;
        let owner = client(crm);
        let people = [contact(crm, owner.id), contact(crm, owner.id)];
        let calls = [entry(crm, owner.id), entry(crm, owner.id)];
        let after = |cursor| PageRequest {
            limit: Some(1),
            cursor,
        };

        let query = contacts_of(owner.id);
        let first = crm.list_contacts(&query, &after(None)).unwrap();
        let second = crm.list_contacts(&query, &after(first.next)).unwrap();
        let mut seen = [first.rows[0].id, second.rows[0].id];
        seen.sort();
        let mut expected = people.map(|person| person.id);
        expected.sort();
        assert_eq!((seen, second.next), (expected, None));

        let query = history_of(owner.id);
        let first = crm.list_history(&query, &after(None)).unwrap();
        let second = crm.list_history(&query, &after(first.next)).unwrap();
        let mut seen = [first.rows[0].id.0, second.rows[0].id.0].map(|id| id.to_string());
        seen.sort();
        let mut expected = calls.map(|call| call.id.0.to_string());
        expected.sort();
        assert_eq!((seen, second.next), (expected, None));
    }

    #[test]
    fn a_read_only_caller_cannot_write() {
        let profile = Profile::new();
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
        let cli = profile.external(ExternalInterface::Cli);
        let crm: &dyn CrmBackend = &cli;

        refused(&profile, BackendError::AccessDenied, || {
            crm.create_client(&new_client(PartyKind::Client), None)
        });
    }
}
