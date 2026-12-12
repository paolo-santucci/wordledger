//! What each client holds beyond its name: a contact, channels, a category, a
//! history entry and, for some, billing rules.

use wl_domain::{
    BusinessRows, ClientCategoryRow, ClientDetailRow, ClientHistoryRow, ClientRow, ContactRow,
    DomainError, PartyChannelRow, RecordId,
};

use crate::rng::Stamps;

const CONTACT_NAMES: [&str; 4] = ["Zoë Bianchi", "Jürgen Weiß", "Ελένη Δήμου", "佐藤花子"];
const CATEGORIES: [&str; 3] = ["agency", "direct", "publisher"];
const CLIENTS_PER_MINIMUM_FEE: usize = 5;
const CLIENTS_PER_THRESHOLD: usize = 7;
const MINIMUM_FEE_MINOR: i64 = 2_500;
const THRESHOLD_MINOR: i64 = 10_000;

/// The contact of each client, in client order.
pub fn parties(
    rows: &mut BusinessRows,
    clients: &[ClientRow],
    stamps: &mut Stamps,
) -> Result<Vec<RecordId>, DomainError> {
    clients
        .iter()
        .enumerate()
        .map(|(index, client)| {
            let contact = contact(rows, index, client.id, stamps)?;
            channels(rows, index, client.id, contact, stamps)?;
            history(rows, index, client.id, stamps)?;
            rows.client_categories.push(ClientCategoryRow {
                client_id: client.id,
                category: CATEGORIES[index % CATEGORIES.len()].to_owned(),
            });
            rows.client_details.push(detail(index, client.id, contact));
            Ok(contact)
        })
        .collect()
}

fn contact(
    rows: &mut BusinessRows,
    index: usize,
    client_id: RecordId,
    stamps: &mut Stamps,
) -> Result<RecordId, DomainError> {
    let (id, created_at) = stamps.next()?;
    rows.contacts.push(ContactRow {
        id,
        client_id,
        name: CONTACT_NAMES[index % CONTACT_NAMES.len()].to_owned(),
        role: Some("PM".to_owned()),
        created_at,
    });
    Ok(id)
}

/// The primary phone of the client and the primary email of its contact.
fn channels(
    rows: &mut BusinessRows,
    index: usize,
    client_id: RecordId,
    contact: RecordId,
    stamps: &mut Stamps,
) -> Result<(), DomainError> {
    let phone = (None, "phone", format!("+39 000 {index:07}"));
    let email = (Some(contact), "email", format!("pm{index}@client.example"));
    for (contact_id, kind, value) in [phone, email] {
        let (id, _) = stamps.next()?;
        rows.party_channels.push(PartyChannelRow {
            id,
            client_id,
            contact_id,
            kind: kind.to_owned(),
            value,
            primary: true,
            position: 1,
        });
    }
    Ok(())
}

fn history(
    rows: &mut BusinessRows,
    index: usize,
    client_id: RecordId,
    stamps: &mut Stamps,
) -> Result<(), DomainError> {
    let (id, created_at) = stamps.next()?;
    let follow_up = index % 2 == 1;
    rows.client_history.push(ClientHistoryRow {
        id,
        client_id,
        kind: if follow_up { "follow_up" } else { "note" }.to_owned(),
        occurred_on: created_at.date(),
        text: "Richiamare per il preventivo".to_owned(),
        due_on: follow_up.then(|| created_at.date()),
        created_at,
    });
    Ok(())
}

fn detail(index: usize, client_id: RecordId, contact: RecordId) -> ClientDetailRow {
    let minimum = index.is_multiple_of(CLIENTS_PER_MINIMUM_FEE);
    let threshold = index.is_multiple_of(CLIENTS_PER_THRESHOLD);
    ClientDetailRow {
        client_id,
        company: Some(format!("Ditta sintetica {}", index + 1)),
        country: Some("IT".to_owned()),
        vat_id: Some(format!("SYNTHETIC-{index:05}")),
        locale: Some(if index.is_multiple_of(2) { "it" } else { "en" }.to_owned()),
        minimum_fee_minor: minimum.then_some(MINIMUM_FEE_MINOR),
        minimum_fee_scope: minimum.then(|| "job".to_owned()),
        invoice_threshold_minor: threshold.then_some(THRESHOLD_MINOR),
        invoice_period: threshold.then(|| "monthly".to_owned()),
        pm_contact_id: Some(contact),
    }
}
