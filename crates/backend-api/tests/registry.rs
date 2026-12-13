//! The closed operation registry against a literal copy of the SP-spec 5.1.1 table.

use std::collections::{BTreeSet, HashSet};

use wl_backend_api::{
    AccessMode, CapabilityClass as C, Exposure as E, FieldId, OperationId, RevisionRule,
};

/// Operation codes, class, CLI exposure, MCP exposure.
#[rustfmt::skip]
const TABLE: &[(&str, C, E, E)] = &[
    ("session.check demo.read", C::Read, E::Read, E::Read),
    ("demo.increment", C::Write, E::Write, E::Write),
    ("client.list client.get contact.list contact.get history.list", C::Read, E::Read, E::Read),
    ("client.create client.update client.convert_prospect", C::Write, E::Write, E::Write),
    ("client.archive", C::Destructive, E::Confirm, E::Hidden),
    ("client.unarchive", C::Write, E::Write, E::Hidden),
    ("contact.create contact.update history.create history.update", C::Write, E::Write, E::Write),
    ("contact.archive contact.unarchive", C::Write, E::Write, E::Hidden),
    ("service_group.list service.list service.get unit.list ratio.list price.list price.get price.resolve price.preview_item", C::Read, E::Read, E::Read),
    ("service_group.create service_group.update service_group.archive service_group.unarchive service.create service.update service.archive service.unarchive", C::Write, E::Write, E::Hidden),
    ("unit.create unit.update unit.archive unit.unarchive ratio.create ratio.update ratio.archive", C::Write, E::Confirm, E::Hidden),
    ("price.create price.update price.archive price.unarchive price.copy_to_client", C::Financial, E::Confirm, E::Hidden),
    ("workflow.get special_status.list project.list project.get job.list job.get quote.list quote.get", C::Read, E::Read, E::Read),
    ("workflow.set special_status.define special_status.update special_status.archive", C::Admin, E::Hidden, E::Hidden),
    ("project.create project.update project.complete project.reopen", C::Write, E::Write, E::Write),
    ("project.cancel", C::Destructive, E::Confirm, E::Hidden),
    ("job.create job.update job.complete job.reopen job.reassign", C::Write, E::Write, E::Write),
    ("job.cancel", C::Destructive, E::Confirm, E::Hidden),
    ("quote.create quote.update quote.clone", C::Draft, E::Write, E::Write),
    ("quote.decide", C::Write, E::Write, E::Hidden),
    ("quote.convert", C::Write, E::Write, E::Write),
];

const KEYED: &str = "client.create contact.create history.create service_group.create service.create \
    unit.create ratio.create price.create price.copy_to_client project.create job.create \
    quote.create quote.clone quote.convert";

/// Audited operations that create records and so check no expected revision.
const CREATES: &str = "client.create contact.create history.create service_group.create \
    service.create unit.create ratio.create price.create price.copy_to_client \
    special_status.define project.create job.create quote.create quote.clone";

const FIN: [&str; 5] = [
    "client.currency",
    "client.minimum_fee",
    "client.invoice_threshold",
    "client.invoice_period",
    "client.payment_terms",
];

const FIELDS: &[(&str, &str)] = &[
    (
        "client",
        "kind name company salutation address country website application_info vat_id tax_code \
         categories notes locale emails phones pm_contact currency minimum_fee invoice_threshold \
         invoice_period payment_terms",
    ),
    ("contact", "client salutation name role notes emails phones"),
    ("history", "client kind occurred_on text due_on done"),
    ("service_group", "parent name"),
    (
        "service",
        "group name service_type source_language target_language",
    ),
    ("unit", "kind name"),
    ("ratio", "from to ratio"),
    ("price", "client service unit currency unit_price sources"),
    (
        "project",
        "client name description start_at deadline_at completed_at special_statuses",
    ),
    (
        "job",
        "client project contact name client_reference po_number service_group service currency \
         pricing assigned_at deadline_at completed_at work_notes instructions special_statuses \
         membership",
    ),
    (
        "quote",
        "client contact title currency status requested_on answered_on notes items decision target",
    ),
    ("special_status", "name colour applies_to"),
    ("workflow", "mode"),
];

fn operation(code: &str) -> OperationId {
    *OperationId::ALL
        .iter()
        .find(|operation| operation.code() == code)
        .unwrap_or_else(|| panic!("no operation {code}"))
}

fn codes(fields: &[FieldId]) -> BTreeSet<&'static str> {
    fields.iter().map(|field| field.code()).collect()
}

fn prefixed(entity: &str, names: &str) -> BTreeSet<String> {
    names
        .split_whitespace()
        .map(|name| format!("{entity}.{name}"))
        .collect()
}

fn assert_fields(code: &str, names: &str) {
    let entity = code.split_once('.').expect("entity.action").0;
    let found = codes(operation(code).spec().cli_fields);
    let found: BTreeSet<String> = found.into_iter().map(str::to_owned).collect();
    assert_eq!(found, prefixed(entity, names), "{code}");
}

#[test]
fn every_operation_matches_the_table_and_no_other_exists() {
    let mut listed = BTreeSet::new();
    for &(group, class, cli, mcp) in TABLE {
        for code in group.split_whitespace() {
            let spec = operation(code).spec();
            assert_eq!(
                (spec.capability, spec.cli, spec.mcp),
                (class, cli, mcp),
                "{code}"
            );
            assert!(listed.insert(code), "{code} is listed twice");
        }
    }
    let declared: BTreeSet<&str> = OperationId::ALL.iter().map(|o| o.code()).collect();
    assert_eq!(declared, listed);
    assert_eq!(declared.len(), OperationId::ALL.len(), "duplicate codes");
}

#[test]
fn codes_are_entity_dot_action() {
    for operation in OperationId::ALL {
        let code = operation.code();
        assert_eq!(code, operation.spec().code);
        let parts: Vec<&str> = code.split('.').collect();
        let word = |part: &&str| {
            !part.is_empty() && part.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
        };
        assert!(parts.len() == 2 && parts.iter().all(word), "{code}");
    }
}

#[test]
fn every_mutation_is_audited_keyed_and_revision_checked_as_declared() {
    let keyed: BTreeSet<&str> = KEYED.split_whitespace().collect();
    let creates: BTreeSet<&str> = CREATES.split_whitespace().collect();
    for operation in OperationId::ALL {
        let spec = operation.spec();
        let mutation = spec.capability != C::Read;
        assert_eq!(spec.audited, mutation, "{}", spec.code);
        assert_eq!(spec.keyed, keyed.contains(spec.code), "{}", spec.code);
        let expected = if mutation && !creates.contains(spec.code) {
            RevisionRule::Expected
        } else {
            RevisionRule::None
        };
        assert_eq!(spec.revision, expected, "{}", spec.code);
    }
}

#[test]
fn field_allowlists_follow_the_exposure() {
    for operation in OperationId::ALL {
        let spec = operation.spec();
        if spec.cli == E::Hidden || spec.capability == C::Read {
            assert!(spec.cli_fields.is_empty(), "{}", spec.code);
        }
        if spec.mcp == E::Hidden {
            assert!(spec.mcp_fields.is_empty(), "{}", spec.code);
            continue;
        }
        let without_fin: BTreeSet<_> = codes(spec.cli_fields)
            .into_iter()
            .filter(|code| !FIN.contains(code))
            .collect();
        assert_eq!(codes(spec.mcp_fields), without_fin, "{}", spec.code);
    }
}

#[test]
fn each_mutation_lists_the_writable_fields_of_its_request() {
    let new_client = "kind name company salutation address country website application_info \
        vat_id tax_code categories notes locale emails phones currency minimum_fee \
        invoice_threshold invoice_period payment_terms";
    assert_fields("client.create", new_client);
    let patched = new_client.replace("kind ", "") + " pm_contact";
    assert_fields("client.update", &patched);
    assert_fields(
        "contact.create",
        "client salutation name role notes emails phones",
    );
    assert_fields("contact.update", "salutation name role notes emails phones");
    assert_fields("history.create", "client kind occurred_on text due_on");
    assert_fields("history.update", "occurred_on text due_on done");
    for action in ["create", "update"] {
        assert_fields(&format!("service_group.{action}"), "parent name");
        assert_fields(
            &format!("service.{action}"),
            "group name service_type source_language target_language",
        );
        assert_fields(&format!("unit.{action}"), "kind name");
        assert_fields(&format!("ratio.{action}"), "from to ratio");
    }
    assert_fields("price.create", "client service unit currency unit_price");
    assert_fields("price.update", "unit_price");
    assert_fields("price.copy_to_client", "client sources");
    assert_fields(
        "project.create",
        "client name description start_at deadline_at special_statuses",
    );
    assert_fields(
        "project.update",
        "name description start_at deadline_at special_statuses",
    );
    assert_fields("project.complete", "completed_at");
    let job_patch = "contact name client_reference po_number service_group service pricing \
        assigned_at deadline_at work_notes instructions special_statuses";
    assert_fields(
        "job.create",
        &format!("{job_patch} client project currency"),
    );
    assert_fields("job.update", job_patch);
    assert_fields("job.complete", "completed_at");
    assert_fields("job.reassign", "membership");
    assert_fields(
        "quote.create",
        "client contact title currency requested_on answered_on notes items",
    );
    assert_fields(
        "quote.update",
        "contact title status requested_on answered_on notes items",
    );
    assert_fields("quote.decide", "decision");
    assert_fields("quote.convert", "target");
    for code in [
        "demo.increment",
        "client.archive",
        "job.cancel",
        "job.reopen",
        "quote.clone",
    ] {
        assert_fields(code, "");
    }
}

#[test]
fn field_codes_are_the_closed_prefixed_list() {
    let expected: BTreeSet<String> = FIELDS
        .iter()
        .flat_map(|(entity, names)| prefixed(entity, names))
        .collect();
    let found: HashSet<&str> = FieldId::ALL.iter().map(|field| field.code()).collect();
    assert_eq!(found.len(), FieldId::ALL.len(), "duplicate field codes");
    let found: BTreeSet<String> = found.into_iter().map(str::to_owned).collect();
    assert_eq!(found, expected);
}

#[test]
fn exposure_permits_exactly_the_modes_of_the_table() {
    use AccessMode::{Disabled, ReadOnly, ReadWrite};
    for (exposure, permitted) in [
        (E::Hidden, [false, false, false]),
        (E::Read, [false, true, true]),
        (E::Write, [false, false, true]),
        (E::Confirm, [false, false, true]),
    ] {
        let found = [Disabled, ReadOnly, ReadWrite].map(|mode| exposure.permits(mode));
        assert_eq!(found, permitted, "{exposure:?}");
    }
}

#[test]
fn an_operation_serializes_as_its_code() {
    for operation in OperationId::ALL {
        let json = serde_json::to_value(operation).expect("serializable");
        assert_eq!(json, operation.code());
    }
}
