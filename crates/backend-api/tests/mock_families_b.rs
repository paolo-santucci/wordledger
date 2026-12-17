//! The finance, document, template, file and proposal families of the mock
//! (SP-spec M6 FR-19): the contract helpers apply, and the mock holds no rule.

use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

fn id(byte: u8) -> RecordId {
    RecordId::from_bytes([byte; 16])
}

fn page(limit: Option<u16>) -> PageRequest {
    PageRequest {
        limit,
        cursor: None,
    }
}

fn page_size_refusal() -> BackendError {
    BackendError::InvalidRequest(RequestProblem::PageSize)
}

fn archive_client(client: u8, key: &str) -> CreateProposal {
    CreateProposal {
        action: ProposedAction::ClientArchive(RecordTarget {
            id: ClientId(id(client)),
            expected_revision: 1,
        }),
        note: None,
        idempotency_key: IdempotencyKey(key.to_owned()),
    }
}

fn preview_of(source: PreviewSource) -> PreviewRequest {
    PreviewRequest {
        source,
        doc_type: None,
        period: None,
        template: None,
        params: None,
        language: Language::En,
        first_page: 1,
        last_page: 1,
        pixels_per_pt: "1".to_owned(),
    }
}

#[test]
fn fr_arch_06_mock_b() {
    let mock = MockBackend::new();

    let unknown = mock.get_proposal(ProposalId(id(9))).unwrap_err();
    assert_eq!(unknown.code(), "NOT_FOUND");

    let refused = mock
        .list_proposals(&ProposalQuery {
            page: page(Some(501)),
            ..ProposalQuery::default()
        })
        .unwrap_err();
    assert_eq!(refused, page_size_refusal());

    mock.create_proposal(&archive_client(1, "key-0001"))
        .unwrap();
    let reused = mock
        .create_proposal(&archive_client(2, "key-0001"))
        .unwrap_err();
    assert_eq!(reused.code(), "IDEMPOTENCY_KEY_REUSED");

    let preview = preview_of(PreviewSource::Rendition(RenditionId(id(9))));
    let missing = mock
        .document_preview(&preview, &CancelToken::default())
        .unwrap_err();
    assert_eq!(missing.code(), "NOT_FOUND");
}

#[test]
fn a_proposal_is_prepared_listed_and_replayed_by_its_key() {
    let mock = MockBackend::new();
    let request = archive_client(1, "key-0001");

    let created = mock.create_proposal(&request).unwrap();
    assert_eq!(created.state, ProposalState::Prepared);
    assert_eq!(created.kind, OperationId::ClientArchive);
    assert_eq!(created.preview.operation, OperationId::ClientArchive);
    assert_eq!(mock.get_proposal(created.id), Ok(created.clone()));
    assert_eq!(mock.create_proposal(&request), Ok(created.clone()));

    let listed = mock.list_proposals(&ProposalQuery::default()).unwrap();
    assert_eq!(listed.rows, vec![created]);
}

#[test]
fn a_proposal_list_filters_by_state() {
    let mock = MockBackend::new();
    mock.create_proposal(&archive_client(1, "key-0001"))
        .unwrap();

    let approved = mock
        .list_proposals(&ProposalQuery {
            state: Some(ProposalState::Approved),
            ..ProposalQuery::default()
        })
        .unwrap();
    assert!(approved.rows.is_empty());
}

#[test]
fn simulating_a_proposal_stores_nothing() {
    let mock = MockBackend::new();
    let plan = mock
        .simulate_proposal(&archive_client(1, "key-0001"))
        .unwrap();

    assert_eq!(plan.operation, OperationId::ClientArchive);
    let listed = mock.list_proposals(&ProposalQuery::default()).unwrap();
    assert!(listed.rows.is_empty());
}

#[test]
fn a_malformed_proposal_is_refused_before_it_is_stored() {
    let mock = MockBackend::new();
    let mut request = archive_client(1, "key-0001");
    request.note = Some("x".repeat(MAX_NOTE_CHARS + 1));

    assert!(mock.create_proposal(&request).is_err());
    assert!(mock.simulate_proposal(&request).is_err());
    let listed = mock.list_proposals(&ProposalQuery::default()).unwrap();
    assert!(listed.rows.is_empty());
}

#[test]
fn documents_the_mock_does_not_hold_are_not_found() {
    let mock = MockBackend::new();
    let rendition = RenditionId(id(9));
    let cancel = CancelToken::default();

    let codes = [
        mock.document_get(rendition).map(drop),
        mock.document_export_pdf(rendition).map(drop),
        mock.document_export_bundle(rendition).map(drop),
        mock.document_verify(rendition).map(drop),
        mock.document_preview(
            &preview_of(PreviewSource::Record(RecordRef {
                kind: RecordKind::Invoice,
                id: id(9),
                code: None,
                number: None,
            })),
            &cancel,
        )
        .map(drop),
    ]
    .map(|result| result.unwrap_err().code());
    assert_eq!(codes, ["NOT_FOUND"; 5]);
}

#[test]
fn every_list_of_the_remaining_families_refuses_a_limit_over_the_maximum() {
    let mock = MockBackend::new();
    let big = page(Some(501));
    let refused = Err(page_size_refusal());

    let documents = DocumentQuery {
        page: big.clone(),
        ..DocumentQuery::default()
    };
    assert_eq!(mock.document_list(&documents).map(drop), refused);
    let templates = TemplateQuery {
        page: big.clone(),
        ..TemplateQuery::default()
    };
    assert_eq!(mock.template_list(&templates).map(drop), refused);
    let files = FileQuery {
        page: big.clone(),
        ..FileQuery::default()
    };
    assert_eq!(mock.files_list(&files).map(drop), refused);
    let incidents = IncidentQuery {
        page: big.clone(),
        ..IncidentQuery::default()
    };
    assert_eq!(mock.file_incidents(&incidents).map(drop), refused);
    let invoices = mock.list_invoices(&InvoiceQuery::default(), &big);
    assert_eq!(invoices.map(drop), refused);
}

#[test]
fn a_queued_document_result_still_wins_over_not_found() {
    let mock = MockBackend::new();
    let rendition = RenditionId(id(9));
    mock.queue::<IntegrityReport>("document_verify", Err(BackendError::Conflict));

    assert_eq!(
        mock.document_verify(rendition).map(drop),
        Err(BackendError::Conflict)
    );
    assert_eq!(
        mock.document_verify(rendition).map(drop),
        Err(BackendError::NotFound)
    );
}
