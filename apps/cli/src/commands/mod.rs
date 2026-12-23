//! One module per aggregate. Each declares its subcommands together with the
//! backend operation each one runs, and turns their arguments into requests.

/// A set of subcommands and the operation of each. A variant that only groups
/// further subcommands names none.
macro_rules! subcommands {
    ($name:ident { $($(#[$attribute:meta])* $variant:ident($options:ty) $(=> $operation:ident)?,)+ }) => {
        #[derive(Debug, clap::Subcommand)]
        pub enum $name {
            $($(#[$attribute])* $variant($options),)+
        }

        impl $name {
            #[cfg(test)]
            pub const OPERATIONS: &[wl_backend_api::OperationId] =
                &[$($(wl_backend_api::OperationId::$operation,)?)+];
        }
    };
}

pub mod batch;
pub mod calendar;
pub mod catalog;
pub mod clients;
pub mod contacts;
pub mod credit_notes;
pub mod dashboard;
pub mod demo;
pub mod documents;
pub mod export;
pub mod finance;
pub mod history;
pub mod import;
pub mod invoices;
pub mod issuer;
pub mod kb;
pub mod migration;
pub mod payments;
pub mod prices;
pub mod proposal;
pub mod quotes;
pub mod rates;
pub mod refunds;
pub mod reminder;
pub mod search;
pub mod settlements;
pub mod templates;
pub mod time;
pub mod timer;
pub mod work;

use wl_backend_api::{
    BackendError, BusinessBackend, CancelToken, DocumentBackend, ExportFormat, ExportRecords,
    ExportRequest, ExportedFile, FinanceBackend, ProposalBackend, RenditionId, ReportKind,
    SaveWhat, TemplateBackend, TransferBackend,
};

use crate::args::Command;
use crate::exit::{Failure, INCOMPLETE_BUNDLE_STATUS};
use crate::output::{self, Format, Reply};

/// What a command leaves to print.
pub enum Answer<'a> {
    Reply(Reply),
    /// An export is the document itself, in the form `--format` names, so it is
    /// asked for only when that form is known.
    Export {
        backend: &'a dyn FinanceBackend,
        report: ReportKind,
    },
    /// The stored bytes of a document, asked for only when stdout can take
    /// them.
    File {
        backend: &'a dyn DocumentBackend,
        id: RenditionId,
        what: SaveWhat,
    },
    /// The records of a module as one file, asked for only when stdout can take
    /// it.
    Records {
        backend: &'a dyn TransferBackend,
        request: ExportRecords,
    },
    /// The pages of a document, rendered only when stdout can take them (as a
    /// Netpbm stream) or when the metadata alone is asked for.
    Pages {
        backend: &'a dyn DocumentBackend,
        preview: documents::Preview,
    },
}

/// What one command writes.
#[derive(Debug, PartialEq, Eq)]
pub struct Printed {
    pub stdout: Vec<u8>,
    /// The line for stderr about an answer that is not complete. The bytes
    /// are still written; the exit status says that something is missing.
    pub incomplete: Option<String>,
}

impl Printed {
    fn text(text: String) -> Self {
        Self {
            stdout: text.into_bytes(),
            incomplete: None,
        }
    }

    fn bytes(stdout: Vec<u8>) -> Self {
        Self {
            stdout,
            incomplete: None,
        }
    }

    fn file(file: ExportedFile) -> Self {
        let incomplete = (!file.complete).then(|| {
            serde_json::json!({
                "error": {
                    "code": "BUNDLE_INCOMPLETE",
                    "reason": null,
                    "field": null,
                    "omitted": file.omitted,
                },
                "exit": INCOMPLETE_BUNDLE_STATUS,
            })
            .to_string()
        });
        Self {
            stdout: file.bytes,
            incomplete,
        }
    }

    /// Exit status of the command once its output is written.
    pub fn status(&self) -> u8 {
        if self.incomplete.is_some() {
            INCOMPLETE_BUNDLE_STATUS
        } else {
            0
        }
    }
}

impl std::fmt::Debug for Answer<'_> {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Reply(reply) => reply.fmt(formatter),
            Self::Export { report, .. } => formatter.debug_tuple("Export").field(report).finish(),
            Self::File { id, what, .. } => {
                formatter.debug_tuple("File").field(id).field(what).finish()
            }
            Self::Records { request, .. } => {
                formatter.debug_tuple("Records").field(request).finish()
            }
            Self::Pages { preview, .. } => formatter.debug_tuple("Pages").field(preview).finish(),
        }
    }
}

impl<'a> Answer<'a> {
    pub fn export(backend: &'a dyn FinanceBackend, report: ReportKind) -> Self {
        Self::Export { backend, report }
    }

    /// Everything for stdout. `terminal` says that stdout is one, which
    /// refuses the bytes of a document. Without a `format` the answer is JSON,
    /// except for the pages of a preview, which are then the stream.
    pub fn render(&self, format: Option<Format>, terminal: bool) -> Result<Printed, Failure> {
        let stream = format.is_none();
        let format = format.unwrap_or_default();
        match self {
            Self::Pages { .. } if stream && terminal => Err(BackendError::StdoutIsTerminal.into()),
            Self::Pages { backend, preview } => {
                let pages = documents::preview_pages(*backend, preview)?;
                if stream {
                    output::pam(&pages.pages).map(Printed::bytes)
                } else {
                    output::page_metadata(&pages)?
                        .render(format)
                        .map(Printed::text)
                }
            }
            Self::Reply(reply) => reply.render(format).map(Printed::text),
            Self::Export { backend, report } => {
                let request = ExportRequest {
                    report: report.clone(),
                    format: export_format(format)?,
                };
                Ok(Printed::text(backend.export_report(&request)?.content))
            }
            Self::File { .. } | Self::Records { .. } if terminal => {
                Err(BackendError::StdoutIsTerminal.into())
            }
            Self::Records { backend, request } => {
                let file = backend.export_records(request, &CancelToken::default())?;
                Ok(Printed::file(file))
            }
            Self::File { backend, id, what } => {
                let file = match what {
                    SaveWhat::Pdf => backend.document_export_pdf(*id),
                    SaveWhat::Bundle => backend.document_export_bundle(*id),
                };
                Ok(Printed::file(file?))
            }
        }
    }
}

/// A report has no table form.
fn export_format(format: Format) -> Result<ExportFormat, Failure> {
    match format {
        Format::Csv => Ok(ExportFormat::Csv),
        Format::Json => Ok(ExportFormat::Json),
        _ => Err(Failure::Usage),
    }
}

pub fn run<
    B: BusinessBackend + DocumentBackend + TemplateBackend + ProposalBackend + TransferBackend,
>(
    backend: &B,
    command: Command,
) -> Result<Answer<'_>, Failure> {
    let reply = match command {
        Command::Clients { action } => clients::run(backend, action),
        Command::Contacts { action } => contacts::run(backend, action),
        Command::History { action } => history::run(backend, action),
        Command::ServiceGroups { action } => catalog::service_groups(backend, action),
        Command::Services { action } => catalog::services(backend, action),
        Command::Units { action } => catalog::units(backend, action),
        Command::Ratios { action } => catalog::ratios(backend, action),
        Command::Prices { action } => prices::run(backend, action),
        Command::Workflow { action } => work::workflow(backend, action),
        Command::SpecialStatuses { action } => work::special_statuses(backend, action),
        Command::Projects { action } => work::projects(backend, action),
        Command::Jobs { action } => work::jobs(backend, action),
        Command::Quotes { action } => quotes::run(backend, action),
        Command::Invoices { action } => invoices::run(backend, action),
        Command::CreditNotes { action } => credit_notes::run(backend, action),
        Command::Payments { action } => payments::run(backend, action),
        Command::Refunds { action } => refunds::run(backend, action),
        Command::Settlements { action } => settlements::run(backend, action),
        Command::Adjustments { action } => settlements::adjustments(backend, action),
        Command::Account { action } => finance::account(backend, action),
        Command::Finance { action } => return finance::run(backend, action),
        Command::Batch { action } => batch::run(backend, action),
        Command::Rates { action } => rates::run(backend, action),
        Command::Numbering { action } => rates::numbering(backend, action),
        Command::Demo { action } => demo::run(backend, action),
        Command::Document { action } => return documents::run(backend, action),
        Command::Issuer { action } => issuer::run(backend, action),
        Command::Template { action } => templates::run(backend, action),
        Command::Proposal { action } => proposal::run(backend, action),
        Command::Search(args) => search::run(backend, args),
        Command::Dashboard(args) => dashboard::run(backend, args),
        Command::Calendar(args) => calendar::run(backend, args),
        Command::Reminder(args) => reminder::run(backend, args),
        Command::Timer(args) => timer::run(backend, args),
        Command::Time(args) => time::run(backend, args),
        Command::Kb(args) => kb::run(backend, args),
        Command::Export(args) => return export::run(backend, args),
        Command::Import(args) => import::run(backend, args),
        Command::Migration(args) => migration::run(backend, args),
    };
    reply.map(Answer::Reply)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::args::Args;
    use crate::output::Format;
    use clap::Parser;
    use std::collections::HashSet;
    use wl_backend_api::{Exposure, OperationId, mock::MockBackend};

    mod preview;
    mod proposals;
    mod search_cal;
    mod transfer;

    /// Run by `main` before any command.
    const PREFLIGHT: OperationId = OperationId::SessionCheck;

    #[test]
    fn the_declared_operations_are_those_the_registry_offers_the_cli() {
        let declared: HashSet<OperationId> = [
            &[PREFLIGHT][..],
            clients::Clients::OPERATIONS,
            contacts::Contacts::OPERATIONS,
            history::History::OPERATIONS,
            catalog::ServiceGroups::OPERATIONS,
            catalog::Services::OPERATIONS,
            catalog::Units::OPERATIONS,
            catalog::Ratios::OPERATIONS,
            prices::Prices::OPERATIONS,
            work::Workflow::OPERATIONS,
            work::SpecialStatuses::OPERATIONS,
            work::Projects::OPERATIONS,
            work::Jobs::OPERATIONS,
            quotes::Quotes::OPERATIONS,
            invoices::Invoices::OPERATIONS,
            invoices::Drafts::OPERATIONS,
            credit_notes::CreditNotes::OPERATIONS,
            credit_notes::Drafts::OPERATIONS,
            rates::Rates::OPERATIONS,
            rates::Numbering::OPERATIONS,
            payments::Payments::OPERATIONS,
            refunds::Refunds::OPERATIONS,
            settlements::Settlements::OPERATIONS,
            settlements::Adjustments::OPERATIONS,
            finance::Account::OPERATIONS,
            finance::Finance::OPERATIONS,
            batch::Batch::OPERATIONS,
            batch::Invoices::OPERATIONS,
            batch::Payments::OPERATIONS,
            demo::Demo::OPERATIONS,
            documents::Documents::OPERATIONS,
            issuer::Issuer::OPERATIONS,
            templates::Templates::OPERATIONS,
            proposal::Proposals::OPERATIONS,
            search::Search::OPERATIONS,
            dashboard::Dashboard::OPERATIONS,
            calendar::Calendar::OPERATIONS,
            reminder::Reminders::OPERATIONS,
            timer::Timers::OPERATIONS,
            time::Entries::OPERATIONS,
            kb::Articles::OPERATIONS,
            export::OPERATIONS,
            import::Imports::OPERATIONS,
            migration::Migrations::OPERATIONS,
        ]
        .concat()
        .into_iter()
        .collect();
        let offered: HashSet<OperationId> = OperationId::ALL
            .iter()
            .copied()
            .filter(|operation| operation.spec().cli != Exposure::Hidden)
            .collect();
        assert_eq!(declared, offered);
    }

    fn run_on_mock(arguments: &[&str]) -> Result<String, Failure> {
        text(
            &parse_and_run(&MockBackend::new(), arguments)?,
            Format::Json,
        )
    }

    fn text(answer: &Answer<'_>, format: Format) -> Result<String, Failure> {
        let printed = answer.render(Some(format), false)?;
        Ok(String::from_utf8(printed.stdout).unwrap())
    }

    #[test]
    fn the_migration_report_reaches_the_backend() {
        // The run is known and nothing is queued, so it is not supported (exit 10).
        let mock = MockBackend::new();
        mock.know(wl_backend_api::RecordId::parse(ID).unwrap(), 1);
        let failure = parse_and_run(&mock, &["migration", "report", ID])
            .and_then(|answer| text(&answer, Format::Json))
            .unwrap_err();
        assert_eq!(failure.status(), 10);
        assert_eq!(mock.calls()[0].method, "migration_report");
    }

    #[test]
    fn a_command_the_backend_does_not_support_exits_10() {
        let failure = run_on_mock(&["workflow", "show"]).unwrap_err();
        assert_eq!(failure.status(), 10);
    }

    #[test]
    fn a_broken_finance_rule_exits_5() {
        use wl_backend_api::{BackendError, RuleViolation};
        let failure = Failure::from(BackendError::Rule(RuleViolation::CreditVoidOrder));
        assert_eq!(failure.status(), 5);
    }

    const ID: &str = "000000000000000000000000000000aa";

    fn parse_and_run<'a>(mock: &'a MockBackend, arguments: &[&str]) -> Result<Answer<'a>, Failure> {
        let args = Args::try_parse_from(["wordledger-cli"].iter().chain(arguments))
            .map_err(|_| Failure::Usage)?;
        run(mock, args.command)
    }

    /// The one finance call the command made, as `method(arguments)`.
    fn call_of(arguments: &[&str]) -> String {
        call_with_status(arguments, 10)
    }

    /// The one call of a read of a single record: with nothing queued the mock
    /// answers `NOT_FOUND` (exit 4), not `UNSUPPORTED` (exit 10).
    fn record_read_call_of(arguments: &[&str]) -> String {
        call_with_status(arguments, 4)
    }

    fn call_with_status(arguments: &[&str], status: u8) -> String {
        let mock = MockBackend::new();
        let failure = parse_and_run(&mock, arguments)
            .and_then(|answer| text(&answer, Format::Json))
            .unwrap_err();
        assert_eq!(
            failure.status(),
            status,
            "nothing is queued on the mock: {arguments:?}"
        );
        match mock.calls().as_slice() {
            [call] => format!("{}{}", call.method, call.arguments),
            calls => panic!("expected one call, got {calls:?}"),
        }
    }

    fn input_file(text: &str) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), text).unwrap();
        file
    }

    const ISSUE: [&str; 7] = [
        "invoices",
        "issue",
        ID,
        "--expected-revision",
        "3",
        "--issue-on",
        "2027-01-10",
    ];

    #[test]
    fn an_invoice_issue_dry_run_reaches_the_backend_as_a_dry_run() {
        let call = call_of(&[&ISSUE[..], &["--dry-run"]].concat());
        assert!(call.starts_with("issue_invoice("), "{call}");
        assert!(call.contains("issue_on: CivilDate"), "{call}");
        assert!(call.ends_with("DryRun)"), "{call}");
    }

    #[test]
    fn an_unconfirmed_invoice_issue_exits_9() {
        use wl_backend_api::{BackendError, InvoiceDetail, Outcome};
        let mock = MockBackend::new();
        mock.queue::<Outcome<InvoiceDetail>>(
            "issue_invoice",
            Err(BackendError::ConfirmationRequired),
        );
        let failure = parse_and_run(&mock, &ISSUE).unwrap_err();
        assert_eq!(failure.status(), 9);
        assert!(mock.calls()[0].arguments.ends_with("Unconfirmed)"));
    }

    #[test]
    fn an_unknown_input_field_exits_2_and_echoes_nothing() {
        let file = input_file(r#"{"synthetic_marker":"synthetic value"}"#);
        let path = file.path().to_str().unwrap();
        for command in [
            &["invoices", "calculate"][..],
            &["invoices", "draft", "create"],
            &["credit-notes", "draft", "create"],
        ] {
            let mock = MockBackend::new();
            let arguments = [command, &["--input", path]].concat();
            let failure = parse_and_run(&mock, &arguments).unwrap_err();
            assert_eq!(failure.status(), 2);
            let line = failure.line();
            assert!(
                !line.contains("synthetic") && !line.contains(path),
                "{line}"
            );
            assert!(mock.calls().is_empty());
        }
    }

    #[test]
    fn each_read_and_draft_command_calls_its_method() {
        let draft = input_file(&format!(
            r#"{{"client":"{ID}","currency":"EUR","jobs":["{ID}"],"notes":null,"due_on":null}}"#
        ));
        let credit = input_file(&format!(
            r#"{{"invoice":"{ID}","scope":"remainder","notes":null}}"#
        ));
        let calculate = input_file(&format!(r#"{{"draft":"{ID}"}}"#));
        let patch = input_file("{}");
        let [draft, credit, calculate, patch] =
            [&draft, &credit, &calculate, &patch].map(|file| file.path().to_str().unwrap());
        let cases: [(&[&str], &str); 20] = [
            (
                &["invoices", "list", "--status", "issued", "--overdue"],
                "list_invoices(",
            ),
            (&["invoices", "show", ID], "invoice("),
            (
                &["invoices", "billable", "--client", ID, "--all"],
                "billable_jobs(",
            ),
            (
                &["invoices", "calculate", "--input", calculate],
                "calculate_invoice(",
            ),
            (
                &["invoices", "draft", "create", "--input", draft],
                "create_invoice_draft(",
            ),
            (
                &[
                    "invoices",
                    "draft",
                    "update",
                    ID,
                    "--expected-revision",
                    "1",
                    "--input",
                    patch,
                ],
                "update_invoice_draft(",
            ),
            (
                &[
                    "invoices",
                    "draft",
                    "discard",
                    ID,
                    "--expected-revision",
                    "1",
                ],
                "discard_invoice_draft(",
            ),
            (
                &["invoices", "correct", ID, "--expected-revision", "1"],
                "correct_invoice(",
            ),
            (
                &[
                    "invoices",
                    "void",
                    ID,
                    "--expected-revision",
                    "1",
                    "--voided-on",
                    "2027-01-11",
                    "--reason",
                    "Synthetic",
                ],
                "void_invoice(",
            ),
            (
                &["credit-notes", "list", "--client", ID],
                "list_credit_notes(",
            ),
            (&["credit-notes", "show", ID], "credit_note("),
            (
                &["credit-notes", "draft", "create", "--input", credit],
                "create_credit_note_draft(",
            ),
            (
                &[
                    "credit-notes",
                    "draft",
                    "update",
                    ID,
                    "--expected-revision",
                    "1",
                    "--input",
                    patch,
                ],
                "update_credit_note_draft(",
            ),
            (
                &[
                    "credit-notes",
                    "draft",
                    "discard",
                    ID,
                    "--expected-revision",
                    "1",
                ],
                "discard_credit_note_draft(",
            ),
            (
                &[
                    "credit-notes",
                    "issue",
                    ID,
                    "--expected-revision",
                    "1",
                    "--issue-on",
                    "2027-01-12",
                ],
                "issue_credit_note(",
            ),
            (
                &[
                    "credit-notes",
                    "void",
                    ID,
                    "--expected-revision",
                    "1",
                    "--voided-on",
                    "2027-01-13",
                    "--reason",
                    "Synthetic",
                ],
                "void_credit_note(",
            ),
            (&["rates", "list", "--currency", "USD"], "list_rates("),
            (
                &["rates", "suggest", "USD", "--on", "2027-01-10"],
                "suggest_rate(",
            ),
            (
                &[
                    "rates",
                    "add",
                    "--currency",
                    "USD",
                    "--rate",
                    "0.91",
                    "--rate-on",
                    "2027-01-10",
                ],
                "add_rate(",
            ),
            (&["numbering", "list"], "list_numbering("),
        ];
        for (arguments, method) in cases {
            let call = call_of(arguments);
            assert!(call.starts_with(method), "{arguments:?}: {call}");
        }
    }

    #[test]
    fn a_rate_is_passed_as_entered_and_needs_its_date() {
        let rated = [&ISSUE[..], &["--rate", "0.910", "--rate-on", "2027-01-09"]].concat();
        let call = call_of(&rated);
        assert!(call.contains(r#"rate: "0.910""#), "{call}");
        for half in [["--rate", "0.91"], ["--rate-on", "2027-01-09"]] {
            let arguments = [&ISSUE[..], &half].concat();
            let failure = parse_and_run(&MockBackend::new(), &arguments).unwrap_err();
            assert_eq!(failure.status(), 2);
        }
    }

    #[test]
    fn a_rate_supersede_names_the_currency_the_revision_and_the_plan() {
        let call = call_of(&[
            "rates",
            "supersede",
            ID,
            "--expected-revision",
            "2",
            "--currency",
            "USD",
            "--rate",
            "0.92",
            "--rate-on",
            "2027-01-10",
            "--confirm",
            "token",
        ]);
        assert!(call.starts_with("supersede_rate("), "{call}");
        assert!(call.contains(r#"currency: "USD""#), "{call}");
        assert!(call.ends_with(r#"Confirm(PlanToken("token")))"#), "{call}");
    }

    #[test]
    fn a_recorded_payment_carries_its_confirmation_and_key() {
        let file = input_file(&format!(
            r#"{{"client":"{ID}","currency":"EUR","date":"2027-01-10","amounts":{{"gross":"100.00"}}}}"#
        ));
        let path = file.path().to_str().unwrap();
        for (noun, method) in [
            ("payments", "record_payment("),
            ("refunds", "record_refund("),
        ] {
            let call = call_of(&[
                noun,
                "record",
                "--input",
                path,
                "--confirm",
                "T",
                "--idempotency-key",
                "K",
            ]);
            assert!(call.starts_with(method), "{call}");
            assert!(call.contains(r#"Some(IdempotencyKey("K"))"#), "{call}");
            assert!(call.ends_with(r#"Confirm(PlanToken("T")))"#), "{call}");
        }
    }

    #[test]
    fn an_exposure_rate_is_one_override() {
        let call = call_of(&[
            "finance",
            "exposure",
            "--as-of",
            "2027-01-31",
            "--rate",
            "USD=0.98",
        ]);
        assert!(call.starts_with("valuation("), "{call}");
        let overrides = r#"overrides: [RateOverride { currency: "USD", rate: "0.98" }]"#;
        assert!(call.contains(overrides), "{call}");
    }

    #[test]
    fn an_exposure_rate_without_its_currency_is_a_usage_error() {
        let arguments = [
            "finance",
            "exposure",
            "--as-of",
            "2027-01-31",
            "--rate",
            "0.98",
        ];
        let failure = parse_and_run(&MockBackend::new(), &arguments).unwrap_err();
        assert_eq!(failure.status(), 2);
    }

    fn json_of(mock: &MockBackend, arguments: &[&str]) -> String {
        let answer = parse_and_run(mock, arguments).unwrap();
        text(&answer, Format::Json).unwrap()
    }

    #[test]
    fn a_committed_batch_is_one_object_with_the_status_of_each_item() {
        use wl_backend_api::{
            BatchId, BatchItemReport, BatchItemStatus, BatchKind, BatchReport, Outcome, RecordId,
        };
        let item = |position, status| BatchItemReport {
            position,
            status,
            results: Vec::new(),
            reason: None,
        };
        let mock = MockBackend::new();
        mock.queue(
            "commit_payment_batch",
            Ok(Outcome::Applied(BatchReport {
                id: BatchId(RecordId::parse(ID).unwrap()),
                code: "B-1".to_owned(),
                kind: BatchKind::Payments,
                finished: true,
                items: vec![
                    item(0, BatchItemStatus::Applied),
                    item(1, BatchItemStatus::Failed),
                ],
            })),
        );
        let file = input_file(r#"{"items":[]}"#);
        let path = file.path().to_str().unwrap();
        let text = json_of(
            &mock,
            &[
                "batch",
                "payments",
                "commit",
                "--input",
                path,
                "--idempotency-key",
                "K",
                "--confirm",
                "T",
            ],
        );
        assert_eq!(text.lines().count(), 1);
        let report: serde_json::Value = serde_json::from_str(&text).unwrap();
        let statuses: Vec<_> = report["applied"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["status"].as_str().unwrap())
            .collect();
        assert_eq!(statuses, ["applied", "failed"]);
    }

    #[test]
    fn a_batch_commit_needs_its_idempotency_key() {
        let file = input_file(r#"{"items":[]}"#);
        let path = file.path().to_str().unwrap();
        let arguments = [
            "batch",
            "payments",
            "commit",
            "--input",
            path,
            "--confirm",
            "T",
        ];
        let failure = parse_and_run(&MockBackend::new(), &arguments).unwrap_err();
        assert_eq!(failure.status(), 2);
    }

    #[test]
    fn an_empty_list_has_no_rows() {
        use wl_backend_api::{CashRow, Page};
        let mock = MockBackend::new();
        mock.queue(
            "list_payments",
            Ok(Page::<CashRow> {
                rows: Vec::new(),
                next: None,
                total: None,
            }),
        );
        let text = json_of(&mock, &["payments", "list"]);
        assert_eq!(text, "{\"rows\":[],\"next\":null}\n");
    }

    const SUMMARY_EXPORT: [&str; 7] = [
        "finance",
        "export",
        "summary",
        "--from",
        "2027-01-01",
        "--to",
        "2027-01-31",
    ];

    #[test]
    fn an_export_prints_the_document_as_it_is() {
        use wl_backend_api::{ExportDocument, UtcTimestamp};
        let content = "figure,amount\r\nnet_turnover,1.00\r\n";
        let mock = MockBackend::new();
        mock.queue(
            "export_report",
            Ok(ExportDocument {
                file_name: "summary.csv".to_owned(),
                media_type: "text/csv".to_owned(),
                content: content.to_owned(),
                policy: "synthetic".to_owned(),
                generated_at: UtcTimestamp::from_unix_millis(0).unwrap(),
            }),
        );
        let answer = parse_and_run(&mock, &SUMMARY_EXPORT).unwrap();
        assert_eq!(text(&answer, Format::Csv).unwrap(), content);
        assert!(mock.calls()[0].arguments.contains("format: Csv"));
    }

    #[test]
    fn an_export_has_no_table_form() {
        let mock = MockBackend::new();
        let answer = parse_and_run(&mock, &SUMMARY_EXPORT).unwrap();
        assert_eq!(text(&answer, Format::Table).unwrap_err().status(), 2);
        assert!(mock.calls().is_empty());
    }

    fn exported_file(bytes: Vec<u8>, omitted: Vec<String>) -> ExportedFile {
        ExportedFile {
            file_name: "synthetic.zip".to_owned(),
            media_type: "application/zip".to_owned(),
            sha256: "0".repeat(64),
            complete: omitted.is_empty(),
            bytes,
            omitted,
        }
    }

    const EXPORTS: [(&str, &str); 2] = [
        ("export-pdf", "document_export_pdf"),
        ("export-bundle", "document_export_bundle"),
    ];

    #[test]
    fn fr_tpl_17_export_to_pipe_gives_exact_bytes() {
        // Every byte value, so no text conversion can pass.
        let bytes: Vec<u8> = (0..=255).collect();
        for (command, method) in EXPORTS {
            let mock = MockBackend::new();
            mock.queue(method, Ok(exported_file(bytes.clone(), Vec::new())));
            let answer = parse_and_run(&mock, &["document", command, ID]).unwrap();

            let printed = answer.render(Some(Format::Json), false).unwrap();

            assert_eq!(printed.stdout, bytes, "{command}");
            assert_eq!(printed.incomplete, None);
            assert_eq!(printed.status(), 0);
        }
    }

    #[test]
    fn fr_tpl_17_export_to_a_terminal_is_refused_before_anything_is_read() {
        for (command, _) in EXPORTS {
            let mock = MockBackend::new();
            let answer = parse_and_run(&mock, &["document", command, ID]).unwrap();

            let failure = answer.render(Some(Format::Json), true).unwrap_err();

            assert_eq!(failure.status(), 2);
            assert!(failure.line().contains(r#""code":"STDOUT_IS_TERMINAL""#));
            assert!(mock.calls().is_empty());
        }
    }

    #[test]
    fn fr_tpl_17_an_incomplete_bundle_is_disclosed_on_stderr_and_exits_5() {
        let mock = MockBackend::new();
        let file = exported_file(b"PK".to_vec(), vec!["fonts/synthetic.ttf".to_owned()]);
        mock.queue("document_export_bundle", Ok(file));
        let answer = parse_and_run(&mock, &["document", "export-bundle", ID]).unwrap();

        let printed = answer.render(Some(Format::Json), false).unwrap();

        // The bytes are still written; only the status and stderr tell.
        assert_eq!(printed.stdout, b"PK");
        assert_eq!(printed.status(), 5);
        let line: serde_json::Value =
            serde_json::from_str(printed.incomplete.as_deref().unwrap()).unwrap();
        assert_eq!(
            line,
            serde_json::json!({
                "error": {
                    "code": "BUNDLE_INCOMPLETE",
                    "reason": null,
                    "field": null,
                    "omitted": ["fonts/synthetic.ttf"],
                },
                "exit": 5,
            })
        );
    }

    #[test]
    fn each_document_and_template_read_calls_its_method() {
        let record = format!("invoice:{ID}");
        // A list or a reference table with nothing queued is unsupported; a
        // read of one rendition is not found.
        let cases: [(&[&str], &str, bool); 5] = [
            (
                &["document", "list", "--record", &record],
                "document_list(",
                false,
            ),
            (&["document", "get", ID], "document_get(", true),
            (&["document", "verify", ID], "document_verify(", true),
            (&["template", "list"], "template_list(", false),
            (
                &["template", "variables", "credit_note"],
                "template_variables(",
                false,
            ),
        ];
        for (arguments, method, one_record) in cases {
            let call = if one_record {
                record_read_call_of(arguments)
            } else {
                call_of(arguments)
            };
            assert!(call.starts_with(method), "{arguments:?}: {call}");
        }
    }

    #[test]
    fn a_regeneration_takes_the_archive_format_and_its_key() {
        let regenerate = ["document", "regenerate", ID, "--key", "K"];
        let cases: [(&[&str], &[&str], &str); 4] = [
            (&[], &[], "format: None"),
            (&[], &["--format", "pdfa"], "format: Some(PdfA2u)"),
            (
                &["--format", "csv"],
                &["--format", "pdf"],
                "format: Some(Pdf)",
            ),
            // The output form, given before the command, asks for no format.
            (&["--format", "table"], &[], "format: None"),
        ];
        for (before, after, format) in cases {
            let call = record_read_call_of(&[before, &regenerate[..], after].concat());
            assert!(call.starts_with("document_regenerate("), "{call}");
            assert!(call.contains(format), "{format}: {call}");
            assert!(call.contains(r#"IdempotencyKey("K")"#), "{call}");
        }
    }

    #[test]
    fn a_document_command_refuses_what_it_does_not_define() {
        let cases: [&[&str]; 7] = [
            &["document", "regenerate", ID],
            &[
                "document",
                "regenerate",
                ID,
                "--key",
                "K",
                "--format",
                "json",
            ],
            &["document", "export-pdf", ID, "--output", "file.pdf"],
            &["document", "export-bundle", ID, "file.zip"],
            &["document", "list", "--record", ID],
            &["document", "list", "--record", "unknown:1"],
            &["--format", "pdfa", "document", "list"],
        ];
        for arguments in cases {
            let failure = parse_and_run(&MockBackend::new(), arguments).unwrap_err();
            assert_eq!(failure.status(), 2, "{arguments:?}");
        }
    }

    /// The arguments of one command line, given in parts.
    macro_rules! line {
        ($($part:expr),+) => { [$(&$part[..]),+].concat() };
    }

    #[test]
    fn each_cash_and_finance_command_calls_its_method() {
        let allocations = input_file("[]");
        let proposal = input_file(&format!(
            r#"{{"reverse":{{"settlement":"{ID}","effective_on":"2027-01-10"}}}}"#
        ));
        let adjustment = input_file(&format!(
            r#"{{"invoice":"{ID}","kind":"write_off","amount":"1.00","effective_on":"2027-01-10","reason":"Synthetic"}}"#
        ));
        let invoices = input_file(r#"{"selection":{}}"#);
        let payments = input_file(r#"{"items":[]}"#);
        let [allocations, proposal, adjustment, invoices, payments] =
            [&allocations, &proposal, &adjustment, &invoices, &payments]
                .map(|file| file.path().to_str().unwrap());
        let revised: &[&str] = &[ID, "--expected-revision", "1"];
        let reversed: &[&str] = &["--effective-on", "2027-01-11", "--reason", "Synthetic"];
        let period: &[&str] = &["--from", "2027-01-01", "--to", "2027-01-31"];
        let commit: &[&str] = &["--idempotency-key", "K"];
        let cases: Vec<(Vec<&str>, &str)> = vec![
            (
                line![&["payments", "list", "--client", ID]],
                "list_payments(",
            ),
            (line![&["payments", "show", ID]], "payment("),
            (
                line![
                    &["payments", "allocate"],
                    revised,
                    &["--input", allocations]
                ],
                "allocate_payment(",
            ),
            (
                line![&["payments", "reverse"], revised, reversed],
                "reverse_payment(",
            ),
            (line![&["refunds", "list"]], "list_refunds("),
            (line![&["refunds", "show", ID]], "refund("),
            (
                line![&["refunds", "allocate"], revised, &["--input", allocations]],
                "allocate_refund(",
            ),
            (
                line![&["refunds", "reverse"], revised, reversed],
                "reverse_refund(",
            ),
            (line![&["settlements", "show", ID]], "settlement("),
            (
                line![&["settlements", "simulate", "--input", proposal]],
                "simulate_settlement(",
            ),
            (
                line![&["settlements", "reverse"], revised, reversed],
                "reverse_settlement(",
            ),
            (
                line![&["adjustments", "record", "--input", adjustment]],
                "record_adjustment(",
            ),
            (
                line![&["account", "show", ID, "--as-of", "2027-01-31"]],
                "client_account(",
            ),
            (line![&["account", "activity", ID]], "account_activity("),
            (
                line![&["finance", "summary", "--client", ID], period],
                "financial_summary(",
            ),
            (line![&["finance", "fx"], period], "realized_fx("),
            (line![&["finance", "today"]], "finance_today("),
            (
                line![&["batch", "invoices", "preview", "--input", invoices]],
                "preview_invoice_batch(",
            ),
            (
                line![
                    &["batch", "invoices", "commit", "--input", invoices],
                    commit
                ],
                "commit_invoice_batch(",
            ),
            (
                line![&["batch", "payments", "preview", "--input", payments]],
                "preview_payment_batch(",
            ),
            (
                line![
                    &["batch", "payments", "commit", "--input", payments],
                    commit
                ],
                "commit_payment_batch(",
            ),
            (line![&["batch", "show", ID]], "batch("),
        ];
        for (arguments, method) in cases {
            let call = call_of(&arguments);
            assert!(call.starts_with(method), "{arguments:?}: {call}");
        }
    }

    #[test]
    fn each_export_names_its_report() {
        for (arguments, report) in [
            (
                &["summary", "--from", "2027-01-01", "--to", "2027-01-31"][..],
                "Summary(",
            ),
            (
                &["fx", "--from", "2027-01-01", "--to", "2027-01-31"],
                "RealizedFx(",
            ),
            (&["exposure", "--as-of", "2027-01-31"], "Valuation("),
            (&["account", ID], "Account("),
        ] {
            let arguments = [&["finance", "export"][..], arguments].concat();
            let call = call_of(&arguments);
            assert!(call.starts_with("export_report("), "{call}");
            assert!(call.contains(report), "{call}");
        }
    }

    #[test]
    fn the_demo_runs_on_any_backend() {
        let text = run_on_mock(&["demo", "show"]).unwrap();
        assert_eq!(text, "{\"value\":0,\"revision\":0}\n");
    }
}
