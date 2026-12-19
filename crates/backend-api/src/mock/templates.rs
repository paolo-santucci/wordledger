//! The scripted template operations of the mock.

use super::*;

impl TemplateBackend for MockBackend {
    fn template_list(&self, q: &TemplateQuery) -> Result<Page<TemplateRow>> {
        self.scripted_page("template_list", &q.page, &(q,))
    }

    scripted! {
        fn template_get(id: TemplateId) -> TemplateView;
        fn template_resolve(doc_type: DocumentType, client: Option<ClientId>, language: Language) -> Resolution;
        fn template_variables(doc_type: DocumentType) -> VariableReference;
    }
}

impl TemplateAdmin for MockBackend {
    scripted! {
        fn template_derive(from: TemplateVersionId, name: LocalizedText) -> TemplateVersionView;
        fn template_customize(from: TemplateVersionId, params: &ParamValues) -> TemplateVersionView;
        fn template_draft_file_get(draft: TemplateVersionId, path: &VirtualPath) -> DraftFile;
        fn template_draft_file_put(draft: TemplateVersionId, expected_revision: i64, path: &VirtualPath, text: &str) -> TemplateVersionView;
        fn template_highlight(text: &str) -> Vec<HighlightSpan>;
        fn template_check(version: TemplateVersionId, cancel: &CancelToken) -> CheckReport;
        fn template_checkout(draft: TemplateVersionId, expected_revision: i64) -> Checkout;
        fn template_reload(draft: TemplateVersionId, expected_revision: i64, choices: &[FileChoice]) -> ReloadReport;
        fn template_promote(draft: TemplateVersionId, expected_revision: i64, cancel: &CancelToken) -> TemplateVersionView;
        fn template_discard_draft(draft: TemplateVersionId, expected_revision: i64) -> ();
        fn template_set_default(scope: DefaultScope, doc_type: DocumentType, choice: Option<DefaultChoice>, expected_revision: Option<i64>) -> DefaultView;
        fn template_import(zip: &UserChosenPath, cancel: &CancelToken) -> ImportReport;
        fn template_export(version: TemplateVersionId, target: &UserChosenPath) -> ();
        fn legacy_catalogue(rtf: &UserChosenPath, kind: LegacyKind) -> LegacySourceView;
        fn legacy_map(source: LegacySourceId) -> LegacyMappingReport;
    }
}
