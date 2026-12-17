//! Input schemas of the MCP tools: one exhaustive match over the registry.
//!
//! Every tool schema is an object with `additionalProperties: false`. Its
//! properties are the registry's `mcp_fields` of the operation, plus the
//! envelope the registry implies (`id`, `expected_revision`,
//! `idempotency_key`, `limit` and `cursor`), plus the typed inputs of a read.
//! Adding an operation to the registry fails this match until it is placed.

use serde_json::{Map, Value, json};
use wl_backend_api::{FieldId, OperationId, RevisionRule};

pub type JsonObject = Map<String, Value>;

/// Largest page an MCP list returns (AD-24).
pub const MCP_MAX_PAGE_SIZE: u16 = 100;
/// Page size of a list call that names none.
pub const MCP_DEFAULT_PAGE_SIZE: u16 = 50;
/// Longest opaque cursor, in characters.
pub const MAX_CURSOR_CHARS: usize = 512;
/// Longest idempotency key, in characters.
pub const MAX_KEY_CHARS: usize = 128;
/// Revisions stay below 2^53 so that JSON clients read them exactly.
pub const MAX_REVISION: u64 = 1 << 53;

/// What a tool is, as advertised: its text and its input schema.
pub struct Definition {
    pub description: &'static str,
    pub input: JsonObject,
    /// The tool names an existing record with `id`. (Read by the catalogue tests.)
    #[cfg(test)]
    pub id: bool,
    /// The tool is a list and takes `limit` and `cursor`. (Read by the catalogue tests.)
    #[cfg(test)]
    pub paged: bool,
    /// Typed inputs that are neither registry fields nor envelope. (Read by the catalogue tests.)
    #[cfg(test)]
    pub inputs: Vec<&'static str>,
    /// The tool creates when it names no record and changes one when it does.
    /// (Read by the catalogue tests.)
    #[cfg(test)]
    pub upsert: bool,
}

/// Why the arguments of a call do not fit the schema of its tool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArgumentProblem {
    Unknown,
    Missing,
}

/// The request property that carries a registry field. Most are the part of
/// the field code after the dot.
pub fn property_names(op: OperationId, field: FieldId) -> Vec<&'static str> {
    match (op, field) {
        (OperationId::InvoiceUpdateDraft, FieldId::InvoiceJobs) => vec!["add_jobs", "remove_jobs"],
        // The lines of a credit note are part of its `scope`.
        (_, FieldId::CreditNoteLines) => Vec::new(),
        _ => vec![
            field
                .code()
                .split_once('.')
                .map_or(field.code(), |(_, name)| name),
        ],
    }
}

/// Refuses an argument the schema does not name, and a required one that is
/// absent. Unknown arguments are reported first.
pub fn check_arguments(op: OperationId, arguments: &JsonObject) -> Result<(), ArgumentProblem> {
    let Some(definition) = definition(op) else {
        return Err(ArgumentProblem::Unknown);
    };
    let properties = definition
        .input
        .get("properties")
        .and_then(Value::as_object);
    let known = |name: &String| properties.is_some_and(|known| known.contains_key(name));
    if !arguments.keys().all(known) {
        return Err(ArgumentProblem::Unknown);
    }
    let required = definition.input.get("required").and_then(Value::as_array);
    let present = |name: &Value| {
        name.as_str()
            .is_some_and(|name| arguments.contains_key(name))
    };
    if required.is_some_and(|names| !names.iter().all(present)) {
        return Err(ArgumentProblem::Missing);
    }
    Ok(())
}

struct Shape {
    description: &'static str,
    id: bool,
    /// `id` and `expected_revision` go together and may both be absent.
    upsert: bool,
    paged: bool,
    inputs: Vec<(&'static str, Value)>,
    required: Vec<&'static str>,
}

fn shape(description: &'static str) -> Shape {
    Shape {
        description,
        id: false,
        upsert: false,
        paged: false,
        inputs: Vec::new(),
        required: Vec::new(),
    }
}

impl Shape {
    fn id(mut self) -> Self {
        self.id = true;
        self
    }

    /// A save: it creates, or changes the record `id` names at
    /// `expected_revision`. Neither is required, and the backend refuses one
    /// without the other.
    fn upsert(mut self) -> Self {
        self.id = true;
        self.upsert = true;
        self
    }

    fn paged(mut self) -> Self {
        self.paged = true;
        self
    }

    fn input(mut self, name: &'static str, schema: Value) -> Self {
        self.inputs.push((name, schema));
        self
    }

    fn require(mut self, names: &[&'static str]) -> Self {
        self.required.extend_from_slice(names);
        self
    }

    fn build(self, op: OperationId) -> Definition {
        let spec = op.spec();
        let mut properties = JsonObject::new();
        let mut required: Vec<&'static str> = Vec::new();
        if self.id {
            properties.insert("id".into(), id_schema());
            if !self.upsert {
                required.push("id");
            }
        }
        if spec.revision == RevisionRule::Expected {
            properties.insert("expected_revision".into(), revision_schema());
            if !self.upsert {
                required.push("expected_revision");
            }
        }
        if spec.keyed {
            properties.insert("idempotency_key".into(), key_schema());
            required.push("idempotency_key");
        }
        if self.paged {
            properties.insert("limit".into(), limit_schema());
            properties.insert("cursor".into(), cursor_schema());
        }
        for field in spec.mcp_fields {
            for name in property_names(op, *field) {
                properties.insert(
                    name.into(),
                    nullable(field_schema(name), &self.required, name),
                );
            }
        }
        let mut names = Vec::new();
        for (name, schema) in self.inputs {
            names.push(name);
            properties.insert(name.into(), nullable(schema, &self.required, name));
        }
        required.extend(self.required);

        let mut input = JsonObject::new();
        input.insert("type".into(), "object".into());
        input.insert("properties".into(), Value::Object(properties));
        if !required.is_empty() {
            input.insert("required".into(), json!(required));
        }
        input.insert("additionalProperties".into(), false.into());
        Definition {
            description: self.description,
            input,
            #[cfg(test)]
            id: self.id,
            #[cfg(test)]
            paged: self.paged,
            #[cfg(test)]
            inputs: names,
            #[cfg(test)]
            upsert: self.upsert,
        }
    }
}

/// An optional scalar may be sent as `null`: for an update that clears it.
fn nullable(mut schema: Value, required: &[&str], name: &str) -> Value {
    if required.contains(&name) {
        return schema;
    }
    if let Some(Value::String(kind)) = schema.get("type").cloned()
        && kind != "array"
    {
        schema["type"] = json!([kind, "null"]);
        if let Some(Value::Array(values)) = schema.get_mut("enum") {
            values.push(Value::Null);
        }
    }
    schema
}

fn id_schema() -> Value {
    json!({
        "type": "string",
        "pattern": "^[0-9a-f]{32}$",
        "description": "Record identifier, as returned by the list and get tools."
    })
}

fn reference(description: &str) -> Value {
    json!({ "type": "string", "pattern": "^[0-9a-f]{32}$", "description": description })
}

fn revision_schema() -> Value {
    json!({
        "type": "integer",
        "minimum": 0,
        "maximum": MAX_REVISION,
        "description": "Revision of the record as last read; the write fails with REVISION_CONFLICT if it changed."
    })
}

fn key_schema() -> Value {
    json!({
        "type": "string",
        "minLength": 1,
        "maxLength": MAX_KEY_CHARS,
        "pattern": "^[A-Za-z0-9_-]+$",
        "description": "Caller-chosen key: repeating a call with the same key and request returns the first result."
    })
}

fn limit_schema() -> Value {
    json!({
        "type": "integer",
        "minimum": 1,
        "maximum": MCP_MAX_PAGE_SIZE,
        "default": MCP_DEFAULT_PAGE_SIZE,
        "description": "Rows per page."
    })
}

fn cursor_schema() -> Value {
    json!({
        "type": "string",
        "maxLength": MAX_CURSOR_CHARS,
        "description": "Opaque cursor returned as next by the previous page."
    })
}

fn text(description: &str) -> Value {
    json!({ "type": "string", "description": description })
}

fn flag(description: &str) -> Value {
    json!({ "type": "boolean", "description": description })
}

fn date(description: &str) -> Value {
    json!({ "type": "string", "format": "date", "description": description })
}

fn date_time(description: &str) -> Value {
    json!({
        "type": "string",
        "description": format!("{description} Local date and time as YYYY-MM-DDTHH:MM.")
    })
}

fn list_of(item: Value, description: &str) -> Value {
    json!({ "type": "array", "items": item, "description": description })
}

fn object(description: &str) -> Value {
    json!({ "type": "object", "description": description })
}

fn archived() -> Value {
    json!({
        "type": "string",
        "enum": ["active", "archived", "all"],
        "default": "active",
        "description": "Which records to list."
    })
}

fn search() -> Value {
    json!({
        "type": "string",
        "maxLength": 100,
        "description": "Case-insensitive substring to look for."
    })
}

fn channel() -> Value {
    json!({
        "type": "object",
        "properties": {
            "value": { "type": "string" },
            "label": { "type": ["string", "null"] },
            "primary": { "type": "boolean" }
        },
        "required": ["value", "primary"],
        "additionalProperties": false
    })
}

/// The schema of a registry field, by its property name. A name that is not
/// listed gets an empty schema, which the catalogue test refuses.
fn field_schema(name: &str) -> Value {
    match name {
        "kind" => text("Kind of record."),
        "name" => text("Name."),
        "company" => text("Company name."),
        "salutation" => text("Salutation."),
        "address" => text("Postal address."),
        "country" => text("ISO 3166-1 alpha-2 country code."),
        "website" => text("Web site."),
        "application_info" => text("Application information."),
        "vat_id" => text("VAT identification number."),
        "tax_code" => text("Tax code."),
        "categories" => list_of(json!({ "type": "string" }), "Free-text categories."),
        "notes" => text("Free-text notes."),
        "locale" => json!({
            "type": "string",
            "enum": ["it", "en"],
            "description": "Language of documents and messages."
        }),
        "emails" => list_of(channel(), "Email addresses."),
        "phones" => list_of(channel(), "Telephone numbers."),
        "pm_contact" => reference("Contact that acts as project manager."),
        "client" => reference("Client."),
        "contact" => reference("Contact of the client."),
        "role" => text("Role of the contact."),
        "occurred_on" => date("Day the entry took place, YYYY-MM-DD."),
        "text" => text("Text of the entry."),
        "due_on" => date("Due day, YYYY-MM-DD."),
        "done" => flag("Whether the follow-up is done."),
        "description" => text("Description."),
        "start_at" => date_time("Start."),
        "deadline_at" => date_time("Deadline."),
        "assigned_at" => date_time("Assignment."),
        "completed_at" => date_time("Completion."),
        "special_statuses" => list_of(reference("Special status."), "Special statuses."),
        "project" => reference("Project the job belongs to."),
        "client_reference" => text("Reference used by the client."),
        "po_number" => text("Purchase order number."),
        "service_group" => reference("Service group."),
        "service" => reference("Service."),
        "currency" => text("ISO 4217 currency code."),
        "pricing" => object("How the item is priced: mode, unit, quantity, conversion and rate."),
        "work_notes" => text("Notes about the work."),
        "instructions" => text("Instructions from the client."),
        "membership" => json!({
            "oneOf": [
                { "type": "string", "enum": ["independent"] },
                { "type": "object", "description": "{\"project\": <project id>}" }
            ],
            "description": "Project the job moves to, or independent."
        }),
        "title" => text("Title."),
        "status" => text("Status."),
        "requested_on" => date("Day the quote was requested, YYYY-MM-DD."),
        "answered_on" => date("Day the quote was answered, YYYY-MM-DD."),
        "items" => list_of(object("Quote item."), "Quote items."),
        "target" => json!({
            "oneOf": [
                { "type": "string", "enum": ["independent"] },
                { "type": "object", "description": "{\"project\": {\"name\": <text or null>}}" }
            ],
            "description": "What the accepted quote becomes."
        }),
        "jobs" => list_of(reference("Job."), "Jobs to invoice."),
        "add_jobs" => list_of(reference("Job."), "Jobs to add to the draft."),
        "remove_jobs" => list_of(reference("Job."), "Jobs to remove from the draft."),
        "components" => list_of(object("Invoice component."), "Extra invoice components."),
        "invoice" => reference("Invoice."),
        "scope" => json!({
            "oneOf": [
                { "type": "string", "enum": ["remainder"] },
                { "type": "object", "description": "{\"lines\": [{\"invoice_line\": <id>, \"amount\": <text>}]}" }
            ],
            "description": "What the credit note credits."
        }),
        "payload" => object("Request of the proposed operation, as that operation takes it."),
        "subject" => object(
            "Record the reminder is about: {\"kind\": <kind of record>, \"id\": <record id>}.",
        ),
        "due_at" => text("Moment the reminder is due, RFC 3339 in UTC."),
        "job" => reference("Job the time is booked on."),
        "parent" => reference("Article the new article sits under; absent is the top of the tree."),
        "body" => {
            json!({ "type": "string", "maxLength": 1048576, "description": "Markdown text of the article, at most 1 MiB." })
        }
        "note" => {
            json!({ "type": "string", "maxLength": 2000, "description": "Free-text note." })
        }
        _ => json!({}),
    }
}

/// The definition of a tool, or `None` when MCP is never offered the
/// operation. One arm per operation: a new registry row does not compile
/// until it is placed here.
pub fn definition(op: OperationId) -> Option<Definition> {
    let shape = match op {
        OperationId::SessionCheck => shape("Check that this interface may read the business data."),

        OperationId::ClientList => shape("List clients and prospects.")
            .paged()
            .input("kind", text("Only this kind of party."))
            .input("archived", archived())
            .input("search", search()),
        OperationId::ClientGet => shape("Read one client or prospect.").id(),
        OperationId::ContactList => shape("List the contacts of a client.")
            .paged()
            .input("client", reference("Client."))
            .input("archived", archived())
            .require(&["client"]),
        OperationId::ContactGet => shape("Read one contact.").id(),
        OperationId::HistoryList => shape("List the marketing history of a client.")
            .paged()
            .input("client", reference("Client."))
            .input("open_follow_ups_only", flag("Only follow-ups that are not done."))
            .require(&["client"]),
        OperationId::ClientCreate => shape("Create a client or prospect.").require(&["kind", "name"]),
        OperationId::ClientUpdate => shape("Change a client; null clears an optional field.").id(),
        OperationId::ClientConvertProspect => shape("Turn a prospect into a client.").id(),
        OperationId::ContactCreate => shape("Create a contact of a client.").require(&["client", "name"]),
        OperationId::ContactUpdate => shape("Change a contact; null clears an optional field.").id(),
        OperationId::HistoryCreate => shape("Add a marketing history entry.")
            .require(&["client", "kind", "occurred_on", "text"]),
        OperationId::HistoryUpdate => shape("Change a history entry; null clears an optional field.").id(),

        OperationId::ServiceGroupList => shape("List service groups.").paged().input("archived", archived()),
        OperationId::ServiceList => shape("List services.")
            .paged()
            .input("group", reference("Only services of this group."))
            .input("archived", archived())
            .input("search", search()),
        OperationId::ServiceGet => shape("Read one service.").id(),
        OperationId::UnitList => shape("List units.").paged().input("archived", archived()),
        OperationId::RatioList => shape("List unit ratios.").paged().input("archived", archived()),
        OperationId::PriceList => shape("List prices.")
            .paged()
            .input(
                "scope",
                json!({
                    "oneOf": [
                        { "type": "string", "enum": ["all", "general"] },
                        { "type": "object", "description": "{\"client\": <client id>}" }
                    ],
                    "default": "all",
                    "description": "Which prices to list."
                }),
            )
            .input("service", reference("Only prices of this service."))
            .input("archived", archived()),
        OperationId::PriceGet => shape("Read one price.").id(),
        OperationId::PriceResolve => shape("Find the price that applies to a client, service, unit and currency.")
            .input("client", reference("Client; absent looks up the general price."))
            .input("service", reference("Service."))
            .input("unit", reference("Unit."))
            .input("currency", text("ISO 4217 currency code."))
            .require(&["service", "unit", "currency"]),
        OperationId::PricePreviewItem => shape("Price an item without saving anything.")
            .input("client", reference("Client."))
            .input("currency", text("ISO 4217 currency code."))
            .input("service", reference("Service."))
            .input("pricing", object("How the item is priced: mode, unit, quantity, conversion and rate."))
            .require(&["client", "currency", "pricing"]),

        OperationId::WorkflowGet => shape("Read the workflow mode."),
        OperationId::SpecialStatusList => shape("List special statuses.").paged().input("archived", archived()),
        OperationId::ProjectList => shape("List projects.")
            .paged()
            .input("client", reference("Only projects of this client."))
            .input("status", text("Only projects in this status.")),
        OperationId::ProjectGet => shape("Read one project.").id(),
        OperationId::JobList => shape("List jobs.")
            .paged()
            .input("client", reference("Only jobs of this client."))
            .input(
                "membership",
                json!({
                    "oneOf": [
                        { "type": "string", "enum": ["independent"] },
                        { "type": "object", "description": "{\"project\": <project id>}" }
                    ],
                    "description": "Only jobs of this project, or independent jobs."
                }),
            )
            .input("status", text("Only jobs in this status.")),
        OperationId::JobGet => shape("Read one job.").id(),
        OperationId::QuoteList => shape("List quotes.")
            .paged()
            .input("client", reference("Only quotes of this client."))
            .input("status", text("Only quotes in this status.")),
        OperationId::QuoteGet => shape("Read one quote.").id(),
        OperationId::ProjectCreate => shape("Create a project.").require(&["client", "name"]),
        OperationId::ProjectUpdate => shape("Change a project; null clears an optional field.").id(),
        OperationId::ProjectComplete => shape("Mark a project completed.").id().require(&["completed_at"]),
        OperationId::ProjectReopen => shape("Reopen a completed project.").id(),
        OperationId::JobCreate => shape("Create a job.").require(&["client", "name", "pricing"]),
        OperationId::JobUpdate => shape("Change a job; null clears an optional field.").id(),
        OperationId::JobComplete => shape("Mark a job completed.").id().require(&["completed_at"]),
        OperationId::JobReopen => shape("Reopen a completed job.").id(),
        OperationId::JobReassign => shape("Move a job to a project or make it independent.")
            .id()
            .require(&["membership"]),
        OperationId::QuoteCreate => shape("Create a quote draft.").require(&["client", "title"]),
        OperationId::QuoteUpdate => shape("Change a quote; null clears an optional field.").id(),
        OperationId::QuoteClone => shape("Copy a quote into a new draft.").id(),
        OperationId::QuoteConvert => shape("Convert an accepted quote into a project or independent jobs.")
            .id()
            .require(&["target"]),

        OperationId::FinanceToday => shape("Read the business date used by the finance tools."),
        OperationId::InvoiceList => shape("List invoices.")
            .paged()
            .input("client", reference("Only invoices of this client."))
            .input("status", text("Only invoices in this status."))
            .input("overdue_only", flag("Only overdue invoices.")),
        OperationId::InvoiceGet => shape("Read one invoice.").id(),
        OperationId::InvoiceBillableJobs => shape("List the completed jobs that can still be invoiced.")
            .paged()
            .input("client", reference("Only jobs of this client."))
            .input("project", reference("Only jobs of this project."))
            .input("currency", text("ISO 4217 currency code."))
            .input("include_excluded", flag("Also list jobs excluded from invoicing.")),
        OperationId::InvoiceCalculate => shape("Calculate the totals of a draft or a proposed invoice. Saves nothing.")
            .input(
                "request",
                object("{\"draft\": <invoice id>} or {\"proposed\": {client, currency, jobs, components}}."),
            )
            .require(&["request"]),
        OperationId::CreditNoteList => shape("List credit notes.")
            .paged()
            .input("client", reference("Only credit notes of this client."))
            .input("status", text("Only credit notes in this status.")),
        OperationId::CreditNoteGet => shape("Read one credit note.").id(),
        OperationId::PaymentList => shape("List payments.")
            .paged()
            .input("client", reference("Only payments of this client.")),
        OperationId::PaymentGet => shape("Read one payment.").id(),
        OperationId::RefundList => shape("List refunds.")
            .paged()
            .input("client", reference("Only refunds of this client.")),
        OperationId::RefundGet => shape("Read one refund.").id(),
        OperationId::SettlementGet => shape("Read one settlement.").id(),
        OperationId::SettlementSimulate => shape("Show what a settlement would do. Saves nothing.")
            .input(
                "request",
                object("{\"allocate\": {...}}, {\"adjust\": {...}}, {\"reverse\": {...}} or {\"credit\": {...}}."),
            )
            .require(&["request"]),
        OperationId::AccountGet => shape("Read the account of a client.")
            .input("client", reference("Client."))
            .input("as_of", date("Day to read the account at, YYYY-MM-DD."))
            .require(&["client"]),
        OperationId::AccountActivity => shape("List the entries of the account of a client.")
            .paged()
            .input("client", reference("Client."))
            .input("as_of", date("Day to read the account at, YYYY-MM-DD."))
            .require(&["client"]),
        OperationId::FinanceSummary => shape("Summarise invoicing and cash over a period.")
            .input("from", date("First day, YYYY-MM-DD."))
            .input("to", date("Last day, YYYY-MM-DD."))
            .input("client", reference("Only this client."))
            .require(&["from", "to"]),
        OperationId::FinanceRealizedFx => shape("List the exchange differences realised over a period.")
            .paged()
            .input("from", date("First day, YYYY-MM-DD."))
            .input("to", date("Last day, YYYY-MM-DD."))
            .input("client", reference("Only this client."))
            .require(&["from", "to"]),
        OperationId::FinanceValuation => shape("Value the open balances in the base currency.")
            .input("as_of", date("Valuation day, YYYY-MM-DD."))
            .input("client", reference("Only this client."))
            .input("overrides", list_of(object("Rate override."), "Rates to use instead of the catalogue."))
            .require(&["as_of"]),
        OperationId::FxRateList => shape("List exchange rates.")
            .paged()
            .input("currency", text("Only this currency.")),
        OperationId::FxRateSuggest => shape("Suggest the exchange rate for a currency and day.")
            .input("currency", text("ISO 4217 currency code."))
            .input("on", date("Day, YYYY-MM-DD."))
            .require(&["currency", "on"]),
        OperationId::BatchInvoicePreview => shape("Preview a batch of invoices. Saves nothing.")
            .input("selection", object("Which jobs to invoice."))
            .input("components", list_of(object("Invoice component."), "Extra invoice components."))
            .require(&["selection"]),
        OperationId::BatchPaymentPreview => shape("Preview a batch of payments. Saves nothing.")
            .input("items", list_of(object("Payment of the batch."), "Payments to preview."))
            .require(&["items"]),
        OperationId::BatchGet => shape("Read the report of one batch.").id(),
        OperationId::InvoiceCreateDraft => shape("Create a draft invoice. It is issued by the owner in the app.")
            .require(&["client", "currency", "jobs"]),
        OperationId::InvoiceUpdateDraft => shape("Change a draft invoice; null clears an optional field.").id(),
        OperationId::CreditNoteCreateDraft => shape("Create a draft credit note. It is issued by the owner in the app.")
            .require(&["invoice", "scope"]),
        OperationId::CreditNoteUpdateDraft => shape("Change a draft credit note; null clears an optional field.").id(),

        OperationId::ProposalSimulate => shape("Show the plan of a proposed action. Saves nothing.")
            .input("kind", text("Operation code of the proposed action."))
            .input("payload", object("Request of the proposed operation."))
            .input("note", json!({ "type": "string", "maxLength": 2000, "description": "Note for the owner." }))
            .require(&["kind", "payload"]),
        OperationId::ProposalList => shape("List proposals.")
            .paged()
            .input("state", text("Only proposals in this state."))
            .input("source", text("Only proposals prepared through this interface.")),
        OperationId::ProposalGet => shape("Read one proposal.").id(),
        OperationId::ProposalCreate => shape(
            "Prepare an action for the owner to review. Nothing changes until the owner approves and executes it in the app.",
        )
        .require(&["kind", "payload"]),

        OperationId::SearchRecords => shape(
            "Search clients, projects, jobs, quotes, invoices, notes and articles by text. Words match the start of a word.",
        )
        .input("text", text("What to look for: 1 to 256 characters, at most 16 words."))
        .input(
            "kinds",
            list_of(
                json!({ "type": "string", "enum": ["client","project","job","quote","invoice","note","article"] }),
                "Only these kinds of record; absent searches all.",
            ),
        )
        .input("include_archived", flag("Also search archived records."))
        .input(
            "limit",
            json!({
                "type": "integer",
                "minimum": 1,
                "maximum": MCP_MAX_PAGE_SIZE,
                "default": MCP_DEFAULT_PAGE_SIZE,
                "description": "Most hits to return."
            }),
        )
        .require(&["text"]),
        OperationId::DashboardGet => shape(
            "Read the dashboard: open jobs, what is due this week, overdue invoices, outstanding and revenue per currency, and upcoming reminders.",
        ),
        OperationId::CalendarRange => shape(
            "List the dated items between two days, both included: at most 366 days.",
        )
        .input("from", date("First day, YYYY-MM-DD."))
        .input("to", date("Last day, YYYY-MM-DD."))
        .input(
            "kinds",
            list_of(
                json!({ "type": "string", "enum": ["job_deadline","job_assigned","quote_requested","invoice_due","follow_up","reminder"] }),
                "Only these kinds of entry; absent lists all.",
            ),
        )
        .input(
            "statuses",
            list_of(
                json!({ "type": "string", "enum": ["open", "overdue", "done"] }),
                "Only entries in these states; absent lists all.",
            ),
        )
        .require(&["from", "to"]),
        OperationId::ReminderList => shape("List reminders.")
            .paged()
            .input("due_before", text("Only reminders due before this moment, RFC 3339 in UTC."))
            .input(
                "state",
                json!({ "type": "string", "enum": ["pending", "dismissed"], "description": "Only reminders in this state." }),
            ),
        OperationId::ReminderSave => shape(
            "Create a reminder about a record, or change one: send id and expected_revision together to change it.",
        )
        .upsert()
        .require(&["subject", "due_at"]),
        OperationId::ReminderDismiss => shape("Dismiss a reminder.").id(),
        OperationId::TimerGet => shape("Read the running, paused or waiting timer, if there is one."),
        OperationId::TimerStart => shape("Start the timer on a job. Only one timer can be active.")
            .require(&["job"]),
        OperationId::TimerPause => shape("Pause the running timer; id is the timer's session.").id(),
        OperationId::TimerResume => shape("Resume the paused timer; id is the timer's session.").id(),
        OperationId::TimerStop => shape("Stop the timer and keep its time as an entry; id is the timer's session.").id(),
        OperationId::TimeEntryList => shape("List time entries.")
            .paged()
            .input("job", reference("Only entries of this job."))
            .input("applied", flag("Only entries already added to their job (true) or not yet (false).")),
        OperationId::KbList => shape("List the articles under one article, or at the top of the tree.")
            .paged()
            .input("parent", reference("Article whose children to list; absent lists the top of the tree.")),
        OperationId::KbGet => shape("Read one article: its Markdown and its parsed blocks.").id(),
        OperationId::KbSave => shape(
            "Create an article, or change one: send id and expected_revision together to change it. A change made to the file outside WordLegger is never overwritten: the save fails with KB_EXTERNAL_EDIT.",
        )
        .upsert()
        .require(&["title", "body"]),

                OperationId::DemoRead | OperationId::DemoIncrement | OperationId::ClientArchive |
        OperationId::ClientUnarchive | OperationId::ContactArchive | OperationId::ContactUnarchive |
        OperationId::ServiceGroupCreate | OperationId::ServiceGroupUpdate | OperationId::ServiceGroupArchive |
        OperationId::ServiceGroupUnarchive | OperationId::ServiceCreate | OperationId::ServiceUpdate |
        OperationId::ServiceArchive | OperationId::ServiceUnarchive | OperationId::UnitCreate |
        OperationId::UnitUpdate | OperationId::UnitArchive | OperationId::UnitUnarchive |
        OperationId::RatioCreate | OperationId::RatioUpdate | OperationId::RatioArchive |
        OperationId::PriceCreate | OperationId::PriceUpdate | OperationId::PriceArchive |
        OperationId::PriceUnarchive | OperationId::PriceCopyToClient | OperationId::WorkflowSet |
        OperationId::SpecialStatusDefine | OperationId::SpecialStatusUpdate | OperationId::SpecialStatusArchive |
        OperationId::ProjectCancel | OperationId::JobCancel | OperationId::QuoteDecide |
        OperationId::DocumentList | OperationId::DocumentGet | OperationId::DocumentPreview |
        OperationId::DocumentVerify | OperationId::IssuerGet | OperationId::TemplateList |
        OperationId::TemplateGet | OperationId::TemplateResolve | OperationId::TemplateVariables |
        OperationId::DocumentExportPdf | OperationId::DocumentExportBundle | OperationId::DocumentRegenerate |
        OperationId::DocumentGenerate | OperationId::DocumentCaptureFacts | OperationId::DocumentOpen |
        OperationId::DocumentPrint | OperationId::FileOpen | OperationId::ValidatorStatus |
        OperationId::TemplateHighlight | OperationId::TemplateCheck | OperationId::TemplateDraftFileGet |
        OperationId::FilesList | OperationId::FileGet | OperationId::FoldersGet |
        OperationId::FolderTemplateList | OperationId::FileIncidentList | OperationId::DocumentSaveAs |
        OperationId::TemplateExport | OperationId::TemplateDerive | OperationId::TemplateCustomize |
        OperationId::TemplateDraftFilePut | OperationId::TemplateCheckout | OperationId::TemplateReload |
        OperationId::TemplatePromote | OperationId::TemplateDiscardDraft | OperationId::TemplateImport |
        OperationId::LegacyCatalogue | OperationId::LegacyMap | OperationId::TemplateSetDefault |
        OperationId::IssuerSave | OperationId::ValidatorSet | OperationId::BusinessRootSet |
        OperationId::FolderTemplateSave | OperationId::FoldersEnsure | OperationId::FolderAdopt |
        OperationId::FilesAssociate | OperationId::FilesRescan | OperationId::FilesReconcile |
        OperationId::FileRemoveReference | OperationId::FileSetBackupInclusion | OperationId::FileRestoreWorkingCopy |
        OperationId::FileDelete | OperationId::RelocationCleanup | OperationId::RelocationRun |
        OperationId::FoldersBulkRename | OperationId::FilesRecover | OperationId::FilesSweepOrphans |
        OperationId::NumberingList | OperationId::FinanceExport | OperationId::InvoiceDiscardDraft |
        OperationId::InvoiceCorrect | OperationId::CreditNoteDiscardDraft | OperationId::BatchInvoiceCommit |
        OperationId::InvoiceIssue | OperationId::InvoiceVoid | OperationId::CreditNoteVoid |
        OperationId::CreditNoteIssue | OperationId::PaymentRecord | OperationId::RefundRecord |
        OperationId::PaymentAllocate | OperationId::RefundAllocate | OperationId::PaymentReverse |
        OperationId::RefundReverse | OperationId::AdjustmentRecord | OperationId::SettlementReverse |
        OperationId::FxRateAdd | OperationId::FxRateSupersede | OperationId::BatchPaymentCommit |
        OperationId::NumberingDefine | OperationId::NumberingUpdate | OperationId::NumberingArchive |
        OperationId::NumberingSetNext | OperationId::SettingsSetBaseCurrency | OperationId::SettingsGetBaseCurrency |
        OperationId::FinanceSaveExport | OperationId::ProposalApprove | OperationId::ProposalReject |
        OperationId::ProposalExecute | OperationId::ViewList | OperationId::ViewSave |
        OperationId::ViewRename | OperationId::ViewDelete | OperationId::SearchRebuild |
        OperationId::TimerRecover | OperationId::TimeEntryCorrect | OperationId::TimeEntryApply |
        OperationId::KbDelete | OperationId::KbResolveConflict | OperationId::KbAttach |
        OperationId::ExportRecords | OperationId::ImportDryRun | OperationId::ImportRun |
        OperationId::ImportGet | OperationId::MigrationInventory | OperationId::MigrationDryRun |
        OperationId::MigrationReport | OperationId::MigrationStage | OperationId::MigrationSignoff |
        OperationId::MigrationAbandon => return None,
    };
    Some(shape.build(op))
}

#[cfg(test)]
mod tests {
    use serde_json::Value;
    use wl_backend_api::{CapabilityClass, FieldId, OperationId, RevisionRule};

    use super::*;

    const MAX_REVISION: u64 = 1 << 53;

    fn properties(schema: &serde_json::Map<String, Value>) -> Vec<String> {
        let mut names: Vec<String> = schema["properties"]
            .as_object()
            .expect("properties object")
            .keys()
            .cloned()
            .collect();
        names.sort();
        names
    }

    fn mcp_operations() -> impl Iterator<Item = OperationId> {
        OperationId::ALL
            .iter()
            .copied()
            .filter(|op| op.spec().mcp != wl_backend_api::Exposure::Hidden)
    }

    #[test]
    fn fr_mcp_01_schema_properties_are_the_registry_fields_plus_the_envelope() {
        for op in mcp_operations() {
            let spec = op.spec();
            let definition =
                definition(op).unwrap_or_else(|| panic!("{} has no schema", spec.code));
            let schema = &definition.input;

            let mut expected: Vec<String> = spec
                .mcp_fields
                .iter()
                .flat_map(|field| property_names(op, *field))
                .map(|name| (*name).to_owned())
                .collect();
            expected.extend(definition.inputs.iter().map(|name| (*name).to_owned()));
            if definition.id {
                expected.push("id".into());
            }
            if spec.revision == RevisionRule::Expected {
                expected.push("expected_revision".into());
            }
            if spec.keyed {
                expected.push("idempotency_key".into());
            }
            if definition.paged {
                expected.push("limit".into());
                expected.push("cursor".into());
            }
            expected.sort();

            assert_eq!(properties(schema), expected, "{}", spec.code);
            assert_eq!(schema["type"], "object", "{}", spec.code);
            assert_eq!(schema["additionalProperties"], false, "{}", spec.code);
        }
    }

    #[test]
    fn fr_mcp_01_schema_envelope_is_typed_and_bounded() {
        for op in mcp_operations() {
            let spec = op.spec();
            let definition = definition(op).unwrap();
            let props = definition.input["properties"].as_object().unwrap();
            let required: Vec<&str> = definition
                .input
                .get("required")
                .and_then(Value::as_array)
                .map(|list| list.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();

            if spec.revision == RevisionRule::Expected {
                assert!(
                    definition.id,
                    "{} revises a record it cannot name",
                    spec.code
                );
                let revision = &props["expected_revision"];
                assert_eq!(revision["type"], "integer", "{}", spec.code);
                assert_eq!(revision["minimum"], 0, "{}", spec.code);
                assert_eq!(revision["maximum"], MAX_REVISION, "{}", spec.code);
                // A save names no record when it creates one.
                assert_eq!(
                    required.contains(&"expected_revision"),
                    !definition.upsert,
                    "{}",
                    spec.code
                );
            }
            if spec.keyed {
                let key = &props["idempotency_key"];
                assert_eq!(key["type"], "string", "{}", spec.code);
                assert_eq!(key["minLength"], 1, "{}", spec.code);
                assert_eq!(key["maxLength"], 128, "{}", spec.code);
                assert!(required.contains(&"idempotency_key"), "{}", spec.code);
            }
            if definition.paged {
                let limit = &props["limit"];
                assert_eq!(limit["type"], "integer", "{}", spec.code);
                assert_eq!(limit["minimum"], 1, "{}", spec.code);
                assert_eq!(limit["maximum"], 100, "{}", spec.code);
                assert_eq!(props["cursor"]["type"], "string", "{}", spec.code);
                assert_eq!(props["cursor"]["maxLength"], 512, "{}", spec.code);
            }
            if definition.id {
                assert_eq!(props["id"]["type"], "string", "{}", spec.code);
                assert_eq!(
                    required.contains(&"id"),
                    !definition.upsert,
                    "{}",
                    spec.code
                );
            }
            for name in &required {
                assert!(props.contains_key(*name), "{} requires {name}", spec.code);
            }
        }
    }

    #[test]
    fn fr_mcp_01_every_registry_field_has_a_typed_property_schema() {
        for op in mcp_operations() {
            let definition = definition(op).unwrap();
            let props = definition.input["properties"].as_object().unwrap();
            for name in props.keys() {
                assert!(
                    props[name].get("type").is_some() || props[name].get("oneOf").is_some(),
                    "{} property {name} has no type",
                    op.code()
                );
            }
            assert!(!definition.description.is_empty(), "{}", op.code());
        }
    }

    #[test]
    fn fr_mcp_01_hidden_operations_have_no_definition() {
        for op in OperationId::ALL {
            let hidden = op.spec().mcp == wl_backend_api::Exposure::Hidden;
            assert_eq!(definition(*op).is_none(), hidden, "{}", op.code());
        }
    }

    #[test]
    fn fr_mcp_01_forbidden_classes_and_fields_never_reach_a_schema() {
        for op in OperationId::ALL {
            let restricted = matches!(
                op.spec().capability,
                CapabilityClass::Financial
                    | CapabilityClass::Destructive
                    | CapabilityClass::Maintenance
                    | CapabilityClass::Admin
                    | CapabilityClass::Export
            );
            if restricted {
                assert!(definition(*op).is_none(), "{}", op.code());
            }
        }
        // CAP-03: the financial client fields are not offered to MCP.
        let create = definition(OperationId::ClientCreate).unwrap();
        let props = properties(&create.input);
        for financial in [
            "currency",
            "minimum_fee",
            "invoice_threshold",
            "invoice_period",
        ] {
            assert!(!props.contains(&financial.to_owned()), "{financial}");
        }
        let _ = FieldId::ALL;
    }

    #[test]
    fn fr_mcp_01_argument_check_names_unknown_and_missing_arguments() {
        let create = serde_json::json!({ "kind": "client", "name": "A", "idempotency_key": "k" });
        let object = create.as_object().unwrap();
        assert_eq!(check_arguments(OperationId::ClientCreate, object), Ok(()));

        let unknown = serde_json::json!({ "kind": "client", "name": "A", "idempotency_key": "k", "interface": "mcp" });
        assert_eq!(
            check_arguments(OperationId::ClientCreate, unknown.as_object().unwrap()),
            Err(ArgumentProblem::Unknown)
        );
        let missing = serde_json::json!({ "kind": "client", "name": "A" });
        assert_eq!(
            check_arguments(OperationId::ClientCreate, missing.as_object().unwrap()),
            Err(ArgumentProblem::Missing)
        );
    }
}
