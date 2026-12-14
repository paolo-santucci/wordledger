//! The demonstration, invoicing, file, audit and dataset tables.

use super::{Table, column, table};

pub(super) const ALLOCATION: Table = table(
    3,
    "allocation",
    "Quote di incasso attribuite alle fatture",
    "Payment amounts allocated to invoices",
    &[
        column(
            3,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            3,
            "payment_id",
            None,
            "Incasso ripartito",
            "Allocated payment",
        ),
        column(3, "invoice_id", None, "Fattura saldata", "Settled invoice"),
        column(
            3,
            "currency",
            None,
            "Codice della valuta dell'incasso",
            "Payment currency code",
        ),
        column(
            3,
            "amount_minor",
            Some("minor currency units"),
            "Importo nella valuta dell'incasso",
            "Amount in the payment currency",
        ),
        column(
            3,
            "base_amount_minor",
            Some("minor currency units"),
            "Importo nella valuta di riferimento della fattura",
            "Amount in the base currency of the invoice",
        ),
        column(
            3,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
    ],
);

pub(super) const AUDIT_EVENT: Table = table(
    3,
    "audit_event",
    "Registro delle operazioni",
    "Log of operations",
    &[
        column(3, "seq", None, "Numero progressivo", "Sequence number"),
        column(
            3,
            "occurred_at",
            Some("RFC 3339 UTC"),
            "Data e ora dell'operazione",
            "Date and time of the operation",
        ),
        column(
            3,
            "actor",
            None,
            "Interfaccia che ha eseguito l'operazione",
            "Interface that performed the operation",
        ),
        column(
            3,
            "category",
            None,
            "Operazione sui dati di lavoro o di manutenzione",
            "Business or maintenance operation",
        ),
        column(
            3,
            "action",
            None,
            "Operazione eseguita",
            "Operation performed",
        ),
        column(
            3,
            "subject_kind",
            None,
            "Tipo dell'oggetto interessato",
            "Kind of the affected object",
        ),
        column(
            3,
            "subject_id",
            None,
            "Identificativo dell'oggetto interessato",
            "Identifier of the affected object",
        ),
        column(
            3,
            "outcome",
            None,
            "Esito dell'operazione",
            "Outcome of the operation",
        ),
        column(3, "detail_code", None, "Codice di dettaglio", "Detail code"),
    ],
);

pub(super) const BUSINESS_SETTING: Table = table(
    4,
    "business_setting",
    "Impostazioni di lavoro",
    "Business settings",
    &[
        column(
            4,
            "id",
            None,
            "Identificativo della riga unica",
            "Identifier of the single row",
        ),
        column(
            4,
            "workflow_mode",
            None,
            "Codice della modalità di lavoro",
            "Workflow mode code",
        ),
        column(
            4,
            "default_currency",
            None,
            "Codice della valuta predefinita",
            "Default currency code",
        ),
        column(
            4,
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const CODE_ALLOCATION: Table = table(
    3,
    "code_allocation",
    "Codici già assegnati, mai riutilizzati",
    "Codes already assigned, never reused",
    &[
        column(
            3,
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column(3, "series", None, "Serie del codice", "Code series"),
        column(
            3,
            "allocated_at",
            Some("RFC 3339 UTC"),
            "Data e ora di assegnazione",
            "Date and time of assignment",
        ),
        column(
            3,
            "audit_seq",
            None,
            "Riga del registro dell'assegnazione",
            "Log entry of the assignment",
        ),
    ],
);

pub(super) const CODE_SERIES: Table = table(
    3,
    "code_series",
    "Serie di numerazione dei codici",
    "Numbering series of the codes",
    &[
        column(3, "series", None, "Nome della serie", "Series name"),
        column(3, "prefix", None, "Prefisso dei codici", "Code prefix"),
        column(
            3,
            "next_value",
            None,
            "Prossimo numero da assegnare",
            "Next number to assign",
        ),
    ],
);

pub(super) const DATASET_INFO: Table = table(
    3,
    "dataset_info",
    "Identità di questo archivio dati",
    "Identity of this dataset",
    &[
        column(
            3,
            "id",
            None,
            "Identificativo della riga unica",
            "Identifier of the single row",
        ),
        column(
            3,
            "lineage_id",
            None,
            "Identificativo della discendenza dei dati",
            "Identifier of the data lineage",
        ),
        column(
            3,
            "synthetic",
            None,
            "1 se i dati sono sintetici, altrimenti 0",
            "1 when the data is synthetic, otherwise 0",
        ),
        column(
            3,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column(
            3,
            "created_by_version",
            None,
            "Versione dell'applicazione che lo ha creato",
            "Application version that created it",
        ),
    ],
);

pub(super) const DEMO: Table = table(
    3,
    "demo",
    "Contatore dimostrativo",
    "Demonstration counter",
    &[
        column(
            3,
            "id",
            None,
            "Identificativo della riga unica",
            "Identifier of the single row",
        ),
        column(3, "value", None, "Valore del contatore", "Counter value"),
        column(
            3,
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const FILE: Table = table(
    3,
    "file",
    "File gestiti",
    "Managed files",
    &[
        column(
            3,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            3,
            "sha256",
            None,
            "Impronta SHA-256 del contenuto",
            "SHA-256 digest of the content",
        ),
        column(
            3,
            "byte_len",
            Some("bytes"),
            "Dimensione del contenuto",
            "Content size",
        ),
        column(3, "media_type", None, "Tipo di contenuto", "Media type"),
        column(
            3,
            "original_name",
            None,
            "Nome originale del file",
            "Original file name",
        ),
        column(
            3,
            "owner_kind",
            None,
            "Tipo del record a cui è allegato",
            "Kind of the record it is attached to",
        ),
        column(
            3,
            "owner_id",
            None,
            "Identificativo del record a cui è allegato",
            "Identifier of the record it is attached to",
        ),
        column(
            3,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
    ],
);

pub(super) const IDEMPOTENCY_RECORD: Table = table(
    4,
    "idempotency_record",
    "Richieste già eseguite, per non ripeterle",
    "Requests already carried out, so they are not repeated",
    &[
        column(
            4,
            "actor",
            None,
            "Interfaccia che ha inviato la richiesta",
            "Interface that sent the request",
        ),
        column(
            4,
            "operation",
            None,
            "Codice dell'operazione",
            "Operation code",
        ),
        column(
            4,
            "key",
            None,
            "Chiave scelta da chi invia la richiesta",
            "Key chosen by the sender",
        ),
        column(
            4,
            "payload_sha256",
            None,
            "Impronta SHA-256 della richiesta",
            "SHA-256 digest of the request",
        ),
        column(
            4,
            "result_ids",
            None,
            "Identificativi prodotti, in formato JSON",
            "Resulting identifiers, as JSON",
        ),
        column(
            4,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
    ],
);

pub(super) const INVOICE: Table = table(
    3,
    "invoice",
    "Fatture",
    "Invoices",
    &[
        column(
            3,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            3,
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column(
            3,
            "client_id",
            None,
            "Cliente intestatario",
            "Billed client",
        ),
        column(3, "status", None, "Codice dello stato", "Status code"),
        column(
            3,
            "currency",
            None,
            "Codice della valuta della fattura",
            "Invoice currency code",
        ),
        column(
            3,
            "issue_date",
            Some("YYYY-MM-DD"),
            "Data di emissione",
            "Issue date",
        ),
        column(
            3,
            "total_minor",
            Some("minor currency units"),
            "Totale nella valuta della fattura",
            "Total in the invoice currency",
        ),
        column(
            3,
            "base_currency",
            None,
            "Codice della valuta di riferimento",
            "Base currency code",
        ),
        column(
            3,
            "base_total_minor",
            Some("minor currency units"),
            "Totale nella valuta di riferimento",
            "Total in the base currency",
        ),
        column(
            3,
            "fx_rate",
            Some("base currency per invoice currency"),
            "Tasso di cambio; assente se le due valute coincidono",
            "Exchange rate; absent when both currencies are the same",
        ),
        column(
            3,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column(
            3,
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const INVOICE_LINE: Table = table(
    3,
    "invoice_line",
    "Righe delle fatture",
    "Invoice lines",
    &[
        column(
            3,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            3,
            "invoice_id",
            None,
            "Fattura di appartenenza",
            "Owning invoice",
        ),
        column(3, "line_no", None, "Numero di riga", "Line number"),
        column(3, "job_id", None, "Lavoro fatturato", "Billed job"),
        column(3, "description", None, "Descrizione", "Description"),
        column(3, "quantity", Some("decimal"), "Quantità", "Quantity"),
        column(
            3,
            "unit_price_minor",
            Some("minor currency units"),
            "Prezzo unitario nella valuta della fattura",
            "Unit price in the invoice currency",
        ),
        column(
            3,
            "amount_minor",
            Some("minor currency units"),
            "Importo della riga nella valuta della fattura",
            "Line amount in the invoice currency",
        ),
    ],
);

pub(super) const PAYMENT: Table = table(
    3,
    "payment",
    "Incassi",
    "Payments",
    &[
        column(
            3,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            3,
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column(
            3,
            "client_id",
            None,
            "Cliente che ha pagato",
            "Paying client",
        ),
        column(
            3,
            "currency",
            None,
            "Codice della valuta dell'incasso",
            "Payment currency code",
        ),
        column(
            3,
            "amount_minor",
            Some("minor currency units"),
            "Importo incassato",
            "Amount received",
        ),
        column(
            3,
            "received_on",
            Some("YYYY-MM-DD"),
            "Data di incasso",
            "Date received",
        ),
        column(
            3,
            "fee_kind",
            None,
            "Codice del tipo di commissione",
            "Fee kind code",
        ),
        column(
            3,
            "fee_minor",
            Some("minor currency units"),
            "Commissione nella valuta dell'incasso",
            "Fee in the payment currency",
        ),
        column(
            3,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column(
            3,
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const SCHEMA_MIGRATION: Table = table(
    3,
    "schema_migration",
    "Versioni applicate allo schema",
    "Applied schema versions",
    &[
        column(3, "version", None, "Numero di versione", "Version number"),
        column(3, "name", None, "Nome della migrazione", "Migration name"),
        column(
            3,
            "sha256",
            None,
            "Impronta SHA-256 della migrazione",
            "SHA-256 digest of the migration",
        ),
        column(
            3,
            "applied_at",
            Some("RFC 3339 UTC"),
            "Data e ora di applicazione; assente per la base adottata",
            "Date and time applied; absent for an adopted baseline",
        ),
    ],
);
