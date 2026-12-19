//! The closed operation registry against a literal copy of the SP-spec 5.1.1 table.

use std::collections::{BTreeSet, HashSet};

use wl_backend_api::registry::mcp_class_ok;
use wl_backend_api::{
    AccessMode, CapabilityClass as C, Exposure as E, FieldId, OperationId, OperationSpec,
    RevisionRule,
};

/// Operation codes, class, CLI exposure, MCP exposure.
#[rustfmt::skip]
const TABLE: &[(&str, C, E, E)] = &[
    ("session.check", C::Read, E::Read, E::Read),
    // M6 AD-23: the demo record is a CLI smoke path only; MCP offers business tools.
    ("demo.read", C::Read, E::Read, E::Hidden),
    ("demo.increment", C::Write, E::Write, E::Hidden),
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
    ("finance.today invoice.list invoice.get invoice.billable_jobs invoice.calculate credit_note.list credit_note.get payment.list payment.get refund.list refund.get settlement.get settlement.simulate account.get account.activity finance.summary finance.realized_fx finance.valuation fx_rate.list fx_rate.suggest batch.invoice_preview batch.payment_preview batch.get", C::Read, E::Read, E::Read),
    ("numbering.list", C::Read, E::Read, E::Hidden),
    ("finance.export", C::Export, E::Read, E::Hidden),
    ("invoice.create_draft invoice.update_draft credit_note.create_draft credit_note.update_draft", C::Draft, E::Write, E::Write),
    ("invoice.discard_draft invoice.correct credit_note.discard_draft", C::Draft, E::Write, E::Hidden),
    ("batch.invoice_commit", C::Draft, E::Confirm, E::Hidden),
    ("invoice.issue invoice.void credit_note.issue credit_note.void payment.record refund.record payment.allocate refund.allocate payment.reverse refund.reverse adjustment.record settlement.reverse fx_rate.add fx_rate.supersede batch.payment_commit", C::Financial, E::Confirm, E::Hidden),
    ("numbering.define numbering.update numbering.archive numbering.set_next settings.set_base_currency", C::Admin, E::Hidden, E::Hidden),
    ("finance.save_export", C::Export, E::Hidden, E::Hidden),
    // M5; the revision rules and keys are checked in `m5_contract.rs`.
    ("document.list document.get document.verify template.list template.variables", C::Read, E::Read, E::Hidden),
    // Spec 5.1.6 names no CLI command for these; the owner kept them GUI only.
    // M6 FR-CLI-01: the CLI reads these four; MCP does not.
    ("document.preview issuer.get template.get template.resolve", C::Read, E::Read, E::Hidden),
    // M6 W1 (spec 5.1.1): proposals. Only the GUI approves, rejects and executes.
    ("proposal.simulate proposal.list proposal.get", C::Read, E::Read, E::Read),
    ("proposal.create", C::Write, E::Write, E::Write),
    ("proposal.approve proposal.reject", C::Write, E::Hidden, E::Hidden),
    ("proposal.execute", C::Financial, E::Hidden, E::Hidden),
    ("view.list", C::Read, E::Hidden, E::Hidden),
    ("view.save view.rename view.delete", C::Write, E::Hidden, E::Hidden),
    // M6 W4 (spec 5.1.1): search, dashboard, calendar, reminders and time.
    ("search.records dashboard.get calendar.range reminder.list timer.get time_entry.list", C::Read, E::Read, E::Read),
    ("reminder.save reminder.dismiss timer.start timer.pause timer.resume timer.stop", C::Write, E::Write, E::Write),
    ("time_entry.correct", C::Write, E::Confirm, E::Hidden),
    ("timer.recover time_entry.apply", C::Write, E::Hidden, E::Hidden),
    ("search.rebuild", C::Maintenance, E::Hidden, E::Hidden),
    // M6 W4 (spec 5.1.1): the knowledgebase and structured import and export.
    ("kb.list kb.get", C::Read, E::Read, E::Read),
    ("kb.save", C::Write, E::Write, E::Write),
    ("kb.delete", C::Destructive, E::Confirm, E::Hidden),
    ("kb.resolve_conflict kb.attach", C::Write, E::Hidden, E::Hidden),
    ("export.records", C::Export, E::Read, E::Hidden),
    ("import.dry_run import.get", C::Read, E::Read, E::Hidden),
    ("import.run", C::Maintenance, E::Confirm, E::Hidden),
    // M6 W5 (spec 5.1.1): the TO3000 migration. Only the GUI signs off and activates.
    ("migration.inventory migration.dry_run migration.report", C::Read, E::Read, E::Hidden),
    ("migration.stage", C::Maintenance, E::Confirm, E::Hidden),
    ("migration.signoff migration.abandon", C::Maintenance, E::Hidden, E::Hidden),
    ("document.export_pdf document.export_bundle", C::Export, E::Read, E::Hidden),
    ("document.regenerate", C::Write, E::Write, E::Hidden),
    ("document.capture_facts", C::Financial, E::Hidden, E::Hidden),
    ("document.open document.print file.open validator.status template.highlight template.check template.draft_file_get files.list file.get folders.get folder_template.list file_incident.list", C::Read, E::Hidden, E::Hidden),
    ("document.save_as template.export", C::Export, E::Hidden, E::Hidden),
    ("document.generate template.derive template.customize template.draft_file_put template.checkout template.reload template.promote template.discard_draft template.import legacy.catalogue legacy.map folders.ensure folder.adopt files.associate files.rescan files.reconcile file.remove_reference file.set_backup_inclusion file.restore_working_copy", C::Write, E::Hidden, E::Hidden),
    ("template.set_default issuer.save validator.set business_root.set folder_template.save", C::Admin, E::Hidden, E::Hidden),
    ("file.delete relocation.cleanup", C::Destructive, E::Hidden, E::Hidden),
    ("relocation.run folders.bulk_rename files.recover files.sweep_orphans", C::Maintenance, E::Hidden, E::Hidden),
    // FR-55, EC-40: V32 reads the lock state; GUI only, like its change.
    ("settings.get_base_currency", C::Read, E::Hidden, E::Hidden),
];

const KEYED: &str = "client.create contact.create history.create service_group.create service.create \
    unit.create ratio.create price.create price.copy_to_client project.create job.create \
    quote.create quote.clone quote.convert invoice.create_draft invoice.correct \
    credit_note.create_draft batch.invoice_commit invoice.issue credit_note.issue payment.record \
    refund.record payment.allocate refund.allocate adjustment.record fx_rate.add batch.payment_commit \
    document.regenerate document.generate document.capture_facts relocation.run \
    folders.bulk_rename proposal.create proposal.execute import.run migration.stage";

/// Audited operations that create records and so check no expected revision.
const CREATES: &str = "client.create contact.create history.create service_group.create \
    service.create unit.create ratio.create price.create price.copy_to_client \
    special_status.define project.create job.create quote.create quote.clone invoice.create_draft credit_note.create_draft \
    batch.invoice_commit payment.record refund.record adjustment.record fx_rate.add \
    batch.payment_commit numbering.define finance.save_export document.regenerate \
    document.generate template.derive template.customize template.import legacy.catalogue \
    legacy.map validator.set business_root.set folders.ensure folder.adopt files.associate \
    files.rescan files.reconcile relocation.run folders.bulk_rename files.recover \
    files.sweep_orphans proposal.create timer.start search.rebuild import.run migration.stage";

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
    (
        "invoice",
        "client currency jobs components notes due_on issue_on rate",
    ),
    ("credit_note", "invoice scope lines notes issue_on"),
    ("document", "voided_on void_reason template language format"),
    ("regenerate", "template language format"),
    (
        "cash",
        "client currency date amounts rate fee method reference notes allocations",
    ),
    (
        "allocation",
        "document document_amount cash_amount effective_on",
    ),
    ("adjustment", "invoice kind amount effective_on reason"),
    ("reversal", "effective_on reason"),
    ("rate", "currency rate rate_on note"),
    ("batch", "selection components items"),
    ("summary", "to"),
    ("proposal", "kind payload note"),
    ("reminder", "subject due_at note"),
    ("timer", "job"),
    ("time", "seconds reason"),
    ("kb", "parent title body"),
    ("import", "scenario mapping locale"),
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
        // An export writes nothing to the dataset.
        let mutation = !matches!(spec.capability, C::Read | C::Export);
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
    assert_fields("proposal.create", "kind payload note");
    assert_fields("reminder.save", "subject due_at note");
    assert_fields("timer.start", "job");
    assert_fields("kb.save", "parent title body");
    assert_fields("import.run", "scenario mapping locale");
    // The correction's fields belong to `time`, not to the `time_entry` operation.
    assert_eq!(
        codes(operation("time_entry.correct").spec().cli_fields),
        BTreeSet::from(["time.seconds", "time.reason"])
    );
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
fn issuing_is_financial_confirmed_keyed_and_never_offered_to_mcp() {
    let spec = operation("invoice.issue").spec();
    assert_eq!(
        (spec.capability, spec.cli, spec.mcp, spec.keyed),
        (C::Financial, E::Confirm, E::Hidden, true)
    );
    for operation in OperationId::ALL {
        let spec = operation.spec();
        if spec.capability == C::Financial {
            assert_eq!(spec.mcp, E::Hidden, "{}", spec.code);
        }
    }
}

#[test]
fn each_finance_mutation_lists_the_writable_fields_of_its_request() {
    let cash = "client currency date amounts rate fee method reference notes allocations";
    let allocation = "document document_amount cash_amount effective_on";
    for (codes_of, entity, names) in [
        (
            "invoice.create_draft",
            "invoice",
            "client currency jobs components notes due_on",
        ),
        (
            "invoice.update_draft",
            "invoice",
            "jobs components notes due_on",
        ),
        (
            "credit_note.create_draft",
            "credit_note",
            "invoice scope lines notes",
        ),
        (
            "credit_note.update_draft",
            "credit_note",
            "scope lines notes",
        ),
        (
            "invoice.void credit_note.void",
            "document",
            "voided_on void_reason",
        ),
        ("payment.record refund.record", "cash", cash),
        ("payment.allocate refund.allocate", "allocation", allocation),
        (
            "payment.reverse refund.reverse settlement.reverse",
            "reversal",
            "effective_on reason",
        ),
        (
            "adjustment.record",
            "adjustment",
            "invoice kind amount effective_on reason",
        ),
        (
            "fx_rate.add fx_rate.supersede",
            "rate",
            "currency rate rate_on note",
        ),
        ("batch.invoice_commit", "batch", "selection components"),
        ("batch.payment_commit", "batch", "items"),
        (
            "invoice.discard_draft invoice.correct credit_note.discard_draft",
            "invoice",
            "",
        ),
    ] {
        for code in codes_of.split_whitespace() {
            let found = codes(operation(code).spec().cli_fields);
            let found: BTreeSet<String> = found.into_iter().map(str::to_owned).collect();
            assert_eq!(found, prefixed(entity, names), "{code}");
        }
    }
}

#[test]
fn an_issue_also_writes_the_document_options() {
    let options = prefixed("document", "template language format");
    for (code, own) in [
        ("invoice.issue", prefixed("invoice", "issue_on due_on rate")),
        ("credit_note.issue", prefixed("credit_note", "issue_on")),
    ] {
        let found = codes(operation(code).spec().cli_fields);
        let found: BTreeSet<String> = found.into_iter().map(str::to_owned).collect();
        assert_eq!(found, own.union(&options).cloned().collect(), "{code}");
    }
}

#[test]
fn fr_cli_01_flipped_reads() {
    for code in [
        "document.preview",
        "issuer.get",
        "template.get",
        "template.resolve",
    ] {
        let spec = operation(code).spec();
        assert_eq!((spec.cli, spec.mcp), (E::Read, E::Hidden), "{code}");
    }
}

#[test]
fn fr_mcp_02_class_invariant() {
    assert!(mcp_class_ok(OperationId::TABLE));
    for class in [
        C::Financial,
        C::Destructive,
        C::Maintenance,
        C::Admin,
        C::Export,
    ] {
        let row = |mcp| OperationSpec {
            code: "synthetic.row",
            capability: class,
            cli: E::Hidden,
            mcp,
            cli_fields: &[],
            mcp_fields: &[],
            revision: RevisionRule::None,
            keyed: false,
            audited: false,
        };
        assert!(mcp_class_ok(&[row(E::Hidden)]), "{class:?} hidden");
        for offered in [E::Read, E::Write, E::Confirm] {
            assert!(!mcp_class_ok(&[row(offered)]), "{class:?} {offered:?}");
        }
    }
}

#[test]
fn fr_prop_01_rows() {
    for code in ["proposal.approve", "proposal.reject", "proposal.execute"] {
        let spec = operation(code).spec();
        assert_eq!((spec.cli, spec.mcp), (E::Hidden, E::Hidden), "{code}");
        assert_eq!(spec.revision, RevisionRule::Expected, "{code}");
    }
    let create = operation("proposal.create").spec();
    assert_eq!(
        (create.capability, create.cli, create.mcp, create.keyed),
        (C::Write, E::Write, E::Write, true)
    );
    assert_eq!(
        codes(create.mcp_fields),
        BTreeSet::from(["proposal.kind", "proposal.note", "proposal.payload"])
    );
    assert!(FieldId::ALL.iter().any(|f| f.code() == "proposal.payload"));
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
