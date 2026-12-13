//! What one aggregate reads about the records of another.

use wl_backend_api::{
    ClientId, ContactId, ProjectId, Result, ServiceGroupId, ServiceId, SpecialStatusId, UnitId,
    UnitRatioId,
};
use wl_domain::RecordId;

/// The facts about a client that rules on other records depend on.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PartyRef {
    pub kind: String,
    pub archived: bool,
    pub currency: String,
    pub minimum_fee: Option<i64>,
    pub minimum_fee_scope: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ServiceRef {
    pub group: ServiceGroupId,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitRef {
    pub kind: String,
    pub name: String,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RatioRef {
    pub from: UnitId,
    pub to: UnitId,
    pub ratio: String,
    pub archived: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpecialStatusRef {
    pub applies_to: String,
    pub archived: bool,
}

/// Every lookup answers `None` for an id no record has.
pub trait ReferenceTx {
    /// Lineage of the active dataset.
    fn lineage_id(&mut self) -> Result<RecordId>;
    fn party(&mut self, id: ClientId) -> Result<Option<PartyRef>>;
    /// The client of a contact, and whether the contact is archived.
    fn contact_owner(&mut self, id: ContactId) -> Result<Option<(ClientId, bool)>>;
    /// The client of a project, and the stored status of the project.
    fn project_owner(&mut self, id: ProjectId) -> Result<Option<(ClientId, String)>>;
    fn service_ref(&mut self, id: ServiceId) -> Result<Option<ServiceRef>>;
    fn unit_ref(&mut self, id: UnitId) -> Result<Option<UnitRef>>;
    fn ratio_ref(&mut self, id: UnitRatioId) -> Result<Option<RatioRef>>;
    fn special_status_ref(&mut self, id: SpecialStatusId) -> Result<Option<SpecialStatusRef>>;
}
