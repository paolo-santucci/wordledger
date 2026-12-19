//! In-memory test double of the external contract (FR-26, EC-32).
//!
//! It implements the demo, and clients and jobs: create, get, list, update and
//! keyed replay. Every other method is scripted: a test queues the result of a
//! method with [`MockBackend::queue`] and reads the calls made back with
//! [`MockBackend::calls`]. A method with nothing queued is
//! [`BackendError::Unsupported`]. Business rules are proven against the local
//! backend only, so jobs are priced as free or as a manual flat total; other
//! pricing is unsupported.
//!
//! The CRM, pricing, work and quote methods check only the shared contract
//! ([`crate::contract`]) before they answer from the script: the page limit, a
//! record the mock knows ([`MockBackend::know`]) and its revision. They compute
//! no total, number or status.

use std::any::Any;
use std::collections::{BTreeMap, VecDeque};
use std::fmt::Debug;
use std::ops::Bound;
use std::path::Path;
use std::sync::{Mutex, MutexGuard, PoisonError};

use wl_domain::{CodeSet, CurrencyTable, HumanCode, Money};

use crate::contract::{check_revision, not_found, page_bounds};
use crate::*;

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

/// Declares reads of one record: an unknown record is `NOT_FOUND`, else the
/// queued result.
macro_rules! by_id {
    ($(fn $name:ident($id:ident: $kind:ty $(, $argument:ident: $type:ty)* $(,)?) -> $output:ty;)*) => {
        $(
            fn $name(&self, $id: $kind $(, $argument: $type)*) -> Result<$output> {
                self.known_revision($id.0)?;
                self.scripted(stringify!($name), &($id, $($argument,)*))
            }
        )*
    };
}

/// Declares changes of one record: an unknown record is `NOT_FOUND`, a stale
/// revision `REVISION_CONFLICT`, else the queued result.
macro_rules! by_revision {
    ($(fn $name:ident($id:ident: $kind:ty, $rev:ident: i64 $(, $argument:ident: $type:ty)* $(,)?) -> $output:ty;)*) => {
        $(
            fn $name(&self, $id: $kind, $rev: i64 $(, $argument: $type)*) -> Result<$output> {
                self.at_revision($id.0, $rev)?;
                self.scripted(stringify!($name), &($id, $rev, $($argument,)*))
            }
        )*
    };
}

/// Declares lists: a page the contract refuses is refused, else the queued
/// result.
macro_rules! listed {
    ($(fn $name:ident($query:ident: $query_type:ty, $page:ident: &PageRequest) -> $output:ty;)*) => {
        $(
            fn $name(&self, $query: $query_type, $page: &PageRequest) -> Result<$output> {
                page_bounds($page)?;
                self.scripted(stringify!($name), &($query, $page))
            }
        )*
    };
}

mod calendar;
mod crm;
mod documents;
mod files;
mod finance;
mod knowledge;
mod migration;
mod pricing;
mod proposals;
mod quotes;
mod search;
mod templates;
mod time;
mod transfer;
mod views;
mod work;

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

    /// Makes the mock know a record the script answers for, at `revision`.
    /// Clients and jobs the mock created are known already.
    pub fn know(&self, id: RecordId, revision: i64) {
        if let Ok(mut state) = self.lock() {
            state.known.insert(id, revision);
        }
    }

    /// The revision of a known record: `NOT_FOUND` for any other.
    fn known_revision(&self, id: RecordId) -> Result<i64> {
        let state = self.lock()?;
        let revision = state
            .known
            .get(&id)
            .copied()
            .or_else(|| state.clients.rows.get(&id).map(|view| view.revision))
            .or_else(|| state.jobs.rows.get(&id).map(|view| view.revision));
        revision.map_or_else(not_found, Ok)
    }

    /// The record is known and the caller read its current revision.
    fn at_revision(&self, id: RecordId, expected: i64) -> Result<()> {
        check_revision(self.known_revision(id)?, expected)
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

    /// A scripted list: the page request is judged first, as every backend does.
    fn scripted_page<T: 'static>(
        &self,
        method: &'static str,
        page: &PageRequest,
        arguments: &dyn Debug,
    ) -> Result<Page<T>> {
        contract::page_bounds(page)?;
        self.scripted(method, arguments)
    }

    /// A scripted read of one record. The mock holds no such record itself, so
    /// a call with nothing queued names a record that does not exist.
    fn scripted_or_missing<T: 'static>(
        &self,
        method: &'static str,
        arguments: &dyn Debug,
    ) -> Result<T> {
        let queued = self
            .script()
            .results
            .get(method)
            .is_some_and(|results| !results.is_empty());
        let result = self.scripted(method, arguments);
        if queued {
            result
        } else {
            result.or_else(|_| contract::not_found())
        }
    }

    fn lock(&self) -> Result<MutexGuard<'_, State>> {
        self.state.lock().map_err(|_| BackendError::Storage)
    }
}

#[derive(Debug)]
struct State {
    demo: DemoRecord,
    last_id: u128,
    /// Records the script answers for, with the revision a test gave them.
    known: BTreeMap<RecordId, i64>,
    clients: Records<ClientView, NewClient>,
    jobs: Records<JobView, NewJob>,
    proposals: Records<ProposalView, CreateProposal>,
    /// The one timer the mock was asked to start; the mock never advances it.
    timer: Option<TimerView>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            demo: DemoRecord {
                value: 0,
                revision: 0,
            },
            last_id: 0,
            known: BTreeMap::new(),
            clients: Records::new("CL", "client"),
            jobs: Records::new("JB", "job"),
            proposals: Records::new("PR", "proposal"),
            timer: None,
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
            total: None,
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
