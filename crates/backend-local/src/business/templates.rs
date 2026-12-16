//! The template contract over the local profile (AD-14). Reads are part of the
//! external contract, under the caller's policy; every change belongs to the
//! graphical composition.

use wl_backend_api::{
    CancelToken, CheckReport, Checkout, ClientId, DefaultChoice, DefaultScope, DefaultView,
    DocumentType, DraftFile, FileChoice, HighlightSpan, ImportReport, Language, LegacyKind,
    LegacyMappingReport, LegacySourceId, LegacySourceView, LocalizedText, OperationId, Page,
    ParamValues, ReloadReport, Resolution, Result, TemplateAdmin, TemplateBackend, TemplateId,
    TemplateQuery, TemplateRow, TemplateVersionId, TemplateVersionView, TemplateView,
    UserChosenPath, VariableReference, VirtualPath,
};

use super::documents::composed;
use crate::{GuiBackend, LocalBackend};

macro_rules! compose_templates {
    ($backend:ty) => {
        impl TemplateBackend for $backend {
            fn template_list(&self, q: &TemplateQuery) -> Result<Page<TemplateRow>> {
                composed(self.local(), OperationId::TemplateList, |run, adapters| {
                    adapters.library()?.list(run, q)
                })
            }

            fn template_get(&self, id: TemplateId) -> Result<TemplateView> {
                composed(self.local(), OperationId::TemplateGet, |run, adapters| {
                    adapters.library()?.get(run, id)
                })
            }

            fn template_resolve(
                &self,
                doc_type: DocumentType,
                client: Option<ClientId>,
                language: Language,
            ) -> Result<Resolution> {
                composed(
                    self.local(),
                    OperationId::TemplateResolve,
                    |run, adapters| {
                        let library = adapters.library()?;
                        library.resolve_default(run, doc_type, client, language)
                    },
                )
            }

            fn template_variables(&self, doc_type: DocumentType) -> Result<VariableReference> {
                let op = OperationId::TemplateVariables;
                composed(self.local(), op, |run, adapters| {
                    adapters.library()?.variables(run, doc_type)
                })
            }
        }
    };
}

compose_templates!(LocalBackend);
compose_templates!(GuiBackend);

impl TemplateAdmin for GuiBackend {
    fn template_derive(
        &self,
        from: TemplateVersionId,
        name: LocalizedText,
    ) -> Result<TemplateVersionView> {
        composed(
            self.local(),
            OperationId::TemplateDerive,
            |run, adapters| adapters.library()?.derive(run, from, name),
        )
    }

    fn template_customize(
        &self,
        from: TemplateVersionId,
        params: &ParamValues,
    ) -> Result<TemplateVersionView> {
        let op = OperationId::TemplateCustomize;
        composed(self.local(), op, |run, adapters| {
            adapters.library()?.customize(run, from, params)
        })
    }

    fn template_draft_file_get(
        &self,
        draft: TemplateVersionId,
        path: &VirtualPath,
    ) -> Result<DraftFile> {
        let op = OperationId::TemplateDraftFileGet;
        composed(self.local(), op, |run, adapters| {
            adapters.library()?.draft_file_get(run, draft, path)
        })
    }

    fn template_draft_file_put(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
        path: &VirtualPath,
        text: &str,
    ) -> Result<TemplateVersionView> {
        let op = OperationId::TemplateDraftFilePut;
        composed(self.local(), op, |run, adapters| {
            let library = adapters.library()?;
            library.draft_file_put(run, draft, expected_revision, path, text)
        })
    }

    fn template_highlight(&self, text: &str) -> Result<Vec<HighlightSpan>> {
        let op = OperationId::TemplateHighlight;
        composed(self.local(), op, |run, adapters| {
            adapters.library()?.highlight(run, text)
        })
    }

    fn template_check(
        &self,
        version: TemplateVersionId,
        cancel: &CancelToken,
    ) -> Result<CheckReport> {
        composed(self.local(), OperationId::TemplateCheck, |run, adapters| {
            adapters.library()?.check(run, version, cancel)
        })
    }

    fn template_checkout(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<Checkout> {
        let op = OperationId::TemplateCheckout;
        composed(self.local(), op, |run, adapters| {
            adapters.library()?.checkout(run, draft, expected_revision)
        })
    }

    fn template_reload(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
        choices: &[FileChoice],
    ) -> Result<ReloadReport> {
        composed(
            self.local(),
            OperationId::TemplateReload,
            |run, adapters| {
                let library = adapters.library()?;
                library.reload(run, draft, expected_revision, choices)
            },
        )
    }

    fn template_promote(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
        cancel: &CancelToken,
    ) -> Result<TemplateVersionView> {
        let op = OperationId::TemplatePromote;
        composed(self.local(), op, |run, adapters| {
            let library = adapters.library()?;
            library.promote(run, draft, expected_revision, cancel)
        })
    }

    fn template_discard_draft(
        &self,
        draft: TemplateVersionId,
        expected_revision: i64,
    ) -> Result<()> {
        let op = OperationId::TemplateDiscardDraft;
        composed(self.local(), op, |run, adapters| {
            let library = adapters.library()?;
            library.discard_draft(run, draft, expected_revision)
        })
    }

    fn template_set_default(
        &self,
        scope: DefaultScope,
        doc_type: DocumentType,
        choice: Option<DefaultChoice>,
        expected_revision: Option<i64>,
    ) -> Result<DefaultView> {
        let op = OperationId::TemplateSetDefault;
        composed(self.local(), op, |run, adapters| {
            let library = adapters.library()?;
            library.set_default(run, scope, doc_type, choice, expected_revision)
        })
    }

    fn template_import(&self, zip: &UserChosenPath, cancel: &CancelToken) -> Result<ImportReport> {
        composed(
            self.local(),
            OperationId::TemplateImport,
            |run, adapters| adapters.library()?.import(run, zip, cancel),
        )
    }

    fn template_export(&self, version: TemplateVersionId, target: &UserChosenPath) -> Result<()> {
        composed(
            self.local(),
            OperationId::TemplateExport,
            |run, adapters| adapters.library()?.export(run, version, target),
        )
    }

    fn legacy_catalogue(&self, rtf: &UserChosenPath, kind: LegacyKind) -> Result<LegacySourceView> {
        let op = OperationId::LegacyCatalogue;
        composed(self.local(), op, |run, adapters| {
            adapters.library()?.catalogue_legacy(run, rtf, kind)
        })
    }

    fn legacy_map(&self, source: LegacySourceId) -> Result<LegacyMappingReport> {
        composed(self.local(), OperationId::LegacyMap, |run, adapters| {
            adapters.library()?.map_legacy(run, source)
        })
    }
}
