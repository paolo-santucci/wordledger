//! The targets of each import scenario and the typing of one row. A cell is
//! parsed with the scenario's number locale and date order and with nothing
//! else: a value that does not match exactly is `IMPORT_AMBIGUOUS_VALUE`. The
//! problem of a row names the column and the code, never the value.

use std::collections::HashMap;

use wl_backend_api::{
    Amount, BackendError, ChannelInput, DateOrder, ErrorCode, ImportScenario, MappingProblem,
    NewClient, NumberLocale, Result, RowProblem,
};
use wl_domain::locale_parse::{self, DateOrder as DomainOrder, NumberLocale as DomainLocale};
use wl_domain::{CivilDate, PartyKind};

use super::{ContactDraft, JobDraft};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Text,
    Decimal,
    Days,
    Date,
}

struct Target {
    code: &'static str,
    kind: Kind,
    required: bool,
}

const fn optional(code: &'static str) -> Target {
    Target {
        code,
        kind: Kind::Text,
        required: false,
    }
}

const fn required(code: &'static str) -> Target {
    Target {
        code,
        kind: Kind::Text,
        required: true,
    }
}

const CLIENT_TARGETS: &[Target] = &[
    required("name"),
    optional("company"),
    optional("salutation"),
    optional("address"),
    optional("country"),
    optional("website"),
    optional("vat_id"),
    optional("tax_code"),
    optional("notes"),
    optional("email"),
    optional("phone"),
    optional("currency"),
    Target {
        code: "invoice_threshold",
        kind: Kind::Decimal,
        required: false,
    },
    Target {
        code: "payment_terms_days",
        kind: Kind::Days,
        required: false,
    },
];

const CONTACT_TARGETS: &[Target] = &[
    required("client_name"),
    required("name"),
    optional("salutation"),
    optional("role"),
    optional("notes"),
    optional("email"),
    optional("phone"),
];

const JOB_TARGETS: &[Target] = &[
    required("client_name"),
    required("name"),
    optional("client_reference"),
    optional("po_number"),
    optional("currency"),
    Target {
        code: "deadline",
        kind: Kind::Date,
        required: false,
    },
    optional("work_notes"),
    optional("instructions"),
];

fn targets(scenario: ImportScenario) -> &'static [Target] {
    match scenario {
        ImportScenario::Clients => CLIENT_TARGETS,
        ImportScenario::Contacts => CONTACT_TARGETS,
        ImportScenario::Jobs => JOB_TARGETS,
    }
}

/// What one row creates.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Draft {
    Client(Box<NewClient>),
    Contact(ContactDraft),
    Job(JobDraft),
}

enum Value {
    Text(String),
    Decimal(String),
    Days(u16),
    Date(CivilDate),
}

/// One mapped column: where it is in the file and what it fills.
struct Mapped {
    index: usize,
    header: String,
    target: &'static Target,
}

/// The mapping resolved against the header row of a file.
pub(super) struct RowParser {
    scenario: ImportScenario,
    mapped: Vec<Mapped>,
    numbers: DomainLocale,
    order: DomainOrder,
}

fn domain_order(order: DateOrder) -> DomainOrder {
    match order {
        DateOrder::Dmy => DomainOrder::Dmy,
        DateOrder::Mdy => DomainOrder::Mdy,
        DateOrder::Ymd => DomainOrder::Ymd,
    }
}

impl RowParser {
    /// Refuses a column the file lacks, a target the scenario lacks and a
    /// mapping without every required target.
    pub(super) fn resolve(
        scenario: ImportScenario,
        mapping: &[wl_backend_api::FieldMapping],
        headers: &[String],
        numbers: NumberLocale,
        order: DateOrder,
    ) -> Result<Self> {
        let numbers = DomainLocale::new(numbers.decimal, numbers.group)
            .map_err(|_| BackendError::InvalidValue)?;
        let known = targets(scenario);
        let mut mapped = Vec::with_capacity(mapping.len());
        for field in mapping {
            let index = headers
                .iter()
                .position(|header| *header == field.column)
                .ok_or(BackendError::ImportMappingInvalid(
                    MappingProblem::UnknownColumn,
                ))?;
            mapped.push((index, &field.column, &field.target));
        }
        let mut resolved = Vec::with_capacity(mapped.len());
        for (index, column, code) in mapped {
            let target = known.iter().find(|target| target.code == code).ok_or(
                BackendError::ImportMappingInvalid(MappingProblem::UnknownTarget),
            )?;
            resolved.push(Mapped {
                index,
                header: column.clone(),
                target,
            });
        }
        let lacks_required = known.iter().filter(|target| target.required).any(|target| {
            resolved
                .iter()
                .all(|mapped| mapped.target.code != target.code)
        });
        if lacks_required {
            return Err(BackendError::Validation(wl_backend_api::FieldError {
                field: wl_backend_api::FieldId::ImportMapping,
                reason: wl_backend_api::FieldReason::Required,
            }));
        }
        Ok(Self {
            scenario,
            mapped: resolved,
            numbers,
            order: domain_order(order),
        })
    }

    /// Types one row; `number` is 1-based. The first problem found is the one
    /// reported.
    pub(super) fn row(
        &self,
        number: u64,
        cells: &[String],
    ) -> std::result::Result<Draft, RowProblem> {
        let mut values: HashMap<&'static str, Value> = HashMap::new();
        for mapped in &self.mapped {
            let cell = cells.get(mapped.index).map_or("", String::as_str);
            let problem = |code: ErrorCode| RowProblem {
                row: number,
                column: mapped.header.clone(),
                code,
            };
            if cell.is_empty() {
                if mapped.target.required {
                    return Err(problem(ErrorCode::of(BackendError::InvalidValue)));
                }
                continue;
            }
            let value = self.typed(mapped.target.kind, cell).map_err(problem)?;
            values.insert(mapped.target.code, value);
        }
        self.draft(number, values)
    }

    fn typed(&self, kind: Kind, cell: &str) -> std::result::Result<Value, ErrorCode> {
        let ambiguous = |_| ErrorCode::import_ambiguous_value();
        match kind {
            Kind::Text => Ok(Value::Text(cell.to_owned())),
            Kind::Decimal => locale_parse::parse_decimal(cell, self.numbers)
                .map(|decimal| Value::Decimal(decimal.to_canonical_string()))
                .map_err(ambiguous),
            Kind::Days => {
                let decimal = locale_parse::parse_decimal(cell, self.numbers).map_err(ambiguous)?;
                let canonical = decimal.to_canonical_string();
                if canonical.contains('.') {
                    return Err(ErrorCode::import_ambiguous_value());
                }
                match canonical.parse::<u16>() {
                    Ok(days) if days <= MAX_PAYMENT_DAYS => Ok(Value::Days(days)),
                    _ => Err(ErrorCode::of(BackendError::InvalidValue)),
                }
            }
            Kind::Date => locale_parse::parse_date(cell, self.order)
                .map(Value::Date)
                .map_err(ambiguous),
        }
    }

    fn draft(
        &self,
        number: u64,
        mut values: HashMap<&'static str, Value>,
    ) -> std::result::Result<Draft, RowProblem> {
        // Required targets were checked non-empty above.
        let required = |value: Option<String>, code: &str| {
            value.ok_or_else(|| RowProblem {
                row: number,
                column: self.header_of(code),
                code: ErrorCode::of(BackendError::InvalidValue),
            })
        };
        match self.scenario {
            ImportScenario::Clients => {
                let name = required(take_text(&mut values, "name"), "name")?;
                let currency = take_text(&mut values, "currency");
                let company = take_text(&mut values, "company");
                let salutation = take_text(&mut values, "salutation");
                let address = take_text(&mut values, "address");
                let country = take_text(&mut values, "country");
                let website = take_text(&mut values, "website");
                let vat_id = take_text(&mut values, "vat_id");
                let tax_code = take_text(&mut values, "tax_code");
                let notes = take_text(&mut values, "notes");
                let email = take_text(&mut values, "email").map(channel);
                let phone = take_text(&mut values, "phone").map(channel);
                let threshold = match values.remove("invoice_threshold") {
                    Some(Value::Decimal(amount)) => Some(amount),
                    _ => None,
                };
                let invoice_threshold = match (threshold, &currency) {
                    (Some(amount), Some(currency)) => Some(Amount {
                        currency: currency.clone(),
                        amount,
                    }),
                    (Some(_), None) => {
                        return Err(RowProblem {
                            row: number,
                            column: self.header_of("invoice_threshold"),
                            code: ErrorCode::of(BackendError::InvalidValue),
                        });
                    }
                    (None, _) => None,
                };
                let payment_terms_days = match values.remove("payment_terms_days") {
                    Some(Value::Days(days)) => Some(days),
                    _ => None,
                };
                Ok(Draft::Client(Box::new(NewClient {
                    kind: PartyKind::Client,
                    name,
                    company,
                    salutation,
                    address,
                    country,
                    website,
                    application_info: None,
                    vat_id,
                    tax_code,
                    categories: Vec::new(),
                    notes,
                    locale: None,
                    emails: email.into_iter().collect(),
                    phones: phone.into_iter().collect(),
                    currency,
                    minimum_fee: None,
                    invoice_threshold,
                    invoice_period: None,
                    payment_terms_days,
                })))
            }
            ImportScenario::Contacts => Ok(Draft::Contact(ContactDraft {
                client_name: required(take_text(&mut values, "client_name"), "client_name")?,
                name: required(take_text(&mut values, "name"), "name")?,
                salutation: take_text(&mut values, "salutation"),
                role: take_text(&mut values, "role"),
                notes: take_text(&mut values, "notes"),
                email: take_text(&mut values, "email").map(channel),
                phone: take_text(&mut values, "phone").map(channel),
            })),
            ImportScenario::Jobs => {
                let client_name = required(take_text(&mut values, "client_name"), "client_name")?;
                let name = required(take_text(&mut values, "name"), "name")?;
                let client_reference = take_text(&mut values, "client_reference");
                let po_number = take_text(&mut values, "po_number");
                let currency = take_text(&mut values, "currency");
                let work_notes = take_text(&mut values, "work_notes");
                let instructions = take_text(&mut values, "instructions");
                let deadline = match values.remove("deadline") {
                    Some(Value::Date(date)) => Some(date),
                    _ => None,
                };
                Ok(Draft::Job(JobDraft {
                    client_name,
                    name,
                    client_reference,
                    po_number,
                    currency,
                    deadline,
                    work_notes,
                    instructions,
                }))
            }
        }
    }

    fn header_of(&self, code: &str) -> String {
        self.mapped
            .iter()
            .find(|mapped| mapped.target.code == code)
            .map(|mapped| mapped.header.clone())
            .unwrap_or_default()
    }
}

/// The 365-day limit of the client's payment terms.
const MAX_PAYMENT_DAYS: u16 = 365;

fn channel(value: String) -> ChannelInput {
    ChannelInput {
        value,
        label: None,
        primary: true,
    }
}

fn take_text(values: &mut HashMap<&'static str, Value>, code: &str) -> Option<String> {
    match values.remove(code) {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    }
}
