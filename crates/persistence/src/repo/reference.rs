//! Cross-aggregate reads.

use rusqlite::{OptionalExtension, Row, params};
use wl_application::{PartyRef, RatioRef, ReferenceTx, ServiceRef, SpecialStatusRef, UnitRef};
use wl_backend_api::{
    BackendError, ClientId, ContactId, ProjectId, Result, ServiceGroupId, ServiceId,
    SpecialStatusId, UnitId, UnitRatioId,
};
use wl_domain::RecordId;

use crate::{SqliteBusinessTx, error::sql};

/// A stored id that is not one means the dataset was not written by us.
fn record_id(text: &str) -> Result<RecordId> {
    RecordId::parse(text).map_err(|_| BackendError::DatasetDamaged)
}

impl SqliteBusinessTx<'_> {
    /// The row of `id`, read by `query`, which takes it as its only parameter.
    fn referenced<T>(
        &self,
        query: &str,
        id: RecordId,
        read: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Option<T>> {
        self.connection()
            .query_row(query, params![id.to_string()], read)
            .optional()
            .map_err(sql)
    }
}

impl ReferenceTx for SqliteBusinessTx<'_> {
    fn lineage_id(&mut self) -> Result<RecordId> {
        let text: String = self
            .connection()
            .query_row(
                "SELECT lineage_id FROM dataset_info WHERE id=1",
                [],
                |row| row.get(0),
            )
            .map_err(sql)?;
        record_id(&text)
    }

    fn party(&mut self, id: ClientId) -> Result<Option<PartyRef>> {
        self.referenced(
            "SELECT kind, archived_at IS NOT NULL, default_currency, minimum_fee_minor,
                minimum_fee_scope FROM client WHERE id=?1",
            id.0,
            |row| {
                Ok(PartyRef {
                    kind: row.get(0)?,
                    archived: row.get(1)?,
                    currency: row.get(2)?,
                    minimum_fee: row.get(3)?,
                    minimum_fee_scope: row.get(4)?,
                })
            },
        )
    }

    fn contact_owner(&mut self, id: ContactId) -> Result<Option<(ClientId, bool)>> {
        let found = self.referenced(
            "SELECT client_id, archived_at IS NOT NULL FROM contact WHERE id=?1",
            id.0,
            |row| Ok((row.get::<_, String>(0)?, row.get(1)?)),
        )?;
        found
            .map(|(client, archived)| Ok((ClientId(record_id(&client)?), archived)))
            .transpose()
    }

    fn project_owner(&mut self, id: ProjectId) -> Result<Option<(ClientId, String)>> {
        let found = self.referenced(
            "SELECT client_id, status FROM project WHERE id=?1",
            id.0,
            |row| Ok((row.get::<_, String>(0)?, row.get(1)?)),
        )?;
        found
            .map(|(client, status)| Ok((ClientId(record_id(&client)?), status)))
            .transpose()
    }

    fn service_ref(&mut self, id: ServiceId) -> Result<Option<ServiceRef>> {
        let found = self.referenced(
            "SELECT group_id, archived_at IS NOT NULL FROM service WHERE id=?1",
            id.0,
            |row| Ok((row.get::<_, String>(0)?, row.get(1)?)),
        )?;
        found
            .map(|(group, archived)| {
                let group = ServiceGroupId(record_id(&group)?);
                Ok(ServiceRef { group, archived })
            })
            .transpose()
    }

    fn unit_ref(&mut self, id: UnitId) -> Result<Option<UnitRef>> {
        self.referenced(
            "SELECT kind, name, archived_at IS NOT NULL FROM unit WHERE id=?1",
            id.0,
            |row| {
                Ok(UnitRef {
                    kind: row.get(0)?,
                    name: row.get(1)?,
                    archived: row.get(2)?,
                })
            },
        )
    }

    fn ratio_ref(&mut self, id: UnitRatioId) -> Result<Option<RatioRef>> {
        let found = self.referenced(
            "SELECT from_unit_id, to_unit_id, ratio, archived_at IS NOT NULL
                FROM unit_ratio WHERE id=?1",
            id.0,
            |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get(2)?,
                    row.get(3)?,
                ))
            },
        )?;
        found
            .map(|(from, to, ratio, archived)| {
                Ok(RatioRef {
                    from: UnitId(record_id(&from)?),
                    to: UnitId(record_id(&to)?),
                    ratio,
                    archived,
                })
            })
            .transpose()
    }

    fn special_status_ref(&mut self, id: SpecialStatusId) -> Result<Option<SpecialStatusRef>> {
        self.referenced(
            "SELECT applies_to, archived_at IS NOT NULL FROM special_status WHERE id=?1",
            id.0,
            |row| {
                Ok(SpecialStatusRef {
                    applies_to: row.get(0)?,
                    archived: row.get(1)?,
                })
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use rusqlite::params;
    use wl_application::{
        AuditActor, BusinessStore, BusinessTx, CodeSeries, PartyRef, ReferenceTx,
    };
    use wl_backend_api::{ClientId, ContactId, ProjectId, Result};

    use crate::SqliteBusinessTx;
    use crate::repo::testing::{id, now, store};

    fn code(tx: &mut SqliteBusinessTx<'_>, series: CodeSeries) -> Result<String> {
        let code = tx.allocate_code(series, now(), AuditActor::Gui)?;
        Ok(code.as_str().to_owned())
    }

    /// A client, one of its contacts (archived) and one of its projects.
    fn insert_party(tx: &mut SqliteBusinessTx<'_>) -> Result<()> {
        let client_code = code(tx, CodeSeries::Client)?;
        let project_code = code(tx, CodeSeries::Project)?;
        let database = tx.connection();
        database
            .execute(
                "INSERT INTO client(id, code, display_name, default_currency, created_at,
                    kind, minimum_fee_minor, minimum_fee_scope)
                    VALUES (?1, ?2, 'Synthetic', 'CHF', ?3, 'prospect', 1500, 'job')",
                params![id(10).to_string(), client_code, now().to_rfc3339()],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO contact(id, client_id, name, archived_at, created_at)
                    VALUES (?1, ?2, 'Contact', ?3, ?3)",
                params![id(11).to_string(), id(10).to_string(), now().to_rfc3339()],
            )
            .unwrap();
        database
            .execute(
                "INSERT INTO project(id, code, client_id, name, status, created_at)
                    VALUES (?1, ?2, ?3, 'Project', 'open', ?4)",
                params![
                    id(12).to_string(),
                    project_code,
                    id(10).to_string(),
                    now().to_rfc3339()
                ],
            )
            .unwrap();
        Ok(())
    }

    #[test]
    fn inserted_references_are_returned_and_unknown_ids_are_none() {
        let (_root, store) = store();
        store.write(insert_party).unwrap();

        store
            .read(|tx| {
                assert_eq!(
                    tx.party(ClientId(id(10)))?,
                    Some(PartyRef {
                        kind: "prospect".into(),
                        archived: false,
                        currency: "CHF".into(),
                        minimum_fee: Some(1500),
                        minimum_fee_scope: Some("job".into()),
                    })
                );
                assert_eq!(
                    tx.contact_owner(ContactId(id(11)))?,
                    Some((ClientId(id(10)), true))
                );
                assert_eq!(
                    tx.project_owner(ProjectId(id(12)))?,
                    Some((ClientId(id(10)), "open".into()))
                );
                assert_eq!(tx.party(ClientId(id(99)))?, None);
                assert_eq!(tx.contact_owner(ContactId(id(99)))?, None);
                assert_eq!(tx.project_owner(ProjectId(id(99)))?, None);
                Ok(())
            })
            .unwrap();
    }

    #[test]
    fn the_lineage_id_is_the_one_of_the_dataset_in_every_transaction() {
        let (_root, store) = store();

        let read = store.read(|tx| tx.lineage_id()).unwrap();
        let written = store.write(|tx| tx.lineage_id()).unwrap();

        assert_eq!((read, written), (id(200), id(200)));
    }

    #[test]
    fn project_and_quote_codes_have_their_own_series() {
        let (_root, store) = store();

        let codes = store
            .write(|tx| {
                Ok([
                    code(tx, CodeSeries::Project)?,
                    code(tx, CodeSeries::Quote)?,
                    code(tx, CodeSeries::Project)?,
                ])
            })
            .unwrap();

        assert_eq!(codes, ["PJ-000001", "QT-000001", "PJ-000002"]);
    }
}
