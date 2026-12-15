//! In-memory test double of the external contract (FR-26, EC-32).
//!
//! It implements the demo, and clients and jobs: create, get, list, update and
//! keyed replay. The finance, document, template and file traits are scripted: a test queues the result of a
//! method with [`MockBackend::queue`] and reads the calls made back with
//! [`MockBackend::calls`]. Every other operation, and a finance method with
//! nothing queued, is [`BackendError::Unsupported`]. Business rules are proven
//! against the local backend only, so jobs are priced as free or as a manual
//! flat total; other pricing is unsupported.

use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Debug;
use std::ops::Bound;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use wl_domain::{CodeSet, CurrencyTable, HumanCode, Money};

use crate::*;

const DEFAULT_CURRENCY: &str = "EUR";

#[derive(Debug, Default)]
pub struct MockBackend {
    state: Mutex<State>,
    script: Mutex<Script>,
}

/// One finance method call, as the mock received it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MockCall {
    pub method: &'static str,
    /// The `Debug` form of the arguments, as a tuple.
    pub arguments: String,
}

#[derive(Debug, Default)]
struct Script {
    /// Results not yet returned, per method, oldest first.
    results: BTreeMap<&'static str, VecDeque<Box<dyn Scripted>>>,
    calls: Vec<MockCall>,
}

/// A queued `Result<T>` of any method.
trait Scripted: Any + Debug + Send {}

impl<T: Any + Debug + Send> Scripted for T {}

impl MockBackend {
    pub fn new() -> Self {
        Self::default()
    }

    /// Queues what the next unanswered call of the finance method `method`
    /// returns. `T` is the success type of that method; a call that finds
    /// another type is [`BackendError::InvalidValue`].
    pub fn queue<T: Debug + Send + 'static>(&self, method: &'static str, result: Result<T>) {
        let mut script = self.script();
        script
            .results
            .entry(method)
            .or_default()
            .push_back(Box::new(result));
    }

    /// The finance calls made so far, oldest first.
    pub fn calls(&self) -> Vec<MockCall> {
        self.script().calls.clone()
    }

    /// Every change to the script is a single step, so a poisoned lock holds a
    /// usable script.
    fn script(&self) -> MutexGuard<'_, Script> {
        self.script.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn scripted<T: 'static>(&self, method: &'static str, arguments: &dyn Debug) -> Result<T> {
        let mut script = self.script();
        script.calls.push(MockCall {
            method,
            arguments: format!("{arguments:?}"),
        });
        let queued = script.results.get_mut(method).and_then(VecDeque::pop_front);
        let result: Box<dyn Any> = queued.ok_or(BackendError::Unsupported)?;
        *result
            .downcast::<Result<T>>()
            .map_err(|_| BackendError::InvalidValue)?
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| BackendError::Storage)
    }
}

#[derive(Debug)]
struct State {
    demo: DemoRecord,
    last_id: u128,
    clients: Records<ClientView, NewClient>,
    jobs: Records<JobView, NewJob>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            demo: DemoRecord {
                value: 0,
                revision: 0,
            },
            last_id: 0,
            clients: Records::new("CL", "client"),
            jobs: Records::new("JB", "job"),
        }
    }
}

impl State {
    /// Identifiers grow, so key order is creation order.
    fn next_id(&mut self) -> RecordId {
        self.last_id += 1;
        RecordId::from_bytes(self.last_id.to_be_bytes())
    }
}

/// One record type: the views, and the payload each idempotency key created.
#[derive(Debug)]
struct Records<V, N> {
    code_prefix: &'static str,
    cursor_prefix: &'static str,
    rows: BTreeMap<RecordId, V>,
    keys: BTreeMap<String, (N, RecordId)>,
}

impl<V: Clone, N: Clone + PartialEq> Records<V, N> {
    fn new(code_prefix: &'static str, cursor_prefix: &'static str) -> Self {
        Self {
            code_prefix,
            cursor_prefix,
            rows: BTreeMap::new(),
            keys: BTreeMap::new(),
        }
    }

    fn get(&self, id: RecordId) -> Result<&V> {
        self.rows.get(&id).ok_or(BackendError::NotFound)
    }

    /// The record the key created earlier, as it is now.
    fn replay(&self, request: &N, key: Option<&IdempotencyKey>) -> Result<Option<V>> {
        let Some(key) = key else { return Ok(None) };
        key.validate()?;
        match self.keys.get(&key.0) {
            None => Ok(None),
            Some((original, id)) if original == request => self.get(*id).cloned().map(Some),
            Some(_) => Err(BackendError::IdempotencyMismatch),
        }
    }

    fn next_code(&self) -> Result<String> {
        let number = u64::try_from(self.rows.len()).map_err(|_| BackendError::Storage)?;
        Ok(HumanCode::new(self.code_prefix, number + 1)?.to_string())
    }

    fn insert(&mut self, id: RecordId, view: &V, request: &N, key: Option<&IdempotencyKey>) {
        self.rows.insert(id, view.clone());
        if let Some(key) = key {
            self.keys.insert(key.0.clone(), (request.clone(), id));
        }
    }

    fn page<R>(
        &self,
        request: &PageRequest,
        keep: impl Fn(&V) -> bool,
        row: impl Fn(&V) -> R,
    ) -> Result<Page<R>> {
        let limit = usize::from(request.limit()?);
        let start = match &request.cursor {
            Some(cursor) => Bound::Excluded(self.position(cursor)?),
            None => Bound::Unbounded,
        };
        let mut found: Vec<_> = self
            .rows
            .range((start, Bound::Unbounded))
            .filter(|(_, view)| keep(view))
            .take(limit + 1)
            .collect();
        let more = found.len() > limit;
        found.truncate(limit);
        let next = found
            .last()
            .filter(|_| more)
            .map(|(id, _)| Cursor(format!("{}-{id}", self.cursor_prefix)));
        Ok(Page {
            rows: found.into_iter().map(|(_, view)| row(view)).collect(),
            next,
        })
    }

    /// A cursor names its list and the last record of the page before.
    fn position(&self, cursor: &Cursor) -> Result<RecordId> {
        cursor.validate()?;
        cursor
            .0
            .strip_prefix(self.cursor_prefix)
            .and_then(|rest| rest.strip_prefix('-'))
            .and_then(|id| RecordId::parse(id).ok())
            .filter(|id| self.rows.contains_key(id))
            .ok_or(BackendError::InvalidRequest(RequestProblem::Cursor))
    }
}

fn known<T>(value: T, code: &str) -> Coded<T> {
    Coded {
        value: Some(value),
        code: code.to_owned(),
        needs_review: false,
    }
}

fn coded<T: CodeSet>(value: T) -> Coded<T> {
    known(value, value.code())
}

fn coded_locale(locale: Locale) -> Coded<Locale> {
    let code = match locale {
        Locale::It => "it",
        Locale::En => "en",
    };
    known(locale, code)
}

fn coded_fee(fee: &MinimumFee) -> MinimumFee<Coded<MinimumFeeScope>> {
    MinimumFee {
        amount: fee.amount.clone(),
        scope: coded(fee.scope),
    }
}

/// The mock reads no clock: every record is created at the Unix epoch.
fn created_at() -> Result<UtcTimestamp> {
    UtcTimestamp::from_unix_millis(0).ok_or(BackendError::InvalidValue)
}

fn require_revision(current: i64, expected: i64) -> Result<()> {
    if current == expected {
        Ok(())
    } else {
        Err(BackendError::Conflict)
    }
}

/// For references to records the mock never holds.
fn require_absent<T>(reference: Option<T>) -> Result<()> {
    match reference {
        Some(_) => Err(BackendError::NotFound),
        None => Ok(()),
    }
}

fn set<T: Clone>(target: &mut T, value: &Option<T>) {
    if let Some(value) = value {
        target.clone_from(value);
    }
}

fn apply<T: Clone>(target: &mut Option<T>, patch: &Patch<T>) {
    match patch {
        Patch::Keep => {}
        Patch::Clear => *target = None,
        Patch::Set(value) => *target = Some(value.clone()),
    }
}

fn client_view(id: RecordId, code: String, r: &NewClient) -> Result<ClientView> {
    let currency = r.currency.as_deref().unwrap_or(DEFAULT_CURRENCY);
    CurrencyTable::builtin().get(currency)?;
    Ok(ClientView {
        id: ClientId(id),
        code,
        kind: coded(r.kind),
        name: r.name.clone(),
        company: r.company.clone(),
        salutation: r.salutation.clone(),
        address: r.address.clone(),
        country: r.country.clone(),
        website: r.website.clone(),
        application_info: r.application_info.clone(),
        vat_id: r.vat_id.clone(),
        tax_code: r.tax_code.clone(),
        categories: r.categories.clone(),
        notes: r.notes.clone(),
        locale: r.locale.map(coded_locale),
        emails: r.emails.clone(),
        phones: r.phones.clone(),
        currency: currency.to_owned(),
        minimum_fee: r.minimum_fee.as_ref().map(coded_fee),
        invoice_threshold: r.invoice_threshold.clone(),
        invoice_period: r.invoice_period.map(coded),
        payment_terms_days: r.payment_terms_days,
        pm_contact: None,
        converted_at: None,
        archived_at: None,
        created_at: created_at()?,
        revision: 0,
    })
}

fn patch_client(view: &mut ClientView, p: &ClientPatch) -> Result<()> {
    if let Patch::Set(_) = p.pm_contact {
        return Err(BackendError::NotFound);
    }
    if let Some(currency) = &p.currency {
        CurrencyTable::builtin().get(currency)?;
    }
    set(&mut view.name, &p.name);
    apply(&mut view.company, &p.company);
    apply(&mut view.salutation, &p.salutation);
    apply(&mut view.address, &p.address);
    apply(&mut view.country, &p.country);
    apply(&mut view.website, &p.website);
    apply(&mut view.application_info, &p.application_info);
    apply(&mut view.vat_id, &p.vat_id);
    apply(&mut view.tax_code, &p.tax_code);
    set(&mut view.categories, &p.categories);
    apply(&mut view.notes, &p.notes);
    match p.locale {
        Patch::Keep => {}
        Patch::Clear => view.locale = None,
        Patch::Set(locale) => view.locale = Some(coded_locale(locale)),
    }
    set(&mut view.emails, &p.emails);
    set(&mut view.phones, &p.phones);
    set(&mut view.currency, &p.currency);
    match &p.minimum_fee {
        Patch::Keep => {}
        Patch::Clear => view.minimum_fee = None,
        Patch::Set(fee) => view.minimum_fee = Some(coded_fee(fee)),
    }
    apply(&mut view.invoice_threshold, &p.invoice_threshold);
    match p.invoice_period {
        Patch::Keep => {}
        Patch::Clear => view.invoice_period = None,
        Patch::Set(period) => view.invoice_period = Some(coded(period)),
    }
    apply(&mut view.payment_terms_days, &p.payment_terms_days);
    Ok(())
}

fn client_row(view: &ClientView) -> ClientRow {
    ClientRow {
        id: view.id,
        code: view.code.clone(),
        kind: view.kind.clone(),
        name: view.name.clone(),
        company: view.company.clone(),
        country: view.country.clone(),
        archived: view.archived_at.is_some(),
        revision: view.revision,
    }
}

fn client_matches(view: &ClientView, query: &ClientQuery) -> bool {
    let archived = view.archived_at.is_some();
    let in_scope = match query.archived {
        ArchivedFilter::Active => !archived,
        ArchivedFilter::Archived => archived,
        ArchivedFilter::All => true,
    };
    let found = query.search.as_ref().is_none_or(|search| {
        let needle = search.to_lowercase();
        [Some(&view.code), Some(&view.name), view.company.as_ref()]
            .into_iter()
            .flatten()
            .any(|text| text.to_lowercase().contains(&needle))
    });
    in_scope && found && query.kind.is_none_or(|kind| view.kind.value == Some(kind))
}

/// Free items and manual flat totals need no catalogue and no arithmetic.
fn pricing_view(currency: &str, pricing: &ItemPricing) -> Result<PricingView> {
    if pricing.unit.is_some() || pricing.quantity.is_some() || pricing.conversion.is_some() {
        return Err(BackendError::Unsupported);
    }
    let currency = CurrencyTable::builtin().get(currency)?;
    let (total, rate, source) = match (pricing.mode, &pricing.rate) {
        (PricingMode::Free, RateChoice::Resolve) => {
            (Money::from_minor(currency, 0), None, PriceSource::None)
        }
        (PricingMode::Flat, RateChoice::Manual(text)) => {
            let total = Money::parse(currency, text)?;
            let rate = Some(total.to_canonical_string());
            (total, rate, PriceSource::Manual)
        }
        _ => return Err(BackendError::Unsupported),
    };
    Ok(PricingView {
        mode: coded(pricing.mode),
        currency: currency.code().as_str().to_owned(),
        quantity: "1".to_owned(),
        unit: None,
        conversion: None,
        rate,
        price_source: coded(source),
        price: None,
        minimum_fee_applied: None,
        total: Amount {
            currency: currency.code().as_str().to_owned(),
            amount: total.to_canonical_string(),
        },
    })
}

fn job_view(id: RecordId, code: String, client_currency: &str, r: &NewJob) -> Result<JobView> {
    require_absent(r.project)?;
    require_absent(r.contact)?;
    require_absent(r.service_group)?;
    require_absent(r.service)?;
    require_absent(r.special_statuses.first())?;
    let currency = r.currency.as_deref().unwrap_or(client_currency);
    Ok(JobView {
        id: JobId(id),
        code,
        client: r.client,
        project: None,
        contact: None,
        name: r.name.clone(),
        client_reference: r.client_reference.clone(),
        po_number: r.po_number.clone(),
        service_group: None,
        service: None,
        pricing: pricing_view(currency, &r.pricing)?,
        assigned_at: r.assigned_at,
        deadline_at: r.deadline_at,
        completed_at: None,
        cancelled_at: None,
        status: coded(WorkStatus::Open),
        work_notes: r.work_notes.clone(),
        instructions: r.instructions.clone(),
        special_statuses: Vec::new(),
        origin: None,
        billing: JobBilling::Unbilled,
        created_at: created_at()?,
        revision: 0,
    })
}

fn patch_job(view: &mut JobView, p: &JobPatch) -> Result<()> {
    if matches!(p.contact, Patch::Set(_))
        || matches!(p.service_group, Patch::Set(_))
        || matches!(p.service, Patch::Set(_))
        || p.special_statuses.as_ref().is_some_and(|s| !s.is_empty())
    {
        return Err(BackendError::NotFound);
    }
    if let Some(pricing) = &p.pricing {
        view.pricing = pricing_view(&view.pricing.currency, pricing)?;
    }
    set(&mut view.name, &p.name);
    apply(&mut view.client_reference, &p.client_reference);
    apply(&mut view.po_number, &p.po_number);
    apply(&mut view.assigned_at, &p.assigned_at);
    apply(&mut view.deadline_at, &p.deadline_at);
    apply(&mut view.work_notes, &p.work_notes);
    apply(&mut view.instructions, &p.instructions);
    Ok(())
}

fn job_row(view: &JobView) -> JobRow {
    JobRow {
        id: view.id,
        code: view.code.clone(),
        name: view.name.clone(),
        client: view.client,
        project: view.project,
        deadline_at: view.deadline_at,
        status: view.status.clone(),
        total: view.pricing.total.clone(),
        billing: view.billing.clone(),
        revision: view.revision,
    }
}

fn job_matches(view: &JobView, query: &JobQuery) -> bool {
    let member = query.membership.is_none_or(|filter| match filter {
        MembershipFilter::Project(project) => view.project == Some(project),
        MembershipFilter::Independent => view.project.is_none(),
    });
    member
        && query.client.is_none_or(|client| view.client == client)
        && query
            .status
            .is_none_or(|status| view.status.value == Some(status))
}

impl Backend for MockBackend {
    fn read_demo(&self) -> Result<DemoRecord> {
        Ok(self.lock()?.demo.clone())
    }

    fn increment_demo(&self, expected_revision: i64) -> Result<DemoRecord> {
        let mut state = self.lock()?;
        require_revision(state.demo.revision, expected_revision)?;
        let next = |value| wl_domain::checked_increment(value).ok_or(BackendError::InvalidValue);
        state.demo = DemoRecord {
            value: next(state.demo.value)?,
            revision: next(state.demo.revision)?,
        };
        Ok(state.demo.clone())
    }
}

/// Declares trait methods the mock does not implement.
macro_rules! unsupported {
    ($(fn $name:ident($($argument:ty),*) -> $output:ty;)*) => {
        $(
            fn $name(&self, $(_: $argument),*) -> Result<$output> {
                Err(BackendError::Unsupported)
            }
        )*
    };
}

impl CrmBackend for MockBackend {
    fn list_clients(&self, q: &ClientQuery, p: &PageRequest) -> Result<Page<ClientRow>> {
        let state = self.lock()?;
        state
            .clients
            .page(p, |view| client_matches(view, q), client_row)
    }

    fn client(&self, id: ClientId) -> Result<ClientView> {
        self.lock()?.clients.get(id.0).cloned()
    }

    fn create_client(&self, r: &NewClient, key: Option<&IdempotencyKey>) -> Result<ClientView> {
        let mut state = self.lock()?;
        if let Some(original) = state.clients.replay(r, key)? {
            return Ok(original);
        }
        let id = state.next_id();
        let view = client_view(id, state.clients.next_code()?, r)?;
        state.clients.insert(id, &view, r, key);
        Ok(view)
    }

    fn update_client(&self, id: ClientId, rev: i64, p: &ClientPatch) -> Result<ClientView> {
        let mut state = self.lock()?;
        let mut view = state.clients.get(id.0)?.clone();
        require_revision(view.revision, rev)?;
        patch_client(&mut view, p)?;
        view.revision += 1;
        state.clients.rows.insert(id.0, view.clone());
        Ok(view)
    }

    unsupported! {
        fn convert_prospect(ClientId, i64) -> ClientView;
        fn archive_client(ClientId, i64, Execution) -> Outcome<ClientView>;
        fn unarchive_client(ClientId, i64) -> ClientView;
        fn list_contacts(&ContactQuery, &PageRequest) -> Page<ContactView>;
        fn contact(ContactId) -> ContactView;
        fn create_contact(&NewContact, Option<&IdempotencyKey>) -> ContactView;
        fn update_contact(ContactId, i64, &ContactPatch) -> ContactView;
        fn archive_contact(ContactId, i64) -> ContactView;
        fn unarchive_contact(ContactId, i64) -> ContactView;
        fn list_history(&HistoryQuery, &PageRequest) -> Page<HistoryEntryView>;
        fn create_history_entry(&NewHistoryEntry, Option<&IdempotencyKey>) -> HistoryEntryView;
        fn update_history_entry(HistoryEntryId, i64, &HistoryPatch) -> HistoryEntryView;
    }
}

impl WorkBackend for MockBackend {
    fn list_jobs(&self, q: &JobQuery, p: &PageRequest) -> Result<Page<JobRow>> {
        let state = self.lock()?;
        state.jobs.page(p, |view| job_matches(view, q), job_row)
    }

    fn job(&self, id: JobId) -> Result<JobView> {
        self.lock()?.jobs.get(id.0).cloned()
    }

    fn create_job(&self, r: &NewJob, key: Option<&IdempotencyKey>) -> Result<JobView> {
        let mut state = self.lock()?;
        if let Some(original) = state.jobs.replay(r, key)? {
            return Ok(original);
        }
        let currency = state.clients.get(r.client.0)?.currency.clone();
        let id = state.next_id();
        let view = job_view(id, state.jobs.next_code()?, &currency, r)?;
        state.jobs.insert(id, &view, r, key);
        Ok(view)
    }

    fn update_job(&self, id: JobId, rev: i64, p: &JobPatch) -> Result<JobView> {
        let mut state = self.lock()?;
        let mut view = state.jobs.get(id.0)?.clone();
        require_revision(view.revision, rev)?;
        patch_job(&mut view, p)?;
        view.revision += 1;
        state.jobs.rows.insert(id.0, view.clone());
        Ok(view)
    }

    unsupported! {
        fn workflow() -> WorkflowView;
        fn list_special_statuses(&CatalogQuery, &PageRequest) -> Page<SpecialStatusView>;
        fn list_projects(&ProjectQuery, &PageRequest) -> Page<ProjectRow>;
        fn project(ProjectId) -> ProjectView;
        fn create_project(&NewProject, Option<&IdempotencyKey>) -> ProjectView;
        fn update_project(ProjectId, i64, &ProjectPatch) -> ProjectView;
        fn complete_project(ProjectId, i64, CivilDateTime) -> ProjectView;
        fn reopen_project(ProjectId, i64) -> ProjectView;
        fn cancel_project(ProjectId, i64, Execution) -> Outcome<ProjectView>;
        fn complete_job(JobId, i64, CivilDateTime) -> JobView;
        fn reopen_job(JobId, i64) -> JobView;
        fn reassign_job(JobId, i64, Membership) -> JobView;
        fn cancel_job(JobId, i64, Execution) -> Outcome<JobView>;
    }
}

impl PricingBackend for MockBackend {
    unsupported! {
        fn list_service_groups(&CatalogQuery, &PageRequest) -> Page<ServiceGroupView>;
        fn create_service_group(&NewServiceGroup, Option<&IdempotencyKey>) -> ServiceGroupView;
        fn update_service_group(ServiceGroupId, i64, &ServiceGroupPatch) -> ServiceGroupView;
        fn archive_service_group(ServiceGroupId, i64) -> ServiceGroupView;
        fn unarchive_service_group(ServiceGroupId, i64) -> ServiceGroupView;
        fn list_services(&ServiceQuery, &PageRequest) -> Page<ServiceView>;
        fn service(ServiceId) -> ServiceView;
        fn create_service(&NewService, Option<&IdempotencyKey>) -> ServiceView;
        fn update_service(ServiceId, i64, &ServicePatch) -> ServiceView;
        fn archive_service(ServiceId, i64) -> ServiceView;
        fn unarchive_service(ServiceId, i64) -> ServiceView;
        fn list_units(&CatalogQuery, &PageRequest) -> Page<UnitView>;
        fn create_unit(&NewUnit, Option<&IdempotencyKey>, Execution) -> Outcome<UnitView>;
        fn update_unit(UnitId, i64, &UnitPatch, Execution) -> Outcome<UnitView>;
        fn archive_unit(UnitId, i64, Execution) -> Outcome<UnitView>;
        fn unarchive_unit(UnitId, i64, Execution) -> Outcome<UnitView>;
        fn list_ratios(&CatalogQuery, &PageRequest) -> Page<UnitRatioView>;
        fn create_ratio(&NewUnitRatio, Option<&IdempotencyKey>, Execution) -> Outcome<UnitRatioView>;
        fn update_ratio(UnitRatioId, i64, &UnitRatioPatch, Execution) -> Outcome<UnitRatioView>;
        fn archive_ratio(UnitRatioId, i64, Execution) -> Outcome<UnitRatioView>;
        fn list_prices(&PriceQuery, &PageRequest) -> Page<PriceView>;
        fn price(PriceId) -> PriceView;
        fn create_price(&NewPrice, Option<&IdempotencyKey>, Execution) -> Outcome<PriceView>;
        fn update_price(PriceId, i64, &PricePatch, Execution) -> Outcome<PriceView>;
        fn archive_price(PriceId, i64, Execution) -> Outcome<PriceView>;
        fn unarchive_price(PriceId, i64, Execution) -> Outcome<PriceView>;
        fn copy_prices_to_client(&CopyPrices, Option<&IdempotencyKey>, Execution) -> Outcome<Vec<PriceView>>;
        fn resolve_price(&PriceKey) -> PriceResolution;
        fn preview_item(&ItemPreview) -> PricingView;
    }
}

impl QuoteBackend for MockBackend {
    unsupported! {
        fn list_quotes(&QuoteQuery, &PageRequest) -> Page<QuoteRow>;
        fn quote(QuoteId) -> QuoteView;
        fn create_quote(&NewQuote, Option<&IdempotencyKey>) -> QuoteView;
        fn update_quote(QuoteId, i64, &QuotePatch) -> QuoteView;
        fn decide_quote(QuoteId, i64, QuoteDecision) -> QuoteView;
        fn clone_quote(QuoteId, Option<&IdempotencyKey>) -> QuoteView;
        fn convert_quote(QuoteId, i64, ConversionTarget, Option<&IdempotencyKey>) -> ConversionView;
    }
}

/// Declares methods that return what a test queued for them.
macro_rules! scripted {
    ($(fn $name:ident($($argument:ident: $type:ty),* $(,)?) -> $output:ty;)*) => {
        $(
            fn $name(&self, $($argument: $type),*) -> Result<$output> {
                self.scripted(stringify!($name), &($($argument,)*))
            }
        )*
    };
}

impl FinanceBackend for MockBackend {
    /// The cancel token is not part of the recorded call.
    fn issue_invoice(
        &self,
        id: InvoiceId,
        rev: i64,
        r: &IssueInvoice,
        key: Key<'_>,
        ex: Execution,
        _cancel: &CancelToken,
    ) -> Result<Outcome<InvoiceDetail>> {
        self.scripted("issue_invoice", &(id, rev, r, key, ex))
    }

    /// The cancel token is not part of the recorded call.
    fn issue_credit_note(
        &self,
        id: CreditNoteId,
        rev: i64,
        r: &IssueCreditNote,
        key: Key<'_>,
        ex: Execution,
        _cancel: &CancelToken,
    ) -> Result<Outcome<CreditNoteView>> {
        self.scripted("issue_credit_note", &(id, rev, r, key, ex))
    }

    scripted! {
        fn finance_today() -> CivilDate;
        fn billable_jobs(q: &BillableQuery, p: &PageRequest) -> Page<BillableJob>;
        fn list_invoices(q: &InvoiceQuery, p: &PageRequest) -> Page<InvoiceRow>;
        fn invoice(id: InvoiceId) -> InvoiceDetail;
        fn legacy_invoice(id: LegacyInvoiceId) -> LegacyInvoiceView;
        fn calculate_invoice(r: &CalculateInvoice) -> InvoiceTotalsView;
        fn list_credit_notes(q: &CreditNoteQuery, p: &PageRequest) -> Page<CreditNoteRow>;
        fn credit_note(id: CreditNoteId) -> CreditNoteView;
        fn list_payments(q: &CashQuery, p: &PageRequest) -> Page<CashRow>;
        fn payment(id: PaymentId) -> CashView;
        fn legacy_payment(id: LegacyPaymentId) -> LegacyPaymentView;
        fn list_refunds(q: &CashQuery, p: &PageRequest) -> Page<CashRow>;
        fn refund(id: RefundId) -> CashView;
        fn settlement(id: SettlementId) -> SettlementView;
        fn simulate_settlement(r: &SettlementProposal) -> SettlementPreview;
        fn client_account(q: &AccountQuery) -> ClientAccountView;
        fn account_activity(q: &AccountQuery, p: &PageRequest) -> Page<AccountEntry>;
        fn financial_summary(q: &SummaryQuery) -> FinancialSummaryView;
        fn realized_fx(q: &SummaryQuery, p: &PageRequest) -> Page<RealizedFxRow>;
        fn valuation(q: &ValuationQuery) -> ValuationView;
        fn export_report(r: &ExportRequest) -> ExportDocument;
        fn list_rates(q: &RateQuery, p: &PageRequest) -> Page<ExchangeRateView>;
        fn suggest_rate(q: &RateKey) -> Option<ExchangeRateView>;
        fn list_numbering() -> Vec<NumberingView>;
        fn preview_invoice_batch(r: &InvoiceBatchRequest) -> InvoiceBatchPreview;
        fn preview_payment_batch(r: &PaymentBatchRequest) -> PaymentBatchPreview;
        fn batch(id: BatchId) -> BatchReport;
        fn create_invoice_draft(r: &NewInvoiceDraft, key: Key<'_>) -> InvoiceDetail;
        fn update_invoice_draft(id: InvoiceId, rev: i64, p: &InvoiceDraftPatch) -> InvoiceDetail;
        fn discard_invoice_draft(id: InvoiceId, rev: i64) -> DiscardedDraft;
        fn correct_invoice(id: InvoiceId, rev: i64, key: Key<'_>) -> InvoiceDetail;
        fn create_credit_note_draft(r: &NewCreditNoteDraft, key: Key<'_>) -> CreditNoteView;
        fn update_credit_note_draft(
            id: CreditNoteId,
            rev: i64,
            p: &CreditNotePatch,
        ) -> CreditNoteView;
        fn discard_credit_note_draft(id: CreditNoteId, rev: i64) -> DiscardedDraft;
        fn commit_invoice_batch(
            r: &InvoiceBatchRequest,
            key: &IdempotencyKey,
            ex: Execution,
        ) -> Outcome<BatchReport>;
        fn void_invoice(
            id: InvoiceId,
            rev: i64,
            r: &VoidDocument,
            ex: Execution,
        ) -> Outcome<InvoiceDetail>;
        fn void_credit_note(
            id: CreditNoteId,
            rev: i64,
            r: &VoidDocument,
            ex: Execution,
        ) -> Outcome<CreditNoteView>;
        fn record_payment(r: &NewCashMovement, key: Key<'_>, ex: Execution) -> Outcome<CashView>;
        fn record_refund(r: &NewCashMovement, key: Key<'_>, ex: Execution) -> Outcome<CashView>;
        fn allocate_payment(
            id: PaymentId,
            rev: i64,
            r: &[AllocationInput],
            key: Key<'_>,
            ex: Execution,
        ) -> Outcome<Vec<SettlementView>>;
        fn allocate_refund(
            id: RefundId,
            rev: i64,
            r: &[AllocationInput],
            key: Key<'_>,
            ex: Execution,
        ) -> Outcome<Vec<SettlementView>>;
        fn record_adjustment(
            r: &NewAdjustment,
            key: Key<'_>,
            ex: Execution,
        ) -> Outcome<SettlementView>;
        fn reverse_settlement(
            id: SettlementId,
            target_rev: i64,
            r: &Reversal,
            ex: Execution,
        ) -> Outcome<SettlementView>;
        fn reverse_payment(
            id: PaymentId,
            rev: i64,
            r: &Reversal,
            ex: Execution,
        ) -> Outcome<CashView>;
        fn reverse_refund(id: RefundId, rev: i64, r: &Reversal, ex: Execution) -> Outcome<CashView>;
        fn add_rate(r: &NewExchangeRate, key: Key<'_>, ex: Execution) -> Outcome<ExchangeRateView>;
        fn supersede_rate(
            id: ExchangeRateId,
            rev: i64,
            r: &NewExchangeRate,
            ex: Execution,
        ) -> Outcome<ExchangeRateView>;
        fn commit_payment_batch(
            r: &PaymentBatchRequest,
            key: &IdempotencyKey,
            ex: Execution,
        ) -> Outcome<BatchReport>;
    }
}

impl FinanceSettingsAdmin for MockBackend {
    scripted! {
        fn define_numbering(r: &NumberingInput) -> NumberingView;
        fn update_numbering(id: NumberingId, rev: i64, r: &NumberingInput) -> NumberingView;
        fn archive_numbering(id: NumberingId, rev: i64) -> NumberingView;
        fn set_next_number(
            id: NumberingId,
            rev: i64,
            period: &str,
            next_value: u64,
        ) -> NumberingView;
        fn base_currency() -> BaseCurrencyView;
        fn set_base_currency(currency: &str, rev: i64) -> BaseCurrencyView;
        fn save_export(r: &ExportRequest, destination: &Path) -> ExportSaved;
    }
}

impl DocumentBackend for MockBackend {
    scripted! {
        fn document_list(q: &DocumentQuery) -> Page<RenditionRow>;
        fn document_get(id: RenditionId) -> RenditionView;
        fn document_preview(r: &PreviewRequest, cancel: &CancelToken) -> PreviewPages;
        fn document_regenerate(id: RenditionId, r: &Regenerate, key: &IdempotencyKey, cancel: &CancelToken) -> RenditionView;
        fn document_export_pdf(id: RenditionId) -> ExportedFile;
        fn document_export_bundle(id: RenditionId) -> ExportedFile;
        fn document_verify(id: RenditionId) -> IntegrityReport;
        fn issuer_get() -> IssuerView;
    }
}

impl DocumentSettingsAdmin for MockBackend {
    scripted! {
        fn document_generate(r: &GenerateDocument, key: &IdempotencyKey, cancel: &CancelToken) -> RenditionView;
        fn document_capture_facts(record: RecordRef, expected_revision: i64, r: &CaptureFacts, exec: Execution) -> Outcome<FactsView>;
        fn document_open(id: RenditionId, action: DesktopAction) -> DesktopOutcome;
        fn document_save_as(id: RenditionId, what: SaveWhat, target: &UserChosenPath) -> ();
        fn issuer_save(expected_revision: Option<i64>, r: &IssuerInput) -> IssuerView;
        fn validator_set(executable: Option<UserChosenPath>) -> ValidatorStatus;
        fn validator_status() -> ValidatorStatus;
    }
}

impl TemplateBackend for MockBackend {
    scripted! {
        fn template_list(q: &TemplateQuery) -> Page<TemplateRow>;
        fn template_get(id: TemplateId) -> TemplateView;
        fn template_resolve(doc_type: DocumentType, client: Option<ClientId>, language: Language) -> Resolution;
        fn template_variables(doc_type: DocumentType) -> VariableReference;
    }
}

impl TemplateAdmin for MockBackend {
    scripted! {
        fn template_derive(from: TemplateVersionId, name: LocalizedText) -> TemplateVersionView;
        fn template_customize(from: TemplateVersionId, params: &ParamValues) -> TemplateVersionView;
        fn template_draft_file_get(draft: TemplateVersionId, path: &VirtualPath) -> DraftFile;
        fn template_draft_file_put(draft: TemplateVersionId, expected_revision: i64, path: &VirtualPath, text: &str) -> TemplateVersionView;
        fn template_highlight(text: &str) -> Vec<HighlightSpan>;
        fn template_check(version: TemplateVersionId, cancel: &CancelToken) -> CheckReport;
        fn template_checkout(draft: TemplateVersionId, expected_revision: i64) -> Checkout;
        fn template_reload(draft: TemplateVersionId, expected_revision: i64, choices: &[FileChoice]) -> ReloadReport;
        fn template_promote(draft: TemplateVersionId, expected_revision: i64, cancel: &CancelToken) -> TemplateVersionView;
        fn template_discard_draft(draft: TemplateVersionId, expected_revision: i64) -> ();
        fn template_set_default(scope: DefaultScope, doc_type: DocumentType, choice: Option<DefaultChoice>, expected_revision: Option<i64>) -> DefaultView;
        fn template_import(zip: &UserChosenPath, cancel: &CancelToken) -> ImportReport;
        fn template_export(version: TemplateVersionId, target: &UserChosenPath) -> ();
        fn legacy_catalogue(rtf: &UserChosenPath, kind: LegacyKind) -> LegacySourceView;
        fn legacy_map(source: LegacySourceId) -> LegacyMappingReport;
    }
}

impl FolderSettingsAdmin for MockBackend {
    scripted! {
        fn folder_settings() -> FolderSettingsView;
        fn set_create_folders_on_record_creation(create: bool) -> ();
    }
}

impl FileBackend for MockBackend {
    scripted! {
        fn files_list(q: &FileQuery) -> Page<FileEntryRow>;
        fn file_get(id: FileEntryId) -> FileEntryView;
        fn folders_get(record: RecordRef) -> RecordFolderView;
        fn folder_templates() -> Vec<FolderTemplateView>;
        fn file_incidents(q: &IncidentQuery) -> Page<IncidentView>;
    }
}

impl FileAdmin for MockBackend {
    scripted! {
        fn business_root_set(path: &UserChosenPath) -> RootView;
        fn folder_template_save(kind: FolderKind, expected_revision: Option<i64>, t: &FolderTemplateInput) -> FolderTemplateView;
        fn folders_ensure(record: RecordRef) -> RecordFolderView;
        fn folder_adopt(record: RecordRef, folder: &UserChosenPath) -> RecordFolderView;
        fn files_associate(r: &Associate) -> AssociateResult;
        fn files_rescan(scope: RescanScope, cancel: &CancelToken) -> RescanReport;
        fn files_reconcile(resolutions: &[FileResolution]) -> ReconcileReport;
        fn file_remove_reference(id: FileEntryId, expected_revision: i64) -> ();
        fn file_delete(id: FileEntryId, expected_revision: i64, permanent: Option<UserConfirmed>, exec: Execution) -> Outcome<DeleteReport>;
        fn file_set_backup_inclusion(id: FileEntryId, expected_revision: i64, include: bool) -> FileEntryView;
        fn file_restore_working_copy(id: FileEntryId, expected_revision: i64) -> FileEntryView;
        fn file_open(id: FileEntryId, action: DesktopAction) -> DesktopOutcome;
        fn relocation_run(target: &UserChosenPath, exec: Execution, key: &IdempotencyKey, cancel: &CancelToken) -> Outcome<FsOperationReport>;
        fn folders_bulk_rename(r: &BulkRename, exec: Execution, key: &IdempotencyKey, cancel: &CancelToken) -> Outcome<FsOperationReport>;
        fn relocation_cleanup(op: FsOperationId, exec: Execution) -> Outcome<CleanupReport>;
        fn files_recover() -> Vec<FsOperationReport>;
        fn files_sweep_orphans() -> SweepReport;
    }
}
