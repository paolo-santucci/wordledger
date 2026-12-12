//! Service groups, services, units and conversion ratios.
//!
//! Records are archived, never deleted. Unit and ratio writes are sensitive:
//! their rules are checked for the plan and again when it is applied. Every
//! request is checked for existence, then revision, then confirmation, then
//! its values.

use wl_backend_api::{
    BackendError, CatalogQuery, Coded, Consequence, ConsequenceCode, Execution, FieldError,
    FieldId, FieldReason, Fields, IdempotencyKey, NewService, NewServiceGroup, NewUnit,
    NewUnitRatio, OperationId, Outcome, Page, PageRequest, Patch, PlannedRecord, RecordKind,
    Result, RuleViolation, Serialize, ServiceGroupId, ServiceGroupPatch, ServiceGroupView,
    ServiceId, ServicePatch, ServiceQuery, ServiceView, UnitId, UnitKind, UnitPatch, UnitRatioId,
    UnitRatioPatch, UnitRatioView, UnitView,
};
use wl_domain::{CodeSet, ExactDecimal, RecordId, UtcTimestamp, checked_increment};

use crate::query::{Keyset, decode_row_cursor, encode_row_cursor};
use crate::runner::{Audited, Ctx, PlanBody, UseCase};
use crate::{
    AccessGate, AuditSubject, BusinessStore, BusinessTx, Fingerprinter, PricingRef, PricingTx,
    ProfileLock, StoredService, StoredServiceGroup, StoredUnit, StoredUnitRatio, revision,
};

const MAX_NAME_CHARS: usize = 512;
const MAX_SERVICE_TYPE_CHARS: usize = 64;
const MAX_LANGUAGE_CHARS: usize = 35;
const MAX_RATIO_SCALE: usize = 10;

/// The catalogue use cases of one interface. Every `rev` is the revision the
/// caller last read.
pub struct Catalog<'a, S, L, G, F>(pub &'a UseCase<S, L, G, F>);

impl<S: BusinessStore, L: ProfileLock, G: AccessGate, F: Fingerprinter> Catalog<'_, S, L, G, F> {
    pub fn list_service_groups(
        &self,
        query: &CatalogQuery,
        page: &PageRequest,
    ) -> Result<Page<ServiceGroupView>> {
        self.list::<StoredServiceGroup>(OperationId::ServiceGroupList, page, |tx, after, limit| {
            tx.list_service_groups(query, after, limit)
        })
    }

    pub fn create_service_group(
        &self,
        request: &NewServiceGroup,
        key: Option<&IdempotencyKey>,
    ) -> Result<ServiceGroupView> {
        let op = OperationId::ServiceGroupCreate;
        self.create(op, &request.fields(), key, request, |tx, id, now| {
            if let Some(parent) = request.parent {
                usable(&existing::<StoredServiceGroup>(tx, parent.0)?)?;
            }
            required_text(FieldId::ServiceGroupName, &request.name, MAX_NAME_CHARS)?;
            Ok(StoredServiceGroup {
                id: ServiceGroupId(id),
                parent: request.parent,
                name: request.name.clone(),
                archived_at: None,
                created_at: now,
                revision: 0,
            })
        })
    }

    pub fn update_service_group(
        &self,
        id: ServiceGroupId,
        rev: i64,
        patch: &ServiceGroupPatch,
    ) -> Result<ServiceGroupView> {
        let op = OperationId::ServiceGroupUpdate;
        self.change(op, &patch.fields(), (id.0, rev), |tx, _, group| {
            edited_group(tx, group, patch)
        })
    }

    pub fn archive_service_group(&self, id: ServiceGroupId, rev: i64) -> Result<ServiceGroupView> {
        let op = OperationId::ServiceGroupArchive;
        self.change::<StoredServiceGroup>(op, &[], (id.0, rev), |tx, ctx, group| {
            with_archive_state(tx, group, Some(ctx.now))
        })
    }

    pub fn unarchive_service_group(
        &self,
        id: ServiceGroupId,
        rev: i64,
    ) -> Result<ServiceGroupView> {
        let op = OperationId::ServiceGroupUnarchive;
        self.change::<StoredServiceGroup>(op, &[], (id.0, rev), |tx, _, group| {
            with_archive_state(tx, group, None)
        })
    }

    pub fn list_services(
        &self,
        query: &ServiceQuery,
        page: &PageRequest,
    ) -> Result<Page<ServiceView>> {
        self.list::<StoredService>(OperationId::ServiceList, page, |tx, after, limit| {
            tx.list_services(query, after, limit)
        })
    }

    pub fn service(&self, id: ServiceId) -> Result<ServiceView> {
        self.0.read(OperationId::ServiceGet, |tx, _| {
            let service = existing::<StoredService>(tx, id.0)?;
            service.view(tx.epoch()?)
        })
    }

    pub fn create_service(
        &self,
        request: &NewService,
        key: Option<&IdempotencyKey>,
    ) -> Result<ServiceView> {
        let op = OperationId::ServiceCreate;
        self.create(op, &request.fields(), key, request, |tx, id, now| {
            let group = existing::<StoredServiceGroup>(tx, request.group.0)?;
            let service = StoredService {
                id: ServiceId(id),
                group: request.group,
                name: request.name.clone(),
                service_type: request.service_type.clone(),
                source_language: request.source_language.clone(),
                target_language: request.target_language.clone(),
                archived_at: None,
                created_at: now,
                revision: 0,
            };
            check_service(&service)?;
            usable(&group)?;
            Ok(service)
        })
    }

    pub fn update_service(
        &self,
        id: ServiceId,
        rev: i64,
        patch: &ServicePatch,
    ) -> Result<ServiceView> {
        let op = OperationId::ServiceUpdate;
        self.change(op, &patch.fields(), (id.0, rev), |tx, _, service| {
            edited_service(tx, service, patch)
        })
    }

    pub fn archive_service(&self, id: ServiceId, rev: i64) -> Result<ServiceView> {
        let op = OperationId::ServiceArchive;
        self.change::<StoredService>(op, &[], (id.0, rev), |tx, ctx, service| {
            with_archive_state(tx, service, Some(ctx.now))
        })
    }

    pub fn unarchive_service(&self, id: ServiceId, rev: i64) -> Result<ServiceView> {
        let op = OperationId::ServiceUnarchive;
        self.change::<StoredService>(op, &[], (id.0, rev), |tx, _, service| {
            with_archive_state(tx, service, None)
        })
    }

    pub fn list_units(&self, query: &CatalogQuery, page: &PageRequest) -> Result<Page<UnitView>> {
        self.list::<StoredUnit>(OperationId::UnitList, page, |tx, after, limit| {
            tx.list_units(query, after, limit)
        })
    }

    pub fn create_unit(
        &self,
        request: &NewUnit,
        key: Option<&IdempotencyKey>,
        execution: Execution,
    ) -> Result<Outcome<UnitView>> {
        let op = OperationId::UnitCreate;
        let fields = request.fields();
        self.create_confirmed(op, &fields, key, execution, request, |tx, id, now| {
            let unit = StoredUnit {
                id: UnitId(id),
                kind: request.kind.code().to_owned(),
                name: request.name.clone(),
                archived_at: None,
                created_at: now,
                revision: 0,
            };
            check_unit(tx, &unit)?;
            Ok(unit)
        })
    }

    pub fn update_unit(
        &self,
        id: UnitId,
        rev: i64,
        patch: &UnitPatch,
        execution: Execution,
    ) -> Result<Outcome<UnitView>> {
        self.change_confirmed(
            OperationId::UnitUpdate,
            &patch.fields(),
            execution,
            &(id.0, rev, patch),
            (id.0, rev),
            ConsequenceCode::ValueChanged,
            |tx, _, unit| edited_unit(tx, unit, patch),
        )
    }

    pub fn archive_unit(
        &self,
        id: UnitId,
        rev: i64,
        execution: Execution,
    ) -> Result<Outcome<UnitView>> {
        self.change_confirmed::<StoredUnit, _>(
            OperationId::UnitArchive,
            &[],
            execution,
            &(id.0, rev),
            (id.0, rev),
            ConsequenceCode::RecordArchived,
            |tx, ctx, unit| with_archive_state(tx, unit, Some(ctx.now)),
        )
    }

    pub fn unarchive_unit(
        &self,
        id: UnitId,
        rev: i64,
        execution: Execution,
    ) -> Result<Outcome<UnitView>> {
        self.change_confirmed::<StoredUnit, _>(
            OperationId::UnitUnarchive,
            &[],
            execution,
            &(id.0, rev),
            (id.0, rev),
            ConsequenceCode::RecordUnarchived,
            |tx, _, unit| with_archive_state(tx, unit, None),
        )
    }

    pub fn list_ratios(
        &self,
        query: &CatalogQuery,
        page: &PageRequest,
    ) -> Result<Page<UnitRatioView>> {
        self.list::<StoredUnitRatio>(OperationId::RatioList, page, |tx, after, limit| {
            tx.list_unit_ratios(query, after, limit)
        })
    }

    pub fn create_ratio(
        &self,
        request: &NewUnitRatio,
        key: Option<&IdempotencyKey>,
        execution: Execution,
    ) -> Result<Outcome<UnitRatioView>> {
        let op = OperationId::RatioCreate;
        let fields = request.fields();
        self.create_confirmed(op, &fields, key, execution, request, |tx, id, now| {
            let from = existing::<StoredUnit>(tx, request.from.0)?;
            let to = existing::<StoredUnit>(tx, request.to.0)?;
            let ratio = StoredUnitRatio {
                id: UnitRatioId(id),
                from: request.from,
                to: request.to,
                ratio: canonical_ratio(&request.ratio)?,
                archived_at: None,
                created_at: now,
                revision: 0,
            };
            check_pair(&ratio)?;
            usable(&from)?;
            usable(&to)?;
            check_free_pair(tx, &ratio)?;
            Ok(ratio)
        })
    }

    pub fn update_ratio(
        &self,
        id: UnitRatioId,
        rev: i64,
        patch: &UnitRatioPatch,
        execution: Execution,
    ) -> Result<Outcome<UnitRatioView>> {
        self.change_confirmed(
            OperationId::RatioUpdate,
            &patch.fields(),
            execution,
            &(id.0, rev, patch),
            (id.0, rev),
            ConsequenceCode::ValueChanged,
            |tx, _, ratio| edited_ratio(tx, ratio, patch),
        )
    }

    pub fn archive_ratio(
        &self,
        id: UnitRatioId,
        rev: i64,
        execution: Execution,
    ) -> Result<Outcome<UnitRatioView>> {
        self.change_confirmed::<StoredUnitRatio, _>(
            OperationId::RatioArchive,
            &[],
            execution,
            &(id.0, rev),
            (id.0, rev),
            ConsequenceCode::RecordArchived,
            |tx, ctx, ratio| with_archive_state(tx, ratio, Some(ctx.now)),
        )
    }

    fn list<R: Record>(
        &self,
        op: OperationId,
        page: &PageRequest,
        rows: impl FnOnce(&mut S::Tx<'_>, Option<&Keyset>, u16) -> Result<Vec<R>>,
    ) -> Result<Page<R::View>> {
        self.0.read(op, |tx, _| {
            let limit = page.limit()?;
            let cursor = page.cursor.as_ref();
            let after = cursor
                .map(|cursor| {
                    decode_row_cursor(op, cursor, |id| {
                        Ok(R::load(tx, id)?.map(|row| row.keyset().key))
                    })
                })
                .transpose()?;
            // One row more than asked tells whether another page follows.
            let mut found = rows(tx, after.as_ref(), limit + 1)?;
            let more = found.len() > usize::from(limit);
            found.truncate(usize::from(limit));
            let next = match found.last() {
                Some(last) if more => Some(encode_row_cursor(op, &last.keyset())?),
                _ => None,
            };
            let epoch = tx.epoch()?;
            let rows: Result<Vec<_>> = found.iter().map(|record| record.view(epoch)).collect();
            Ok(Page { rows: rows?, next })
        })
    }

    /// Inserts what `draft` builds from the request.
    fn create<R: Record, P: Serialize>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        key: Option<&IdempotencyKey>,
        payload: &P,
        draft: impl FnOnce(&mut S::Tx<'_>, RecordId, UtcTimestamp) -> Result<R>,
    ) -> Result<R::View>
    where
        R::View: Audited,
    {
        let work = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
            let record = draft(tx, ctx.ids.next_id(), ctx.now)?;
            record.insert(tx)?;
            record.view(tx.epoch()?)
        };
        self.0
            .write_keyed(op, fields, key, payload, work, |tx, ids| {
                replayed::<R, _>(tx, ids)
            })
    }

    /// Updates the record `(id, rev)` to what `change` makes of it.
    fn change<R: Record>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        (id, rev): (RecordId, i64),
        change: impl FnOnce(&mut S::Tx<'_>, &Ctx, R) -> Result<R>,
    ) -> Result<R::View>
    where
        R::View: Audited,
    {
        self.0.write(op, fields, |tx, ctx| {
            let record = current::<R, _>(tx, id, rev)?;
            let changed = change(tx, ctx, record)?;
            saved(tx, changed)
        })
    }

    /// As [`Catalog::create`], after a confirmation.
    fn create_confirmed<R: Record, P: Serialize>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        key: Option<&IdempotencyKey>,
        execution: Execution,
        payload: &P,
        draft: impl Fn(&mut S::Tx<'_>, RecordId, UtcTimestamp) -> Result<R>,
    ) -> Result<Outcome<R::View>>
    where
        R::View: Audited,
    {
        // Without a flag the answer is "confirm", whatever the values are.
        let checked = !matches!(execution, Execution::Unconfirmed);
        let plan = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
            if checked {
                draft(tx, ctx.ids.next_id(), ctx.now)?;
            }
            Ok(PlanBody {
                affected: Vec::new(),
                consequences: vec![once(ConsequenceCode::RecordCreated)],
            })
        };
        let apply = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
            let record = draft(tx, ctx.ids.next_id(), ctx.now)?;
            record.insert(tx)?;
            record.view(tx.epoch()?)
        };
        self.0.sensitive_keyed(
            op,
            fields,
            key,
            execution,
            payload,
            plan,
            apply,
            |tx, ids| replayed::<R, _>(tx, ids),
        )
    }

    /// As [`Catalog::change`], after a confirmation.
    #[expect(
        clippy::too_many_arguments,
        reason = "the sensitive contract plus the record it changes"
    )]
    fn change_confirmed<R: Record, P: Serialize>(
        &self,
        op: OperationId,
        fields: &[FieldId],
        execution: Execution,
        payload: &P,
        (id, rev): (RecordId, i64),
        consequence: ConsequenceCode,
        change: impl Fn(&mut S::Tx<'_>, &Ctx, R) -> Result<R>,
    ) -> Result<Outcome<R::View>>
    where
        R::View: Audited,
    {
        let checked = !matches!(execution, Execution::Unconfirmed);
        let plan = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
            let record = current::<R, _>(tx, id, rev)?;
            let mut consequences = vec![once(consequence)];
            if let Some(reference) = record.reference() {
                let count = tx.open_items_referencing(reference)?;
                if count > 0 {
                    consequences.push(Consequence {
                        code: ConsequenceCode::OpenItemsReferencing,
                        count,
                    });
                }
            }
            if checked {
                change(tx, ctx, record)?;
            }
            Ok(PlanBody {
                affected: vec![PlannedRecord {
                    kind: R::KIND,
                    id,
                    code: None,
                    revision: rev,
                }],
                consequences,
            })
        };
        let apply = |tx: &mut S::Tx<'_>, ctx: &Ctx| {
            let record = current::<R, _>(tx, id, rev)?;
            let changed = change(tx, ctx, record)?;
            saved(tx, changed)
        };
        self.0
            .sensitive(op, fields, execution, payload, plan, apply)
    }
}

/// What the four kinds of catalogue record have in common.
trait Record: Clone {
    type View;
    const KIND: RecordKind;

    fn load(tx: &mut impl PricingTx, id: RecordId) -> Result<Option<Self>>;
    fn insert(&self, tx: &mut impl PricingTx) -> Result<()>;
    fn update(&self, tx: &mut impl PricingTx) -> Result<()>;
    fn archived_at(&self) -> Option<UtcTimestamp>;
    /// The stored revision, which carries no dataset epoch.
    fn revision(&self) -> i64;
    fn set_state(&mut self, archived_at: Option<UtcTimestamp>, revision: i64);
    fn set_archived_at(&mut self, archived_at: Option<UtcTimestamp>) {
        self.set_state(archived_at, self.revision());
    }
    fn view(&self, epoch: u32) -> Result<Self::View>;
    fn keyset(&self) -> Keyset;
    /// How open items refer to this record, if they can.
    fn reference(&self) -> Option<PricingRef> {
        None
    }
    /// Refuses a record that may not be active again.
    fn check_activation(&self, _tx: &mut impl PricingTx) -> Result<()> {
        Ok(())
    }
}

macro_rules! stored_state {
    () => {
        fn archived_at(&self) -> Option<UtcTimestamp> {
            self.archived_at
        }

        fn revision(&self) -> i64 {
            self.revision
        }

        fn set_state(&mut self, archived_at: Option<UtcTimestamp>, revision: i64) {
            self.archived_at = archived_at;
            self.revision = revision;
        }
    };
}

impl Record for StoredServiceGroup {
    type View = ServiceGroupView;
    const KIND: RecordKind = RecordKind::ServiceGroup;
    stored_state!();

    fn load(tx: &mut impl PricingTx, id: RecordId) -> Result<Option<Self>> {
        tx.service_group(ServiceGroupId(id))
    }

    fn insert(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.insert_service_group(self)
    }

    fn update(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.update_service_group(self)
    }

    fn view(&self, epoch: u32) -> Result<ServiceGroupView> {
        Ok(ServiceGroupView {
            id: self.id,
            parent: self.parent,
            name: self.name.clone(),
            archived_at: self.archived_at,
            revision: revision::expose(epoch, self.revision)?,
        })
    }

    fn keyset(&self) -> Keyset {
        Keyset {
            key: self.name.clone(),
            id: self.id.0,
        }
    }
}

impl Record for StoredService {
    type View = ServiceView;
    const KIND: RecordKind = RecordKind::Service;
    stored_state!();

    fn load(tx: &mut impl PricingTx, id: RecordId) -> Result<Option<Self>> {
        tx.service(ServiceId(id))
    }

    fn insert(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.insert_service(self)
    }

    fn update(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.update_service(self)
    }

    fn view(&self, epoch: u32) -> Result<ServiceView> {
        Ok(ServiceView {
            id: self.id,
            group: self.group,
            name: self.name.clone(),
            service_type: self.service_type.clone(),
            source_language: self.source_language.clone(),
            target_language: self.target_language.clone(),
            archived_at: self.archived_at,
            revision: revision::expose(epoch, self.revision)?,
        })
    }

    fn keyset(&self) -> Keyset {
        Keyset {
            key: self.name.clone(),
            id: self.id.0,
        }
    }
}

impl Record for StoredUnit {
    type View = UnitView;
    const KIND: RecordKind = RecordKind::Unit;
    stored_state!();

    fn load(tx: &mut impl PricingTx, id: RecordId) -> Result<Option<Self>> {
        tx.unit(UnitId(id))
    }

    fn insert(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.insert_unit(self)
    }

    fn update(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.update_unit(self)
    }

    fn view(&self, epoch: u32) -> Result<UnitView> {
        let known = UnitKind::parse_code(&self.kind);
        Ok(UnitView {
            id: self.id,
            kind: Coded {
                value: known,
                code: self.kind.clone(),
                needs_review: known.is_none(),
            },
            name: self.name.clone(),
            archived_at: self.archived_at,
            revision: revision::expose(epoch, self.revision)?,
        })
    }

    fn keyset(&self) -> Keyset {
        Keyset {
            key: self.name.clone(),
            id: self.id.0,
        }
    }

    fn reference(&self) -> Option<PricingRef> {
        Some(PricingRef::Unit(self.id))
    }

    fn check_activation(&self, tx: &mut impl PricingTx) -> Result<()> {
        check_free_name(tx, self)
    }
}

impl Record for StoredUnitRatio {
    type View = UnitRatioView;
    const KIND: RecordKind = RecordKind::UnitRatio;
    stored_state!();

    fn load(tx: &mut impl PricingTx, id: RecordId) -> Result<Option<Self>> {
        tx.unit_ratio(UnitRatioId(id))
    }

    fn insert(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.insert_unit_ratio(self)
    }

    fn update(&self, tx: &mut impl PricingTx) -> Result<()> {
        tx.update_unit_ratio(self)
    }

    fn view(&self, epoch: u32) -> Result<UnitRatioView> {
        Ok(UnitRatioView {
            id: self.id,
            from: self.from,
            to: self.to,
            ratio: self.ratio.clone(),
            archived_at: self.archived_at,
            revision: revision::expose(epoch, self.revision)?,
        })
    }

    fn keyset(&self) -> Keyset {
        Keyset {
            key: self.created_at.to_rfc3339(),
            id: self.id.0,
        }
    }

    fn check_activation(&self, tx: &mut impl PricingTx) -> Result<()> {
        check_free_pair(tx, self)
    }
}

macro_rules! audited_views {
    ($($view:ty => $kind:ident),+ $(,)?) => {
        $(
            impl Audited for $view {
                fn subject(&self) -> AuditSubject {
                    AuditSubject {
                        kind: RecordKind::$kind.code(),
                        id: self.id.0,
                    }
                }

                fn result_ids(&self) -> Vec<RecordId> {
                    vec![self.id.0]
                }
            }
        )+
    };
}

audited_views!(
    ServiceGroupView => ServiceGroup,
    ServiceView => Service,
    UnitView => Unit,
    UnitRatioView => UnitRatio,
);

fn existing<R: Record>(tx: &mut impl PricingTx, id: RecordId) -> Result<R> {
    R::load(tx, id)?.ok_or(BackendError::NotFound)
}

/// The record `id`, if the caller last read its present revision.
fn current<R: Record, T: PricingTx + BusinessTx>(
    tx: &mut T,
    id: RecordId,
    expected: i64,
) -> Result<R> {
    let record: R = existing(tx, id)?;
    if revision::expose(tx.epoch()?, record.revision())? != expected {
        return Err(BackendError::Conflict);
    }
    Ok(record)
}

/// Writes a changed record under its next revision.
fn saved<R: Record, T: PricingTx + BusinessTx>(tx: &mut T, mut record: R) -> Result<R::View> {
    let next = checked_increment(record.revision()).ok_or(BackendError::InvalidValue)?;
    record.set_state(record.archived_at(), next);
    // Encoded before the write: an unencodable revision is never stored.
    let view = record.view(tx.epoch()?)?;
    record.update(tx)?;
    Ok(view)
}

/// The first result of a keyed create, as it is now.
fn replayed<R: Record, T: PricingTx + BusinessTx>(tx: &mut T, ids: &[RecordId]) -> Result<R::View> {
    let id = *ids.first().ok_or(BackendError::DatasetDamaged)?;
    let record: R = existing(tx, id)?;
    record.view(tx.epoch()?)
}

/// Archives the record at `archived_at`, or unarchives it if that is `None`.
fn with_archive_state<R: Record>(
    tx: &mut impl PricingTx,
    mut record: R,
    archived_at: Option<UtcTimestamp>,
) -> Result<R> {
    if record.archived_at().is_some() == archived_at.is_some() {
        return Err(rule(RuleViolation::InvalidTransition));
    }
    record.set_archived_at(archived_at);
    if archived_at.is_none() {
        record.check_activation(tx)?;
    }
    Ok(record)
}

/// Refuses an archived record as a new reference.
fn usable(record: &impl Record) -> Result<()> {
    match record.archived_at() {
        Some(_) => Err(rule(RuleViolation::ArchivedReference)),
        None => Ok(()),
    }
}

fn edited_group(
    tx: &mut impl PricingTx,
    mut group: StoredServiceGroup,
    patch: &ServiceGroupPatch,
) -> Result<StoredServiceGroup> {
    let parent = match patch.parent {
        Patch::Keep => group.parent,
        Patch::Clear => None,
        Patch::Set(parent) => Some(parent),
    };
    if let Some(parent) = parent.filter(|_| parent != group.parent) {
        check_parent(tx, group.id, parent)?;
    }
    group.parent = parent;
    if let Some(name) = &patch.name {
        required_text(FieldId::ServiceGroupName, name, MAX_NAME_CHARS)?;
        group.name.clone_from(name);
    }
    Ok(group)
}

fn check_parent(
    tx: &mut impl PricingTx,
    child: ServiceGroupId,
    parent: ServiceGroupId,
) -> Result<()> {
    let found: StoredServiceGroup = existing(tx, parent.0)?;
    let own_descendant = parent == child
        || tx
            .group_ancestors(parent)?
            .iter()
            .any(|ancestor| ancestor.id == child);
    if own_descendant {
        return Err(rule(RuleViolation::HierarchyCycle));
    }
    usable(&found)
}

fn edited_service(
    tx: &mut impl PricingTx,
    mut service: StoredService,
    patch: &ServicePatch,
) -> Result<StoredService> {
    let moved_to = match patch.group.filter(|group| *group != service.group) {
        Some(group) => Some(existing::<StoredServiceGroup>(tx, group.0)?),
        None => None,
    };
    if let Some(name) = &patch.name {
        service.name.clone_from(name);
    }
    if let Some(service_type) = &patch.service_type {
        service.service_type.clone_from(service_type);
    }
    apply_patch(&mut service.source_language, &patch.source_language);
    apply_patch(&mut service.target_language, &patch.target_language);
    check_service(&service)?;
    if let Some(group) = moved_to {
        usable(&group)?;
        service.group = group.id;
    }
    Ok(service)
}

fn apply_patch(value: &mut Option<String>, patch: &Patch<String>) {
    match patch {
        Patch::Keep => {}
        Patch::Clear => *value = None,
        Patch::Set(new) => *value = Some(new.clone()),
    }
}

fn check_service(service: &StoredService) -> Result<()> {
    required_text(FieldId::ServiceName, &service.name, MAX_NAME_CHARS)?;
    required_text(
        FieldId::ServiceServiceType,
        &service.service_type,
        MAX_SERVICE_TYPE_CHARS,
    )?;
    check_language(
        FieldId::ServiceSourceLanguage,
        service.source_language.as_deref(),
    )?;
    check_language(
        FieldId::ServiceTargetLanguage,
        service.target_language.as_deref(),
    )
}

fn edited_unit(
    tx: &mut impl PricingTx,
    mut unit: StoredUnit,
    patch: &UnitPatch,
) -> Result<StoredUnit> {
    if let Some(kind) = patch.kind {
        kind.code().clone_into(&mut unit.kind);
    }
    if let Some(name) = &patch.name {
        unit.name.clone_from(name);
    }
    check_unit(tx, &unit)?;
    Ok(unit)
}

fn check_unit(tx: &mut impl PricingTx, unit: &StoredUnit) -> Result<()> {
    required_text(FieldId::UnitName, &unit.name, MAX_NAME_CHARS)?;
    if unit.archived_at.is_none() {
        check_free_name(tx, unit)?;
    }
    Ok(())
}

/// At most one active unit has a name.
fn check_free_name(tx: &mut impl PricingTx, unit: &StoredUnit) -> Result<()> {
    // Units are listed by name, then id: the first one after the lowest id of
    // this name is the active unit that has it, if any does.
    let lowest = Keyset {
        key: unit.name.clone(),
        id: RecordId::from_bytes([0; 16]),
    };
    let found = tx.list_units(&CatalogQuery::default(), Some(&lowest), 1)?;
    match found.first() {
        Some(other) if other.name == unit.name && other.id != unit.id => {
            Err(rule(RuleViolation::DuplicateName))
        }
        _ => Ok(()),
    }
}

fn edited_ratio(
    tx: &mut impl PricingTx,
    mut ratio: StoredUnitRatio,
    patch: &UnitRatioPatch,
) -> Result<StoredUnitRatio> {
    let from = changed_unit(tx, patch.from, ratio.from)?;
    let to = changed_unit(tx, patch.to, ratio.to)?;
    if let Some(value) = &patch.ratio {
        ratio.ratio = canonical_ratio(value)?;
    }
    ratio.from = patch.from.unwrap_or(ratio.from);
    ratio.to = patch.to.unwrap_or(ratio.to);
    check_pair(&ratio)?;
    for unit in [from, to].iter().flatten() {
        usable(unit)?;
    }
    if ratio.archived_at.is_none() {
        check_free_pair(tx, &ratio)?;
    }
    Ok(ratio)
}

/// The unit a patch newly points to, which must exist.
fn changed_unit(
    tx: &mut impl PricingTx,
    patched: Option<UnitId>,
    present: UnitId,
) -> Result<Option<StoredUnit>> {
    patched
        .filter(|unit| *unit != present)
        .map(|unit| existing(tx, unit.0))
        .transpose()
}

fn check_pair(ratio: &StoredUnitRatio) -> Result<()> {
    if ratio.from == ratio.to {
        return Err(invalid(FieldId::RatioTo, FieldReason::Duplicate));
    }
    Ok(())
}

/// At most one active ratio converts a unit into another.
fn check_free_pair(tx: &mut impl PricingTx, ratio: &StoredUnitRatio) -> Result<()> {
    match tx.active_ratio(ratio.from, ratio.to)? {
        Some(other) if other.id != ratio.id => Err(rule(RuleViolation::DuplicateActiveRatio)),
        _ => Ok(()),
    }
}

/// The canonical form of a ratio above zero with at most 10 fractional digits.
fn canonical_ratio(text: &str) -> Result<String> {
    let refuse = |reason| invalid(FieldId::RatioRatio, reason);
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let (integer, fraction) = match unsigned.split_once('.') {
        Some((_, "")) => return Err(refuse(FieldReason::Malformed)),
        Some(parts) => parts,
        None => (unsigned, ""),
    };
    let digits = |part: &str| part.bytes().all(|byte| byte.is_ascii_digit());
    if integer.is_empty() || !digits(integer) || !digits(fraction) {
        return Err(refuse(FieldReason::Malformed));
    }
    let integer = integer.trim_start_matches('0');
    let fraction = fraction.trim_end_matches('0');
    let zero = integer.is_empty() && fraction.is_empty();
    if zero || text.starts_with('-') {
        return Err(refuse(FieldReason::OutOfRange));
    }
    if fraction.len() > MAX_RATIO_SCALE {
        return Err(refuse(FieldReason::ExcessScale));
    }
    let integer = if integer.is_empty() { "0" } else { integer };
    let point = if fraction.is_empty() { "" } else { "." };
    ExactDecimal::parse(&format!("{integer}{point}{fraction}"))
        .map(|value| value.to_canonical_string())
        .map_err(|_| refuse(FieldReason::OutOfRange))
}

fn required_text(field: FieldId, text: &str, max_chars: usize) -> Result<()> {
    if text.trim().is_empty() {
        return Err(invalid(field, FieldReason::Required));
    }
    if text.chars().count() > max_chars {
        return Err(invalid(field, FieldReason::TooLong));
    }
    Ok(())
}

/// The shape of a BCP 47 tag: a language subtag of letters, then subtags of
/// letters and digits, each of 1 to 8 characters.
fn check_language(field: FieldId, tag: Option<&str>) -> Result<()> {
    let Some(tag) = tag else { return Ok(()) };
    if tag.chars().count() > MAX_LANGUAGE_CHARS {
        return Err(invalid(field, FieldReason::TooLong));
    }
    let sized = |part: &str| (1..=8).contains(&part.len());
    let mut parts = tag.split('-');
    let language = parts
        .next()
        .is_some_and(|part| sized(part) && part.bytes().all(|byte| byte.is_ascii_alphabetic()));
    let rest =
        parts.all(|part| sized(part) && part.bytes().all(|byte| byte.is_ascii_alphanumeric()));
    if language && rest {
        Ok(())
    } else {
        Err(invalid(field, FieldReason::Malformed))
    }
}

fn once(code: ConsequenceCode) -> Consequence {
    Consequence { code, count: 1 }
}

fn rule(violation: RuleViolation) -> BackendError {
    BackendError::Rule(violation)
}

fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
    BackendError::Validation(FieldError { field, reason })
}
