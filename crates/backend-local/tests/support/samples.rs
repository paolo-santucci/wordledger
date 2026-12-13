//! One request per operation that succeeds and one that is refused. The owner
//! prepares the records a request names, so both are valid apart from what the
//! refusal is about.

use std::{cell::Cell, thread, time::Duration};

use wl_backend_api::{
    AppliesTo, Backend, BackendError, BusinessBackend, BusinessSettingsAdmin, CatalogQuery,
    CivilDate, CivilDateTime, ClientId, ClientPatch, ClientQuery, ClientView, ContactPatch,
    ContactQuery, ConversionTarget, CopyPrices, CrmBackend, Execution, FieldError, FieldId,
    FieldReason, HistoryKind, HistoryPatch, HistoryQuery, IdempotencyKey, ItemPreview, ItemPricing,
    JobId, JobPatch, JobQuery, JobView, Membership, NewClient, NewContact, NewHistoryEntry, NewJob,
    NewPrice, NewProject, NewQuote, NewService, NewServiceGroup, NewSpecialStatus, NewUnit,
    NewUnitRatio, OperationId, Outcome, PageRequest, PartyKind, PriceKey, PricePatch, PriceQuery,
    PricingBackend, PricingMode, ProjectPatch, ProjectQuery, ProjectView, QuoteBackend,
    QuoteDecision, QuoteItemInput, QuotePatch, QuoteQuery, QuoteView, RateChoice, RecordId,
    RequestProblem, Result, RuleViolation, ServiceGroupId, ServiceGroupPatch, ServiceId,
    ServicePatch, ServiceQuery, SpecialStatusPatch, StatusColour, UnitId, UnitKind, UnitPatch,
    UnitRatioPatch, UserConfirmed, WorkBackend, WorkflowMode,
};
use wl_backend_local::GuiBackend;

/// Added to a revision, gives one that no caller has read, even after the
/// success sample advanced the record.
const NEVER_READ: i64 = 100;

type Run<B> = Box<dyn FnOnce(&B) -> Result<()>>;

/// How one request is made.
pub enum Call {
    /// The session pre-flight of an external adapter.
    Session,
    External(Run<dyn BusinessBackend>),
    /// Only the graphical interface has these methods.
    Owner(Run<GuiBackend>),
}

pub enum Refusal {
    /// The request has nothing that could be wrong: only access refuses it.
    AccessOnly,
    Request(Call, BackendError),
}

pub struct Sample {
    pub success: Call,
    pub refusal: Refusal,
}

fn external(run: impl FnOnce(&(dyn BusinessBackend + 'static)) -> Result<()> + 'static) -> Call {
    Call::External(Box::new(run))
}

fn owner(run: impl FnOnce(&GuiBackend) -> Result<()> + 'static) -> Call {
    Call::Owner(Box::new(run))
}

/// A request that works, and one refused with `error`.
fn both(success: Call, refusal: Call, error: BackendError) -> Sample {
    Sample {
        success,
        refusal: Refusal::Request(refusal, error),
    }
}

/// Plans, then confirms what the plan showed.
fn confirmed<T>(run: impl Fn(Execution) -> Result<Outcome<T>>) -> Result<()> {
    match run(Execution::DryRun)? {
        Outcome::Planned(plan) => run(Execution::Confirm(plan.token)).map(drop),
        Outcome::Applied(_) => panic!("a dry run applied a change"),
    }
}

/// An id that no record has.
pub fn unknown<T: From<Unknown>>() -> T {
    T::from(Unknown)
}

pub struct Unknown;

macro_rules! unknown_ids {
    ($($id:ident),+) => {
        $(
            impl From<Unknown> for wl_backend_api::$id {
                fn from(_: Unknown) -> Self {
                    Self(RecordId::from_bytes([0xee; 16]))
                }
            }
        )+
    };
}

unknown_ids!(
    ClientId, ContactId, ServiceId, UnitId, PriceId, ProjectId, JobId, QuoteId
);

fn missing(field: FieldId) -> BackendError {
    BackendError::Validation(FieldError {
        field,
        reason: FieldReason::Required,
    })
}

fn page_of_none() -> (PageRequest, BackendError) {
    let page = PageRequest {
        limit: Some(0),
        cursor: None,
    };
    (page, BackendError::InvalidRequest(RequestProblem::PageSize))
}

fn date() -> CivilDate {
    CivilDate::parse("2001-02-03").unwrap()
}

fn date_time() -> CivilDateTime {
    CivilDateTime::parse("2001-02-03T04:05").unwrap()
}

fn key(name: &str) -> Option<IdempotencyKey> {
    // Every create sends its own key, so a repeated run creates again.
    let nanos = std::time::UNIX_EPOCH.elapsed().unwrap().as_nanos();
    Some(IdempotencyKey(format!("{name}-{nanos}")))
}

pub fn new_client(name: &str) -> NewClient {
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

fn new_contact(client: ClientId, name: &str) -> NewContact {
    NewContact {
        client,
        salutation: None,
        name: name.into(),
        role: None,
        notes: None,
        emails: Vec::new(),
        phones: Vec::new(),
    }
}

fn new_entry(client: ClientId, text: &str) -> NewHistoryEntry {
    NewHistoryEntry {
        client,
        kind: HistoryKind::Note,
        occurred_on: date(),
        text: text.into(),
        due_on: None,
    }
}

fn flat() -> ItemPricing {
    ItemPricing {
        mode: PricingMode::Flat,
        unit: None,
        quantity: None,
        conversion: None,
        rate: RateChoice::Manual("12.50".into()),
    }
}

fn new_job(client: ClientId, name: &str) -> NewJob {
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
        pricing: flat(),
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    }
}

fn new_project(client: ClientId, name: &str) -> NewProject {
    NewProject {
        client,
        name: name.into(),
        description: None,
        start_at: None,
        deadline_at: None,
        special_statuses: Vec::new(),
    }
}

fn new_quote(client: ClientId, title: &str) -> NewQuote {
    NewQuote {
        client,
        contact: None,
        title: title.into(),
        currency: None,
        requested_on: None,
        answered_on: None,
        notes: None,
        items: vec![QuoteItemInput {
            id: None,
            name: "Item".into(),
            service_group: None,
            service: None,
            pricing: Some(flat()),
            notes: None,
        }],
    }
}

/// Creates, as the owner, the records that requests name.
pub struct World<'a> {
    gui: &'a GuiBackend,
    serial: Cell<u32>,
}

impl<'a> World<'a> {
    pub fn new(gui: &'a GuiBackend) -> Self {
        Self {
            gui,
            serial: Cell::new(0),
        }
    }

    /// A name no earlier record has.
    fn name(&self) -> String {
        self.serial.set(self.serial.get() + 1);
        format!("Synthetic {}", self.serial.get())
    }

    pub fn client(&self) -> ClientView {
        let request = new_client(&self.name());
        self.gui.create_client(&request, None).unwrap()
    }

    fn prospect(&self) -> ClientView {
        let request = NewClient {
            kind: PartyKind::Prospect,
            ..new_client(&self.name())
        };
        self.gui.create_client(&request, None).unwrap()
    }

    fn contact(&self) -> wl_backend_api::ContactView {
        let request = new_contact(self.client().id, &self.name());
        self.gui.create_contact(&request, None).unwrap()
    }

    fn entry(&self) -> wl_backend_api::HistoryEntryView {
        let request = new_entry(self.client().id, &self.name());
        self.gui.create_history_entry(&request, None).unwrap()
    }

    fn group(&self) -> wl_backend_api::ServiceGroupView {
        let request = NewServiceGroup {
            parent: None,
            name: self.name(),
        };
        self.gui.create_service_group(&request, None).unwrap()
    }

    fn new_service(&self, group: ServiceGroupId) -> NewService {
        NewService {
            group,
            name: self.name(),
            service_type: "translation".into(),
            source_language: None,
            target_language: None,
        }
    }

    fn service(&self) -> wl_backend_api::ServiceView {
        let request = self.new_service(self.group().id);
        self.gui.create_service(&request, None).unwrap()
    }

    fn new_unit(&self) -> NewUnit {
        NewUnit {
            kind: UnitKind::Words,
            name: self.name(),
        }
    }

    fn unit(&self) -> wl_backend_api::UnitView {
        let request = self.new_unit();
        applied(self.gui.create_unit(&request, None, by_owner()))
    }

    fn new_ratio(&self) -> NewUnitRatio {
        NewUnitRatio {
            from: self.unit().id,
            to: self.unit().id,
            ratio: "2".into(),
        }
    }

    fn ratio(&self) -> wl_backend_api::UnitRatioView {
        let request = self.new_ratio();
        applied(self.gui.create_ratio(&request, None, by_owner()))
    }

    /// A general price for a new service and unit.
    pub fn new_price(&self, unit_price: &str) -> NewPrice {
        let service: ServiceId = self.service().id;
        let unit: UnitId = self.unit().id;
        NewPrice {
            client: None,
            service,
            unit,
            currency: "EUR".into(),
            unit_price: unit_price.into(),
        }
    }

    fn price(&self) -> wl_backend_api::PriceView {
        let request = self.new_price("0.1");
        applied(self.gui.create_price(&request, None, by_owner()))
    }

    fn special_status(&self) -> wl_backend_api::SpecialStatusView {
        let request = self.new_status();
        self.gui.define_special_status(&request).unwrap()
    }

    fn new_status(&self) -> NewSpecialStatus {
        NewSpecialStatus {
            name: self.name(),
            colour: StatusColour::Amber,
            applies_to: AppliesTo::Both,
        }
    }

    fn project(&self) -> ProjectView {
        let request = new_project(self.client().id, &self.name());
        self.gui.create_project(&request, None).unwrap()
    }

    pub fn job(&self, client: ClientId) -> JobView {
        let request = new_job(client, &self.name());
        self.gui.create_job(&request, None).unwrap()
    }

    fn quote(&self) -> QuoteView {
        let request = new_quote(self.client().id, &self.name());
        self.gui.create_quote(&request, None).unwrap()
    }

    fn accepted_quote(&self) -> QuoteView {
        let quote = self.quote();
        self.gui
            .decide_quote(quote.id, quote.revision, QuoteDecision::Accept)
            .unwrap()
    }

    /// One more record in every list; contacts and history under `client`.
    pub fn one_of_each(&self, client: ClientId) {
        // Lists keyed by creation time have millisecond resolution.
        thread::sleep(Duration::from_millis(3));
        let contact = new_contact(client, &self.name());
        self.gui.create_contact(&contact, None).unwrap();
        let entry = new_entry(client, &self.name());
        self.gui.create_history_entry(&entry, None).unwrap();
        self.price();
        self.ratio();
        self.special_status();
        self.project();
        self.job(client);
        self.quote();
    }
}

fn by_owner() -> Execution {
    Execution::Owner(UserConfirmed::by_owner())
}

fn applied<T: std::fmt::Debug>(outcome: Result<Outcome<T>>) -> T {
    match outcome.unwrap() {
        Outcome::Applied(value) => value,
        Outcome::Planned(plan) => panic!("not applied: {plan:?}"),
    }
}

/// The samples of `op`. The match has no wildcard: a new operation does not
/// compile until it has both.
pub fn sample(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::SessionCheck => Sample {
            success: Call::Session,
            refusal: Refusal::AccessOnly,
        },
        Op::DemoRead | Op::DemoIncrement => demo(op, world),
        Op::ClientList
        | Op::ClientGet
        | Op::ClientCreate
        | Op::ClientUpdate
        | Op::ClientConvertProspect
        | Op::ClientArchive
        | Op::ClientUnarchive => clients(op, world),
        Op::ContactList
        | Op::ContactGet
        | Op::ContactCreate
        | Op::ContactUpdate
        | Op::ContactArchive
        | Op::ContactUnarchive
        | Op::HistoryList
        | Op::HistoryCreate
        | Op::HistoryUpdate => relations(op, world),
        Op::ServiceGroupList
        | Op::ServiceGroupCreate
        | Op::ServiceGroupUpdate
        | Op::ServiceGroupArchive
        | Op::ServiceGroupUnarchive
        | Op::ServiceList
        | Op::ServiceGet
        | Op::ServiceCreate
        | Op::ServiceUpdate
        | Op::ServiceArchive
        | Op::ServiceUnarchive => catalogue(op, world),
        Op::UnitList
        | Op::UnitCreate
        | Op::UnitUpdate
        | Op::UnitArchive
        | Op::UnitUnarchive
        | Op::RatioList
        | Op::RatioCreate
        | Op::RatioUpdate
        | Op::RatioArchive => units(op, world),
        Op::PriceList
        | Op::PriceGet
        | Op::PriceResolve
        | Op::PricePreviewItem
        | Op::PriceCreate
        | Op::PriceUpdate
        | Op::PriceArchive
        | Op::PriceUnarchive
        | Op::PriceCopyToClient => prices(op, world),
        Op::WorkflowGet
        | Op::WorkflowSet
        | Op::SpecialStatusList
        | Op::SpecialStatusDefine
        | Op::SpecialStatusUpdate
        | Op::SpecialStatusArchive => settings(op, world),
        Op::ProjectList
        | Op::ProjectGet
        | Op::ProjectCreate
        | Op::ProjectUpdate
        | Op::ProjectComplete
        | Op::ProjectReopen
        | Op::ProjectCancel => projects(op, world),
        Op::JobList
        | Op::JobGet
        | Op::JobCreate
        | Op::JobUpdate
        | Op::JobComplete
        | Op::JobReopen
        | Op::JobReassign
        | Op::JobCancel => jobs(op, world),
        Op::QuoteList
        | Op::QuoteGet
        | Op::QuoteCreate
        | Op::QuoteUpdate
        | Op::QuoteDecide
        | Op::QuoteClone
        | Op::QuoteConvert => quotes(op, world),
    }
}

fn demo(op: OperationId, world: &World) -> Sample {
    if op == OperationId::DemoRead {
        return Sample {
            success: external(|b| b.read_demo().map(drop)),
            refusal: Refusal::AccessOnly,
        };
    }
    let revision = world.gui.read_demo().unwrap().revision;
    both(
        // Reads the revision when run: the sample is run once per caller.
        external(|b| {
            let revision = b.read_demo()?.revision;
            b.increment_demo(revision).map(drop)
        }),
        external(move |b| b.increment_demo(revision + NEVER_READ).map(drop)),
        BackendError::Conflict,
    )
}

fn clients(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ClientList => {
            let (page, error) = page_of_none();
            let query = ClientQuery::default;
            both(
                external(move |b| b.list_clients(&query(), &PageRequest::default()).map(drop)),
                external(move |b| b.list_clients(&query(), &page).map(drop)),
                error,
            )
        }
        Op::ClientGet => {
            let id = world.client().id;
            both(
                external(move |b| b.client(id).map(drop)),
                external(|b| b.client(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ClientCreate => {
            let request = new_client(&world.name());
            both(
                external(move |b| b.create_client(&request, key("client").as_ref()).map(drop)),
                external(|b| b.create_client(&new_client(""), None).map(drop)),
                missing(FieldId::ClientName),
            )
        }
        Op::ClientUpdate => {
            let view = world.client();
            let patch = ClientPatch {
                name: Some(world.name()),
                ..ClientPatch::default()
            };
            let stale = patch.clone();
            both(
                external(move |b| b.update_client(view.id, view.revision, &patch).map(drop)),
                external(move |b| {
                    b.update_client(view.id, view.revision + NEVER_READ, &stale)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::ClientConvertProspect => {
            let view = world.prospect();
            both(
                external(move |b| b.convert_prospect(view.id, view.revision).map(drop)),
                external(move |b| {
                    b.convert_prospect(view.id, view.revision + NEVER_READ)
                        .map(drop)
                }),
                BackendError::Conflict,
            )
        }
        Op::ClientArchive => {
            let view = world.client();
            let archive = |revision: i64| {
                external(move |b| confirmed(|ex| b.archive_client(view.id, revision, ex)))
            };
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ClientUnarchive => {
            let view = world.client();
            let archived = applied(world.gui.archive_client(view.id, view.revision, by_owner()));
            let unarchive =
                |revision| external(move |b| b.unarchive_client(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a client operation"),
    }
}

/// Contacts and marketing history.
fn relations(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ContactList => {
            let query = ContactQuery {
                client: world.client().id,
                archived: Default::default(),
            };
            let (page, error) = page_of_none();
            let again = query.clone();
            both(
                external(move |b| b.list_contacts(&query, &PageRequest::default()).map(drop)),
                external(move |b| b.list_contacts(&again, &page).map(drop)),
                error,
            )
        }
        Op::ContactGet => {
            let id = world.contact().id;
            both(
                external(move |b| b.contact(id).map(drop)),
                external(|b| b.contact(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ContactCreate => {
            let client = world.client().id;
            let request = new_contact(client, &world.name());
            both(
                external(move |b| {
                    b.create_contact(&request, key("contact").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_contact(&new_contact(client, ""), None).map(drop)),
                missing(FieldId::ContactName),
            )
        }
        Op::ContactUpdate => {
            let view = world.contact();
            let update = |revision| {
                let patch = ContactPatch {
                    name: Some("Synthetic renamed".into()),
                    ..ContactPatch::default()
                };
                external(move |b| b.update_contact(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ContactArchive => {
            let view = world.contact();
            let archive =
                |revision| external(move |b| b.archive_contact(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ContactUnarchive => {
            let view = world.contact();
            let archived = world.gui.archive_contact(view.id, view.revision).unwrap();
            let unarchive =
                |revision| external(move |b| b.unarchive_contact(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::HistoryList => {
            let query = HistoryQuery {
                client: world.client().id,
                open_follow_ups_only: false,
            };
            let (page, error) = page_of_none();
            let again = query.clone();
            both(
                external(move |b| b.list_history(&query, &PageRequest::default()).map(drop)),
                external(move |b| b.list_history(&again, &page).map(drop)),
                error,
            )
        }
        Op::HistoryCreate => {
            let client = world.client().id;
            let request = new_entry(client, &world.name());
            both(
                external(move |b| {
                    b.create_history_entry(&request, key("history").as_ref())
                        .map(drop)
                }),
                external(move |b| {
                    b.create_history_entry(&new_entry(client, ""), None)
                        .map(drop)
                }),
                missing(FieldId::HistoryText),
            )
        }
        Op::HistoryUpdate => {
            let view = world.entry();
            let update = |revision| {
                let patch = HistoryPatch {
                    text: Some("Synthetic revised".into()),
                    ..HistoryPatch::default()
                };
                external(move |b| b.update_history_entry(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a contact or history operation"),
    }
}

/// Service groups and services.
fn catalogue(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ServiceGroupList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_service_groups(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| {
                    b.list_service_groups(&CatalogQuery::default(), &page)
                        .map(drop)
                }),
                error,
            )
        }
        Op::ServiceGroupCreate => {
            let request = NewServiceGroup {
                parent: None,
                name: world.name(),
            };
            let empty = NewServiceGroup {
                parent: None,
                name: String::new(),
            };
            both(
                external(move |b| {
                    b.create_service_group(&request, key("group").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_service_group(&empty, None).map(drop)),
                missing(FieldId::ServiceGroupName),
            )
        }
        Op::ServiceGroupUpdate => {
            let view = world.group();
            let name = world.name();
            let update = |revision| {
                let patch = ServiceGroupPatch {
                    name: Some(name.clone()),
                    ..ServiceGroupPatch::default()
                };
                external(move |b| b.update_service_group(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceGroupArchive => {
            let view = world.group();
            let archive =
                |revision| external(move |b| b.archive_service_group(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceGroupUnarchive => {
            let view = world.group();
            let archived = world
                .gui
                .archive_service_group(view.id, view.revision)
                .unwrap();
            let unarchive = |revision| {
                external(move |b| b.unarchive_service_group(view.id, revision).map(drop))
            };
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_services(&ServiceQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_services(&ServiceQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::ServiceGet => {
            let id = world.service().id;
            both(
                external(move |b| b.service(id).map(drop)),
                external(|b| b.service(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ServiceCreate => {
            let group = world.group().id;
            let request = world.new_service(group);
            let empty = NewService {
                name: String::new(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    b.create_service(&request, key("service").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_service(&empty, None).map(drop)),
                missing(FieldId::ServiceName),
            )
        }
        Op::ServiceUpdate => {
            let view = world.service();
            let name = world.name();
            let update = |revision| {
                let patch = ServicePatch {
                    name: Some(name.clone()),
                    ..ServicePatch::default()
                };
                external(move |b| b.update_service(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceArchive => {
            let view = world.service();
            let archive =
                |revision| external(move |b| b.archive_service(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceUnarchive => {
            let view = world.service();
            let archived = world.gui.archive_service(view.id, view.revision).unwrap();
            let unarchive =
                |revision| external(move |b| b.unarchive_service(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a catalogue operation"),
    }
}

/// Units and conversion ratios.
fn units(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::UnitList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_units(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_units(&CatalogQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::UnitCreate => {
            let request = world.new_unit();
            let empty = NewUnit {
                name: String::new(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("unit");
                    confirmed(|ex| b.create_unit(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_unit(&empty, None, ex))),
                missing(FieldId::UnitName),
            )
        }
        Op::UnitUpdate => {
            let view = world.unit();
            let name = world.name();
            let update = |revision| {
                let patch = UnitPatch {
                    name: Some(name.clone()),
                    ..UnitPatch::default()
                };
                external(move |b| confirmed(|ex| b.update_unit(view.id, revision, &patch, ex)))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::UnitArchive => {
            let view = world.unit();
            let archive =
                |revision| external(move |b| confirmed(|ex| b.archive_unit(view.id, revision, ex)));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::UnitUnarchive => {
            let view = world.unit();
            let archived = applied(world.gui.archive_unit(view.id, view.revision, by_owner()));
            let unarchive = |revision| {
                external(move |b| confirmed(|ex| b.unarchive_unit(view.id, revision, ex)))
            };
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::RatioList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_ratios(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_ratios(&CatalogQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::RatioCreate => {
            let request = world.new_ratio();
            let zero = NewUnitRatio {
                ratio: "0".into(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("ratio");
                    confirmed(|ex| b.create_ratio(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_ratio(&zero, None, ex))),
                BackendError::Validation(FieldError {
                    field: FieldId::RatioRatio,
                    reason: FieldReason::OutOfRange,
                }),
            )
        }
        Op::RatioUpdate => {
            let view = world.ratio();
            let update = |revision| {
                let patch = UnitRatioPatch {
                    ratio: Some("3".into()),
                    ..UnitRatioPatch::default()
                };
                external(move |b| confirmed(|ex| b.update_ratio(view.id, revision, &patch, ex)))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::RatioArchive => {
            let view = world.ratio();
            let archive = |revision| {
                external(move |b| confirmed(|ex| b.archive_ratio(view.id, revision, ex)))
            };
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a unit operation"),
    }
}

fn prices(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::PriceList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_prices(&PriceQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_prices(&PriceQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::PriceGet => {
            let id = world.price().id;
            both(
                external(move |b| b.price(id).map(drop)),
                external(|b| b.price(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::PriceResolve => {
            let price = world.price();
            let found = PriceKey {
                client: None,
                service: price.service,
                unit: price.unit,
                currency: price.currency.clone(),
            };
            let nowhere = PriceKey {
                currency: "XXX".into(),
                ..found.clone()
            };
            both(
                external(move |b| b.resolve_price(&found).map(drop)),
                external(move |b| b.resolve_price(&nowhere).map(drop)),
                BackendError::UnknownCurrency,
            )
        }
        Op::PricePreviewItem => {
            let preview = ItemPreview {
                client: world.client().id,
                currency: "EUR".into(),
                service: None,
                pricing: flat(),
            };
            let nobody = ItemPreview {
                client: unknown(),
                ..preview.clone()
            };
            both(
                external(move |b| b.preview_item(&preview).map(drop)),
                external(move |b| b.preview_item(&nobody).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::PriceCreate => {
            let request = world.new_price("0.1");
            let negative = NewPrice {
                unit_price: "-1".into(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("price");
                    confirmed(|ex| b.create_price(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_price(&negative, None, ex))),
                BackendError::Validation(FieldError {
                    field: FieldId::PriceUnitPrice,
                    reason: FieldReason::OutOfRange,
                }),
            )
        }
        Op::PriceUpdate => {
            let view = world.price();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = PricePatch {
                    unit_price: Some("0.2".into()),
                };
                external(move |b| confirmed(|ex| b.update_price(id, revision, &patch, ex)))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceArchive => {
            let view = world.price();
            let (id, seen) = (view.id, view.revision);
            let archive =
                |revision| external(move |b| confirmed(|ex| b.archive_price(id, revision, ex)));
            both(
                archive(seen),
                archive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceUnarchive => {
            let view = world.price();
            let archived = applied(world.gui.archive_price(view.id, view.revision, by_owner()));
            let (id, seen) = (archived.id, archived.revision);
            let unarchive =
                |revision| external(move |b| confirmed(|ex| b.unarchive_price(id, revision, ex)));
            both(
                unarchive(seen),
                unarchive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceCopyToClient => {
            let request = CopyPrices {
                client: world.client().id,
                sources: vec![world.price().id],
            };
            let nothing = CopyPrices {
                sources: vec![unknown()],
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("copy");
                    confirmed(|ex| b.copy_prices_to_client(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.copy_prices_to_client(&nothing, None, ex))),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a price operation"),
    }
}

/// The workflow mode and the special statuses.
fn settings(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::WorkflowGet => Sample {
            success: external(|b| b.workflow().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::WorkflowSet => {
            // Mixed stays, so projects and independent jobs remain possible.
            let revision = world.gui.workflow().unwrap().revision;
            let set = |revision| {
                owner(move |gui| {
                    gui.set_workflow_mode(WorkflowMode::Mixed, revision)
                        .map(drop)
                })
            };
            both(
                set(revision),
                set(revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::SpecialStatusList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_special_statuses(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| {
                    b.list_special_statuses(&CatalogQuery::default(), &page)
                        .map(drop)
                }),
                error,
            )
        }
        Op::SpecialStatusDefine => {
            let request = world.new_status();
            let empty = NewSpecialStatus {
                name: String::new(),
                ..request.clone()
            };
            both(
                owner(move |gui| gui.define_special_status(&request).map(drop)),
                owner(move |gui| gui.define_special_status(&empty).map(drop)),
                missing(FieldId::SpecialStatusName),
            )
        }
        Op::SpecialStatusUpdate => {
            let view = world.special_status();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = SpecialStatusPatch {
                    colour: Some(StatusColour::Blue),
                    ..SpecialStatusPatch::default()
                };
                owner(move |gui| gui.update_special_status(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::SpecialStatusArchive => {
            let view = world.special_status();
            let (id, seen) = (view.id, view.revision);
            let archive =
                |revision| owner(move |gui| gui.archive_special_status(id, revision).map(drop));
            both(
                archive(seen),
                archive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a settings operation"),
    }
}

fn projects(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ProjectList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_projects(&ProjectQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_projects(&ProjectQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::ProjectGet => {
            let id = world.project().id;
            both(
                external(move |b| b.project(id).map(drop)),
                external(|b| b.project(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ProjectCreate => {
            let client = world.client().id;
            let request = new_project(client, &world.name());
            both(
                external(move |b| {
                    b.create_project(&request, key("project").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_project(&new_project(client, ""), None).map(drop)),
                missing(FieldId::ProjectName),
            )
        }
        Op::ProjectUpdate => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = ProjectPatch {
                    name: Some("Synthetic renamed".into()),
                    ..ProjectPatch::default()
                };
                external(move |b| b.update_project(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectComplete => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let complete = |revision| {
                external(move |b| b.complete_project(id, revision, date_time()).map(drop))
            };
            both(
                complete(seen),
                complete(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectReopen => {
            let view = world.project();
            let completed = world
                .gui
                .complete_project(view.id, view.revision, date_time())
                .unwrap();
            let (id, seen) = (completed.id, completed.revision);
            let reopen = |revision| external(move |b| b.reopen_project(id, revision).map(drop));
            both(
                reopen(seen),
                reopen(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ProjectCancel => {
            let view = world.project();
            let (id, seen) = (view.id, view.revision);
            let cancel =
                |revision| external(move |b| confirmed(|ex| b.cancel_project(id, revision, ex)));
            both(
                cancel(seen),
                cancel(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a project operation"),
    }
}

fn jobs(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    let fresh = || world.job(world.client().id);
    let seen = |job: JobView| -> (JobId, i64) { (job.id, job.revision) };
    match op {
        Op::JobList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_jobs(&JobQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_jobs(&JobQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::JobGet => {
            let id = fresh().id;
            both(
                external(move |b| b.job(id).map(drop)),
                external(|b| b.job(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::JobCreate => {
            let client = world.client().id;
            let request = new_job(client, &world.name());
            both(
                external(move |b| b.create_job(&request, key("job").as_ref()).map(drop)),
                external(move |b| b.create_job(&new_job(client, ""), None).map(drop)),
                missing(FieldId::JobName),
            )
        }
        Op::JobUpdate => {
            let (id, seen) = seen(fresh());
            let update = |revision| {
                let patch = JobPatch {
                    name: Some("Synthetic renamed".into()),
                    ..JobPatch::default()
                };
                external(move |b| b.update_job(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobComplete => {
            let (id, seen) = seen(fresh());
            let complete =
                |revision| external(move |b| b.complete_job(id, revision, date_time()).map(drop));
            both(
                complete(seen),
                complete(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobReopen => {
            let (id, revision) = seen(fresh());
            let completed = world.gui.complete_job(id, revision, date_time()).unwrap();
            let (id, seen) = seen(completed);
            let reopen = |revision| external(move |b| b.reopen_job(id, revision).map(drop));
            both(
                reopen(seen),
                reopen(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobReassign => {
            let project = world.project();
            let (id, seen) = seen(world.job(project.client));
            let attach = |revision| {
                let to = Membership::Project(project.id);
                external(move |b| b.reassign_job(id, revision, to).map(drop))
            };
            both(
                attach(seen),
                attach(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::JobCancel => {
            let (id, seen) = seen(fresh());
            let cancel =
                |revision| external(move |b| confirmed(|ex| b.cancel_job(id, revision, ex)));
            both(
                cancel(seen),
                cancel(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a job operation"),
    }
}

fn quotes(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::QuoteList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_quotes(&QuoteQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_quotes(&QuoteQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::QuoteGet => {
            let id = world.quote().id;
            both(
                external(move |b| b.quote(id).map(drop)),
                external(|b| b.quote(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::QuoteCreate => {
            let client = world.client().id;
            let request = new_quote(client, &world.name());
            both(
                external(move |b| b.create_quote(&request, key("quote").as_ref()).map(drop)),
                external(move |b| b.create_quote(&new_quote(client, ""), None).map(drop)),
                missing(FieldId::QuoteTitle),
            )
        }
        Op::QuoteUpdate => {
            let view = world.quote();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = QuotePatch {
                    title: Some("Synthetic renamed".into()),
                    ..QuotePatch::default()
                };
                external(move |b| b.update_quote(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::QuoteDecide => {
            let view = world.quote();
            let (id, seen) = (view.id, view.revision);
            let decide = |revision| {
                external(move |b| {
                    b.decide_quote(id, revision, QuoteDecision::Accept)
                        .map(drop)
                })
            };
            both(
                decide(seen),
                decide(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::QuoteClone => {
            let id = world.quote().id;
            both(
                external(move |b| b.clone_quote(id, key("clone").as_ref()).map(drop)),
                external(|b| b.clone_quote(unknown(), None).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::QuoteConvert => {
            let accepted = world.accepted_quote();
            let open = world.quote();
            let convert = |view: QuoteView| {
                external(move |b| {
                    let target = ConversionTarget::Independent;
                    b.convert_quote(view.id, view.revision, target, key("convert").as_ref())
                        .map(drop)
                })
            };
            both(
                convert(accepted),
                convert(open),
                BackendError::Rule(RuleViolation::QuoteNotAccepted),
            )
        }
        _ => unreachable!("{op:?} is not a quote operation"),
    }
}
