use serde::{Deserialize, Serialize};

/// The owner of a folder template: a client (or prospect), a project, an
/// independent job or the Business root itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderKind {
    Client,
    Project,
    Job,
    Root,
}

/// Interface language in which default folder names are first created. Stored
/// names are never renamed by a later language change.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FolderLanguage {
    En,
    It,
}

const CLIENT: [[&str; 8]; 2] = [
    [
        "Prices",
        "Quotes",
        "Invoices",
        "Credit notes",
        "Payments",
        "Refunds",
        "Projects",
        "Jobs",
    ],
    [
        "Tariffe",
        "Preventivi",
        "Fatture",
        "Note di credito",
        "Pagamenti",
        "Rimborsi",
        "Progetti",
        "Lavori",
    ],
];
const WORK: [[&str; 3]; 2] = [
    ["Incoming", "Work", "Outgoing"],
    ["In entrata", "Lavorazione", "In uscita"],
];
const ROOT: [[&str; 2]; 2] = [
    ["Expenses", "Knowledgebase"],
    ["Spese", "Base di conoscenza"],
];

pub fn default_subfolders(kind: FolderKind, language: FolderLanguage) -> &'static [&'static str] {
    let language = match language {
        FolderLanguage::En => 0,
        FolderLanguage::It => 1,
    };
    match kind {
        FolderKind::Client => &CLIENT[language],
        FolderKind::Project | FolderKind::Job => &WORK[language],
        FolderKind::Root => &ROOT[language],
    }
}

/// `None` for the Business root, whose folder the user chooses.
pub fn default_name_pattern(kind: FolderKind) -> Option<&'static str> {
    match kind {
        FolderKind::Client | FolderKind::Project | FolderKind::Job => Some("{code} {name}"),
        FolderKind::Root => None,
    }
}
