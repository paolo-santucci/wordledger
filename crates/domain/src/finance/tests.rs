use serde_json::Value;

use super::codes::*;
use super::*;
use crate::{CivilDate, CodeSet, Coded, Currency, CurrencyTable, DomainError, Money, Rate};

const FIN_T: &str = include_str!("../../../../tests/fixtures/financial/fin_t.json");
const FIN_FX_T: &str = include_str!("../../../../tests/fixtures/financial/fin_fx_t.json");

fn currency(code: &str) -> Currency {
    CurrencyTable::builtin()
        .get(code)
        .expect("built-in currency")
}
fn money(code: &str, text: &str) -> Money {
    Money::parse(currency(code), text).expect("valid amount")
}
fn eur(text: &str) -> Money {
    money("EUR", text)
}
fn percent(text: &str) -> Percent {
    Percent::parse(text).expect("valid percent")
}
fn rate(text: &str) -> Rate {
    Rate::parse(text).expect("valid rate")
}
fn date(text: &str) -> CivilDate {
    CivilDate::parse(text).expect("valid date")
}
fn oracle(file: &str, id: &str) -> Value {
    let all: Value = serde_json::from_str(file).expect("oracle JSON");
    assert!(all[id].is_object(), "{id} is in the oracle");
    all[id].clone()
}
fn text(value: &Value) -> &str {
    value.as_str().expect("decimal text")
}
fn texts(value: &Value) -> Vec<&str> {
    value.as_array().expect("array").iter().map(text).collect()
}

fn component(kind: ComponentKind, value: ComponentValue, taxable: bool) -> ComponentInput {
    ComponentInput {
        kind,
        value,
        taxable,
    }
}
fn by_percent(kind: ComponentKind, value: &str) -> ComponentInput {
    component(kind, ComponentValue::Percent(percent(value)), false)
}
fn by_amount(kind: ComponentKind, value: &str, taxable: bool) -> ComponentInput {
    component(kind, ComponentValue::Fixed(eur(value)), taxable)
}
fn run(lines: &[&str], components: &[ComponentInput]) -> Result<Calculation, FinanceError> {
    let lines: Vec<_> = lines.iter().map(|line| eur(line)).collect();
    calculate(currency("EUR"), &lines, None, components)
}
fn amounts(calculation: &Calculation) -> Vec<String> {
    let components = calculation.components.iter();
    components.map(|c| c.amount.to_canonical_string()).collect()
}
fn bases(calculation: &Calculation) -> Vec<String> {
    let components = calculation.components.iter();
    components.map(|c| c.basis.to_canonical_string()).collect()
}

fn oracle_component(entry: &Value) -> ComponentInput {
    let kind = ComponentKind::parse_code(text(&entry["kind"])).expect("kind");
    let value = match entry.get("percent") {
        Some(value) => ComponentValue::Percent(percent(text(value))),
        None => ComponentValue::Fixed(eur(text(&entry["fixed"]))),
    };
    component(kind, value, entry["taxable"].as_bool().unwrap_or(false))
}

#[test]
fn fin_t01_to_t04b_match_the_hand_written_oracle() {
    for id in ["FIN-T01", "FIN-T02", "FIN-T03", "FIN-T04", "FIN-T04B"] {
        let case = oracle(FIN_T, id);
        let (inputs, expected) = (&case["inputs"], &case["expected"]);
        let lines = inputs.get("lines").unwrap_or(&expected["lines"]);
        let components: Vec<_> = inputs["components"]
            .as_array()
            .expect("components")
            .iter()
            .map(oracle_component)
            .collect();
        let result = run(&texts(lines), &components).expect(id);
        for (field, actual) in [
            ("lines_total", result.lines_total),
            ("net", result.net),
            ("tax_basis", result.tax_basis),
            ("tax_total", result.tax_total),
            ("total", result.total),
        ] {
            if let Some(value) = expected.get(field) {
                assert_eq!(actual, eur(text(value)), "{id} {field}");
            }
        }
        if let Some(value) = expected.get("component_amounts") {
            assert_eq!(amounts(&result), texts(value), "{id}");
        }
        if let Some(value) = expected.get("component_bases") {
            assert_eq!(bases(&result), texts(value), "{id}");
        }
    }
}

#[test]
fn fr17_components_apply_by_stage_and_each_carries_its_basis() {
    // Entered out of stage order: the stage decides, then the position.
    let result = run(
        &["1000.00"],
        &[
            by_amount(ComponentKind::Expense, "15.00", false),
            by_percent(ComponentKind::Tax, "22"),
            by_amount(ComponentKind::Expense, "20.00", true),
            by_percent(ComponentKind::Discount, "10"),
        ],
    )
    .expect("calculation");
    let sources: Vec<_> = result.components.iter().map(|c| c.source).collect();
    assert_eq!(sources, [Some(3), Some(2), Some(1), Some(0)]);
    assert_eq!(amounts(&result), ["-100.00", "20.00", "202.40", "15.00"]);
    assert_eq!(bases(&result), ["1000.00", "900.00", "920.00", "1122.40"]);
    assert_eq!(result.net, eur("900.00"));
    assert_eq!(result.tax_basis, eur("920.00"));
    assert_eq!(result.total, eur("1137.40"));
}

#[test]
fn minimum_fee_raises_the_subtotal_before_discounts_only_in_its_currency() {
    let lines = [eur("10.00"), eur("20.00")];
    let discount = [by_percent(ComponentKind::Discount, "10")];
    let result = calculate(currency("EUR"), &lines, Some(eur("50.00")), &discount).expect("ok");
    assert_eq!(result.components[0].kind, ComponentKind::MinimumFee);
    assert_eq!(result.components[0].source, None);
    assert_eq!(amounts(&result), ["20.00", "-5.00"]);
    assert_eq!(result.total, eur("45.00"));
    for minimum in [eur("30.00"), eur("29.99"), money("USD", "50.00")] {
        let result = calculate(currency("EUR"), &lines, Some(minimum), &[]).expect("ok");
        assert!(result.components.is_empty(), "{minimum:?}");
        assert_eq!(result.total, eur("30.00"));
    }
}

#[test]
fn a_calculation_for_review_returns_the_negative_stages_that_are_refused() {
    let discount = by_amount(ComponentKind::Discount, "10.01", false);
    let result =
        calculate_for_review(currency("EUR"), &[eur("10.00")], None, &[discount]).expect("ok");
    assert_eq!(result.net, eur("-0.01"));
    assert_eq!(result.total, eur("-0.01"));
}

#[test]
fn calculation_refuses_negative_stages_and_returns_a_zero_total() {
    let discount = by_amount(ComponentKind::Discount, "10.01", false);
    assert_eq!(run(&["10.00"], &[discount]), Err(FinanceError::NegativeNet));
    let adjustment = by_amount(ComponentKind::Adjustment, "-10.01", true);
    assert_eq!(
        run(&["10.00"], &[adjustment]),
        Err(FinanceError::NegativeTaxBasis)
    );
    let adjustment = by_amount(ComponentKind::Adjustment, "-10.01", false);
    assert_eq!(
        run(&["10.00"], &[adjustment]),
        Err(FinanceError::TotalNotPositive)
    );
    assert_eq!(run(&["0.00"], &[]).map(|c| c.total), Ok(eur("0.00")));
    let markup = by_percent(ComponentKind::Markup, "100");
    let max = Money::from_minor(currency("EUR"), i64::MAX);
    assert_eq!(
        calculate(currency("EUR"), &[max], None, &[markup]),
        Err(FinanceError::Domain(DomainError::Overflow))
    );
    assert_eq!(
        calculate(currency("EUR"), &[money("USD", "1.00")], None, &[]),
        Err(FinanceError::Domain(DomainError::CurrencyMismatch))
    );
}

#[test]
fn component_values_are_refused_by_kind_with_their_position() {
    let refused =
        |input: ComponentInput| run(&["10.00"], &[by_percent(ComponentKind::Tax, "1"), input]);
    let problem = |problem| {
        Err(FinanceError::Component {
            position: 1,
            problem,
        })
    };
    for kind in [ComponentKind::Adjustment, ComponentKind::Expense] {
        assert_eq!(
            refused(by_percent(kind, "10")),
            problem(ComponentProblem::PercentNotAllowed)
        );
    }
    assert_eq!(
        refused(by_amount(ComponentKind::Tax, "1.00", false)),
        problem(ComponentProblem::FixedNotAllowed)
    );
    for kind in [
        ComponentKind::Discount,
        ComponentKind::Markup,
        ComponentKind::Expense,
    ] {
        assert_eq!(
            refused(by_amount(kind, "-1.00", false)),
            problem(ComponentProblem::Negative)
        );
    }
    assert_eq!(
        refused(by_amount(ComponentKind::MinimumFee, "1.00", false)),
        problem(ComponentProblem::ComputedOnly)
    );
}

#[test]
fn percent_accepts_zero_to_one_hundred_with_six_decimals() {
    for accepted in ["0", "100", "0.000001"] {
        assert!(Percent::parse(accepted).is_ok(), "{accepted}");
    }
    for (refused, error) in [
        ("-1", FinanceError::Negative),
        ("100.000001", FinanceError::OutOfRange),
        ("0.0000001", FinanceError::Domain(DomainError::ExcessScale)),
        ("1e1", FinanceError::Domain(DomainError::InvalidDecimal)),
        ("1,5", FinanceError::Domain(DomainError::InvalidDecimal)),
    ] {
        assert_eq!(Percent::parse(refused), Err(error), "{refused}");
    }
}

#[test]
fn fin_fx_t09_scaled_products_match_the_hand_written_oracle() {
    let case = oracle(FIN_FX_T, "FIN-FX-T09");
    let (inputs, expected) = (&case["inputs"], &case["expected"]);
    let percent_cases = inputs["percent_of"].as_array().expect("cases");
    for (input, value) in percent_cases.iter().zip(texts(&expected["percent_of"])) {
        let code = text(&input["currency"]);
        let amount = money(code, text(&input["amount"]));
        let share = percent_of(amount, percent(text(&input["percent"])));
        assert_eq!(share, Ok(money(code, value)));
    }
    let base_cases = inputs["to_base"].as_array().expect("cases");
    for (input, value) in base_cases.iter().zip(texts(&expected["to_base"])) {
        let amount = money(text(&input["currency"]), text(&input["amount"]));
        let snapshot = snapshot(text(&input["currency"]), text(&input["rate"]));
        assert_eq!(to_base(amount, &snapshot), Ok(eur(value)));
    }
    let max = Money::from_minor(currency("USD"), i64::MAX);
    assert_eq!(
        to_base(max, &snapshot("USD", "2")),
        Err(FinanceError::Domain(DomainError::Overflow))
    );
}

fn snapshot(code: &str, value: &str) -> RateSnapshot {
    RateSnapshot::new(
        currency(code),
        currency("EUR"),
        rate(value),
        date("2027-01-10"),
        RateSource::Entered,
    )
    .expect("foreign currency")
}

#[test]
fn rates_apply_to_their_own_foreign_currency_only() {
    let same = RateSnapshot::new(
        currency("EUR"),
        currency("EUR"),
        rate("1"),
        date("2027-01-10"),
        RateSource::Entered,
    );
    assert_eq!(same, Err(FinanceError::RateNotAllowed));
    let usd = snapshot("USD", "0.92");
    assert_eq!(
        to_base(money("GBP", "1.00"), &usd),
        Err(FinanceError::Domain(DomainError::CurrencyMismatch))
    );
    let base = currency("EUR");
    assert_eq!(base_amount(eur("5.00"), base, None), Ok(eur("5.00")));
    assert_eq!(
        base_amount(eur("5.00"), base, Some(&usd)),
        Err(FinanceError::RateNotAllowed)
    );
    assert_eq!(
        base_amount(money("USD", "1000.00"), base, Some(&usd)),
        Ok(eur("920.00"))
    );
    assert_eq!(
        base_amount(money("USD", "1.00"), base, None),
        Err(FinanceError::RateRequired)
    );
    assert_eq!(
        base_amount(money("USD", "1.00"), currency("GBP"), Some(&usd)),
        Err(FinanceError::Domain(DomainError::CurrencyMismatch))
    );
}

#[test]
fn implied_rate_is_document_units_per_cash_unit_to_twelve_digits() {
    let implied = |document, cash| implied_rate(document, cash).map(|r| r.to_canonical_string());
    let usd = |value| money("USD", value);
    assert_eq!(
        implied(usd("1000.00"), money("GBP", "800.00")),
        Ok("1.25".into())
    );
    assert_eq!(
        implied(usd("2.00"), money("GBP", "3.00")),
        Ok("0.666666666667".into())
    );
    assert_eq!(
        implied(money("KWD", "1.000"), money("JPY", "500")),
        Ok("0.002".into())
    );
    for (document, cash) in [("0.00", "1.00"), ("1.00", "0.00"), ("-1.00", "1.00")] {
        assert_eq!(
            implied_rate(usd(document), eur(cash)),
            Err(FinanceError::Domain(DomainError::NonPositiveRate))
        );
    }
}

/// Lines 600 and 400, a 10% discount and a 22% tax: total 1098.00.
struct Invoice {
    lines: Vec<CreditableLine>,
    components: Vec<CreditableComponent>,
    total: Money,
    credited_total: Money,
}

impl Invoice {
    fn new(components: &[ComponentInput]) -> Self {
        let lines = [eur("600.00"), eur("400.00")];
        let issued = calculate(currency("EUR"), &lines, None, components).expect("invoice");
        Self {
            lines: lines
                .map(|amount| CreditableLine {
                    amount,
                    credited: eur("0.00"),
                })
                .to_vec(),
            components: issued
                .components
                .iter()
                .map(|c| CreditableComponent {
                    kind: c.kind,
                    value: c.value,
                    taxable: c.taxable,
                    amount: c.amount,
                    credited: eur("0.00"),
                })
                .collect(),
            total: issued.total,
            credited_total: eur("0.00"),
        }
    }

    fn standard() -> Self {
        Self::new(&[
            by_percent(ComponentKind::Discount, "10"),
            by_percent(ComponentKind::Tax, "22"),
        ])
    }

    fn credit(&self, scope: CreditScope<'_>) -> Result<CreditCalculation, FinanceError> {
        calculate_credit(
            &CreditableInvoice {
                total: self.total,
                credited_total: self.credited_total,
                lines: &self.lines,
                components: &self.components,
            },
            scope,
        )
    }

    fn record(&mut self, credit: &CreditCalculation) {
        for line in &credit.lines {
            let credited = &mut self.lines[line.line].credited;
            *credited = credited.checked_add(line.amount).expect("sum");
        }
        for component in &credit.calculation.components {
            let source = component.source.expect("copied from the invoice");
            let credited = &mut self.components[source].credited;
            *credited = credited.checked_add(component.amount).expect("sum");
        }
        self.credited_total = self
            .credited_total
            .checked_add(credit.calculation.total)
            .expect("sum");
    }
}

fn line(line: usize, value: &str) -> CreditLine {
    CreditLine {
        line,
        amount: eur(value),
    }
}

#[test]
fn line_credit_then_remainder_credit_the_invoice_total_exactly() {
    let mut invoice = Invoice::standard();
    assert_eq!(invoice.total, eur("1098.00"));
    let first = invoice
        .credit(CreditScope::Lines(&[line(0, "100.00")]))
        .expect("line credit");
    assert_eq!(first.calculation.total, eur("109.80"));
    assert_eq!(amounts(&first.calculation), ["-10.00", "19.80"]);
    invoice.record(&first);

    let rest = invoice.credit(CreditScope::Remainder).expect("remainder");
    assert_eq!(rest.lines, [line(0, "500.00"), line(1, "400.00")]);
    assert_eq!(amounts(&rest.calculation), ["-90.00", "178.20"]);
    assert_eq!(rest.calculation.net, eur("810.00"));
    assert_eq!(rest.calculation.total, eur("988.20"));
    invoice.record(&rest);

    assert_eq!(
        invoice.credit(CreditScope::Remainder),
        Err(FinanceError::CreditNothingLeft)
    );
}

#[test]
fn line_credit_refuses_more_than_the_line_has_left() {
    let mut invoice = Invoice::standard();
    let refused =
        |invoice: &Invoice, lines: &[CreditLine]| invoice.credit(CreditScope::Lines(lines));
    for value in ["600.01", "601.00", "0.00", "-1.00"] {
        assert_eq!(
            refused(&invoice, &[line(0, value)]),
            Err(FinanceError::CreditLineExceeded),
            "{value}"
        );
    }
    assert_eq!(refused(&invoice, &[]), Err(FinanceError::DraftEmpty));
    let invalid = Err(FinanceError::Domain(DomainError::InvalidValue));
    assert_eq!(refused(&invoice, &[line(2, "1.00")]), invalid);
    assert_eq!(
        refused(&invoice, &[line(0, "1.00"), line(0, "1.00")]),
        invalid
    );
    invoice.lines[0].credited = eur("600.00");
    assert_eq!(
        refused(&invoice, &[line(0, "0.01")]),
        Err(FinanceError::CreditLineExceeded)
    );
}

#[test]
fn line_credit_drops_fixed_components_and_is_capped_at_the_invoice_total() {
    let invoice = Invoice::new(&[by_amount(ComponentKind::Discount, "100.00", false)]);
    let credit = invoice
        .credit(CreditScope::Lines(&[line(1, "400.00")]))
        .expect("line credit");
    assert!(credit.calculation.components.is_empty());
    assert_eq!(credit.calculation.total, eur("400.00"));
    assert_eq!(
        invoice.credit(CreditScope::Lines(&[line(0, "600.00"), line(1, "400.00")])),
        Err(FinanceError::CreditExceedsInvoice)
    );
}

#[test]
fn numbers_render_tokens_and_never_truncate_the_value() {
    let invoice = NumberFormat::default_for(DocumentKind::Invoice);
    let credit = NumberFormat::default_for(DocumentKind::CreditNote);
    let day = date("2027-01-10");
    assert_eq!(invoice.render(day, 1), "2027-0001");
    assert_eq!(credit.render(day, 1), "NC-2027-0001");
    assert_eq!(invoice.render(day, 12_345), "2027-12345");
    let monthly = NumberFormat::new("A {YY}/{MM}.", "_{YYYY}", 2, ResetPeriod::Monthly);
    assert_eq!(monthly.expect("format").render(day, 7), "A 27/01.07_2027");
}

#[test]
fn period_key_follows_the_reset_rule() {
    let day = date("2027-01-10");
    for (reset, key) in [
        (ResetPeriod::Never, "-"),
        (ResetPeriod::Yearly, "2027"),
        (ResetPeriod::Monthly, "2027-01"),
    ] {
        let format = NumberFormat::new("{YYYY}{MM}-", "", 4, reset).expect("format");
        assert_eq!(format.period_key(day), key);
    }
}

#[test]
fn formats_without_their_period_token_or_with_other_characters_are_refused() {
    let refused = |prefix, suffix, digits, reset| {
        assert_eq!(
            NumberFormat::new(prefix, suffix, digits, reset),
            Err(FinanceError::SequenceFormat),
            "{prefix:?} {suffix:?} {digits}"
        );
    };
    refused("IV-", "", 4, ResetPeriod::Yearly);
    refused("{MM}-", "", 4, ResetPeriod::Yearly);
    refused("{YYYY}-", "", 4, ResetPeriod::Monthly);
    refused("{MM}-", "", 4, ResetPeriod::Monthly);
    for literal in ["#", "{DD}", "{YYYY", "}", "a\n", "{yyyy}", "é"] {
        refused(literal, "", 4, ResetPeriod::Never);
        refused("", literal, 4, ResetPeriod::Never);
    }
    refused("", "", 0, ResetPeriod::Never);
    refused("", "", 13, ResetPeriod::Never);
    assert!(NumberFormat::new("", "/{YY}", 1, ResetPeriod::Yearly).is_ok());
    assert!(NumberFormat::new("Fatt. 1/", "", 12, ResetPeriod::Never).is_ok());
}

#[test]
fn every_finance_code_round_trips_and_unknown_codes_stay_unknown() {
    fn set<T: CodeSet + PartialEq + std::fmt::Debug>(codes: &[&str]) {
        for &raw in codes {
            let coded = Coded::<T>::from_stored(raw);
            assert!(!coded.needs_review(), "{raw}");
            assert_eq!(coded.as_stored(), raw);
        }
        let unknown = Coded::<T>::from_stored("Legacy code");
        assert!(unknown.needs_review());
        assert_eq!(unknown.as_stored(), "Legacy code");
    }
    set::<DocumentKind>(&["invoice", "credit_note"]);
    set::<DocumentStatus>(&["draft", "issued", "void"]);
    set::<CreditScopeKind>(&["remainder", "lines"]);
    set::<ComponentKind>(&[
        "minimum_fee",
        "discount",
        "markup",
        "adjustment",
        "expense",
        "tax",
    ]);
    set::<Completeness>(&["complete", "net_only"]);
    set::<RateDirection>(&["base_per_unit"]);
    set::<RateSource>(&["entered", "catalogue"]);
    set::<ResetPeriod>(&["never", "yearly", "monthly"]);
    set::<NumberOrigin>(&["issued", "legacy"]);
    set::<SettlementKind>(&[
        "payment_allocation",
        "refund_allocation",
        "credit_reduction",
        "write_off",
        "rounding",
        "legacy_phantom",
    ]);
    set::<DifferenceKind>(&["realized_fx", "rounding_residual", "none"]);
    set::<LegRole>(&["target", "source"]);
    set::<ReversalCause>(&["reversal", "credit_void"]);
    set::<BatchKind>(&["invoice_drafts", "payments"]);
    set::<BatchStatus>(&["running", "finished"]);
    set::<BatchItemStatus>(&["pending", "applied", "failed", "excluded"]);
}
