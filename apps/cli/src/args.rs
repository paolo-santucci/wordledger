//! The command line: the entity nouns and the option groups they share. There is
//! no profile or database-path option.

use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

use clap::{Parser, Subcommand};
use wl_backend_api::{
    ArchiveChoice, ArchivedFilter, CivilDate, Cursor, DocumentStatus, Execution, IdempotencyKey,
    IssueDocumentOptions, Language, PageRequest, PlanToken, RecordId, Reversal, TemplateVersionId,
};

use crate::commands::{
    batch, calendar, catalog, clients, contacts, credit_notes, dashboard, demo, documents, export,
    finance, history, import, invoices, issuer, kb, migration, payments, prices, proposal, quotes,
    rates, refunds, reminder, search, settlements, templates, time, timer, work,
};
use crate::exit::Failure;
use crate::output::Format;

/// Largest `--input` file accepted.
const MAX_INPUT_BYTES: u64 = 1024 * 1024;

#[derive(Debug, Parser)]
#[command(name = "wordledger-cli", version, about = "WordLedger command line")]
pub struct Args {
    /// Form of the answer on stdout.
    /// Without it, JSON; `document preview` then writes the pages instead.
    #[arg(long, global = true, value_enum)]
    pub format: Option<Format>,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Clients and prospects.
    Clients {
        #[command(subcommand)]
        action: clients::Clients,
    },
    /// Contacts of a client.
    Contacts {
        #[command(subcommand)]
        action: contacts::Contacts,
    },
    /// Marketing history of a client.
    History {
        #[command(subcommand)]
        action: history::History,
    },
    /// Groups of services.
    ServiceGroups {
        #[command(subcommand)]
        action: catalog::ServiceGroups,
    },
    /// Services offered.
    Services {
        #[command(subcommand)]
        action: catalog::Services,
    },
    /// Units of measure.
    Units {
        #[command(subcommand)]
        action: catalog::Units,
    },
    /// Conversion ratios between units.
    Ratios {
        #[command(subcommand)]
        action: catalog::Ratios,
    },
    /// General and client prices.
    Prices {
        #[command(subcommand)]
        action: prices::Prices,
    },
    /// The workflow mode.
    Workflow {
        #[command(subcommand)]
        action: work::Workflow,
    },
    /// Special statuses of projects and jobs.
    SpecialStatuses {
        #[command(subcommand)]
        action: work::SpecialStatuses,
    },
    /// Projects.
    Projects {
        #[command(subcommand)]
        action: work::Projects,
    },
    /// Jobs.
    Jobs {
        #[command(subcommand)]
        action: work::Jobs,
    },
    /// Quotations.
    Quotes {
        #[command(subcommand)]
        action: quotes::Quotes,
    },
    /// Invoices.
    Invoices {
        #[command(subcommand)]
        action: invoices::Invoices,
    },
    /// Credit notes.
    CreditNotes {
        #[command(subcommand)]
        action: credit_notes::CreditNotes,
    },
    /// Money received.
    Payments {
        #[command(subcommand)]
        action: payments::Payments,
    },
    /// Money paid back.
    Refunds {
        #[command(subcommand)]
        action: refunds::Refunds,
    },
    /// Postings against invoices and credit notes.
    Settlements {
        #[command(subcommand)]
        action: settlements::Settlements,
    },
    /// Non-cash reductions of an invoice.
    Adjustments {
        #[command(subcommand)]
        action: settlements::Adjustments,
    },
    /// The account of a client.
    Account {
        #[command(subcommand)]
        action: finance::Account,
    },
    /// Summaries, exchange differences and exports.
    Finance {
        #[command(subcommand)]
        action: finance::Finance,
    },
    /// Many invoices or payments at once.
    Batch {
        #[command(subcommand)]
        action: batch::Batch,
    },
    /// Exchange rates.
    Rates {
        #[command(subcommand)]
        action: rates::Rates,
    },
    /// Document numbering.
    Numbering {
        #[command(subcommand)]
        action: rates::Numbering,
    },
    /// The technical demonstration record.
    Demo {
        #[command(subcommand)]
        action: demo::Demo,
    },
    /// Issued and generated documents.
    Document {
        #[command(subcommand)]
        action: documents::Documents,
    },
    /// The issuer of documents.
    Issuer {
        #[command(subcommand)]
        action: issuer::Issuer,
    },
    /// The template library.
    Template {
        #[command(subcommand)]
        action: templates::Templates,
    },
    /// Prepare a change for the owner to decide in the graphical interface.
    Proposal {
        #[command(subcommand)]
        action: proposal::Proposals,
    },
    /// Search the records.
    Search(search::Search),
    /// What is open, due and owed.
    Dashboard(dashboard::Dashboard),
    /// Dated jobs, quotes, invoices and reminders.
    Calendar(calendar::Calendar),
    /// Reminders.
    Reminder(reminder::Reminder),
    /// The timer of a job.
    Timer(timer::Timer),
    /// Time entries.
    Time(time::Time),
    /// The knowledgebase.
    Kb(kb::Kb),
    /// Export records as CSV, JSON or XLSX.
    Export(export::Export),
    /// Import records from a file.
    Import(import::Import),
    /// Bring in the data of the previous program.
    Migration(migration::Migration),
}

/// Reads an identifier; clap reports a refusal as a usage error.
pub fn record_id(text: &str) -> Result<RecordId, String> {
    RecordId::parse(text).map_err(|_| "expected 32 lowercase hex digits".to_owned())
}

pub fn civil_date(text: &str) -> Result<CivilDate, String> {
    CivilDate::parse(text).map_err(|_| "expected a date as YYYY-MM-DD".to_owned())
}

pub fn document_status(text: &str) -> Result<DocumentStatus, serde_json::Error> {
    serde_json::from_value(text.into())
}

fn archived_filter(text: &str) -> Result<ArchivedFilter, serde_json::Error> {
    serde_json::from_value(text.into())
}

pub fn language(text: &str) -> Result<Language, serde_json::Error> {
    serde_json::from_value(text.into())
}

/// How the original that an issue archives is made. All of it is inside the
/// plan token.
#[derive(Debug, clap::Args)]
pub struct Original {
    /// The template version of this document only.
    #[arg(long, value_name = "ID", value_parser = record_id)]
    template: Option<RecordId>,
    /// it or en; without it, the client's language.
    #[arg(long, value_parser = language)]
    language: Option<Language>,
    /// Archive an ordinary PDF, not validated as PDF/A.
    #[arg(long)]
    ordinary_pdf: bool,
}

impl Original {
    pub fn options(&self) -> IssueDocumentOptions {
        IssueDocumentOptions {
            template: self.template.map(TemplateVersionId),
            language: self.language,
            format: if self.ordinary_pdf {
                ArchiveChoice::OrdinaryConfirmed
            } else {
                ArchiveChoice::PdfA2u
            },
        }
    }
}

/// The record a command is about.
#[derive(Debug, clap::Args)]
pub struct Target {
    #[arg(value_parser = record_id)]
    pub id: RecordId,
}

/// A change of an existing record states the revision last read.
#[derive(Debug, clap::Args)]
pub struct Revised {
    #[command(flatten)]
    pub target: Target,
    #[arg(long)]
    pub expected_revision: i64,
}

#[derive(Debug, clap::Args)]
pub struct InputFile {
    /// Typed JSON request, at most 1 MiB.
    #[arg(long, value_name = "FILE")]
    pub input: PathBuf,
}

impl InputFile {
    /// The request in the file. An unreadable, oversized or ill-typed file is a
    /// usage error; its content is never echoed.
    pub fn load<T>(
        &self,
        parse: impl FnOnce(&[u8]) -> serde_json::Result<T>,
    ) -> Result<T, Failure> {
        let mut bytes = Vec::new();
        File::open(&self.input)
            .and_then(|file| file.take(MAX_INPUT_BYTES + 1).read_to_end(&mut bytes))
            .map_err(|_| Failure::Usage)?;
        if bytes.len() as u64 > MAX_INPUT_BYTES {
            return Err(Failure::Usage);
        }
        parse(&bytes).map_err(|_| Failure::Usage)
    }
}

/// Makes a repeated create return the first result.
#[derive(Debug, clap::Args)]
pub struct Key {
    #[arg(long, value_name = "KEY")]
    idempotency_key: Option<String>,
}

impl Key {
    pub fn key(self) -> Option<IdempotencyKey> {
        self.idempotency_key.map(IdempotencyKey)
    }
}

/// A sensitive change is shown first and then confirmed.
#[derive(Debug, clap::Args)]
pub struct Confirmation {
    /// Show the plan and write nothing.
    #[arg(long, conflicts_with = "confirm")]
    dry_run: bool,
    /// Apply the plan that has this token.
    #[arg(long, value_name = "TOKEN")]
    confirm: Option<String>,
}

impl Confirmation {
    pub fn execution(self) -> Execution {
        match self.confirm {
            Some(token) => Execution::Confirm(PlanToken(token)),
            None if self.dry_run => Execution::DryRun,
            None => Execution::Unconfirmed,
        }
    }
}

/// Withdraw an issued document.
#[derive(Debug, clap::Args)]
pub struct Void {
    #[command(flatten)]
    pub record: Revised,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    pub voided_on: CivilDate,
    #[arg(long, value_name = "TEXT")]
    pub reason: String,
    #[command(flatten)]
    pub confirmation: Confirmation,
}

/// Take back a posting or a cash movement, from a date on.
#[derive(Debug, clap::Args)]
pub struct Reverse {
    #[command(flatten)]
    pub record: Revised,
    #[arg(long, value_name = "DATE", value_parser = civil_date)]
    effective_on: CivilDate,
    #[arg(long, value_name = "TEXT")]
    reason: String,
    #[command(flatten)]
    confirmation: Confirmation,
}

impl Reverse {
    pub fn into_parts(self) -> (Revised, Reversal, Execution) {
        let reversal = Reversal {
            effective_on: self.effective_on,
            reason: self.reason,
        };
        (self.record, reversal, self.confirmation.execution())
    }
}

#[derive(Debug, clap::Args)]
pub struct Paging {
    /// Rows per page; 100 when absent.
    #[arg(long, value_parser = clap::value_parser!(u16).range(1..=500))]
    limit: Option<u16>,
    /// The `next` value of the previous page.
    #[arg(long)]
    cursor: Option<String>,
}

impl Paging {
    pub fn request(self) -> PageRequest {
        PageRequest {
            limit: self.limit,
            cursor: self.cursor.map(Cursor),
        }
    }
}

#[derive(Debug, clap::Args)]
pub struct Archived {
    /// active, archived or all.
    #[arg(long, value_parser = archived_filter)]
    archived: Option<ArchivedFilter>,
}

impl Archived {
    pub fn filter(&self) -> ArchivedFilter {
        self.archived.unwrap_or_default()
    }
}

/// A page of an archivable list with no other filter.
#[derive(Debug, clap::Args)]
pub struct ArchivableList {
    #[command(flatten)]
    pub archived: Archived,
    #[command(flatten)]
    pub page: Paging,
}

#[derive(Debug, clap::Args)]
pub struct Create {
    #[command(flatten)]
    pub input: InputFile,
    #[command(flatten)]
    pub key: Key,
}

#[derive(Debug, clap::Args)]
pub struct Update {
    #[command(flatten)]
    pub record: Revised,
    #[command(flatten)]
    pub input: InputFile,
}

#[derive(Debug, clap::Args)]
pub struct ConfirmedRevised {
    #[command(flatten)]
    pub record: Revised,
    #[command(flatten)]
    pub confirmation: Confirmation,
}

#[derive(Debug, clap::Args)]
pub struct ConfirmedCreate {
    #[command(flatten)]
    pub create: Create,
    #[command(flatten)]
    pub confirmation: Confirmation,
}

#[derive(Debug, clap::Args)]
pub struct ConfirmedUpdate {
    #[command(flatten)]
    pub update: Update,
    #[command(flatten)]
    pub confirmation: Confirmation,
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;
    use wl_backend_api::NewClient;

    const ID: &str = "000000000000000000000000000000aa";

    fn parses(arguments: &[&str]) -> bool {
        Args::try_parse_from(["wordledger-cli"].iter().chain(arguments)).is_ok()
    }

    fn load(text: &[u8]) -> Result<NewClient, Failure> {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), text).unwrap();
        InputFile {
            input: file.path().to_owned(),
        }
        .load(|bytes| serde_json::from_slice(bytes))
    }

    #[test]
    fn the_command_tree_is_consistent() {
        Args::command().debug_assert();
    }

    #[test]
    fn dry_run_and_confirm_exclude_each_other() {
        let archive = ["clients", "archive", ID, "--expected-revision", "1"];
        let with = |extra: &[&str]| parses(&[&archive[..], extra].concat());
        assert!(with(&["--dry-run"]));
        assert!(with(&["--confirm", "token"]));
        assert!(!with(&["--dry-run", "--confirm", "token"]));
    }

    #[test]
    fn a_page_limit_is_from_1_to_500() {
        for (limit, accepted) in [("0", false), ("1", true), ("500", true), ("501", false)] {
            assert_eq!(parses(&["clients", "list", "--limit", limit]), accepted);
        }
    }

    #[test]
    fn a_change_needs_the_expected_revision() {
        assert!(!parses(&["clients", "convert", ID]));
        assert!(parses(&[
            "clients",
            "convert",
            ID,
            "--expected-revision",
            "1"
        ]));
    }

    #[test]
    fn reassignment_names_exactly_one_destination() {
        let reassign = ["jobs", "reassign", ID, "--expected-revision", "1"];
        let with = |extra: &[&str]| parses(&[&reassign[..], extra].concat());
        assert!(with(&["--independent"]));
        assert!(with(&["--project", ID]));
        assert!(!with(&[]));
        assert!(!with(&["--independent", "--project", ID]));
    }

    #[test]
    fn a_typed_input_file_is_read() {
        let request = load(br#"{"kind":"client","name":"Synthetic"}"#).unwrap();
        assert_eq!(request.name, "Synthetic");
    }

    #[test]
    fn an_ill_typed_or_unknown_field_is_a_usage_error() {
        for text in [
            &br#"{"kind":"client","name":1}"#[..],
            br#"{"kind":"client","name":"Synthetic","actor":"gui"}"#,
        ] {
            assert_eq!(load(text).unwrap_err(), Failure::Usage);
        }
    }

    #[test]
    fn an_input_over_one_mebibyte_is_a_usage_error() {
        let mut text = br#"{"kind":"client","name":"Synthetic"}"#.to_vec();
        text.resize(MAX_INPUT_BYTES as usize, b' ');
        assert!(load(&text).is_ok());
        text.push(b' ');
        assert_eq!(load(&text).unwrap_err(), Failure::Usage);
    }

    #[test]
    fn an_unreadable_input_is_a_usage_error() {
        let directory = tempfile::tempdir().unwrap();
        for input in [directory.path().to_owned(), directory.path().join("absent")] {
            let read = InputFile { input }.load(|_| Ok(()));
            assert_eq!(read, Err(Failure::Usage));
        }
    }
}
