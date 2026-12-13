//! The demonstration, invoicing, file, audit and dataset tables.

use super::{Table, column, column4, table, table4};

pub(super) const ALLOCATION: Table = table(
    "allocation",
    "Quote di incasso attribuite alle fatture",
    "Payment amounts allocated to invoices",
    &[
        column("id", None, "Identificativo del record", "Record identifier"),
        column("payment_id", None, "Incasso ripartito", "Allocated payment"),
        column("invoice_id", None, "Fattura saldata", "Settled invoice"),
        column(
            "currency",
            None,
            "Codice della valuta dell'incasso",
            "Payment currency code",
        ),
        column(
            "amount_minor",
            Some("minor currency units"),
            "Importo nella valuta dell'incasso",
            "Amount in the payment currency",
        ),
        column(
            "base_amount_minor",
            Some("minor currency units"),
            "Importo nella valuta di riferimento della fattura",
            "Amount in the base currency of the invoice",
        ),
        column(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
    ],
);

pub(super) const AUDIT_EVENT: Table = table(
    "audit_event",
    "Registro delle operazioni",
    "Log of operations",
    &[
        column("seq", None, "Numero progressivo", "Sequence number"),
        column(
            "occurred_at",
            Some("RFC 3339 UTC"),
            "Data e ora dell'operazione",
            "Date and time of the operation",
        ),
        column(
            "actor",
            None,
            "Interfaccia che ha eseguito l'operazione",
            "Interface that performed the operation",
        ),
        column(
            "category",
            None,
            "Operazione sui dati di lavoro o di manutenzione",
            "Business or maintenance operation",
        ),
        column("action", None, "Operazione eseguita", "Operation performed"),
        column(
            "subject_kind",
            None,
            "Tipo dell'oggetto interessato",
            "Kind of the affected object",
        ),
        column(
            "subject_id",
            None,
            "Identificativo dell'oggetto interessato",
            "Identifier of the affected object",
        ),
        column(
            "outcome",
            None,
            "Esito dell'operazione",
            "Outcome of the operation",
        ),
        column("detail_code", None, "Codice di dettaglio", "Detail code"),
    ],
);

pub(super) const BUSINESS_SETTING: Table = table4(
    "business_setting",
    "Impostazioni di lavoro",
    "Business settings",
    &[
        column4(
            "id",
            None,
            "Identificativo della riga unica",
            "Identifier of the single row",
        ),
        column4(
            "workflow_mode",
            None,
            "Codice della modalità di lavoro",
            "Workflow mode code",
        ),
        column4(
            "default_currency",
            None,
            "Codice della valuta predefinita",
            "Default currency code",
        ),
        column4(
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const CODE_ALLOCATION: Table = table(
    "code_allocation",
    "Codici già assegnati, mai riutilizzati",
    "Codes already assigned, never reused",
    &[
        column(
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column("series", None, "Serie del codice", "Code series"),
        column(
            "allocated_at",
            Some("RFC 3339 UTC"),
            "Data e ora di assegnazione",
            "Date and time of assignment",
        ),
        column(
            "audit_seq",
            None,
            "Riga del registro dell'assegnazione",
            "Log entry of the assignment",
        ),
    ],
);

pub(super) const CODE_SERIES: Table = table(
    "code_series",
    "Serie di numerazione dei codici",
    "Numbering series of the codes",
    &[
        column("series", None, "Nome della serie", "Series name"),
        column("prefix", None, "Prefisso dei codici", "Code prefix"),
        column(
            "next_value",
            None,
            "Prossimo numero da assegnare",
            "Next number to assign",
        ),
    ],
);

pub(super) const DATASET_INFO: Table = table(
    "dataset_info",
    "Identità di questo archivio dati",
    "Identity of this dataset",
    &[
        column(
            "id",
            None,
            "Identificativo della riga unica",
            "Identifier of the single row",
        ),
        column(
            "lineage_id",
            None,
            "Identificativo della discendenza dei dati",
            "Identifier of the data lineage",
        ),
        column(
            "synthetic",
            None,
            "1 se i dati sono sintetici, altrimenti 0",
            "1 when the data is synthetic, otherwise 0",
        ),
        column(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column(
            "created_by_version",
            None,
            "Versione dell'applicazione che lo ha creato",
            "Application version that created it",
        ),
    ],
);

pub(super) const DEMO: Table = table(
    "demo",
    "Contatore dimostrativo",
    "Demonstration counter",
    &[
        column(
            "id",
            None,
            "Identificativo della riga unica",
            "Identifier of the single row",
        ),
        column("value", None, "Valore del contatore", "Counter value"),
        column(
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const FILE: Table = table(
    "file",
    "File gestiti",
    "Managed files",
    &[
        column("id", None, "Identificativo del record", "Record identifier"),
        column(
            "sha256",
            None,
            "Impronta SHA-256 del contenuto",
            "SHA-256 digest of the content",
        ),
        column(
            "byte_len",
            Some("bytes"),
            "Dimensione del contenuto",
            "Content size",
        ),
        column("media_type", None, "Tipo di contenuto", "Media type"),
        column(
            "original_name",
            None,
            "Nome originale del file",
            "Original file name",
        ),
        column(
            "owner_kind",
            None,
            "Tipo del record a cui è allegato",
            "Kind of the record it is attached to",
        ),
        column(
            "owner_id",
            None,
            "Identificativo del record a cui è allegato",
            "Identifier of the record it is attached to",
        ),
        column(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
    ],
);

pub(super) const IDEMPOTENCY_RECORD: Table = table4(
    "idempotency_record",
    "Richieste già eseguite, per non ripeterle",
    "Requests already carried out, so they are not repeated",
    &[
        column4(
            "actor",
            None,
            "Interfaccia che ha inviato la richiesta",
            "Interface that sent the request",
        ),
        column4(
            "operation",
            None,
            "Codice dell'operazione",
            "Operation code",
        ),
        column4(
            "key",
            None,
            "Chiave scelta da chi invia la richiesta",
            "Key chosen by the sender",
        ),
        column4(
            "payload_sha256",
            None,
            "Impronta SHA-256 della richiesta",
            "SHA-256 digest of the request",
        ),
        column4(
            "result_ids",
            None,
            "Identificativi prodotti, in formato JSON",
            "Resulting identifiers, as JSON",
        ),
        column4(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
    ],
);

pub(super) const INVOICE: Table = table(
    "invoice",
    "Fatture",
    "Invoices",
    &[
        column("id", None, "Identificativo del record", "Record identifier"),
        column(
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column("client_id", None, "Cliente intestatario", "Billed client"),
        column("status", None, "Codice dello stato", "Status code"),
        column(
            "currency",
            None,
            "Codice della valuta della fattura",
            "Invoice currency code",
        ),
        column(
            "issue_date",
            Some("YYYY-MM-DD"),
            "Data di emissione",
            "Issue date",
        ),
        column(
            "total_minor",
            Some("minor currency units"),
            "Totale nella valuta della fattura",
            "Total in the invoice currency",
        ),
        column(
            "base_currency",
            None,
            "Codice della valuta di riferimento",
            "Base currency code",
        ),
        column(
            "base_total_minor",
            Some("minor currency units"),
            "Totale nella valuta di riferimento",
            "Total in the base currency",
        ),
        column(
            "fx_rate",
            Some("base currency per invoice currency"),
            "Tasso di cambio; assente se le due valute coincidono",
            "Exchange rate; absent when both currencies are the same",
        ),
        column(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column(
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const INVOICE_LINE: Table = table(
    "invoice_line",
    "Righe delle fatture",
    "Invoice lines",
    &[
        column("id", None, "Identificativo del record", "Record identifier"),
        column(
            "invoice_id",
            None,
            "Fattura di appartenenza",
            "Owning invoice",
        ),
        column("line_no", None, "Numero di riga", "Line number"),
        column("job_id", None, "Lavoro fatturato", "Billed job"),
        column("description", None, "Descrizione", "Description"),
        column("quantity", Some("decimal"), "Quantità", "Quantity"),
        column(
            "unit_price_minor",
            Some("minor currency units"),
            "Prezzo unitario nella valuta della fattura",
            "Unit price in the invoice currency",
        ),
        column(
            "amount_minor",
            Some("minor currency units"),
            "Importo della riga nella valuta della fattura",
            "Line amount in the invoice currency",
        ),
    ],
);

pub(super) const PAYMENT: Table = table(
    "payment",
    "Incassi",
    "Payments",
    &[
        column("id", None, "Identificativo del record", "Record identifier"),
        column(
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column("client_id", None, "Cliente che ha pagato", "Paying client"),
        column(
            "currency",
            None,
            "Codice della valuta dell'incasso",
            "Payment currency code",
        ),
        column(
            "amount_minor",
            Some("minor currency units"),
            "Importo incassato",
            "Amount received",
        ),
        column(
            "received_on",
            Some("YYYY-MM-DD"),
            "Data di incasso",
            "Date received",
        ),
        column(
            "fee_kind",
            None,
            "Codice del tipo di commissione",
            "Fee kind code",
        ),
        column(
            "fee_minor",
            Some("minor currency units"),
            "Commissione nella valuta dell'incasso",
            "Fee in the payment currency",
        ),
        column(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column(
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const SCHEMA_MIGRATION: Table = table(
    "schema_migration",
    "Versioni applicate allo schema",
    "Applied schema versions",
    &[
        column("version", None, "Numero di versione", "Version number"),
        column("name", None, "Nome della migrazione", "Migration name"),
        column(
            "sha256",
            None,
            "Impronta SHA-256 della migrazione",
            "SHA-256 digest of the migration",
        ),
        column(
            "applied_at",
            Some("RFC 3339 UTC"),
            "Data e ora di applicazione; assente per la base adottata",
            "Date and time applied; absent for an adopted baseline",
        ),
    ],
);
