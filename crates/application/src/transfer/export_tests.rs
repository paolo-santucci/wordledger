use wl_backend_api::{
    BackendError, CancelToken, ClientQuery, ColumnId, ExportQuery, ExportRecords, OperationId,
    TabularFormat,
};

use super::test_fakes::{CapturingLog, FakeCodec, FakeGate, FakeHasher, FakeSource, text};
use super::{ExportCell, ExportColumn, ExportKind, ExportService, ExportTable, TransferEvent};

fn request() -> ExportRecords {
    ExportRecords {
        format: TabularFormat::Csv,
        query: ExportQuery::Clients(ClientQuery::default()),
        columns: Vec::new(),
    }
}

fn table() -> ExportTable {
    ExportTable {
        columns: vec![
            ExportColumn {
                name: text("name"),
                kind: ExportKind::Text,
            },
            ExportColumn {
                name: text("threshold"),
                kind: ExportKind::Money,
            },
        ],
        rows: vec![vec![
            ExportCell::Text(text("=cmd")),
            ExportCell::Money {
                amount: text("12.50"),
                currency: text("EUR"),
            },
        ]],
    }
}

struct World {
    gate: FakeGate,
    source: FakeSource,
    codec: FakeCodec,
    log: CapturingLog,
}

impl World {
    fn new(table: ExportTable) -> Self {
        Self {
            gate: FakeGate::default(),
            source: FakeSource(table),
            codec: FakeCodec::default(),
            log: CapturingLog::default(),
        }
    }

    fn service(&self) -> ExportService<'_> {
        ExportService {
            gate: &self.gate,
            source: &self.source,
            codec: &self.codec,
            hasher: &FakeHasher,
            log: &self.log,
        }
    }
}

#[test]
fn fr_other_04_export_denied() {
    let mut world = World::new(table());
    world.gate.denied = vec![OperationId::ExportRecords];

    let result = world.service().export(&request(), &CancelToken::default());

    assert_eq!(result, Err(BackendError::AccessDenied));
    assert!(world.codec.written.lock().expect("written lock").is_empty());
}

#[test]
fn an_export_hands_the_cells_unchanged_to_the_writer_which_neutralises_them() {
    let world = World::new(table());

    let file = world
        .service()
        .export(&request(), &CancelToken::default())
        .expect("export");

    assert_eq!(file.file_name, "clients.csv");
    assert_eq!(file.media_type, "text/csv");
    assert_eq!(file.bytes, b"exported".to_vec());
    assert_eq!(file.sha256.len(), 64);
    assert!(file.complete && file.omitted.is_empty());
    let written = world.codec.written.lock().expect("written lock");
    assert_eq!(written[0], table());
}

#[test]
fn each_format_has_its_extension_and_media_type() {
    let world = World::new(table());
    let mut req = request();
    for (format, name, media) in [
        (TabularFormat::Json, "clients.json", "application/json"),
        (
            TabularFormat::Xlsx,
            "clients.xlsx",
            "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        ),
    ] {
        req.format = format;
        let file = world
            .service()
            .export(&req, &CancelToken::default())
            .expect("export");
        assert_eq!(
            (file.file_name.as_str(), file.media_type.as_str()),
            (name, media)
        );
    }
}

#[test]
fn a_table_whose_rows_do_not_match_its_columns_is_refused() {
    let mut broken = table();
    broken.rows[0].pop();
    let world = World::new(broken);

    let result = world.service().export(&request(), &CancelToken::default());

    assert_eq!(result, Err(BackendError::InvalidValue));
}

#[test]
fn a_column_named_twice_is_refused_before_the_source_is_asked() {
    let world = World::new(table());
    let mut req = request();
    let column = ColumnId::new("name").expect("column");
    req.columns = vec![column.clone(), column];

    assert_eq!(
        world.service().export(&req, &CancelToken::default()),
        Err(BackendError::InvalidValue)
    );
}

#[test]
fn a_cancelled_export_writes_nothing() {
    let world = World::new(table());
    let cancel = CancelToken::default();
    cancel.cancel();

    assert_eq!(
        world.service().export(&request(), &cancel),
        Err(BackendError::Cancelled)
    );
    assert!(world.codec.written.lock().expect("written lock").is_empty());
}

#[test]
fn the_log_holds_the_module_and_the_count_and_no_cell_value() {
    let world = World::new(table());

    world
        .service()
        .export(&request(), &CancelToken::default())
        .expect("export");

    let events = world.log.0.lock().expect("log lock").clone();
    assert_eq!(
        events,
        vec![TransferEvent::Exported {
            module: "clients",
            rows: 1
        }]
    );
    assert!(!world.log.dump().contains("=cmd"));
}
