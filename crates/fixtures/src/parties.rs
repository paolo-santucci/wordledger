//! Clients and their jobs.

use wl_domain::{
    ClientRow, CurrencyTable, DomainError, HumanCode, IssuerRow, JobRow, Money, Quantity, extend,
};

use crate::rng::{SplitMix64, Stamps};
use crate::sizes::{Plan, Planted};

pub const UNKNOWN_STATUS: &str = "LEGACY_STATUS_7";
pub const UNKNOWN_CURRENCY: &str = "ZZQ";

/// The demo issuer: invented data, under a reserved example domain.
pub fn issuer() -> IssuerRow {
    IssuerRow {
        legal_name: "Synthetic Translations Studio".to_owned(),
        address: "Via degli Esempi 1, 00100 Roma".to_owned(),
        country: Some("IT".to_owned()),
        vat_id: None,
        tax_code: None,
        email: Some("billing@example.invalid".to_owned()),
        phone: None,
        payment_details: Some("Synthetic payment details".to_owned()),
    }
}

/// The first clients take one of each, so every currency is always present and
/// KWD belongs to exactly one client.
const FIRST_CURRENCIES: [&str; 6] = ["EUR", "USD", "GBP", "CHF", "JPY", "KWD"];
/// Per mille.
const CURRENCY_WEIGHTS: [(&str, u64); 5] = [
    ("EUR", 700),
    ("USD", 150),
    ("GBP", 80),
    ("CHF", 50),
    ("JPY", 20),
];
const CLIENT_NAMES: [&str; 6] = [
    "Società Agricola Città Alta",
    "Müller & Söhne GmbH",
    "Παπαδόπουλος ΑΕ",
    "株式会社東京翻訳",
    "Studio Rossi e Figlì",
    "Jäger Übersetzungen",
];
const JOB_TITLES: [&str; 5] = [
    "Traduzione giurata dell'atto di proprietà",
    "Prüfung der Verträge",
    "Μετάφραση εγχειριδίου",
    "技術文書の翻訳",
    "Perizia sull'attività",
];
const JOB_STATUS_WEIGHTS: [(&str, u64); 3] = [("open", 400), ("delivered", 550), ("cancelled", 50)];
const MAX_QUANTITY_TENTHS: u64 = 400;
const MAX_UNIT_PRICE_MINOR: u64 = 50_000;

pub fn clients(plan: &Plan, seed: u64, stamps: &mut Stamps) -> Result<Vec<ClientRow>, DomainError> {
    let mut rng = SplitMix64::stream(seed, "client");
    (0..plan.clients)
        .map(|index| {
            let currency = match FIRST_CURRENCIES.get(index) {
                Some(currency) => currency,
                None => rng.weighted(&CURRENCY_WEIGHTS),
            };
            let name = CLIENT_NAMES[index % CLIENT_NAMES.len()];
            let (id, created_at) = stamps.next()?;
            Ok(ClientRow {
                id,
                code: HumanCode::new("CL", index as u64 + 1)?,
                display_name: format!("{name} {}", index + 1),
                default_currency: currency.to_owned(),
                created_at,
            })
        })
        .collect()
}

/// Job `i` belongs to client `i` while there are clients left, so that every
/// client has one; the rest are drawn.
pub fn jobs(
    plan: &Plan,
    seed: u64,
    clients: &[ClientRow],
    stamps: &mut Stamps,
) -> Result<Vec<JobRow>, DomainError> {
    let mut rng = SplitMix64::stream(seed, "job");
    (0..plan.jobs)
        .map(|index| {
            let owner = if index < clients.len() {
                index
            } else {
                rng.index(clients.len())
            };
            let client = &clients[owner];
            let currency = CurrencyTable::builtin().get(&client.default_currency)?;
            let quantity = quantity(rng.up_to(MAX_QUANTITY_TENTHS))?;
            let unit_price_minor = rng.up_to(MAX_UNIT_PRICE_MINOR);
            let price = Money::from_minor(currency, unit_price_minor);
            let (id, created_at) = stamps.next()?;
            let mut job = JobRow {
                id,
                code: HumanCode::new("JB", index as u64 + 1)?,
                client_id: client.id,
                title: rng.pick(&JOB_TITLES).to_owned(),
                status: rng.weighted(&JOB_STATUS_WEIGHTS).to_owned(),
                currency: client.default_currency.clone(),
                quantity,
                unit_price_minor,
                amount_minor: extend(price, quantity)?.minor(),
                created_at,
            };
            match plan.planted_job(index) {
                Some(Planted::JobStatus) => job.status = UNKNOWN_STATUS.to_owned(),
                Some(Planted::JobCurrency) => job.currency = UNKNOWN_CURRENCY.to_owned(),
                None => {}
            }
            Ok(job)
        })
        .collect()
}

fn quantity(tenths: i64) -> Result<Quantity, DomainError> {
    let (whole, tenth) = (tenths / 10, tenths % 10);
    if tenth == 0 {
        Quantity::parse(&whole.to_string())
    } else {
        Quantity::parse(&format!("{whole}.{tenth}"))
    }
}
