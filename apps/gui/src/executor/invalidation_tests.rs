//! FR-38: the one table that says which modules a write makes stale.

use wl_backend_api::{CapabilityClass, OperationId};

use super::invalidation::{Module, invalidates};

const SOURCE: &str = include_str!("invalidation.rs");

/// Writes that change nothing a module caches.
const NOTHING_STALE: [OperationId; 6] = [
    OperationId::DemoIncrement,
    // Staging builds a separate dataset; abandoning discards it.
    OperationId::MigrationStage,
    OperationId::MigrationAbandon,
    OperationId::ViewSave,
    OperationId::ViewRename,
    OperationId::ViewDelete,
];

fn set(operation: OperationId) -> Vec<Module> {
    let mut modules = invalidates(operation).to_vec();
    modules.sort_by_key(|m| *m as u8);
    modules
}

fn sorted(mut modules: Vec<Module>) -> Vec<Module> {
    modules.sort_by_key(|m| *m as u8);
    modules
}

#[test]
fn fr_ux_05_executor_invoice_issue_invalidates_the_listed_modules() {
    assert_eq!(
        set(OperationId::InvoiceIssue),
        sorted(vec![
            Module::Invoices,
            Module::Accounts,
            Module::Payments,
            Module::Documents
        ])
    );
}

#[test]
fn fr_ux_05_executor_the_table_has_no_wildcard_arm() {
    let start = SOURCE.find("// TABLE-START").expect("start marker");
    let end = SOURCE.find("// TABLE-END").expect("end marker");
    let table = &SOURCE[start..end];
    let wildcard = ["_", " =>"].concat();
    assert!(
        !table.contains(&wildcard),
        "a wildcard arm hides new operations"
    );
    assert!(table.contains("OperationId::InvoiceIssue"));
}

#[test]
fn fr_ux_05_executor_reads_invalidate_nothing_and_writes_something() {
    for &operation in OperationId::ALL {
        let class = operation.spec().capability;
        let modules = invalidates(operation);
        match class {
            CapabilityClass::Read => assert!(modules.is_empty(), "{}", operation.code()),
            CapabilityClass::Export => {}
            _ if NOTHING_STALE.contains(&operation) => assert!(modules.is_empty()),
            _ => assert!(
                !modules.is_empty(),
                "{} invalidates nothing",
                operation.code()
            ),
        }
    }
}

#[test]
fn fr_ux_05_executor_no_operation_lists_a_module_twice() {
    for &operation in OperationId::ALL {
        let modules = set(operation);
        let mut unique = modules.clone();
        unique.dedup();
        assert_eq!(modules, unique, "{}", operation.code());
    }
}

#[test]
fn fr_ux_05_executor_the_hand_lists_of_the_window_are_covered() {
    // app.rs invalidated these by hand after each finance write.
    let payments = set(OperationId::PaymentRecord);
    for module in [
        Module::Accounts,
        Module::Invoices,
        Module::Jobs,
        Module::CreditNotes,
        Module::Refunds,
    ] {
        assert!(payments.contains(&module), "{module:?}");
    }
    let refund = set(OperationId::RefundRecord);
    for module in [Module::Accounts, Module::CreditNotes, Module::Invoices] {
        assert!(refund.contains(&module), "{module:?}");
    }
    assert!(set(OperationId::SettingsSetBaseCurrency).contains(&Module::Rates));
    assert!(set(OperationId::BatchInvoiceCommit).contains(&Module::Jobs));
}
