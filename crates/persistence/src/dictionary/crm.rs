//! Clients, contacts and their channels and history.

use super::{Table, column, column4, table, table4};

pub(super) const CLIENT: Table = table(
    "client",
    "Clienti",
    "Clients",
    &[
        column("id", None, "Identificativo del record", "Record identifier"),
        column(
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column("display_name", None, "Nome visualizzato", "Display name"),
        column(
            "default_currency",
            None,
            "Codice della valuta predefinita",
            "Default currency code",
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
        column4(
            "kind",
            None,
            "Codice che distingue cliente e potenziale cliente",
            "Code telling a client from a prospect",
        ),
        column4("company", None, "Ragione sociale", "Company name"),
        column4("salutation", None, "Titolo di cortesia", "Salutation"),
        column4("address", None, "Indirizzo", "Address"),
        column4("country", None, "Codice ISO del paese", "ISO country code"),
        column4("website", None, "Sito web", "Website"),
        column4(
            "application_info",
            None,
            "Informazioni sulla candidatura",
            "Application information",
        ),
        column4("vat_id", None, "Partita IVA", "VAT identifier"),
        column4("tax_code", None, "Codice fiscale", "Tax code"),
        column4("notes", None, "Annotazioni", "Notes"),
        column4(
            "locale",
            None,
            "Codice della lingua preferita",
            "Preferred language code",
        ),
        column4(
            "minimum_fee_minor",
            Some("minor currency units"),
            "Compenso minimo nella valuta del cliente",
            "Minimum fee in the client currency",
        ),
        column4(
            "minimum_fee_scope",
            None,
            "Codice dell'ambito del compenso minimo",
            "Minimum fee scope code",
        ),
        column4(
            "invoice_threshold_minor",
            Some("minor currency units"),
            "Soglia di fatturazione nella valuta del cliente",
            "Invoicing threshold in the client currency",
        ),
        column4(
            "invoice_period",
            None,
            "Codice della periodicità di fatturazione",
            "Invoicing period code",
        ),
        column4(
            "payment_terms_days",
            None,
            "Termini di pagamento in giorni",
            "Payment terms in days",
        ),
        column4(
            "pm_contact_id",
            None,
            "Referente di progetto",
            "Project manager contact",
        ),
        column4(
            "converted_at",
            Some("RFC 3339 UTC"),
            "Data e ora della trasformazione in cliente",
            "Date and time the prospect became a client",
        ),
        column4(
            "archived_at",
            Some("RFC 3339 UTC"),
            "Data e ora di archiviazione; assente se in uso",
            "Date and time archived; absent while in use",
        ),
    ],
);

pub(super) const CLIENT_CATEGORY: Table = table4(
    "client_category",
    "Categorie dei clienti",
    "Client categories",
    &[
        column4(
            "client_id",
            None,
            "Cliente di riferimento",
            "Related client",
        ),
        column4("category", None, "Categoria", "Category"),
    ],
);

pub(super) const CLIENT_HISTORY: Table = table4(
    "client_history",
    "Note e promemoria sui clienti",
    "Client notes and follow-ups",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4(
            "client_id",
            None,
            "Cliente di riferimento",
            "Related client",
        ),
        column4("kind", None, "Codice del tipo di voce", "Entry kind code"),
        column4(
            "occurred_on",
            Some("YYYY-MM-DD"),
            "Data della voce",
            "Entry date",
        ),
        column4("text", None, "Testo", "Text"),
        column4(
            "due_on",
            Some("YYYY-MM-DD"),
            "Scadenza del promemoria",
            "Follow-up due date",
        ),
        column4(
            "done_at",
            Some("RFC 3339 UTC"),
            "Data e ora di completamento",
            "Date and time done",
        ),
        column4(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column4(
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const CONTACT: Table = table4(
    "contact",
    "Contatti dei clienti",
    "Client contacts",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4(
            "client_id",
            None,
            "Cliente di riferimento",
            "Related client",
        ),
        column4("salutation", None, "Titolo di cortesia", "Salutation"),
        column4("name", None, "Nome", "Name"),
        column4("role", None, "Ruolo", "Role"),
        column4("notes", None, "Annotazioni", "Notes"),
        column4(
            "archived_at",
            Some("RFC 3339 UTC"),
            "Data e ora di archiviazione; assente se in uso",
            "Date and time archived; absent while in use",
        ),
        column4(
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
        ),
        column4(
            "revision",
            None,
            "Revisione per il controllo delle modifiche concorrenti",
            "Revision used to detect concurrent changes",
        ),
    ],
);

pub(super) const PARTY_CHANNEL: Table = table4(
    "party_channel",
    "Indirizzi email e telefoni",
    "Email addresses and phone numbers",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4(
            "client_id",
            None,
            "Cliente di riferimento",
            "Related client",
        ),
        column4(
            "contact_id",
            None,
            "Contatto; assente per il cliente stesso",
            "Contact; absent for the client itself",
        ),
        column4(
            "kind",
            None,
            "Codice del tipo di recapito",
            "Channel kind code",
        ),
        column4("value", None, "Indirizzo o numero", "Address or number"),
        column4("label", None, "Etichetta", "Label"),
        column4(
            "is_primary",
            None,
            "1 se è il recapito principale, altrimenti 0",
            "1 for the primary channel, otherwise 0",
        ),
        column4("position", None, "Ordine nell'elenco", "Order in the list"),
    ],
);
