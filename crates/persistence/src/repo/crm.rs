//! Clients, contacts, channels, categories and marketing history. Rows are
//! written whole and read back as stored: codes and text are never normalised.
//! Lists are ordered by `(order key, id)`, compared byte for byte.

use rusqlite::{Connection, Params, Row, ToSql, named_params, params, types::FromSql};
use wl_application::{
    ChannelOwner, CrmTx, StoredChannel, StoredClient, StoredContact, StoredHistoryEntry,
    query::Keyset,
};
use wl_backend_api::{
    ArchivedFilter, BackendError, ClientId, ClientQuery, ContactId, ContactQuery, HistoryEntryId,
    HistoryQuery, Result,
};
use wl_domain::{
    ChannelKind, CivilDate, CodeSet, DomainError, HistoryKind, HumanCode, RecordId, UtcTimestamp,
};

use crate::{SqliteBusinessTx, error::sql};

const SELECT_CLIENT: &str = "SELECT id, code, kind, display_name, company, salutation, address,
    country, website, application_info, vat_id, tax_code, notes, locale, default_currency,
    minimum_fee_minor, minimum_fee_scope, invoice_threshold_minor, invoice_period,
    payment_terms_days, pm_contact_id, converted_at, archived_at, created_at, revision FROM client";

const INSERT_CLIENT: &str = "INSERT INTO client(id, code, kind, display_name, company,
    salutation, address, country, website, application_info, vat_id, tax_code, notes, locale,
    default_currency, minimum_fee_minor, minimum_fee_scope, invoice_threshold_minor,
    invoice_period, payment_terms_days, pm_contact_id, converted_at, archived_at, created_at,
    revision)
    VALUES (:id, :code, :kind, :name, :company, :salutation, :address, :country, :website,
    :application_info, :vat_id, :tax_code, :notes, :locale, :currency, :minimum_fee_minor,
    :minimum_fee_scope, :invoice_threshold_minor, :invoice_period, :payment_terms_days,
    :pm_contact, :converted_at, :archived_at, :created_at, :revision)";

const UPDATE_CLIENT: &str = "UPDATE client SET code=:code, kind=:kind, display_name=:name,
    company=:company, salutation=:salutation, address=:address, country=:country,
    website=:website, application_info=:application_info, vat_id=:vat_id, tax_code=:tax_code,
    notes=:notes, locale=:locale, default_currency=:currency,
    minimum_fee_minor=:minimum_fee_minor, minimum_fee_scope=:minimum_fee_scope,
    invoice_threshold_minor=:invoice_threshold_minor, invoice_period=:invoice_period,
    payment_terms_days=:payment_terms_days, pm_contact_id=:pm_contact,
    converted_at=:converted_at, archived_at=:archived_at, created_at=:created_at,
    revision=:revision WHERE id=:id";

const SELECT_CONTACT: &str = "SELECT id, client_id, salutation, name, role, notes, archived_at,
    created_at, revision FROM contact";

const INSERT_CONTACT: &str = "INSERT INTO contact(id, client_id, salutation, name, role, notes,
    archived_at, created_at, revision)
    VALUES (:id, :client, :salutation, :name, :role, :notes, :archived_at, :created_at,
    :revision)";

const UPDATE_CONTACT: &str = "UPDATE contact SET client_id=:client, salutation=:salutation,
    name=:name, role=:role, notes=:notes, archived_at=:archived_at, created_at=:created_at,
    revision=:revision WHERE id=:id";

const SELECT_HISTORY: &str = "SELECT id, client_id, kind, occurred_on, text, due_on, done_at,
    created_at, revision FROM client_history";

const INSERT_HISTORY: &str = "INSERT INTO client_history(id, client_id, kind, occurred_on, text,
    due_on, done_at, created_at, revision)
    VALUES (:id, :client, :kind, :occurred_on, :text, :due_on, :done_at, :created_at, :revision)";

const UPDATE_HISTORY: &str = "UPDATE client_history SET client_id=:client, kind=:kind,
    occurred_on=:occurred_on, text=:text, due_on=:due_on, done_at=:done_at,
    created_at=:created_at, revision=:revision WHERE id=:id";

impl CrmTx for SqliteBusinessTx<'_> {
    fn client(&mut self, id: ClientId) -> Result<Option<StoredClient>> {
        let query = format!("{SELECT_CLIENT} WHERE id=?1");
        row(self.connection(), &query, id.0, read_client)
    }

    fn list_clients(
        &mut self,
        query: &ClientQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredClient>> {
        let select = format!(
            "{SELECT_CLIENT} WHERE (created_at, id) > (?1, ?2)
                AND (?3 IS NULL OR kind = ?3)
                AND (?4 IS NULL OR (archived_at IS NOT NULL) = ?4)
                ORDER BY created_at, id"
        );
        let (key, id) = position(after);
        let kind = query.kind.map(CodeSet::code);
        // SQLite folds only ASCII case, so the search runs here, before the limit.
        let needle = query.search.as_deref().map(str::to_lowercase);
        rows(
            self.connection(),
            &select,
            params![key, id, kind, archived_flag(query.archived)],
            read_client,
            |client| {
                needle
                    .as_deref()
                    .is_none_or(|needle| mentions(client, needle))
            },
            limit,
        )
    }

    fn insert_client(&mut self, client: &StoredClient) -> Result<()> {
        write_client(self.connection(), INSERT_CLIENT, client).map(drop)
    }

    fn update_client(&mut self, client: &StoredClient) -> Result<()> {
        existing(write_client(self.connection(), UPDATE_CLIENT, client)?)
    }

    fn contact(&mut self, id: ContactId) -> Result<Option<StoredContact>> {
        let query = format!("{SELECT_CONTACT} WHERE id=?1");
        row(self.connection(), &query, id.0, read_contact)
    }

    fn list_contacts(
        &mut self,
        query: &ContactQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredContact>> {
        let select = format!(
            "{SELECT_CONTACT} WHERE client_id = ?1 AND (name, id) > (?2, ?3)
                AND (?4 IS NULL OR (archived_at IS NOT NULL) = ?4)
                ORDER BY name, id"
        );
        let (key, id) = position(after);
        let client = query.client.0.to_string();
        rows(
            self.connection(),
            &select,
            params![client, key, id, archived_flag(query.archived)],
            read_contact,
            |_| true,
            limit,
        )
    }

    fn insert_contact(&mut self, contact: &StoredContact) -> Result<()> {
        write_contact(self.connection(), INSERT_CONTACT, contact).map(drop)
    }

    fn update_contact(&mut self, contact: &StoredContact) -> Result<()> {
        existing(write_contact(self.connection(), UPDATE_CONTACT, contact)?)
    }

    fn history_entry(&mut self, id: HistoryEntryId) -> Result<Option<StoredHistoryEntry>> {
        let query = format!("{SELECT_HISTORY} WHERE id=?1");
        row(self.connection(), &query, id.0, read_history_entry)
    }

    fn list_history(
        &mut self,
        query: &HistoryQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredHistoryEntry>> {
        let select = format!(
            "{SELECT_HISTORY} WHERE client_id = ?1 AND (occurred_on, id) > (?2, ?3)
                AND (?4 IS NULL OR (kind = ?4 AND done_at IS NULL))
                ORDER BY occurred_on, id"
        );
        let (key, id) = position(after);
        let client = query.client.0.to_string();
        let open_kind = query
            .open_follow_ups_only
            .then(|| HistoryKind::FollowUp.code());
        rows(
            self.connection(),
            &select,
            params![client, key, id, open_kind],
            read_history_entry,
            |_| true,
            limit,
        )
    }

    fn insert_history_entry(&mut self, entry: &StoredHistoryEntry) -> Result<()> {
        write_history_entry(self.connection(), INSERT_HISTORY, entry).map(drop)
    }

    fn update_history_entry(&mut self, entry: &StoredHistoryEntry) -> Result<()> {
        existing(write_history_entry(
            self.connection(),
            UPDATE_HISTORY,
            entry,
        )?)
    }

    fn channels(&mut self, owner: ChannelOwner, kind: ChannelKind) -> Result<Vec<StoredChannel>> {
        let contact = owner.contact.map(|contact| contact.0.to_string());
        rows(
            self.connection(),
            "SELECT id, value, label, is_primary, position FROM party_channel
                WHERE client_id = ?1 AND contact_id IS ?2 AND kind = ?3
                ORDER BY position, id",
            params![owner.client.0.to_string(), contact, kind.code()],
            read_channel,
            |_| true,
            u16::MAX,
        )
    }

    fn replace_channels(
        &mut self,
        owner: ChannelOwner,
        kind: ChannelKind,
        channels: &[StoredChannel],
    ) -> Result<()> {
        let client = owner.client.0.to_string();
        let contact = owner.contact.map(|contact| contact.0.to_string());
        self.atomically(|database| {
            database
                .execute(
                    "DELETE FROM party_channel
                        WHERE client_id = ?1 AND contact_id IS ?2 AND kind = ?3",
                    params![client, contact, kind.code()],
                )
                .map_err(sql)?;
            let mut insert = database
                .prepare(
                    "INSERT INTO party_channel(id, client_id, contact_id, kind, value, label,
                        is_primary, position) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
                )
                .map_err(sql)?;
            for channel in channels {
                insert
                    .execute(params![
                        channel.id.to_string(),
                        client,
                        contact,
                        kind.code(),
                        channel.value,
                        channel.label,
                        channel.primary,
                        channel.position,
                    ])
                    .map_err(sql)?;
            }
            Ok(())
        })
    }

    fn categories(&mut self, client: ClientId) -> Result<Vec<String>> {
        rows(
            self.connection(),
            "SELECT category FROM client_category WHERE client_id = ?1 ORDER BY category",
            params![client.0.to_string()],
            |row| column(row, "category"),
            |_| true,
            u16::MAX,
        )
    }

    fn replace_categories(&mut self, client: ClientId, categories: &[String]) -> Result<()> {
        let client = client.0.to_string();
        self.atomically(|database| {
            database
                .execute(
                    "DELETE FROM client_category WHERE client_id = ?1",
                    params![client],
                )
                .map_err(sql)?;
            let mut insert = database
                .prepare("INSERT INTO client_category(client_id, category) VALUES (?1, ?2)")
                .map_err(sql)?;
            for category in categories {
                insert.execute(params![client, category]).map_err(sql)?;
            }
            Ok(())
        })
    }
}

/// The first `limit` rows of `query` that `keep` accepts.
fn rows<T>(
    connection: &Connection,
    query: &str,
    parameters: impl Params,
    read: impl Fn(&Row<'_>) -> Result<T>,
    keep: impl Fn(&T) -> bool,
    limit: u16,
) -> Result<Vec<T>> {
    let mut statement = connection.prepare(query).map_err(sql)?;
    let mut rows = statement.query(parameters).map_err(sql)?;
    let mut found = Vec::new();
    while found.len() < usize::from(limit) {
        let Some(row) = rows.next().map_err(sql)? else {
            break;
        };
        let item = read(row)?;
        if keep(&item) {
            found.push(item);
        }
    }
    Ok(found)
}

/// The row of `id`, read by `query`, which takes it as its only parameter.
fn row<T>(
    connection: &Connection,
    query: &str,
    id: RecordId,
    read: impl Fn(&Row<'_>) -> Result<T>,
) -> Result<Option<T>> {
    let found = rows(
        connection,
        query,
        params![id.to_string()],
        read,
        |_| true,
        1,
    )?;
    Ok(found.into_iter().next())
}

/// Runs an insert or update of one whole row; returns the rows written.
fn write(
    connection: &Connection,
    statement: &str,
    parameters: &[(&str, &dyn ToSql)],
) -> Result<usize> {
    connection.execute(statement, parameters).map_err(sql)
}

fn write_client(connection: &Connection, statement: &str, client: &StoredClient) -> Result<usize> {
    write(
        connection,
        statement,
        named_params! {
            ":id": client.id.0.to_string(),
            ":code": client.code.as_str(),
            ":kind": client.kind,
            ":name": client.name,
            ":company": client.company,
            ":salutation": client.salutation,
            ":address": client.address,
            ":country": client.country,
            ":website": client.website,
            ":application_info": client.application_info,
            ":vat_id": client.vat_id,
            ":tax_code": client.tax_code,
            ":notes": client.notes,
            ":locale": client.locale,
            ":currency": client.currency,
            ":minimum_fee_minor": client.minimum_fee_minor,
            ":minimum_fee_scope": client.minimum_fee_scope,
            ":invoice_threshold_minor": client.invoice_threshold_minor,
            ":invoice_period": client.invoice_period,
            ":payment_terms_days": client.payment_terms_days,
            ":pm_contact": client.pm_contact.map(|contact| contact.0.to_string()),
            ":converted_at": client.converted_at.map(UtcTimestamp::to_rfc3339),
            ":archived_at": client.archived_at.map(UtcTimestamp::to_rfc3339),
            ":created_at": client.created_at.to_rfc3339(),
            ":revision": client.revision,
        },
    )
}

fn write_contact(
    connection: &Connection,
    statement: &str,
    contact: &StoredContact,
) -> Result<usize> {
    write(
        connection,
        statement,
        named_params! {
            ":id": contact.id.0.to_string(),
            ":client": contact.client.0.to_string(),
            ":salutation": contact.salutation,
            ":name": contact.name,
            ":role": contact.role,
            ":notes": contact.notes,
            ":archived_at": contact.archived_at.map(UtcTimestamp::to_rfc3339),
            ":created_at": contact.created_at.to_rfc3339(),
            ":revision": contact.revision,
        },
    )
}

fn write_history_entry(
    connection: &Connection,
    statement: &str,
    entry: &StoredHistoryEntry,
) -> Result<usize> {
    write(
        connection,
        statement,
        named_params! {
            ":id": entry.id.0.to_string(),
            ":client": entry.client.0.to_string(),
            ":kind": entry.kind,
            ":occurred_on": entry.occurred_on.to_string(),
            ":text": entry.text,
            ":due_on": entry.due_on.map(|date| date.to_string()),
            ":done_at": entry.done_at.map(UtcTimestamp::to_rfc3339),
            ":created_at": entry.created_at.to_rfc3339(),
            ":revision": entry.revision,
        },
    )
}

/// An update that matched no row changed nothing, and says so.
fn existing(written: usize) -> Result<()> {
    if written == 0 {
        Err(BackendError::NotFound)
    } else {
        Ok(())
    }
}

/// The keyset to start after. Every row sorts after the empty position.
fn position(after: Option<&Keyset>) -> (&str, String) {
    after.map_or(("", String::new()), |last| {
        (last.key.as_str(), last.id.to_string())
    })
}

/// The value of `archived_at IS NOT NULL` to keep, or `None` for both.
fn archived_flag(filter: ArchivedFilter) -> Option<bool> {
    match filter {
        ArchivedFilter::Active => Some(false),
        ArchivedFilter::Archived => Some(true),
        ArchivedFilter::All => None,
    }
}

/// Whether the code, name or company contains the lowercase `needle`.
fn mentions(client: &StoredClient, needle: &str) -> bool {
    [
        Some(client.code.as_str()),
        Some(client.name.as_str()),
        client.company.as_deref(),
    ]
    .into_iter()
    .flatten()
    .any(|text| text.to_lowercase().contains(needle))
}

fn column<T: FromSql>(row: &Row<'_>, name: &str) -> Result<T> {
    row.get(name).map_err(sql)
}

/// A stored value that does not parse means the dataset was not written by us.
fn parsed<T>(text: &str, parse: fn(&str) -> std::result::Result<T, DomainError>) -> Result<T> {
    parse(text).map_err(|_| BackendError::DatasetDamaged)
}

fn required<T>(
    row: &Row<'_>,
    name: &str,
    parse: fn(&str) -> std::result::Result<T, DomainError>,
) -> Result<T> {
    parsed(&column::<String>(row, name)?, parse)
}

fn optional<T>(
    row: &Row<'_>,
    name: &str,
    parse: fn(&str) -> std::result::Result<T, DomainError>,
) -> Result<Option<T>> {
    column::<Option<String>>(row, name)?
        .map(|text| parsed(&text, parse))
        .transpose()
}

fn read_client(row: &Row<'_>) -> Result<StoredClient> {
    Ok(StoredClient {
        id: ClientId(required(row, "id", RecordId::parse)?),
        code: required(row, "code", HumanCode::parse)?,
        kind: column(row, "kind")?,
        name: column(row, "display_name")?,
        company: column(row, "company")?,
        salutation: column(row, "salutation")?,
        address: column(row, "address")?,
        country: column(row, "country")?,
        website: column(row, "website")?,
        application_info: column(row, "application_info")?,
        vat_id: column(row, "vat_id")?,
        tax_code: column(row, "tax_code")?,
        notes: column(row, "notes")?,
        locale: column(row, "locale")?,
        currency: column(row, "default_currency")?,
        minimum_fee_minor: column(row, "minimum_fee_minor")?,
        minimum_fee_scope: column(row, "minimum_fee_scope")?,
        invoice_threshold_minor: column(row, "invoice_threshold_minor")?,
        invoice_period: column(row, "invoice_period")?,
        payment_terms_days: column(row, "payment_terms_days")?,
        pm_contact: optional(row, "pm_contact_id", RecordId::parse)?.map(ContactId),
        converted_at: optional(row, "converted_at", UtcTimestamp::parse_rfc3339)?,
        archived_at: optional(row, "archived_at", UtcTimestamp::parse_rfc3339)?,
        created_at: required(row, "created_at", UtcTimestamp::parse_rfc3339)?,
        revision: column(row, "revision")?,
    })
}

fn read_contact(row: &Row<'_>) -> Result<StoredContact> {
    Ok(StoredContact {
        id: ContactId(required(row, "id", RecordId::parse)?),
        client: ClientId(required(row, "client_id", RecordId::parse)?),
        salutation: column(row, "salutation")?,
        name: column(row, "name")?,
        role: column(row, "role")?,
        notes: column(row, "notes")?,
        archived_at: optional(row, "archived_at", UtcTimestamp::parse_rfc3339)?,
        created_at: required(row, "created_at", UtcTimestamp::parse_rfc3339)?,
        revision: column(row, "revision")?,
    })
}

fn read_history_entry(row: &Row<'_>) -> Result<StoredHistoryEntry> {
    Ok(StoredHistoryEntry {
        id: HistoryEntryId(required(row, "id", RecordId::parse)?),
        client: ClientId(required(row, "client_id", RecordId::parse)?),
        kind: column(row, "kind")?,
        occurred_on: required(row, "occurred_on", CivilDate::parse)?,
        text: column(row, "text")?,
        due_on: optional(row, "due_on", CivilDate::parse)?,
        done_at: optional(row, "done_at", UtcTimestamp::parse_rfc3339)?,
        created_at: required(row, "created_at", UtcTimestamp::parse_rfc3339)?,
        revision: column(row, "revision")?,
    })
}

fn read_channel(row: &Row<'_>) -> Result<StoredChannel> {
    Ok(StoredChannel {
        id: required(row, "id", RecordId::parse)?,
        value: column(row, "value")?,
        label: column(row, "label")?,
        primary: column(row, "is_primary")?,
        position: column(row, "position")?,
    })
}

#[cfg(test)]
mod tests {
    use wl_application::{
        AuditActor, BusinessStore, BusinessTx, ChannelOwner, CodeSeries, CrmTx, StoredChannel,
        StoredClient, StoredContact, StoredHistoryEntry, query::Keyset,
    };
    use wl_backend_api::{
        ArchivedFilter, BackendError, ClientId, ClientQuery, ContactId, ContactQuery,
        HistoryEntryId, HistoryQuery, Result,
    };
    use wl_domain::{ChannelKind, CivilDate, PartyKind, RecordId, UtcTimestamp};

    use crate::SqliteBusinessTx;
    use crate::repo::testing::{id, now, store};

    /// CRLF, a character outside the BMP, right-to-left text and a combining mark.
    const HOSTILE: &str = "one\r\ntwo \u{1F600} \u{5E9}\u{5DC}\u{5D5}\u{5DD} e\u{301} '%_\\";

    fn client(tx: &mut SqliteBusinessTx<'_>, n: u8, name: &str) -> Result<StoredClient> {
        Ok(StoredClient {
            id: ClientId(id(n)),
            code: tx.allocate_code(CodeSeries::Client, now(), AuditActor::Gui)?,
            kind: "client".into(),
            name: name.into(),
            company: None,
            salutation: None,
            address: None,
            country: None,
            website: None,
            application_info: None,
            vat_id: None,
            tax_code: None,
            notes: None,
            locale: None,
            currency: "EUR".into(),
            minimum_fee_minor: None,
            minimum_fee_scope: None,
            invoice_threshold_minor: None,
            invoice_period: None,
            payment_terms_days: None,
            pm_contact: None,
            converted_at: None,
            archived_at: None,
            created_at: now(),
            revision: 0,
        })
    }

    fn insert_client(tx: &mut SqliteBusinessTx<'_>, n: u8) -> Result<StoredClient> {
        let stored = client(tx, n, "Synthetic")?;
        tx.insert_client(&stored)?;
        Ok(stored)
    }

    fn contact(n: u8, owner: u8, name: &str) -> StoredContact {
        StoredContact {
            id: ContactId(id(n)),
            client: ClientId(id(owner)),
            salutation: None,
            name: name.into(),
            role: None,
            notes: None,
            archived_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    fn entry(n: u8, owner: u8, occurred_on: &str) -> StoredHistoryEntry {
        StoredHistoryEntry {
            id: HistoryEntryId(id(n)),
            client: ClientId(id(owner)),
            kind: "note".into(),
            occurred_on: CivilDate::parse(occurred_on).unwrap(),
            text: "Synthetic".into(),
            due_on: None,
            done_at: None,
            created_at: now(),
            revision: 0,
        }
    }

    fn channel(n: u8, value: &str, position: u32) -> StoredChannel {
        StoredChannel {
            id: id(n),
            value: value.into(),
            label: Some(HOSTILE.into()),
            primary: position == 0,
            position,
        }
    }

    #[test]
    fn a_client_round_trips_every_column_on_insert_and_update() {
        let (_root, store) = store();
        store
            .write(|tx| {
                let mut stored = client(tx, 1, HOSTILE)?;
                tx.insert_client(&stored)?;
                assert_eq!(tx.client(stored.id)?, Some(stored.clone()));

                tx.insert_contact(&contact(2, 1, "PM"))?;
                let text = |field: &str| Some(format!("{field} {HOSTILE}"));
                stored.kind = "lead-from-a-newer-version".into();
                stored.name = "Renamed".into();
                stored.company = text("company");
                stored.salutation = text("salutation");
                stored.address = text("address");
                stored.country = text("country");
                stored.website = text("website");
                stored.application_info = text("application");
                stored.vat_id = text("vat");
                stored.tax_code = text("tax");
                stored.notes = text("notes");
                stored.locale = Some("xx".into());
                stored.currency = "ZZZ".into();
                stored.minimum_fee_minor = Some(i64::MAX);
                stored.minimum_fee_scope = Some("job".into());
                stored.invoice_threshold_minor = Some(0);
                stored.invoice_period = Some("monthly".into());
                stored.payment_terms_days = Some(365);
                stored.pm_contact = Some(ContactId(id(2)));
                stored.converted_at = Some(now());
                stored.archived_at = Some(now());
                stored.revision = 1;
                tx.update_client(&stored)?;

                assert_eq!(tx.client(stored.id)?, Some(stored));
                assert_eq!(tx.client(ClientId(id(99)))?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_contact_and_a_history_entry_round_trip_every_column() {
        let (_root, store) = store();
        store
            .write(|tx| {
                insert_client(tx, 1)?;
                let mut person = contact(2, 1, HOSTILE);
                tx.insert_contact(&person)?;
                assert_eq!(tx.contact(person.id)?, Some(person.clone()));
                person.salutation = Some(HOSTILE.into());
                person.name = "Renamed".into();
                person.role = Some(HOSTILE.into());
                person.notes = Some(HOSTILE.into());
                person.archived_at = Some(now());
                person.revision = 1;
                tx.update_contact(&person)?;
                assert_eq!(tx.contact(person.id)?, Some(person));

                let mut note = entry(3, 1, "2026-01-31");
                tx.insert_history_entry(&note)?;
                assert_eq!(tx.history_entry(note.id)?, Some(note.clone()));
                note.kind = "call-from-a-newer-version".into();
                note.occurred_on = CivilDate::parse("2026-02-01").unwrap();
                note.text = HOSTILE.into();
                note.due_on = Some(CivilDate::parse("2026-03-01").unwrap());
                note.done_at = Some(now());
                note.revision = 1;
                tx.update_history_entry(&note)?;
                assert_eq!(tx.history_entry(note.id)?, Some(note));

                assert_eq!(tx.contact(ContactId(id(99)))?, None);
                assert_eq!(tx.history_entry(HistoryEntryId(id(99)))?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn updating_a_row_that_does_not_exist_is_not_found() {
        let (_root, store) = store();
        store
            .write(|tx| {
                let missing = client(tx, 1, "Missing")?;
                assert_eq!(tx.update_client(&missing), Err(BackendError::NotFound));
                assert_eq!(
                    tx.update_contact(&contact(2, 1, "Missing")),
                    Err(BackendError::NotFound)
                );
                assert_eq!(
                    tx.update_history_entry(&entry(3, 1, "2026-01-01")),
                    Err(BackendError::NotFound)
                );
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn replacing_channels_replaces_the_whole_set_of_that_owner_and_kind_only() {
        let (_root, store) = store();
        store
            .write(|tx| {
                insert_client(tx, 1)?;
                tx.insert_contact(&contact(2, 1, "Contact"))?;
                let own = ChannelOwner {
                    client: ClientId(id(1)),
                    contact: None,
                };
                let theirs = ChannelOwner {
                    contact: Some(ContactId(id(2))),
                    ..own
                };
                let old = [
                    channel(10, "a@example.test", 0),
                    channel(11, "b@example.test", 1),
                ];
                let phone = [channel(12, "+00 1", 0)];
                let personal = [channel(13, "c@example.test", 0)];
                tx.replace_channels(own, ChannelKind::Email, &old)?;
                tx.replace_channels(own, ChannelKind::Phone, &phone)?;
                tx.replace_channels(theirs, ChannelKind::Email, &personal)?;

                // Given out of order, read back by position.
                let new = [channel(15, HOSTILE, 1), channel(14, "d@example.test", 0)];
                tx.replace_channels(own, ChannelKind::Email, &new)?;

                let [second, first] = new;
                assert_eq!(tx.channels(own, ChannelKind::Email)?, [first, second]);
                assert_eq!(tx.channels(own, ChannelKind::Phone)?, phone);
                assert_eq!(tx.channels(theirs, ChannelKind::Email)?, personal);
                tx.replace_channels(own, ChannelKind::Email, &[])?;
                assert_eq!(tx.channels(own, ChannelKind::Email)?, []);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn a_failed_replacement_keeps_the_previous_set() {
        let (_root, store) = store();
        store
            .write(|tx| {
                insert_client(tx, 1)?;
                let owner = ChannelOwner {
                    client: ClientId(id(1)),
                    contact: None,
                };
                let kept = [channel(10, "a@example.test", 0)];
                tx.replace_channels(owner, ChannelKind::Email, &kept)?;
                let repeated = [channel(11, "b", 0), channel(11, "c", 1)];
                assert!(
                    tx.replace_channels(owner, ChannelKind::Email, &repeated)
                        .is_err()
                );
                assert_eq!(tx.channels(owner, ChannelKind::Email)?, kept);

                tx.replace_categories(owner.client, &["kept".into()])?;
                let twice = ["new".to_owned(), "new".to_owned()];
                assert!(tx.replace_categories(owner.client, &twice).is_err());
                assert_eq!(tx.categories(owner.client)?, ["kept"]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn replacing_categories_replaces_the_whole_set_of_that_client_only() {
        let (_root, store) = store();
        store
            .write(|tx| {
                insert_client(tx, 1)?;
                insert_client(tx, 2)?;
                tx.replace_categories(ClientId(id(1)), &["old".into(), "both".into()])?;
                tx.replace_categories(ClientId(id(2)), &["other".into()])?;

                tx.replace_categories(ClientId(id(1)), &[HOSTILE.into(), "both".into()])?;

                assert_eq!(tx.categories(ClientId(id(1)))?, ["both", HOSTILE]);
                assert_eq!(tx.categories(ClientId(id(2)))?, ["other"]);
                Ok(())
            })
            .unwrap();
    }

    /// Ids that leave room for rows inserted between pages.
    fn row_id(n: u32) -> RecordId {
        let mut bytes = [0; 16];
        bytes[12..].copy_from_slice(&n.to_be_bytes());
        RecordId::from_bytes(bytes)
    }

    /// Pages through a list, inserting a row behind and one ahead of the cursor
    /// after every page, and returns the positions in the order seen.
    fn page_with_inserts(
        tx: &mut SqliteBusinessTx<'_>,
        mut page: impl FnMut(&mut SqliteBusinessTx<'_>, Option<&Keyset>) -> Result<Vec<Keyset>>,
        mut insert: impl FnMut(&mut SqliteBusinessTx<'_>, u32, bool) -> Result<()>,
    ) -> Result<Vec<Keyset>> {
        let mut seen: Vec<Keyset> = Vec::new();
        for round in 0.. {
            let rows = page(tx, seen.last())?;
            let full = rows.len() == 100;
            seen.extend(rows);
            if !full {
                break;
            }
            insert(tx, 1000 + round, false)?;
            insert(tx, 2000 + round, true)?;
        }
        Ok(seen)
    }

    /// The 250 first rows, and the two inserted ahead of the cursor, once each.
    fn assert_keyset_order(seen: &[Keyset]) {
        let ordered = seen
            .windows(2)
            .all(|pair| (&pair[0].key, pair[0].id) < (&pair[1].key, pair[1].id));
        assert!(ordered, "out of (key, id) order or duplicated");
        let expected: Vec<RecordId> = (1..=250).chain([2000, 2001]).map(row_id).collect();
        let mut found: Vec<RecordId> = seen.iter().map(|row| row.id).collect();
        found.sort_unstable();
        assert_eq!(found, expected);
    }

    #[test]
    fn clients_page_in_creation_and_id_order_without_gaps_under_inserts() {
        let (_root, store) = store();
        let at = |second: u32| {
            UtcTimestamp::parse_rfc3339(&format!("2026-01-01T00:00:{second:02}.000Z")).unwrap()
        };
        let insert = |tx: &mut SqliteBusinessTx<'_>, n: u32, second: u32| {
            let mut stored = client(tx, 1, "Synthetic")?;
            stored.id = ClientId(row_id(n));
            stored.created_at = at(second);
            tx.insert_client(&stored)
        };
        let seen = store
            .write(|tx| {
                // Ties on the key, and id order that is not insertion order.
                for n in (1..=250).rev() {
                    insert(tx, n, 1 + n % 7)?;
                }
                page_with_inserts(
                    tx,
                    |tx, after| {
                        let rows = tx.list_clients(&ClientQuery::default(), after, 100)?;
                        Ok(rows
                            .into_iter()
                            .map(|row| Keyset {
                                key: row.created_at.to_rfc3339(),
                                id: row.id.0,
                            })
                            .collect())
                    },
                    |tx, n, ahead| insert(tx, n, if ahead { 59 } else { 0 }),
                )
            })
            .unwrap();

        assert_keyset_order(&seen);
    }

    #[test]
    fn contacts_page_in_name_and_id_order_without_gaps_under_inserts() {
        let (_root, store) = store();
        let insert = |tx: &mut SqliteBusinessTx<'_>, n: u32, name: String| {
            let mut stored = contact(2, 1, &name);
            stored.id = ContactId(row_id(n));
            tx.insert_contact(&stored)
        };
        let query = ContactQuery {
            client: ClientId(id(1)),
            archived: ArchivedFilter::Active,
        };
        let seen = store
            .write(|tx| {
                insert_client(tx, 1)?;
                for n in (1..=250).rev() {
                    insert(tx, n, format!("Name {}", n % 7))?;
                }
                page_with_inserts(
                    tx,
                    |tx, after| {
                        let rows = tx.list_contacts(&query, after, 100)?;
                        Ok(rows
                            .into_iter()
                            .map(|row| Keyset {
                                key: row.name,
                                id: row.id.0,
                            })
                            .collect())
                    },
                    |tx, n, ahead| insert(tx, n, if ahead { "Z" } else { "A" }.into()),
                )
            })
            .unwrap();

        assert_keyset_order(&seen);
    }

    #[test]
    fn history_pages_in_date_and_id_order_without_gaps_under_inserts() {
        let (_root, store) = store();
        let insert = |tx: &mut SqliteBusinessTx<'_>, n: u32, date: &str| {
            let mut stored = entry(3, 1, date);
            stored.id = HistoryEntryId(row_id(n));
            tx.insert_history_entry(&stored)
        };
        let query = HistoryQuery {
            client: ClientId(id(1)),
            open_follow_ups_only: false,
        };
        let seen = store
            .write(|tx| {
                insert_client(tx, 1)?;
                for n in (1..=250).rev() {
                    insert(tx, n, &format!("2026-01-{:02}", 1 + n % 7))?;
                }
                page_with_inserts(
                    tx,
                    |tx, after| {
                        let rows = tx.list_history(&query, after, 100)?;
                        Ok(rows
                            .into_iter()
                            .map(|row| Keyset {
                                key: row.occurred_on.to_string(),
                                id: row.id.0,
                            })
                            .collect())
                    },
                    |tx, n, ahead| insert(tx, n, if ahead { "2027-01-01" } else { "2025-01-01" }),
                )
            })
            .unwrap();

        assert_keyset_order(&seen);
    }

    fn names(tx: &mut SqliteBusinessTx<'_>, query: ClientQuery, limit: u16) -> Result<Vec<String>> {
        let rows = tx.list_clients(&query, None, limit)?;
        Ok(rows.into_iter().map(|row| row.name).collect())
    }

    #[test]
    fn client_filters_apply_before_the_page_limit() {
        let (_root, store) = store();
        store
            .write(|tx| {
                let mut plain = client(tx, 1, "Alpha")?;
                plain.company = Some("\u{C9}COLE 100%".into());
                tx.insert_client(&plain)?;
                let mut prospect = client(tx, 2, "Beta")?;
                prospect.kind = "prospect".into();
                tx.insert_client(&prospect)?;
                let mut archived = client(tx, 3, "Gamma")?;
                archived.archived_at = Some(now());
                tx.insert_client(&archived)?;

                let all = ClientQuery {
                    archived: ArchivedFilter::All,
                    ..ClientQuery::default()
                };
                let search = |text: &str| ClientQuery {
                    search: Some(text.into()),
                    ..all.clone()
                };
                assert_eq!(names(tx, ClientQuery::default(), 10)?, ["Alpha", "Beta"]);
                assert_eq!(names(tx, all.clone(), 10)?, ["Alpha", "Beta", "Gamma"]);
                let only_archived = ClientQuery {
                    archived: ArchivedFilter::Archived,
                    ..all.clone()
                };
                assert_eq!(names(tx, only_archived, 10)?, ["Gamma"]);
                let prospects = ClientQuery {
                    kind: Some(PartyKind::Prospect),
                    ..all.clone()
                };
                assert_eq!(names(tx, prospects, 10)?, ["Beta"]);
                assert_eq!(names(tx, search("\u{E9}cole"), 10)?, ["Alpha"]);
                assert_eq!(names(tx, search("0%"), 10)?, ["Alpha"]);
                assert_eq!(names(tx, search("_"), 10)?, Vec::<String>::new());
                assert_eq!(names(tx, search("AMM"), 1)?, ["Gamma"]);
                assert_eq!(names(tx, search(prospect.code.as_str()), 10)?, ["Beta"]);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn contact_and_history_lists_are_filtered_and_scoped_to_their_client() {
        let (_root, store) = store();
        store
            .write(|tx| {
                insert_client(tx, 1)?;
                insert_client(tx, 2)?;
                let mut gone = contact(10, 1, "Gone");
                gone.archived_at = Some(now());
                tx.insert_contact(&gone)?;
                tx.insert_contact(&contact(11, 1, "Here"))?;
                tx.insert_contact(&contact(12, 2, "Other"))?;

                let mut open = entry(20, 1, "2026-01-01");
                open.kind = "follow_up".into();
                let mut done = entry(21, 1, "2026-01-02");
                done.kind = "follow_up".into();
                done.done_at = Some(now());
                let note = entry(22, 1, "2026-01-03");
                for row in [&open, &done, &note, &entry(23, 2, "2026-01-04")] {
                    tx.insert_history_entry(row)?;
                }

                let mut contacts = |archived| {
                    let client = ClientId(id(1));
                    let rows = tx.list_contacts(&ContactQuery { client, archived }, None, 10)?;
                    Result::Ok(rows.into_iter().map(|row| row.name).collect::<Vec<_>>())
                };
                assert_eq!(contacts(ArchivedFilter::Active)?, ["Here"]);
                assert_eq!(contacts(ArchivedFilter::Archived)?, ["Gone"]);
                assert_eq!(contacts(ArchivedFilter::All)?, ["Gone", "Here"]);

                let mut history = |open_follow_ups_only| {
                    let query = HistoryQuery {
                        client: ClientId(id(1)),
                        open_follow_ups_only,
                    };
                    tx.list_history(&query, None, 10)
                };
                assert_eq!(history(true)?, std::slice::from_ref(&open));
                assert_eq!(history(false)?, [open, done, note]);
                Ok(())
            })
            .unwrap();
    }
}
