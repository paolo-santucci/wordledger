//! Structured export and import. A request carries its bytes, so no sample
//! needs a file.

use wl_backend_api::{
    ColumnId, DateOrder, ExportQuery, ExportRecords, FieldMapping, ImportRequest, ImportRunId,
    ImportScenario, ImportSource, NumberLocale, OperationStage, ProgressSink, TabularFormat,
    TransferBackend,
};

use super::*;

struct Silent;

impl ProgressSink for Silent {
    fn stage(&self, _: OperationStage) {}
}

fn unknown_run() -> ImportRunId {
    ImportRunId(RecordId::from_bytes([0xee; 16]))
}

fn export(columns: Vec<ColumnId>) -> ExportRecords {
    ExportRecords {
        format: TabularFormat::Csv,
        query: ExportQuery::Clients(ClientQuery::default()),
        columns,
    }
}

/// A client import of the one column "Name", keyed when `key` is given.
fn import(name: &str, mapped: bool, key: Option<IdempotencyKey>) -> ImportRequest {
    let mapping = FieldMapping {
        column: "Name".into(),
        target: "name".into(),
    };
    ImportRequest {
        scenario: ImportScenario::Clients,
        format: TabularFormat::Csv,
        source: ImportSource::Inline(format!("Name\n{name}\n").into_bytes()),
        sheet: None,
        mapping: if mapped { vec![mapping] } else { Vec::new() },
        numbers: NumberLocale {
            decimal: ',',
            group: Some('.'),
        },
        dates: DateOrder::Dmy,
        idempotency_key: key,
    }
}

pub(super) fn transfer(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ExportRecords => {
            world.client();
            let repeated = ColumnId::new("name").expect("a column");
            let twice = export(vec![repeated.clone(), repeated]);
            both(
                external(|b| {
                    let cancel = CancelToken::default();
                    b.export_records(&export(Vec::new()), &cancel).map(drop)
                }),
                external(move |b| {
                    let cancel = CancelToken::default();
                    b.export_records(&twice, &cancel).map(drop)
                }),
                BackendError::InvalidValue,
            )
        }
        Op::ImportDryRun => {
            let valid = import(&world.name(), true, None);
            let unmapped = import(&world.name(), false, None);
            both(
                external(move |b| b.import_dry_run(&valid, &CancelToken::default()).map(drop)),
                external(move |b| {
                    b.import_dry_run(&unmapped, &CancelToken::default())
                        .map(drop)
                }),
                missing(FieldId::ImportMapping),
            )
        }
        Op::ImportRun => {
            let valid = import(&world.name(), true, key("import-run"));
            let unkeyed = import(&world.name(), true, None);
            both(
                external(move |b| {
                    b.import_run(&valid, &CancelToken::default(), &Silent)
                        .map(drop)
                }),
                external(move |b| {
                    b.import_run(&unkeyed, &CancelToken::default(), &Silent)
                        .map(drop)
                }),
                BackendError::InvalidRequest(RequestProblem::IdempotencyKey),
            )
        }
        Op::ImportGet => {
            let request = import(&world.name(), true, key("import-get"));
            let report = world
                .gui
                .import_run(&request, &CancelToken::default(), &Silent)
                .expect("the owner runs an import");
            let run = report.run.expect("a run has an id");
            both(
                external(move |b| b.import_get(run).map(drop)),
                external(|b| b.import_get(unknown_run()).map(drop)),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a transfer operation"),
    }
}
