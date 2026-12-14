//! Service catalogue, units and prices.

use super::{Table, column, table};

pub(super) const PRICE: Table = table(
    4,
    "price",
    "Listino prezzi",
    "Price list",
    &[
        column(
            4,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            4,
            "client_id",
            None,
            "Cliente; assente per il listino generale",
            "Client; absent for the general list",
        ),
        column(4, "service_id", None, "Servizio", "Service"),
        column(4, "unit_id", None, "Unità di misura", "Unit of measure"),
        column(4, "currency", None, "Codice della valuta", "Currency code"),
        column(
            4,
            "unit_price",
            Some("decimal"),
            "Prezzo per unità",
            "Price per unit",
        ),
        column(
            4,
            "copied_from_id",
            None,
            "Voce generale da cui è stata copiata",
            "General entry it was copied from",
        ),
        column(
            4,
            "archived_at",
            Some("RFC 3339 UTC"),
            "Data e ora di archiviazione; assente se in uso",
            "Date and time archived; absent while in use",
        ),
        column(
            4,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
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

pub(super) const SERVICE: Table = table(
    4,
    "service",
    "Servizi del catalogo",
    "Catalogue services",
    &[
        column(
            4,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            4,
            "group_id",
            None,
            "Gruppo di appartenenza",
            "Owning group",
        ),
        column(4, "name", None, "Nome", "Name"),
        column(
            4,
            "service_type",
            None,
            "Tipo di servizio, testo libero",
            "Service type, free text",
        ),
        column(
            4,
            "source_language",
            None,
            "Lingua di partenza",
            "Source language",
        ),
        column(
            4,
            "target_language",
            None,
            "Lingua di arrivo",
            "Target language",
        ),
        column(
            4,
            "archived_at",
            Some("RFC 3339 UTC"),
            "Data e ora di archiviazione; assente se in uso",
            "Date and time archived; absent while in use",
        ),
        column(
            4,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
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

pub(super) const SERVICE_GROUP: Table = table(
    4,
    "service_group",
    "Gruppi di servizi",
    "Service groups",
    &[
        column(
            4,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(4, "parent_id", None, "Gruppo superiore", "Parent group"),
        column(4, "name", None, "Nome", "Name"),
        column(
            4,
            "archived_at",
            Some("RFC 3339 UTC"),
            "Data e ora di archiviazione; assente se in uso",
            "Date and time archived; absent while in use",
        ),
        column(
            4,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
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

pub(super) const UNIT: Table = table(
    4,
    "unit",
    "Unità di misura",
    "Units of measure",
    &[
        column(
            4,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(
            4,
            "kind",
            None,
            "Codice del tipo di unità",
            "Unit kind code",
        ),
        column(4, "name", None, "Nome", "Name"),
        column(
            4,
            "archived_at",
            Some("RFC 3339 UTC"),
            "Data e ora di archiviazione; assente se in uso",
            "Date and time archived; absent while in use",
        ),
        column(
            4,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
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

pub(super) const UNIT_RATIO: Table = table(
    4,
    "unit_ratio",
    "Rapporti di conversione tra unità",
    "Conversion ratios between units",
    &[
        column(
            4,
            "id",
            None,
            "Identificativo del record",
            "Record identifier",
        ),
        column(4, "from_unit_id", None, "Unità di partenza", "Source unit"),
        column(4, "to_unit_id", None, "Unità di arrivo", "Target unit"),
        column(
            4,
            "ratio",
            Some("decimal"),
            "Unità di arrivo per ogni unità di partenza",
            "Target units per source unit",
        ),
        column(
            4,
            "archived_at",
            Some("RFC 3339 UTC"),
            "Data e ora di archiviazione; assente se in uso",
            "Date and time archived; absent while in use",
        ),
        column(
            4,
            "created_at",
            Some("RFC 3339 UTC"),
            "Data e ora di creazione",
            "Creation date and time",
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
