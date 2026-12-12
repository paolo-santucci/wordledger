//! Service catalogue, units and prices.

use super::{Table, column4, table4};

pub(super) const PRICE: Table = table4(
    "price",
    "Listino prezzi",
    "Price list",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4(
            "client_id",
            None,
            "Cliente; assente per il listino generale",
            "Client; absent for the general list",
        ),
        column4("service_id", None, "Servizio", "Service"),
        column4("unit_id", None, "Unità di misura", "Unit of measure"),
        column4("currency", None, "Codice della valuta", "Currency code"),
        column4(
            "unit_price",
            Some("decimal"),
            "Prezzo per unità",
            "Price per unit",
        ),
        column4(
            "copied_from_id",
            None,
            "Voce generale da cui è stata copiata",
            "General entry it was copied from",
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

pub(super) const SERVICE: Table = table4(
    "service",
    "Servizi del catalogo",
    "Catalogue services",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4("group_id", None, "Gruppo di appartenenza", "Owning group"),
        column4("name", None, "Nome", "Name"),
        column4(
            "service_type",
            None,
            "Tipo di servizio, testo libero",
            "Service type, free text",
        ),
        column4(
            "source_language",
            None,
            "Lingua di partenza",
            "Source language",
        ),
        column4(
            "target_language",
            None,
            "Lingua di arrivo",
            "Target language",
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

pub(super) const SERVICE_GROUP: Table = table4(
    "service_group",
    "Gruppi di servizi",
    "Service groups",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4("parent_id", None, "Gruppo superiore", "Parent group"),
        column4("name", None, "Nome", "Name"),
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

pub(super) const UNIT: Table = table4(
    "unit",
    "Unità di misura",
    "Units of measure",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4("kind", None, "Codice del tipo di unità", "Unit kind code"),
        column4("name", None, "Nome", "Name"),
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

pub(super) const UNIT_RATIO: Table = table4(
    "unit_ratio",
    "Rapporti di conversione tra unità",
    "Conversion ratios between units",
    &[
        column4("id", None, "Identificativo del record", "Record identifier"),
        column4("from_unit_id", None, "Unità di partenza", "Source unit"),
        column4("to_unit_id", None, "Unità di arrivo", "Target unit"),
        column4(
            "ratio",
            Some("decimal"),
            "Unità di arrivo per ogni unità di partenza",
            "Target units per source unit",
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
