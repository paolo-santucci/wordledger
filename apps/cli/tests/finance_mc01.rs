//! MC-01 of SP-spec M4 4.3 through commands of the real binary. Every figure is
//! compared with the hand-written oracle `tests/fixtures/financial/mc01.json`.
//!
//! Current views count a settlement only from its effective date (ALG-8), so the
//! script runs two years before the dates of the oracle: each "2027-" of the
//! file, dates and document numbers alike, reads "2025-". No amount changes.

mod finance_profile;

use std::collections::BTreeMap;

use finance_profile::{Profile, movement, revision, rows, text, to_invoice};
use serde_json::{Map, Value, json};
use wl_backend_api::{Execution, NewUnit, Outcome, PricingBackend, UserConfirmed};

const ORACLE: &str = include_str!("../../../tests/fixtures/financial/mc01.json");

/// The unit of the per-word job: its CLI command is not under test here.
fn word_unit(profile: &Profile) -> String {
    let request: NewUnit =
        serde_json::from_value(json!({"kind": "words", "name": "Synthetic word"})).unwrap();
    let execution = Execution::Owner(UserConfirmed::by_owner());
    let created = profile.gui.create_unit(&request, None, execution);
    let Ok(Outcome::Applied(unit)) = created else {
        panic!("no unit: {created:?}");
    };
    text(&serde_json::to_value(unit.id).unwrap())
}

/// The amount of a money value, or of an available one.
fn amount(value: &Value) -> Value {
    let money = match value["state"].as_str() {
        Some(state) => {
            assert_eq!(state, "available", "{value}");
            &value["value"]
        }
        None => value,
    };
    json!(text(&money["amount"]))
}

/// The leg of a settlement on a record of `kind`.
fn leg<'a>(settlement: &'a Value, kind: &str) -> &'a Value {
    let legs = settlement["legs"].as_array().unwrap();
    let found = legs.iter().find(|leg| leg["record"]["kind"] == kind);
    found.unwrap_or_else(|| panic!("no {kind} leg: {settlement}"))
}

/// The settlement of a movement on the document `id`.
fn on<'a>(settlements: &'a Value, id: &str) -> &'a Value {
    let found = settlements.as_array().unwrap().iter().find(|settlement| {
        let legs = settlement["legs"].as_array().unwrap();
        legs.iter().any(|leg| leg["record"]["id"] == id)
    });
    found.unwrap_or_else(|| panic!("nothing on {id}: {settlements}"))
}

fn negated(value: Value) -> Value {
    let text = text(&value);
    match text.strip_prefix('-') {
        Some(positive) => json!(positive),
        None => json!(format!("-{text}")),
    }
}

struct Run {
    profile: Profile,
    client: String,
    /// Invoice ids by the reference of the oracle.
    invoices: BTreeMap<String, String>,
}

impl Run {
    fn show(&self, noun: &str, id: &str) -> Value {
        self.profile.answer(&[noun, "show", id])
    }

    fn invoice(&self, reference: &str) -> Value {
        self.show("invoices", &self.invoices[reference])
    }

    /// The fields of an invoice balance that `expected` names.
    fn state(&self, reference: &str, expected: &Value) -> Value {
        let invoice = self.invoice(reference);
        let fields = expected.as_object().unwrap().keys().filter_map(|field| {
            let value = match field.as_str() {
                "settlement" => invoice["settlement"].clone(),
                "invoice_share" | "payment_share" | "realized_fx" => return None,
                "paid"
                | "outstanding"
                | "credited_reduction"
                | "refundable_credit"
                | "historical_base_remaining" => amount(&invoice["balance"][field]),
                other => panic!("unmapped balance field {other}"),
            };
            Some((field.clone(), value))
        });
        Value::Object(fields.collect())
    }

    /// The shares, the difference and the balance after one allocation.
    fn allocated(&self, settlement: &Value, reference: &str, expected: &Value) -> Value {
        let mut actual = self.state(reference, expected);
        actual["invoice_share"] = amount(&leg(settlement, "invoice")["posted_share"]);
        actual["payment_share"] = amount(&leg(settlement, "payment")["posted_share"]);
        actual["realized_fx"] = amount(&settlement["posted_difference"]);
        actual
    }

    fn account(&self, as_of: &str) -> Value {
        let account = self
            .profile
            .answer(&["account", "show", &self.client, "--as-of", as_of]);
        let balances = account["balances"].as_array().unwrap();
        assert_eq!(balances.len(), 1, "{account}");
        balances[0].clone()
    }

    fn issue(&mut self, reference: &str, draft: &Value, step: &Value) -> Value {
        let (day, rate) = (text(&step["issue_on"]), text(&step["rate"]));
        let issued = self.profile.issue(draft, &day, Some(&rate));
        self.invoices
            .insert(reference.to_owned(), text(&issued["id"]));
        issued
    }
}

/// The values of an issued invoice that `expected` names.
fn issued(invoice: &Value, expected: &Value) -> Value {
    let totals = &invoice["totals"];
    let fields = expected.as_object().unwrap().keys().map(|field| {
        let value = match field.as_str() {
            "number" | "due_on" => invoice[field].clone(),
            "base_total" => amount(&invoice["base_total"]),
            "discount" => amount(&totals["components"][0]["amount"]),
            _ => amount(&totals[field]),
        };
        (field.clone(), value)
    });
    Value::Object(fields.collect())
}

/// The quote of the script, accepted, converted and completed; the job ids by
/// their reference.
fn converted_jobs(run: &Run, quote: &Value) -> BTreeMap<String, String> {
    let unit = word_unit(&run.profile);
    let inputs = quote["jobs"].as_array().unwrap();
    let items: Vec<Value> = inputs
        .iter()
        .map(|job| {
            let pricing = match job.get("unit") {
                Some(_) => json!({
                    "mode": "per_unit", "unit": unit, "quantity": job["quantity"],
                    "rate": {"manual": job["rate"]},
                }),
                None => json!({"mode": "flat", "rate": {"manual": job["amount"]}}),
            };
            json!({"name": job["ref"], "pricing": pricing})
        })
        .collect();
    let profile = &run.profile;
    let request = profile.input(
        "quote",
        &json!({
            "client": run.client, "title": "Synthetic quote",
            "currency": quote["currency"], "items": items,
        }),
    );
    let created = profile.answer(&["quotes", "create", "--input", &request]);
    let id = text(&created["id"]);
    let at = revision(&created);
    let accepted = profile.answer(&["quotes", "accept", &id, "--expected-revision", &at]);
    let target = profile.input("target", &json!("independent"));
    let at = revision(&accepted);
    let converted = profile.answer(&[
        "quotes",
        "convert",
        &id,
        "--expected-revision",
        &at,
        "--input",
        &target,
    ]);
    let jobs = converted["jobs"].as_array().unwrap();
    assert_eq!(jobs.len(), inputs.len(), "{converted}");
    inputs
        .iter()
        .zip(jobs)
        .map(|(input, job)| {
            let job = text(job);
            profile.complete(&job);
            (text(&input["ref"]), job)
        })
        .collect()
}

#[test]
fn mc_01_through_the_cli_equals_the_oracle() {
    let oracle: Value = serde_json::from_str(&ORACLE.replace("2027-", "2025-")).unwrap();
    let inputs = &oracle["MC-01"]["inputs"];
    let expected = &oracle["MC-01"]["expected"];
    let steps: BTreeMap<String, &Value> = inputs["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|step| (text(&step["id"]), step))
        .collect();
    let profile = Profile::new();
    let request = profile.input(
        "client",
        &json!({
            "kind": "client", "name": inputs["client"]["name"],
            "currency": inputs["client"]["currency"],
            "payment_terms_days": inputs["client"]["payment_terms_days"],
        }),
    );
    let client = text(&profile.answer(&["clients", "create", "--input", &request])["id"]);
    let mut run = Run {
        profile,
        client,
        invoices: BTreeMap::new(),
    };
    let client = run.client.clone();
    let mut settlement_refs: BTreeMap<String, &str> = BTreeMap::new();

    // accept
    let jobs = converted_jobs(&run, &inputs["quote"]);
    let billable = run
        .profile
        .answer(&["invoices", "billable", "--client", &client]);
    let mut eligible: Vec<&String> = jobs
        .iter()
        .filter(|(_, job)| rows(&billable).iter().any(|row| row["job"] == job.as_str()))
        .map(|(reference, _)| reference)
        .collect();
    eligible.sort();
    assert_eq!(rows(&billable).len(), eligible.len(), "{billable}");
    assert_eq!(
        json!({"jobs": eligible}),
        expected["accept"]["eligible_jobs"]
    );

    // issue_a, issue_b
    let mut drafts = BTreeMap::new();
    for id in ["issue_a", "issue_b"] {
        let step = steps[id];
        let chosen: Vec<&str> = step["jobs"]
            .as_array()
            .unwrap()
            .iter()
            .map(|job| jobs[&text(job)].as_str())
            .collect();
        let components: Vec<Value> = step["components"]
            .as_array()
            .unwrap()
            .iter()
            .map(|component| {
                json!({
                    "kind": component["kind"], "label": component["label"],
                    "value": {"percent": component["percent"]}, "taxable": false,
                })
            })
            .collect();
        let draft = run
            .profile
            .draft(&client, "USD", &chosen, Value::Array(components));
        drafts.insert(id, draft);
    }
    let mut lines_of_a = Value::Null;
    for id in ["issue_a", "issue_b"] {
        let reference = text(&steps[id]["ref"]);
        let invoice = run.issue(&reference, &drafts[id], steps[id]);
        assert_eq!(issued(&invoice, &expected[id]), expected[id], "{id}");
        if reference == "A" {
            lines_of_a = invoice["lines"].clone();
        }
    }
    let (a, b) = (run.invoices["A"].clone(), run.invoices["B"].clone());

    // pay_1, pay_2
    let mut payments = BTreeMap::new();
    for id in ["pay_1", "pay_2"] {
        let step = steps[id];
        let allocations: Vec<Value> = step["allocations"]
            .as_array()
            .unwrap()
            .iter()
            .map(|allocation| {
                let invoice = &run.invoices[&text(&allocation["invoice"])];
                to_invoice(invoice, &text(&allocation["amount"]))
            })
            .collect();
        let date = text(&step["date"]);
        let mut request = movement(
            &client,
            "USD",
            &date,
            &text(&step["gross"]),
            Some(&text(&step["rate"])),
            Value::Array(allocations),
        );
        if let Some(fee) = step.get("fee") {
            request["fee"] = json!({
                "currency": fee["currency"], "amount": fee["amount"], "fee_on": date,
                "rate": {"rate": fee["rate"], "rate_on": date},
            });
        }
        let input = run.profile.input(id, &request);
        let paid = run
            .profile
            .confirmed(&["payments", "record", "--input", &input]);
        let expected = &expected[id];
        let mut actual = json!({
            "base_gross": amount(&paid["base_gross"]),
            "unallocated": amount(&paid["row"]["unallocated"]),
        });
        if step.get("fee").is_some() {
            actual["fee"] = amount(&paid["fee"]["amount"]);
            actual["fee_base"] = amount(&paid["fee"]["base"]);
            actual["net"] = amount(&paid["row"]["net"]);
        }
        for allocation in step["allocations"].as_array().unwrap() {
            let reference = text(&allocation["invoice"]);
            let settlement = on(&paid["settlements"], &run.invoices[&reference]);
            settlement_refs.insert(text(&settlement["id"]), id);
            actual[&reference] = run.allocated(settlement, &reference, &expected[&reference]);
        }
        assert_eq!(&actual, expected, "{id}");
        payments.insert(id, paid);
    }

    // credit
    let step = steps["credit"];
    let lines: Vec<Value> = step["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            let job = jobs[&text(&line["ref"])].as_str();
            let found = lines_of_a.as_array().unwrap().iter();
            let invoiced = found
                .clone()
                .find(|invoiced| invoiced["job"] == job)
                .unwrap();
            json!({"invoice_line": invoiced["id"], "amount": line["amount"]})
        })
        .collect();
    let request = run
        .profile
        .input("credit", &json!({"invoice": a, "scope": {"lines": lines}}));
    let draft = run
        .profile
        .answer(&["credit-notes", "draft", "create", "--input", &request]);
    let note = text(&draft["row"]["id"]["id"]);
    let at = revision(&draft["row"]);
    let note_issued_on = text(&step["issue_on"]);
    let credited = run.profile.confirmed(&[
        "credit-notes",
        "issue",
        &note,
        "--expected-revision",
        &at,
        "--issue-on",
        &note_issued_on,
        "--ordinary-pdf",
        "--language",
        "en",
    ]);
    let reduction = run.show(
        "settlements",
        &text(&credited["reduction_settlement"]["id"]),
    );
    let expected_credit = &expected["credit"];
    let actual = json!({
        "number": credited["number"],
        "net": amount(&credited["totals"]["net"]),
        "tax_total": amount(&credited["totals"]["tax_total"]),
        "total": amount(&credited["totals"]["total"]),
        "base_total": amount(&credited["base_total"]),
        "reduction": amount(&credited["row"]["reduction"]),
        "refundable": amount(&credited["row"]["refundable"]),
        "unrefunded": amount(&credited["row"]["unrefunded"]),
        "reduction_invoice_share": amount(&leg(&reduction, "invoice")["posted_share"]),
        "reduction_credit_share": amount(&leg(&reduction, "credit_note")["posted_share"]),
        "rounding_residual": amount(&reduction["posted_difference"]),
        "A": run.state("A", &expected_credit["A"]),
    });
    assert_eq!(&actual, expected_credit, "credit");

    // refund
    let step = steps["refund"];
    let date = text(&step["date"]);
    let allocations = json!([{
        "document": {"credit_note": note},
        "document_amount": step["allocations"][0]["amount"],
    }]);
    let request = movement(
        &client,
        "USD",
        &date,
        &text(&step["gross"]),
        Some(&text(&step["rate"])),
        allocations,
    );
    let input = run.profile.input("refund", &request);
    let refunded = run
        .profile
        .confirmed(&["refunds", "record", "--input", &input]);
    let settlement = &refunded["settlements"][0];
    settlement_refs.insert(text(&settlement["id"]), "refund");
    let actual = json!({
        "base_gross": amount(&refunded["base_gross"]),
        "credit_share": amount(&leg(settlement, "credit_note")["posted_share"]),
        "realized_fx": amount(&settlement["posted_difference"]),
        "unrefunded": amount(&run.show("credit-notes", &note)["row"]["unrefunded"]),
        "credit_base_remaining": amount(&run.account(&date)["base_unrefunded_credit"]),
    });
    assert_eq!(actual, expected["refund"], "refund");

    // reverse_b
    let step = steps["reverse_b"];
    let settlement = on(&payments["pay_1"]["settlements"], &b).clone();
    let id = text(&settlement["id"]);
    let at = revision(&run.invoice("B"));
    let (date, reason) = (text(&step["date"]), text(&step["reason"]));
    let reversed = run.profile.confirmed(&[
        "settlements",
        "reverse",
        &id,
        "--expected-revision",
        &at,
        "--effective-on",
        &date,
        "--reason",
        &reason,
    ]);
    let period = [
        "--from",
        &text(&inputs["reads"]["from"]),
        "--to",
        &text(&inputs["reads"]["to"]),
    ];
    let fx = run
        .profile
        .answer(&[&["finance", "fx"][..], &period].concat());
    let undone = rows(&fx)
        .iter()
        .find(|row| row["cause"] == "reversal")
        .unwrap_or_else(|| panic!("no reversal: {fx}"));
    let payment = text(&payments["pay_1"]["row"]["id"]["id"]);
    let expected_reversal = &expected["reverse_b"];
    let actual = json!({
        "invoice_delta": negated(amount(&leg(&reversed, "invoice")["posted_share"])),
        "payment_delta": negated(amount(&leg(&reversed, "payment")["posted_share"])),
        "fx_delta": amount(&undone["amount"]),
        "unallocated": amount(&run.show("payments", &payment)["row"]["unallocated"]),
        "B": run.state("B", &expected_reversal["B"]),
    });
    assert_eq!(&actual, expected_reversal, "reverse_b");

    // void_b
    let step = steps["void_b"];
    let at = revision(&run.invoice("B"));
    let (date, reason) = (text(&step["date"]), text(&step["reason"]));
    let void = [
        "invoices",
        "void",
        &b,
        "--expected-revision",
        &at,
        "--voided-on",
        &date,
        "--reason",
        &reason,
    ];
    let plan = run.profile.answer(&[&void[..], &["--dry-run"]].concat());
    let preview = &plan["planned"]["financial"]["invoice_void"];
    let token = text(&plan["planned"]["token"]);
    let voided = run
        .profile
        .answer(&[&void[..], &["--confirm", &token]].concat());
    let released = preview["released_jobs"].as_array().unwrap();
    let released: Vec<&String> = jobs
        .iter()
        .filter(|(_, job)| released.iter().any(|id| id == job.as_str()))
        .map(|(reference, _)| reference)
        .collect();
    let actual = json!({
        "status": voided["applied"]["status"],
        "retained_number": voided["applied"]["number"],
        "released_jobs": released,
        "turnover_removed": amount(&preview["turnover_removed"]),
        "base_removed": amount(&preview["base_removed"]),
    });
    assert_eq!(actual, expected["void_b"], "void_b");

    // correct_b
    let at = revision(&run.invoice("B"));
    let draft = run
        .profile
        .answer(&["invoices", "correct", &b, "--expected-revision", &at]);
    let corrected = run.issue("C", &draft, steps["correct_b"]);
    assert_eq!(
        issued(&corrected, &expected["correct_b"]),
        expected["correct_b"],
        "correct_b"
    );
    let c = run.invoices["C"].clone();

    // allocate_c
    let step = steps["allocate_c"];
    let at = revision(&run.show("payments", &payment)["row"]);
    let allocations = json!([to_invoice(&c, &text(&step["amount"]))]);
    let input = run.profile.input("allocate", &allocations);
    let allocated = run.profile.confirmed(&[
        "payments",
        "allocate",
        &payment,
        "--expected-revision",
        &at,
        "--input",
        &input,
    ]);
    let settlement = &allocated[0];
    settlement_refs.insert(text(&settlement["id"]), "allocate_c");
    let expected_c = &expected["allocate_c"];
    let mut actual = run.allocated(settlement, "C", &expected_c["C"]);
    let shares: Map<String, Value> = ["invoice_share", "payment_share", "realized_fx"]
        .into_iter()
        .map(|field| {
            let value = actual.as_object_mut().unwrap().remove(field).unwrap();
            (field.to_owned(), value)
        })
        .collect();
    let mut posted = Value::Object(shares);
    posted["C"] = actual;
    posted["effective_on"] = settlement["effective_on"].clone();
    posted["unallocated"] = amount(&run.show("payments", &payment)["row"]["unallocated"]);
    assert_eq!(&posted, expected_c, "allocate_c");

    // valuation_rate
    let step = steps["valuation_rate"];
    let (rate, date) = (text(&step["rate"]), text(&step["date"]));
    run.profile.confirmed(&[
        "rates",
        "add",
        "--currency",
        "USD",
        "--rate",
        &rate,
        "--rate-on",
        &date,
    ]);

    // End state.
    let as_of = text(&inputs["reads"]["as_of"]);
    let balance = run.account(&as_of);
    let mut actual = Map::new();
    for field in expected["account"].as_object().unwrap().keys() {
        let value = match field.as_str() {
            "currency" | "complete" => balance[field].clone(),
            _ => amount(&balance[field]),
        };
        actual.insert(field.clone(), value);
    }
    assert_eq!(Value::Object(actual), expected["account"], "account");

    let summary = run
        .profile
        .answer(&[&["finance", "summary", "--client", &client][..], &period].concat());
    let mut actual = Map::new();
    for (field, wanted) in expected["summary"].as_object().unwrap() {
        let figure = &summary[field];
        let value = match wanted {
            Value::Bool(_) => figure.clone(),
            Value::String(_) => amount(&figure["base"]),
            _ if wanted.get("currency").is_some() => {
                let native = figure["by_currency"].as_array().unwrap();
                assert_eq!(native.len(), 1, "{field}: {figure}");
                json!({
                    "currency": native[0]["currency"],
                    "amount": native[0]["amount"],
                    "base": amount(&figure["base"]),
                })
            }
            _ => json!({"base": amount(&figure["base"])}),
        };
        actual.insert(field.clone(), value);
    }
    assert_eq!(Value::Object(actual), expected["summary"], "summary");

    let references: BTreeMap<&str, &str> = run
        .invoices
        .iter()
        .map(|(reference, id)| (id.as_str(), reference.as_str()))
        .chain([(note.as_str(), "CN")])
        .collect();
    let fx = run
        .profile
        .answer(&[&["finance", "fx"][..], &period].concat());
    let mut actual: Vec<Value> = rows(&fx)
        .iter()
        .map(|row| {
            let step = match row["cause"].as_str() {
                Some("reversal") => "reverse_b",
                _ => settlement_refs[&text(&row["settlement"])],
            };
            json!({
                "ref": step,
                "document": references[text(&row["document"]["id"]).as_str()],
                "amount": amount(&row["amount"]),
            })
        })
        .collect();
    // The settlements of one posting share its date and audit entry, so the
    // order among them follows their random ids.
    for posting in actual.chunk_by_mut(|a, b| a["ref"] == b["ref"]) {
        posting.sort_by_key(|row| row["document"].to_string());
    }
    assert_eq!(
        json!(actual),
        expected["realized_fx_rows"],
        "realized_fx_rows"
    );

    let valuation = run
        .profile
        .answer(&["finance", "exposure", "--as-of", &as_of]);
    let totals = &valuation["totals"];
    let position = |kind: &str| {
        let positions = valuation["positions"].as_array().unwrap();
        assert_eq!(positions.len(), 2, "{valuation}");
        let found = positions.iter().find(|position| position["kind"] == kind);
        let found = found.unwrap_or_else(|| panic!("no {kind}: {valuation}"));
        json!({
            "document": references[text(&found["record"]["id"]).as_str()],
            "native_exposure": amount(&found["native_exposure"]),
            "historical_base": amount(&found["historical_base"]),
            "current_base": amount(&found["current_base"]),
            "potential": amount(&found["potential"]),
        })
    };
    let actual = json!({
        "receivable": position("receivable"),
        "refundable_credit": position("refundable_credit"),
        "total_potential": amount(&totals["potential"]),
        "valued": totals["valued"],
        "unavailable_count": totals["unavailable"],
        "complete": totals["complete"],
    });
    assert_eq!(actual, expected["valuation"], "valuation");
    assert_eq!(
        expected.as_object().unwrap().len(),
        15,
        "every entry is compared"
    );
}
