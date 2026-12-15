//! The snapshot of any of the nine document types: the current data of a
//! record that is not frozen at issue, a stored snapshot read back, and the
//! display block of one language.

use std::collections::BTreeMap;

use wl_backend_api::snapshot::{
    AccountStatementSnapshot, AllocationEntry, ClientParty, ConfirmationSnapshot, DateValue,
    Decimal, DocumentHead, Issuer, Line, MoneyValue, Movement, MovementSnapshot, Period,
    PriceEntry, PriceListSnapshot, QuotationSnapshot, SCHEMA_MAJOR, SchemaRef, StatementBalance,
    StatementEntry, Totals, Work,
};
use wl_backend_api::{
    AccountQuery, Availability, BackendError, ClientId, DocumentType, FinanceFlag, JobId, JobQuery,
    Language, PaymentId, PriceQuery, PriceScope, ProjectId, QuoteId, RecordKind, RecordRef,
    RefundId, Result,
};
use wl_domain::{CivilDate, Currency, Money, RecordId};

use crate::documents::display::{self, date_text, money_text};
use crate::documents::facts::{self, Printed, SnapshotCodec};
use crate::finance::accounts;
use crate::finance::views::{created_position, currency, every, ledger_at, legs, number_text};
use crate::finance::{CashRef, LedgerRef, StoredCash};
use crate::runner::Ctx;
use crate::{StoredClient, StoredJob, StoredJobPricing};

/// One snapshot of any document type.
pub(crate) enum Sheet {
    Printed(Printed),
    Quotation(Box<QuotationSnapshot>),
    PriceList(Box<PriceListSnapshot>),
    Confirmation(Box<ConfirmationSnapshot>),
    Movement(Box<MovementSnapshot>),
    Statement(Box<AccountStatementSnapshot>),
}

/// What a generated document is made from.
pub(crate) struct Subject<'a> {
    pub record: &'a RecordRef,
    pub doc_type: DocumentType,
    /// The account statement only.
    pub period: Option<(CivilDate, CivilDate)>,
    pub language: Language,
    pub issuer: Issuer,
}

impl Sheet {
    /// A stored or sample snapshot of `doc_type`.
    pub fn decode(codec: &impl SnapshotCodec, doc_type: DocumentType, json: &[u8]) -> Result<Self> {
        Ok(match doc_type {
            DocumentType::Invoice | DocumentType::CreditNote => {
                Self::Printed(Printed::read(codec, doc_type, json)?)
            }
            DocumentType::Quotation => Self::Quotation(Box::new(codec.decode(json)?)),
            DocumentType::PriceList => Self::PriceList(Box::new(codec.decode(json)?)),
            DocumentType::ProjectConfirmation | DocumentType::JobConfirmation => {
                Self::Confirmation(Box::new(codec.decode(json)?))
            }
            DocumentType::PaymentSummary | DocumentType::RefundSummary => {
                Self::Movement(Box::new(codec.decode(json)?))
            }
            DocumentType::AccountStatement => Self::Statement(Box::new(codec.decode(json)?)),
        })
    }

    /// The current data of a record of a type that is not frozen at issue. A
    /// record of another kind than `doc_type` is made from is `InvalidValue`.
    pub fn current<Tx>(tx: &mut Tx, ctx: &Ctx, subject: Subject<'_>) -> Result<Self>
    where
        Tx: crate::finance::settlement::SettlementTx
            + crate::WorkTx
            + crate::QuoteTx
            + crate::PricingTx,
    {
        use DocumentType as D;
        use RecordKind as K;
        let id = subject.record.id;
        let head = head(subject.language, ctx.today);
        Ok(match (subject.doc_type, subject.record.kind) {
            (D::Quotation, K::Quote) => quotation(tx, QuoteId(id), head, subject.issuer)?,
            (D::PriceList, K::Client) => price_list(tx, Some(ClientId(id)), head, subject.issuer)?,
            (D::PriceList, K::Issuer) => price_list(tx, None, head, subject.issuer)?,
            (D::JobConfirmation, K::Job) => job_confirmation(tx, JobId(id), head, subject.issuer)?,
            (D::ProjectConfirmation, K::Project) => {
                project_confirmation(tx, ProjectId(id), head, subject.issuer)?
            }
            (D::PaymentSummary, K::Payment) => {
                let row = tx.payment(PaymentId(id))?.ok_or(BackendError::NotFound)?;
                movement(tx, ctx, subject.doc_type, row, head, subject.issuer)?
            }
            (D::RefundSummary, K::Refund) => {
                let row = tx.refund(RefundId(id))?.ok_or(BackendError::NotFound)?;
                movement(tx, ctx, subject.doc_type, row, head, subject.issuer)?
            }
            (D::AccountStatement, K::Client) => {
                let period = subject.period.ok_or(BackendError::InvalidValue)?;
                statement(tx, ctx, ClientId(id), period, head, subject.issuer)?
            }
            _ => return Err(BackendError::InvalidValue),
        })
    }

    pub fn doc_type(&self) -> Result<DocumentType> {
        let schema = match self {
            Self::Printed(printed) => return Ok(printed.doc_type()),
            Self::Quotation(snapshot) => &snapshot.schema,
            Self::PriceList(snapshot) => &snapshot.schema,
            Self::Confirmation(snapshot) => &snapshot.schema,
            Self::Movement(snapshot) => &snapshot.schema,
            Self::Statement(snapshot) => &snapshot.schema,
        };
        DocumentType::ALL
            .into_iter()
            .find(|doc_type| doc_type.code() == schema.r#type)
            .ok_or(BackendError::DatasetDamaged)
    }

    fn head(&self) -> &DocumentHead {
        match self {
            Self::Printed(Printed::Invoice(snapshot)) => &snapshot.document,
            Self::Printed(Printed::CreditNote(snapshot)) => &snapshot.document,
            Self::Quotation(snapshot) => &snapshot.document,
            Self::PriceList(snapshot) => &snapshot.document,
            Self::Confirmation(snapshot) => &snapshot.document,
            Self::Movement(snapshot) => &snapshot.document,
            Self::Statement(snapshot) => &snapshot.document,
        }
    }

    pub fn issuer(&self) -> &Issuer {
        match self {
            Self::Printed(Printed::Invoice(snapshot)) => &snapshot.issuer,
            Self::Printed(Printed::CreditNote(snapshot)) => &snapshot.issuer,
            Self::Quotation(snapshot) => &snapshot.issuer,
            Self::PriceList(snapshot) => &snapshot.issuer,
            Self::Confirmation(snapshot) => &snapshot.issuer,
            Self::Movement(snapshot) => &snapshot.issuer,
            Self::Statement(snapshot) => &snapshot.issuer,
        }
    }

    pub fn is_draft(&self) -> bool {
        self.head().draft
    }

    /// The date the template sees as today.
    pub fn today(&self) -> Result<CivilDate> {
        self.head().issue_on.ok_or(BackendError::DatasetDamaged)
    }

    /// Marks an invoice or credit note as a draft, which shows no number.
    pub fn into_draft(mut self) -> Self {
        let head = match &mut self {
            Self::Printed(Printed::Invoice(snapshot)) => &mut snapshot.document,
            Self::Printed(Printed::CreditNote(snapshot)) => &mut snapshot.document,
            _ => return self,
        };
        head.draft = true;
        head.number = None;
        self
    }

    /// The render snapshot in `language`: only the display block and the
    /// language differ between two of them.
    pub fn data_json(&self, codec: &impl SnapshotCodec, language: Language) -> Result<Vec<u8>> {
        match self {
            Self::Printed(printed) => printed.data_json(codec, language),
            Self::Quotation(snapshot) => {
                let mut snapshot = snapshot.clone();
                print_head(&mut snapshot.document, language);
                print_lines(&mut snapshot.lines, language);
                for component in &mut snapshot.components {
                    print_money(&mut component.amount, language);
                }
                print_totals(&mut snapshot.totals, language);
                codec.encode(&snapshot)
            }
            Self::PriceList(snapshot) => {
                let mut snapshot = snapshot.clone();
                print_head(&mut snapshot.document, language);
                for price in &mut snapshot.prices {
                    print_money(&mut price.unit_price, language);
                }
                codec.encode(&snapshot)
            }
            Self::Confirmation(snapshot) => {
                let mut snapshot = snapshot.clone();
                print_head(&mut snapshot.document, language);
                print_lines(&mut snapshot.lines, language);
                let dates = [&mut snapshot.work.start_on, &mut snapshot.work.deadline_on];
                for date in dates.into_iter().flatten() {
                    print_date(date, language);
                }
                if let Some(totals) = &mut snapshot.totals {
                    print_totals(totals, language);
                }
                codec.encode(&snapshot)
            }
            Self::Movement(snapshot) => {
                let mut snapshot = snapshot.clone();
                print_head(&mut snapshot.document, language);
                print_date(&mut snapshot.movement.date, language);
                print_money(&mut snapshot.movement.amount, language);
                let allocations = snapshot.allocations.iter_mut().map(|row| &mut row.amount);
                let others = [&mut snapshot.movement.fee, &mut snapshot.unallocated];
                for money in allocations.chain(others.into_iter().flatten()) {
                    print_money(money, language);
                }
                codec.encode(&snapshot)
            }
            Self::Statement(snapshot) => {
                let mut snapshot = snapshot.clone();
                print_head(&mut snapshot.document, language);
                print_date(&mut snapshot.period.from, language);
                print_date(&mut snapshot.period.to, language);
                for entry in &mut snapshot.entries {
                    print_date(&mut entry.date, language);
                    print_money(&mut entry.amount, language);
                }
                for balance in &mut snapshot.balances {
                    print_money(&mut balance.opening, language);
                    print_money(&mut balance.closing, language);
                }
                codec.encode(&snapshot)
            }
        }
    }
}

// Display.

fn print_head(head: &mut DocumentHead, language: Language) {
    head.language = display::code(language).to_owned();
    head.display.issue_on = head.issue_on.map(|date| date_text(language, date));
    head.display.due_on = head.due_on.map(|date| date_text(language, date));
}

fn print_money(money: &mut MoneyValue, language: Language) {
    money.display = money_text(language, &money.amount.0, &money.currency);
}

fn print_date(date: &mut DateValue, language: Language) {
    date.display = date_text(language, date.date);
}

fn print_lines(lines: &mut [Line], language: Language) {
    for line in lines {
        print_money(&mut line.amount, language);
    }
}

fn print_totals(totals: &mut Totals, language: Language) {
    let figures = [&mut totals.net, &mut totals.tax_total, &mut totals.total];
    for money in figures.into_iter().chain(totals.base_total.as_mut()) {
        print_money(money, language);
    }
}

// Builders.

fn head(language: Language, today: CivilDate) -> DocumentHead {
    DocumentHead {
        language: display::code(language).to_owned(),
        draft: false,
        number: None,
        issue_on: Some(today),
        due_on: None,
        display: Default::default(),
    }
}

fn schema(doc_type: DocumentType) -> SchemaRef {
    SchemaRef {
        r#type: doc_type.code().to_owned(),
        major: SCHEMA_MAJOR,
    }
}

fn client<Tx: crate::CrmTx>(tx: &mut Tx, id: ClientId) -> Result<StoredClient> {
    tx.client(id)?.ok_or(BackendError::NotFound)
}

fn party(client: StoredClient) -> ClientParty {
    ClientParty {
        name: client.name,
        company: client.company,
        address: client.address,
        country: client.country,
        vat_id: client.vat_id,
        tax_code: client.tax_code,
    }
}

fn totals(currency: Currency, minor: i64) -> Totals {
    Totals {
        net: facts::money(currency, minor),
        tax_total: facts::money(currency, 0),
        total: facts::money(currency, minor),
        base_total: None,
    }
}

fn quotation<Tx>(tx: &mut Tx, id: QuoteId, head: DocumentHead, issuer: Issuer) -> Result<Sheet>
where
    Tx: crate::QuoteTx + crate::CrmTx,
{
    let quote = tx.quote(id)?.ok_or(BackendError::NotFound)?;
    let currency = currency(&quote.currency)?;
    let lines = tx.items(id)?.into_iter().map(|item| Line {
        position: u32::from(item.position),
        description: item.name,
        quantity: Some(Decimal(item.pricing.quantity)),
        unit: item.pricing.unit.map(|unit| unit.name),
        rate: item.pricing.rate.map(Decimal),
        amount: facts::money(currency, item.pricing.amount_minor),
    });
    Ok(Sheet::Quotation(Box::new(QuotationSnapshot {
        schema: schema(DocumentType::Quotation),
        formatter: display::FORMATTER,
        document: head,
        issuer,
        lines: lines.collect(),
        client: party(client(tx, quote.client)?),
        title: Some(quote.title),
        components: Vec::new(),
        totals: totals(currency, quote.total_minor),
        notes: quote.notes,
    })))
}

/// The general prices, or those of a client: its own, else the general one of
/// the same service, unit and currency.
fn price_list<Tx>(
    tx: &mut Tx,
    id: Option<ClientId>,
    head: DocumentHead,
    issuer: Issuer,
) -> Result<Sheet>
where
    Tx: crate::PricingTx + crate::CrmTx,
{
    let client = id.map(|id| client(tx, id)).transpose()?;
    let mut chosen = BTreeMap::new();
    for scope in [PriceScope::General]
        .into_iter()
        .chain(id.map(PriceScope::Client))
    {
        let query = PriceQuery {
            scope,
            ..PriceQuery::default()
        };
        let rows = every(
            tx,
            |tx, after, limit| tx.list_prices(&query, after, limit),
            |row| created_position(row.created_at, row.id.0),
        )?;
        for row in rows.into_iter().filter(|row| row.archived_at.is_none()) {
            chosen.insert((row.service.0, row.unit.0, row.currency.clone()), row);
        }
    }
    let mut prices = Vec::new();
    for row in chosen.into_values() {
        let service = tx
            .service(row.service)?
            .ok_or(BackendError::DatasetDamaged)?;
        let unit = tx.unit(row.unit)?.ok_or(BackendError::DatasetDamaged)?;
        prices.push(PriceEntry {
            service: service.name,
            unit: unit.name,
            unit_price: MoneyValue {
                amount: Decimal(row.unit_price),
                currency: row.currency,
                display: String::new(),
            },
        });
    }
    prices.sort_by(|a, b| (&a.service, &a.unit).cmp(&(&b.service, &b.unit)));
    Ok(Sheet::PriceList(Box::new(PriceListSnapshot {
        schema: schema(DocumentType::PriceList),
        formatter: display::FORMATTER,
        document: head,
        issuer,
        client: client.map(party),
        prices,
        notes: None,
    })))
}

/// The line of a job and its amount. Work notes and instructions are internal
/// and never printed.
fn job_line(position: u32, job: &StoredJob) -> Result<(Line, Money)> {
    let currency = currency(&job.currency)?;
    let (quantity, unit, rate, minor) = match &job.pricing {
        StoredJobPricing::Legacy {
            quantity,
            unit_price_minor,
            amount_minor,
        } => (
            quantity.clone(),
            None,
            Some(Money::from_minor(currency, *unit_price_minor).to_canonical_string()),
            *amount_minor,
        ),
        StoredJobPricing::Snapshot(pricing) => (
            pricing.quantity.clone(),
            pricing.unit.as_ref().map(|unit| unit.name.clone()),
            pricing.rate.clone(),
            pricing.amount_minor,
        ),
    };
    let line = Line {
        position,
        description: job.name.clone(),
        quantity: Some(Decimal(quantity)),
        unit,
        rate: rate.map(Decimal),
        amount: facts::money(currency, minor),
    };
    Ok((line, Money::from_minor(currency, minor)))
}

/// The lines of `jobs`, with totals when they share one currency.
fn job_lines(jobs: &[StoredJob]) -> Result<(Vec<Line>, Option<Totals>)> {
    let mut lines = Vec::new();
    let mut sum: Option<Money> = None;
    let mut mixed = false;
    for (position, job) in (1..).zip(jobs) {
        let (line, amount) = job_line(position, job)?;
        lines.push(line);
        sum = match sum {
            None => Some(amount),
            Some(sum) if sum.currency() == amount.currency() => Some(sum.checked_add(amount)?),
            other => {
                mixed = true;
                other
            }
        };
    }
    let totals = sum
        .filter(|_| !mixed)
        .map(|sum| totals(sum.currency(), sum.minor()));
    Ok((lines, totals))
}

fn job_confirmation<Tx>(tx: &mut Tx, id: JobId, head: DocumentHead, issuer: Issuer) -> Result<Sheet>
where
    Tx: crate::WorkTx + crate::CrmTx,
{
    let job = tx.job(id)?.ok_or(BackendError::NotFound)?;
    let (lines, totals) = job_lines(std::slice::from_ref(&job))?;
    let work = Work {
        code: job.code.as_str().to_owned(),
        name: job.name,
        description: None,
        client_reference: job.client_reference,
        po_number: job.po_number,
        start_on: job.assigned_at.map(|at| facts::date(at.date())),
        deadline_on: job.deadline_at.map(|at| facts::date(at.date())),
    };
    Ok(Sheet::Confirmation(Box::new(ConfirmationSnapshot {
        schema: schema(DocumentType::JobConfirmation),
        formatter: display::FORMATTER,
        document: head,
        issuer,
        client: party(client(tx, job.client)?),
        work,
        lines,
        totals,
        notes: None,
    })))
}

fn project_confirmation<Tx>(
    tx: &mut Tx,
    id: ProjectId,
    head: DocumentHead,
    issuer: Issuer,
) -> Result<Sheet>
where
    Tx: crate::WorkTx + crate::CrmTx,
{
    let project = tx.project(id)?.ok_or(BackendError::NotFound)?;
    let query = JobQuery {
        client: Some(project.client),
        ..JobQuery::default()
    };
    let mut jobs = every(
        tx,
        |tx, after, limit| tx.list_jobs(&query, after, limit),
        |row: &StoredJob| created_position(row.created_at, row.id.0),
    )?;
    jobs.retain(|job| job.project == Some(id) && job.cancelled_at.is_none());
    jobs.sort_by(|a, b| a.code.as_str().cmp(b.code.as_str()));
    let (lines, totals) = job_lines(&jobs)?;
    let work = Work {
        code: project.code.as_str().to_owned(),
        name: project.name,
        description: project.description,
        client_reference: None,
        po_number: None,
        start_on: project.start_at.map(|at| facts::date(at.date())),
        deadline_on: project.deadline_at.map(|at| facts::date(at.date())),
    };
    Ok(Sheet::Confirmation(Box::new(ConfirmationSnapshot {
        schema: schema(DocumentType::ProjectConfirmation),
        formatter: display::FORMATTER,
        document: head,
        issuer,
        client: party(client(tx, project.client)?),
        work,
        lines,
        totals,
        notes: None,
    })))
}

/// The legal number, or the movement code, of the record on the other side.
fn counterpart<Tx>(tx: &mut Tx, record: LedgerRef) -> Result<String>
where
    Tx: crate::InvoiceTx + crate::CreditTx + crate::CashTx,
{
    let missing = BackendError::DatasetDamaged;
    Ok(match record {
        LedgerRef::Invoice(id) => {
            let invoice = tx.invoice(id)?.ok_or(missing)?;
            number_text(invoice.posting.as_ref()).ok_or(missing)?
        }
        LedgerRef::CreditNote(id) => {
            let note = tx.credit_note(id)?.ok_or(missing)?;
            number_text(note.posting.as_ref()).ok_or(missing)?
        }
        LedgerRef::Payment(id) => tx.payment(id)?.ok_or(missing)?.code.as_str().to_owned(),
        LedgerRef::Refund(id) => tx.refund(id)?.ok_or(missing)?.code.as_str().to_owned(),
    })
}

/// A payment or refund with what it settles today. A reversed one is
/// `InvalidValue`.
fn movement<Tx>(
    tx: &mut Tx,
    ctx: &Ctx,
    doc_type: DocumentType,
    row: StoredCash,
    head: DocumentHead,
    issuer: Issuer,
) -> Result<Sheet>
where
    Tx: crate::finance::settlement::SettlementTx,
{
    if tx.cash_reversal_of(row.movement)?.is_some() {
        return Err(BackendError::InvalidValue);
    }
    let currency = currency(&row.currency)?;
    let value = row.gross_minor.or(row.observed_net_minor);
    let amount = value.ok_or(BackendError::DatasetDamaged)?;
    let owner = match row.movement {
        CashRef::Payment(id) => LedgerRef::Payment(id),
        CashRef::Refund(id) => LedgerRef::Refund(id),
    };
    let legs = legs(tx, owner)?;
    let mut allocations = Vec::new();
    for leg in legs.iter().filter(|leg| leg.reversal.is_none()) {
        let settlement = tx
            .settlement(leg.settlement)?
            .ok_or(BackendError::DatasetDamaged)?;
        for other in settlement.legs.iter().filter(|other| other.record != owner) {
            allocations.push(AllocationEntry {
                document_number: counterpart(tx, other.record)?,
                amount: facts::money(currency, leg.leg.amount_minor),
            });
        }
    }
    let base = currency_of_base(&row)?;
    let base_total = row
        .base_gross_minor
        .map(|minor| Money::from_minor(base, minor));
    let total = Money::from_minor(currency, amount);
    let open = ledger_at(total, base, base_total, &legs, ctx.today)?.open;
    let fee = tx.fee_of(row.movement)?;
    let movement = Movement {
        code: row.code.as_str().to_owned(),
        date: facts::date(row.date),
        method: row.method,
        reference: row.reference,
        amount: facts::money(currency, amount),
        fee: fee.map(|fee| facts::money(currency, fee.amount_minor)),
    };
    Ok(Sheet::Movement(Box::new(MovementSnapshot {
        schema: schema(doc_type),
        formatter: display::FORMATTER,
        document: head,
        issuer,
        client: party(client(tx, row.client)?),
        movement,
        allocations,
        unallocated: Some(facts::money(open.currency(), open.minor())),
    })))
}

fn currency_of_base(row: &StoredCash) -> Result<Currency> {
    currency(&row.base_currency)
}

/// The balance of one currency: invoices and refunds raise what the client
/// owes; credit notes, payments and adjustments lower it.
struct Balance {
    opening: Money,
    closing: Money,
}

fn statement<Tx>(
    tx: &mut Tx,
    ctx: &Ctx,
    id: ClientId,
    (from, to): (CivilDate, CivilDate),
    head: DocumentHead,
    issuer: Issuer,
) -> Result<Sheet>
where
    Tx: crate::finance::settlement::SettlementTx + crate::WorkTx,
{
    if to < from {
        return Err(BackendError::InvalidValue);
    }
    let query = AccountQuery {
        client: id,
        as_of: Some(to),
    };
    let account = accounts::statement(tx, ctx, &query)?;
    let mut entries = Vec::new();
    let mut balances: BTreeMap<String, Balance> = BTreeMap::new();
    for (_, entry) in account.entries {
        // A record without a known amount has nothing to print.
        let Availability::Available(native) = &entry.native else {
            continue;
        };
        let legacy = entry.flags.contains(&FinanceFlag::LegacyRecord);
        let kind = entry.record.kind;
        // Voided and reversed records keep no open amount.
        let cancelled = !legacy && kind != RecordKind::Settlement && entry.open.is_none();
        if cancelled {
            continue;
        }
        let currency = currency(&native.currency)?;
        let amount = Money::parse(currency, &native.amount)?;
        let signed = match kind {
            RecordKind::Invoice | RecordKind::Refund => amount,
            _ => Money::zero(currency).checked_sub(amount)?,
        };
        // Legacy records are listed and never added to a balance.
        if !legacy {
            let balance = balances
                .entry(native.currency.clone())
                .or_insert_with(|| Balance {
                    opening: Money::zero(currency),
                    closing: Money::zero(currency),
                });
            balance.closing = balance.closing.checked_add(signed)?;
            if entry.date < from {
                balance.opening = balance.opening.checked_add(signed)?;
            }
        }
        if entry.date >= from {
            entries.push(StatementEntry {
                date: facts::date(entry.date),
                kind: match kind {
                    RecordKind::Settlement => "adjustment".to_owned(),
                    kind => kind.code().to_owned(),
                },
                reference: entry
                    .record
                    .number
                    .or(entry.record.code)
                    .unwrap_or_default(),
                amount: facts::money(currency, signed.minor()),
            });
        }
    }
    let balances = balances
        .into_values()
        .map(|balance| StatementBalance {
            opening: facts::money(balance.opening.currency(), balance.opening.minor()),
            closing: facts::money(balance.closing.currency(), balance.closing.minor()),
        })
        .collect();
    Ok(Sheet::Statement(Box::new(AccountStatementSnapshot {
        schema: schema(DocumentType::AccountStatement),
        formatter: display::FORMATTER,
        document: head,
        issuer,
        client: party(account.client),
        period: Period {
            from: facts::date(from),
            to: facts::date(to),
        },
        entries,
        balances,
    })))
}

/// The id of no record, for a render that belongs to no client.
pub(crate) fn no_client() -> ClientId {
    ClientId(RecordId::from_bytes([0; 16]))
}
