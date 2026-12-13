//! Service groups, services, units and conversion ratios.

use wl_application::catalog::Catalog;
use wl_backend_api::{
    CatalogQuery, Execution, IdempotencyKey, NewService, NewServiceGroup, NewUnit, NewUnitRatio,
    OperationId, Outcome, Page, PageRequest, Result, ServiceGroupId, ServiceGroupPatch,
    ServiceGroupView, ServiceId, ServicePatch, ServiceQuery, ServiceView, UnitId, UnitPatch,
    UnitRatioId, UnitRatioPatch, UnitRatioView, UnitView,
};

use super::runner;
use crate::LocalBackend;

pub(crate) fn list_service_groups(
    backend: &LocalBackend,
    q: &CatalogQuery,
    p: &PageRequest,
) -> Result<Page<ServiceGroupView>> {
    Catalog(&runner(backend, OperationId::ServiceGroupList)?).list_service_groups(q, p)
}

pub(crate) fn create_service_group(
    backend: &LocalBackend,
    r: &NewServiceGroup,
    key: Option<&IdempotencyKey>,
) -> Result<ServiceGroupView> {
    Catalog(&runner(backend, OperationId::ServiceGroupCreate)?).create_service_group(r, key)
}

pub(crate) fn update_service_group(
    backend: &LocalBackend,
    id: ServiceGroupId,
    rev: i64,
    p: &ServiceGroupPatch,
) -> Result<ServiceGroupView> {
    Catalog(&runner(backend, OperationId::ServiceGroupUpdate)?).update_service_group(id, rev, p)
}

pub(crate) fn archive_service_group(
    backend: &LocalBackend,
    id: ServiceGroupId,
    rev: i64,
) -> Result<ServiceGroupView> {
    Catalog(&runner(backend, OperationId::ServiceGroupArchive)?).archive_service_group(id, rev)
}

pub(crate) fn unarchive_service_group(
    backend: &LocalBackend,
    id: ServiceGroupId,
    rev: i64,
) -> Result<ServiceGroupView> {
    Catalog(&runner(backend, OperationId::ServiceGroupUnarchive)?).unarchive_service_group(id, rev)
}

pub(crate) fn list_services(
    backend: &LocalBackend,
    q: &ServiceQuery,
    p: &PageRequest,
) -> Result<Page<ServiceView>> {
    Catalog(&runner(backend, OperationId::ServiceList)?).list_services(q, p)
}

pub(crate) fn service(backend: &LocalBackend, id: ServiceId) -> Result<ServiceView> {
    Catalog(&runner(backend, OperationId::ServiceGet)?).service(id)
}

pub(crate) fn create_service(
    backend: &LocalBackend,
    r: &NewService,
    key: Option<&IdempotencyKey>,
) -> Result<ServiceView> {
    Catalog(&runner(backend, OperationId::ServiceCreate)?).create_service(r, key)
}

pub(crate) fn update_service(
    backend: &LocalBackend,
    id: ServiceId,
    rev: i64,
    p: &ServicePatch,
) -> Result<ServiceView> {
    Catalog(&runner(backend, OperationId::ServiceUpdate)?).update_service(id, rev, p)
}

pub(crate) fn archive_service(
    backend: &LocalBackend,
    id: ServiceId,
    rev: i64,
) -> Result<ServiceView> {
    Catalog(&runner(backend, OperationId::ServiceArchive)?).archive_service(id, rev)
}

pub(crate) fn unarchive_service(
    backend: &LocalBackend,
    id: ServiceId,
    rev: i64,
) -> Result<ServiceView> {
    Catalog(&runner(backend, OperationId::ServiceUnarchive)?).unarchive_service(id, rev)
}

pub(crate) fn list_units(
    backend: &LocalBackend,
    q: &CatalogQuery,
    p: &PageRequest,
) -> Result<Page<UnitView>> {
    Catalog(&runner(backend, OperationId::UnitList)?).list_units(q, p)
}

pub(crate) fn create_unit(
    backend: &LocalBackend,
    r: &NewUnit,
    key: Option<&IdempotencyKey>,
    ex: Execution,
) -> Result<Outcome<UnitView>> {
    Catalog(&runner(backend, OperationId::UnitCreate)?).create_unit(r, key, ex)
}

pub(crate) fn update_unit(
    backend: &LocalBackend,
    id: UnitId,
    rev: i64,
    p: &UnitPatch,
    ex: Execution,
) -> Result<Outcome<UnitView>> {
    Catalog(&runner(backend, OperationId::UnitUpdate)?).update_unit(id, rev, p, ex)
}

pub(crate) fn archive_unit(
    backend: &LocalBackend,
    id: UnitId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<UnitView>> {
    Catalog(&runner(backend, OperationId::UnitArchive)?).archive_unit(id, rev, ex)
}

pub(crate) fn unarchive_unit(
    backend: &LocalBackend,
    id: UnitId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<UnitView>> {
    Catalog(&runner(backend, OperationId::UnitUnarchive)?).unarchive_unit(id, rev, ex)
}

pub(crate) fn list_ratios(
    backend: &LocalBackend,
    q: &CatalogQuery,
    p: &PageRequest,
) -> Result<Page<UnitRatioView>> {
    Catalog(&runner(backend, OperationId::RatioList)?).list_ratios(q, p)
}

pub(crate) fn create_ratio(
    backend: &LocalBackend,
    r: &NewUnitRatio,
    key: Option<&IdempotencyKey>,
    ex: Execution,
) -> Result<Outcome<UnitRatioView>> {
    Catalog(&runner(backend, OperationId::RatioCreate)?).create_ratio(r, key, ex)
}

pub(crate) fn update_ratio(
    backend: &LocalBackend,
    id: UnitRatioId,
    rev: i64,
    p: &UnitRatioPatch,
    ex: Execution,
) -> Result<Outcome<UnitRatioView>> {
    Catalog(&runner(backend, OperationId::RatioUpdate)?).update_ratio(id, rev, p, ex)
}

pub(crate) fn archive_ratio(
    backend: &LocalBackend,
    id: UnitRatioId,
    rev: i64,
    ex: Execution,
) -> Result<Outcome<UnitRatioView>> {
    Catalog(&runner(backend, OperationId::RatioArchive)?).archive_ratio(id, rev, ex)
}

#[cfg(test)]
mod tests {
    use std::{collections::BTreeMap, fmt::Debug, fs};

    use wl_application::{DatasetFiles, ProfileCatalog};
    use wl_backend_api::{
        ArchivedFilter, BackendError, CatalogQuery, Consequence, ConsequenceCode, Execution,
        FieldError, FieldId, FieldReason, IdempotencyKey, NewService, NewServiceGroup, NewUnit,
        NewUnitRatio, Outcome, PageRequest, Patch, Plan, PlanToken, PricingBackend, RecordId,
        RequestProblem, Result, RuleViolation, ServiceGroupId, ServiceGroupPatch, ServiceGroupView,
        ServiceId, ServicePatch, ServiceQuery, ServiceView, UnitId, UnitKind, UnitPatch,
        UnitRatioId, UnitRatioPatch, UnitRatioView, UnitView, UserConfirmed,
    };
    use wl_persistence::{SqliteDatasetFiles, SqliteProfileCatalog};

    use super::super::test_support::Profile;

    /// Every table of the dataset, as exported text.
    fn dump(profile: &Profile) -> BTreeMap<String, String> {
        let active = SqliteProfileCatalog::new(&profile.gui.0.root)
            .active()
            .unwrap()
            .unwrap();
        let out = tempfile::tempdir().unwrap();
        let snapshot = out.path().join("snapshot.sqlite");
        SqliteDatasetFiles
            .snapshot(&active.location, &snapshot)
            .unwrap();
        SqliteDatasetFiles
            .export(&snapshot, out.path(), wl_persistence::SUPPORTED_SCHEMA)
            .unwrap();
        fs::read_dir(out.path().join("export/csv"))
            .unwrap()
            .map(|entry| {
                let entry = entry.unwrap();
                let name = entry.file_name().into_string().unwrap();
                (name, fs::read_to_string(entry.path()).unwrap())
            })
            .collect()
    }

    fn audit_rows(profile: &Profile) -> Vec<String> {
        let tables = dump(profile);
        tables["audit_event.csv"]
            .lines()
            .skip(1)
            .map(str::to_owned)
            .collect()
    }

    /// Runs a mutation and checks that it added one audit row, for `action`.
    fn audited<T>(profile: &Profile, action: &str, mutation: impl FnOnce() -> Result<T>) -> T {
        let before = audit_rows(profile).len();
        let done = mutation().unwrap();
        let rows = audit_rows(profile);
        assert_eq!(rows.len(), before + 1, "{action}");
        assert!(
            rows[before].contains(&format!(",{action},")),
            "{}",
            rows[before]
        );
        done
    }

    /// Runs a request that must fail with `expected` and change nothing.
    fn refused<T: Debug>(
        profile: &Profile,
        expected: BackendError,
        request: impl FnOnce() -> Result<T>,
    ) {
        let before = dump(profile);
        assert_eq!(request().unwrap_err(), expected);
        assert_eq!(dump(profile), before);
    }

    /// Runs a read and checks that it wrote nothing.
    fn unwritten<T>(profile: &Profile, read: impl FnOnce() -> Result<T>) -> T {
        let before = dump(profile);
        let found = read().unwrap();
        assert_eq!(dump(profile), before);
        found
    }

    fn owner() -> Execution {
        Execution::Owner(UserConfirmed::by_owner())
    }

    fn applied<T: Debug>(outcome: Result<Outcome<T>>) -> Result<T> {
        outcome.map(|outcome| match outcome {
            Outcome::Applied(done) => done,
            Outcome::Planned(plan) => panic!("only planned: {plan:?}"),
        })
    }

    fn planned<T: Debug>(outcome: Result<Outcome<T>>) -> Plan {
        match outcome.unwrap() {
            Outcome::Planned(plan) => plan,
            Outcome::Applied(done) => panic!("applied: {done:?}"),
        }
    }

    fn rule(violation: RuleViolation) -> BackendError {
        BackendError::Rule(violation)
    }

    fn invalid(field: FieldId, reason: FieldReason) -> BackendError {
        BackendError::Validation(FieldError { field, reason })
    }

    fn absent() -> RecordId {
        RecordId::from_bytes([7; 16])
    }

    fn new_group(name: &str, parent: Option<ServiceGroupId>) -> NewServiceGroup {
        NewServiceGroup {
            parent,
            name: name.into(),
        }
    }

    fn new_service(group: ServiceGroupId, name: &str) -> NewService {
        NewService {
            group,
            name: name.into(),
            service_type: "translation".into(),
            source_language: Some("it".into()),
            target_language: Some("en-GB".into()),
        }
    }

    fn new_unit(name: &str) -> NewUnit {
        NewUnit {
            kind: UnitKind::Words,
            name: name.into(),
        }
    }

    fn new_ratio(from: UnitId, to: UnitId, ratio: &str) -> NewUnitRatio {
        NewUnitRatio {
            from,
            to,
            ratio: ratio.into(),
        }
    }

    fn group(profile: &Profile, name: &str, parent: Option<ServiceGroupId>) -> ServiceGroupView {
        let request = new_group(name, parent);
        profile.gui.create_service_group(&request, None).unwrap()
    }

    fn service(profile: &Profile, group: ServiceGroupId, name: &str) -> ServiceView {
        let request = new_service(group, name);
        profile.gui.create_service(&request, None).unwrap()
    }

    fn unit(profile: &Profile, name: &str) -> UnitView {
        applied(profile.gui.create_unit(&new_unit(name), None, owner())).unwrap()
    }

    fn ratio(profile: &Profile, from: UnitId, to: UnitId, value: &str) -> UnitRatioView {
        let request = new_ratio(from, to, value);
        applied(profile.gui.create_ratio(&request, None, owner())).unwrap()
    }

    #[test]
    fn service_group_operations_write_one_audit_row_each() {
        let profile = Profile::new();
        let gui = &profile.gui;

        let root = audited(&profile, "service_group.create", || {
            gui.create_service_group(&new_group("Root", None), None)
        });
        let child = group(&profile, "Child", Some(root.id));
        let patch = ServiceGroupPatch {
            parent: Patch::Clear,
            name: Some("Alone".into()),
        };
        let moved = audited(&profile, "service_group.update", || {
            gui.update_service_group(child.id, child.revision, &patch)
        });
        assert_eq!((moved.parent, moved.name.as_str()), (None, "Alone"));
        assert!(moved.revision > child.revision);
        let gone = audited(&profile, "service_group.archive", || {
            gui.archive_service_group(moved.id, moved.revision)
        });
        assert!(gone.archived_at.is_some());
        let active = unwritten(&profile, || {
            gui.list_service_groups(&CatalogQuery::default(), &PageRequest::default())
        });
        assert_eq!(active.rows, [root]);
        let back = audited(&profile, "service_group.unarchive", || {
            gui.unarchive_service_group(gone.id, gone.revision)
        });
        assert_eq!(back.archived_at, None);
    }

    #[test]
    fn service_group_cycles_and_bad_references_are_refused() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let root = group(&profile, "Root", None);
        let child = group(&profile, "Child", Some(root.id));
        let leaf = group(&profile, "Leaf", Some(child.id));
        let under = |parent| ServiceGroupPatch {
            parent: Patch::Set(parent),
            name: None,
        };

        for parent in [root.id, child.id, leaf.id] {
            refused(&profile, rule(RuleViolation::HierarchyCycle), || {
                gui.update_service_group(root.id, root.revision, &under(parent))
            });
        }
        let missing = ServiceGroupId(absent());
        refused(&profile, BackendError::NotFound, || {
            gui.create_service_group(&new_group("x", Some(missing)), None)
        });
        refused(
            &profile,
            invalid(FieldId::ServiceGroupName, FieldReason::Required),
            || gui.create_service_group(&new_group("  ", None), None),
        );
        let long = "n".repeat(513);
        refused(
            &profile,
            invalid(FieldId::ServiceGroupName, FieldReason::TooLong),
            || gui.create_service_group(&new_group(&long, None), None),
        );
        let gone = gui.archive_service_group(leaf.id, leaf.revision).unwrap();
        refused(&profile, rule(RuleViolation::ArchivedReference), || {
            gui.create_service_group(&new_group("x", Some(gone.id)), None)
        });
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            gui.archive_service_group(gone.id, gone.revision)
        });
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            gui.unarchive_service_group(root.id, root.revision)
        });
    }

    #[test]
    fn service_operations_write_one_audit_row_each() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let home = group(&profile, "Home", None);

        let made = audited(&profile, "service.create", || {
            gui.create_service(&new_service(home.id, "Legal"), None)
        });
        assert_eq!(made.target_language.as_deref(), Some("en-GB"));
        assert_eq!(unwritten(&profile, || gui.service(made.id)), made);
        let patch = ServicePatch {
            name: Some("Medical".into()),
            source_language: Patch::Clear,
            ..ServicePatch::default()
        };
        let edited = audited(&profile, "service.update", || {
            gui.update_service(made.id, made.revision, &patch)
        });
        assert_eq!(
            (edited.name.as_str(), edited.source_language.as_deref()),
            ("Medical", None)
        );
        assert_eq!(edited.target_language, made.target_language);
        let gone = audited(&profile, "service.archive", || {
            gui.archive_service(edited.id, edited.revision)
        });
        let archived = ServiceQuery {
            archived: ArchivedFilter::Archived,
            ..ServiceQuery::default()
        };
        let listed = unwritten(&profile, || {
            gui.list_services(&archived, &PageRequest::default())
        });
        assert_eq!(listed.rows, std::slice::from_ref(&gone));
        let back = audited(&profile, "service.unarchive", || {
            gui.unarchive_service(gone.id, gone.revision)
        });
        assert_eq!(back.archived_at, None);
    }

    #[test]
    fn invalid_service_requests_are_refused() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let home = group(&profile, "Home", None);
        let other = group(&profile, "Other", None);
        let made = service(&profile, home.id, "Legal");

        let missing = ServiceId(absent());
        refused(&profile, BackendError::NotFound, || gui.service(missing));
        let nowhere = new_service(ServiceGroupId(absent()), "x");
        refused(&profile, BackendError::NotFound, || {
            gui.create_service(&nowhere, None)
        });
        let cases = [
            (
                NewService {
                    name: String::new(),
                    ..new_service(home.id, "x")
                },
                invalid(FieldId::ServiceName, FieldReason::Required),
            ),
            (
                NewService {
                    service_type: "t".repeat(65),
                    ..new_service(home.id, "x")
                },
                invalid(FieldId::ServiceServiceType, FieldReason::TooLong),
            ),
            (
                NewService {
                    source_language: Some("not a tag".into()),
                    ..new_service(home.id, "x")
                },
                invalid(FieldId::ServiceSourceLanguage, FieldReason::Malformed),
            ),
            (
                NewService {
                    target_language: Some("abcdefgh-".repeat(4)),
                    ..new_service(home.id, "x")
                },
                invalid(FieldId::ServiceTargetLanguage, FieldReason::TooLong),
            ),
        ];
        for (request, expected) in cases {
            refused(&profile, expected, || gui.create_service(&request, None));
        }
        gui.archive_service_group(other.id, other.revision).unwrap();
        let into_archived = ServicePatch {
            group: Some(other.id),
            ..ServicePatch::default()
        };
        refused(&profile, rule(RuleViolation::ArchivedReference), || {
            gui.update_service(made.id, made.revision, &into_archived)
        });
        refused(&profile, rule(RuleViolation::InvalidTransition), || {
            gui.unarchive_service(made.id, made.revision)
        });
    }

    #[test]
    fn unit_operations_write_one_audit_row_each() {
        let profile = Profile::new();
        let gui = &profile.gui;

        let made = audited(&profile, "unit.create", || {
            applied(gui.create_unit(&new_unit("words"), None, owner()))
        });
        assert_eq!(made.kind.value, Some(UnitKind::Words));
        let patch = UnitPatch {
            kind: Some(UnitKind::Custom),
            name: Some("lines".into()),
        };
        let edited = audited(&profile, "unit.update", || {
            applied(gui.update_unit(made.id, made.revision, &patch, owner()))
        });
        assert_eq!(
            (edited.kind.code.as_str(), edited.name.as_str()),
            ("custom", "lines")
        );
        let gone = audited(&profile, "unit.archive", || {
            applied(gui.archive_unit(edited.id, edited.revision, owner()))
        });
        assert!(gone.archived_at.is_some());
        let back = audited(&profile, "unit.unarchive", || {
            applied(gui.unarchive_unit(gone.id, gone.revision, owner()))
        });
        let listed = unwritten(&profile, || {
            gui.list_units(&CatalogQuery::default(), &PageRequest::default())
        });
        assert_eq!(listed.rows, [back]);
    }

    #[test]
    fn an_active_unit_name_is_unique_also_on_unarchive() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let words = unit(&profile, "words");
        let pages = unit(&profile, "pages");
        let taken = rule(RuleViolation::DuplicateName);

        refused(&profile, taken, || {
            gui.create_unit(&new_unit("words"), None, owner())
        });
        let rename = UnitPatch {
            kind: None,
            name: Some("words".into()),
        };
        refused(&profile, taken, || {
            gui.update_unit(pages.id, pages.revision, &rename, owner())
        });
        let gone = applied(gui.archive_unit(words.id, words.revision, owner())).unwrap();
        unit(&profile, "words");
        refused(&profile, taken, || {
            gui.unarchive_unit(gone.id, gone.revision, owner())
        });
        refused(
            &profile,
            invalid(FieldId::UnitName, FieldReason::Required),
            || gui.create_unit(&new_unit(""), None, owner()),
        );
        refused(&profile, BackendError::NotFound, || {
            gui.archive_unit(UnitId(absent()), 0, owner())
        });
    }

    #[test]
    fn ratio_operations_write_one_audit_row_each() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let words = unit(&profile, "words");
        let pages = unit(&profile, "pages");

        let made = audited(&profile, "ratio.create", || {
            applied(gui.create_ratio(&new_ratio(pages.id, words.id, "250.00"), None, owner()))
        });
        assert_eq!(made.ratio, "250");
        let patch = UnitRatioPatch {
            ratio: Some("0.0040000000".into()),
            from: Some(words.id),
            to: Some(pages.id),
        };
        let edited = audited(&profile, "ratio.update", || {
            applied(gui.update_ratio(made.id, made.revision, &patch, owner()))
        });
        assert_eq!(
            (edited.from, edited.to, edited.ratio.as_str()),
            (words.id, pages.id, "0.004")
        );
        let listed = unwritten(&profile, || {
            gui.list_ratios(&CatalogQuery::default(), &PageRequest::default())
        });
        assert_eq!(listed.rows, std::slice::from_ref(&edited));
        let gone = audited(&profile, "ratio.archive", || {
            applied(gui.archive_ratio(edited.id, edited.revision, owner()))
        });
        assert!(gone.archived_at.is_some());
    }

    #[test]
    fn invalid_ratios_are_refused() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let words = unit(&profile, "words");
        let pages = unit(&profile, "pages");
        let hours = unit(&profile, "hours");

        let value = |reason| invalid(FieldId::RatioRatio, reason);
        for (text, reason) in [
            ("0", FieldReason::OutOfRange),
            ("0.000", FieldReason::OutOfRange),
            ("-2", FieldReason::OutOfRange),
            ("1.00000000001", FieldReason::ExcessScale),
            ("1,5", FieldReason::Malformed),
            ("1e3", FieldReason::Malformed),
            (".5", FieldReason::Malformed),
            ("", FieldReason::Malformed),
        ] {
            refused(&profile, value(reason), || {
                gui.create_ratio(&new_ratio(pages.id, words.id, text), None, owner())
            });
        }
        let own = invalid(FieldId::RatioTo, FieldReason::Duplicate);
        refused(&profile, own, || {
            gui.create_ratio(&new_ratio(words.id, words.id, "1"), None, owner())
        });
        refused(&profile, BackendError::NotFound, || {
            let nowhere = new_ratio(UnitId(absent()), words.id, "1");
            gui.create_ratio(&nowhere, None, owner())
        });

        ratio(&profile, pages.id, words.id, "250");
        let other = ratio(&profile, hours.id, words.id, "500");
        let taken = rule(RuleViolation::DuplicateActiveRatio);
        refused(&profile, taken, || {
            gui.create_ratio(&new_ratio(pages.id, words.id, "300"), None, owner())
        });
        let same_pair = UnitRatioPatch {
            from: Some(pages.id),
            ..UnitRatioPatch::default()
        };
        refused(&profile, taken, || {
            gui.update_ratio(other.id, other.revision, &same_pair, owner())
        });
        applied(gui.archive_unit(pages.id, pages.revision, owner())).unwrap();
        refused(&profile, rule(RuleViolation::ArchivedReference), || {
            gui.create_ratio(&new_ratio(words.id, pages.id, "1"), None, owner())
        });
        refused(&profile, BackendError::NotFound, || {
            gui.archive_ratio(UnitRatioId(absent()), 0, owner())
        });
    }

    #[test]
    fn a_stale_revision_is_refused_by_every_update() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let home = group(&profile, "Home", None);
        let legal = service(&profile, home.id, "Legal");
        let words = unit(&profile, "words");
        let pages = unit(&profile, "pages");
        let made = ratio(&profile, pages.id, words.id, "250");
        let conflict = BackendError::Conflict;

        let (id, rev) = (home.id, home.revision + 1);
        refused(&profile, conflict, || {
            gui.update_service_group(id, rev, &ServiceGroupPatch::default())
        });
        refused(&profile, conflict, || gui.archive_service_group(id, rev));
        refused(&profile, conflict, || gui.unarchive_service_group(id, rev));
        let (id, rev) = (legal.id, legal.revision + 1);
        refused(&profile, conflict, || {
            gui.update_service(id, rev, &ServicePatch::default())
        });
        refused(&profile, conflict, || gui.archive_service(id, rev));
        refused(&profile, conflict, || gui.unarchive_service(id, rev));
        let (id, rev) = (words.id, words.revision + 1);
        for execution in [owner(), Execution::Unconfirmed, Execution::DryRun] {
            refused(&profile, conflict, || {
                gui.update_unit(id, rev, &UnitPatch::default(), execution.clone())
            });
            refused(&profile, conflict, || {
                gui.archive_unit(id, rev, execution.clone())
            });
            refused(&profile, conflict, || {
                gui.unarchive_unit(id, rev, execution.clone())
            });
            let (id, rev) = (made.id, made.revision + 1);
            refused(&profile, conflict, || {
                gui.update_ratio(id, rev, &UnitRatioPatch::default(), execution.clone())
            });
            refused(&profile, conflict, || {
                gui.archive_ratio(id, rev, execution.clone())
            });
        }
    }

    #[test]
    fn unit_and_ratio_writes_need_a_confirmation() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let words = unit(&profile, "words");
        let pages = unit(&profile, "pages");
        let made = ratio(&profile, pages.id, words.id, "250");
        let unconfirmed = || Execution::Unconfirmed;
        let required = BackendError::ConfirmationRequired;

        // Confirmation is asked for before the values are looked at.
        refused(&profile, required, || {
            gui.create_unit(&new_unit("words"), None, unconfirmed())
        });
        refused(&profile, required, || {
            gui.update_unit(
                words.id,
                words.revision,
                &UnitPatch::default(),
                unconfirmed(),
            )
        });
        refused(&profile, required, || {
            gui.archive_unit(words.id, words.revision, unconfirmed())
        });
        refused(&profile, required, || {
            gui.unarchive_unit(words.id, words.revision, unconfirmed())
        });
        refused(&profile, required, || {
            gui.create_ratio(&new_ratio(words.id, pages.id, "0"), None, unconfirmed())
        });
        refused(&profile, required, || {
            let patch = UnitRatioPatch::default();
            gui.update_ratio(made.id, made.revision, &patch, unconfirmed())
        });
        refused(&profile, required, || {
            gui.archive_ratio(made.id, made.revision, unconfirmed())
        });
        // A plan is only shown for a change that could be applied.
        refused(&profile, rule(RuleViolation::DuplicateName), || {
            gui.create_unit(&new_unit("words"), None, Execution::DryRun)
        });
    }

    #[test]
    fn a_confirmation_applies_the_plan_that_was_shown() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let words = unit(&profile, "words");

        let plan = unwritten(&profile, || {
            Ok(planned(gui.archive_unit(
                words.id,
                words.revision,
                Execution::DryRun,
            )))
        });
        assert_eq!(
            plan.affected
                .iter()
                .map(|record| (record.id, record.revision))
                .collect::<Vec<_>>(),
            [(words.id.0, words.revision)]
        );
        assert_eq!(
            plan.consequences,
            [Consequence {
                code: ConsequenceCode::RecordArchived,
                count: 1
            }]
        );
        let other = Execution::Confirm(PlanToken("0".repeat(64)));
        refused(&profile, BackendError::PlanStale, || {
            gui.archive_unit(words.id, words.revision, other)
        });
        let gone = audited(&profile, "unit.archive", || {
            let confirm = Execution::Confirm(plan.token);
            applied(gui.archive_unit(words.id, words.revision, confirm))
        });
        assert!(gone.archived_at.is_some());
        assert!(audit_rows(&profile).last().unwrap().ends_with("confirmed"));
    }

    #[test]
    fn a_retried_keyed_create_replays_without_a_second_write() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let key = IdempotencyKey("retry-1".into());
        let confirmed = |name: &str| {
            let request = new_unit(name);
            let plan = planned(gui.create_unit(&request, None, Execution::DryRun));
            Execution::Confirm(plan.token)
        };

        let confirm = confirmed("words");
        let first = audited(&profile, "unit.create", || {
            applied(gui.create_unit(&new_unit("words"), Some(&key), confirm.clone()))
        });
        let again = unwritten(&profile, || {
            applied(gui.create_unit(&new_unit("words"), Some(&key), confirm.clone()))
        });
        assert_eq!(again, first);
        refused(&profile, BackendError::IdempotencyMismatch, || {
            gui.create_unit(&new_unit("pages"), Some(&key), owner())
        });

        let pages = unit(&profile, "pages");
        let request = new_ratio(pages.id, first.id, "250");
        let shown = planned(gui.create_ratio(&request, None, Execution::DryRun));
        let confirm = Execution::Confirm(shown.token);
        let made = applied(gui.create_ratio(&request, Some(&key), confirm.clone())).unwrap();
        let again = unwritten(&profile, || {
            applied(gui.create_ratio(&request, Some(&key), confirm))
        });
        assert_eq!(again, made);

        let request = new_group("Home", None);
        let home = gui.create_service_group(&request, Some(&key)).unwrap();
        let again = unwritten(&profile, || gui.create_service_group(&request, Some(&key)));
        assert_eq!(again, home);
        let request = new_service(home.id, "Legal");
        let legal = gui.create_service(&request, Some(&key)).unwrap();
        let again = unwritten(&profile, || gui.create_service(&request, Some(&key)));
        assert_eq!(again, legal);
    }

    #[test]
    fn every_list_refuses_an_oversized_page() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let page = PageRequest {
            limit: Some(501),
            cursor: None,
        };
        let catalog = CatalogQuery::default();
        let expected = BackendError::InvalidRequest(RequestProblem::PageSize);

        refused(&profile, expected, || {
            gui.list_service_groups(&catalog, &page)
        });
        refused(&profile, expected, || {
            gui.list_services(&ServiceQuery::default(), &page)
        });
        refused(&profile, expected, || gui.list_units(&catalog, &page));
        refused(&profile, expected, || gui.list_ratios(&catalog, &page));
    }

    #[test]
    fn lists_page_with_a_cursor() {
        let profile = Profile::new();
        let gui = &profile.gui;
        let home = group(&profile, "Home", None);
        group(&profile, "Work", None);
        service(&profile, home.id, "A");
        service(&profile, home.id, "B");
        let words = unit(&profile, "words");
        let pages = unit(&profile, "pages");
        ratio(&profile, pages.id, words.id, "250");
        ratio(&profile, words.id, pages.id, "0.004");

        macro_rules! walk {
            ($list:ident, $query:expr) => {{
                let mut page = PageRequest {
                    limit: Some(1),
                    cursor: None,
                };
                let first = gui.$list(&$query, &page).unwrap();
                page.cursor = first.next;
                assert!(page.cursor.is_some());
                let second = gui.$list(&$query, &page).unwrap();
                assert_eq!(second.next, None);
                assert_eq!((first.rows.len(), second.rows.len()), (1, 1));
                assert_ne!(first.rows[0].id, second.rows[0].id);
            }};
        }
        walk!(list_service_groups, CatalogQuery::default());
        walk!(list_services, ServiceQuery::default());
        walk!(list_units, CatalogQuery::default());
        walk!(list_ratios, CatalogQuery::default());
    }
}
