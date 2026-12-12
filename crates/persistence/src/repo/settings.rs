//! The one row of business settings.

use rusqlite::params;
use wl_application::{SettingsTx, StoredSettings};
use wl_backend_api::Result;

use crate::{SqliteBusinessTx, error::sql};

impl SettingsTx for SqliteBusinessTx<'_> {
    fn business_settings(&mut self) -> Result<StoredSettings> {
        self.connection()
            .query_row(
                "SELECT workflow_mode, default_currency, revision FROM business_setting WHERE id=1",
                [],
                |row| {
                    Ok(StoredSettings {
                        workflow_mode: row.get(0)?,
                        default_currency: row.get(1)?,
                        revision: row.get(2)?,
                    })
                },
            )
            .map_err(sql)
    }

    fn update_business_settings(&mut self, settings: &StoredSettings) -> Result<()> {
        self.connection()
            .execute(
                "UPDATE business_setting SET workflow_mode=?1, default_currency=?2, revision=?3
                    WHERE id=1",
                params![
                    settings.workflow_mode,
                    settings.default_currency,
                    settings.revision
                ],
            )
            .map_err(sql)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use wl_application::{BusinessStore, SettingsTx, StoredSettings};

    use crate::repo::testing::store;

    #[test]
    fn a_new_dataset_is_mixed_in_euro_and_an_update_advances_the_revision() {
        let (_root, store) = store();
        let initial = StoredSettings {
            workflow_mode: "mixed".into(),
            default_currency: "EUR".into(),
            revision: 0,
        };
        assert_eq!(store.read(|tx| tx.business_settings()), Ok(initial));

        let changed = StoredSettings {
            workflow_mode: "project".into(),
            default_currency: "CHF".into(),
            revision: 1,
        };
        store
            .write(|tx| tx.update_business_settings(&changed))
            .unwrap();

        assert_eq!(store.read(|tx| tx.business_settings()), Ok(changed));
    }
}
