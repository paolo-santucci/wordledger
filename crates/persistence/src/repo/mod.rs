//! One repository per application store port, all on [`crate::SqliteBusinessTx`].

mod crm;
mod documents;
mod files;
mod finance;
mod idempotency;
mod knowledge;
mod list_query;
mod migration;
mod pricing;
mod proposals;
mod quotes;
mod reference;
mod reminders;
mod row;
mod settings;
mod templates;
mod time;
mod transfer;
mod views;
mod work;

/// A registered schema-4 store on a temporary profile.
#[cfg(test)]
pub(crate) mod testing {
    use std::fs;

    use wl_application::{
        Activation, AuditActor, DatasetFiles, DatasetLocation, DatasetOrigin, NewDatasetInfo,
        ProfileCatalog,
    };
    use wl_domain::{RecordId, UtcTimestamp};

    use crate::{SqliteBusinessStore, SqliteDatasetFiles, SqliteProfileCatalog};

    pub(crate) fn id(byte: u8) -> RecordId {
        RecordId::from_bytes([byte; 16])
    }

    pub(crate) fn now() -> UtcTimestamp {
        UtcTimestamp::parse_rfc3339("2026-12-12T10:00:00.000Z").unwrap()
    }

    /// The store lives as long as the returned directory. Its lineage is `id(200)`.
    pub(crate) fn store() -> (tempfile::TempDir, SqliteBusinessStore) {
        let root = tempfile::tempdir().unwrap();
        let catalog = SqliteProfileCatalog::new(root.path());
        catalog.prepare().unwrap();
        let location = DatasetLocation::new(root.path().join("datasets").join(id(1).to_string()));
        fs::create_dir_all(location.directory()).unwrap();
        let info = NewDatasetInfo {
            lineage_id: id(200),
            synthetic: true,
            created_at: now(),
            created_by_version: "9.9.9".into(),
            actor: AuditActor::Gui,
        };
        SqliteDatasetFiles.create(&location, info).unwrap();
        catalog
            .register_and_activate(Activation {
                instance: id(1),
                location,
                lineage_id: id(200),
                synthetic: true,
                origin: DatasetOrigin::Created,
                epoch: 1,
                activated_at: now(),
                replaced: None,
                staged_restore: None,
            })
            .unwrap();
        let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(root.path()));
        (root, store)
    }
}
