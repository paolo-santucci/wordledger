//! The template library: templates, their versions and files, defaults and
//! legacy sources. A write the schema would refuse is named before it is made.

mod library;
mod settings;
mod versions;

use wl_application::query::Keyset;
use wl_application::templates::{
    StoredDefault, StoredLegacySource, StoredTemplate, StoredTemplateFile, StoredTemplateVersion,
    TemplateTx,
};
use wl_backend_api::{
    DefaultScope, DocumentType, LegacySourceId, Result, TemplateId, TemplateQuery,
    TemplateVersionId, VirtualPath,
};

use crate::SqliteBusinessTx;

impl TemplateTx for SqliteBusinessTx<'_> {
    fn template(&mut self, id: TemplateId) -> Result<Option<StoredTemplate>> {
        self.template_row(id)
    }

    fn template_by_code(&mut self, code: &str) -> Result<Option<StoredTemplate>> {
        self.template_row_by_code(code)
    }

    fn list_templates(
        &mut self,
        query: &TemplateQuery,
        after: Option<&Keyset>,
        limit: u16,
    ) -> Result<Vec<StoredTemplate>> {
        self.template_page(query, after, limit)
    }

    fn insert_template(&mut self, template: &StoredTemplate) -> Result<()> {
        self.add_template(template)
    }

    fn update_template(&mut self, template: &StoredTemplate) -> Result<()> {
        self.change_template(template)
    }

    fn version(&mut self, id: TemplateVersionId) -> Result<Option<StoredTemplateVersion>> {
        self.version_row(id)
    }

    fn versions_of(&mut self, template: TemplateId) -> Result<Vec<StoredTemplateVersion>> {
        self.version_rows(template)
    }

    fn insert_version(
        &mut self,
        version: &StoredTemplateVersion,
        files: &[StoredTemplateFile],
    ) -> Result<()> {
        self.add_version(version, files)
    }

    fn update_version(&mut self, version: &StoredTemplateVersion) -> Result<()> {
        self.change_version(version)
    }

    fn delete_draft(&mut self, id: TemplateVersionId) -> Result<()> {
        self.remove_draft(id)
    }

    fn version_files(&mut self, id: TemplateVersionId) -> Result<Vec<StoredTemplateFile>> {
        self.file_rows(id)
    }

    fn put_version_file(
        &mut self,
        draft: TemplateVersionId,
        file: &StoredTemplateFile,
    ) -> Result<()> {
        self.put_file(draft, file)
    }

    fn remove_version_file(&mut self, draft: TemplateVersionId, path: &VirtualPath) -> Result<()> {
        self.remove_file(draft, path)
    }

    fn default_for(
        &mut self,
        scope: DefaultScope,
        doc_type: DocumentType,
    ) -> Result<Option<StoredDefault>> {
        self.default_row(scope, doc_type)
    }

    fn save_default(&mut self, default: &StoredDefault) -> Result<()> {
        self.put_default(default)
    }

    fn delete_default(&mut self, scope: DefaultScope, doc_type: DocumentType) -> Result<()> {
        self.remove_default(scope, doc_type)
    }

    fn legacy_source(&mut self, id: LegacySourceId) -> Result<Option<StoredLegacySource>> {
        self.legacy_row(id)
    }

    fn insert_legacy_source(&mut self, source: &StoredLegacySource) -> Result<()> {
        self.add_legacy(source)
    }

    fn set_legacy_mapping(&mut self, id: LegacySourceId, template: TemplateId) -> Result<()> {
        self.map_legacy(id, template)
    }
}
