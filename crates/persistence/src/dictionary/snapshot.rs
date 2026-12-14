//! The pricing snapshot a job and a quote item share.

use super::{Column, column};

pub(super) const PRICING_MODE: Column = column(
    4,
    "pricing_mode",
    None,
    "Modo di calcolo del prezzo; assente nei lavori dello schema 3",
    "Pricing mode; absent on schema-3 jobs",
);
pub(super) const RATE: Column = column(
    4,
    "rate",
    Some("decimal"),
    "Prezzo unitario o totale concordato",
    "Agreed unit price or total",
);
pub(super) const UNIT_ID: Column = column(4, "unit_id", None, "Unità di misura", "Unit of measure");
pub(super) const UNIT_KIND: Column = column(
    4,
    "unit_kind",
    None,
    "Codice del tipo di unità al momento del calcolo",
    "Unit kind code when priced",
);
pub(super) const UNIT_NAME: Column = column(
    4,
    "unit_name",
    None,
    "Nome dell'unità al momento del calcolo",
    "Unit name when priced",
);
pub(super) const SOURCE_QUANTITY: Column = column(
    4,
    "source_quantity",
    Some("decimal"),
    "Quantità prima della conversione",
    "Quantity before conversion",
);
pub(super) const SOURCE_UNIT_ID: Column = column(
    4,
    "source_unit_id",
    None,
    "Unità prima della conversione",
    "Unit before conversion",
);
pub(super) const SOURCE_UNIT_KIND: Column = column(
    4,
    "source_unit_kind",
    None,
    "Codice del tipo dell'unità prima della conversione",
    "Kind code of the unit before conversion",
);
pub(super) const SOURCE_UNIT_NAME: Column = column(
    4,
    "source_unit_name",
    None,
    "Nome dell'unità prima della conversione",
    "Name of the unit before conversion",
);
pub(super) const CONVERSION_RATIO: Column = column(
    4,
    "conversion_ratio",
    Some("decimal"),
    "Rapporto di conversione applicato",
    "Applied conversion ratio",
);
pub(super) const PRICE_SOURCE: Column = column(
    4,
    "price_source",
    None,
    "Codice della provenienza del prezzo",
    "Price source code",
);
pub(super) const PRICE_ID: Column = column(
    4,
    "price_id",
    None,
    "Voce di listino utilizzata",
    "Price list entry used",
);
pub(super) const MINIMUM_FEE: Column = column(
    4,
    "minimum_fee_minor",
    Some("minor currency units"),
    "Compenso minimo applicato; assente se non applicato",
    "Applied minimum fee; absent when not applied",
);
