//! The document and file settings of one profile (AD-04, AD-13). They are not
//! archived. The registry has no upgrade runner, so their table is added by the
//! first write, and a registry without it holds the defaults.

use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, params};
use wl_application::files::ProfileSettings;
use wl_backend_api::{BackendError, FormatRegion, Result};

use super::SqliteProfileCatalog;
use crate::{error::sql, migrations::REGISTRY_VERSION};

const BUSINESS_ROOT: &str = "business_root";
const VALIDATOR_PATH: &str = "validator_path";
const CREATE_FOLDERS: &str = "create_folders_on_record_creation";

const CREATE_TABLE: &str =
    "CREATE TABLE IF NOT EXISTS profile_setting(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT";

impl ProfileSettings for SqliteProfileCatalog {
    fn business_root(&self) -> Result<Option<PathBuf>> {
        Ok(self.setting(BUSINESS_ROOT)?.map(PathBuf::from))
    }

    fn set_business_root(&self, root: &Path) -> Result<()> {
        self.set_setting(BUSINESS_ROOT, Some(absolute_text(root)?))
    }

    fn validator_path(&self) -> Result<Option<PathBuf>> {
        Ok(self.setting(VALIDATOR_PATH)?.map(PathBuf::from))
    }

    fn set_validator_path(&self, executable: Option<&Path>) -> Result<()> {
        let text = executable.map(absolute_text).transpose()?;
        self.set_setting(VALIDATOR_PATH, text)
    }

    /// Off until the owner turns it on.
    fn create_folders_on_record_creation(&self) -> Result<bool> {
        match self.setting(CREATE_FOLDERS)?.as_deref() {
            None | Some("0") => Ok(false),
            Some("1") => Ok(true),
            Some(_) => Err(BackendError::DatasetDamaged),
        }
    }

    fn set_create_folders_on_record_creation(&self, create: bool) -> Result<()> {
        self.set_setting(CREATE_FOLDERS, Some(if create { "1" } else { "0" }))
    }
}

/// Only an absolute UTF-8 path can be stored.
fn absolute_text(path: &Path) -> Result<&str> {
    path.to_str()
        .filter(|_| path.is_absolute())
        .ok_or(BackendError::InvalidValue)
}

fn has_table(database: &Connection) -> Result<bool> {
    database
        .query_row(
            "SELECT count(*) FROM sqlite_master WHERE type='table' AND name='profile_setting'",
            [],
            |row| row.get(0),
        )
        .map_err(sql)
}

impl SqliteProfileCatalog {
    /// The regional format of the profile: `it` until one is set. A registry
    /// written before the setting existed holds the default.
    pub fn format_region(&self) -> Result<FormatRegion> {
        let code = self.read(|database| {
            let version: i64 = database
                .query_row("PRAGMA user_version", [], |row| row.get(0))
                .map_err(sql)?;
            if version < REGISTRY_VERSION {
                return Ok(None);
            }
            database
                .query_row(
                    "SELECT format_region FROM backup_settings WHERE id=1",
                    [],
                    |row| row.get::<_, String>(0),
                )
                .optional()
                .map_err(sql)
        })?;
        match code {
            None => Ok(FormatRegion::default()),
            Some(code) => FormatRegion::from_code(&code).ok_or(BackendError::DatasetDamaged),
        }
    }

    /// Writes only the region: the language, backup settings and every business
    /// record keep their values.
    pub fn set_format_region(&self, region: FormatRegion) -> Result<()> {
        self.write(|transaction| {
            transaction
                .execute(
                    "INSERT INTO backup_settings(id, encryption, onboarding, format_region, revision)
                        VALUES (1, 'unset', 'not_started', ?1, 0)
                        ON CONFLICT(id) DO UPDATE SET format_region = excluded.format_region",
                    [region.code()],
                )
                .map_err(sql)?;
            Ok(())
        })
    }

    fn setting(&self, key: &str) -> Result<Option<String>> {
        self.read(|database| {
            if !has_table(database)? {
                return Ok(None);
            }
            database
                .query_row(
                    "SELECT value FROM profile_setting WHERE key=?1",
                    [key],
                    |row| row.get(0),
                )
                .optional()
                .map_err(sql)
        })
    }

    /// `None` removes the setting.
    fn set_setting(&self, key: &str, value: Option<&str>) -> Result<()> {
        self.write(|transaction| {
            transaction.execute(CREATE_TABLE, []).map_err(sql)?;
            match value {
                Some(value) => transaction.execute(
                    "INSERT INTO profile_setting(key, value) VALUES (?1, ?2)
                        ON CONFLICT(key) DO UPDATE SET value=excluded.value",
                    params![key, value],
                ),
                None => transaction.execute("DELETE FROM profile_setting WHERE key=?1", [key]),
            }
            .map_err(sql)?;
            Ok(())
        })
    }
}
