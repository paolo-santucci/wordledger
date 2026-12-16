//! The business contract composed over the local profile.
//!
//! A trait impl cannot be split, so the impl blocks of CRM, pricing, work and
//! quotes are written here and each method calls the function of the same name
//! in the module that owns it. The finance traits are composed in `finance`
//! and `finance_settings`.

use std::sync::Arc;

use wl_application::runner::UseCase;
use wl_backend_api::{
    BusinessSettingsAdmin, CatalogQuery, CivilDateTime, ClientId, ClientPatch, ClientQuery,
    ClientRow, ClientView, ContactId, ContactPatch, ContactQuery, ContactView, ConversionTarget,
    ConversionView, CopyPrices, CrmBackend, Execution, HistoryEntryId, HistoryEntryView,
    HistoryPatch, HistoryQuery, IdempotencyKey, ItemPreview, JobId, JobPatch, JobQuery, JobRow,
    JobView, Membership, NewClient, NewContact, NewHistoryEntry, NewJob, NewPrice, NewProject,
    NewQuote, NewService, NewServiceGroup, NewSpecialStatus, NewUnit, NewUnitRatio, OperationId,
    Outcome, Page, PageRequest, PriceId, PriceKey, PricePatch, PriceQuery, PriceResolution,
    PriceView, PricingBackend, PricingView, ProjectId, ProjectPatch, ProjectQuery, ProjectRow,
    ProjectView, QuoteBackend, QuoteDecision, QuoteId, QuotePatch, QuoteQuery, QuoteRow, QuoteView,
    Result, ServiceGroupId, ServiceGroupPatch, ServiceGroupView, ServiceId, ServicePatch,
    ServiceQuery, ServiceView, SpecialStatusId, SpecialStatusPatch, SpecialStatusView, UnitId,
    UnitPatch, UnitRatioId, UnitRatioPatch, UnitRatioView, UnitView, WorkBackend, WorkflowMode,
    WorkflowView,
};
use wl_persistence::{Sha256Fingerprinter, SqliteBusinessStore, SqliteLocalCalendar};
use wl_platform::RandomIdSource;

use crate::{Caller, CallerGate, GuiBackend, LocalBackend, Locks, SharedClock};

mod catalog;
mod crm;
pub(crate) mod documents;
pub(crate) mod files;
mod finance;
mod finance_settings;
mod pricing;
mod projects;
mod quotes;
mod settings;
mod templates;
#[cfg(test)]
mod test_support;
mod work;
mod workspace;

pub(crate) type Runner = UseCase<SqliteBusinessStore, Locks, CallerGate, Sha256Fingerprinter>;

/// The use-case runner, composed for a caller that may run `op`. A refused
/// external caller is turned away before the profile is touched.
fn runner(backend: &LocalBackend, op: OperationId) -> Result<Runner> {
    backend.precheck(op)?;
    Ok(UseCase::new(
        backend.store(),
        backend.locks()?,
        backend.gate(),
        Sha256Fingerprinter,
        Box::new(SharedClock(Arc::clone(&backend.clock))),
        Box::new(SqliteLocalCalendar),
        Box::new(RandomIdSource),
        backend.actor(),
    ))
}

/// A runner for a step the application takes by itself inside an operation that
/// was already admitted, under the caller's audit actor.
fn internal_runner(backend: &LocalBackend) -> Result<Runner> {
    Ok(UseCase::new(
        backend.store(),
        backend.locks()?,
        CallerGate {
            caller: Caller::Gui,
            policy: backend.policy_path(),
        },
        Sha256Fingerprinter,
        Box::new(SharedClock(Arc::clone(&backend.clock))),
        Box::new(SqliteLocalCalendar),
        Box::new(RandomIdSource),
        backend.actor(),
    ))
}

impl LocalBackend {
    fn local(&self) -> &LocalBackend {
        self
    }
}

impl GuiBackend {
    fn local(&self) -> &LocalBackend {
        &self.0
    }
}

/// The external contract, identical for both backends.
macro_rules! compose_business {
    ($backend:ty) => {
        impl CrmBackend for $backend {
            fn list_clients(&self, q: &ClientQuery, p: &PageRequest) -> Result<Page<ClientRow>> {
                crm::list_clients(self.local(), q, p)
            }

            fn client(&self, id: ClientId) -> Result<ClientView> {
                crm::client(self.local(), id)
            }

            fn create_client(
                &self,
                r: &NewClient,
                key: Option<&IdempotencyKey>,
            ) -> Result<ClientView> {
                crm::create_client(self.local(), r, key)
            }

            fn update_client(&self, id: ClientId, rev: i64, p: &ClientPatch) -> Result<ClientView> {
                crm::update_client(self.local(), id, rev, p)
            }

            fn convert_prospect(&self, id: ClientId, rev: i64) -> Result<ClientView> {
                crm::convert_prospect(self.local(), id, rev)
            }

            fn archive_client(
                &self,
                id: ClientId,
                rev: i64,
                ex: Execution,
            ) -> Result<Outcome<ClientView>> {
                crm::archive_client(self.local(), id, rev, ex)
            }

            fn unarchive_client(&self, id: ClientId, rev: i64) -> Result<ClientView> {
                crm::unarchive_client(self.local(), id, rev)
            }

            fn list_contacts(
                &self,
                q: &ContactQuery,
                p: &PageRequest,
            ) -> Result<Page<ContactView>> {
                crm::list_contacts(self.local(), q, p)
            }

            fn contact(&self, id: ContactId) -> Result<ContactView> {
                crm::contact(self.local(), id)
            }

            fn create_contact(
                &self,
                r: &NewContact,
                key: Option<&IdempotencyKey>,
            ) -> Result<ContactView> {
                crm::create_contact(self.local(), r, key)
            }

            fn update_contact(
                &self,
                id: ContactId,
                rev: i64,
                p: &ContactPatch,
            ) -> Result<ContactView> {
                crm::update_contact(self.local(), id, rev, p)
            }

            fn archive_contact(&self, id: ContactId, rev: i64) -> Result<ContactView> {
                crm::archive_contact(self.local(), id, rev)
            }

            fn unarchive_contact(&self, id: ContactId, rev: i64) -> Result<ContactView> {
                crm::unarchive_contact(self.local(), id, rev)
            }

            fn list_history(
                &self,
                q: &HistoryQuery,
                p: &PageRequest,
            ) -> Result<Page<HistoryEntryView>> {
                crm::list_history(self.local(), q, p)
            }

            fn create_history_entry(
                &self,
                r: &NewHistoryEntry,
                key: Option<&IdempotencyKey>,
            ) -> Result<HistoryEntryView> {
                crm::create_history_entry(self.local(), r, key)
            }

            fn update_history_entry(
                &self,
                id: HistoryEntryId,
                rev: i64,
                p: &HistoryPatch,
            ) -> Result<HistoryEntryView> {
                crm::update_history_entry(self.local(), id, rev, p)
            }
        }

        impl PricingBackend for $backend {
            fn list_service_groups(
                &self,
                q: &CatalogQuery,
                p: &PageRequest,
            ) -> Result<Page<ServiceGroupView>> {
                catalog::list_service_groups(self.local(), q, p)
            }

            fn create_service_group(
                &self,
                r: &NewServiceGroup,
                key: Option<&IdempotencyKey>,
            ) -> Result<ServiceGroupView> {
                catalog::create_service_group(self.local(), r, key)
            }

            fn update_service_group(
                &self,
                id: ServiceGroupId,
                rev: i64,
                p: &ServiceGroupPatch,
            ) -> Result<ServiceGroupView> {
                catalog::update_service_group(self.local(), id, rev, p)
            }

            fn archive_service_group(
                &self,
                id: ServiceGroupId,
                rev: i64,
            ) -> Result<ServiceGroupView> {
                catalog::archive_service_group(self.local(), id, rev)
            }

            fn unarchive_service_group(
                &self,
                id: ServiceGroupId,
                rev: i64,
            ) -> Result<ServiceGroupView> {
                catalog::unarchive_service_group(self.local(), id, rev)
            }

            fn list_services(
                &self,
                q: &ServiceQuery,
                p: &PageRequest,
            ) -> Result<Page<ServiceView>> {
                catalog::list_services(self.local(), q, p)
            }

            fn service(&self, id: ServiceId) -> Result<ServiceView> {
                catalog::service(self.local(), id)
            }

            fn create_service(
                &self,
                r: &NewService,
                key: Option<&IdempotencyKey>,
            ) -> Result<ServiceView> {
                catalog::create_service(self.local(), r, key)
            }

            fn update_service(
                &self,
                id: ServiceId,
                rev: i64,
                p: &ServicePatch,
            ) -> Result<ServiceView> {
                catalog::update_service(self.local(), id, rev, p)
            }

            fn archive_service(&self, id: ServiceId, rev: i64) -> Result<ServiceView> {
                catalog::archive_service(self.local(), id, rev)
            }

            fn unarchive_service(&self, id: ServiceId, rev: i64) -> Result<ServiceView> {
                catalog::unarchive_service(self.local(), id, rev)
            }

            fn list_units(&self, q: &CatalogQuery, p: &PageRequest) -> Result<Page<UnitView>> {
                catalog::list_units(self.local(), q, p)
            }

            fn create_unit(
                &self,
                r: &NewUnit,
                key: Option<&IdempotencyKey>,
                ex: Execution,
            ) -> Result<Outcome<UnitView>> {
                catalog::create_unit(self.local(), r, key, ex)
            }

            fn update_unit(
                &self,
                id: UnitId,
                rev: i64,
                p: &UnitPatch,
                ex: Execution,
            ) -> Result<Outcome<UnitView>> {
                catalog::update_unit(self.local(), id, rev, p, ex)
            }

            fn archive_unit(
                &self,
                id: UnitId,
                rev: i64,
                ex: Execution,
            ) -> Result<Outcome<UnitView>> {
                catalog::archive_unit(self.local(), id, rev, ex)
            }

            fn unarchive_unit(
                &self,
                id: UnitId,
                rev: i64,
                ex: Execution,
            ) -> Result<Outcome<UnitView>> {
                catalog::unarchive_unit(self.local(), id, rev, ex)
            }

            fn list_ratios(
                &self,
                q: &CatalogQuery,
                p: &PageRequest,
            ) -> Result<Page<UnitRatioView>> {
                catalog::list_ratios(self.local(), q, p)
            }

            fn create_ratio(
                &self,
                r: &NewUnitRatio,
                key: Option<&IdempotencyKey>,
                ex: Execution,
            ) -> Result<Outcome<UnitRatioView>> {
                catalog::create_ratio(self.local(), r, key, ex)
            }

            fn update_ratio(
                &self,
                id: UnitRatioId,
                rev: i64,
                p: &UnitRatioPatch,
                ex: Execution,
            ) -> Result<Outcome<UnitRatioView>> {
                catalog::update_ratio(self.local(), id, rev, p, ex)
            }

            fn archive_ratio(
                &self,
                id: UnitRatioId,
                rev: i64,
                ex: Execution,
            ) -> Result<Outcome<UnitRatioView>> {
                catalog::archive_ratio(self.local(), id, rev, ex)
            }

            fn list_prices(&self, q: &PriceQuery, p: &PageRequest) -> Result<Page<PriceView>> {
                pricing::list_prices(self.local(), q, p)
            }

            fn price(&self, id: PriceId) -> Result<PriceView> {
                pricing::price(self.local(), id)
            }

            fn create_price(
                &self,
                r: &NewPrice,
                key: Option<&IdempotencyKey>,
                ex: Execution,
            ) -> Result<Outcome<PriceView>> {
                pricing::create_price(self.local(), r, key, ex)
            }

            fn update_price(
                &self,
                id: PriceId,
                rev: i64,
                p: &PricePatch,
                ex: Execution,
            ) -> Result<Outcome<PriceView>> {
                pricing::update_price(self.local(), id, rev, p, ex)
            }

            fn archive_price(
                &self,
                id: PriceId,
                rev: i64,
                ex: Execution,
            ) -> Result<Outcome<PriceView>> {
                pricing::archive_price(self.local(), id, rev, ex)
            }

            fn unarchive_price(
                &self,
                id: PriceId,
                rev: i64,
                ex: Execution,
            ) -> Result<Outcome<PriceView>> {
                pricing::unarchive_price(self.local(), id, rev, ex)
            }

            fn copy_prices_to_client(
                &self,
                r: &CopyPrices,
                key: Option<&IdempotencyKey>,
                ex: Execution,
            ) -> Result<Outcome<Vec<PriceView>>> {
                pricing::copy_prices_to_client(self.local(), r, key, ex)
            }

            fn resolve_price(&self, r: &PriceKey) -> Result<PriceResolution> {
                pricing::resolve_price(self.local(), r)
            }

            fn preview_item(&self, r: &ItemPreview) -> Result<PricingView> {
                pricing::preview_item(self.local(), r)
            }
        }

        impl WorkBackend for $backend {
            fn workflow(&self) -> Result<WorkflowView> {
                settings::workflow(self.local())
            }

            fn list_special_statuses(
                &self,
                q: &CatalogQuery,
                p: &PageRequest,
            ) -> Result<Page<SpecialStatusView>> {
                settings::list_special_statuses(self.local(), q, p)
            }

            fn list_projects(&self, q: &ProjectQuery, p: &PageRequest) -> Result<Page<ProjectRow>> {
                projects::list_projects(self.local(), q, p)
            }

            fn project(&self, id: ProjectId) -> Result<ProjectView> {
                projects::project(self.local(), id)
            }

            fn create_project(
                &self,
                r: &NewProject,
                key: Option<&IdempotencyKey>,
            ) -> Result<ProjectView> {
                projects::create_project(self.local(), r, key)
            }

            fn update_project(
                &self,
                id: ProjectId,
                rev: i64,
                p: &ProjectPatch,
            ) -> Result<ProjectView> {
                projects::update_project(self.local(), id, rev, p)
            }

            fn complete_project(
                &self,
                id: ProjectId,
                rev: i64,
                completed_at: CivilDateTime,
            ) -> Result<ProjectView> {
                projects::complete_project(self.local(), id, rev, completed_at)
            }

            fn reopen_project(&self, id: ProjectId, rev: i64) -> Result<ProjectView> {
                projects::reopen_project(self.local(), id, rev)
            }

            fn cancel_project(
                &self,
                id: ProjectId,
                rev: i64,
                ex: Execution,
            ) -> Result<Outcome<ProjectView>> {
                projects::cancel_project(self.local(), id, rev, ex)
            }

            fn list_jobs(&self, q: &JobQuery, p: &PageRequest) -> Result<Page<JobRow>> {
                work::list_jobs(self.local(), q, p)
            }

            fn job(&self, id: JobId) -> Result<JobView> {
                work::job(self.local(), id)
            }

            fn create_job(&self, r: &NewJob, key: Option<&IdempotencyKey>) -> Result<JobView> {
                work::create_job(self.local(), r, key)
            }

            fn update_job(&self, id: JobId, rev: i64, p: &JobPatch) -> Result<JobView> {
                work::update_job(self.local(), id, rev, p)
            }

            fn complete_job(
                &self,
                id: JobId,
                rev: i64,
                completed_at: CivilDateTime,
            ) -> Result<JobView> {
                work::complete_job(self.local(), id, rev, completed_at)
            }

            fn reopen_job(&self, id: JobId, rev: i64) -> Result<JobView> {
                work::reopen_job(self.local(), id, rev)
            }

            fn reassign_job(&self, id: JobId, rev: i64, to: Membership) -> Result<JobView> {
                work::reassign_job(self.local(), id, rev, to)
            }

            fn cancel_job(&self, id: JobId, rev: i64, ex: Execution) -> Result<Outcome<JobView>> {
                work::cancel_job(self.local(), id, rev, ex)
            }
        }

        impl QuoteBackend for $backend {
            fn list_quotes(&self, q: &QuoteQuery, p: &PageRequest) -> Result<Page<QuoteRow>> {
                quotes::list_quotes(self.local(), q, p)
            }

            fn quote(&self, id: QuoteId) -> Result<QuoteView> {
                quotes::quote(self.local(), id)
            }

            fn create_quote(
                &self,
                r: &NewQuote,
                key: Option<&IdempotencyKey>,
            ) -> Result<QuoteView> {
                quotes::create_quote(self.local(), r, key)
            }

            fn update_quote(&self, id: QuoteId, rev: i64, p: &QuotePatch) -> Result<QuoteView> {
                quotes::update_quote(self.local(), id, rev, p)
            }

            fn decide_quote(&self, id: QuoteId, rev: i64, d: QuoteDecision) -> Result<QuoteView> {
                quotes::decide_quote(self.local(), id, rev, d)
            }

            fn clone_quote(&self, id: QuoteId, key: Option<&IdempotencyKey>) -> Result<QuoteView> {
                quotes::clone_quote(self.local(), id, key)
            }

            fn convert_quote(
                &self,
                id: QuoteId,
                rev: i64,
                to: ConversionTarget,
                key: Option<&IdempotencyKey>,
            ) -> Result<ConversionView> {
                quotes::convert_quote(self.local(), id, rev, to, key)
            }
        }
    };
}

compose_business!(LocalBackend);
compose_business!(GuiBackend);

/// Owner-only: no external backend implements it.
impl BusinessSettingsAdmin for GuiBackend {
    fn set_workflow_mode(&self, mode: WorkflowMode, rev: i64) -> Result<WorkflowView> {
        settings::set_workflow_mode(self.local(), mode, rev)
    }

    fn define_special_status(&self, r: &NewSpecialStatus) -> Result<SpecialStatusView> {
        settings::define_special_status(self.local(), r)
    }

    fn update_special_status(
        &self,
        id: SpecialStatusId,
        rev: i64,
        p: &SpecialStatusPatch,
    ) -> Result<SpecialStatusView> {
        settings::update_special_status(self.local(), id, rev, p)
    }

    fn archive_special_status(&self, id: SpecialStatusId, rev: i64) -> Result<SpecialStatusView> {
        settings::archive_special_status(self.local(), id, rev)
    }
}

#[cfg(test)]
mod tests {
    use wl_application::runner::PlanBody;
    use wl_backend_api::{
        AccessMode, Amount, AppliesTo, BackendError, BusinessSettingsAdmin, CatalogQuery,
        ClientQuery, ClientView, ContactQuery, CrmBackend, Cursor, Execution, ExternalInterface,
        FinanceBackend, FinancialPreview, InvoiceQuery, JobQuery, NewClient, NewContact,
        NewService, NewServiceGroup, NewSpecialStatus, NewUnit, OperationId, Outcome, Page,
        PageRequest, PartyKind, Plan, PricingBackend, ProvisionalNumber, QuoteBackend, QuoteQuery,
        RecordId, RecordKind, RecordRef, Result, ServiceQuery, StatusColour, UnitKind,
        UserConfirmed, VoidPreview, WorkBackend, WorkflowMode,
    };

    use super::test_support::Profile;
    use crate::LocalBackend;

    fn denied<T>(result: Result<T>) -> bool {
        matches!(result, Err(BackendError::AccessDenied))
    }

    /// The composition answered; what the operation answered is its own test.
    fn admitted<T>(result: Result<T>) -> bool {
        !denied(result)
    }

    /// One read through each external trait, each checked by `expected`.
    fn every_external_trait(
        backend: &(impl CrmBackend + PricingBackend + WorkBackend + QuoteBackend + FinanceBackend),
        expected: fn(Result<()>) -> bool,
    ) {
        let page = PageRequest::default();
        let clients = backend.list_clients(&ClientQuery::default(), &page);
        assert!(expected(clients.map(drop)), "clients");
        let units = backend.list_units(&CatalogQuery::default(), &page);
        assert!(expected(units.map(drop)), "units");
        let jobs = backend.list_jobs(&JobQuery::default(), &page);
        assert!(expected(jobs.map(drop)), "jobs");
        let quotes = backend.list_quotes(&QuoteQuery::default(), &page);
        assert!(expected(quotes.map(drop)), "quotes");
        let invoices = backend.list_invoices(&InvoiceQuery::default(), &page);
        assert!(expected(invoices.map(drop)), "invoices");
    }

    #[test]
    fn owner_reaches_every_trait() {
        let profile = Profile::new();
        let work: &dyn WorkBackend = &profile.gui;
        let settings: &dyn BusinessSettingsAdmin = &profile.gui;

        every_external_trait(&profile.gui, admitted);
        let revision = work.workflow().unwrap().revision;
        let switched = settings.set_workflow_mode(WorkflowMode::Project, revision);
        assert_eq!(switched.unwrap().mode.value, Some(WorkflowMode::Project));
    }

    #[test]
    fn an_external_caller_is_gated_before_the_operation_answers() {
        let profile = Profile::new();
        for interface in [ExternalInterface::Cli, ExternalInterface::Mcp] {
            let external = profile.external(interface);
            every_external_trait(&external, denied);
            profile.set_mode(interface, AccessMode::ReadOnly);
            every_external_trait(&external, admitted);
        }
    }

    /// Two rows of one row per page: the first page must issue a cursor that
    /// reaches the second.
    fn pages_twice<T>(list: impl Fn(&PageRequest) -> Result<Page<T>>) {
        let mut page = PageRequest {
            limit: Some(1),
            cursor: None,
        };
        let first = list(&page).unwrap();
        assert_eq!(first.rows.len(), 1);
        page.cursor = Some(first.next.expect("a second page"));
        page.cursor.as_ref().map(Cursor::validate).unwrap().unwrap();
        let second = list(&page).unwrap();
        assert_eq!(second.rows.len(), 1);
        assert_eq!(second.next, None);
    }

    #[test]
    fn the_longest_accepted_names_are_pageable() {
        // 512 four-byte characters, the second name sorting after the first.
        let longest = |last: char| format!("{}{last}", "\u{1d11e}".repeat(511));
        let profile = Profile::new();
        let gui = &profile.gui;
        let client = gui.create_client(&new_client(), None).expect("a client").id;
        let parent = gui
            .create_service_group(
                &NewServiceGroup {
                    parent: None,
                    name: "Root".into(),
                },
                None,
            )
            .unwrap()
            .id;
        for name in [longest('a'), longest('b')] {
            let contact = NewContact {
                client,
                salutation: None,
                name: name.clone(),
                role: None,
                notes: None,
                emails: Vec::new(),
                phones: Vec::new(),
            };
            gui.create_contact(&contact, None).unwrap();
            let group = NewServiceGroup {
                parent: Some(parent),
                name: name.clone(),
            };
            gui.create_service_group(&group, None).unwrap();
            let service = NewService {
                group: parent,
                name: name.clone(),
                service_type: "translation".into(),
                source_language: None,
                target_language: None,
            };
            gui.create_service(&service, None).unwrap();
            let unit = NewUnit {
                kind: UnitKind::Words,
                name: name.clone(),
            };
            let owner = Execution::Owner(UserConfirmed::by_owner());
            let created = gui.create_unit(&unit, None, owner).unwrap();
            assert!(matches!(created, Outcome::Applied(_)));
            let status = NewSpecialStatus {
                name,
                colour: StatusColour::Amber,
                applies_to: AppliesTo::Both,
            };
            gui.define_special_status(&status).unwrap();
        }

        let contacts = ContactQuery {
            client,
            archived: Default::default(),
        };
        let services = ServiceQuery::default();
        let all = CatalogQuery::default();
        pages_twice(|page| gui.list_contacts(&contacts, page));
        pages_twice(|page| gui.list_services(&services, page));
        pages_twice(|page| gui.list_units(&all, page));
        pages_twice(|page| gui.list_special_statuses(&all, page));
        // Three groups: "Root" first, then the two long names.
        let mut page = PageRequest {
            limit: Some(2),
            cursor: None,
        };
        page.cursor = gui.list_service_groups(&all, &page).unwrap().next;
        assert!(page.cursor.is_some());
        let rest = gui.list_service_groups(&all, &page).unwrap();
        assert_eq!(rest.rows.len(), 1);
        assert_eq!(rest.rows[0].name, longest('b'));
    }

    fn new_client() -> NewClient {
        NewClient {
            kind: PartyKind::Client,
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

    fn void_preview(amount: &str) -> FinancialPreview {
        let money = Amount {
            currency: "EUR".to_owned(),
            amount: amount.to_owned(),
        };
        FinancialPreview::InvoiceVoid(VoidPreview {
            released_jobs: Vec::new(),
            turnover_removed: money.clone(),
            base_removed: money,
        })
    }

    fn provisional(number: &str) -> ProvisionalNumber {
        ProvisionalNumber {
            document: RecordRef {
                kind: RecordKind::Invoice,
                id: RecordId::from_bytes([1; 16]),
                code: None,
                number: None,
            },
            number: number.to_owned(),
        }
    }

    /// The plan the composed runner shows for these figures.
    fn shown(profile: &Profile, amount: &str, number: &str) -> Plan {
        let runner = super::runner(profile.gui.local(), OperationId::InvoiceVoid).unwrap();
        let outcome = runner.sensitive(
            OperationId::InvoiceVoid,
            &[],
            Execution::DryRun,
            &"payload",
            |_, _| {
                Ok(PlanBody {
                    affected: Vec::new(),
                    consequences: Vec::new(),
                    financial: Some(void_preview(amount)),
                    provisional: vec![provisional(number)],
                })
            },
            |_, _| Err::<ClientView, _>(BackendError::Storage),
        );
        match outcome.unwrap() {
            Outcome::Planned(plan) => plan,
            Outcome::Applied(view) => panic!("applied {view:?}"),
        }
    }

    /// SP-spec M4 AD-09: the typed amounts are bound into the token, the
    /// provisional legal number is shown beside it.
    #[test]
    fn a_token_binds_the_financial_preview_and_not_the_provisional_number() {
        let profile = Profile::new();

        let first = shown(&profile, "10.00", "2027-0001");

        assert_eq!(first.financial, Some(Box::new(void_preview("10.00"))));
        assert_eq!(first.provisional, [provisional("2027-0001")]);
        assert_eq!(shown(&profile, "10.00", "2027-0002").token, first.token);
        assert_ne!(shown(&profile, "10.01", "2027-0001").token, first.token);
    }

    #[test]
    fn disabled_caller_on_an_absent_profile_is_denied_and_creates_nothing() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("absent");
        let cli = LocalBackend::external(root.clone(), ExternalInterface::Cli);
        let page = PageRequest::default();
        let crm: &dyn CrmBackend = &cli;
        let pricing: &dyn PricingBackend = &cli;
        let work: &dyn WorkBackend = &cli;
        let quotes: &dyn QuoteBackend = &cli;

        assert!(denied(crm.list_clients(&ClientQuery::default(), &page)));
        assert!(denied(pricing.list_units(&CatalogQuery::default(), &page)));
        assert!(denied(work.workflow()));
        assert!(denied(quotes.list_quotes(&QuoteQuery::default(), &page)));
        let finance: &dyn FinanceBackend = &cli;
        assert!(denied(
            finance.list_invoices(&InvoiceQuery::default(), &page)
        ));
        assert!(!root.exists());
    }
}
