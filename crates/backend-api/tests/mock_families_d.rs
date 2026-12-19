//! The search, time, knowledge, calendar, dashboard and transfer families of the
//! mock (SP-spec M6 FR-19): the contract helpers apply, and the mock holds no
//! rule.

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

struct NoProgress;

impl ProgressSink for NoProgress {
    fn stage(&self, _: OperationStage) {}
}

fn search_for(limit: Option<u16>) -> SearchQuery {
    SearchQuery {
        text: SearchText::new("acme").unwrap(),
        kinds: Vec::new(),
        include_archived: false,
        limit,
    }
}

fn save(id: Option<ArticleId>, revision: Option<i64>) -> SaveArticle {
    SaveArticle {
        id,
        expected_revision: revision,
        parent: None,
        title: "Terms".to_owned(),
        body: "text".to_owned(),
    }
}

fn day() -> CivilDate {
    CivilDate::new(2026, 3, 1).unwrap()
}

fn import_request(mapping: Vec<FieldMapping>, key: Option<&str>) -> ImportRequest {
    ImportRequest {
        scenario: ImportScenario::Clients,
        format: TabularFormat::Csv,
        source: ImportSource::Inline(Vec::new()),
        sheet: None,
        mapping,
        numbers: NumberLocale {
            decimal: '.',
            group: None,
        },
        dates: DateOrder::Ymd,
        idempotency_key: key.map(|key| IdempotencyKey(key.to_owned())),
    }
}

fn export_request(columns: Vec<ColumnId>) -> ExportRecords {
    ExportRecords {
        format: TabularFormat::Csv,
        query: ExportQuery::Clients(ClientQuery::default()),
        columns,
    }
}

#[test]
fn fr_arch_06_mock_d() {
    let mock = MockBackend::new();

    let unknown = mock.get_article(ArticleId(id(9))).unwrap_err();
    assert_eq!(unknown.code(), "NOT_FOUND");

    let article = ArticleId(id(1));
    mock.know(article.0, 3);
    let stale = mock
        .save_article(&save(Some(article), Some(2)))
        .unwrap_err();
    assert_eq!(stale.code(), "REVISION_CONFLICT");

    let refused = mock.search(&search_for(Some(101))).unwrap_err();
    assert_eq!(
        refused,
        BackendError::InvalidRequest(RequestProblem::PageSize)
    );

    let job = JobId(id(2));
    mock.know(job.0, 1);
    assert!(mock.start_timer(job).is_ok());
    let second = mock.start_timer(job).unwrap_err();
    assert_eq!(second.code(), "TIMER_ACTIVE");

    // The typed request cannot name a module the contract lacks: the refusal
    // is the request parser's.
    let unknown_module = r#"{"format":"csv","query":{"module":"mail_accounts"},"columns":[]}"#;
    assert!(serde_json::from_str::<ExportRecords>(unknown_module).is_err());
    let code = ColumnId::new("code").unwrap();
    let twice = export_request(vec![code.clone(), code]);
    let cancel = CancelToken::default();
    assert_eq!(
        mock.export_records(&twice, &cancel),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn an_unknown_record_is_not_found_in_every_family_d_operation() {
    let mock = MockBackend::new();
    let unknown = id(9);
    let article = ArticleId(unknown);
    let session = TimeSessionId(unknown);
    let not_found = Err(BackendError::NotFound);

    assert_eq!(mock.get_article(article).map(drop), not_found);
    assert_eq!(
        mock.delete_article(article, 0, Execution::DryRun).map(drop),
        not_found
    );
    assert_eq!(
        mock.resolve_conflict(article, Keep::Disk, 0).map(drop),
        not_found
    );
    assert_eq!(mock.start_timer(JobId(unknown)).map(drop), not_found);
    assert_eq!(mock.pause_timer(session, 0).map(drop), not_found);
    assert_eq!(mock.resume_timer(session, 0).map(drop), not_found);
    assert_eq!(mock.stop_timer(session, 0).map(drop), not_found);
    assert_eq!(
        mock.recover_timer(session, Recovery::KeepRunning, 0)
            .map(drop),
        not_found
    );
    assert_eq!(
        mock.dismiss_reminder(ReminderId(unknown), 0).map(drop),
        not_found
    );
    assert_eq!(mock.import_get(ImportRunId(unknown)).map(drop), not_found);
    assert_eq!(
        mock.save_article(&save(Some(article), Some(0))).map(drop),
        not_found
    );
}

#[test]
fn a_page_or_range_the_contract_refuses_is_refused_before_the_script() {
    let mock = MockBackend::new();
    let page_size = Err(BackendError::InvalidRequest(RequestProblem::PageSize));

    assert_eq!(mock.search(&search_for(Some(0))).map(drop), page_size);
    assert_eq!(
        mock.list_articles(None, &page(Some(501))).map(drop),
        page_size
    );
    assert_eq!(
        mock.list_time_entries(&TimeEntryQuery::default(), &page(Some(0)))
            .map(drop),
        page_size
    );
    assert_eq!(
        mock.list_reminders(&ReminderQuery::default(), &page(Some(501)))
            .map(drop),
        page_size
    );

    let backwards = CalendarQuery {
        from: day(),
        to: CivilDate::new(2026, 2, 1).unwrap(),
        kinds: Vec::new(),
        statuses: Vec::new(),
    };
    assert_eq!(
        mock.calendar(&backwards).map(drop),
        Err(BackendError::InvalidRequest(RequestProblem::DateRange))
    );
}

#[test]
fn a_current_revision_reaches_the_script() {
    let mock = MockBackend::new();
    let article = ArticleId(id(1));
    mock.know(article.0, 3);
    assert_eq!(
        mock.save_article(&save(Some(article), Some(3))).map(drop),
        Err(BackendError::Unsupported)
    );

    mock.queue::<ArticleView>("save_article", Err(BackendError::Storage));
    assert_eq!(
        mock.save_article(&save(Some(article), Some(3))).map(drop),
        Err(BackendError::Storage)
    );
}

#[test]
fn a_new_article_needs_no_known_record_and_a_half_given_revision_is_invalid() {
    let mock = MockBackend::new();
    assert_eq!(
        mock.save_article(&save(None, None)).map(drop),
        Err(BackendError::Unsupported)
    );
    assert_eq!(
        mock.save_article(&save(Some(ArticleId(id(1))), None))
            .map(drop),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn the_timer_is_a_plain_state_the_mock_only_records() {
    let mock = MockBackend::new();
    let job = JobId(id(2));
    assert_eq!(mock.active_timer(), Ok(None));

    mock.know(job.0, 1);
    let started = mock.start_timer(job).unwrap();
    assert_eq!(started.state, SessionState::Running);
    assert_eq!(started.job, job);
    assert_eq!(mock.active_timer(), Ok(Some(started.clone())));

    // The session is a known record now: a stale revision conflicts.
    assert_eq!(
        mock.pause_timer(started.session, started.revision + 1)
            .map(drop),
        Err(BackendError::Conflict)
    );
    assert_eq!(
        mock.pause_timer(started.session, started.revision)
            .map(drop),
        Err(BackendError::Unsupported)
    );
}

#[test]
fn transfer_requests_are_judged_before_the_script() {
    let mock = MockBackend::new();
    let cancel = CancelToken::default();
    let mapped = vec![FieldMapping {
        column: "Name".to_owned(),
        target: "name".to_owned(),
    }];

    let unmapped = import_request(Vec::new(), Some("key-0001"));
    assert_eq!(
        mock.import_dry_run(&unmapped, &cancel).map(drop),
        Err(BackendError::Validation(FieldError {
            field: FieldId::ImportMapping,
            reason: FieldReason::Required,
        }))
    );

    let keyless = import_request(mapped.clone(), None);
    assert_eq!(
        mock.import_run(&keyless, &cancel, &NoProgress).map(drop),
        Err(BackendError::InvalidRequest(RequestProblem::IdempotencyKey))
    );

    let keyed = import_request(mapped, Some("key-0001"));
    assert_eq!(
        mock.import_run(&keyed, &cancel, &NoProgress).map(drop),
        Err(BackendError::Unsupported)
    );
    assert_eq!(
        mock.import_dry_run(&keyed, &cancel).map(drop),
        Err(BackendError::Unsupported)
    );
    assert_eq!(
        mock.export_records(&export_request(Vec::new()), &cancel)
            .map(drop),
        Err(BackendError::Unsupported)
    );
}

#[test]
fn a_reminder_is_revision_checked_when_it_is_changed() {
    let mock = MockBackend::new();
    let reminder = ReminderId(id(3));
    mock.know(reminder.0, 2);
    assert_eq!(
        mock.dismiss_reminder(reminder, 1).map(drop),
        Err(BackendError::Conflict)
    );
    assert_eq!(
        mock.dismiss_reminder(reminder, 2).map(drop),
        Err(BackendError::Unsupported)
    );
}
