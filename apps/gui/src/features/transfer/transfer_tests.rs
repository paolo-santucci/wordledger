//! Export, import and account statement (V56, V84, V132, V133, V134): the dry run
//! is read before the run is offered, a run can be cancelled once, a refused
//! export is not offered again, and a statement is asked for in the language
//! chosen. The scripted mock stands behind the worker.

use std::path::PathBuf;

use eframe::egui;
use wl_backend_api::mock::MockBackend;
use wl_backend_api::*;

use super::Model;
use super::worker::{Reply, Request, handle};
use crate::features::catalog::harness::{Frame, Screen};
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

fn id(n: u8) -> RecordId {
    RecordId::from_bytes([n; 16])
}

fn new_client() -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: "Aster".to_owned(),
        company: None,
        salutation: None,
        address: None,
        country: None,
        website: None,
        application_info: None,
        vat_id: None,
        tax_code: None,
        categories: Vec::new(),
        notes: None,
        locale: None,
        emails: Vec::new(),
        phones: Vec::new(),
        currency: Some("EUR".to_owned()),
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

/// Six rows read, row 4 refused.
fn report() -> ImportRunReport {
    ImportRunReport {
        run: None,
        rows: 6,
        valid: 5,
        rejected: vec![RowProblem {
            row: 4,
            column: "Email".to_owned(),
            code: ErrorCode::of(BackendError::InvalidValue),
        }],
        created: 0,
        skipped_done: 0,
    }
}

fn finished(created: u64, skipped_done: u64) -> ImportRunReport {
    ImportRunReport {
        run: Some(ImportRunId(id(8))),
        created,
        skipped_done,
        ..report()
    }
}

fn rendition() -> RenditionView {
    RenditionView {
        id: RenditionId(id(40)),
        record: RecordRef {
            kind: RecordKind::Client,
            id: id(1),
            code: Some("CL-1".to_owned()),
            number: None,
        },
        doc_type: DocumentType::AccountStatement,
        role: RenditionRole::Original,
        template: TemplateVersionRef {
            template: TemplateId(id(60)),
            version: TemplateVersionId(id(61)),
            version_no: 1,
        },
        language: Language::En,
        format: PdfFormat::PdfA2u,
        choice: ArchiveChoice::PdfA2u,
        validation: ValidationView::NotRequested,
        pdf_sha256: "ab".repeat(32),
        pdf_bytes: 52_000,
        page_count: 1,
        compiler: "typst 0.14.2".to_owned(),
        fonts_sha256: "ef".repeat(32),
        captured_after_issue: false,
        integrity: IntegrityState::Intact,
        warnings: Vec::new(),
        created_at: UtcTimestamp::from_unix_millis(1_700_000_000_000).expect("a time"),
    }
}

fn exported(name: &str, bytes: &[u8]) -> ExportedFile {
    ExportedFile {
        file_name: name.to_owned(),
        media_type: "text/csv".to_owned(),
        sha256: "12".repeat(32),
        bytes: bytes.to_vec(),
        complete: true,
        omitted: Vec::new(),
    }
}

/// A folder of this run only, removed with its content when dropped.
struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("wl-transfer-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("a scratch folder");
        Self(path)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The window over the module and the scripted mock behind its worker. A run
/// is held, as a long one is, until the test answers it.
struct Desk {
    screen: Screen,
    model: Model,
    backend: MockBackend,
    held: Vec<(RequestTag, Request)>,
}

impl Desk {
    fn new(language: Language) -> Self {
        Self {
            screen: Screen::new(language),
            model: Model::default(),
            backend: MockBackend::new(),
            held: Vec::new(),
        }
    }

    fn sync(&mut self) -> Frame {
        loop {
            let frame = self.screen.settle(&mut self.model);
            let commands = std::mem::take(&mut self.screen.commands);
            if commands.is_empty() {
                return frame;
            }
            for command in commands {
                let Command::Transfer(tag, request) = command else {
                    panic!("only transfer commands");
                };
                if matches!(request, Request::Run { .. }) {
                    self.held.push((tag, request));
                } else {
                    self.answer(tag, request);
                }
            }
        }
    }

    fn answer(&mut self, tag: RequestTag, request: Request) {
        let result = handle(&self.backend, &self.backend, request);
        self.model.apply(tag, result);
    }

    /// Answers the held run with what the backend would have said.
    fn finish_run(&mut self, result: std::result::Result<Reply, Failure>) -> Frame {
        let (tag, _) = self.held.remove(0);
        self.model.apply(tag, result);
        self.sync()
    }

    fn press_named(&mut self, name: &str) -> Frame {
        self.sync();
        self.screen.press(&mut self.model, name);
        self.sync()
    }

    fn press(&mut self, context: &'static str) -> Frame {
        let name = self.screen.tr(context);
        self.press_named(&name)
    }

    fn type_into(&mut self, label: &str, text: &str) {
        self.sync();
        self.screen.enter(&mut self.model, label, text);
        self.sync();
    }

    fn shows(&self, frame: &Frame, context: &'static str) -> bool {
        frame.shows(&self.screen.tr(context))
    }

    /// Whether Tab stops on the control; it never stops on a disabled one.
    fn can(&mut self, context: &'static str) -> bool {
        let name = self.screen.tr(context);
        let tab = egui::Event::Key {
            key: egui::Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::default(),
        };
        (0..120).any(|_| {
            self.screen.frame(&mut self.model, vec![tab.clone()]);
            self.screen.settle(&mut self.model).focused == name
        })
    }

    fn asked(&self, method: &str) -> Vec<String> {
        let calls = self.backend.calls().into_iter();
        let calls = calls.filter(|call| call.method == method);
        calls.map(|call| call.arguments).collect()
    }

    fn catalog(&self) -> &'static crate::i18n::Catalog {
        crate::i18n::catalog(self.screen.language)
    }

    /// The label of the column input of one target of the scenario.
    fn column_label(&self, target: &'static str, required: bool) -> String {
        let catalog = self.catalog();
        let field = catalog.tr(target);
        let label = catalog.tr_args("transfer.mapping.column", &[("field", field)]);
        if required {
            catalog.tr_args("shell.field.required", &[("label", &label)])
        } else {
            label
        }
    }

    /// The import of clients with every entry the dry run needs.
    fn filled(language: Language) -> Self {
        let mut desk = Self::new(language);
        let file = desk.screen.required("transfer.import.file");
        desk.type_into(&file, "/data/clients.csv");
        desk.press("transfer.scenario.clients");
        let name = desk.column_label("transfer.target.name", true);
        desk.type_into(&name, "Name");
        let email = desk.column_label("transfer.target.email", false);
        desk.type_into(&email, "Email");
        desk.press("transfer.numbers.comma_dot");
        desk.press("transfer.dates.dmy");
        desk
    }

    fn dry_run(&mut self) -> Frame {
        self.backend
            .queue("import_dry_run", Ok::<_, BackendError>(report()));
        self.press("transfer.import.dry_run")
    }

    fn plural(&self, context: &'static str, n: u64) -> String {
        self.catalog()
            .tr_plural(context, n, &[("n", &n.to_string())])
    }
}

fn has_cell(frame: &Frame, text: &str) -> bool {
    frame.texts.iter().any(|found| found == text)
}

#[test]
fn fr_other_04_gui_wizard() {
    for language in [Language::It, Language::En] {
        let mut desk = Desk::filled(language);
        assert!(!desk.can("transfer.import.run"), "no dry run yet");
        assert!(desk.can("transfer.import.dry_run"));
        assert!(
            desk.asked("import_dry_run").is_empty(),
            "nothing is read before the press"
        );

        let frame = desk.dry_run();
        let sent = desk.asked("import_dry_run");
        assert_eq!(sent.len(), 1, "{sent:?}");
        assert!(sent[0].contains("Clients"), "{sent:?}");
        assert!(
            sent[0].contains("Chosen"),
            "a chosen file, never its bytes: {sent:?}"
        );
        assert!(
            frame.shows(&desk.plural("transfer.report.valid", 5)),
            "{:?}",
            frame.texts
        );
        assert!(
            frame.shows(&desk.plural("transfer.report.rejected", 1)),
            "{:?}",
            frame.texts
        );
        assert!(has_cell(&frame, "4"), "the row number: {:?}", frame.texts);
        assert!(
            has_cell(&frame, "Email"),
            "the column header: {:?}",
            frame.texts
        );
        assert!(
            desk.shows(&frame, "transfer.code.invalid_value"),
            "{:?}",
            frame.texts
        );
        assert!(desk.can("transfer.import.run"), "a dry run exists");
        assert!(
            desk.asked("import_run").is_empty(),
            "the run waits for its press"
        );
    }
}

#[test]
fn fr_other_04_gui_wizard_dry_run_waits_for_every_choice() {
    let mut desk = Desk::new(Language::En);
    let file = desk.screen.required("transfer.import.file");
    desk.type_into(&file, "/data/clients.csv");
    desk.press("transfer.scenario.clients");
    let name = desk.column_label("transfer.target.name", true);
    desk.type_into(&name, "Name");
    assert!(
        !desk.can("transfer.import.dry_run"),
        "no number format, no date order"
    );
    desk.press("transfer.numbers.dot");
    assert!(
        !desk.can("transfer.import.dry_run"),
        "no date order: it is never guessed"
    );
    let frame = desk.press("transfer.dates.ymd");
    assert!(desk.can("transfer.import.dry_run"));
    assert!(!desk.shows(&frame, "transfer.import.incomplete"));
}

#[test]
fn fr_other_04_gui_wizard_a_required_field_must_be_mapped() {
    let mut desk = Desk::new(Language::En);
    let file = desk.screen.required("transfer.import.file");
    desk.type_into(&file, "/data/clients.csv");
    desk.press("transfer.scenario.clients");
    desk.press("transfer.numbers.dot");
    let frame = desk.press("transfer.dates.ymd");
    assert!(
        desk.shows(&frame, "transfer.import.incomplete"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can("transfer.import.dry_run"));
}

#[test]
fn fr_other_04_gui_wizard_an_edit_withdraws_the_dry_run() {
    let mut desk = Desk::filled(Language::En);
    desk.dry_run();
    assert!(desk.can("transfer.import.run"));
    let email = desk.column_label("transfer.target.email", false);
    desk.type_into(&email, "2");
    assert!(
        !desk.can("transfer.import.run"),
        "the report is of other entries"
    );
    assert!(desk.can("transfer.import.dry_run"));
}

#[test]
fn fr_other_04_gui_wizard_refuses_a_run_with_no_valid_row() {
    let mut desk = Desk::filled(Language::En);
    let none = ImportRunReport {
        valid: 0,
        ..report()
    };
    desk.backend
        .queue("import_dry_run", Ok::<_, BackendError>(none));
    let frame = desk.press("transfer.import.dry_run");
    assert!(
        desk.shows(&frame, "transfer.import.nothing_valid"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can("transfer.import.run"));
}

#[test]
fn fr_other_04_gui_wizard_cancel_emits_the_token_once() {
    let mut desk = Desk::filled(Language::En);
    desk.dry_run();
    let frame = desk.press("transfer.import.run");
    assert!(
        desk.shows(&frame, "transfer.run.running"),
        "{:?}",
        frame.texts
    );
    let (
        _,
        Request::Run {
            request, cancel, ..
        },
    ) = &desk.held[0]
    else {
        panic!("the run is held");
    };
    assert!(request.idempotency_key.is_some(), "a run carries its key");
    let cancel = cancel.clone();
    assert!(!cancel.is_cancelled());
    assert!(!desk.can("transfer.import.run"), "one run at a time");

    let frame = desk.press("transfer.run.cancel");
    assert!(cancel.is_cancelled());
    assert!(
        desk.shows(&frame, "transfer.run.cancelling"),
        "{:?}",
        frame.texts
    );
    assert!(
        !desk.can("transfer.run.cancel"),
        "the token is emitted once"
    );
    assert_eq!(desk.held.len(), 1, "the cancel is not a second request");

    let frame = desk.finish_run(Err(Failure::Backend(BackendError::Cancelled)));
    assert!(
        desk.shows(&frame, "transfer.run.cancelled"),
        "{:?}",
        frame.texts
    );
    assert!(
        desk.can("transfer.import.run"),
        "the run may be started again"
    );
}

#[test]
fn fr_other_04_gui_wizard_a_retry_sends_the_same_key() {
    let mut desk = Desk::filled(Language::En);
    desk.dry_run();
    desk.press("transfer.import.run");
    let first = key_of(&desk.held[0].1);
    desk.finish_run(Err(Failure::Backend(BackendError::Storage)));
    desk.press("transfer.import.run");
    assert_eq!(key_of(&desk.held[0].1), first, "a retry is the same run");

    let done = Reply::Imported(Box::new(finished(0, 5)));
    let frame = desk.finish_run(Ok(done));
    assert!(
        frame.shows(&desk.plural("transfer.run.skipped", 5)),
        "{:?}",
        frame.texts
    );
    assert!(
        frame.shows(&desk.plural("transfer.run.created", 0)),
        "{:?}",
        frame.texts
    );
    assert!(
        !desk.can("transfer.import.run"),
        "a finished run is not offered again"
    );
}

fn key_of(request: &Request) -> Option<IdempotencyKey> {
    match request {
        Request::Run { request, .. } => request.idempotency_key.clone(),
        _ => None,
    }
}

#[test]
fn fr_other_04_gui_wizard_a_refused_dry_run_says_why() {
    let mut desk = Desk::filled(Language::En);
    desk.backend.queue(
        "import_dry_run",
        Err::<ImportRunReport, _>(BackendError::ImportTooLarge),
    );
    let frame = desk.press("transfer.import.dry_run");
    let failure = Failure::Backend(BackendError::ImportTooLarge);
    assert!(
        frame.shows(failure.message(desk.catalog())),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can("transfer.import.run"));
}

#[test]
fn fr_other_04_gui_wizard_an_unknown_code_is_shown_as_it_is() {
    let mut desk = Desk::filled(Language::En);
    let odd = ImportRunReport {
        rejected: vec![RowProblem {
            row: 2,
            column: "Email".to_owned(),
            code: ErrorCode("SOMETHING_NEW".to_owned()),
        }],
        ..report()
    };
    desk.backend
        .queue("import_dry_run", Ok::<_, BackendError>(odd));
    let frame = desk.press("transfer.import.dry_run");
    assert!(has_cell(&frame, "SOMETHING_NEW"), "{:?}", frame.texts);
}

#[test]
fn fr_other_04_gui_export_not_offered_when_denied() {
    let mut desk = Desk::new(Language::En);
    desk.press("transfer.tab.export");
    let folder = desk.screen.required("transfer.export.folder");
    desk.type_into(&folder, "/data/out");
    assert!(desk.can("transfer.export.run"));
    desk.backend.queue(
        "export_records",
        Err::<ExportedFile, _>(BackendError::AccessDenied),
    );
    let frame = desk.press("transfer.export.run");
    assert!(
        desk.shows(&frame, "transfer.export.denied"),
        "{:?}",
        frame.texts
    );
    assert!(
        !desk.can("transfer.export.run"),
        "the dialog is not offered again"
    );
    assert_eq!(desk.asked("export_records").len(), 1);
}

#[test]
fn fr_other_04_gui_export_sends_the_module_format_and_columns() {
    let folder = Folder::new("send");
    let mut desk = Desk::new(Language::En);
    desk.press("transfer.tab.export");
    desk.press("transfer.module.invoices");
    desk.press("transfer.format.xlsx");
    let label = desk.screen.tr("transfer.export.columns");
    desk.type_into(&label, "number, total");
    let target = desk.screen.required("transfer.export.folder");
    desk.type_into(&target, &folder.0.to_string_lossy());
    desk.backend.queue(
        "export_records",
        Ok::<_, BackendError>(exported("invoices.xlsx", b"PK")),
    );
    let frame = desk.press("transfer.export.run");
    let sent = desk.asked("export_records");
    assert_eq!(sent.len(), 1, "{sent:?}");
    for part in ["Xlsx", "Invoices", "number", "total"] {
        assert!(sent[0].contains(part), "{part}: {sent:?}");
    }
    assert!(frame.shows("invoices.xlsx"), "{:?}", frame.texts);
    assert_eq!(
        std::fs::read(folder.0.join("invoices.xlsx")).expect("the file"),
        b"PK"
    );
}

#[test]
fn fr_other_04_gui_export_an_invalid_column_is_not_sent() {
    let mut desk = Desk::new(Language::En);
    desk.press("transfer.tab.export");
    let label = desk.screen.tr("transfer.export.columns");
    desk.type_into(&label, "Not A Column!");
    let target = desk.screen.required("transfer.export.folder");
    desk.type_into(&target, "/data/out");
    let frame = desk.sync();
    assert!(
        desk.shows(&frame, "transfer.export.columns_invalid"),
        "{:?}",
        frame.texts
    );
    assert!(!desk.can("transfer.export.run"));
    assert!(desk.asked("export_records").is_empty());
}

#[test]
fn fr_other_04_gui_export_never_overwrites_a_file() {
    let folder = Folder::new("keep");
    std::fs::write(folder.0.join("clients.csv"), b"mine").expect("a file");
    let backend = MockBackend::new();
    backend.queue(
        "export_records",
        Ok::<_, BackendError>(exported("clients.csv", b"new")),
    );
    let request = ExportRecords {
        format: TabularFormat::Csv,
        query: ExportQuery::Clients(ClientQuery::default()),
        columns: Vec::new(),
    };
    let result = handle(
        &backend,
        &backend,
        Request::Export {
            request,
            folder: folder.0.clone(),
        },
    );
    assert_eq!(
        result.err(),
        Some(Failure::Backend(BackendError::DestinationRejected(
            PathRejection::AlreadyExists
        )))
    );
    assert_eq!(
        std::fs::read(folder.0.join("clients.csv")).expect("the file"),
        b"mine"
    );
}

#[test]
fn fr_other_04_gui_export_refuses_a_name_that_leaves_the_folder() {
    let folder = Folder::new("escape");
    let backend = MockBackend::new();
    backend.queue(
        "export_records",
        Ok::<_, BackendError>(exported("../x.csv", b"new")),
    );
    let request = ExportRecords {
        format: TabularFormat::Csv,
        query: ExportQuery::Clients(ClientQuery::default()),
        columns: Vec::new(),
    };
    let result = handle(
        &backend,
        &backend,
        Request::Export {
            request,
            folder: folder.0.clone(),
        },
    );
    assert_eq!(
        result.err(),
        Some(Failure::Backend(BackendError::InvalidValue))
    );
}

/// The statement of the client "Aster", with the generate and open answers queued.
fn statement_desk(language: Language) -> Desk {
    let mut desk = Desk::new(language);
    let client = desk
        .backend
        .create_client(&new_client(), None)
        .expect("a client");
    desk.press("transfer.tab.statement");
    desk.press("transfer.statement.choose");
    desk.press_named(&format!("Aster · {}", client.code));
    desk
}

#[test]
fn fr_other_04_gui_statement() {
    let mut desk = statement_desk(Language::It);
    assert!(
        desk.can("transfer.statement.generate"),
        "a client is chosen: {:?}",
        desk.sync().texts
    );
    desk.press("transfer.language.en");
    desk.backend
        .queue("document_generate", Ok::<_, BackendError>(rendition()));
    desk.backend
        .queue("document_open", Ok::<_, BackendError>(DesktopOutcome::Done));
    let frame = desk.press("transfer.statement.generate");
    let sent = desk.asked("document_generate");
    assert_eq!(sent.len(), 1, "{sent:?}");
    assert!(sent[0].contains("AccountStatement"), "{sent:?}");
    assert!(
        sent[0].contains("language: En"),
        "the chosen language, not the window's: {sent:?}"
    );
    assert!(
        sent[0].contains("template: None"),
        "the built-in template: {sent:?}"
    );
    let opened = desk.asked("document_open");
    assert_eq!(opened.len(), 1, "{opened:?}");
    assert!(opened[0].contains("Open"), "{opened:?}");
    assert!(
        desk.shows(&frame, "transfer.statement.opened"),
        "{:?}",
        frame.texts
    );
}

#[test]
fn fr_other_04_gui_statement_in_italian() {
    let mut desk = statement_desk(Language::En);
    desk.press("transfer.language.it");
    desk.backend
        .queue("document_generate", Ok::<_, BackendError>(rendition()));
    desk.backend
        .queue("document_open", Ok::<_, BackendError>(DesktopOutcome::Done));
    desk.press("transfer.statement.generate");
    let sent = desk.asked("document_generate");
    assert!(sent[0].contains("language: It"), "{sent:?}");
}

#[test]
fn fr_other_04_gui_statement_needs_a_client() {
    let mut desk = Desk::new(Language::En);
    desk.press("transfer.tab.statement");
    assert!(!desk.can("transfer.statement.generate"));
    assert!(desk.asked("document_generate").is_empty());
}

#[test]
fn fr_other_04_gui_statement_without_a_handler_keeps_the_document() {
    let mut desk = statement_desk(Language::En);
    desk.backend
        .queue("document_generate", Ok::<_, BackendError>(rendition()));
    desk.backend.queue(
        "document_open",
        Ok::<_, BackendError>(DesktopOutcome::Unavailable(DesktopUnavailable::NoHandler)),
    );
    let frame = desk.press("transfer.statement.generate");
    assert!(
        desk.shows(&frame, "transfer.statement.generated"),
        "{:?}",
        frame.texts
    );
    assert!(
        desk.shows(&frame, "transfer.statement.no_handler"),
        "{:?}",
        frame.texts
    );
}

#[test]
fn fr_other_04_gui_statement_refused_says_why() {
    let mut desk = statement_desk(Language::En);
    desk.backend.queue(
        "document_generate",
        Err::<RenditionView, _>(BackendError::NotFound),
    );
    let frame = desk.press("transfer.statement.generate");
    let failure = Failure::Backend(BackendError::NotFound);
    assert!(
        frame.shows(failure.message(desk.catalog())),
        "{:?}",
        frame.texts
    );
    assert!(desk.asked("document_open").is_empty());
}
