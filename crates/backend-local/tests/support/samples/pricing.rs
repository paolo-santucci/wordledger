//! The catalogue, units, ratios, prices and the workflow settings.

use super::*;

/// Service groups and services.
pub(super) fn catalogue(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::ServiceGroupList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_service_groups(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| {
                    b.list_service_groups(&CatalogQuery::default(), &page)
                        .map(drop)
                }),
                error,
            )
        }
        Op::ServiceGroupCreate => {
            let request = NewServiceGroup {
                parent: None,
                name: world.name(),
            };
            let empty = NewServiceGroup {
                parent: None,
                name: String::new(),
            };
            both(
                external(move |b| {
                    b.create_service_group(&request, key("group").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_service_group(&empty, None).map(drop)),
                missing(FieldId::ServiceGroupName),
            )
        }
        Op::ServiceGroupUpdate => {
            let view = world.group();
            let name = world.name();
            let update = |revision| {
                let patch = ServiceGroupPatch {
                    name: Some(name.clone()),
                    ..ServiceGroupPatch::default()
                };
                external(move |b| b.update_service_group(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceGroupArchive => {
            let view = world.group();
            let archive =
                |revision| external(move |b| b.archive_service_group(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceGroupUnarchive => {
            let view = world.group();
            let archived = world
                .gui
                .archive_service_group(view.id, view.revision)
                .unwrap();
            let unarchive = |revision| {
                external(move |b| b.unarchive_service_group(view.id, revision).map(drop))
            };
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_services(&ServiceQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_services(&ServiceQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::ServiceGet => {
            let id = world.service().id;
            both(
                external(move |b| b.service(id).map(drop)),
                external(|b| b.service(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::ServiceCreate => {
            let group = world.group().id;
            let request = world.new_service(group);
            let empty = NewService {
                name: String::new(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    b.create_service(&request, key("service").as_ref())
                        .map(drop)
                }),
                external(move |b| b.create_service(&empty, None).map(drop)),
                missing(FieldId::ServiceName),
            )
        }
        Op::ServiceUpdate => {
            let view = world.service();
            let name = world.name();
            let update = |revision| {
                let patch = ServicePatch {
                    name: Some(name.clone()),
                    ..ServicePatch::default()
                };
                external(move |b| b.update_service(view.id, revision, &patch).map(drop))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceArchive => {
            let view = world.service();
            let archive =
                |revision| external(move |b| b.archive_service(view.id, revision).map(drop));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::ServiceUnarchive => {
            let view = world.service();
            let archived = world.gui.archive_service(view.id, view.revision).unwrap();
            let unarchive =
                |revision| external(move |b| b.unarchive_service(view.id, revision).map(drop));
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a catalogue operation"),
    }
}

/// Units and conversion ratios.
pub(super) fn units(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::UnitList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_units(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_units(&CatalogQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::UnitCreate => {
            let request = world.new_unit();
            let empty = NewUnit {
                name: String::new(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("unit");
                    confirmed(|ex| b.create_unit(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_unit(&empty, None, ex))),
                missing(FieldId::UnitName),
            )
        }
        Op::UnitUpdate => {
            let view = world.unit();
            let name = world.name();
            let update = |revision| {
                let patch = UnitPatch {
                    name: Some(name.clone()),
                    ..UnitPatch::default()
                };
                external(move |b| confirmed(|ex| b.update_unit(view.id, revision, &patch, ex)))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::UnitArchive => {
            let view = world.unit();
            let archive =
                |revision| external(move |b| confirmed(|ex| b.archive_unit(view.id, revision, ex)));
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::UnitUnarchive => {
            let view = world.unit();
            let archived = applied(world.gui.archive_unit(view.id, view.revision, by_owner()));
            let unarchive = |revision| {
                external(move |b| confirmed(|ex| b.unarchive_unit(view.id, revision, ex)))
            };
            both(
                unarchive(archived.revision),
                unarchive(archived.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::RatioList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_ratios(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_ratios(&CatalogQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::RatioCreate => {
            let request = world.new_ratio();
            let zero = NewUnitRatio {
                ratio: "0".into(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("ratio");
                    confirmed(|ex| b.create_ratio(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_ratio(&zero, None, ex))),
                BackendError::Validation(FieldError {
                    field: FieldId::RatioRatio,
                    reason: FieldReason::OutOfRange,
                }),
            )
        }
        Op::RatioUpdate => {
            let view = world.ratio();
            let update = |revision| {
                let patch = UnitRatioPatch {
                    ratio: Some("3".into()),
                    ..UnitRatioPatch::default()
                };
                external(move |b| confirmed(|ex| b.update_ratio(view.id, revision, &patch, ex)))
            };
            both(
                update(view.revision),
                update(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::RatioArchive => {
            let view = world.ratio();
            let archive = |revision| {
                external(move |b| confirmed(|ex| b.archive_ratio(view.id, revision, ex)))
            };
            both(
                archive(view.revision),
                archive(view.revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a unit operation"),
    }
}

pub(super) fn prices(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::PriceList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_prices(&PriceQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| b.list_prices(&PriceQuery::default(), &page).map(drop)),
                error,
            )
        }
        Op::PriceGet => {
            let id = world.price().id;
            both(
                external(move |b| b.price(id).map(drop)),
                external(|b| b.price(unknown()).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::PriceResolve => {
            let price = world.price();
            let found = PriceKey {
                client: None,
                service: price.service,
                unit: price.unit,
                currency: price.currency.clone(),
            };
            let nowhere = PriceKey {
                currency: "XXX".into(),
                ..found.clone()
            };
            both(
                external(move |b| b.resolve_price(&found).map(drop)),
                external(move |b| b.resolve_price(&nowhere).map(drop)),
                BackendError::UnknownCurrency,
            )
        }
        Op::PricePreviewItem => {
            let preview = ItemPreview {
                client: world.client().id,
                currency: "EUR".into(),
                service: None,
                pricing: flat(),
            };
            let nobody = ItemPreview {
                client: unknown(),
                ..preview.clone()
            };
            both(
                external(move |b| b.preview_item(&preview).map(drop)),
                external(move |b| b.preview_item(&nobody).map(drop)),
                BackendError::NotFound,
            )
        }
        Op::PriceCreate => {
            let request = world.new_price("0.1");
            let negative = NewPrice {
                unit_price: "-1".into(),
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("price");
                    confirmed(|ex| b.create_price(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.create_price(&negative, None, ex))),
                BackendError::Validation(FieldError {
                    field: FieldId::PriceUnitPrice,
                    reason: FieldReason::OutOfRange,
                }),
            )
        }
        Op::PriceUpdate => {
            let view = world.price();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = PricePatch {
                    unit_price: Some("0.2".into()),
                };
                external(move |b| confirmed(|ex| b.update_price(id, revision, &patch, ex)))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceArchive => {
            let view = world.price();
            let (id, seen) = (view.id, view.revision);
            let archive =
                |revision| external(move |b| confirmed(|ex| b.archive_price(id, revision, ex)));
            both(
                archive(seen),
                archive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceUnarchive => {
            let view = world.price();
            let archived = applied(world.gui.archive_price(view.id, view.revision, by_owner()));
            let (id, seen) = (archived.id, archived.revision);
            let unarchive =
                |revision| external(move |b| confirmed(|ex| b.unarchive_price(id, revision, ex)));
            both(
                unarchive(seen),
                unarchive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::PriceCopyToClient => {
            let request = CopyPrices {
                client: world.client().id,
                sources: vec![world.price().id],
            };
            let nothing = CopyPrices {
                sources: vec![unknown()],
                ..request.clone()
            };
            both(
                external(move |b| {
                    let key = key("copy");
                    confirmed(|ex| b.copy_prices_to_client(&request, key.as_ref(), ex))
                }),
                external(move |b| confirmed(|ex| b.copy_prices_to_client(&nothing, None, ex))),
                BackendError::NotFound,
            )
        }
        _ => unreachable!("{op:?} is not a price operation"),
    }
}

/// The workflow mode and the special statuses.
pub(super) fn settings(op: OperationId, world: &World) -> Sample {
    use OperationId as Op;
    match op {
        Op::WorkflowGet => Sample {
            success: external(|b| b.workflow().map(drop)),
            refusal: Refusal::AccessOnly,
        },
        Op::WorkflowSet => {
            // Mixed stays, so projects and independent jobs remain possible.
            let revision = world.gui.workflow().unwrap().revision;
            let set = |revision| {
                owner(move |gui| {
                    gui.set_workflow_mode(WorkflowMode::Mixed, revision)
                        .map(drop)
                })
            };
            both(
                set(revision),
                set(revision + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::SpecialStatusList => {
            let (page, error) = page_of_none();
            both(
                external(|b| {
                    b.list_special_statuses(&CatalogQuery::default(), &PageRequest::default())
                        .map(drop)
                }),
                external(move |b| {
                    b.list_special_statuses(&CatalogQuery::default(), &page)
                        .map(drop)
                }),
                error,
            )
        }
        Op::SpecialStatusDefine => {
            let request = world.new_status();
            let empty = NewSpecialStatus {
                name: String::new(),
                ..request.clone()
            };
            both(
                owner(move |gui| gui.define_special_status(&request).map(drop)),
                owner(move |gui| gui.define_special_status(&empty).map(drop)),
                missing(FieldId::SpecialStatusName),
            )
        }
        Op::SpecialStatusUpdate => {
            let view = world.special_status();
            let (id, seen) = (view.id, view.revision);
            let update = |revision| {
                let patch = SpecialStatusPatch {
                    colour: Some(StatusColour::Blue),
                    ..SpecialStatusPatch::default()
                };
                owner(move |gui| gui.update_special_status(id, revision, &patch).map(drop))
            };
            both(
                update(seen),
                update(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        Op::SpecialStatusArchive => {
            let view = world.special_status();
            let (id, seen) = (view.id, view.revision);
            let archive =
                |revision| owner(move |gui| gui.archive_special_status(id, revision).map(drop));
            both(
                archive(seen),
                archive(seen + NEVER_READ),
                BackendError::Conflict,
            )
        }
        _ => unreachable!("{op:?} is not a settings operation"),
    }
}
