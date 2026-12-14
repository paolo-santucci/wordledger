**Summary** (static review; no tests or lint were run)
1. Migration 5 can make schema 3/4 archives fail restore: any new total, seeded counted row or unrecognised default breaks reconciliation.
2. Synthetic data bills the same job more than once, so a naive unique index on `invoice_line.job_id` would likely fail the upgrade.
3. The schema 3 finance tables are placeholders: no legal number, due date, credits, refunds, components, payment FX or reversals.
4. Numbering, immutability of issued records and batch failure reports have no support yet.
5. Reuse the runner, keyed-mutation path, savepoints and export/dictionary registries. There are no financial property or concurrency suites.

Report not written: this agent is read-only and may not create report files. Save the text below to `/home/wordlegger-dev/wordlegger/docs/specs/sp-20261213-wordlegger-m4-financial-lifecycle-assessment/persistence-review.md`.

---

# M4 pre-implementation assessment: `crates/persistence`

All paths are under `/home/wordlegger-dev/wordlegger/crates/`. "Critical" means M4 would break data or recovery if this is not designed for. These are not defects in today's shipped behaviour.

## Existing architecture
- Forward-only, checksummed migration chain, applied in one `IMMEDIATE` transaction with `foreign_key_check` (`persistence/src/migrations.rs:238`).
- `SqliteBusinessStore::write` is `IMMEDIATE` and `read` is `DEFERRED`; dropping the transaction rolls it back (`persistence/src/store.rs`).
- `atomically` wraps multi-statement work in a savepoint (`store.rs:196`).
- One store-port trait per repository on `SqliteBusinessTx`, listed in the `BusinessStore::Tx` bound (`application/src/ports.rs:42`).
- Every mutation goes through `mutate`: idempotency replay, work, audit row (`application/src/runner.rs:292`).
- Export, summary and restore are driven by registries: dictionary, `TOTALS`, `CODED`, `RecordCounts`.

## Critical

**C1. Migration 5 must leave old-archive reconciliation unchanged**
- Where: `application/src/restore.rs:187-205`, `persistence/src/records.rs:21-205`, `domain/src/summary.rs:43-130`.
- Issue: `upgrade_staged` expects the old manifest summary to equal the schema 5 summary, plus one audit event.
- Why it breaks:
  - A new `*_minor` column with `DEFAULT 0`, or backfilled, adds a total entry (even a zero sum) that the old manifest lacks.
  - A seeded row in a new counted table gives a count other than 0.
  - A new coded column with an unrecognised default raises `unknown_values`.
- Result: a valid backup is rejected with `ReconciliationMismatch`.
- Fix: make new money columns nullable with no backfill, and total them with `WHERE x IS NOT NULL`. Seed only uncounted tables. Give every new `RecordCounts` field `#[serde(default, with = "decimal_string")]`. If a backfill is unavoidable, teach `upgrade_staged` the exact expected delta.
- Test: restore populated schema 3 and schema 4 archives into schema 5.

**C2. "No duplicate active billing" conflicts with existing data**
- Where: `fixtures/src/billing.rs:84-90`, `persistence/migrations/0003_core_audit.sql:39-48`.
- Issue: each synthetic invoice draws 4 jobs with replacement from its client's jobs, including for non-void invoices.
- Why it breaks: `CREATE UNIQUE INDEX ... ON invoice_line(job_id)` would likely fail on synthetic datasets and archives. It would also block re-billing after a void, because voidness lives on `invoice`.
- Fix: keep active billing in its own table, `job_billing(job_id TEXT PRIMARY KEY REFERENCES job(id), invoice_id ..., invoice_line_id ...)`. Insert on issue (or on draft, per the spec decision) and delete on void. Do not backfill in SQL if it could conflict (and see C1). Fix the fixture generator to bill each job once, and define how legacy duplicates are treated.

**C3. The finance tables cannot hold FR-FIN**
- Where: `0003_core_audit.sql:26-68`.

| Requirement | Missing |
|---|---|
| FIN-01/02 | due date, issue timestamp, void date and reason, original snapshot |
| FIN-03 | legal document number separate from the internal `code` |
| FIN-05 | credit notes, refunds, refund allocations |
| FIN-06/15 | ordered components (tax, discount, markup, expense) |
| FIN-07/10 | payment and refund base value, rate, rate provenance; cross rate |
| FIN-08 | realized FX result and policy version per allocation |
| FIN-12/16 | non-cash adjustments; fee decomposition status |
| FIN-04 | allocation date and reversal |
| FIN-13 | batch run and per-item outcome |

- Also: `invoice_line.unit_price_minor INTEGER NOT NULL` cannot hold a per-word rate such as 0.085. `code`, `issue_date`, `total_minor` and `base_total_minor` are `NOT NULL`, which constrains drafts, above all foreign-currency drafts with no rate yet.
- Fix: prefer `ADD COLUMN` plus new tables. Add `invoice_line.rate TEXT` and write 0 to the old column, as `job` does (`0004_business_core.sql`, comment above the `job` ALTERs). Settle the draft representation in the spec.
- If a `NOT NULL` must be relaxed: the finance tables are referenced only by each other, so create new, copy, drop children first and rename should work inside the current runner. This is not verified. Keep column order, because export of schemas 3 and 4 checks it.

## Important

**I1. Numbering supports only one fixed series per document kind**
- Where: `persistence/src/records.rs` `allocate_code` and `domain/src/identity.rs` `HumanCode`.
- Issue: the format is fixed `PREFIX-000001` with a unique prefix per series. There are no client-specific sequences, suffix or reset period, and `parse` rejects legacy forms.
- Fix: keep `code` as the internal identifier. Add `numbering_sequence(scope, client_id, period, prefix, suffix, next_value)` and `document_number(number TEXT, ..., UNIQUE)`, holding legacy numbers as free text. Allocate inside the issuing write transaction, with `UPDATE ... RETURNING` as today. Credit note, refund and adjustment series need `code_series` rows and `CodeSeries` variants.

**I2. Nothing enforces immutability of issued records**
- Where: `persistence/src/repo/work.rs:386-403` (`update_work_row` writes every column).
- Why: copying this pattern for invoices lets any caller rewrite posted amounts and rates (FIN-02, MC-03).
- Fix: expose only narrow transitions (`issue`, `void`), each with `WHERE id=?1 AND status=?` and a changed-row check, as `mark_converted` does. Permit full replacement only for drafts. Keep allocations and FX rows insert-only, with reversal rows for corrections. Consider triggers as a backstop; they enter the schema fingerprint.

**I3. Batch operations lack primitives**
- Where: `store.rs:196`, `persistence/src/repo/idempotency.rs`.
- Issue: the idempotency record holds only `result_ids`, so a replay cannot rebuild a failure report. `atomically` is `pub(crate)` and hands out a `&Connection`, so the application layer cannot isolate items with savepoints.
- Fix: decide between all-or-nothing and per-item outcomes. For per-item, add a port-level savepoint. Persist `batch_run` and `batch_item` and replay from them.

**I4. Each new table or column has several registration points**
- `persistence/src/migrations.rs:23-35`: `SUPPORTED_SCHEMA`, `CHAIN`, a new `SCHEMA_5_FINGERPRINT`; retain 3 and 4 in `ARCHIVE_FINGERPRINTS`.
- `persistence/src/dictionary/mod.rs:19,97-120`: `since` is hard-coded to 4; generalise it, add entries in Italian and English, keep name order.
- `records.rs:21,84`: `TOTALS`, `CODED`, `counts`; also `probe_query` if oracles change.
- `bulk_load.rs:13`: `MUST_BE_EMPTY` and loaders.
- `application/src/reconcile.rs:202`: table list.
- `persistence/src/schema4_tests.rs`: `UNCOUNTED`, `UNIT_PRICES`, `NOT_CODED`.
- `audit_event` carries no payload, so store the void reason in a business table. Keep it out of the audit row.

**I5. Existing values do not match M4 semantics**
- `invoice.status` stores `paid`, and `fixtures/src/billing.rs` sets it, while FIN-01 derives payment status from allocations.
- Fix: derive settled and overdue at read time. Treat stored `paid` as legacy `issued`, and do not rewrite it in the migration (see C1).
- `records::totals` sums every row, including draft and void. It is a reconciliation checksum; do not reuse it for FIN-14 account views.

**I6. Large repositories and repeated row helpers**
- `repo/work.rs` (1139 lines), `repo/crm.rs` (1064), `repo/pricing.rs` (955), tests included.
- There are four row-reading helpers: `crm.rs:277`, `pricing.rs:149`, `quotes.rs:149`, `work.rs:337`.
- Fix: move one helper to `repo/mod.rs`. Create `repo/invoices.rs`, `payments.rs`, `credits.rs` and `numbering.rs`, plus `dictionary/finance.rs`. Do not grow `records.rs` or `bulk_load.rs` further without splitting.

**I7. Test coverage gaps**
- No property tests in `persistence`; `proptest` is in the workspace, used by `domain` and `backup`.
- Concurrency covers code allocation only (`persistence/tests/records.rs:229`).
- Needed: two writers over-allocating one invoice; concurrent issue of the same job; numbering across a period reset; rollback leaving no number, allocation or audit row; kill before commit on issue and on batch (`fault::reach` is used only by migrations); replay of a keyed batch; rate change leaving posted rows byte-identical (MC-03).

## Suggestion
- **S1.** `0003_core_audit.sql:43`: `invoice_line.job_id` has no index. Add it, plus `invoice(created_at, id)` and `invoice(status, due_on)` for keyset lists, following `work.rs` `list_jobs`.
- **S2.** `persistence/src/connection.rs:11`: the busy timeout is 3 s. A long batch write will return `Busy` to other callers. Cap the batch size and test it.
- **S3.** `0004_business_core.sql` style: enforce in SQL only what every dataset already satisfies (`CHECK(amount_minor > 0)` on new tables). Check cross-client and over-allocation rules in the application, inside the write transaction.

## What is done well
- The migration runner and pinned fingerprints fail closed and are covered by kill, disk-full and tamper tests.
- `schema4_tests.rs` forces every table, money column and coded column to be registered.
- Money is summed in Rust with `i128`, and code allocation is transactional and audited.

## Spec Inputs

**Affected components**
- `persistence/`: `migrations/0005_*.sql`, `migrations.rs`, `records.rs`, `bulk_load.rs`, `dictionary/`, `repo/`, `store.rs`, `staged.rs` and `export.rs` (via version pins).
- `application/`: `ports.rs`, new store traits, `audit.rs`, `restore.rs`, `reconcile.rs`.
- `domain/`: `summary.rs`, `fixtures.rs`, `unknown.rs`. `fixtures/`: `billing.rs`.

**Patterns to follow**
- Additive migration; canonical decimal `TEXT` and integer minor units; `STRICT` tables.
- Keyed writes through `mutate`; guarded state transitions; keyset paging.

**Anti-patterns**
- Full-row updates of posted records; SQL money sums; new money defaults or backfills.
- Deriving financial views from `records::totals`; editing shipped migrations.

**Integration constraints**
- Schema 3 and 4 archives must export, restore and upgrade unchanged.
- The pre-upgrade backup runs on a schema 4 store, so its pins must be retained.
- One write transaction per issue or posting, numbering included.

**Blocking tech debt**
- C1, C2 and C3 need design decisions before migration 5 is written.
- I4 (`since` hard-coded to 4) blocks dictionary registration.

**Test coverage baseline**
- About 150 `#[test]` functions in `persistence` (counted statically, not run).
- Strong on migration, export, backup catalogue and repositories.
- None on invoice, payment or allocation behaviour beyond loading and summaries.

