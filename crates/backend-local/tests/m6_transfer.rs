//! Structured export, import and the client account statement through the
//! composed backends (FR-72 to FR-79, NFR-M6-06, NFR-M6-12): an export is
//! offered only where the caller's mode and policy allow the Export capability,
//! an import is keyed and never creates a record twice, hostile files are
//! refused or read as plain text, and the statement of a client carries the
//! authoritative balance in both languages. The interrupted-run case, which
//! needs a fault inside the run, is in the unit tests of the composition.

#[allow(dead_code)]
#[path = "support/profile.rs"]
mod profile;

use std::fs;

use profile::{Profile, isolated};
use serde_json::Value;
use wl_application::{BusinessStore, ProfileCatalog, documents::RenditionTx};
use wl_backend_api::{
    AccessMode, AllocationInput, ArchiveChoice, BackendError, CancelToken, CashAmounts, CivilDate,
    CivilDateTime, ClientId, ClientQuery, ColumnId, CrmBackend, DateOrder, DocumentSettingsAdmin,
    DocumentTarget, DocumentType, Execution, ExportQuery, ExportRecords, ExternalInterface,
    FieldMapping, FinanceBackend, GenerateDocument, IdempotencyKey, ImportRequest, ImportScenario,
    ImportSource, InvoiceDetail, IssueDocumentOptions, IssueInvoice, ItemPricing, Language, Locale,
    NewCashMovement, NewClient, NewInvoiceDraft, NewJob, NumberLocale, OperationStage, Outcome,
    PageRequest, PartyKind, PdfFormat, PricingMode, ProgressSink, RateChoice, RecordKind,
    RecordRef, RenditionId, TabularFormat, TransferBackend, WorkBackend,
};
use wl_backend_local::LocalBackend;
use wl_persistence::{SqliteBusinessStore, SqliteProfileCatalog};

struct Quiet;

impl ProgressSink for Quiet {
    fn stage(&self, _: OperationStage) {}
}

fn cli() -> LocalBackend {
    LocalBackend::cli().unwrap()
}

fn mcp() -> LocalBackend {
    LocalBackend::mcp().unwrap()
}

fn client(name: &str) -> NewClient {
    NewClient {
        kind: PartyKind::Client,
        name: name.into(),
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
        locale: Some(Locale::It),
        emails: Vec::new(),
        phones: Vec::new(),
        currency: None,
        minimum_fee: None,
        invoice_threshold: None,
        invoice_period: None,
        payment_terms_days: None,
    }
}

fn export_clients(format: TabularFormat) -> ExportRecords {
    ExportRecords {
        format,
        query: ExportQuery::Clients(ClientQuery::default()),
        columns: Vec::new(),
    }
}

/// A client import of the one column "Name".
fn import(csv: &str, key: Option<&str>) -> ImportRequest {
    import_bytes(csv.as_bytes().to_vec(), TabularFormat::Csv, key)
}

fn import_bytes(bytes: Vec<u8>, format: TabularFormat, key: Option<&str>) -> ImportRequest {
    ImportRequest {
        scenario: ImportScenario::Clients,
        format,
        source: ImportSource::Inline(bytes),
        sheet: None,
        mapping: vec![FieldMapping {
            column: "Name".into(),
            target: "name".into(),
        }],
        numbers: NumberLocale {
            decimal: ',',
            group: Some('.'),
        },
        dates: DateOrder::Dmy,
        idempotency_key: key.map(|key| IdempotencyKey(key.into())),
    }
}

fn client_names(backend: &impl CrmBackend) -> Vec<String> {
    let mut names = Vec::new();
    let mut page = PageRequest {
        limit: Some(500),
        cursor: None,
    };
    loop {
        let rows = backend
            .list_clients(&ClientQuery::default(), &page)
            .unwrap();
        names.extend(rows.rows.into_iter().map(|row| row.name));
        match rows.next {
            Some(cursor) => page.cursor = Some(cursor),
            None => return names,
        }
    }
}

#[test]
fn fr_other_04_export_gate() {
    isolated("fr_other_04_export_gate", |profile| {
        profile
            .gui
            .create_client(&client("Synthetic Gate"), None)
            .unwrap();
        let request = export_clients(TabularFormat::Csv);
        let cancel = CancelToken::default();

        // Disabled: refused to both external interfaces.
        for external in [cli(), mcp()] {
            assert_eq!(
                external.export_records(&request, &cancel).unwrap_err(),
                BackendError::AccessDenied
            );
        }

        // The command line may export in Read-only; the Export capability is
        // a read.
        profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
        let file = cli().export_records(&request, &cancel).unwrap();
        assert_eq!(file.file_name, "clients.csv");
        assert_eq!(file.media_type, "text/csv");
        assert_eq!(file.sha256.len(), 64);
        assert!(file.complete);
        let text = String::from_utf8(file.bytes).unwrap();
        assert!(text.contains("Synthetic Gate"), "{text}");

        // The MCP server never exports, in any mode.
        for mode in [AccessMode::ReadOnly, AccessMode::ReadWrite] {
            profile.set_mode(ExternalInterface::Mcp, mode);
            assert_eq!(
                mcp().export_records(&request, &cancel).unwrap_err(),
                BackendError::AccessDenied
            );
        }

        // Back to Disabled for the command line.
        profile.set_mode(ExternalInterface::Cli, AccessMode::Disabled);
        assert_eq!(
            cli().export_records(&request, &cancel).unwrap_err(),
            BackendError::AccessDenied
        );

        // The owner's graphical interface may always export, in every format.
        for (format, name) in [
            (TabularFormat::Csv, "clients.csv"),
            (TabularFormat::Json, "clients.json"),
            (TabularFormat::Xlsx, "clients.xlsx"),
        ] {
            let file = profile
                .gui
                .export_records(&export_clients(format), &cancel)
                .unwrap();
            assert_eq!(file.file_name, name);
            assert!(!file.bytes.is_empty());
        }
    });
}

#[test]
fn fr_other_04_export_neutralises_formulas_and_refuses_unknown_columns() {
    isolated(
        "fr_other_04_export_neutralises_formulas_and_refuses_unknown_columns",
        |profile| {
            profile
                .gui
                .create_client(&client("=cmd|' /C calc'!A0"), None)
                .unwrap();
            let cancel = CancelToken::default();
            let file = profile
                .gui
                .export_records(&export_clients(TabularFormat::Csv), &cancel)
                .unwrap();
            let text = String::from_utf8(file.bytes).unwrap();
            assert!(text.contains("'=cmd"), "{text}");
            assert!(!text.contains(",=cmd"), "{text}");

            let mut named = export_clients(TabularFormat::Csv);
            named.columns = vec![ColumnId::new("name").unwrap()];
            let file = profile.gui.export_records(&named, &cancel).unwrap();
            let text = String::from_utf8(file.bytes).unwrap();
            assert_eq!(
                text.lines().next().unwrap().trim_start_matches('\u{feff}'),
                "name"
            );

            named.columns = vec![ColumnId::new("no_such_column").unwrap()];
            assert!(profile.gui.export_records(&named, &cancel).is_err());
        },
    );
}

#[test]
fn fr_other_04_dry_run_writes_nothing_and_a_run_is_keyed() {
    isolated(
        "fr_other_04_dry_run_writes_nothing_and_a_run_is_keyed",
        |profile| {
            let csv = "Name\r\nAlfa Synthetic\r\nBeta Synthetic\r\n\r\n";
            let cancel = CancelToken::default();

            // Read-only may rehearse an import and never run one.
            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadOnly);
            let dry = cli().import_dry_run(&import(csv, None), &cancel).unwrap();
            assert_eq!((dry.run, dry.rows, dry.valid, dry.created), (None, 2, 2, 0));
            assert!(client_names(&cli()).is_empty());
            assert_eq!(
                cli()
                    .import_run(&import(csv, Some("run-ro")), &cancel, &Quiet)
                    .unwrap_err(),
                BackendError::AccessDenied
            );

            profile.set_mode(ExternalInterface::Cli, AccessMode::ReadWrite);
            // A run without its key is refused before anything is written.
            assert!(
                cli()
                    .import_run(&import(csv, None), &cancel, &Quiet)
                    .is_err()
            );

            let first = cli()
                .import_run(&import(csv, Some("run-one")), &cancel, &Quiet)
                .unwrap();
            assert_eq!((first.rows, first.created, first.skipped_done), (2, 2, 0));
            let id = first.run.expect("a stored run");

            // The same file again finds the finished run: nothing is created twice.
            let again = cli()
                .import_run(&import(csv, Some("run-two")), &cancel, &Quiet)
                .unwrap();
            assert_eq!(again.run, Some(id));
            assert_eq!(again.created, 2);
            let mut names = client_names(&cli());
            names.sort();
            assert_eq!(names, ["Alfa Synthetic", "Beta Synthetic"]);

            assert_eq!(cli().import_get(id).unwrap(), first);

            // MCP never imports.
            profile.set_mode(ExternalInterface::Mcp, AccessMode::ReadWrite);
            assert_eq!(
                mcp()
                    .import_dry_run(&import(csv, None), &cancel)
                    .unwrap_err(),
                BackendError::AccessDenied
            );
        },
    );
}

#[test]
fn fr_other_04_rows_with_a_problem_are_reported_by_code_and_column() {
    isolated(
        "fr_other_04_rows_with_a_problem_are_reported_by_code_and_column",
        |profile| {
            let cancel = CancelToken::default();
            let csv = "Name\r\nGood Synthetic\r\n\"\"\r\n";
            let report = profile
                .gui
                .import_run(&import(csv, Some("run-rows")), &cancel, &Quiet)
                .unwrap();
            assert_eq!((report.rows, report.valid, report.created), (2, 1, 1));
            let [problem] = &report.rejected[..] else {
                panic!("one rejected row: {report:?}");
            };
            assert_eq!((problem.row, problem.column.as_str()), (2, "Name"));
        },
    );
}

#[test]
fn fr_other_04_hostile_set() {
    isolated("fr_other_04_hostile_set", |profile| {
        let cancel = CancelToken::default();
        let gui = &profile.gui;

        // Formula-looking cells are plain text, kept as written.
        let formulas = "Name\r\n=cmd|' /C calc'!A0\r\n+SUM(A1)\r\n@HYPERLINK(1)\r\n";
        let report = gui
            .import_run(&import(formulas, Some("run-formulas")), &cancel, &Quiet)
            .unwrap();
        assert_eq!((report.rows, report.created), (3, 3));
        let mut names = client_names(&profile.gui);
        names.sort();
        assert_eq!(names, ["+SUM(A1)", "=cmd|' /C calc'!A0", "@HYPERLINK(1)"]);

        // A zip with more entries than a spreadsheet may hold.
        let names: Vec<String> = (0..1_001).map(|n| format!("pad/{n}.txt")).collect();
        let entries: Vec<(&str, &[u8])> = names.iter().map(|n| (n.as_str(), &b""[..])).collect();
        let bomb = import_bytes(stored_zip(&entries), TabularFormat::Xlsx, Some("run-bomb"));
        assert_eq!(
            gui.import_dry_run(&bomb, &cancel).unwrap_err(),
            BackendError::ImportTooLarge
        );
        assert_eq!(
            gui.import_run(&bomb, &cancel, &Quiet).unwrap_err(),
            BackendError::ImportTooLarge
        );

        // A package with an external link.
        let linked = stored_zip(&[
            ("[Content_Types].xml", b"<Types/>"),
            ("xl/externalLinks/externalLink1.xml", b"<externalLink/>"),
        ]);
        let linked = import_bytes(linked, TabularFormat::Xlsx, Some("run-linked"));
        assert_eq!(
            gui.import_dry_run(&linked, &cancel).unwrap_err(),
            BackendError::ImportUnsafeEntry
        );

        // 300 MiB of inline payload.
        let huge = import_bytes(vec![b'a'; 300 << 20], TabularFormat::Csv, Some("run-huge"));
        assert_eq!(
            gui.import_dry_run(&huge, &cancel).unwrap_err(),
            BackendError::ImportTooLarge
        );
        assert_eq!(
            gui.import_run(&huge, &cancel, &Quiet).unwrap_err(),
            BackendError::ImportTooLarge
        );
        drop(huge);

        // No refusal and no report names a cell value.
        let secret = "SENTINEL-cell-value";
        let rejected = import(
            &format!("Name,Other\r\n\"\",{secret}\r\n"),
            Some("run-secret"),
        );
        let report = gui.import_run(&rejected, &cancel, &Quiet).unwrap();
        assert_eq!(report.rejected.len(), 1);
        assert!(!format!("{report:?}").contains(secret));
        let again = gui.import_get(report.run.unwrap()).unwrap();
        assert!(!format!("{again:?}").contains(secret));
    });
}

// --- the statement ---------------------------------------------------------

const ISSUE_ON: &str = "2026-01-10";
const PAID_ON: &str = "2026-01-20";

fn day(text: &str) -> CivilDate {
    CivilDate::parse(text).unwrap()
}

fn issued_invoice(gui: &wl_backend_local::GuiBackend, client: ClientId) -> InvoiceDetail {
    let job = NewJob {
        client,
        project: None,
        contact: None,
        name: "Synthetic job".into(),
        client_reference: None,
        po_number: None,
        service_group: None,
        service: None,
        currency: Some("EUR".into()),
        pricing: ItemPricing {
            mode: PricingMode::Flat,
            unit: None,
            quantity: None,
            conversion: None,
            rate: RateChoice::Manual("1000.00".into()),
        },
        assigned_at: None,
        deadline_at: None,
        work_notes: None,
        instructions: None,
        special_statuses: Vec::new(),
    };
    let job = gui.create_job(&job, None).unwrap();
    gui.complete_job(
        job.id,
        job.revision,
        CivilDateTime::parse("2025-12-15T09:00").unwrap(),
    )
    .unwrap();
    let draft = NewInvoiceDraft {
        client,
        currency: "EUR".into(),
        jobs: vec![job.id],
        components: Vec::new(),
        notes: None,
        due_on: None,
    };
    let draft = gui.create_invoice_draft(&draft, None).unwrap();
    let request = IssueInvoice {
        document: IssueDocumentOptions {
            template: None,
            language: None,
            format: ArchiveChoice::OrdinaryConfirmed,
        },
        issue_on: day(ISSUE_ON),
        due_on: None,
        rate: None,
    };
    let cancel = CancelToken::default();
    let run =
        |execution| gui.issue_invoice(draft.id, draft.revision, &request, None, execution, &cancel);
    let Ok(Outcome::Planned(plan)) = run(Execution::DryRun) else {
        panic!("no plan");
    };
    match run(Execution::Confirm(plan.token)) {
        Ok(Outcome::Applied(issued)) => issued,
        other => panic!("not issued: {other:?}"),
    }
}

fn payment_of(client: ClientId, invoice: &InvoiceDetail, amount: &str) -> NewCashMovement {
    NewCashMovement {
        client,
        currency: "EUR".into(),
        date: day(PAID_ON),
        amounts: CashAmounts::Gross(amount.into()),
        rate: None,
        fee: None,
        method: None,
        reference: None,
        notes: None,
        allocations: vec![AllocationInput {
            document: DocumentTarget::Invoice(invoice.id),
            document_amount: amount.into(),
            cash_amount: None,
            effective_on: None,
        }],
    }
}

fn data_of(profile: &Profile, id: RenditionId) -> Value {
    let store = SqliteBusinessStore::registered(SqliteProfileCatalog::new(&profile.root));
    let row = store
        .read(|tx| tx.rendition(id))
        .unwrap()
        .expect("a stored rendition");
    let active = SqliteProfileCatalog::new(&profile.root)
        .active()
        .unwrap()
        .expect("an active dataset");
    let mut pending = vec![active.location.directory().join("files")];
    while let Some(directory) = pending.pop() {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path
                .file_name()
                .is_some_and(|name| *name == *row.snapshot_sha256)
            {
                return serde_json::from_slice(&fs::read(path).unwrap()).unwrap();
            }
        }
    }
    panic!(
        "the snapshot {} is not in the content store",
        row.snapshot_sha256
    );
}

/// Removes every display member and the language code.
fn authoritative(mut value: Value) -> Value {
    fn strip(value: &mut Value) {
        match value {
            Value::Object(map) => {
                map.remove("display");
                map.values_mut().for_each(strip);
            }
            Value::Array(items) => items.iter_mut().for_each(strip),
            _ => {}
        }
    }
    strip(&mut value);
    value["document"]["language"].take();
    value
}

#[test]
fn fr_other_04_statement() {
    isolated("fr_other_04_statement", |profile| {
        let gui = &profile.gui;
        let client = gui
            .create_client(&client("Statement Synthetic"), None)
            .unwrap()
            .id;
        let invoice = issued_invoice(gui, client);
        let movement = payment_of(client, &invoice, "400.00");
        let paid = gui.record_payment(&movement, None, Execution::DryRun);
        let Ok(Outcome::Planned(plan)) = paid else {
            panic!("no plan: {paid:?}");
        };
        gui.record_payment(&movement, None, Execution::Confirm(plan.token))
            .unwrap();

        let generate = |language, key: &str| {
            let request = GenerateDocument {
                record: RecordRef {
                    kind: RecordKind::Client,
                    id: client.0,
                    code: None,
                    number: None,
                },
                doc_type: DocumentType::AccountStatement,
                period: Some((day("2026-01-01"), day("2026-01-31"))),
                template: None,
                language,
                format: PdfFormat::Pdf,
            };
            let view = gui
                .document_generate(
                    &request,
                    &IdempotencyKey(key.into()),
                    &CancelToken::default(),
                )
                .unwrap();
            data_of(profile, view.id)
        };
        let italian = generate(Language::It, "fr-other-04-statement-it");
        let english = generate(Language::En, "fr-other-04-statement-en");

        assert_eq!(
            authoritative(italian.clone()),
            authoritative(english.clone())
        );
        for data in [&italian, &english] {
            assert_eq!(data["balances"][0]["opening"]["amount"], "0.00");
            assert_eq!(data["balances"][0]["closing"]["amount"], "600.00");
        }
        assert_eq!(italian["balances"][0]["closing"]["display"], "600,00 €");
        assert_eq!(english["balances"][0]["closing"]["display"], "€600.00");
        let kinds: Vec<&str> = italian["entries"]
            .as_array()
            .unwrap()
            .iter()
            .map(|entry| entry["kind"].as_str().unwrap())
            .collect();
        assert_eq!(kinds, ["invoice", "payment"]);
    });
}

// --- a stored zip, written by hand so that no archive crate is needed -------

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for byte in data {
        crc ^= u32::from(*byte);
        for _ in 0..8 {
            crc = if crc & 1 == 1 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

fn stored_zip(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let offset = out.len() as u32;
        let crc = crc32(data);
        let size = data.len() as u32;
        let name = name.as_bytes();
        // Local header.
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        out.extend(crc.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend(size.to_le_bytes());
        out.extend((name.len() as u16).to_le_bytes());
        out.extend(0u16.to_le_bytes());
        out.extend(name);
        out.extend(*data);
        // Central directory entry.
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend([20, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0x21, 0]);
        central.extend(crc.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend(size.to_le_bytes());
        central.extend((name.len() as u16).to_le_bytes());
        central.extend([0u8; 12]);
        central.extend(offset.to_le_bytes());
        central.extend(name);
    }
    let directory_at = out.len() as u32;
    let directory_size = central.len() as u32;
    out.extend(central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend((entries.len() as u16).to_le_bytes());
    out.extend(directory_size.to_le_bytes());
    out.extend(directory_at.to_le_bytes());
    out.extend(0u16.to_le_bytes());
    out
}
