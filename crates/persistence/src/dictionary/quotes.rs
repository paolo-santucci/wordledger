//! Quotes and their items.

use super::{Table, column4, snapshot, table4};

pub(super) const QUOTE: Table = table4(
    "quote",
    "Preventivi",
    "Quotes",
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
            "Cliente destinatario",
            "Addressed client",
        ),
        column4("contact_id", None, "Contatto del cliente", "Client contact"),
        column4("title", None, "Titolo", "Title"),
        column4("currency", None, "Codice della valuta", "Currency code"),
        column4("status", None, "Codice dello stato", "Status code"),
        column4(
            "requested_on",
            Some("YYYY-MM-DD"),
            "Data della richiesta",
            "Date requested",
        ),
        column4(
            "answered_on",
            Some("YYYY-MM-DD"),
            "Data della risposta",
            "Date answered",
        ),
        column4("notes", None, "Annotazioni", "Notes"),
        column4(
            "total_minor",
            Some("minor currency units"),
            "Totale nella valuta del preventivo",
            "Total in the quote currency",
        ),
        column4(
            "converted_at",
            Some("RFC 3339 UTC"),
            "Data e ora della conversione in lavori",
            "Date and time converted to jobs",
        ),
        column4(
            "conversion_target",
            None,
            "Codice della destinazione della conversione",
            "Conversion target code",
        ),
        column4(
            "project_id",
            None,
            "Progetto creato o scelto",
            "Project created or chosen",
        ),
        column4("cloned_from_id", None, "Preventivo copiato", "Copied quote"),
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

pub(super) const QUOTE_ITEM: Table = table4(
    "quote_item",
    "Voci dei preventivi",
    "Quote items",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4(
            "quote_id",
            None,
            "Preventivo di appartenenza",
            "Owning quote",
        ),
        column4(
            "position",
            None,
            "Posizione nel preventivo",
            "Position in the quote",
        ),
        column4("name", None, "Nome", "Name"),
        column4(
            "service_group_id",
            None,
            "Gruppo di servizi",
            "Service group",
        ),
        column4("service_id", None, "Servizio", "Service"),
        column4("notes", None, "Annotazioni", "Notes"),
        snapshot::PRICING_MODE,
        snapshot::RATE,
        column4("quantity", Some("decimal"), "Quantità", "Quantity"),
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
        column4(
            "amount_minor",
            Some("minor currency units"),
            "Importo nella valuta del preventivo",
            "Amount in the quote currency",
        ),
    ],
);
