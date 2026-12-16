//! Template versions and their files. A published version and every version of
//! a built-in template are refused by name before the schema would refuse them.

use rusqlite::{Row, params};
use wl_application::templates::{StoredTemplateFile, StoredTemplateVersion};
use wl_backend_api::{
    BackendError, Language, Result, TemplateId, TemplateOrigin, TemplateVersionId, VersionState,
    VirtualPath,
};

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, id, optional_id, optional_time, time, word},
};

const SELECT: &str = "SELECT id, template_id, version_no, state, schema_major, languages,
    parent_version_id, published_at, created_at, revision FROM tpl_version";

const INSERT_FILE: &str = "INSERT INTO tpl_version_file(version_id, path, role, sha256, byte_len)
    VALUES (?1, ?2, ?3, ?4, ?5)";

impl SqliteBusinessTx<'_> {
    pub(super) fn version_row(
        &self,
        id: TemplateVersionId,
    ) -> Result<Option<StoredTemplateVersion>> {
        let query = format!("{SELECT} WHERE id=?1");
        self.fetch_one(&query, [id.0.to_string()], read_version)
    }

    pub(super) fn version_rows(&self, template: TemplateId) -> Result<Vec<StoredTemplateVersion>> {
        let query = format!("{SELECT} WHERE template_id=?1 ORDER BY version_no");
        self.fetch_all(&query, [template.0.to_string()], read_version)
    }

    /// The files go first: the schema refuses a file added to a published
    /// version, and a built-in one is published from the start.
    pub(super) fn add_version(
        &mut self,
        version: &StoredTemplateVersion,
        files: &[StoredTemplateFile],
    ) -> Result<()> {
        if self.version_row(version.id)?.is_some() {
            self.writable(version.id)?;
        }
        if version.state == VersionState::Draft && self.is_builtin(version.template)? {
            return Err(BackendError::TemplateBuiltin);
        }
        self.atomically(|database| {
            for file in files {
                database
                    .execute(INSERT_FILE, file_parameters(version.id, file)?)
                    .map_err(crate::error::sql)?;
            }
            database
                .execute(
                    "INSERT INTO tpl_version(id, template_id, version_no, state, schema_major,
                            languages, parent_version_id, published_at, created_at, revision)
                        VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
                    params![
                        version.id.0.to_string(),
                        version.template.0.to_string(),
                        version.version_no,
                        version.state.word(),
                        version.schema_major,
                        join(&version.languages),
                        version.parent.map(|parent| parent.0.to_string()),
                        version.published_at.map(|at| at.to_rfc3339()),
                        version.created_at.to_rfc3339(),
                        version.revision,
                    ],
                )
                .map_err(crate::error::sql)?;
            Ok(())
        })
    }

    pub(super) fn change_version(&self, version: &StoredTemplateVersion) -> Result<()> {
        self.writable(version.id)?;
        self.exec_existing(
            "UPDATE tpl_version SET state=?2, schema_major=?3, languages=?4, parent_version_id=?5,
                published_at=?6, revision=?7 WHERE id=?1",
            params![
                version.id.0.to_string(),
                version.state.word(),
                version.schema_major,
                join(&version.languages),
                version.parent.map(|parent| parent.0.to_string()),
                version.published_at.map(|at| at.to_rfc3339()),
                version.revision,
            ],
        )
    }

    pub(super) fn remove_draft(&mut self, draft: TemplateVersionId) -> Result<()> {
        self.writable(draft)?;
        self.atomically(|database| {
            for statement in [
                "DELETE FROM tpl_version_file WHERE version_id=?1",
                "DELETE FROM tpl_version WHERE id=?1",
            ] {
                database
                    .execute(statement, [draft.0.to_string()])
                    .map_err(crate::error::sql)?;
            }
            Ok(())
        })
    }

    pub(super) fn file_rows(&self, version: TemplateVersionId) -> Result<Vec<StoredTemplateFile>> {
        self.fetch_all(
            "SELECT path, role, sha256, byte_len FROM tpl_version_file
                WHERE version_id=?1 ORDER BY path",
            [version.0.to_string()],
            read_file,
        )
    }

    pub(super) fn put_file(
        &self,
        draft: TemplateVersionId,
        file: &StoredTemplateFile,
    ) -> Result<()> {
        self.writable(draft)?;
        let upsert = format!(
            "{INSERT_FILE} ON CONFLICT(version_id, path) DO UPDATE SET role=excluded.role,
                sha256=excluded.sha256, byte_len=excluded.byte_len"
        );
        self.exec(&upsert, file_parameters(draft, file)?)?;
        Ok(())
    }

    pub(super) fn remove_file(&self, draft: TemplateVersionId, path: &VirtualPath) -> Result<()> {
        self.writable(draft)?;
        self.exec_existing(
            "DELETE FROM tpl_version_file WHERE version_id=?1 AND path=?2",
            params![draft.0.to_string(), path.0],
        )
    }

    fn is_builtin(&self, template: TemplateId) -> Result<bool> {
        Ok(self
            .template_row(template)?
            .is_some_and(|row| row.origin == TemplateOrigin::Builtin))
    }

    /// An existing draft; a published version is immutable.
    fn writable(&self, id: TemplateVersionId) -> Result<()> {
        let version = self.version_row(id)?.ok_or(BackendError::NotFound)?;
        if version.state == VersionState::Draft {
            return Ok(());
        }
        Err(if self.is_builtin(version.template)? {
            BackendError::TemplateBuiltin
        } else {
            BackendError::TemplateImmutable
        })
    }
}

/// The parameters of [`INSERT_FILE`].
fn file_parameters(
    version: TemplateVersionId,
    file: &StoredTemplateFile,
) -> Result<(String, &str, &'static str, &str, i64)> {
    Ok((
        version.0.to_string(),
        &file.path.0,
        file.role.word(),
        &file.sha256,
        i64::try_from(file.byte_len).map_err(|_| BackendError::InvalidValue)?,
    ))
}

/// The stored form of a language list, such as `it,en`.
fn join(languages: &[Language]) -> String {
    let words: Vec<_> = languages.iter().map(|language| language.word()).collect();
    words.join(",")
}

fn read_version(row: &Row<'_>) -> Result<StoredTemplateVersion> {
    let count =
        |index| u32::try_from(column::<i64>(row, index)?).map_err(|_| BackendError::DatasetDamaged);
    Ok(StoredTemplateVersion {
        id: TemplateVersionId(id(row, 0)?),
        template: TemplateId(id(row, 1)?),
        version_no: count(2)?,
        state: word(row, 3)?,
        schema_major: count(4)?,
        languages: column::<String>(row, 5)?
            .split(',')
            .map(Word::from_word)
            .collect::<Result<_>>()?,
        parent: optional_id(row, 6)?.map(TemplateVersionId),
        published_at: optional_time(row, 7)?,
        created_at: time(row, 8)?,
        revision: column(row, 9)?,
    })
}

fn read_file(row: &Row<'_>) -> Result<StoredTemplateFile> {
    Ok(StoredTemplateFile {
        path: VirtualPath(column(row, 0)?),
        role: word(row, 1)?,
        sha256: column(row, 2)?,
        byte_len: u64::try_from(column::<i64>(row, 3)?)
            .map_err(|_| BackendError::DatasetDamaged)?,
    })
}
