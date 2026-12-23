The report was not written to disk, because this agent is read-only and returns report artifacts to the caller. Please save the text below to `/home/wordlegger-dev/wordlegger/docs/specs/sp-20261213-wordledger-m4-financial-lifecycle-assessment/fixtures-diagnostics-review.md`.

Key findings:
- The fixtures bill the same job more than once, and bill cancelled jobs, which conflicts with FR-FIN-01.
- `diagnostics check` proves that stored data matches what was generated, not that the financial arithmetic is right.
- A new table can silently escape the count oracle and the empty-dataset guard.
- All 30 M4 FIN-T and FIN-FX-T rows are still `PLANNED`, and no gate forces them to change.

# M4 pre-implementation assessment: fixtures, diagnostics, traceability

**Summary:** The fixture and diagnostics layer is deterministic, exact and well tested for M2/M3 storage fidelity. It is not yet an oracle for M4 financial rules, and parts of its synthetic billing data contradict them. I found no Critical defect in current behaviour.

**Verification:** This was a static review. `python3 -B tests/check_traceability.py --only canon` passed. I did not run cargo tests, lint or the requirement-matrix check.

## Important (resolve in M4; I1 to I3 first)

**I1. Synthetic billing violates M4 invariants.** `crates/fixtures/src/billing.rs:85` and `:110`.
- `candidates[line_rng.index(...)]` draws jobs with replacement, so one job lands on several lines and invoices.
- `billable_jobs` filters only on unknown currency, so cancelled, open and already-billed jobs are invoiced. Void and draft invoices also hold lines.
- FR-FIN-01 blocks duplicate active billing. A uniqueness constraint would make `seed` fail, and existing seeded datasets would fail the migration.
- Fix: draw without replacement from delivered jobs, and plant void and re-bill cases deliberately. Bump `GENERATOR_VERSION` and `tests/fixtures/expected-manifests.json` together. Decide how the migration treats old duplicates.

**I2. No independent financial oracle.** `crates/fixtures/src/billing.rs:187`, `crates/fixtures/src/manifest.rs:234`.
- The fixtures compute base amounts with `cumulative_share`, and the manifest is derived from those same rows. A wrong formula would therefore still pass `check`.
- Fix: add hand-written expected tables under `tests/fixtures/financial/`, one case per FIN-T and FIN-FX-T ID, with values copied from product spec v0.18 §5.2 and §5.4. Drive them through the application operations, not through generator code.

**I3. Silent omission points when adding tables.** `crates/application/src/reconcile.rs:202`, `crates/persistence/src/bulk_load.rs:13`.
- `tables()` and `MUST_BE_EMPTY` are hand-kept lists. I found no guard that ties them to `RecordCounts`, so a new field can compile while its count is never compared.
- Each new table also touches `RecordCounts`, `ManifestCounts` and its `From`, `counts()`, `expected()`, `records::counts`, `TOTALS`, `CODED`, the dictionary, `bulk_load` and the `COUNTS_JSON` test.
- Fix: add a test that the names in `tables()` equal the `RecordCounts` keys minus `audit_event`, and that `MUST_BE_EMPTY` covers them. `schema4_tests.rs:141` already shows the pattern.

**I4. Existing financial rows cannot express M4.** `crates/persistence/migrations/0003_core_audit.sql:26-68`.
- `payment` has no FX rate or base value. `allocation` has no sequence, gross settlement base or realized FX.
- There are no credit, refund, adjustment or exchange-rate tables, and no invoice components or void fields.
- `invoice_line.unit_price_minor` cannot hold rates such as 0.085. M3 priced jobs store `unit_price_minor = 0` (`crates/fixtures/src/work.rs:98`), so copying that column would write 0 on a line.
- `code_series` cannot express per-client sequences or reset rules (FR-FIN-03).
- Fix: add an additive migration. Mark legacy FX as incomplete and never backfill it. Snapshot the decimal rate text on lines. Keep legal numbers separate from internal codes. MC-03 also needs a rate catalogue before it can be tested.

**I5. Traceability cannot enforce M4 completion.** `tests/check_traceability.py:161` and `:246`.
- A `rust:` reference only has to exist in the test list, so any test can "prove" any ID. `PLANNED` rows also pass after their milestone ends.
- Fix: require acceptance tests to carry the ID in their name (for example `fin_fx_t07_...`), and fail on `PLANNED` rows of a closed milestone. Cover both rules in `tests/test_check_traceability.py`.

**I6. Benchmark `rows` undercounts.** `crates/backend-local/src/diagnostics.rs:230-238`.
- It sums 7 tables, although its comment says everything but the audit trail. Schema 4 tables are left out.
- The test helper at `diagnostics_tests.rs:84` repeats the same sum, so it cannot catch this.
- Fix: sum every generated count (reuse one `generated_tables()` list with I3) and update the helper.

**I7. `check` is weak for reconciliation.** `crates/application/src/reconcile.rs:182`.
- All money totals form one oracle that reports only "different". No financial invariant is checked on the loaded dataset.
- Fix: emit one failure per `total.<column>.<currency>`. Add invariant oracles: lines and components equal the invoice total, allocations do not exceed payment or invoice, settled residual is zero, and credits and refunds reconcile.

## Suggestions

- **S1.** `crates/fixtures/src/manifest.rs:18` duplicates `SUPPORTED_SCHEMA` (`crates/persistence/src/migrations.rs:23`). Add an equality test, and bump both with the schema.
- **S2.** `tests/fixtures/README.md:3` calls `fx.json` "not an implemented test", but `crates/domain/src/money_tests.rs:188` uses it. Correct the text. That test checks only conversion and subtraction, so do not cite it for FIN-FX-T01.
- **S3.** `crates/fixtures/src/billing.rs:217-219` stores `paid`/`issued` as status. FR-FIN-01 derives payment status from allocations, so the spec should say whether that column is a cache or is dropped.

## What was done well

- The generator is deterministic, with no floats or I/O, and pins its manifest hashes per size.
- `schema4_tests.rs` catches uncounted tables, untotalled money columns and undescribed columns.
- `summary_at(schema)` treats tables absent from older archives as empty.
- Property tests already run 10,000 cases on cumulative shares and on conversion half-up symmetry.

**Verdict:** APPROVE WITH NOTES. M4 can proceed, with I1 to I3 in the first wave.

**Proposed lesson for the experience log:** When a WordLedger milestone adds tables, check the hand-kept lists (`reconcile::tables`, `MUST_BE_EMPTY`, `diagnostics::rows`), because an omission there compiles and silently weakens the oracle.

## Spec Inputs

**Affected components**
- `crates/fixtures/src/{billing,manifest,sizes,lib}.rs` and `tests.rs`
- `crates/domain/src/{fixtures,summary,unknown}.rs`, including `ProbeEntity`/`ProbeField` for new entities
- `crates/application/src/reconcile.rs`
- `crates/persistence`: new migration, `bulk_load.rs`, `records.rs`, `dictionary/`, export and `schema4_tests.rs`
- `crates/backend-local/src/diagnostics.rs` and `diagnostics_tests.rs`
- `apps/diagnostics/src/main.rs` and `tests/process.rs`
- `tests/check_traceability.py`, `tests/traceability_contract.py`, `docs/traceability/requirement-test-matrix.md`

**Patterns to follow**
- Exact minor units with `i128` intermediates, `cumulative_share`, and integers serialized as strings.
- Append new fixture rows after existing draws so older IDs stay stable.
- Give new count fields `serde(default)` so old manifests and archives still parse.
- Use exhaustive matches for new errors and probes.
- Put new end-to-end tests beside `crates/backend-local/tests/m3_mc01.rs`.

**Anti-patterns**
- Expected values produced by the code under test.
- Hand-kept table lists with no completeness test.
- Inventing FX values for legacy rows.
- Treating `FIN-T09B` as a target; it is legacy evidence only.

**Integration constraints**
- A schema bump changes `SUPPORTED_SCHEMA`, the manifest `SCHEMA_VERSION`, the dictionary and `schema4_tests`.
- Schema 3 archives (`v3_compat.rs`) and schema 4 datasets must still restore and upgrade.
- A generator version bump makes previously seeded profiles uncheckable (`diagnostics.rs:185`).
- New Linux-only process tests must be added to `LINUX_ONLY_RUST_REFS`.

**Blocking tech debt:** I1, I3 and I4. I2 blocks MC-01 evidence.

**Test coverage baseline**
- `FIN-T01` to `T09A` (11 IDs) and `FIN-FX-T01` to `T05` and `T07` to `T20` (19 IDs) are all `PLANNED`. FX-T06 belongs to M6.
- FR-FIN-01 to 16 are all `PLANNED`.
- Primitive coverage exists for conversion, ties and cumulative shares, which partly underpins FX-T07 and T09.
- There are no property suites for payment allocation or M4 invoice numbering, and no rate-change immutability test (MC-03). Code allocation already has a concurrency test.