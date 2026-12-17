//! Structured export and import (FR-72..FR-78).
//!
//! The ports its use cases need are object-safe, so a service holds them as
//! `&dyn` and the backend composes the concrete stores. The services live in
//! the files below, one owner each.

mod export;
mod import;
mod import_rows;
mod ports;

pub use export::ExportService;
pub use import::ImportService;
pub use ports::{
    ContactDraft, ContentHasher, ExportCell, ExportColumn, ExportKind, ExportSource, ExportTable,
    ImportRunStore, ImportSink, JobDraft, NoTransferLog, RowOutcome, RowResult, RunKey, RunState,
    Sheet, SourceFiles, StoredRun, TabularCodec, TransferEvent, TransferGate, TransferLog,
};

#[cfg(test)]
mod export_tests;
#[cfg(test)]
mod import_tests;
#[cfg(test)]
mod ports_tests;
#[cfg(test)]
mod test_fakes;
