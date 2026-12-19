use wl_backend_api::{
    BackendError, CancelToken, ErrorCode, FieldId, FieldReason, ImportScenario, MappingProblem,
    OperationId, RowProblem,
};

use super::test_fakes::{
    CapturingLog, FakeCodec, FakeGate, FakeHasher, FakeSink, FakeStore, NoFiles, ambiguous, at,
    map, request, sheet, text,
};
use super::{ImportService, RunState, TransferEvent};

#[derive(Default)]
struct World {
    gate: FakeGate,
    codec: FakeCodec,
    store: FakeStore,
    sink: FakeSink,
    log: CapturingLog,
}

impl World {
    fn with_sheet(self, sheet: super::Sheet) -> Self {
        *self.codec.sheet.lock().expect("sheet lock") = Some(sheet);
        self
    }

    fn service(&self) -> ImportService<'_> {
        ImportService {
            gate: &self.gate,
            files: &NoFiles,
            codec: &self.codec,
            hasher: &FakeHasher,
            runs: &self.store,
            sink: &self.sink,
            log: &self.log,
        }
    }
}

fn client_mapping() -> Vec<wl_backend_api::FieldMapping> {
    vec![
        map("name", "name"),
        map("credit_limit", "invoice_threshold"),
        map("cur", "currency"),
    ]
}

fn six_clients() -> super::Sheet {
    let row = |name: &str, limit: &str| vec![text(name), text(limit), text("EUR")];
    sheet(
        &["name", "credit_limit", "cur"],
        vec![
            row("Alfa", "1.250,50"),
            row("Beta", "300"),
            row("Gamma", "0,5"),
            row("SecretCo", "1,250.50"),
            row("Epsilon", "10.000"),
            row("Zeta", ""),
        ],
    )
}

fn thousand_two_hundred() -> super::Sheet {
    let rows = (1..=1_200).map(|n| vec![format!("Client {n}")]).collect();
    sheet(&["name"], rows)
}

#[test]
fn fr_other_04_dry_run() {
    let world = World::default().with_sheet(six_clients());
    let req = request(ImportScenario::Clients, client_mapping());

    let report = world
        .service()
        .dry_run(&req, &CancelToken::default())
        .expect("dry run");

    assert_eq!(report.run, None);
    assert_eq!((report.rows, report.valid, report.created), (6, 5, 0));
    assert_eq!(
        report.rejected,
        vec![RowProblem {
            row: 4,
            column: text("credit_limit"),
            code: ambiguous()
        }]
    );
    assert_eq!(world.store.calls(), (0, 0, 0));
    assert_eq!(*world.sink.fresh_calls.lock().expect("fresh lock"), 0);
}

#[test]
fn fr_other_04_retry() {
    let world = World::default().with_sheet(thousand_two_hundred());
    let req = request(ImportScenario::Clients, vec![map("name", "name")]);
    *world.sink.fail_after.lock().expect("fail lock") = Some(1_000);

    let first = world.service().run(&req, &CancelToken::default(), at());
    assert_eq!(first, Err(BackendError::Storage));
    assert_eq!(world.sink.names().len(), 1_000);

    let report = world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("retry");

    assert_eq!(
        (report.rows, report.created, report.skipped_done),
        (1_200, 1_200, 1_000)
    );
    assert!(report.rejected.is_empty());
    assert!(report.run.is_some());
    assert_eq!(*world.sink.fresh_calls.lock().expect("fresh lock"), 1_200);
    let names = world.sink.names();
    assert_eq!(names.len(), 1_200);
    let mut unique = names.clone();
    unique.dedup();
    assert_eq!(unique, names);
}

#[test]
fn a_finished_run_repeated_creates_nothing() {
    let world = World::default().with_sheet(thousand_two_hundred());
    let req = request(ImportScenario::Clients, vec![map("name", "name")]);
    world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("first");
    let fresh = *world.sink.fresh_calls.lock().expect("fresh lock");

    let again = world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("again");

    assert_eq!((again.created, again.skipped_done), (1_200, 1_200));
    assert_eq!(*world.sink.fresh_calls.lock().expect("fresh lock"), fresh);
}

#[test]
fn fr_other_04_hostile() {
    let hostile = sheet(&["name"], vec![vec![text("=cmd")]]);
    let world = World::default().with_sheet(hostile);
    let req = request(ImportScenario::Clients, vec![map("name", "name")]);

    world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("run");
    assert_eq!(world.sink.names(), vec![text("=cmd")]);

    let unknown = request(ImportScenario::Clients, vec![map("no_such_column", "name")]);
    assert_eq!(
        world.service().dry_run(&unknown, &CancelToken::default()),
        Err(BackendError::ImportMappingInvalid(
            MappingProblem::UnknownColumn
        ))
    );
    let target = request(ImportScenario::Clients, vec![map("name", "price")]);
    assert_eq!(
        world.service().dry_run(&target, &CancelToken::default()),
        Err(BackendError::ImportMappingInvalid(
            MappingProblem::UnknownTarget
        ))
    );
}

#[test]
fn a_mapping_without_a_required_target_is_refused() {
    let world = World::default().with_sheet(six_clients());
    let req = request(ImportScenario::Clients, vec![map("cur", "currency")]);

    let error = world
        .service()
        .dry_run(&req, &CancelToken::default())
        .expect_err("refused");

    assert_eq!(
        error,
        BackendError::Validation(wl_backend_api::FieldError {
            field: FieldId::ImportMapping,
            reason: FieldReason::Required,
        })
    );
}

#[test]
fn fr_other_04_import_denied() {
    let mut world = World::default().with_sheet(six_clients());
    world.gate.denied = vec![OperationId::ImportRun, OperationId::ImportDryRun];
    let req = request(ImportScenario::Clients, client_mapping());

    let dry = world.service().dry_run(&req, &CancelToken::default());
    let run = world.service().run(&req, &CancelToken::default(), at());

    assert_eq!(dry, Err(BackendError::AccessDenied));
    assert_eq!(run, Err(BackendError::AccessDenied));
    assert_eq!(world.store.calls(), (0, 0, 0));
}

#[test]
fn a_run_needs_its_key() {
    let world = World::default().with_sheet(six_clients());
    let mut req = request(ImportScenario::Clients, client_mapping());
    req.idempotency_key = None;

    assert!(
        world
            .service()
            .run(&req, &CancelToken::default(), at())
            .is_err()
    );
    assert_eq!(world.store.calls(), (0, 0, 0));
}

#[test]
fn a_refused_row_is_recorded_and_the_run_goes_on() {
    let mut world = World::default().with_sheet(six_clients());
    world.sink.refuse_name = Some(text("Beta"));
    let req = request(ImportScenario::Clients, client_mapping());

    let report = world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("run");

    assert_eq!((report.rows, report.created, report.valid), (6, 4, 4));
    let rows: Vec<u64> = report.rejected.iter().map(|problem| problem.row).collect();
    assert_eq!(rows, vec![2, 4]);
    assert_eq!(
        report.rejected[0].code,
        ErrorCode::of(BackendError::InvalidValue)
    );
    assert_eq!(report.rejected[1].code, ambiguous());
}

#[test]
fn a_cancelled_run_stops_before_a_chunk_and_can_be_retried() {
    let world = World::default().with_sheet(thousand_two_hundred());
    let req = request(ImportScenario::Clients, vec![map("name", "name")]);
    let cancel = CancelToken::default();
    cancel.cancel();

    let result = world.service().run(&req, &cancel, at());

    assert_eq!(result, Err(BackendError::Cancelled));
    assert_eq!(*world.sink.fresh_calls.lock().expect("fresh lock"), 0);
    let retry = world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("retry");
    assert_eq!(retry.created, 1_200);
}

#[test]
fn the_log_carries_codes_and_row_numbers_and_no_cell_value() {
    let world = World::default().with_sheet(six_clients());
    let req = request(ImportScenario::Clients, client_mapping());

    world
        .service()
        .dry_run(&req, &CancelToken::default())
        .expect("dry run");
    world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("run");

    let events = world.log.0.lock().expect("log lock").clone();
    assert!(events.contains(&TransferEvent::RowRejected {
        row: 4,
        code: ambiguous()
    }));
    assert!(events.iter().any(|event| matches!(
        event,
        TransferEvent::RunFinished {
            state: RunState::Done,
            ..
        }
    )));
    let dump = world.log.dump();
    for value in ["SecretCo", "1,250.50", "Alfa", "1.250,50", "credit_limit"] {
        assert!(!dump.contains(value), "the log shows {value}");
    }
}

#[test]
fn contacts_and_jobs_are_typed_with_the_scenario_locale() {
    let contacts = sheet(&["client", "who"], vec![vec![text("Alfa"), text("Rossi")]]);
    let world = World::default().with_sheet(contacts);
    let req = request(
        ImportScenario::Contacts,
        vec![map("client", "client_name"), map("who", "name")],
    );
    let report = world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("contacts");
    assert_eq!(report.created, 1);

    let jobs = sheet(
        &["client", "title", "due"],
        vec![
            vec![text("Alfa"), text("Report"), text("31/12/2026")],
            vec![text("Alfa"), text("Memo"), text("2026-12-31")],
        ],
    );
    let world = World::default().with_sheet(jobs);
    let req = request(
        ImportScenario::Jobs,
        vec![
            map("client", "client_name"),
            map("title", "name"),
            map("due", "deadline"),
        ],
    );
    let report = world
        .service()
        .dry_run(&req, &CancelToken::default())
        .expect("jobs");
    assert_eq!(report.valid, 1);
    assert_eq!(
        report.rejected,
        vec![RowProblem {
            row: 2,
            column: text("due"),
            code: ambiguous()
        }]
    );
}

#[test]
fn an_empty_required_cell_and_an_out_of_range_integer_are_row_problems() {
    let rows = sheet(
        &["name", "days"],
        vec![
            vec![text(""), text("30")],
            vec![text("Alfa"), text("400")],
            vec![text("Beta"), text("30,5")],
        ],
    );
    let world = World::default().with_sheet(rows);
    let req = request(
        ImportScenario::Clients,
        vec![map("name", "name"), map("days", "payment_terms_days")],
    );

    let report = world
        .service()
        .dry_run(&req, &CancelToken::default())
        .expect("dry run");

    let invalid = ErrorCode::of(BackendError::InvalidValue);
    assert_eq!(
        report.rejected,
        vec![
            RowProblem {
                row: 1,
                column: text("name"),
                code: invalid.clone()
            },
            RowProblem {
                row: 2,
                column: text("days"),
                code: invalid
            },
            RowProblem {
                row: 3,
                column: text("days"),
                code: ambiguous()
            },
        ]
    );
}

#[test]
fn a_stored_run_is_read_back_without_a_cell_value() {
    let world = World::default().with_sheet(six_clients());
    let req = request(ImportScenario::Clients, client_mapping());
    let done = world
        .service()
        .run(&req, &CancelToken::default(), at())
        .expect("run");
    let id = done.run.expect("a run id");

    let again = world.service().get(id).expect("get");

    assert_eq!((again.rows, again.created, again.valid), (6, 5, 5));
    assert_eq!(again.rejected, done.rejected);
    assert_eq!(
        world.service().get(super::test_fakes::run_id(99)),
        Err(BackendError::NotFound)
    );
}
