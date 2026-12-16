//! The canonical, language-neutral facts frozen at issue: every printed fact
//! of a record, without any `display` member (AD-11).

use wl_backend_api::snapshot::{
    ClientParty, ComponentLine, CreditNoteSnapshot, DateValue, Decimal, DocumentHead, Fx,
    InvoiceReference, InvoiceSnapshot, Issuer, Line, MoneyValue, SCHEMA_MAJOR, SchemaRef, Totals,
};
use wl_backend_api::{
    BackendError, DeserializeOwned, DocumentType, IssuerGaps, Language, Result, Serialize,
};
use wl_domain::{CivilDate, Currency, Money};

use super::StoredIssuer;
use super::display;
use crate::finance::{StoredClientFacts, StoredComponent, StoredInvoiceLine};

/// The member a display formatter adds and facts never hold.
const DISPLAY: &str = "display";

/// The canonical JSON of snapshots: compact, with the keys of every object in
/// order, so equal content is equal bytes.
pub trait SnapshotCodec: Send + Sync {
    fn encode<V: Serialize + ?Sized>(&self, value: &V) -> Result<Vec<u8>>;
    /// As [`SnapshotCodec::encode`], leaving out every member named `member`.
    fn encode_without<V: Serialize + ?Sized>(&self, value: &V, member: &str) -> Result<Vec<u8>>;
    fn decode<V: DeserializeOwned>(&self, json: &[u8]) -> Result<V>;
}

/// The facts of one issued record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Printed {
    Invoice(Box<InvoiceSnapshot>),
    CreditNote(Box<CreditNoteSnapshot>),
}

impl Printed {
    /// The frozen facts of `doc_type`, which must be an invoice or a credit note.
    pub fn read(codec: &impl SnapshotCodec, doc_type: DocumentType, json: &[u8]) -> Result<Self> {
        match doc_type {
            DocumentType::Invoice => Ok(Self::Invoice(Box::new(codec.decode(json)?))),
            DocumentType::CreditNote => Ok(Self::CreditNote(Box::new(codec.decode(json)?))),
            _ => Err(BackendError::DatasetDamaged),
        }
    }

    pub fn doc_type(&self) -> DocumentType {
        match self {
            Self::Invoice(_) => DocumentType::Invoice,
            Self::CreditNote(_) => DocumentType::CreditNote,
        }
    }

    fn head(&self) -> &DocumentHead {
        match self {
            Self::Invoice(snapshot) => &snapshot.document,
            Self::CreditNote(snapshot) => &snapshot.document,
        }
    }

    fn head_mut(&mut self) -> &mut DocumentHead {
        match self {
            Self::Invoice(snapshot) => &mut snapshot.document,
            Self::CreditNote(snapshot) => &mut snapshot.document,
        }
    }

    /// The legal number printed on the document.
    pub fn number(&self) -> &str {
        self.head().number.as_deref().unwrap_or_default()
    }

    /// The same facts under another number.
    pub(crate) fn numbered(mut self, number: &str) -> Self {
        self.head_mut().number = Some(number.to_owned());
        self
    }

    /// The bytes that are frozen.
    pub fn facts_json(&self, codec: &impl SnapshotCodec) -> Result<Vec<u8>> {
        match self {
            Self::Invoice(snapshot) => codec.encode_without(snapshot, DISPLAY),
            Self::CreditNote(snapshot) => codec.encode_without(snapshot, DISPLAY),
        }
    }

    /// The render snapshot: these facts with the display block of `language`.
    pub fn data_json(&self, codec: &impl SnapshotCodec, language: Language) -> Result<Vec<u8>> {
        match self.clone() {
            Self::Invoice(mut snapshot) => {
                display::invoice(&mut snapshot, language);
                codec.encode(&snapshot)
            }
            Self::CreditNote(mut snapshot) => {
                display::credit_note(&mut snapshot, language);
                codec.encode(&snapshot)
            }
        }
    }
}

/// The issuer as printed, or the members that keep it from being (FR-19).
pub(crate) fn issuer(stored: Option<&StoredIssuer>, logo: Option<String>) -> Result<Issuer> {
    let blank = |text: Option<&String>| text.is_none_or(|text| text.trim().is_empty());
    let gaps = IssuerGaps {
        legal_name: blank(stored.map(|issuer| &issuer.legal_name)),
        address: blank(stored.map(|issuer| &issuer.address)),
    };
    match stored {
        Some(issuer) if !gaps.legal_name && !gaps.address => Ok(Issuer {
            legal_name: issuer.legal_name.clone(),
            address: issuer.address.clone(),
            country: issuer.country.clone(),
            vat_id: issuer.vat_id.clone(),
            tax_code: issuer.tax_code.clone(),
            email: issuer.email.clone(),
            phone: issuer.phone.clone(),
            payment_details: issuer.payment_details.clone(),
            logo,
        }),
        _ => Err(BackendError::IssuerIncomplete(gaps)),
    }
}

/// The language asked for, else the one of the client.
pub(crate) fn language(asked: Option<Language>, client_locale: Option<&str>) -> Result<Language> {
    asked
        .or(match client_locale {
            Some("it") => Some(Language::It),
            Some("en") => Some(Language::En),
            _ => None,
        })
        .ok_or(BackendError::DocumentLanguageRequired)
}

/// An amount of stored minor units, not yet printed.
pub(crate) fn money(currency: Currency, minor: i64) -> MoneyValue {
    MoneyValue {
        amount: Decimal(Money::from_minor(currency, minor).to_canonical_string()),
        currency: currency.code().as_str().to_owned(),
        display: String::new(),
    }
}

/// A date, not yet printed.
pub(crate) fn date(date: CivilDate) -> DateValue {
    DateValue {
        date,
        display: String::new(),
    }
}

fn schema(doc_type: DocumentType) -> SchemaRef {
    SchemaRef {
        r#type: doc_type.code().to_owned(),
        major: SCHEMA_MAJOR,
    }
}

fn head(
    language: Language,
    number: String,
    issue_on: CivilDate,
    due_on: Option<CivilDate>,
) -> DocumentHead {
    DocumentHead {
        language: display::code(language).to_owned(),
        draft: false,
        number: Some(number),
        issue_on: Some(issue_on),
        due_on,
        display: Default::default(),
    }
}

fn client(stored: &StoredClientFacts) -> ClientParty {
    ClientParty {
        name: stored.name.clone(),
        company: stored.company.clone(),
        address: stored.address.clone(),
        country: stored.country.clone(),
        vat_id: stored.vat_id.clone(),
        tax_code: stored.tax_code.clone(),
    }
}

/// A line of a stored invoice.
pub(crate) fn invoice_line(currency: Currency, stored: &StoredInvoiceLine) -> Line {
    Line {
        position: u32::from(stored.position),
        description: stored.description.clone(),
        quantity: Some(Decimal(stored.quantity.clone())),
        unit: stored.unit_name.clone(),
        rate: stored.rate.clone().map(Decimal),
        amount: money(currency, stored.amount_minor),
    }
}

/// Discounts, surcharges and taxes with their computed, signed amounts.
fn component_lines(currency: Currency, stored: &[StoredComponent]) -> Vec<ComponentLine> {
    stored
        .iter()
        .map(|component| ComponentLine {
            kind: component.kind.clone(),
            label: component.label.clone(),
            percent: component.percent.clone().map(Decimal),
            amount: money(currency, component.amount_minor.unwrap_or_default()),
        })
        .collect()
}

/// The stored figures of a document, in minor units.
pub(crate) struct Figures<'a> {
    pub currency: Currency,
    pub components: &'a [StoredComponent],
    pub net_minor: i64,
    pub tax_total_minor: i64,
    pub total_minor: i64,
    /// The total in the base currency, for a foreign-currency document.
    pub base_total: Option<MoneyValue>,
    pub fx: Option<Fx>,
}

impl Figures<'_> {
    fn totals(&self) -> Totals {
        Totals {
            net: money(self.currency, self.net_minor),
            tax_total: money(self.currency, self.tax_total_minor),
            total: money(self.currency, self.total_minor),
            base_total: self.base_total.clone(),
        }
    }
}

/// What an invoice prints.
pub(crate) struct InvoiceParts<'a> {
    pub language: Language,
    pub number: String,
    pub issue_on: CivilDate,
    pub due_on: CivilDate,
    pub client: &'a StoredClientFacts,
    pub lines: &'a [StoredInvoiceLine],
    pub figures: Figures<'a>,
    pub notes: Option<String>,
}

pub(crate) fn invoice(issuer: Issuer, parts: InvoiceParts<'_>) -> Result<Printed> {
    let currency = parts.figures.currency;
    let payment_terms_days = parts
        .client
        .payment_terms_days
        .map(u32::try_from)
        .transpose()
        .map_err(|_| BackendError::DatasetDamaged)?;
    Ok(Printed::Invoice(Box::new(InvoiceSnapshot {
        schema: schema(DocumentType::Invoice),
        formatter: display::FORMATTER,
        document: head(
            parts.language,
            parts.number,
            parts.issue_on,
            Some(parts.due_on),
        ),
        issuer,
        client: client(parts.client),
        lines: parts
            .lines
            .iter()
            .map(|line| invoice_line(currency, line))
            .collect(),
        components: component_lines(currency, parts.figures.components),
        totals: parts.figures.totals(),
        fx: parts.figures.fx.clone(),
        payment_terms_days,
        notes: parts.notes,
    })))
}

/// What a credit note prints.
pub(crate) struct CreditNoteParts<'a> {
    pub language: Language,
    pub number: String,
    pub issue_on: CivilDate,
    /// The client as frozen on the credited invoice.
    pub client: &'a StoredClientFacts,
    pub invoice: InvoiceReference,
    pub lines: Vec<Line>,
    pub figures: Figures<'a>,
    pub notes: Option<String>,
}

pub(crate) fn credit_note(issuer: Issuer, parts: CreditNoteParts<'_>) -> Printed {
    Printed::CreditNote(Box::new(CreditNoteSnapshot {
        schema: schema(DocumentType::CreditNote),
        formatter: display::FORMATTER,
        document: head(parts.language, parts.number, parts.issue_on, None),
        issuer,
        client: client(parts.client),
        invoice: parts.invoice,
        lines: parts.lines,
        components: component_lines(parts.figures.currency, parts.figures.components),
        totals: parts.figures.totals(),
        fx: parts.figures.fx.clone(),
        notes: parts.notes,
    }))
}
