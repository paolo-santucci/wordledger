//! The export and import module: the export of records (V56, V134), the
//! import wizard with its field mapping, dry run and error report (V84, V133),
//! and the account statement of a client (V132). Every figure and every row
//! problem is what the backend sent; no cell value ever reaches this module.

mod export;
mod import;
mod statement;
mod targets;
mod view;
mod view_import;
pub mod worker;

#[cfg(test)]
mod transfer_tests;

use self::export::Export;
use self::import::{Import, Intent};
use self::statement::Statement;
use self::worker::Reply;
use crate::messages::Failure;
use crate::widgets::picker::PickerEvent;
use crate::worker::RequestTag;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
enum Tab {
    #[default]
    Import,
    Export,
    Statement,
}

/// What a view asks the model to do.
#[derive(Debug, Clone, Copy)]
enum Act {
    Import(Intent),
    Export,
    ChooseClient,
    Pick(PickerEvent<usize>),
    Generate,
}

#[derive(Default)]
pub struct Model {
    tab: Tab,
    import: Import,
    export: Export,
    statement: Statement,
}

impl Model {
    /// Applies the reply of the worker to the part that asked for it.
    pub fn apply(&mut self, tag: RequestTag, reply: Result<Reply, Failure>) {
        match tag.view {
            import::DRY_RUN | import::RUN => self.import.apply(tag, reply),
            export::EXPORT => self.export.apply(tag, reply),
            _ => self.statement.apply(tag, reply),
        }
    }
}
