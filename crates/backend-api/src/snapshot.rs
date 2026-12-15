//! The versioned JSON a template renders (SP-spec M5 5.4), one schema per
//! document type. `snapshot_struct!` emits each struct and its schema from the
//! same tokens (AD-15). Money is always canonical decimal text, never a number.

use std::fmt::{self, Write as _};

use serde::de::{DeserializeSeed, Deserializer, Error as _, MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Serialize};
use wl_domain::CivilDate;

use crate::DocumentType;

/// The major version of every snapshot schema.
pub const SCHEMA_MAJOR: u32 = 1;

/// The form of one value of a snapshot.
#[derive(Debug, Clone, Copy)]
pub enum Shape {
    Text,
    /// Canonical decimal text.
    Decimal,
    /// An ISO 8601 civil date.
    Date,
    Integer,
    Boolean,
    Object(&'static [FieldShape]),
    List(&'static Shape),
    /// May be absent or `null`.
    Nullable(&'static Shape),
}

#[derive(Debug, Clone, Copy)]
pub struct FieldShape {
    name: &'static str,
    shape: Shape,
    description: &'static str,
}

pub trait Shaped {
    const SHAPE: Shape;
}

impl Shaped for String {
    const SHAPE: Shape = Shape::Text;
}

impl Shaped for u32 {
    const SHAPE: Shape = Shape::Integer;
}

impl Shaped for bool {
    const SHAPE: Shape = Shape::Boolean;
}

impl Shaped for CivilDate {
    const SHAPE: Shape = Shape::Date;
}

impl<T: Shaped> Shaped for Option<T> {
    const SHAPE: Shape = Shape::Nullable(&T::SHAPE);
}

impl<T: Shaped> Shaped for Vec<T> {
    const SHAPE: Shape = Shape::List(&T::SHAPE);
}

/// Canonical decimal text, checked by [`validate`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decimal(pub String);

impl Shaped for Decimal {
    const SHAPE: Shape = Shape::Decimal;
}

macro_rules! snapshot_struct {
    (
        $(#[$meta:meta])*
        $name:ident { $($(#[doc = $doc:literal])+ $field:ident: $type:ty $([$absent:ident])?,)+ }
    ) => {
        $(#[$meta])*
        #[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct $name {
            $($(#[doc = $doc])+ $(#[serde($absent)])? pub $field: $type,)+
        }

        impl Shaped for $name {
            const SHAPE: Shape = Shape::Object(&[
                $(FieldShape {
                    name: stringify!($field),
                    shape: <$type as Shaped>::SHAPE,
                    description: concat!($($doc),+),
                },)+
            ]);
        }
    };
}

snapshot_struct! {
    SchemaRef {
        /// Document type of the schema.
        r#type: String,
        /// Major version of the schema.
        major: u32,
    }
}

snapshot_struct! {
    /// An amount, with the text the core formatted for the document language.
    MoneyValue {
        /// Canonical decimal amount.
        amount: Decimal,
        /// ISO 4217 code.
        currency: String,
        // Frozen facts carry no `display` member.
        /// The amount as printed.
        display: String [default],
    }
}

snapshot_struct! {
    /// A date with the text printed for it.
    DateValue {
        /// The date.
        date: CivilDate,
        /// The date as printed.
        display: String [default],
    }
}

snapshot_struct! {
    #[derive(Default)]
    DocumentDisplay {
        /// Issue date as printed.
        issue_on: Option<String>,
        /// Due date as printed.
        due_on: Option<String>,
    }
}

snapshot_struct! {
    DocumentHead {
        /// Document language, `it` or `en`.
        language: String,
        /// True in the preview of a draft.
        draft: bool,
        /// Legal number; `null` in a draft and in unnumbered documents.
        number: Option<String>,
        /// Issue date.
        issue_on: Option<CivilDate>,
        /// Due date.
        due_on: Option<CivilDate>,
        /// Printed forms of the dates.
        display: DocumentDisplay [default],
    }
}

snapshot_struct! {
    Issuer {
        /// Legal name of the business.
        legal_name: String,
        /// Postal address.
        address: String,
        /// Country code.
        country: Option<String>,
        /// VAT number.
        vat_id: Option<String>,
        /// Tax code.
        tax_code: Option<String>,
        /// Email address.
        email: Option<String>,
        /// Telephone number.
        phone: Option<String>,
        /// How to pay.
        payment_details: Option<String>,
        /// Path of the logo inside the render bundle.
        logo: Option<String>,
    }
}

snapshot_struct! {
    ClientParty {
        /// Name of the client.
        name: String,
        /// Company name.
        company: Option<String>,
        /// Postal address.
        address: Option<String>,
        /// Country code.
        country: Option<String>,
        /// VAT number.
        vat_id: Option<String>,
        /// Tax code.
        tax_code: Option<String>,
    }
}

snapshot_struct! {
    Line {
        /// Position from 1.
        position: u32,
        /// What was delivered.
        description: String,
        /// Quantity.
        quantity: Option<Decimal>,
        /// Unit name.
        unit: Option<String>,
        /// Price per unit.
        rate: Option<Decimal>,
        /// Line total.
        amount: MoneyValue,
    }
}

snapshot_struct! {
    /// A discount, surcharge or tax.
    ComponentLine {
        /// Stable component code.
        kind: String,
        /// Printed label.
        label: String,
        /// Percentage, when the component is one.
        percent: Option<Decimal>,
        /// Signed amount.
        amount: MoneyValue,
    }
}

snapshot_struct! {
    Totals {
        /// Total before taxes.
        net: MoneyValue,
        /// Sum of the taxes.
        tax_total: MoneyValue,
        /// Total to pay.
        total: MoneyValue,
        /// Total in the base currency, for a foreign-currency document.
        base_total: Option<MoneyValue>,
    }
}

snapshot_struct! {
    /// The exchange rate a document was posted with.
    Fx {
        /// Base currency.
        base_currency: String,
        /// Base-currency units per unit of the document currency.
        rate: Decimal,
        /// Date of the rate.
        rate_on: DateValue,
    }
}

snapshot_struct! {
    InvoiceReference {
        /// Legal number of the invoice.
        number: String,
        /// Its issue date.
        issue_on: DateValue,
    }
}

snapshot_struct! {
    PriceEntry {
        /// Service name.
        service: String,
        /// Unit name.
        unit: String,
        /// Price per unit.
        unit_price: MoneyValue,
    }
}

snapshot_struct! {
    /// The project or job a confirmation is about.
    Work {
        /// Readable code.
        code: String,
        /// Name.
        name: String,
        /// Description.
        description: Option<String>,
        /// Client reference.
        client_reference: Option<String>,
        /// Purchase order number.
        po_number: Option<String>,
        /// Start date.
        start_on: Option<DateValue>,
        /// Deadline.
        deadline_on: Option<DateValue>,
    }
}

snapshot_struct! {
    /// A recorded payment or refund.
    Movement {
        /// Readable code.
        code: String,
        /// Date of the movement.
        date: DateValue,
        /// Payment method.
        method: Option<String>,
        /// External reference.
        reference: Option<String>,
        /// Amount moved.
        amount: MoneyValue,
        /// Fee withheld.
        fee: Option<MoneyValue>,
    }
}

snapshot_struct! {
    AllocationEntry {
        /// Number of the document settled.
        document_number: String,
        /// Amount allocated to it.
        amount: MoneyValue,
    }
}

snapshot_struct! {
    Period {
        /// First day.
        from: DateValue,
        /// Last day.
        to: DateValue,
    }
}

snapshot_struct! {
    StatementEntry {
        /// Effective date.
        date: DateValue,
        /// Stable entry code.
        kind: String,
        /// Document number or movement code.
        reference: String,
        /// Signed amount.
        amount: MoneyValue,
    }
}

snapshot_struct! {
    StatementBalance {
        /// Balance at the start of the period.
        opening: MoneyValue,
        /// Balance at its end.
        closing: MoneyValue,
    }
}

snapshot_struct! {
    InvoiceSnapshot {
        /// Schema identity.
        schema: SchemaRef,
        /// Version of the display formatter.
        formatter: u32,
        /// Document head.
        document: DocumentHead,
        /// The business.
        issuer: Issuer,
        /// The client.
        client: ClientParty,
        /// Invoiced lines.
        lines: Vec<Line>,
        /// Discounts, surcharges and taxes.
        components: Vec<ComponentLine>,
        /// Stored totals.
        totals: Totals,
        /// Exchange rate of a foreign-currency document.
        fx: Option<Fx>,
        /// Payment terms in days.
        payment_terms_days: Option<u32>,
        /// Notes.
        notes: Option<String>,
    }
}

snapshot_struct! {
    CreditNoteSnapshot {
        /// Schema identity.
        schema: SchemaRef,
        /// Version of the display formatter.
        formatter: u32,
        /// Document head.
        document: DocumentHead,
        /// The business.
        issuer: Issuer,
        /// The client.
        client: ClientParty,
        /// The credited invoice.
        invoice: InvoiceReference,
        /// Credited lines.
        lines: Vec<Line>,
        /// Discounts, surcharges and taxes.
        components: Vec<ComponentLine>,
        /// Stored totals.
        totals: Totals,
        /// Exchange rate of a foreign-currency document.
        fx: Option<Fx>,
        /// Notes.
        notes: Option<String>,
    }
}

snapshot_struct! {
    QuotationSnapshot {
        /// Schema identity.
        schema: SchemaRef,
        /// Version of the display formatter.
        formatter: u32,
        /// Document head.
        document: DocumentHead,
        /// The business.
        issuer: Issuer,
        /// The client or prospect.
        client: ClientParty,
        /// Title of the quote.
        title: Option<String>,
        /// Quoted items.
        lines: Vec<Line>,
        /// Discounts, surcharges and taxes.
        components: Vec<ComponentLine>,
        /// Totals.
        totals: Totals,
        /// Notes.
        notes: Option<String>,
    }
}

snapshot_struct! {
    PriceListSnapshot {
        /// Schema identity.
        schema: SchemaRef,
        /// Version of the display formatter.
        formatter: u32,
        /// Document head.
        document: DocumentHead,
        /// The business.
        issuer: Issuer,
        /// The client; `null` for the general price list.
        client: Option<ClientParty>,
        /// Prices.
        prices: Vec<PriceEntry>,
        /// Notes.
        notes: Option<String>,
    }
}

snapshot_struct! {
    /// The schema of a project confirmation and of a job confirmation.
    ConfirmationSnapshot {
        /// Schema identity.
        schema: SchemaRef,
        /// Version of the display formatter.
        formatter: u32,
        /// Document head.
        document: DocumentHead,
        /// The business.
        issuer: Issuer,
        /// The client.
        client: ClientParty,
        /// The confirmed project or job.
        work: Work,
        /// Confirmed items.
        lines: Vec<Line>,
        /// Totals, when the work is priced.
        totals: Option<Totals>,
        /// Notes.
        notes: Option<String>,
    }
}

snapshot_struct! {
    /// The schema of a payment summary and of a refund summary.
    MovementSnapshot {
        /// Schema identity.
        schema: SchemaRef,
        /// Version of the display formatter.
        formatter: u32,
        /// Document head.
        document: DocumentHead,
        /// The business.
        issuer: Issuer,
        /// The client.
        client: ClientParty,
        /// The payment or refund.
        movement: Movement,
        /// What it settles.
        allocations: Vec<AllocationEntry>,
        /// The part not allocated.
        unallocated: Option<MoneyValue>,
    }
}

snapshot_struct! {
    AccountStatementSnapshot {
        /// Schema identity.
        schema: SchemaRef,
        /// Version of the display formatter.
        formatter: u32,
        /// Document head.
        document: DocumentHead,
        /// The business.
        issuer: Issuer,
        /// The client.
        client: ClientParty,
        /// Period of the statement.
        period: Period,
        /// Movements of the period.
        entries: Vec<StatementEntry>,
        /// Balances, one per currency.
        balances: Vec<StatementBalance>,
    }
}

fn shape_of(doc_type: DocumentType) -> Shape {
    use DocumentType as D;
    match doc_type {
        D::PriceList => PriceListSnapshot::SHAPE,
        D::Quotation => QuotationSnapshot::SHAPE,
        D::ProjectConfirmation | D::JobConfirmation => ConfirmationSnapshot::SHAPE,
        D::Invoice => InvoiceSnapshot::SHAPE,
        D::CreditNote => CreditNoteSnapshot::SHAPE,
        D::PaymentSummary | D::RefundSummary => MovementSnapshot::SHAPE,
        D::AccountStatement => AccountStatementSnapshot::SHAPE,
    }
}

/// `r#type` is written `type`.
fn json_name(field: &FieldShape) -> &'static str {
    field.name.trim_start_matches("r#")
}

/// The first place where a value departs from its schema.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SnapshotViolation {
    /// Such as `lines[0].amount.amount`; names only, never values.
    pub path: String,
}

impl fmt::Display for SnapshotViolation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the snapshot departs from its schema at {}", self.path)
    }
}

impl std::error::Error for SnapshotViolation {}

/// Checks a value, such as a template's sample, against the schema of a type.
pub fn validate<'de, D: Deserializer<'de>>(
    doc_type: DocumentType,
    value: D,
) -> Result<(), SnapshotViolation> {
    let mut failed = None;
    let walk = Walk {
        shape: shape_of(doc_type),
        path: String::new(),
        doc_type,
        failed: &mut failed,
    };
    match walk.deserialize(value) {
        Ok(()) => Ok(()),
        Err(_) => Err(SnapshotViolation {
            path: failed.unwrap_or_default(),
        }),
    }
}

struct Walk<'a> {
    shape: Shape,
    path: String,
    doc_type: DocumentType,
    failed: &'a mut Option<String>,
}

impl Walk<'_> {
    fn child(&mut self, shape: Shape, path: String) -> Walk<'_> {
        Walk {
            shape,
            path,
            doc_type: self.doc_type,
            failed: self.failed,
        }
    }

    fn member(&self, name: &str) -> String {
        match self.path.as_str() {
            "" => name.to_owned(),
            parent => format!("{parent}.{name}"),
        }
    }

    fn accept_text(&self, text: &str) -> bool {
        match self.shape {
            Shape::Text => self.path != "schema.type" || text == self.doc_type.code(),
            Shape::Decimal => is_canonical_decimal(text),
            Shape::Date => CivilDate::deserialize(serde::de::value::StrDeserializer::<
                serde::de::value::Error,
            >::new(text))
            .is_ok(),
            _ => false,
        }
    }

    fn accept_integer(&self, value: u64) -> bool {
        matches!(self.shape, Shape::Integer)
            && u32::try_from(value).is_ok()
            && (self.path != "schema.major" || value == u64::from(SCHEMA_MAJOR))
    }
}

fn is_canonical_decimal(text: &str) -> bool {
    let digits = |part: &str| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit());
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = match unsigned.split_once('.') {
        Some((whole, fraction)) => (whole, Some(fraction)),
        None => (unsigned, None),
    };
    digits(whole) && (whole == "0" || !whole.starts_with('0')) && fraction.is_none_or(digits)
}

impl<'de> DeserializeSeed<'de> for Walk<'_> {
    type Value = ();

    fn deserialize<D: Deserializer<'de>>(mut self, value: D) -> Result<(), D::Error> {
        let path = self.path.clone();
        let outcome = match self.shape {
            Shape::Nullable(inner) => {
                self.shape = *inner;
                value.deserialize_option(OptionWalk(self.child(*inner, path.clone())))
            }
            _ => value.deserialize_any(self.child(self.shape, path.clone())),
        };
        if outcome.is_err() {
            // The deepest value fails first and keeps its path.
            self.failed.get_or_insert(path);
        }
        outcome
    }
}

struct OptionWalk<'a>(Walk<'a>);

impl<'de> Visitor<'de> for OptionWalk<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value or null")
    }

    fn visit_none<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_unit<E>(self) -> Result<(), E> {
        Ok(())
    }

    fn visit_some<D: Deserializer<'de>>(self, value: D) -> Result<(), D::Error> {
        self.0.deserialize(value)
    }
}

/// Every kind of value a visitor method does not accept is refused by serde.
impl<'de> Visitor<'de> for Walk<'_> {
    type Value = ();

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a value of the snapshot schema")
    }

    fn visit_bool<E: serde::de::Error>(self, _: bool) -> Result<(), E> {
        accepted(matches!(self.shape, Shape::Boolean))
    }

    fn visit_u64<E: serde::de::Error>(self, value: u64) -> Result<(), E> {
        accepted(self.accept_integer(value))
    }

    fn visit_i64<E: serde::de::Error>(self, value: i64) -> Result<(), E> {
        accepted(u64::try_from(value).is_ok_and(|value| self.accept_integer(value)))
    }

    fn visit_str<E: serde::de::Error>(self, value: &str) -> Result<(), E> {
        accepted(self.accept_text(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(mut self, mut items: A) -> Result<(), A::Error> {
        let Shape::List(item) = self.shape else {
            return Err(A::Error::custom("unexpected list"));
        };
        let mut index = 0_usize;
        loop {
            let path = format!("{}[{index}]", self.path);
            if items.next_element_seed(self.child(*item, path))?.is_none() {
                return Ok(());
            }
            index += 1;
        }
    }

    fn visit_map<A: MapAccess<'de>>(mut self, mut entries: A) -> Result<(), A::Error> {
        let Shape::Object(fields) = self.shape else {
            return Err(A::Error::custom("unexpected object"));
        };
        let mut seen = Vec::with_capacity(fields.len());
        while let Some(name) = entries.next_key::<String>()? {
            let path = self.member(&name);
            let field = fields.iter().find(|field| json_name(field) == name);
            let Some(field) = field.filter(|field| !seen.contains(&json_name(field))) else {
                self.failed.get_or_insert(path);
                return Err(A::Error::custom("unknown or repeated field"));
            };
            seen.push(json_name(field));
            entries.next_value_seed(self.child(field.shape, path))?;
        }
        let missing = fields.iter().find(|field| {
            !matches!(field.shape, Shape::Nullable(_)) && !seen.contains(&json_name(field))
        });
        match missing {
            None => Ok(()),
            Some(field) => {
                let path = self.member(json_name(field));
                self.failed.get_or_insert(path);
                Err(A::Error::custom("missing field"))
            }
        }
    }
}

fn accepted<E: serde::de::Error>(fits: bool) -> Result<(), E> {
    if fits {
        Ok(())
    } else {
        Err(E::custom("the value does not fit the schema"))
    }
}

/// The JSON Schema of a document type, as committed under `templates/schema/`.
pub fn json_schema(doc_type: DocumentType) -> String {
    let code = doc_type.code();
    let mut out = format!(
        "{{\n  \"$schema\": \"https://json-schema.org/draft/2020-12/schema\",\n  \
         \"title\": \"{code}.v{SCHEMA_MAJOR}\",\n  "
    );
    write_body(&mut out, shape_of(doc_type), "", doc_type, 1);
    out.push_str("\n}\n");
    out
}

/// The members of one schema object, without its braces.
fn write_body(out: &mut String, shape: Shape, path: &str, doc_type: DocumentType, depth: usize) {
    match shape {
        Shape::Text if path == "schema.type" => {
            let _ = write!(out, "\"const\": \"{}\"", doc_type.code());
        }
        Shape::Integer if path == "schema.major" => {
            let _ = write!(out, "\"const\": {SCHEMA_MAJOR}");
        }
        Shape::Text => out.push_str("\"type\": \"string\""),
        Shape::Decimal => {
            out.push_str("\"type\": \"string\", \"pattern\": \"^-?(0|[1-9][0-9]*)(\\\\.[0-9]+)?$\"")
        }
        Shape::Date => out.push_str("\"type\": \"string\", \"format\": \"date\""),
        Shape::Integer => out.push_str("\"type\": \"integer\", \"minimum\": 0"),
        Shape::Boolean => out.push_str("\"type\": \"boolean\""),
        Shape::List(item) => {
            out.push_str("\"type\": \"array\", \"items\": { ");
            write_body(out, *item, path, doc_type, depth);
            out.push_str(" }");
        }
        Shape::Nullable(inner) => {
            out.push_str("\"anyOf\": [{ \"type\": \"null\" }, { ");
            write_body(out, *inner, path, doc_type, depth);
            out.push_str(" }]");
        }
        Shape::Object(fields) => write_object(out, fields, path, doc_type, depth),
    }
}

fn write_object(
    out: &mut String,
    fields: &[FieldShape],
    path: &str,
    doc_type: DocumentType,
    depth: usize,
) {
    let pad = "  ".repeat(depth);
    let required: Vec<String> = fields
        .iter()
        .filter(|field| !matches!(field.shape, Shape::Nullable(_)))
        .map(|field| format!("\"{}\"", json_name(field)))
        .collect();
    let _ = write!(
        out,
        "\"type\": \"object\",\n{pad}\"additionalProperties\": false,\n\
         {pad}\"required\": [{}],\n{pad}\"properties\": {{",
        required.join(", ")
    );
    for (index, field) in fields.iter().enumerate() {
        let separator = if index == 0 { "" } else { "," };
        let name = json_name(field);
        let child = match path {
            "" => name.to_owned(),
            parent => format!("{parent}.{name}"),
        };
        let _ = write!(
            out,
            "{separator}\n{pad}  \"{name}\": {{ \"description\": \"{}\", ",
            escaped(field.description.trim())
        );
        write_body(out, field.shape, &child, doc_type, depth + 2);
        out.push_str(" }");
    }
    let _ = write!(out, "\n{pad}}}");
}

/// Descriptions are one-line doc comments of this module.
fn escaped(text: &str) -> String {
    text.replace('\\', "\\\\").replace('"', "\\\"")
}

/// The variables a template of a type can read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct VariableReference {
    pub doc_type: DocumentType,
    pub schema_major: u32,
    pub variables: Vec<Variable>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Variable {
    /// Such as `lines[].amount.display`.
    pub path: String,
    pub kind: String,
    /// May be absent or `null`.
    pub optional: bool,
    pub description: String,
}

pub fn variable_reference(doc_type: DocumentType) -> VariableReference {
    let mut variables = Vec::new();
    collect(&mut variables, shape_of(doc_type), "");
    VariableReference {
        doc_type,
        schema_major: SCHEMA_MAJOR,
        variables,
    }
}

fn collect(variables: &mut Vec<Variable>, shape: Shape, path: &str) {
    match shape {
        Shape::Nullable(inner) => collect(variables, *inner, path),
        Shape::List(item) => collect(variables, *item, &format!("{path}[]")),
        Shape::Object(fields) => {
            for field in fields {
                let name = json_name(field);
                let child = match path {
                    "" => name.to_owned(),
                    parent => format!("{parent}.{name}"),
                };
                variables.push(Variable {
                    path: child.clone(),
                    kind: kind_of(field.shape).to_owned(),
                    optional: matches!(field.shape, Shape::Nullable(_)),
                    description: field.description.trim().to_owned(),
                });
                collect(variables, field.shape, &child);
            }
        }
        _ => {}
    }
}

fn kind_of(shape: Shape) -> &'static str {
    match shape {
        Shape::Text => "text",
        Shape::Decimal => "decimal",
        Shape::Date => "date",
        Shape::Integer => "integer",
        Shape::Boolean => "boolean",
        Shape::Object(_) => "object",
        Shape::List(_) => "list",
        Shape::Nullable(inner) => kind_of(*inner),
    }
}

/// The committed `templates/schema/variables.md`.
pub fn variable_reference_markdown() -> String {
    let mut out = String::from(
        "# Template variables\n\nGenerated from `wl_backend_api::snapshot`; do not edit.\n",
    );
    for doc_type in DocumentType::ALL {
        let _ = write!(
            out,
            "\n## {}.v{SCHEMA_MAJOR}\n\n| Variable | Type | Optional | Description |\n\
             |---|---|---|---|\n",
            doc_type.code()
        );
        for variable in variable_reference(doc_type).variables {
            let optional = if variable.optional { "yes" } else { "no" };
            let _ = writeln!(
                out,
                "| `{}` | {} | {optional} | {} |",
                variable.path, variable.kind, variable.description
            );
        }
    }
    out
}
