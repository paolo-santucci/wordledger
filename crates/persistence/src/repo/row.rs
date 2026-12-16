//! Reading rows and stored words for the schema-6 repositories. A value that
//! does not parse means the dataset was not written by us.

use rusqlite::{Params, Row, types::FromSql};
use wl_application::{
    documents::{JournalStage, ValidationState},
    files::{IncidentResolution, StepAction, StepState},
    templates::TemplateFileRole,
};
use wl_backend_api::{
    ArchiveChoice, BackendError, DocumentType, FileState, FolderKind, FsOperationKind,
    FsOperationState, Language, LegacyKind, PdfFormat, RecordKind, RenditionRole, Result, Severity,
    TemplateOrigin, VersionState,
};
use wl_domain::{RecordId, UtcTimestamp};

use crate::{SqliteBusinessTx, error::sql};

/// A value stored as one of a closed set of words.
pub(super) trait Word: Copy + PartialEq + 'static {
    const WORDS: &'static [(Self, &'static str)];

    fn word(self) -> &'static str {
        Self::WORDS
            .iter()
            .find(|(value, _)| *value == self)
            .map_or("", |(_, word)| word)
    }

    fn from_word(text: &str) -> Result<Self> {
        Self::WORDS
            .iter()
            .find(|(_, word)| *word == text)
            .map(|(value, _)| *value)
            .ok_or(BackendError::DatasetDamaged)
    }
}

macro_rules! words {
    ($type:ident { $($variant:ident = $word:literal),+ $(,)? }) => {
        impl Word for $type {
            const WORDS: &'static [(Self, &'static str)] = &[$((Self::$variant, $word)),+];
        }
    };
}

words!(Language { It = "it", En = "en" });
words!(RenditionRole { Original = "original", Regeneration = "regeneration", Generated = "generated" });
words!(PdfFormat { PdfA2u = "pdfa_2u", Pdf = "pdf" });
words!(ArchiveChoice { PdfA2u = "default", OrdinaryConfirmed = "ordinary_confirmed" });
words!(ValidationState {
    Passed = "passed",
    Failed = "failed",
    TimedOut = "timed_out",
    Unavailable = "unavailable",
    NotRequested = "not_requested",
});
words!(Severity { Error = "error", Warning = "warning" });
words!(JournalStage {
    Prepared = "prepared",
    Rendered = "rendered",
    Committed = "committed",
    Published = "published",
    Failed = "failed",
    Abandoned = "abandoned",
});
words!(TemplateOrigin { Builtin = "builtin", Imported = "imported", Derived = "derived", Legacy = "legacy" });
words!(VersionState { Draft = "draft", Published = "published" });
words!(TemplateFileRole {
    Manifest = "manifest",
    Source = "source",
    Asset = "asset",
    Font = "font",
    Params = "params",
    Sample = "sample",
});
words!(LegacyKind { Template = "template", Document = "document" });
words!(FolderKind { Client = "client", Project = "project", Job = "job", Root = "root" });
words!(FileState {
    Present = "present",
    Modified = "modified",
    Missing = "missing",
    Incident = "incident",
    Removed = "removed",
});
words!(FsOperationKind { Relocate = "relocate", BulkRename = "bulk_rename", Cleanup = "cleanup" });
words!(FsOperationState {
    Planned = "planned",
    Running = "running",
    Done = "done",
    RolledBack = "rolled_back",
    Failed = "failed",
});
words!(StepAction { Copy = "copy", Rename = "rename", Trash = "trash" });
words!(StepState {
    Pending = "pending",
    Intent = "intent",
    Done = "done",
    Verified = "verified",
    Reverted = "reverted",
});
words!(IncidentResolution { Restored = "restored", Acknowledged = "acknowledged" });

pub(super) fn column<T: FromSql>(row: &Row<'_>, index: usize) -> Result<T> {
    row.get(index).map_err(sql)
}

pub(super) fn stored<T, E>(
    text: &str,
    parse: impl FnOnce(&str) -> std::result::Result<T, E>,
) -> Result<T> {
    parse(text).map_err(|_| BackendError::DatasetDamaged)
}

pub(super) fn parsed<T, E>(
    row: &Row<'_>,
    index: usize,
    parse: impl FnOnce(&str) -> std::result::Result<T, E>,
) -> Result<T> {
    stored(&column::<String>(row, index)?, parse)
}

pub(super) fn optional<T, E>(
    row: &Row<'_>,
    index: usize,
    parse: impl FnOnce(&str) -> std::result::Result<T, E>,
) -> Result<Option<T>> {
    column::<Option<String>>(row, index)?
        .map(|text| stored(&text, parse))
        .transpose()
}

pub(super) fn word<T: Word>(row: &Row<'_>, index: usize) -> Result<T> {
    T::from_word(&column::<String>(row, index)?)
}

pub(super) fn id(row: &Row<'_>, index: usize) -> Result<RecordId> {
    parsed(row, index, RecordId::parse)
}

pub(super) fn optional_id(row: &Row<'_>, index: usize) -> Result<Option<RecordId>> {
    optional(row, index, RecordId::parse)
}

pub(super) fn time(row: &Row<'_>, index: usize) -> Result<UtcTimestamp> {
    parsed(row, index, UtcTimestamp::parse_rfc3339)
}

pub(super) fn optional_time(row: &Row<'_>, index: usize) -> Result<Option<UtcTimestamp>> {
    optional(row, index, UtcTimestamp::parse_rfc3339)
}

/// A record kind is stored as its stable code, which is also its serde name.
pub(super) fn record_kind(row: &Row<'_>, index: usize) -> Result<RecordKind> {
    let code = serde_json::Value::String(column(row, index)?);
    serde_json::from_value(code).map_err(|_| BackendError::DatasetDamaged)
}

pub(super) fn document_type(row: &Row<'_>, index: usize) -> Result<DocumentType> {
    let code: String = column(row, index)?;
    DocumentType::ALL
        .into_iter()
        .find(|kind| kind.code() == code)
        .ok_or(BackendError::DatasetDamaged)
}

impl SqliteBusinessTx<'_> {
    /// Every row of `query`, each read by `read`.
    pub(super) fn fetch_all<T>(
        &self,
        query: &str,
        parameters: impl Params,
        read: impl Fn(&Row<'_>) -> Result<T>,
    ) -> Result<Vec<T>> {
        let mut statement = self.connection().prepare(query).map_err(sql)?;
        let mut rows = statement.query(parameters).map_err(sql)?;
        let mut found = Vec::new();
        while let Some(row) = rows.next().map_err(sql)? {
            found.push(read(row)?);
        }
        Ok(found)
    }

    /// The first row of `query`.
    pub(super) fn fetch_one<T>(
        &self,
        query: &str,
        parameters: impl Params,
        read: impl Fn(&Row<'_>) -> Result<T>,
    ) -> Result<Option<T>> {
        Ok(self.fetch_all(query, parameters, read)?.into_iter().next())
    }

    /// Runs one statement and counts the rows it changed.
    pub(super) fn exec(&self, statement: &str, parameters: impl Params) -> Result<usize> {
        self.connection()
            .execute(statement, parameters)
            .map_err(sql)
    }

    /// [`Self::exec`] for a statement that names one existing row.
    pub(super) fn exec_existing(&self, statement: &str, parameters: impl Params) -> Result<()> {
        match self.exec(statement, parameters)? {
            0 => Err(BackendError::NotFound),
            _ => Ok(()),
        }
    }
}
