use wl_backend_api::{
    BusinessBackend, CatalogQuery, NewService, NewServiceGroup, NewUnit, NewUnitRatio, PageRequest,
    ServiceGroupId, ServiceGroupPatch, ServiceId, ServicePatch, ServiceQuery, UnitId, UnitPatch,
    UnitRatioId, UnitRatioPatch,
};

use crate::args::{
    ArchivableList, Archived, ConfirmedCreate, ConfirmedRevised, ConfirmedUpdate, Create, Paging,
    Revised, Target, Update,
};
use crate::exit::Failure;
use crate::output::Reply;

subcommands!(ServiceGroups {
    List(ArchivableList) => ServiceGroupList,
    Create(Create) => ServiceGroupCreate,
    Update(Update) => ServiceGroupUpdate,
    Archive(Revised) => ServiceGroupArchive,
    Unarchive(Revised) => ServiceGroupUnarchive,
});

subcommands!(Services {
    List(ServiceList) => ServiceList,
    Show(Target) => ServiceGet,
    Create(Create) => ServiceCreate,
    Update(Update) => ServiceUpdate,
    Archive(Revised) => ServiceArchive,
    Unarchive(Revised) => ServiceUnarchive,
});

subcommands!(Units {
    List(ArchivableList) => UnitList,
    Create(ConfirmedCreate) => UnitCreate,
    Update(ConfirmedUpdate) => UnitUpdate,
    Archive(ConfirmedRevised) => UnitArchive,
    Unarchive(ConfirmedRevised) => UnitUnarchive,
});

subcommands!(Ratios {
    List(ArchivableList) => RatioList,
    Create(ConfirmedCreate) => RatioCreate,
    Update(ConfirmedUpdate) => RatioUpdate,
    Archive(ConfirmedRevised) => RatioArchive,
});

#[derive(Debug, clap::Args)]
pub struct ServiceList {
    /// Part of a name.
    #[arg(long)]
    search: Option<String>,
    #[command(flatten)]
    archived: Archived,
    #[command(flatten)]
    page: Paging,
}

fn catalog_list(list: ArchivableList) -> (CatalogQuery, PageRequest) {
    let query = CatalogQuery {
        archived: list.archived.filter(),
    };
    (query, list.page.request())
}

pub fn service_groups<B: BusinessBackend>(
    backend: &B,
    action: ServiceGroups,
) -> Result<Reply, Failure> {
    match action {
        ServiceGroups::List(list) => {
            let (query, page) = catalog_list(list);
            Reply::of(&backend.list_service_groups(&query, &page)?)
        }
        ServiceGroups::Create(create) => {
            let request: NewServiceGroup =
                create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            Reply::of(&backend.create_service_group(&request, key.as_ref())?)
        }
        ServiceGroups::Update(update) => {
            let patch: ServiceGroupPatch =
                update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = ServiceGroupId(record.target.id);
            Reply::of(&backend.update_service_group(id, record.expected_revision, &patch)?)
        }
        ServiceGroups::Archive(record) => {
            let id = ServiceGroupId(record.target.id);
            Reply::of(&backend.archive_service_group(id, record.expected_revision)?)
        }
        ServiceGroups::Unarchive(record) => {
            let id = ServiceGroupId(record.target.id);
            Reply::of(&backend.unarchive_service_group(id, record.expected_revision)?)
        }
    }
}

pub fn services<B: BusinessBackend>(backend: &B, action: Services) -> Result<Reply, Failure> {
    match action {
        Services::List(list) => {
            let query = ServiceQuery {
                group: None,
                archived: list.archived.filter(),
                search: list.search,
            };
            Reply::of(&backend.list_services(&query, &list.page.request())?)
        }
        Services::Show(target) => Reply::of(&backend.service(ServiceId(target.id))?),
        Services::Create(create) => {
            let request: NewService = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            Reply::of(&backend.create_service(&request, key.as_ref())?)
        }
        Services::Update(update) => {
            let patch: ServicePatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = ServiceId(record.target.id);
            Reply::of(&backend.update_service(id, record.expected_revision, &patch)?)
        }
        Services::Archive(record) => {
            let id = ServiceId(record.target.id);
            Reply::of(&backend.archive_service(id, record.expected_revision)?)
        }
        Services::Unarchive(record) => {
            let id = ServiceId(record.target.id);
            Reply::of(&backend.unarchive_service(id, record.expected_revision)?)
        }
    }
}

pub fn units<B: BusinessBackend>(backend: &B, action: Units) -> Result<Reply, Failure> {
    match action {
        Units::List(list) => {
            let (query, page) = catalog_list(list);
            Reply::of(&backend.list_units(&query, &page)?)
        }
        Units::Create(confirmed) => {
            let create = confirmed.create;
            let request: NewUnit = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.create_unit(&request, key.as_ref(), execution)?)
        }
        Units::Update(confirmed) => {
            let update = confirmed.update;
            let patch: UnitPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = UnitId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.update_unit(id, record.expected_revision, &patch, execution)?)
        }
        Units::Archive(confirmed) => {
            let record = confirmed.record;
            let id = UnitId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.archive_unit(id, record.expected_revision, execution)?)
        }
        Units::Unarchive(confirmed) => {
            let record = confirmed.record;
            let id = UnitId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.unarchive_unit(id, record.expected_revision, execution)?)
        }
    }
}

pub fn ratios<B: BusinessBackend>(backend: &B, action: Ratios) -> Result<Reply, Failure> {
    match action {
        Ratios::List(list) => {
            let (query, page) = catalog_list(list);
            Reply::of(&backend.list_ratios(&query, &page)?)
        }
        Ratios::Create(confirmed) => {
            let create = confirmed.create;
            let request: NewUnitRatio = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            let key = create.key.key();
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.create_ratio(&request, key.as_ref(), execution)?)
        }
        Ratios::Update(confirmed) => {
            let update = confirmed.update;
            let patch: UnitRatioPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            let id = UnitRatioId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.update_ratio(id, record.expected_revision, &patch, execution)?)
        }
        Ratios::Archive(confirmed) => {
            let record = confirmed.record;
            let id = UnitRatioId(record.target.id);
            let execution = confirmed.confirmation.execution();
            Reply::of(&backend.archive_ratio(id, record.expected_revision, execution)?)
        }
    }
}
