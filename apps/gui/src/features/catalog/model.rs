//! What the catalog module has loaded and is editing.

use wl_backend_api::{
    ArchivedFilter, ColumnId, Cursor, FieldError, FieldId, FieldReason, Language, NewService,
    NewServiceGroup, NewUnit, NewUnitRatio, Patch, RecordId, ServiceGroupId, ServiceGroupPatch,
    ServiceGroupView, ServicePatch, ServiceView, UnitId, UnitKind, UnitPatch, UnitRatioId,
    UnitRatioPatch, UnitRatioView, UnitView,
};

use super::editing::{EditIntent, Editing, Finished, Form, Target, refused};
use super::worker::{Reply, Request};
use crate::features::Context;
use crate::forms::pricing_editor::{canonical, localized};
use crate::messages::Failure;
use crate::widgets::grid::layout::ColumnDef;
use crate::widgets::grid::{GridCore, SelectionMode};
use crate::widgets::paged::{PagedList, Remote};
use crate::worker::{Command, RequestTag};

const LIST: &str = "catalog_list";
const NAMES: &str = "catalog_names";
const WRITE: &str = "catalog_write";
const CURRENT: &str = "catalog_current";

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Tab {
    #[default]
    Groups,
    Services,
    Units,
    Ratios,
}

/// One row of any of the four lists.
#[derive(Debug, Clone)]
pub enum Record {
    Group(ServiceGroupView),
    Service(ServiceView),
    Unit(UnitView),
    Ratio(UnitRatioView),
}

impl Record {
    pub fn target(&self) -> Target {
        let (id, revision) = match self {
            Self::Group(view) => (view.id.0, view.revision),
            Self::Service(view) => (view.id.0, view.revision),
            Self::Unit(view) => (view.id.0, view.revision),
            Self::Ratio(view) => (view.id.0, view.revision),
        };
        Target { id, revision }
    }

    pub fn is_archived(&self) -> bool {
        match self {
            Self::Group(view) => view.archived_at.is_some(),
            Self::Service(view) => view.archived_at.is_some(),
            Self::Unit(view) => view.archived_at.is_some(),
            Self::Ratio(view) => view.archived_at.is_some(),
        }
    }

    /// A ratio cannot be brought back, and a unit of an unknown kind is read
    /// only.
    pub fn can_edit(&self) -> bool {
        !self.is_archived() && !matches!(self, Self::Unit(unit) if unit.kind.value.is_none())
    }

    pub fn can_unarchive(&self) -> bool {
        self.is_archived() && !matches!(self, Self::Ratio(_))
    }
}

/// The records other records point at.
#[derive(Debug, Clone, Default)]
pub struct Names {
    pub groups: Vec<ServiceGroupView>,
    pub units: Vec<UnitView>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CatalogForm {
    Group {
        parent: Option<ServiceGroupId>,
        name: String,
    },
    Service {
        group: Option<ServiceGroupId>,
        name: String,
        service_type: String,
        source: String,
        target: String,
    },
    Unit {
        kind: UnitKind,
        name: String,
    },
    Ratio {
        from: Option<UnitId>,
        to: Option<UnitId>,
        ratio: String,
    },
}

#[derive(Debug, Clone)]
pub enum Write {
    CreateGroup(NewServiceGroup),
    UpdateGroup(ServiceGroupId, i64, ServiceGroupPatch),
    CreateService(NewService),
    UpdateService(wl_backend_api::ServiceId, i64, ServicePatch),
    CreateUnit(NewUnit),
    UpdateUnit(UnitId, i64, UnitPatch),
    CreateRatio(NewUnitRatio),
    UpdateRatio(UnitRatioId, i64, UnitRatioPatch),
    Archive(Tab, Target),
    Unarchive(Tab, Target),
}

/// Collects the entries a request cannot be built from.
#[derive(Default)]
struct Check(Vec<FieldError>);

impl Check {
    fn text(&mut self, field: FieldId, value: &str) -> String {
        if value.trim().is_empty() {
            self.0.push(refused(field, FieldReason::Required));
        }
        value.trim().to_owned()
    }

    fn chosen<T>(&mut self, field: FieldId, value: Option<T>) -> Option<T> {
        if value.is_none() {
            self.0.push(refused(field, FieldReason::Required));
        }
        value
    }

    fn done<T>(self, value: Option<T>) -> Result<T, Vec<FieldError>> {
        match value {
            Some(value) if self.0.is_empty() => Ok(value),
            _ => Err(self.0),
        }
    }
}

fn optional(text: &str) -> Option<String> {
    Some(text.trim())
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

fn patch<T>(value: Option<T>) -> Patch<T> {
    value.map_or(Patch::Clear, Patch::Set)
}

fn group_write(
    target: Option<Target>,
    parent: Option<ServiceGroupId>,
    name: &str,
) -> Result<Write, Vec<FieldError>> {
    let mut check = Check::default();
    let name = check.text(FieldId::ServiceGroupName, name);
    check.done(Some(match target {
        None => Write::CreateGroup(NewServiceGroup { parent, name }),
        Some(Target { id, revision }) => {
            let change = ServiceGroupPatch {
                parent: patch(parent),
                name: Some(name),
            };
            Write::UpdateGroup(ServiceGroupId(id), revision, change)
        }
    }))
}

fn service_write(
    target: Option<Target>,
    group: Option<ServiceGroupId>,
    [name, service_type, source, language]: [&str; 4],
) -> Result<Write, Vec<FieldError>> {
    let mut check = Check::default();
    let group = check.chosen(FieldId::ServiceGroup, group);
    let name = check.text(FieldId::ServiceName, name);
    let service_type = check.text(FieldId::ServiceServiceType, service_type);
    let (source, language) = (optional(source), optional(language));
    check.done(group.map(|group| match target {
        None => Write::CreateService(NewService {
            group,
            name,
            service_type,
            source_language: source,
            target_language: language,
        }),
        Some(Target { id, revision }) => {
            let change = ServicePatch {
                group: Some(group),
                name: Some(name),
                service_type: Some(service_type),
                source_language: patch(source),
                target_language: patch(language),
            };
            Write::UpdateService(wl_backend_api::ServiceId(id), revision, change)
        }
    }))
}

fn unit_write(
    target: Option<Target>,
    kind: UnitKind,
    name: &str,
) -> Result<Write, Vec<FieldError>> {
    let mut check = Check::default();
    let name = check.text(FieldId::UnitName, name);
    check.done(Some(match target {
        None => Write::CreateUnit(NewUnit { kind, name }),
        Some(Target { id, revision }) => {
            let change = UnitPatch {
                kind: Some(kind),
                name: Some(name),
            };
            Write::UpdateUnit(UnitId(id), revision, change)
        }
    }))
}

fn ratio_write(
    target: Option<Target>,
    from: Option<UnitId>,
    to: Option<UnitId>,
    text: &str,
    language: Language,
) -> Result<Write, Vec<FieldError>> {
    let mut check = Check::default();
    let from = check.chosen(FieldId::RatioFrom, from);
    let to = check.chosen(FieldId::RatioTo, to);
    let entered = check.text(FieldId::RatioRatio, text);
    let ratio = canonical(language, &entered);
    if ratio.is_none() && !entered.is_empty() {
        check
            .0
            .push(refused(FieldId::RatioRatio, FieldReason::Malformed));
    }
    let built = from
        .zip(to)
        .zip(ratio)
        .map(|((from, to), ratio)| match target {
            None => Write::CreateRatio(NewUnitRatio { from, to, ratio }),
            Some(Target { id, revision }) => {
                let change = UnitRatioPatch {
                    from: Some(from),
                    to: Some(to),
                    ratio: Some(ratio),
                };
                Write::UpdateRatio(UnitRatioId(id), revision, change)
            }
        });
    check.done(built)
}

impl Form for CatalogForm {
    type Write = Write;

    fn write(&self, target: Option<Target>, language: Language) -> Result<Write, Vec<FieldError>> {
        match self {
            Self::Group { parent, name } => group_write(target, *parent, name),
            Self::Service {
                group,
                name,
                service_type,
                source,
                target: into,
            } => service_write(target, *group, [name, service_type, source, into]),
            Self::Unit { kind, name } => unit_write(target, *kind, name),
            Self::Ratio { from, to, ratio } => ratio_write(target, *from, *to, ratio, language),
        }
    }

    fn confirms(write: &Write) -> bool {
        !matches!(
            write,
            Write::CreateGroup(_)
                | Write::UpdateGroup(..)
                | Write::CreateService(_)
                | Write::UpdateService(..)
        )
    }

    fn entries(&self) -> Vec<(FieldId, String)> {
        use FieldId as F;
        let shown = |id: Option<RecordId>| id.map(|id| id.to_string()).unwrap_or_default();
        match self {
            Self::Group { parent, name } => vec![
                (F::ServiceGroupParent, shown(parent.map(|id| id.0))),
                (F::ServiceGroupName, name.clone()),
            ],
            Self::Service {
                group,
                name,
                service_type,
                source,
                target,
            } => vec![
                (F::ServiceGroup, shown(group.map(|id| id.0))),
                (F::ServiceName, name.clone()),
                (F::ServiceServiceType, service_type.clone()),
                (F::ServiceSourceLanguage, source.clone()),
                (F::ServiceTargetLanguage, target.clone()),
            ],
            Self::Unit { kind, name } => vec![
                (F::UnitKind, format!("{kind:?}")),
                (F::UnitName, name.clone()),
            ],
            Self::Ratio { from, to, ratio } => vec![
                (F::RatioFrom, shown(from.map(|id| id.0))),
                (F::RatioTo, shown(to.map(|id| id.0))),
                (F::RatioRatio, ratio.clone()),
            ],
        }
    }

    fn take(&mut self, current: &Self, field: FieldId) {
        use FieldId as F;
        match (self, current) {
            (Self::Group { parent, name }, Self::Group { parent: p, name: n }) => match field {
                F::ServiceGroupParent => *parent = *p,
                _ => name.clone_from(n),
            },
            (
                Self::Service {
                    group,
                    name,
                    service_type,
                    source,
                    target,
                },
                Self::Service {
                    group: g,
                    name: n,
                    service_type: k,
                    source: s,
                    target: t,
                },
            ) => match field {
                F::ServiceGroup => *group = *g,
                F::ServiceName => name.clone_from(n),
                F::ServiceServiceType => service_type.clone_from(k),
                F::ServiceSourceLanguage => source.clone_from(s),
                _ => target.clone_from(t),
            },
            (Self::Unit { kind, name }, Self::Unit { kind: k, name: n }) => match field {
                F::UnitKind => *kind = *k,
                _ => name.clone_from(n),
            },
            (
                Self::Ratio { from, to, ratio },
                Self::Ratio {
                    from: f,
                    to: t,
                    ratio: r,
                },
            ) => match field {
                F::RatioFrom => *from = *f,
                F::RatioTo => *to = *t,
                _ => ratio.clone_from(r),
            },
            _ => {}
        }
    }
}

/// The empty form of a tab.
fn blank(tab: Tab) -> CatalogForm {
    match tab {
        Tab::Groups => CatalogForm::Group {
            parent: None,
            name: String::new(),
        },
        Tab::Services => CatalogForm::Service {
            group: None,
            name: String::new(),
            service_type: String::new(),
            source: String::new(),
            target: String::new(),
        },
        Tab::Units => CatalogForm::Unit {
            kind: UnitKind::Words,
            name: String::new(),
        },
        Tab::Ratios => CatalogForm::Ratio {
            from: None,
            to: None,
            ratio: String::new(),
        },
    }
}

fn form_of(record: &Record, language: Language) -> CatalogForm {
    match record {
        Record::Group(view) => CatalogForm::Group {
            parent: view.parent,
            name: view.name.clone(),
        },
        Record::Service(view) => CatalogForm::Service {
            group: Some(view.group),
            name: view.name.clone(),
            service_type: view.service_type.clone(),
            source: view.source_language.clone().unwrap_or_default(),
            target: view.target_language.clone().unwrap_or_default(),
        },
        Record::Unit(view) => CatalogForm::Unit {
            kind: view.kind.value.unwrap_or(UnitKind::Custom),
            name: view.name.clone(),
        },
        Record::Ratio(view) => CatalogForm::Ratio {
            from: Some(view.from),
            to: Some(view.to),
            ratio: localized(language, &view.ratio),
        },
    }
}

/// Id, title, default width and whether it is an amount.
pub type ColumnSpec = (&'static str, &'static str, u16, bool);

const STATUS: ColumnSpec = ("status", "catalog.column.status", 130, false);

/// The default columns of a tab, within the 750pt of AM-05.
pub fn columns(tab: Tab) -> &'static [ColumnSpec] {
    match tab {
        Tab::Groups => &[
            ("name", "field.service_group.name", 320, false),
            ("parent", "field.service_group.parent", 290, false),
            STATUS,
        ],
        Tab::Services => &[
            ("name", "field.service.name", 220, false),
            ("group", "field.service.group", 170, false),
            ("type", "field.service.service_type", 130, false),
            ("languages", "catalog.column.languages", 100, false),
            STATUS,
        ],
        Tab::Units => &[
            ("name", "field.unit.name", 320, false),
            ("kind", "field.unit.kind", 290, false),
            STATUS,
        ],
        Tab::Ratios => &[
            ("from", "field.ratio.from", 250, false),
            ("to", "field.ratio.to", 250, false),
            ("ratio", "field.ratio.ratio", 120, false),
            STATUS,
        ],
    }
}

fn tab_grid(tab: Tab) -> GridCore<RecordId> {
    let columns = columns(tab).iter().map(|&(name, _, width, _)| ColumnDef {
        id: ColumnId::new(name).expect("a valid column id"),
        min_width: 64,
        default_width: width,
    });
    GridCore::new(columns.collect(), SelectionMode::Single).expect("a valid column catalogue")
}

/// The grid of each tab, in the order of [`Tab`].
struct Grids([GridCore<RecordId>; 4]);

impl Default for Grids {
    fn default() -> Self {
        Self([Tab::Groups, Tab::Services, Tab::Units, Tab::Ratios].map(tab_grid))
    }
}

#[derive(Debug, Clone, Copy)]
pub enum Intent {
    Tab(Tab),
    Filter(ArchivedFilter),
    Select(RecordId),
    New,
    Edit(RecordId),
    Archive(RecordId),
    Unarchive(RecordId),
    ClearFilters,
    More,
    Retry,
    Editor(EditIntent),
}

#[derive(Default)]
pub struct Model {
    pub tab: Tab,
    pub filter: ArchivedFilter,
    pub list: PagedList<Record>,
    pub names: Remote<Names>,
    grids: Grids,
    /// A following page is on its way.
    pub loading_more: bool,
    pub edit: Editing<CatalogForm>,
    current: Remote<Record>,
    /// The record to read again after a conflict.
    wanted: Option<RecordId>,
    language: Language,
}

impl Model {
    #[cfg(test)]
    pub fn rows(&self) -> &[Record] {
        self.list.rows()
    }

    /// Columns, selection and cursor of the tab shown.
    pub fn grid(&self) -> &GridCore<RecordId> {
        &self.grids.0[self.tab as usize]
    }

    pub fn grid_mut(&mut self) -> &mut GridCore<RecordId> {
        &mut self.grids.0[self.tab as usize]
    }

    /// The selected record, while it is loaded.
    pub fn selected(&self) -> Option<&Record> {
        let selection = self.grid().selection();
        if selection.is_empty() {
            return None;
        }
        let mut rows = self.list.rows().iter();
        rows.find(|record| selection.contains(&record.target().id))
    }

    /// The grid to draw, with what its reader borrows meanwhile.
    pub fn parts(&mut self) -> (&mut GridCore<RecordId>, &[Record], Option<&Names>) {
        let grid = &mut self.grids.0[self.tab as usize];
        (grid, self.list.rows(), self.names.value())
    }

    fn find(&self, id: RecordId) -> Option<&Record> {
        let mut rows = self.list.rows().iter();
        rows.find(|record| record.target().id == id)
    }

    /// Tells the grid what the list now holds (FR-06).
    fn sync_grid(&mut self) {
        self.loading_more = false;
        if self.list.failure().is_some() {
            self.grid_mut().load_failed();
        } else if !self.list.needs_load() {
            let ids: Vec<_> = self.list.rows().iter().map(|r| r.target().id).collect();
            let total = self.list.total();
            self.grid_mut().loaded(&ids, total);
        }
    }

    /// A stale tag must change nothing.
    pub fn apply(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        match tag.view {
            LIST => {
                let result = result.and_then(|reply| match reply {
                    Reply::Page(page) => Ok(page),
                    _ => Err(Failure::BackendUnavailable),
                });
                if self.list.accept(tag, result) {
                    self.sync_grid();
                }
            }
            NAMES => {
                let result = result.and_then(|reply| match reply {
                    Reply::Names(names) => Ok(names),
                    _ => Err(Failure::BackendUnavailable),
                });
                self.names.accept(tag, result);
            }
            WRITE => match self.edit.finished(tag, result.map(drop)) {
                Finished::Stale => {}
                Finished::Done => self.reload(),
                Finished::Conflict(target) => {
                    self.wanted = Some(target.id);
                    self.current.invalidate();
                }
                Finished::Failed => {
                    if self.edit.open.is_none() {
                        self.reload();
                    }
                }
            },
            CURRENT => self.apply_current(tag, result),
            _ => {}
        }
    }

    fn apply_current(&mut self, tag: RequestTag, result: Result<Reply, Failure>) {
        let result = result.and_then(|reply| match reply {
            Reply::Current(record) => Ok(record),
            _ => Err(Failure::BackendUnavailable),
        });
        if !self.current.accept(tag, result) {
            return;
        }
        self.wanted = None;
        // Saving again meets the conflict again, which reads the record again.
        self.edit.failure = self.current.failure().or(self.edit.failure);
        if let Some(record) = self.current.value() {
            let form = form_of(record, self.language);
            self.edit.compare(record.target(), form);
        }
    }

    fn reload(&mut self) {
        self.list.invalidate();
        self.names.invalidate();
        self.loading_more = false;
    }

    /// Sends what the view is missing.
    pub fn load(&mut self, cx: &mut Context) {
        self.language = cx.language;
        if self.list.needs_load() {
            let filtered = self.filter != ArchivedFilter::Active;
            let tag = self.list.refresh(cx.tags, LIST, filtered);
            self.send_list(tag, None, cx);
        }
        if self.names.needs_load() {
            let tag = self.names.begin(cx.tags, NAMES);
            cx.send(Command::Catalog(tag, Request::Names));
        }
        if let Some(id) = self.wanted
            && self.current.needs_load()
        {
            let tag = self.current.begin(cx.tags, CURRENT);
            cx.send(Command::Catalog(tag, Request::Current(self.tab, id)));
        }
    }

    fn send_list(&self, tag: RequestTag, cursor: Option<Cursor>, cx: &mut Context) {
        let request = Request::List {
            tab: self.tab,
            archived: self.filter,
            cursor,
        };
        cx.send(Command::Catalog(tag, request));
    }

    pub fn act(&mut self, intent: Intent, cx: &mut Context) {
        match intent {
            Intent::Tab(tab) if tab != self.tab => {
                self.tab = tab;
                self.reload();
            }
            Intent::Tab(_) => {}
            Intent::Filter(filter) => {
                self.filter = filter;
                self.reload();
            }
            // The grid is Single and offers every loaded row.
            Intent::Select(id) => drop(self.grid_mut().select(id)),
            Intent::New => self.start_new(),
            Intent::Edit(id) => self.open(id, cx.language),
            Intent::Archive(id) => self.ask(id, Write::Archive),
            Intent::Unarchive(id) => self.ask(id, Write::Unarchive),
            Intent::ClearFilters => {
                self.filter = ArchivedFilter::default();
                self.reload();
            }
            Intent::More => {
                if let Some((tag, cursor)) = self.list.more(cx.tags, LIST) {
                    self.loading_more = true;
                    self.grid_mut().load_pending();
                    self.send_list(tag, Some(cursor), cx);
                }
            }
            Intent::Retry => self.reload(),
            Intent::Editor(intent) => {
                let send = self.edit.act(intent, cx, WRITE);
                self.send(send, cx);
            }
        }
    }

    /// The language of the last frame, for the regional display.
    pub fn language(&self) -> Language {
        self.language
    }

    pub fn send(&self, write: Option<(RequestTag, Write)>, cx: &mut Context) {
        if let Some((tag, write)) = write {
            cx.send(Command::Catalog(tag, Request::Write(write)));
        }
    }

    /// The New action of the list, by its button or by Ctrl+N.
    pub fn start_new(&mut self) {
        self.edit.start(None, blank(self.tab));
    }

    fn open(&mut self, id: RecordId, language: Language) {
        let Some(record) = self.find(id) else {
            return;
        };
        if record.can_edit() {
            let (target, form) = (record.target(), form_of(record, language));
            self.edit.start(Some(target), form);
            self.grid_mut().reveal_cursor_on_return();
        }
    }

    fn ask(&mut self, id: RecordId, write: fn(Tab, Target) -> Write) {
        if let Some(record) = self.find(id) {
            let target = record.target();
            self.edit.ask(write(self.tab, target));
        }
    }

    pub fn invalidate_all(&mut self) {
        self.reload();
        self.edit.invalidate();
        self.current.invalidate();
    }
}
