# M4 pre-implementation assessment: application, backend-api, backend-local, authorization

Date: 2026-12-13. Branch: claude/m4-financial-lifecycle (head 62c1f89). Static read only; no build, lint or test was run.
Paths are relative to /home/wordlegger-dev/wordlegger.

## Summary

The M3 spine (registry, runner, gate, plan/confirm, idempotency, audit, exact money) is sound and should carry M4.
There is no financial behaviour yet: only fixture bulk load writes invoice, payment and allocation rows
(crates/persistence/src/bulk_load.rs:631-718). The schema-3 financial tables cannot express FR-FIN-02/05/06/08/10/16,
and no job operation knows about billing. Both must be settled in the spec before code.

## Critical (blocks M4 correctness)

### C1. Schema-3 financial tables cannot hold the required facts
- crates/persistence/migrations/0003_core_audit.sql:26-68.
- invoice: no legal number, due date, void reason/date, rate date/source, or tax/discount/expense components.
- payment: no rate or base value, so realized FX (FR-FIN-08) and cross-currency settlement (FR-FIN-10) cannot be computed.
- allocation: one invoice-side base amount only; no payment-side amounts, reversal link, realized FX or policy version.
- No tables for credit notes, refunds, refund allocations, settlement adjustments, expenses or numbering sequences.
- Fix: migration 0005. Prefer new child tables over widening. The runner applies all steps in one transaction with
  foreign keys on, so referenced tables are not rebuildable without changing it; ADD COLUMN cannot add NOT NULL without
  a default. invoice.code is NOT NULL and taken at insert: keep it as the internal code and add a nullable legal number
  assigned at issue, with a partial unique index.

### C2. invoice_line.unit_price_minor cannot carry a schema-4 rate
- 0003_core_audit.sql:46 (INTEGER NOT NULL); 0004_business_core.sql:175-176 says job.unit_price_minor is 0 from schema 4.
- Copying it gives zero unit prices; rounding the rate to minor units loses 0.085 EUR/word (FR-FIN-07).
- Fix: store canonical decimal rate, quantity, unit snapshot and line amount on the line (new columns or a child table);
  bill from StoredJobPricing::amount_minor and never recompute from the catalogue. Handle StoredJobPricing::Legacy.

### C3. Job operations have no billing guard
- crates/application/src/work.rs:95 (update_job), :138 (reopen_job), :185 (cancel_job); guards at :510 and :528 look only at job status.
- crates/backend-api/src/registry.rs:351-366 and :514: job.update is Write for CLI and MCP and includes JobPricing.
- Once billing exists, a billed job could be repriced, reopened or cancelled, so job and invoice diverge (FR-FIN-02).
- Fix: in the same transaction, ask a repository method for the job's active billing link and refuse with
  RuleViolation::FinancialRestatementRequired (pricing) or a new JOB_BILLED rule (cancel, reopen). Enforce "one active
  billing per job" (FR-FIN-01) with a partial unique index that void releases (FIN-T09A). Test through CLI and MCP.

## Important

### I1. Plan/confirm cannot show exact amounts, and its token must cover every dependency
- crates/backend-api/src/plan.rs:81-98: Consequence is {code, count}. v0.18 CLI-03 requires exact amounts in the plan.
- crates/application/src/runner.rs (planned): the token binds payload, lineage, epoch, policy revision, affected
  revisions and consequences, not derived amounts.
- Fix: add a typed amount/rate preview to Plan (inside the token). Every allocation, credit or refund must bump the
  revision of each invoice/payment/credit it touches and list them in `affected`; otherwise a concurrent allocation
  leaves a stale plan valid.

### I2. Idempotent replay returns current state, not the original report
- crates/application/src/runner.rs:292-340 (mutate) replays from result_ids (idempotency_ports.rs:9-18).
- FR-FIN-13 needs a stable failure report for batches. Ids of successes cannot rebuild refused items and reasons.
- Fix: persist a batch run with per-item outcome rows and replay from the batch id. Decide atomic versus per-item
  commit in the spec (one write transaction is what the runner gives today).

### I3. Runner audits one subject per operation
- runner.rs mutate writes one AuditEntry; numbering adds its own row (persistence/src/records.rs:120-148).
- Corrections and batches touch many records; FR-DATA-08 wants them identified. Void reason and date are business data
  and do not fit the audit row.
- Fix: follow reassign_job (work.rs:155-183): write_recorded plus a history table keyed by audit_seq.
  Note there is no sensitive + record variant; extend sensitive_keyed rather than bypassing the runner.

### I4. Stored invoice status does not match FR-FIN-01
- crates/domain/src/unknown.rs:125: draft, issued, paid, void. Spec: draft, issued, settled, overdue, void, with
  payment status derived from allocations.
- Fix: persist lifecycle only (draft, issued, void); derive settled/overdue from allocations, credits, adjustments,
  due date and Clock. Keep "paid" readable for existing fixture/archived rows.

### I5. Numbering and minimum fee are only partly present
- CodeSeries (application/src/ports.rs:18) and code_series give one global, fixed-format internal code per kind.
  FR-FIN-03 needs client-specific sequences, prefix/suffix, reset schedule and legacy codes. No credit/refund series.
- Fix: separate numbering module and tables, allocated inside the issuing write transaction (no gaps on dry run or
  rollback). Do not overload HumanCode, whose parser accepts only its own format (domain/src/identity.rs:71).
- application/src/pricing.rs:330-341 applies the minimum fee for job scope only; MinimumFeeScope::Invoice must be
  applied as an invoice component (FR-FIN-06).

### I6. Schema bump touches many single points
- persistence: migrations.rs:23-42 (SUPPORTED_SCHEMA, fingerprints), dictionary/*, records.rs:21 TOTALS and :84 CODED,
  counts, bulk_load.rs; domain/src/summary.rs RecordCounts (deny_unknown_fields: every new field needs serde default);
  application/src/reconcile.rs:206; migration_tests.rs:98 asserts 4.
- Fix: one task owns all of these plus a schema-4 archive restore and upgrade test (model: tests/v3_compat.rs).

### I7. Fixtures will violate the new invariants
- crates/fixtures/src/billing.rs:47-106 draws lines with replacement from every job with a known currency, so one job
  can be billed twice (also open or cancelled ones). payment rows carry no rate.
- Fix: update the generator, manifest oracles and billing tests together with migration 0005, or the unique index
  breaks fixture seeding. Decide how 0005 treats such rows in already-seeded synthetic datasets.

## Suggestions

- S1. crates/backend-local/src/business/mod.rs (757 lines) holds every trait impl; add a FinanceBackend trait and keep
  M4 impls there as one-line delegations only. Do not grow work.rs/quotes.rs: add application/src/finance/{invoice,
  numbering,settlement,fx,valuation}.rs and finance_ports.rs. Keep arithmetic pure in wl-domain.
- S2. The per-module current_x / require_revision / advance / save_x helpers (work.rs:501-556, quotes.rs:640-690) are
  repeated per entity. Do not copy them for four more entities without a small shared revision helper.
- S3. Update the comment "(M4)" on invoice.code in 0003 only through documentation: the migration text is checksummed.

## Integration points

- Registry (backend-api/src/registry.rs): new OperationId rows with Financial/Destructive/Draft classes, FieldId and
  writable lists; pinned table in backend-api/tests/registry.rs. v0.18 section 10.10 (line ~683): MCP gets invoice and
  credit drafts, lists, balances and simulate_settlement; definitive posting is Hidden for MCP, Confirm for CLI.
- Extend RecordKind, ConsequenceCode, RuleViolation (error.rs:151-203, plus tests/errors.rs), CodeSeries, mock.rs.
- Runner: sensitive_keyed for issue, void, post payment, allocate, credit, refund, batch; write_keyed for drafts.
  Registry `keyed` must be true for posting operations.
- Ports: add FinanceTx to BusinessStore::Tx (application/src/ports.rs) and implement in persistence/src/repo/.
- Money: reuse domain/src/rounding.rs convert, apply_rate, cumulative_share. cumulative_share keeps earlier shares
  fixed; corrections (FIN-FX-T08) need stored compensating rows, never updates.
- Jobs: conversion (application/src/quotes.rs:422-545) already copies the pricing snapshot and is once-only; billing
  starts from JobView origin and pricing. "Billable" (delivered only, or also open) is not defined in code; specify it.
- Authorization crate: no change expected. guarded holds the policy SHARED lock for the whole operation, so batches
  must be bounded or a GUI revocation waits.

## Patterns to keep

- Mutations only through UseCase; audit and idempotency in the same transaction.
- Idempotency lookup before plan/revision checks; "already done" rule before revision check (quotes.rs convert).
- Coded<T>::require_known before writing over a stored code; epoch-qualified revisions (revision.rs).
- Fail-closed gate with field allowlists (backend-local/src/lib.rs:65-95).

## Test coverage baseline

- Existing: exact-money property tests with 10,000 cases (domain/src/property_tests.rs), incl. cumulative shares;
  M3 suites backend-local/tests/{access_m3,concurrency_m3,m3_invariants,m3_mc01}.rs; business module tests for
  quotes and work; runner tests (application/tests/runner.rs); registry and error pinning in backend-api/tests.
- Missing: any invoice/payment/allocation behaviour test; FIN-T01-09 (with T04B, T05B); FIN-FX-T01-05, T07-T20;
  numbering and concurrent-allocation properties; over-allocation and cross-client refusal; void releases jobs;
  catalogue-rate change leaves posted values and realized FX unchanged (MC-03); billed-job guards through CLI/MCP;
  schema-4 to 5 upgrade and old-archive restore.

## Spec Inputs

**Affected components/files**
- crates/persistence: migrations/0005_*.sql (new), migrations.rs, repo/finance*.rs (new), dictionary/, records.rs, bulk_load.rs.
- crates/application: finance modules and ports (new), work.rs guards, ports.rs, runner.rs, reconcile.rs.
- crates/backend-api: registry.rs, plan.rs, error.rs, new finance.rs, mock.rs, lib.rs.
- crates/backend-local: business/mod.rs, business/finance*.rs (new). crates/domain: rounding/FX/component math, unknown.rs, summary.rs, fixtures.rs.
- crates/fixtures: billing.rs, manifest. crates/authorization: none.

**Patterns to follow / anti-patterns**
- Follow "Patterns to keep". Avoid: SQL or formulas in adapters; unit prices as minor integers; updating posted rows;
  storing derived settled/overdue/potential FX; reporting unavailable FX as zero; summing mixed currencies.

**Integration constraints**
- Posted rows are immutable; corrections are new linked rows. Numbering is allocated only in the committing transaction.
- Every touched financial record bumps its revision and appears in the plan. MCP never posts.
- Schema-3 and schema-4 archives must still restore; CLI/MCP/GUI share one backend contract.

**Blocking tech debt**
- C1 (schema), C2 (line rates), C3 (job guards), I1 (plan amounts), I7 (fixtures against new constraints).

**Open questions for the owner**
- Which job states are billable? Batch: all-or-nothing or per-item? Legal number format and reset defaults?

**Test coverage baseline**
- As above. Nothing was executed for this assessment, so the current pass/fail state is unverified.