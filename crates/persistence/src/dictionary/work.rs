//! Jobs, projects and special statuses.

use super::{Table, column, column4, snapshot, table, table4};

pub(super) const JOB: Table = table(
    "job",
    "Lavori",
    "Jobs",
    &[
        column("id", None, "Identificativo del record", "Record identifier"),
        column(
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column(
            "client_id",
            None,
            "Cliente committente",
            "Commissioning client",
        ),
        column("title", None, "Titolo", "Title"),
        column("status", None, "Codice dello stato", "Status code"),
        column(
            "currency",
            None,
            "Codice della valuta del lavoro",
            "Job currency code",
        ),
        column("quantity", Some("decimal"), "Quantità", "Quantity"),
        column(
            "unit_price_minor",
            Some("minor currency units"),
            "Prezzo unitario nella valuta del lavoro",
            "Unit price in the job currency",
        ),
        column(
            "amount_minor",
            Some("minor currency units"),
            "Importo nella valuta del lavoro",
            "Amount in the job currency",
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
            "project_id",
            None,
            "Progetto di appartenenza",
            "Owning project",
        ),
        column4("contact_id", None, "Contatto del cliente", "Client contact"),
        column4(
            "client_reference",
            None,
            "Riferimento del cliente",
            "Client reference",
        ),
        column4(
            "po_number",
            None,
            "Numero d'ordine del cliente",
            "Purchase order number",
        ),
        column4(
            "service_group_id",
            None,
            "Gruppo di servizi",
            "Service group",
        ),
        column4("service_id", None, "Servizio", "Service"),
        column4(
            "assigned_at",
            Some("YYYY-MM-DDTHH:MM"),
            "Data e ora di assegnazione",
            "Date and time assigned",
        ),
        column4(
            "deadline_at",
            Some("YYYY-MM-DDTHH:MM"),
            "Scadenza",
            "Deadline",
        ),
        column4(
            "completed_at",
            Some("RFC 3339 UTC"),
            "Data e ora di completamento",
            "Date and time completed",
        ),
        column4(
            "cancelled_at",
            Some("RFC 3339 UTC"),
            "Data e ora di annullamento",
            "Date and time cancelled",
        ),
        column4("work_notes", None, "Note di lavorazione", "Work notes"),
        column4("instructions", None, "Istruzioni", "Instructions"),
        column4(
            "origin_quote_id",
            None,
            "Preventivo di origine",
            "Originating quote",
        ),
        column4(
            "origin_quote_item_id",
            None,
            "Voce di preventivo di origine",
            "Originating quote item",
        ),
        snapshot::PRICING_MODE,
        snapshot::RATE,
        snapshot::UNIT_ID,
        snapshot::UNIT_KIND,
        snapshot::UNIT_NAME,
        snapshot::SOURCE_QUANTITY,
        snapshot::SOURCE_UNIT_ID,
        snapshot::SOURCE_UNIT_KIND,
        snapshot::SOURCE_UNIT_NAME,
        snapshot::CONVERSION_RATIO,
        snapshot::PRICE_SOURCE,
        snapshot::PRICE_ID,
        snapshot::MINIMUM_FEE,
    ],
);

pub(super) const JOB_MEMBERSHIP_CHANGE: Table = table4(
    "job_membership_change",
    "Spostamenti dei lavori tra progetti",
    "Moves of jobs between projects",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4("job_id", None, "Lavoro spostato", "Moved job"),
        column4(
            "from_project_id",
            None,
            "Progetto precedente",
            "Previous project",
        ),
        column4("to_project_id", None, "Nuovo progetto", "New project"),
        column4(
            "changed_at",
            Some("RFC 3339 UTC"),
            "Data e ora dello spostamento",
            "Date and time of the move",
        ),
        column4(
            "audit_seq",
            None,
            "Riga del registro dello spostamento",
            "Log entry of the move",
        ),
    ],
);

pub(super) const JOB_SPECIAL_STATUS: Table = table4(
    "job_special_status",
    "Stati speciali dei lavori",
    "Special statuses of jobs",
    &[
        column4("job_id", None, "Lavoro", "Job"),
        column4(
            "special_status_id",
            None,
            "Stato speciale assegnato",
            "Assigned special status",
        ),
    ],
);

pub(super) const PROJECT: Table = table4(
    "project",
    "Progetti",
    "Projects",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4(
            "code",
            None,
            "Codice leggibile assegnato",
            "Assigned human-readable code",
        ),
        column4(
            "client_id",
            None,
            "Cliente committente",
            "Commissioning client",
        ),
        column4("name", None, "Nome", "Name"),
        column4("description", None, "Descrizione", "Description"),
        column4("start_at", Some("YYYY-MM-DDTHH:MM"), "Inizio", "Start"),
        column4(
            "deadline_at",
            Some("YYYY-MM-DDTHH:MM"),
            "Scadenza",
            "Deadline",
        ),
        column4(
            "completed_at",
            Some("RFC 3339 UTC"),
            "Data e ora di completamento",
            "Date and time completed",
        ),
        column4(
            "cancelled_at",
            Some("RFC 3339 UTC"),
            "Data e ora di annullamento",
            "Date and time cancelled",
        ),
        column4("status", None, "Codice dello stato", "Status code"),
        column4(
            "origin_quote_id",
            None,
            "Preventivo di origine",
            "Originating quote",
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

pub(super) const PROJECT_SPECIAL_STATUS: Table = table4(
    "project_special_status",
    "Stati speciali dei progetti",
    "Special statuses of projects",
    &[
        column4("project_id", None, "Progetto", "Project"),
        column4(
            "special_status_id",
            None,
            "Stato speciale assegnato",
            "Assigned special status",
        ),
    ],
);

pub(super) const SPECIAL_STATUS: Table = table4(
    "special_status",
    "Stati speciali definiti dall'utente",
    "User-defined special statuses",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4("name", None, "Nome", "Name"),
        column4("colour", None, "Codice del colore", "Colour code"),
        column4(
            "applies_to",
            None,
            "Codice dei record a cui si applica",
            "Code of the records it applies to",
        ),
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
