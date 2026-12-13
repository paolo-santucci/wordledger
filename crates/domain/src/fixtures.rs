//! Synthetic fixture data exchanged between the generator and the business
//! store: one row type per business table, and probes that read one known value.
//!
//! Status, currency and fee kind are the stored raw codes, so that rows can
//! carry values this version does not recognise.

use serde::{Deserialize, Serialize};

use crate::{
    CivilDate, DomainError, HumanCode, Quantity, Rate, RecordId, UtcTimestamp, decimal_string,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FixtureSize {
    Small,
    Medium,
    Large,
}

/// Every row of one synthetic dataset, each list in generation order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FixtureBatch {
    pub lineage_id: RecordId,
    pub clients: Vec<ClientRow>,
    pub jobs: Vec<JobRow>,
    pub invoices: Vec<InvoiceRow>,
    pub invoice_lines: Vec<InvoiceLineRow>,
    pub payments: Vec<PaymentRow>,
    pub allocations: Vec<AllocationRow>,
    pub files: Vec<FileRow>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ClientRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub display_name: String,
    pub default_currency: String,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JobRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub title: String,
    pub status: String,
    pub currency: String,
    pub quantity: Quantity,
    #[serde(with = "decimal_string")]
    pub unit_price_minor: i64,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub status: String,
    pub currency: String,
    pub issue_date: CivilDate,
    #[serde(with = "decimal_string")]
    pub total_minor: i64,
    pub base_currency: String,
    #[serde(with = "decimal_string")]
    pub base_total_minor: i64,
    /// Absent when the invoice is in its base currency.
    pub fx_rate: Option<Rate>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InvoiceLineRow {
    pub id: RecordId,
    pub invoice_id: RecordId,
    #[serde(with = "decimal_string")]
    pub line_no: u32,
    pub job_id: Option<RecordId>,
    pub description: String,
    pub quantity: Quantity,
    #[serde(with = "decimal_string")]
    pub unit_price_minor: i64,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PaymentRow {
    pub id: RecordId,
    pub code: HumanCode,
    pub client_id: RecordId,
    pub currency: String,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    pub received_on: CivilDate,
    pub fee_kind: Option<String>,
    #[serde(with = "decimal_string::optional")]
    pub fee_minor: Option<i64>,
    pub created_at: UtcTimestamp,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AllocationRow {
    pub id: RecordId,
    pub payment_id: RecordId,
    pub invoice_id: RecordId,
    /// The payment currency.
    pub currency: String,
    #[serde(with = "decimal_string")]
    pub amount_minor: i64,
    /// In the invoice base currency.
    #[serde(with = "decimal_string")]
    pub base_amount_minor: i64,
    pub created_at: UtcTimestamp,
}

/// Metadata of one managed file; its contents are stored by `sha256`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileRow {
    pub id: RecordId,
    pub sha256: String,
    #[serde(with = "decimal_string")]
    pub byte_len: u64,
    pub media_type: String,
    pub original_name: String,
    pub owner_kind: Option<String>,
    pub owner_id: Option<RecordId>,
    pub created_at: UtcTimestamp,
}

/// Records that carry a human code and can therefore be probed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeEntity {
    Client,
    Job,
    Invoice,
    Payment,
}

/// The closed set of values a probe may read; no other column is reachable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProbeField {
    ClientDisplayName,
    ClientDefaultCurrency,
    JobTitle,
    JobStatus,
    JobCurrency,
    JobQuantity,
    JobAmountMinor,
    InvoiceStatus,
    InvoiceCurrency,
    InvoiceTotalMinor,
    InvoiceBaseTotalMinor,
    PaymentCurrency,
    PaymentAmountMinor,
    PaymentFeeKind,
}

impl ProbeField {
    pub const ALL: [ProbeField; 14] = [
        Self::ClientDisplayName,
        Self::ClientDefaultCurrency,
        Self::JobTitle,
        Self::JobStatus,
        Self::JobCurrency,
        Self::JobQuantity,
        Self::JobAmountMinor,
        Self::InvoiceStatus,
        Self::InvoiceCurrency,
        Self::InvoiceTotalMinor,
        Self::InvoiceBaseTotalMinor,
        Self::PaymentCurrency,
        Self::PaymentAmountMinor,
        Self::PaymentFeeKind,
    ];

    pub fn entity(self) -> ProbeEntity {
        match self {
            Self::ClientDisplayName | Self::ClientDefaultCurrency => ProbeEntity::Client,
            Self::JobTitle
            | Self::JobStatus
            | Self::JobCurrency
            | Self::JobQuantity
            | Self::JobAmountMinor => ProbeEntity::Job,
            Self::InvoiceStatus
            | Self::InvoiceCurrency
            | Self::InvoiceTotalMinor
            | Self::InvoiceBaseTotalMinor => ProbeEntity::Invoice,
            Self::PaymentCurrency | Self::PaymentAmountMinor | Self::PaymentFeeKind => {
                ProbeEntity::Payment
            }
        }
    }

    /// The field name within its entity, as the manifest writes it.
    pub fn name(self) -> &'static str {
        match self {
            Self::ClientDisplayName => "display_name",
            Self::ClientDefaultCurrency => "default_currency",
            Self::JobTitle => "title",
            Self::JobStatus | Self::InvoiceStatus => "status",
            Self::JobCurrency | Self::InvoiceCurrency | Self::PaymentCurrency => "currency",
            Self::JobQuantity => "quantity",
            Self::JobAmountMinor | Self::PaymentAmountMinor => "amount_minor",
            Self::InvoiceTotalMinor => "total_minor",
            Self::InvoiceBaseTotalMinor => "base_total_minor",
            Self::PaymentFeeKind => "fee_kind",
        }
    }

    pub fn parse(entity: ProbeEntity, name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|field| field.entity() == entity && field.name() == name)
    }
}

/// Asks for one value of the record with this code.
/// Serialized as `{"entity":"job","code":"JB-000001","field":"quantity"}`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "ProbeText", into = "ProbeText")]
pub struct KnownValueProbe {
    pub field: ProbeField,
    pub code: HumanCode,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct ProbeText {
    entity: ProbeEntity,
    code: HumanCode,
    field: String,
}

impl TryFrom<ProbeText> for KnownValueProbe {
    type Error = DomainError;

    fn try_from(text: ProbeText) -> Result<Self, DomainError> {
        let field = ProbeField::parse(text.entity, &text.field).ok_or(DomainError::InvalidValue)?;
        Ok(Self {
            field,
            code: text.code,
        })
    }
}

impl From<KnownValueProbe> for ProbeText {
    fn from(probe: KnownValueProbe) -> Self {
        Self {
            entity: probe.field.entity(),
            code: probe.code,
            field: probe.field.name().to_owned(),
        }
    }
}
