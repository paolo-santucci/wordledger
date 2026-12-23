The earlier reflection was rejected because it lacked `timestamp` and `task_summary`; the corrected one is at the end. The report is repeated here in case only this last message reaches you.

Pre-implementation assessment of `crates/domain/src`. The arithmetic base is sound, but four gaps block Milestone 4 (M4): invoice unit-price precision, settlement and FX data shape, document numbering and calculation components (C1-C4). I did not write the report file, because this role is read-only and its reports are saved by the caller. Please save the report below to `/home/wordlegger-dev/wordlegger/docs/specs/sp-20261213-wordledger-m4-financial-lifecycle-assessment/domain-money-review.md`. I ran no build, lint or tests.

---

# M4 assessment: domain money layer

**Summary:** `Money`, `ExactDecimal`, `Rate`, `UnitPrice` and `cumulative_share` are exact, checked and float-free. M4 can build on them. The invoice, payment and numbering shapes around them are still placeholders.

**Verdict:** APPROVE WITH NOTES as a base. The Critical items are M4 blockers, not defects in merged behaviour. Paths below are under `/home/wordlegger-dev/wordlegger/`.

## Critical (resolve in the M4 design)

**C1. Invoice lines cannot hold sub-minor unit prices**
- Where: `crates/persistence/migrations/0003_core_audit.sql:39-48`, `crates/persistence/src/repo/work.rs:153-159`, `crates/domain/src/fixtures.rs:369-384`.
- Issue: `invoice_line.unit_price_minor` is an integer, so 0.085 EUR per word cannot be stored. Priced jobs write `unit_price_minor = 0`, keeping the rate in the snapshot.
- Risk: building lines from `JobRow`, as `crates/fixtures/src/billing.rs:117-135` does, would post a zero unit price for current jobs.
- Fix: add a canonical-text unit price and a pricing snapshot to invoice lines through a new migration. Build lines from `StoredJobPricing`, and take `amount_minor` as posted without recomputing it.

**C2. Settlement schema cannot express realized or cross-currency FX**
- Where: `0003_core_audit.sql:26-68`, `fixtures.rs:350-414`.
- `invoice` has a bare `fx_rate`, with no date, direction or source.
- `payment` has no base amount or rate.
- `allocation` has one native `currency`/`amount_minor` and only the invoice-side base value. It has no payment-side base, sequence, policy version or reversal link.
- There are no credit note, refund, adjustment, component or rate-catalogue tables.
- Fix: introduce typed values such as `FxSnapshot { rate, from, to, rate_date, source }`. Store both native amounts and both base shares per allocation, plus a persistent sequence and policy version (FIN-07, FIN-10, FR-FIN-08).

**C3. `HumanCode` and `code_series` do not meet FR-FIN-03**
- Where: `crates/domain/src/identity.rs:55-79`, `crates/persistence/src/records.rs:120-148`.
- Issue: the only form is `PREFIX-000001`, with uppercase prefix, one global counter per series, no suffix, reset or client sequence. `parse` rejects legacy codes. `code_allocation.code` is one global primary key.
- Fix: keep `HumanCode` for internal codes. Add a separate `DocumentNumber` with a sequence definition (scope, prefix, suffix, reset period). Enforce uniqueness in the database and allocate inside the issuing transaction, reusing the `allocate_code` savepoint pattern. `CodeSeries` also lacks credit note and refund series (`crates/application/src/ports.rs:18-25`).

**C4. No ordered calculation components (FR-FIN-06/15)**
- Where: `crates/domain/src/rounding.rs:7-20`.
- Issue: only `extend`, `apply_rate` and `convert` exist. There is no tax, discount, markup, expense or minimum-fee model.
- Fix: add a pure function such as `calculate(lines, components) -> InvoiceTotals` in a new domain module. Use a common discounted base, round each tax separately, add non-taxable expenses last and return each component amount for storage. Anchor it on FIN-T01-09, T04B and T05B.
- `Rate` rejects zero and negatives (`decimal.rs:118-130`), so decide how 0% tax is represented. Do not loosen `Rate` for FX.

## Important

**I1. `cumulative_share` trusts its caller** (`rounding.rs:22-43`)
- `assigned_so_far` must equal R(B x S(i-1) / N), but nothing enforces it. A negative `whole` and a decreasing `S_i` are accepted.
- After a middle reversal (FIN-FX-T08), the next call folds the correction into the new share.
- Fix: add a wrapper that replays an ordered allocation list, returns every share and rejects non-positive totals. Corrections should emit explicit before/after adjustments and never edit posted rows.

**I2. FX direction is untyped** (`rounding.rs:17-20`)
- `convert` applies any rate to any currency pair, including same-currency conversion at a rate other than 1. A tax rate can be passed as an FX rate.
- There is no checked way to derive the implied cross rate (FIN-FX-T13).
- Fix: convert through `FxSnapshot`, checking `from == amount.currency()`. Add a ratio-to-`Rate` function with a stated 12-digit half-up policy. Compute money from stored base amounts, not from the derived rate.

**I3. Invoice status contradicts FR-FIN-01** (`crates/domain/src/unknown.rs:125`, `billing.rs` in `settle`)
- `paid` is a stored status. Payment state should be derived from allocations, and overdue from the due date.
- Fix: store draft, issued and void only. Keep reading legacy `paid` and derive "settled".

**I4. No date arithmetic, and "today" is UTC** (`crates/domain/src/time.rs:65-153`)
- Due dates need `CivilDate::checked_add_days`.
- `UtcTimestamp::date()` near Italian midnight gives the wrong day, or the wrong year for numbering resets.
- Fix: take issue and payment dates as explicit `CivilDate` values in requests.

**I5. Minimum fee covers job scope only** (`crates/application/src/pricing.rs:331-342`)
- `MinimumFeeScope::Invoice` has no calculation. Flat and free items skip the fee.
- Fix: apply invoice scope as a component in C4. Never re-apply job scope at invoicing.

**I6. Dataset descriptors need extending** (`crates/domain/src/summary.rs:93-148`)
- New tables need `RecordCounts` fields with `#[serde(default, with = "decimal_string")]`, plus updates to totals, reconcile, backup and restore. Otherwise older archives fail to load or new rows go unreconciled.

## Suggestion
- `crates/domain/src/fixtures.rs:350-414`: `InvoiceRow` and its siblings are fixture DTOs with raw `String` status and currency. Do not promote them to M4 domain entities; add separate typed modules.
- `money.rs:64-78`: add `zero`, `checked_neg` and a checked sum when M4 uses them, instead of `from_minor(c, 0)` and raw `i64` sums (`billing.rs` `amount_minor += minor`).
- `price.rs` and `rounding.rs`: there are two multiply paths with two error types. Use `UnitPrice` with `price_item` for pricing. `extend` takes a `Money` unit price and is unsuitable for new code.
- `currency.rs:43-59`: only 15 currencies. An unknown legacy currency stays read-only (`StoredMoney`); confirm the list with the owner before M6.

## Test coverage gaps
- Present: 10,000-case properties for parse/format, checked add/sub, cumulative shares (append only) and conversion error; price property tests; parser no-panic; `tests/fixtures/financial/fx.json`, which covers the T01 numbers.
- I found no test named for FIN-T01-09 or FIN-FX-T02-T20, and `tests/fixtures/financial/` holds only `fx.json`.
- Add FIN-FX-T07 explicitly (0.92 over 33/33/34 gives 0.30/0.31/0.31), and share cases for non-2-digit currencies.
- MC-02 lacks properties for reversal or correction, all four allocation sides, component totals, `apply_rate`/`extend`, numbering and concurrent allocation. `euro()` limits the share property to EUR.
- MC-03 has no test, as no rate catalogue exists.
- `failure_persistence: None` (`property_tests.rs:15`) means failing seeds are not saved. Turn each counterexample into a fixed test.
- A `test-writer-fixer` run is needed for a pass/fail baseline.

## Done well
- One rounding rule (`divide_rounded`), applied once to exact `i128` values, with overflow returned as an error.
- Strict canonical text at serialization boundaries: JSON numbers, excess scale and unknown fields are rejected.
- Unknown codes and currencies are preserved and gated (`Coded::require_known`), and the clock and ID sources are injected.

## Spec Inputs

**Affected components**
- `crates/domain/src`: new modules for calculation, allocation, FX and document numbers; changes to `unknown.rs`, `time.rs`, `summary.rs`, `lib.rs`.
- `crates/persistence`: new migration, repositories, `records.rs`, `bulk_load.rs`.
- `crates/application`: ports, `CodeSeries`, pricing, reconcile.
- `crates/fixtures/src/billing.rs`, backup and restore paths, `backend-api`.

**Patterns to follow**
- Checked constructors with typed errors that never echo input.
- Integer minor units and canonical decimal strings.
- Round once, half-up away from zero.
- Posted snapshots and append-only corrections.
- Code allocation and audit inside the business transaction.
- Pure domain functions with proptest at 10,000 cases.

**Anti-patterns**
- `f64`, or recomputing posted amounts from current rates or prices.
- Unit prices as `Money` or `*_minor`.
- Stored payment status.
- Unchecked `i64` sums.
- Financial formulas in adapters.

**Integration constraints**
- Per `AGENTS.md`, no SQL or formulas in UI, CLI or MCP.
- Migrations must preserve schema 4 data; legacy job pricing and `paid` status must stay readable.
- Archives written before M4 must still restore.

**Blocking tech debt:** C1-C4, then I1-I3 before allocation and FX work.

**Test coverage baseline:** as listed above, from static reading only; not executed.

