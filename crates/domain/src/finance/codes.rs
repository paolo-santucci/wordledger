//! The stored code sets of the financial tables. A value outside its set is
//! kept as written and flagged for review through [`crate::Coded`].

use serde::{Deserialize, Serialize};

use crate::CodeSet;

code_set!(DocumentKind { Invoice => "invoice", CreditNote => "credit_note" });
code_set!(DocumentStatus { Draft => "draft", Issued => "issued", Void => "void" });
code_set!(CreditScopeKind { Remainder => "remainder", Lines => "lines" });
code_set!(ComponentKind {
    MinimumFee => "minimum_fee",
    Discount => "discount",
    Markup => "markup",
    Adjustment => "adjustment",
    Expense => "expense",
    Tax => "tax"
});
code_set!(Completeness { Complete => "complete", NetOnly => "net_only" });
code_set!(RateDirection { BasePerUnit => "base_per_unit" });
code_set!(RateSource { Entered => "entered", Catalogue => "catalogue" });
code_set!(ResetPeriod { Never => "never", Yearly => "yearly", Monthly => "monthly" });
code_set!(
    /// `legacy` is a number preserved from the TO3000 import: it counts as
    /// taken, but no sequence produced it.
    NumberOrigin { Issued => "issued", Legacy => "legacy" }
);
code_set!(SettlementKind {
    PaymentAllocation => "payment_allocation",
    RefundAllocation => "refund_allocation",
    CreditReduction => "credit_reduction",
    WriteOff => "write_off",
    Rounding => "rounding",
    LegacyPhantom => "legacy_phantom"
});
code_set!(DifferenceKind {
    RealizedFx => "realized_fx",
    RoundingResidual => "rounding_residual",
    NoDifference => "none"
});
code_set!(LegRole { Target => "target", Source => "source" });
code_set!(ReversalCause { Reversal => "reversal", CreditVoid => "credit_void" });
code_set!(BatchKind { InvoiceDrafts => "invoice_drafts", Payments => "payments" });
code_set!(BatchStatus { Running => "running", Finished => "finished" });
code_set!(BatchItemStatus {
    Pending => "pending",
    Applied => "applied",
    Failed => "failed",
    Excluded => "excluded"
});
