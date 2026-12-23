//! The scripted document operations of the mock.
//!
//! A read of one rendition that nothing was queued for is `NOT_FOUND`: the
//! mock holds no renditions of its own.

use super::*;

impl DocumentBackend for MockBackend {
    fn document_list(&self, q: &DocumentQuery) -> Result<Page<RenditionRow>> {
        self.scripted_page("document_list", &q.page, &(q,))
    }

    fn document_get(&self, id: RenditionId) -> Result<RenditionView> {
        self.scripted_or_missing("document_get", &(id,))
    }

    fn document_preview(&self, r: &PreviewRequest, cancel: &CancelToken) -> Result<PreviewPages> {
        check_page_range(r.first_page, r.last_page)?;
        match r.source {
            PreviewSource::Sample(_) => self.scripted("document_preview", &(r, cancel)),
            PreviewSource::Record(_) | PreviewSource::Rendition(_) => {
                self.scripted_or_missing("document_preview", &(r, cancel))
            }
        }
    }

    fn document_regenerate(
        &self,
        id: RenditionId,
        r: &Regenerate,
        key: &IdempotencyKey,
        cancel: &CancelToken,
    ) -> Result<RenditionView> {
        self.scripted_or_missing("document_regenerate", &(id, r, key, cancel))
    }

    fn document_export_pdf(&self, id: RenditionId) -> Result<ExportedFile> {
        self.scripted_or_missing("document_export_pdf", &(id,))
    }

    fn document_export_bundle(&self, id: RenditionId) -> Result<ExportedFile> {
        self.scripted_or_missing("document_export_bundle", &(id,))
    }

    fn document_verify(&self, id: RenditionId) -> Result<IntegrityReport> {
        self.scripted_or_missing("document_verify", &(id,))
    }

    scripted! {
        fn issuer_get() -> IssuerView;
    }
}

impl DocumentSettingsAdmin for MockBackend {
    scripted! {
        fn document_generate(r: &GenerateDocument, key: &IdempotencyKey, cancel: &CancelToken) -> RenditionView;
        fn document_capture_facts(record: RecordRef, expected_revision: i64, r: &CaptureFacts, exec: Execution) -> Outcome<FactsView>;
        fn document_open(id: RenditionId, action: DesktopAction) -> DesktopOutcome;
        fn document_save_as(id: RenditionId, what: SaveWhat, target: &UserChosenPath) -> ();
        fn issuer_save(expected_revision: Option<i64>, r: &IssuerInput) -> IssuerView;
        fn validator_set(executable: Option<UserChosenPath>) -> ValidatorStatus;
        fn validator_status() -> ValidatorStatus;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(first_page: u32, last_page: u32) -> PreviewRequest {
        PreviewRequest {
            source: PreviewSource::Sample(DocumentType::Invoice),
            doc_type: None,
            period: None,
            template: None,
            params: None,
            language: Language::En,
            first_page,
            last_page,
            pixels_per_pt: "1".to_owned(),
        }
    }

    #[test]
    fn a_refused_page_range_consumes_no_scripted_answer() {
        let mock = MockBackend::new();
        let pages = PreviewPages {
            page_count: 1,
            draft: true,
            pages: Vec::new(),
            warnings: Vec::new(),
        };
        mock.queue("document_preview", Ok(pages.clone()));
        let cancel = CancelToken::default();

        for (first, last) in [(0, 0), (0, 1), (2, 1), (1, 9)] {
            assert_eq!(
                mock.document_preview(&request(first, last), &cancel),
                Err(BackendError::InvalidValue),
                "{first}..={last}"
            );
        }
        assert_eq!(mock.document_preview(&request(1, 1), &cancel), Ok(pages));
    }
}
