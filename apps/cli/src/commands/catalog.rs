use wl_backend_api::{
    BusinessBackend, CatalogQuery, NewService, NewServiceGroup, NewUnit, NewUnitRatio,
    ServiceGroupId, ServiceGroupPatch, ServiceId, ServicePatch, ServiceQuery, UnitId, UnitPatch,
    UnitRatioId, UnitRatioPatch,
};

use super::unsupported;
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

fn catalog_list(list: ArchivableList) -> Result<Reply, Failure> {
    let query = CatalogQuery {
        archived: list.archived.filter(),
    };
    unsupported((query, list.page.request()))
}

pub fn service_groups<B: BusinessBackend>(
    _backend: &B,
    action: ServiceGroups,
) -> Result<Reply, Failure> {
    match action {
        ServiceGroups::List(list) => catalog_list(list),
        ServiceGroups::Create(create) => {
            let request: NewServiceGroup =
                create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((request, create.key.key()))
        }
        ServiceGroups::Update(update) => {
            let patch: ServiceGroupPatch =
                update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((
                ServiceGroupId(record.target.id),
                record.expected_revision,
                patch,
            ))
        }
        ServiceGroups::Archive(record) | ServiceGroups::Unarchive(record) => {
            unsupported((ServiceGroupId(record.target.id), record.expected_revision))
        }
    }
}

pub fn services<B: BusinessBackend>(_backend: &B, action: Services) -> Result<Reply, Failure> {
    match action {
        Services::List(list) => {
            let query = ServiceQuery {
                group: None,
                archived: list.archived.filter(),
                search: list.search,
            };
            unsupported((query, list.page.request()))
        }
        Services::Show(target) => unsupported(ServiceId(target.id)),
        Services::Create(create) => {
            let request: NewService = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((request, create.key.key()))
        }
        Services::Update(update) => {
            let patch: ServicePatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((ServiceId(record.target.id), record.expected_revision, patch))
        }
        Services::Archive(record) | Services::Unarchive(record) => {
            unsupported((ServiceId(record.target.id), record.expected_revision))
        }
    }
}

pub fn units<B: BusinessBackend>(_backend: &B, action: Units) -> Result<Reply, Failure> {
    match action {
        Units::List(list) => catalog_list(list),
        Units::Create(confirmed) => {
            let create = confirmed.create;
            let request: NewUnit = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((
                request,
                create.key.key(),
                confirmed.confirmation.execution(),
            ))
        }
        Units::Update(confirmed) => {
            let update = confirmed.update;
            let patch: UnitPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((
                UnitId(record.target.id),
                record.expected_revision,
                patch,
                confirmed.confirmation.execution(),
            ))
        }
        Units::Archive(confirmed) | Units::Unarchive(confirmed) => {
            let record = confirmed.record;
            unsupported((
                UnitId(record.target.id),
                record.expected_revision,
                confirmed.confirmation.execution(),
            ))
        }
    }
}

pub fn ratios<B: BusinessBackend>(_backend: &B, action: Ratios) -> Result<Reply, Failure> {
    match action {
        Ratios::List(list) => catalog_list(list),
        Ratios::Create(confirmed) => {
            let create = confirmed.create;
            let request: NewUnitRatio = create.input.load(|bytes| serde_json::from_slice(bytes))?;
            unsupported((
                request,
                create.key.key(),
                confirmed.confirmation.execution(),
            ))
        }
        Ratios::Update(confirmed) => {
            let update = confirmed.update;
            let patch: UnitRatioPatch = update.input.load(|bytes| serde_json::from_slice(bytes))?;
            let record = update.record;
            unsupported((
                UnitRatioId(record.target.id),
                record.expected_revision,
                patch,
                confirmed.confirmation.execution(),
            ))
        }
        Ratios::Archive(confirmed) => {
            let record = confirmed.record;
            unsupported((
                UnitRatioId(record.target.id),
                record.expected_revision,
                confirmed.confirmation.execution(),
            ))
        }
    }
}
