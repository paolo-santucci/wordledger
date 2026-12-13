use serde::Serialize;
use serde::de::DeserializeOwned;

use super::*;

/// The stored code is also the serialized form.
fn assert_set<T>(codes: &[(&str, T)])
where
    T: CodeSet + PartialEq + std::fmt::Debug + Serialize + DeserializeOwned,
{
    for &(raw, expected) in codes {
        let coded = Coded::<T>::from_stored(raw);
        assert_eq!(coded.require_known(), Ok(expected), "{raw}");
        assert_eq!(coded.as_stored(), raw);
        let json = format!("\"{raw}\"");
        assert_eq!(serde_json::to_string(&expected).ok(), Some(json.clone()));
        assert_eq!(serde_json::from_str::<T>(&json).ok(), Some(expected));
    }
    let unknown = Coded::<T>::from_stored("Legacy code");
    assert!(unknown.needs_review());
    assert_eq!(unknown.as_stored(), "Legacy code");
}

#[test]
fn party_quote_and_pricing_codes_round_trip() {
    assert_set(&[
        ("client", PartyKind::Client),
        ("prospect", PartyKind::Prospect),
    ]);
    assert_set(&[
        ("unknown", QuoteStatus::Unknown),
        ("received", QuoteStatus::Received),
        ("corrected", QuoteStatus::Corrected),
        ("accepted", QuoteStatus::Accepted),
        ("rejected", QuoteStatus::Rejected),
    ]);
    assert_set(&[
        ("per_unit", PricingMode::PerUnit),
        ("flat", PricingMode::Flat),
        ("free", PricingMode::Free),
    ]);
    assert_set(&[
        ("client", PriceSource::Client),
        ("general", PriceSource::General),
        ("manual", PriceSource::Manual),
        ("none", PriceSource::None),
        ("legacy", PriceSource::Legacy),
    ]);
    assert_set(&[
        ("words", UnitKind::Words),
        ("hours", UnitKind::Hours),
        ("pages", UnitKind::Pages),
        ("flat", UnitKind::Flat),
        ("custom", UnitKind::Custom),
    ]);
}

#[test]
fn workflow_fee_history_and_channel_codes_round_trip() {
    assert_set(&[
        ("project", WorkflowMode::Project),
        ("independent", WorkflowMode::Independent),
        ("mixed", WorkflowMode::Mixed),
    ]);
    assert_set(&[
        ("job", MinimumFeeScope::Job),
        ("invoice", MinimumFeeScope::Invoice),
    ]);
    assert_set(&[
        ("monthly", InvoicePeriod::Monthly),
        ("quarterly", InvoicePeriod::Quarterly),
        ("yearly", InvoicePeriod::Yearly),
    ]);
    assert_set(&[
        ("note", HistoryKind::Note),
        ("follow_up", HistoryKind::FollowUp),
    ]);
    assert_set(&[("email", ChannelKind::Email), ("phone", ChannelKind::Phone)]);
}

#[test]
fn a_delivered_job_is_completed_work() {
    assert_set(&[
        ("open", WorkStatus::Open),
        ("completed", WorkStatus::Completed),
        ("cancelled", WorkStatus::Cancelled),
    ]);
    assert_set(&[("delivered", JobStatus::Delivered)]);
    for (job, work) in [
        (JobStatus::Open, WorkStatus::Open),
        (JobStatus::Delivered, WorkStatus::Completed),
        (JobStatus::Cancelled, WorkStatus::Cancelled),
    ] {
        assert_eq!(WorkStatus::from(job), work);
    }
}
