//! Rendered documents: inserted once, listed newest first. The keyset key of a
//! page is the creation timestamp, ties broken by id.

use rusqlite::{Row, named_params, params};
use serde_json::Value;
use wl_application::{
    documents::{RecordKey, RenditionTx, StoredRendition, StoredValidation},
    query::Keyset,
};
use wl_backend_api::{
    BackendError, DocumentQuery, RenderDiagnostic, RenditionId, RenditionRole, Result,
    TemplateVersionId,
};

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, document_type, id, optional_id, record_kind, time, word},
};

const SELECT: &str = "SELECT id, record_kind, record_id, doc_type, role, facts_id,
    snapshot_sha256, template_version_id, language, format, choice, pdf_sha256, bundle_sha256,
    page_count, compiler, fonts_sha256, validation, validator_tool, validator_version,
    validation_profile, report_sha256, warnings, journal_id, created_at FROM doc_rendition";

impl RenditionTx for SqliteBusinessTx<'_> {
    fn rendition(&mut self, id: RenditionId) -> Result<Option<StoredRendition>> {
        self.fetch_one(
            &format!("{SELECT} WHERE id=?1"),
            [id.0.to_string()],
            read_rendition,
        )
    }

    fn list_renditions(
        &mut self,
        query: &DocumentQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredRendition>> {
        let list = format!(
            "{SELECT} WHERE (:after_key IS NULL OR (created_at, id) < (:after_key, :after_id))
                AND (:kind IS NULL OR record_kind = :kind)
                AND (:record IS NULL OR record_id = :record)
                AND (:doc_type IS NULL OR doc_type = :doc_type)
                AND (:role IS NULL OR role = :role)
                ORDER BY created_at DESC, id DESC LIMIT :limit"
        );
        self.fetch_all(
            &list,
            named_params! {
                ":after_key": after.map(|after| after.key.as_str()),
                ":after_id": after.map(|after| after.id.to_string()),
                ":kind": query.record.as_ref().map(|record| record.kind.code()),
                ":record": query.record.as_ref().map(|record| record.id.to_string()),
                ":doc_type": query.doc_type.map(|kind| kind.code()),
                ":role": query.role.map(Word::word),
                ":limit": limit,
            },
            read_rendition,
        )
    }

    fn original_of(&mut self, record: RecordKey) -> Result<Option<StoredRendition>> {
        self.fetch_one(
            &format!("{SELECT} WHERE record_kind=?1 AND record_id=?2 AND role='original'"),
            params![record.kind.code(), record.id.to_string()],
            read_rendition,
        )
    }

    fn version_is_used(&mut self, version: TemplateVersionId) -> Result<bool> {
        let used = self.fetch_one(
            "SELECT 1 FROM doc_rendition WHERE template_version_id=?1 LIMIT 1",
            [version.0.to_string()],
            |_| Ok(()),
        )?;
        Ok(used.is_some())
    }

    fn insert_rendition(&mut self, rendition: &StoredRendition) -> Result<()> {
        if rendition.role == RenditionRole::Original
            && self.original_of(rendition.record)?.is_some()
        {
            return Err(BackendError::OriginalExists);
        }
        let validation = &rendition.validation;
        let warnings =
            serde_json::to_string(&rendition.warnings).map_err(|_| BackendError::Storage)?;
        self.exec(
            "INSERT INTO doc_rendition(id, record_kind, record_id, doc_type, role, facts_id,
                    snapshot_sha256, template_version_id, language, format, choice, pdf_sha256,
                    bundle_sha256, page_count, compiler, fonts_sha256, validation, validator_tool,
                    validator_version, validation_profile, report_sha256, warnings, journal_id,
                    created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16,
                    ?17, ?18, ?19, ?20, ?21, ?22, ?23, ?24)",
            params![
                rendition.id.0.to_string(),
                rendition.record.kind.code(),
                rendition.record.id.to_string(),
                rendition.doc_type.code(),
                rendition.role.word(),
                rendition.facts.map(|id| id.to_string()),
                rendition.snapshot_sha256,
                rendition.template_version.0.to_string(),
                rendition.language.word(),
                rendition.format.word(),
                rendition.choice.word(),
                rendition.pdf_sha256,
                rendition.bundle_sha256,
                rendition.page_count,
                rendition.compiler,
                rendition.fonts_sha256,
                validation.state.word(),
                validation.tool,
                validation.version,
                validation.profile,
                validation.report_sha256,
                warnings,
                rendition.journal.map(|id| id.to_string()),
                rendition.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }
}

fn read_rendition(row: &Row<'_>) -> Result<StoredRendition> {
    Ok(StoredRendition {
        id: RenditionId(id(row, 0)?),
        record: RecordKey {
            kind: record_kind(row, 1)?,
            id: id(row, 2)?,
        },
        doc_type: document_type(row, 3)?,
        role: word(row, 4)?,
        facts: optional_id(row, 5)?,
        snapshot_sha256: column(row, 6)?,
        template_version: TemplateVersionId(id(row, 7)?),
        language: word(row, 8)?,
        format: word(row, 9)?,
        choice: word(row, 10)?,
        pdf_sha256: column(row, 11)?,
        bundle_sha256: column(row, 12)?,
        page_count: u32::try_from(column::<i64>(row, 13)?)
            .map_err(|_| BackendError::DatasetDamaged)?,
        compiler: column(row, 14)?,
        fonts_sha256: column(row, 15)?,
        validation: StoredValidation {
            state: word(row, 16)?,
            tool: column(row, 17)?,
            version: column(row, 18)?,
            profile: column(row, 19)?,
            report_sha256: column(row, 20)?,
        },
        warnings: read_warnings(&column::<String>(row, 21)?)?,
        journal: optional_id(row, 22)?,
        created_at: time(row, 23)?,
    })
}

/// The stored JSON of [`RenderDiagnostic`], which only serializes itself.
fn read_warnings(json: &str) -> Result<Vec<RenderDiagnostic>> {
    let values: Vec<Value> =
        serde_json::from_str(json).map_err(|_| BackendError::DatasetDamaged)?;
    values.iter().map(read_warning).collect()
}

fn read_warning(value: &Value) -> Result<RenderDiagnostic> {
    let text = |key: &str| value[key].as_str().map(str::to_owned);
    let number = |key: &str| value[key].as_u64().and_then(|n| u32::try_from(n).ok());
    Ok(RenderDiagnostic {
        severity: Word::from_word(value["severity"].as_str().unwrap_or_default())?,
        path: text("path"),
        line: number("line"),
        column: number("column"),
        message: text("message").ok_or(BackendError::DatasetDamaged)?,
    })
}
