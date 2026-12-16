//! Template defaults, one per scope and document type, and legacy sources.

use rusqlite::{Row, params};
use wl_application::templates::{StoredDefault, StoredLegacySource};
use wl_backend_api::{
    ClientId, DefaultScope, DocumentType, LegacySourceId, Result, TemplateId, TemplateVersionId,
};

use crate::{
    SqliteBusinessTx,
    repo::row::{Word, column, document_type, id, optional_id, time, word},
};

/// `global:<type>` or `client:<id>:<type>`, as the schema checks it.
fn scope_key(scope: DefaultScope, doc_type: DocumentType) -> String {
    match scope {
        DefaultScope::Global => format!("global:{}", doc_type.code()),
        DefaultScope::Client(client) => format!("client:{}:{}", client.0, doc_type.code()),
    }
}

impl SqliteBusinessTx<'_> {
    pub(super) fn default_row(
        &self,
        scope: DefaultScope,
        doc_type: DocumentType,
    ) -> Result<Option<StoredDefault>> {
        self.fetch_one(
            "SELECT id, client_id, doc_type, template_id, version_id, created_at, revision
                FROM tpl_default WHERE scope_key=?1",
            [scope_key(scope, doc_type)],
            read_default,
        )
    }

    pub(super) fn put_default(&self, default: &StoredDefault) -> Result<()> {
        let client = match default.scope {
            DefaultScope::Global => None,
            DefaultScope::Client(client) => Some(client.0.to_string()),
        };
        self.exec(
            "INSERT INTO tpl_default(id, scope_key, doc_type, client_id, template_id, version_id,
                    created_at, revision)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(scope_key) DO UPDATE SET id=excluded.id,
                    template_id=excluded.template_id, version_id=excluded.version_id,
                    created_at=excluded.created_at, revision=excluded.revision",
            params![
                default.id.to_string(),
                scope_key(default.scope, default.doc_type),
                default.doc_type.code(),
                client,
                default.template.0.to_string(),
                default.version.map(|version| version.0.to_string()),
                default.created_at.to_rfc3339(),
                default.revision,
            ],
        )?;
        Ok(())
    }

    /// Removing an absent default changes nothing.
    pub(super) fn remove_default(&self, scope: DefaultScope, doc_type: DocumentType) -> Result<()> {
        self.exec(
            "DELETE FROM tpl_default WHERE scope_key=?1",
            [scope_key(scope, doc_type)],
        )?;
        Ok(())
    }

    pub(super) fn legacy_row(&self, id: LegacySourceId) -> Result<Option<StoredLegacySource>> {
        self.fetch_one(
            "SELECT id, kind, original_name, sha256, mapped_template_id, created_at
                FROM tpl_legacy_source WHERE id=?1",
            [id.0.to_string()],
            read_legacy,
        )
    }

    pub(super) fn add_legacy(&self, source: &StoredLegacySource) -> Result<()> {
        self.exec(
            "INSERT INTO tpl_legacy_source(id, kind, original_name, sha256, mapped_template_id,
                    created_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
            params![
                source.id.0.to_string(),
                source.kind.word(),
                source.original_name,
                source.sha256,
                source
                    .mapped_template
                    .map(|template| template.0.to_string()),
                source.created_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    pub(super) fn map_legacy(&self, id: LegacySourceId, template: TemplateId) -> Result<()> {
        self.exec_existing(
            "UPDATE tpl_legacy_source SET mapped_template_id=?2 WHERE id=?1",
            params![id.0.to_string(), template.0.to_string()],
        )
    }
}

fn read_default(row: &Row<'_>) -> Result<StoredDefault> {
    Ok(StoredDefault {
        id: id(row, 0)?,
        scope: optional_id(row, 1)?.map_or(DefaultScope::Global, |client| {
            DefaultScope::Client(ClientId(client))
        }),
        doc_type: document_type(row, 2)?,
        template: TemplateId(id(row, 3)?),
        version: optional_id(row, 4)?.map(TemplateVersionId),
        created_at: time(row, 5)?,
        revision: column(row, 6)?,
    })
}

fn read_legacy(row: &Row<'_>) -> Result<StoredLegacySource> {
    Ok(StoredLegacySource {
        id: LegacySourceId(id(row, 0)?),
        kind: word(row, 1)?,
        original_name: column(row, 2)?,
        sha256: column(row, 3)?,
        mapped_template: optional_id(row, 4)?.map(TemplateId),
        created_at: time(row, 5)?,
    })
}
