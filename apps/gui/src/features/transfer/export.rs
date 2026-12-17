//! What the export dialog holds (V56, V134): the module, the format, the
//! columns and the folder. A refusal of the backend for the Export capability
//! is kept, so that the dialog is not offered again (FR-77).

use std::path::PathBuf;

use wl_backend_api::{
    BackendError, ClientQuery, ColumnId, CreditNoteQuery, ExportQuery, ExportRecords, InvoiceQuery,
    JobQuery, ProjectQuery, QuoteQuery, TabularFormat,
};

use super::worker::{Reply, Request, Saved};
use crate::features::Context;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

pub(super) const EXPORT: &str = "transfer_export";

/// The records an export lists, by the module that shows them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Module {
    Clients,
    Projects,
    Jobs,
    Quotes,
    Invoices,
    CreditNotes,
}

impl Module {
    pub const ALL: [Self; 6] = [
        Self::Clients,
        Self::Projects,
        Self::Jobs,
        Self::Quotes,
        Self::Invoices,
        Self::CreditNotes,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Clients => "transfer.module.clients",
            Self::Projects => "transfer.module.projects",
            Self::Jobs => "transfer.module.jobs",
            Self::Quotes => "transfer.module.quotes",
            Self::Invoices => "transfer.module.invoices",
            Self::CreditNotes => "transfer.module.credit_notes",
        }
    }

    /// Every record of the module, as its list shows them with no filter.
    fn query(self) -> ExportQuery {
        match self {
            Self::Clients => ExportQuery::Clients(ClientQuery::default()),
            Self::Projects => ExportQuery::Projects(ProjectQuery::default()),
            Self::Jobs => ExportQuery::Jobs(JobQuery::default()),
            Self::Quotes => ExportQuery::Quotes(QuoteQuery::default()),
            Self::Invoices => ExportQuery::Invoices(InvoiceQuery::default()),
            Self::CreditNotes => ExportQuery::CreditNotes(CreditNoteQuery::default()),
        }
    }
}

/// What the last export did.
pub enum Outcome {
    Idle,
    Pending(RequestTag),
    Saved(Saved),
    Failed(Failure),
}

pub struct Export {
    pub module: Module,
    pub format: TabularFormat,
    /// Column codes separated by commas; none means the default columns.
    pub columns: String,
    pub folder: String,
    pub outcome: Outcome,
    denied: bool,
}

impl Default for Export {
    fn default() -> Self {
        Self {
            module: Module::Clients,
            format: TabularFormat::Csv,
            columns: String::new(),
            folder: String::new(),
            outcome: Outcome::Idle,
            denied: false,
        }
    }
}

impl Export {
    /// The backend refused the Export capability: the dialog is not offered.
    pub fn is_denied(&self) -> bool {
        self.denied
    }

    pub fn is_pending(&self) -> bool {
        matches!(self.outcome, Outcome::Pending(_))
    }

    /// The columns as codes; `None` when one is not a code.
    fn column_ids(&self) -> Option<Vec<ColumnId>> {
        let codes = self.columns.split(',').map(str::trim);
        let codes = codes.filter(|code| !code.is_empty());
        codes.map(ColumnId::new).collect()
    }

    pub fn columns_valid(&self) -> bool {
        self.column_ids().is_some()
    }

    pub fn has_folder(&self) -> bool {
        !self.folder.trim().is_empty()
    }

    pub fn can_export(&self) -> bool {
        let ready = self.columns_valid() && self.has_folder();
        ready && !self.denied && !self.is_pending()
    }

    pub fn act(&mut self, cx: &mut Context) {
        if !self.can_export() {
            return;
        }
        let Some(columns) = self.column_ids() else {
            return;
        };
        let request = ExportRecords {
            format: self.format,
            query: self.module.query(),
            columns,
        };
        let folder = PathBuf::from(self.folder.trim());
        let tag = cx.tags.next(EXPORT);
        self.outcome = Outcome::Pending(tag);
        cx.send(Command::Transfer(tag, Request::Export { request, folder }));
    }

    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if !matches!(self.outcome, Outcome::Pending(asked) if asked == tag) {
            return;
        }
        self.outcome = match result {
            Ok(Reply::Exported(saved)) => Outcome::Saved(saved),
            Ok(_) => Outcome::Failed(Failure::BackendUnavailable),
            Err(Failure::Backend(BackendError::AccessDenied)) => {
                self.denied = true;
                Outcome::Idle
            }
            Err(failure) => Outcome::Failed(failure),
        };
    }

    /// The access mode may have changed: the backend is asked again.
    pub fn invalidate(&mut self) {
        self.denied = false;
    }
}
