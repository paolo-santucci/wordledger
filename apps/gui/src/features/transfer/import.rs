//! What the import wizard holds (V84, V133): the file and the choices, the dry run
//! of these very choices, and the run with its key. Views draw it and return
//! intents; the model turns them into tagged requests.

use std::collections::HashMap;
use std::path::PathBuf;

use wl_backend_api::{
    CancelToken, DateOrder, FieldMapping, IdempotencyKey, ImportRequest, ImportRunReport,
    ImportScenario, ImportSource, NumberLocale, TabularFormat, UserChosenPath,
};

use super::targets::{self, Target};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::key::new_key;
use crate::messages::Failure;
use crate::worker::{Command, RequestTag};

pub(super) const DRY_RUN: &str = "transfer_dry_run";
pub(super) const RUN: &str = "transfer_run";

/// How numbers are written in the file. Both separators are chosen, never guessed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NumberFormat {
    CommaDot,
    DotComma,
    Comma,
    Dot,
}

impl NumberFormat {
    pub const ALL: [Self; 4] = [Self::CommaDot, Self::DotComma, Self::Comma, Self::Dot];

    pub fn label(self) -> &'static str {
        match self {
            Self::CommaDot => "transfer.numbers.comma_dot",
            Self::DotComma => "transfer.numbers.dot_comma",
            Self::Comma => "transfer.numbers.comma",
            Self::Dot => "transfer.numbers.dot",
        }
    }

    fn locale(self) -> NumberLocale {
        let (decimal, group) = match self {
            Self::CommaDot => (',', Some('.')),
            Self::DotComma => ('.', Some(',')),
            Self::Comma => (',', None),
            Self::Dot => ('.', None),
        };
        NumberLocale { decimal, group }
    }
}

pub const FORMATS: [(TabularFormat, &str); 3] = [
    (TabularFormat::Csv, "transfer.format.csv"),
    (TabularFormat::Json, "transfer.format.json"),
    (TabularFormat::Xlsx, "transfer.format.xlsx"),
];

pub const DATE_ORDERS: [(DateOrder, &str); 3] = [
    (DateOrder::Dmy, "transfer.dates.dmy"),
    (DateOrder::Mdy, "transfer.dates.mdy"),
    (DateOrder::Ymd, "transfer.dates.ymd"),
];

/// The stages of the wizard (C54).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Stage {
    Source,
    Mapping,
    Check,
    Result,
}

/// A dry run and the entries it read.
struct Checked {
    request: ImportRequest,
    report: ImportRunReport,
}

/// The run, from its start to what it left.
pub enum Run {
    Idle,
    Running {
        tag: RequestTag,
        cancel: CancelToken,
        /// The token is emitted once.
        cancelling: bool,
    },
    Done(Box<ImportRunReport>),
    /// Rows already imported stay; the same key continues without duplicates.
    Cancelled,
    Failed(Failure),
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    DryRun,
    Run,
    Cancel,
}

pub struct Import {
    pub path: String,
    pub format: TabularFormat,
    pub sheet: String,
    pub scenario: Option<ImportScenario>,
    /// The header of the column of the file, by the code of the target it fills.
    pub columns: HashMap<&'static str, String>,
    pub numbers: Option<NumberFormat>,
    pub dates: Option<DateOrder>,
    checked: Option<Checked>,
    dry_run: Option<(RequestTag, ImportRequest)>,
    dry_failure: Option<Failure>,
    pub run: Run,
    /// Names one run: a retry sends it again, so no row is created twice.
    key: Option<IdempotencyKey>,
}

impl Default for Import {
    fn default() -> Self {
        Self {
            path: String::new(),
            format: TabularFormat::Csv,
            sheet: String::new(),
            scenario: None,
            columns: HashMap::new(),
            numbers: None,
            dates: None,
            checked: None,
            dry_run: None,
            dry_failure: None,
            run: Run::Idle,
            key: None,
        }
    }
}

fn format_of(path: &str) -> Option<TabularFormat> {
    let (_, extension) = path.trim().rsplit_once('.')?;
    match extension.to_ascii_lowercase().as_str() {
        "csv" => Some(TabularFormat::Csv),
        "json" => Some(TabularFormat::Json),
        "xlsx" => Some(TabularFormat::Xlsx),
        _ => None,
    }
}

impl Import {
    pub fn targets(&self) -> &'static [Target] {
        self.scenario.map_or(&[], targets::targets)
    }

    /// The entries as the request of the backend; none while one is missing.
    fn request(&self) -> Option<ImportRequest> {
        let scenario = self.scenario?;
        let path = self.path.trim();
        let mapping: Vec<FieldMapping> = targets::targets(scenario)
            .iter()
            .filter_map(|target| {
                let column = self.columns.get(target.code)?.trim();
                (!column.is_empty()).then(|| FieldMapping {
                    column: column.to_owned(),
                    target: target.code.to_owned(),
                })
            })
            .collect();
        let required = targets::targets(scenario).iter().filter(|t| t.required);
        let complete = required
            .into_iter()
            .all(|target| mapping.iter().any(|field| field.target == target.code));
        if path.is_empty() || mapping.is_empty() || !complete {
            return None;
        }
        let sheet = self.sheet.trim();
        Some(ImportRequest {
            scenario,
            format: self.format,
            source: ImportSource::Chosen(UserChosenPath::new(PathBuf::from(path))),
            sheet: (self.format == TabularFormat::Xlsx && !sheet.is_empty())
                .then(|| sheet.to_owned()),
            mapping,
            numbers: self.numbers?.locale(),
            dates: self.dates?,
            idempotency_key: None,
        })
    }

    pub fn is_running(&self) -> bool {
        matches!(self.run, Run::Running { .. })
    }

    pub fn is_checking(&self) -> bool {
        self.dry_run.is_some()
    }

    pub fn dry_failure(&self) -> Option<Failure> {
        self.dry_failure
    }

    /// Whether the entries can be read by a dry run.
    pub fn is_complete(&self) -> bool {
        self.request().is_some()
    }

    pub fn can_dry_run(&self) -> bool {
        self.is_complete() && !self.is_checking() && !self.is_running()
    }

    /// The dry run of these very entries: an edit withdraws it.
    pub fn report(&self) -> Option<&ImportRunReport> {
        let current = self.request()?;
        let checked = self.checked.as_ref()?;
        (checked.request == current).then_some(&checked.report)
    }

    pub fn can_run(&self) -> bool {
        let valid = self.report().is_some_and(|report| report.valid > 0);
        valid && !self.is_running()
    }

    pub fn stage(&self) -> Stage {
        if !matches!(self.run, Run::Idle) {
            Stage::Result
        } else if self.report().is_some() || self.is_checking() || self.dry_failure.is_some() {
            Stage::Check
        } else if self.scenario.is_some() {
            Stage::Mapping
        } else {
            Stage::Source
        }
    }

    /// An entry changed: what was said of the old ones no longer holds.
    pub fn edited(&mut self) {
        if let Some(format) = format_of(&self.path) {
            self.format = format;
        }
        self.dry_failure = None;
        if !self.is_running() {
            self.run = Run::Idle;
            self.key = None;
        }
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::DryRun if self.can_dry_run() => {
                let Some(request) = self.request() else {
                    return;
                };
                self.checked = None;
                self.dry_failure = None;
                let tag = cx.tags.next(DRY_RUN);
                self.dry_run = Some((tag, request.clone()));
                cx.send(Command::Transfer(tag, Request::DryRun(Box::new(request))));
            }
            Intent::Run if self.can_run() => self.start(cx),
            Intent::Cancel => {
                if let Run::Running {
                    cancel, cancelling, ..
                } = &mut self.run
                    && !*cancelling
                {
                    cancel.cancel();
                    *cancelling = true;
                }
            }
            Intent::DryRun | Intent::Run => {}
        }
    }

    fn start(&mut self, cx: &mut Context) {
        let Some(checked) = &self.checked else { return };
        let key = self.key.get_or_insert_with(new_key).clone();
        let request = ImportRequest {
            idempotency_key: Some(key),
            ..checked.request.clone()
        };
        let cancel = CancelToken::default();
        let tag = cx.tags.next(RUN);
        self.run = Run::Running {
            tag,
            cancel: cancel.clone(),
            cancelling: false,
        };
        let request = Box::new(request);
        cx.send(Command::Transfer(tag, Request::Run { request, cancel }));
    }

    /// The reply of the dry run or of the run; one of them was asked for by this tag.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        if let Some((_, request)) = self.dry_run.take_if(|(asked, _)| *asked == tag) {
            match result {
                Ok(Reply::DryRun(report)) => {
                    self.checked = Some(Checked {
                        request,
                        report: *report,
                    });
                }
                Ok(_) => self.dry_failure = Some(Failure::BackendUnavailable),
                Err(failure) => self.dry_failure = Some(failure),
            }
            return;
        }
        if matches!(&self.run, Run::Running { tag: running, .. } if *running == tag) {
            self.run = match result {
                Ok(Reply::Imported(report)) => {
                    self.checked = None;
                    self.key = None;
                    Run::Done(report)
                }
                Ok(_) => Run::Failed(Failure::BackendUnavailable),
                Err(Failure::Backend(wl_backend_api::BackendError::Cancelled)) => Run::Cancelled,
                Err(failure) => Run::Failed(failure),
            };
        }
    }

    /// The dataset may have changed: what the dry run read is read again.
    pub fn invalidate(&mut self) {
        self.checked = None;
    }
}
