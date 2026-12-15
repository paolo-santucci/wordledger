//! Template rows, listed by code, which is also the keyset key of a page.

use rusqlite::{Row, named_params, params};
use wl_application::{query::Keyset, templates::StoredTemplate};
use wl_backend_api::{LocalizedText, Result, TemplateId, TemplateQuery, TemplateVersionId};

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, document_type, id, optional_id, time, word},
};

const SELECT: &str = "SELECT id, code, doc_type, origin, name_it, name_en,
    derived_from_version_id, created_at, revision FROM tpl_template";

impl SqliteBusinessTx<'_> {
    pub(super) fn template_row(&self, id: TemplateId) -> Result<Option<StoredTemplate>> {
        let query = format!("{SELECT} WHERE id=?1");
        self.fetch_one(&query, [id.0.to_string()], read_template)
    }

    pub(super) fn template_row_by_code(&self, code: &str) -> Result<Option<StoredTemplate>> {
        let query = format!("{SELECT} WHERE code=?1");
        self.fetch_one(&query, [code], read_template)
    }

    pub(super) fn template_page(
        &self,
        query: &TemplateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredTemplate>> {
        // A code is unique, so the id of the position is not needed.
        let list = format!(
            "{SELECT} WHERE (:after IS NULL OR code > :after)
                AND (:doc_type IS NULL OR doc_type = :doc_type)
                ORDER BY code LIMIT :limit"
        );
        self.fetch_all(
            &list,
            named_params! {
                ":after": after.map(|after| after.key.as_str()),
                ":doc_type": query.doc_type.map(|kind| kind.code()),
                ":limit": limit,
            },
            read_template,
        )
    }

    pub(super) fn add_template(&self, template: &StoredTemplate) -> Result<()> {
        self.exec(
            "INSERT INTO tpl_template(id, code, doc_type, origin, name_it, name_en,
                    derived_from_version_id, created_at, revision)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                template.id.0.to_string(),
                template.code,
                template.doc_type.code(),
                template.origin.word(),
                template.name.it,
                template.name.en,
                template.derived_from.map(|version| version.0.to_string()),
                template.created_at.to_rfc3339(),
                template.revision,
            ],
        )?;
        Ok(())
    }

    /// The code, type and origin of a template never change.
    pub(super) fn change_template(&self, template: &StoredTemplate) -> Result<()> {
        self.exec_existing(
            "UPDATE tpl_template SET name_it=?2, name_en=?3, derived_from_version_id=?4,
                revision=?5 WHERE id=?1",
            params![
                template.id.0.to_string(),
                template.name.it,
                template.name.en,
                template.derived_from.map(|version| version.0.to_string()),
                template.revision,
            ],
        )
    }
}

fn read_template(row: &Row<'_>) -> Result<StoredTemplate> {
    Ok(StoredTemplate {
        id: TemplateId(id(row, 0)?),
        code: column(row, 1)?,
        doc_type: document_type(row, 2)?,
        origin: word(row, 3)?,
        name: LocalizedText {
            it: column(row, 4)?,
            en: column(row, 5)?,
        },
        derived_from: optional_id(row, 6)?.map(TemplateVersionId),
        created_at: time(row, 7)?,
        revision: column(row, 8)?,
    })
}
