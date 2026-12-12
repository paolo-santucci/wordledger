//! CRM and pricing requests, views and traits of SP-spec 5.1.6 and 5.1.7.

use std::collections::HashSet;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use wl_backend_api::{
    Amount, ClientPatch, ClientView, Coded, ContactPatch, CopyPrices, CrmBackend, FieldId, Fields,
    HistoryPatch, ItemPreview, ItemPricing, NewClient, NewContact, NewHistoryEntry, NewPrice,
    NewService, NewServiceGroup, NewUnit, NewUnitRatio, OperationId, PartyKind, PriceKey,
    PricePatch, PriceResolution, PricingBackend, PricingMode, PricingView, ResolutionSource,
    Serialize, ServiceGroupPatch, ServicePatch, UnitPatch, UnitRatioPatch,
};

const ID: &str = "0123456789abcdef0123456789abcdef";

fn money() -> Value {
    json!({"currency": "EUR", "amount": "25.00"})
}

fn channels(value: &str) -> Value {
    json!([{"value": value, "label": "work", "primary": true}])
}

fn client_fields() -> Value {
    json!({
        "name": "Client",
        "company": "Company",
        "salutation": "Dr",
        "address": "Street 1",
        "country": "IT",
        "website": "https://example.test",
        "application_info": "portal",
        "vat_id": "IT00000000000",
        "tax_code": "CODE",
        "categories": ["legal"],
        "notes": "note",
        "locale": "it",
        "emails": channels("a@example.test"),
        "phones": channels("+39 000"),
        "currency": "EUR",
        "minimum_fee": {"amount": money(), "scope": "job"},
        "invoice_threshold": money(),
        "invoice_period": "monthly",
        "payment_terms_days": 30,
    })
}

fn with(mut object: Value, more: Value) -> Value {
    let fields = more.as_object().expect("object").clone();
    object.as_object_mut().expect("object").extend(fields);
    object
}

fn contact_fields() -> Value {
    json!({
        "salutation": "Ms",
        "name": "Contact",
        "role": "PM",
        "notes": "note",
        "emails": channels("b@example.test"),
        "phones": channels("+39 001"),
    })
}

fn pricing() -> Value {
    json!({
        "mode": "per_unit",
        "unit": ID,
        "quantity": "100",
        "conversion": {"ratio": ID, "source_quantity": "25000"},
        "rate": {"manual": "0.085"},
    })
}

/// Parses `request` and checks that it writes back unchanged and that a field
/// no request has, such as a caller identity, is refused.
fn parse<T: DeserializeOwned + Serialize>(request: &Value) -> T {
    let parsed: T = serde_json::from_value(request.clone()).expect("a valid request");
    assert_eq!(&serde_json::to_value(&parsed).expect("json"), request);
    for unknown in ["actor", "caller", "interface", "unknown"] {
        let extended = with(request.clone(), json!({ unknown: "cli" }));
        assert!(serde_json::from_value::<T>(extended).is_err(), "{unknown}");
    }
    parsed
}

fn assert_reports(fields: &[FieldId], expected: &[FieldId], operation: OperationId) {
    let reported: HashSet<_> = fields.iter().copied().collect();
    assert_eq!(
        reported.len(),
        fields.len(),
        "{}: repeated",
        operation.code()
    );
    let expected: HashSet<_> = expected.iter().copied().collect();
    assert_eq!(reported, expected, "{}", operation.code());
}

fn reports_all<T>(operation: OperationId, request: Value)
where
    T: DeserializeOwned + Serialize + Fields,
{
    let fields = parse::<T>(&request).fields();
    assert_reports(&fields, operation.spec().cli_fields, operation);
}

#[test]
fn a_full_crm_request_reports_every_writable_field() {
    use OperationId as Op;
    let new_client = with(client_fields(), json!({"kind": "prospect"}));
    reports_all::<NewClient>(Op::ClientCreate, new_client);
    let patch = with(client_fields(), json!({"pm_contact": ID}));
    reports_all::<ClientPatch>(Op::ClientUpdate, patch);
    let new_contact = with(contact_fields(), json!({"client": ID}));
    reports_all::<NewContact>(Op::ContactCreate, new_contact);
    reports_all::<ContactPatch>(Op::ContactUpdate, contact_fields());
    let entry = json!({
        "client": ID, "kind": "follow_up", "occurred_on": "2026-12-12",
        "text": "call", "due_on": "2026-12-20",
    });
    reports_all::<NewHistoryEntry>(Op::HistoryCreate, entry);
    let patch = json!({
        "occurred_on": "2026-12-12", "text": "call", "due_on": "2026-12-20", "done": true,
    });
    reports_all::<HistoryPatch>(Op::HistoryUpdate, patch);
}

#[test]
fn a_full_catalogue_request_reports_every_writable_field() {
    use OperationId as Op;
    let group = json!({"parent": ID, "name": "Translation"});
    reports_all::<NewServiceGroup>(Op::ServiceGroupCreate, group.clone());
    reports_all::<ServiceGroupPatch>(Op::ServiceGroupUpdate, group);
    let service = json!({
        "group": ID, "name": "Legal", "service_type": "translation",
        "source_language": "en-GB", "target_language": "it",
    });
    reports_all::<NewService>(Op::ServiceCreate, service.clone());
    reports_all::<ServicePatch>(Op::ServiceUpdate, service);
    let unit = json!({"kind": "words", "name": "word"});
    reports_all::<NewUnit>(Op::UnitCreate, unit.clone());
    reports_all::<UnitPatch>(Op::UnitUpdate, unit);
    let ratio = json!({"from": ID, "to": ID, "ratio": "0.004"});
    reports_all::<NewUnitRatio>(Op::RatioCreate, ratio.clone());
    reports_all::<UnitRatioPatch>(Op::RatioUpdate, ratio);
    let price = json!({
        "client": ID, "service": ID, "unit": ID, "currency": "EUR", "unit_price": "0.085000",
    });
    reports_all::<NewPrice>(Op::PriceCreate, price);
    reports_all::<PricePatch>(Op::PriceUpdate, json!({"unit_price": "0.09"}));
    let copy = json!({"client": ID, "sources": [ID]});
    reports_all::<CopyPrices>(Op::PriceCopyToClient, copy);
}

#[test]
fn a_pure_pricing_request_writes_no_field() {
    let key = json!({"client": ID, "service": ID, "unit": ID, "currency": "EUR"});
    reports_all::<PriceKey>(OperationId::PriceResolve, key);
    let preview = json!({"client": ID, "currency": "EUR", "service": ID, "pricing": pricing()});
    reports_all::<ItemPreview>(OperationId::PricePreviewItem, preview);
}

fn fields_of<T: DeserializeOwned + Fields>(request: Value) -> Vec<FieldId> {
    serde_json::from_value::<T>(request)
        .expect("patch")
        .fields()
}

#[test]
fn a_kept_field_is_not_reported() {
    assert!(fields_of::<ClientPatch>(json!({})).is_empty());
    assert!(fields_of::<ContactPatch>(json!({})).is_empty());
    assert!(fields_of::<HistoryPatch>(json!({})).is_empty());
    assert!(fields_of::<ServiceGroupPatch>(json!({})).is_empty());
    assert!(fields_of::<ServicePatch>(json!({})).is_empty());
    assert!(fields_of::<UnitPatch>(json!({})).is_empty());
    assert!(fields_of::<UnitRatioPatch>(json!({})).is_empty());
    assert!(fields_of::<PricePatch>(json!({})).is_empty());
    let name_only = fields_of::<ClientPatch>(json!({"name": "New"}));
    assert_eq!(name_only, [FieldId::ClientName]);
}

#[test]
fn a_cleared_field_is_reported() {
    use FieldId::*;
    let cleared = json!({
        "company": null, "salutation": null, "address": null, "country": null,
        "website": null, "application_info": null, "vat_id": null, "tax_code": null,
        "notes": null, "locale": null, "pm_contact": null, "minimum_fee": null,
        "invoice_threshold": null, "invoice_period": null, "payment_terms_days": null,
    });
    let expected = [
        ClientCompany,
        ClientSalutation,
        ClientAddress,
        ClientCountry,
        ClientWebsite,
        ClientApplicationInfo,
        ClientVatId,
        ClientTaxCode,
        ClientNotes,
        ClientLocale,
        ClientPmContact,
        ClientMinimumFee,
        ClientInvoiceThreshold,
        ClientInvoicePeriod,
        ClientPaymentTerms,
    ];
    let patch: ClientPatch = parse(&cleared);
    assert_reports(&patch.fields(), &expected, OperationId::ClientUpdate);

    let contact: ContactPatch =
        parse_patch(json!({"salutation": null, "role": null, "notes": null}));
    assert_eq!(
        contact.fields(),
        [ContactSalutation, ContactRole, ContactNotes]
    );
    let history: HistoryPatch = parse_patch(json!({"due_on": null}));
    assert_eq!(history.fields(), [HistoryDueOn]);
    let group: ServiceGroupPatch = parse_patch(json!({"parent": null}));
    assert_eq!(group.fields(), [ServiceGroupParent]);
    let languages = json!({"source_language": null, "target_language": null});
    let service: ServicePatch = parse_patch(languages);
    let expected = [ServiceSourceLanguage, ServiceTargetLanguage];
    assert_eq!(service.fields(), expected);
}

fn parse_patch<T: DeserializeOwned>(patch: Value) -> T {
    serde_json::from_value(patch).expect("patch")
}

#[test]
fn an_empty_create_list_is_not_a_written_field() {
    let client: NewClient = parse_patch(json!({"kind": "client", "name": "A"}));
    assert_eq!(client.fields(), [FieldId::ClientKind, FieldId::ClientName]);
    assert_eq!(client.kind, PartyKind::Client);
}

#[test]
fn money_and_prices_are_text_never_numbers() {
    let amount: Amount = parse(&money());
    assert_eq!(amount.amount, "25.00");
    let number = json!({"currency": "EUR", "amount": 25});
    assert!(serde_json::from_value::<Amount>(number).is_err());
    let number = json!({"unit_price": 0.085});
    assert!(serde_json::from_value::<PricePatch>(number).is_err());
    let number = json!({"mode": "flat", "rate": {"manual": 10}});
    assert!(serde_json::from_value::<ItemPricing>(number).is_err());
}

#[test]
fn item_pricing_resolves_unless_a_rate_is_stated() {
    let free: ItemPricing = parse_patch(json!({"mode": "free"}));
    let resolve: ItemPricing = parse_patch(json!({"mode": "free", "rate": "resolve"}));
    assert_eq!(free, resolve);
    assert_eq!(free.mode, PricingMode::Free);
    parse::<ItemPricing>(&pricing());
    let mut nested = pricing();
    nested["conversion"]["actor"] = json!("cli");
    assert!(serde_json::from_value::<ItemPricing>(nested).is_err());
}

#[test]
fn a_pricing_view_states_money_as_currency_and_amount() {
    let view = PricingView {
        mode: Coded {
            value: Some(PricingMode::Flat),
            code: "flat".to_owned(),
            needs_review: false,
        },
        currency: "EUR".to_owned(),
        quantity: "1".to_owned(),
        unit: None,
        conversion: None,
        rate: Some("25".to_owned()),
        price_source: Coded {
            value: None,
            code: "imported".to_owned(),
            needs_review: true,
        },
        price: None,
        minimum_fee_applied: None,
        total: Amount {
            currency: "EUR".to_owned(),
            amount: "25.00".to_owned(),
        },
    };
    let json = serde_json::to_value(&view).expect("json");
    assert_eq!(json["total"], money());
    assert_eq!(json["mode"]["value"], "flat");

    let none = PriceResolution {
        source: ResolutionSource::None,
        price: None,
    };
    let json = serde_json::to_value(none).expect("json");
    assert_eq!(json, json!({"source": "none", "price": null}));
}

/// Both traits are usable behind a pointer, and views are serializable.
#[test]
fn the_traits_are_object_safe() {
    fn serializable<T: Serialize>() {}
    fn object(_: Option<&dyn CrmBackend>, _: Option<&dyn PricingBackend>) {}
    object(None, None);
    serializable::<ClientView>();
}

/// Each trait method names its operation; together they name every CRM and
/// pricing row of the registry exactly once.
#[test]
fn every_crm_and_pricing_operation_has_one_method() {
    let position = |wanted| {
        let found = OperationId::ALL.iter().position(|op| *op == wanted);
        found.expect("registered")
    };
    let first = position(OperationId::ClientList);
    let last = position(OperationId::PriceCopyToClient);
    let sources = [
        include_str!("../src/crm.rs"),
        include_str!("../src/pricing.rs"),
    ]
    .concat();
    let named: Vec<&str> = sources
        .lines()
        .filter_map(|line| line.trim().strip_prefix("/// `OperationId::"))
        .filter_map(|rest| rest.split_once('`').map(|(name, _)| name))
        .collect();
    let mut expected: Vec<String> = OperationId::ALL[first..=last]
        .iter()
        .map(|op| format!("{op:?}"))
        .collect();
    let mut named: Vec<String> = named.into_iter().map(str::to_owned).collect();
    expected.sort();
    named.sort();
    assert_eq!(named, expected);
}
