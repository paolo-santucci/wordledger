//! The workflow settings every client draws on: services, units, general
//! prices and special statuses.

use wl_domain::{
    BusinessRows, DomainError, PriceRow, Quantity, RecordId, ServiceGroupRow, ServiceRow,
    SpecialStatusRow, UnitRatioRow, UnitRow, UnitSnapshotRow,
};

use crate::rng::Stamps;

const ROOT_GROUP: &str = "Traduzioni";
const CHILD_GROUPS: [&str; 3] = ["Legale", "Technik", "Ιατρική"];
/// Name, type and language pair.
type Service = (
    &'static str,
    &'static str,
    Option<(&'static str, &'static str)>,
);
const SERVICES: [Service; 6] = [
    ("Traduzione giurata", "translation", Some(("it", "en"))),
    ("Revisione", "revision", Some(("en", "it"))),
    ("Fachübersetzung", "translation", Some(("de", "it"))),
    ("Impaginazione", "dtp", None),
    ("Consulenza", "hourly", None),
    ("技術翻訳", "translation", Some(("ja", "it"))),
];
/// Kind and name. Items are priced in the first one.
const UNITS: [(&str, &str); 4] = [
    ("words", "parola"),
    ("pages", "cartella"),
    ("hours", "ora"),
    ("flat", "forfait"),
];
const WORDS_PER_PAGE: &str = "250";
const SPECIAL_STATUSES: [(&str, &str, &str); 3] = [
    ("Urgente", "red", "jobs"),
    ("In attesa", "amber", "projects"),
    ("Da verificare", "violet", "both"),
];
const GENERAL_UNIT_PRICE: &str = "0.12";
pub const GENERAL_CURRENCY: &str = "EUR";

/// What clients, quotes and jobs refer to.
pub struct Catalogue {
    /// Each service with its group and its general price.
    pub services: Vec<(RecordId, RecordId, RecordId)>,
    pub words: UnitSnapshotRow,
    pub pages: UnitSnapshotRow,
    pub words_per_page: Quantity,
    /// Assignable to jobs, to projects and to both.
    pub statuses: [RecordId; 3],
}

impl Catalogue {
    /// Service, its group and its general price, by turns.
    pub fn service(&self, index: usize) -> (RecordId, RecordId, RecordId) {
        self.services[index % self.services.len()]
    }
}

pub fn catalogue(rows: &mut BusinessRows, stamps: &mut Stamps) -> Result<Catalogue, DomainError> {
    let groups = groups(rows, stamps)?;
    let units = units(rows, stamps)?;
    let services = services(rows, &groups, &units[0], stamps)?;
    let words_per_page = Quantity::parse(WORDS_PER_PAGE)?;
    let (id, created_at) = stamps.next()?;
    rows.unit_ratios.push(UnitRatioRow {
        id,
        from_unit_id: units[1].id,
        to_unit_id: units[0].id,
        ratio: words_per_page,
        created_at,
    });
    Ok(Catalogue {
        services,
        words: units[0].clone(),
        pages: units[1].clone(),
        words_per_page,
        statuses: statuses(rows, stamps)?,
    })
}

/// A root and its children, returning the children.
fn groups(rows: &mut BusinessRows, stamps: &mut Stamps) -> Result<Vec<RecordId>, DomainError> {
    let mut group = |parent_id, name: &str| {
        let (id, created_at) = stamps.next()?;
        rows.service_groups.push(ServiceGroupRow {
            id,
            parent_id,
            name: name.to_owned(),
            created_at,
        });
        Ok::<_, DomainError>(id)
    };
    let root = group(None, ROOT_GROUP)?;
    CHILD_GROUPS
        .iter()
        .map(|name| group(Some(root), name))
        .collect()
}

fn units(
    rows: &mut BusinessRows,
    stamps: &mut Stamps,
) -> Result<Vec<UnitSnapshotRow>, DomainError> {
    UNITS
        .iter()
        .map(|&(kind, name)| {
            let (id, created_at) = stamps.next()?;
            let (kind, name) = (kind.to_owned(), name.to_owned());
            rows.units.push(UnitRow {
                id,
                kind: kind.clone(),
                name: name.clone(),
                created_at,
            });
            Ok(UnitSnapshotRow { id, kind, name })
        })
        .collect()
}

fn services(
    rows: &mut BusinessRows,
    groups: &[RecordId],
    unit: &UnitSnapshotRow,
    stamps: &mut Stamps,
) -> Result<Vec<(RecordId, RecordId, RecordId)>, DomainError> {
    let mut services = Vec::with_capacity(SERVICES.len());
    for (index, &(name, service_type, languages)) in SERVICES.iter().enumerate() {
        let group_id = groups[index % groups.len()];
        let (id, created_at) = stamps.next()?;
        rows.services.push(ServiceRow {
            id,
            group_id,
            name: name.to_owned(),
            service_type: service_type.to_owned(),
            source_language: languages.map(|(source, _)| source.to_owned()),
            target_language: languages.map(|(_, target)| target.to_owned()),
            created_at,
        });
        let (price_id, created_at) = stamps.next()?;
        rows.prices.push(PriceRow {
            id: price_id,
            client_id: None,
            service_id: id,
            unit_id: unit.id,
            currency: GENERAL_CURRENCY.to_owned(),
            unit_price: GENERAL_UNIT_PRICE.to_owned(),
            copied_from_id: None,
            created_at,
        });
        services.push((id, group_id, price_id));
    }
    Ok(services)
}

fn statuses(rows: &mut BusinessRows, stamps: &mut Stamps) -> Result<[RecordId; 3], DomainError> {
    let mut ids = [RecordId::from_bytes([0; 16]); 3];
    for (slot, (name, colour, applies_to)) in ids.iter_mut().zip(SPECIAL_STATUSES) {
        let (id, created_at) = stamps.next()?;
        rows.special_statuses.push(SpecialStatusRow {
            id,
            name: name.to_owned(),
            colour: colour.to_owned(),
            applies_to: applies_to.to_owned(),
            created_at,
        });
        *slot = id;
    }
    Ok(ids)
}
