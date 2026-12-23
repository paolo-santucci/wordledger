> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-SPEC] WordLedger M4 — Financial lifecycle, FX and corrections

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md  # path to LP-spec if this SP derives from a long-plan phase
milestone: 4       # milestone number from LP-plan, if applicable
```

**Date**: 2026-12-13
**Authors**: sp-pm · sp-architect · sp-qa
**Approved by**: <name, YYYY-MM-DD> · <name, YYYY-MM-DD>
**Status**: archived
**Archived-date**: 2026-12-14
**Plan ref**: `${docs-root}/plans/sp-20261213-wordledger-m4-financial-lifecycle-plan.md`

---

## 1. Context & Problem

**Problem.** After M3 a translator can hold clients, prices, quotes and completed jobs but cannot turn them into money. There is no way to invoice a job, number a document, record a receipt, credit or refund, see what a client owes, or see what exchange rates did to the result. The schema holds only placeholder invoice, payment and allocation tables, filled by synthetic fixtures: they cannot express legal numbers, credits, refunds, components, payment-side exchange rates or reversals, and no job operation knows about billing.

**Who is affected, how often.** The single WordLedger user (a translator or small translation business, one business dataset): invoicing and payment recording are recurring weekly-to-monthly work, batch invoicing is typically month-end [ASSUMED]. A wrong total, a duplicated number or a twice-billed job is a visible error towards a client and is hard to undo once stored. M5 (documents and templates) renders the values M4 posts, so M4 is their only authority.

**Outcome.** Quote to jobs to invoice to payments to credit, refund and correction reconciles to the minor unit (MC-01); rounding, residual, allocation, numbering and concurrency properties hold (MC-02); and changing a catalogue rate changes no posted amount and no realized difference (MC-03).

**In scope** (parent LP milestone 4: FR-FIN-01 to FR-FIN-16, FR-DOM-04, FR-DATA-08; product rules v0.18 §5, FIN-01 to FIN-11):

- Invoice drafts, issue, void and correction; billing eligibility and job billing locks.
- Legal numbering for invoices and credit notes.
- TO3000-compatible calculation with ordered components, multi-currency amounts and rate snapshots.
- Payments, many-to-many allocation, unallocated cash, non-cash adjustments, bank fees, reversals.
- Credit notes and refunds, realized and potential FX, a manual rate catalogue.
- Batch invoicing and mass payment linking.
- Client account view, fixed financial summaries and their CSV/JSON export.
- GUI and CLI for the above, through the typed backend; audit; preservation of pre-M4 data and older archives.

**Out of scope:**

- Document rendering, templates, PDF/A, issuance journal and printed client statement (M5).
- MCP tool catalogue and Action Proposals (M6). MCP gains no definitive financial operation.
- TO3000 import, including FIN-FX-T06 (M6); GUI completion items such as dashboard widgets and saved views (M6).
- A business-expense register with supporting files (no parent FR assigns it to M4, see OQ-20). Invoice expense components and bank fees are in scope.
- Reusable tax, discount and payment-method catalogues; time tracking to invoice; reminders and dunning; client invoice threshold and period enforcement.
- Refunding an unallocated advance, offsetting a credit against another invoice, deleting issued records.
- Electronic invoicing, SDI, statutory accounting and fiscal compliance (EXCL-FISCAL); online rate feeds.

---

## 2. Functional Requirements

Parent requirement IDs are in parentheses. Amounts in acceptance tests are decimal values; rates are base-currency units per one document-currency unit; the base currency is EUR unless stated.

### Invoicing

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-01 | A job is eligible for invoicing only when it is completed, not cancelled, not under active billing and has a known currency and a stored agreed amount, and every other job is listed as excluded with its reason (FR-FIN-01) [ASSUMED, OQ-02]. | Must |
| FR-02 | A draft invoice holds one or many eligible jobs of exactly one client and one currency, with one line per job copied from the stored job snapshot (decimal rate, quantity, unit, amount) and never repriced from the catalogue (FR-FIN-01). | Must |
| FR-03 | A job placed on a draft invoice is reserved by it until the line is removed, the draft is discarded or the invoice is voided, so no job is ever under two active billings (FR-FIN-01) [ASSUMED, OQ-03]. | Must |
| FR-04 | A draft invoice can be edited and discarded without consuming any document number (FR-DOM-04) [ASSUMED, OQ-03]. | Must |
| FR-05 | Issuing an invoice is a confirmed operation that atomically takes an explicit issue date, requires a rate when the currency differs from the base currency, assigns the document number and freezes the client facts, lines, components, totals and rate (FR-FIN-01) [ASSUMED, OQ-07]. | Must |
| FR-06 | An issued invoice has a due date equal to the issue date plus the client's payment terms (30 days when the client has none) unless the user enters another due date on or after the issue date (FR-FIN-01) [ASSUMED, OQ-23]. | Must |
| FR-07 | Invoice status is stored only as draft, issued or void, while settled, overdue and partially settled are derived from allocations, credits, adjustments, the due date and the injected clock (FR-FIN-01). | Must |
| FR-08 | The financial fields of an issued invoice, credit note, payment, allocation or refund cannot be changed by any operation, and corrections are new linked records (FR-FIN-02). | Must |
| FR-09 | A billed job cannot be repriced, reopened, cancelled or reassigned, while its non-financial fields stay editable (FR-FIN-02). | Must |
| FR-10 | Voiding an issued invoice requires a reason, is refused while active allocations, credit notes or adjustments exist, retains the record, number, void timestamp and full frozen content, releases its jobs and removes it from turnover and open balances (FR-FIN-02) [ASSUMED, OQ-08]. | Must |
| FR-11 | The user can correct a voided invoice by creating from it a new draft that is linked to the original, holds the same jobs when still eligible and receives its own new number when issued (FR-FIN-02). | Must |

### Numbering

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-12 | Invoices and credit notes each have their own legal-number sequence, global by default, with an optional client-specific sequence that takes precedence for that client (FR-FIN-03) [ASSUMED, OQ-04]. | Must |
| FR-13 | Each sequence has a configurable prefix, suffix, minimum digit width and next value, and resets never, yearly or monthly based on the document date (FR-FIN-03) [ASSUMED, OQ-05]. | Must |
| FR-14 | A legal number is allocated only inside the committing issue transaction, is unique for its document type, is distinct from the internal code and is never reused (FR-DOM-04) [ASSUMED, OQ-06]. | Must |
| FR-15 | Existing internal and legacy document codes are preserved verbatim and new numbering skips no record and collides with none (FR-FIN-03). | Must |

### Calculation

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-16 | By default the invoice total is the sum of individually rounded job amounts, plus signed discounts and markups each computed on that same subtotal, plus taxes each computed on the net and rounded separately without compounding, plus non-taxable expenses after tax (FR-FIN-15). | Must |
| FR-17 | Taxes, discounts, markups, adjustments and expenses are stored as ordered components with label, percentage or fixed amount, basis, taxable flag and resulting rounded amount, applied in the order lines, minimum fee, discounts and markups, taxable adjustments, taxes, non-taxable items (FR-FIN-06) [ASSUMED, OQ-09]. | Must |
| FR-18 | A client minimum fee with invoice scope raises the line subtotal to the minimum through a visible component when the currencies match, and a job-scope minimum already in a job amount is never applied again (FR-FIN-06). | Must |
| FR-19 | Every posted amount stores currency, scale, exact amount, base-currency amount and, when currencies differ, an applied rate snapshot with direction (base units per one unit), effective date and source (FR-FIN-07). | Must |

### Payments, allocation, FX and non-cash

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-20 | A payment records the actually received positive amount, currency, date, client, method, reference and base value under its own code, and exists with or without allocations (FR-FIN-04). | Must |
| FR-21 | Payments and invoices allocate many-to-many with positive exact amounts, at registration or later, with an effective date no earlier than both the payment date and the invoice issue date (FR-FIN-04) [ASSUMED, OQ-13]. | Must |
| FR-22 | Allocation is refused when it would exceed either the invoice's outstanding amount or the payment's unallocated amount, cross clients, or target a draft or void invoice (FR-FIN-04). | Must |
| FR-23 | A cross-currency allocation or refund allocation stores both native amounts entered and confirmed by the user, both rate snapshots and the derived implied cross rate, and no suggested value settles anything without that confirmation (FR-FIN-10). | Must |
| FR-24 | Each posted payment allocation records signed realized FX equal to allocated gross payment base value minus allocated historical invoice base value, with rates, dates, provenance and calculation-policy version (FR-FIN-08). | Must |
| FR-25 | Base values of partial settlements are computed cumulatively from the stored base total in persistent registration order, independently per document side, rounding half away from zero, so partials plus residual equal the total exactly (FR-FIN-09). | Must |
| FR-26 | Reversing an allocation, with a reason and effective date, appends a linked reversal and atomically appends audited adjustments to the affected later shares and realized FX without editing any posted row (FR-FIN-09) [ASSUMED, OQ-13]. | Must |
| FR-27 | A payment or refund recorded in error can be reversed, with a reason, only after its allocations are reversed, and stays visible with its code while leaving cash totals (FR-FIN-02) [ASSUMED, OQ-14]. | Must |
| FR-28 | A bank fee is recorded on a payment or refund with its own amount, currency, base value, rate and date, and gross, fee and net cash are each reported while FX uses gross (FR-FIN-12). | Must |
| FR-29 | A cash movement known only as a net amount is stored as observed, flagged incomplete, with gross, fee and dependent realized FX shown as unavailable rather than zero or invented (FR-FIN-12) [ASSUMED, OQ-15]. | Must |
| FR-30 | Write-off, rounding and legacy phantom-payment adjustments reduce an invoice's open balance as explicit non-cash records with a reason, never counting as cash, fee or realized FX, and are reversible by a linked record (FR-FIN-16) [ASSUMED, OQ-16]. | Must |

### Credit notes and refunds

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-31 | A credit note is drafted against one issued, non-void invoice as a full credit or a net amount per invoice line, applying the original tax and adjustment rates and historical FX rate, and cumulative credits never exceed the invoice total (FR-FIN-05) [ASSUMED, OQ-11]. | Must |
| FR-32 | Issuing a credit note is a confirmed operation that assigns its legal number, freezes its content and splits it into a reduction of unpaid principal first and a refundable remainder capped by cash received on the invoice less refundable credit already granted, realizing no FX (FR-FIN-05) [ASSUMED, OQ-12]. | Must |
| FR-33 | An issued credit note with no active refund allocation can be voided with a reason, restoring the invoice balance and retaining its number and history (FR-FIN-05). | Must |
| FR-34 | A refund records actual outgoing money under its own code and allocates many-to-many against refundable credit of the same client without exceeding either side (FR-FIN-05). | Must |
| FR-35 | Each refund allocation records signed realized FX equal to allocated historical refundable-credit base value minus allocated gross refund base value (FR-FIN-08). | Must |

### Rates and valuation

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-36 | The user can add and supersede dated, manually entered exchange rates against the base currency, used only as suggestions and for valuation, never altering a posted record (FR-FIN-11). | Must |
| FR-37 | Potential FX can be valued at any as-of date on open receivables and unrefunded refundable credit, using the balances effective on that date and the latest rate dated on or before it, without writing anything (FR-FIN-11) [ASSUMED, OQ-22]. | Must |
| FR-38 | A position with no applicable rate is reported as unavailable with its currency and native exposure, and every aggregate containing it is marked incomplete (FR-FIN-11). | Must |
| FR-39 | The base currency cannot be changed once any posted financial record exists (FR-FIN-07). | Must |

### Batch operations

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-40 | Batch invoicing selects eligible jobs by client, project or job, previews included and excluded IDs with reasons and amounts grouped by client and currency, and on confirmation creates one draft per group (FR-FIN-13) [ASSUMED, OQ-17]. | Must |
| FR-41 | Mass payment linking records or selects several payments with their allocations, previewing each item and requiring the user to enter and confirm every actual received amount (FR-FIN-13). | Must |
| FR-42 | Each batch item is applied all-or-nothing, and the batch persists a per-item outcome report that a retry with the same key returns unchanged without repeating any effect (FR-FIN-13) [ASSUMED, OQ-17]. | Must |

### Accounts, controls, audit and legacy data

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-43 | A client account view lists invoices, credit notes, payments, refunds, adjustments and balances with native and base amounts, unallocated cash and unrefunded credit (FR-FIN-14). | Must |
| FR-44 | Built-in period summaries show net turnover, gross cash receipts, refunds, bank fees, non-cash adjustments, realized gains, losses and net, and potential FX as separate figures in native and base currency (FR-FIN-14) [ASSUMED, OQ-16]. | Must |
| FR-45 | The account view, summaries, realized FX detail and valuation can be exported as CSV and JSON with currencies, rates, dates, policy version and completeness indicators (FR-FIN-14). | Must |
| FR-46 | A read-only settlement simulation returns the amounts, base shares, balances and realized FX that a proposed allocation or refund would produce, without storing anything or reserving a number (FR-FIN-07). | Must |
| FR-47 | Every definitive financial operation requires a dry-run plan showing exact amounts, rates, numbers as provisional and affected records, then a confirmation that is refused if any of them changed (FR-FIN-02). | Must |
| FR-48 | Every financial write, numbering allocation, void, reversal, correction and batch run is audited by operation and record identifiers in the same transaction, without amounts, names, reasons or other business payload (FR-DATA-08). | Must |
| FR-49 | Definitive financial operations are available only through the GUI and confirmed CLI commands, are never exposed to MCP, and follow each interface's access mode (FR-FIN-02). | Must |
| FR-50 | Invoice, payment and allocation records created before M4 are preserved unchanged and read-only, count legacy billed jobs as billed, read a legacy paid status as settled and flag missing evidence or duplicate billing (FR-FIN-01) [ASSUMED, OQ-18]. | Must |

### GUI

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-51 | The GUI provides invoice list, draft, review, detail, void and correction screens driven only by backend values (FR-FIN-01) [ASSUMED, OQ-19]. | Must |
| FR-52 | The GUI provides payment list, recording, allocation, correction, review and detail screens, including dual-currency and bank-fee entry (FR-FIN-04). | Must |
| FR-53 | The GUI provides credit note and refund list, draft, review and detail screens showing the split between balance reduction and refundable credit (FR-FIN-05). | Must |
| FR-54 | The GUI provides batch invoicing and batch payment screens with preview, explicit commit and the per-item report (FR-FIN-13). | Must |
| FR-55 | The GUI provides the client account, fixed financial summaries, realized FX, potential FX, exchange-rate and numbering settings screens (FR-FIN-14). | Must |

Priority key — **Must**: blocks acceptance. **Should**: included if it does not jeopardise the deadline. **Could**: deferred unless trivial.

---

## 3. Non-Functional Requirements

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-01 | Performance | Finance reads and simulations stay bounded on large datasets [ASSUMED] | Release build, synthetic fixture with 100k jobs: list first page ≤500 ms p95, detail ≤150 ms p95, client account ≤1 s p95, preview of a 500-item batch ≤2 s p95, full period summary or valuation ≤5 s p95; no page above 500 rows; dataset, hardware and git SHA recorded |
| NFR-02 | Exactness | Money, rates and quantities use exact checked arithmetic | 0 minor-unit differences against hand-written expected values for all FIN-T and FIN-FX-T ids in M4 scope; 0 binary floating-point types on money paths; 0 unchecked overflow |
| NFR-03 | Maintainability | Property and concurrency suites for rounding, cumulative residuals, allocation, numbering and concurrent posting (MC-02) | ≥10000 cases per property; ≥100 iterations with ≥2 independent processes giving 0 duplicate or skipped numbers, 0 over-allocations and 0 double billings; cargo fmt --check, clippy -D warnings, cargo test and tests/check_architecture.py with 0 failures |
| NFR-04 | Durability | Each posting, issue, reversal and batch item is atomic | Process kill and injected failure at every write step: 0 partial records, 0 consumed numbers without a document, 0 lost acknowledged commits |
| NFR-05 | Compatibility | Schema 3 and schema 4 datasets and archives still restore and upgrade; new records survive backup, restore and export | 0 reconciliation mismatches for populated schema 3 and 4 archives; 0 count or per-currency total differences after a round trip; 100% of new tables in the data dictionary, export and counts; no stored legacy value rewritten |
| NFR-06 | Security | No new arbitrary SQL or filesystem access; no business payload in logs or audit | 0 definitive financial operations reachable from MCP; 0 amounts, names or reasons in logs and audit (test scan) |
| NFR-07 | Accessibility | M4 GUI workflows are keyboard-complete, with names on controls and no colour-only status or gain/loss | 100% of M4 GUI actions keyboard reachable; contrast ≥4.5:1 text and ≥3:1 non-text; no clipping at 900x640 and 200% in it and en |
| NFR-08 | Localization | Italian default and complete English, with identical amounts | 0 missing or placeholder-inconsistent catalog entries; 0 amount differences between languages; locale formatting at the UI boundary only |

---

## 4. Architecture Overview

<!-- OWNER: sp-architect. Do not modify sections 1, 2, 3, 7, 8. -->

**Binding architecture decisions.** Every implementation task follows these. The assumptions behind them are recorded in §8 OQ-26 to OQ-42. "Legacy" always means a row of the schema-3 tables `invoice`, `invoice_line`, `payment` and `allocation`.

| ID | Decision | Resolves |
|----|----------|----------|
| AD-01 | **M4 finance lives in new `fin_*` tables; the schema-3 finance tables become read-only legacy evidence.** Migration `0005_finance.sql` only creates tables, indexes and triggers and inserts three `code_series` rows (an uncounted table). It runs no `ALTER TABLE`, rebuilds nothing, seeds no counted row and backfills nothing. A schema-3 or schema-4 archive therefore has, after migration, the same counts, totals and unknown values plus the one `schema.migrate` audit row, which is exactly what `restore.rs upgrade_staged` already expects. No M4 operation reads a legacy row for writing; no M4 operation targets a legacy row (FR-50, OQ-18). | B1, B3, persistence C1/C3, app C1 |
| AD-02 | **One table per document kind with a stored lifecycle `draft \| issued \| void`** (`fin_invoice`, `fin_credit_note`). A draft is mutable and has an internal code from the existing series (`invoice` IV, new `credit_note` CN) but no legal number, totals or rate. Issue freezes the client facts, lines, components, totals, base value and rate snapshot in one guarded transition (`UPDATE … WHERE status = 'draft'` with a changed-row check). Discard deletes the draft rows; the internal code stays allocated forever (FR-06 of M2). Settled, partially settled and overdue are never stored (FR-07). SQLite triggers refuse any update of frozen columns, and any delete, once a document is no longer a draft; posting tables are insert-only by trigger. | FR-02–08, I2 (persistence), I3/I4 |
| AD-03 | **Active billing is a row in `fin_job_billing(job_id PRIMARY KEY)`**, inserted when a job is put on a draft line and deleted when the line is removed, the draft discarded or the invoice voided. The primary key makes double billing impossible under any concurrency. A job on a non-void legacy invoice line is "billed (legacy)" by derivation, never by a written row. Job price changes, client or currency changes, reopen, cancel and project reassignment are refused with `JOB_BILLED` while either holds (FR-09). | B4, B5, app C3, FR-01/03/09 |
| AD-04 | **Legal numbering is separate from internal codes.** `fin_numbering_sequence` (scope: global or one client; prefix, suffix, digits, reset) has one counter per period in `fin_numbering_counter`, and every allocated number is a row of `fin_document_number` with a partial unique index on `(document_kind, number)`. The number is taken only inside the committing issue transaction (`UPDATE … RETURNING`), so a dry run, a refusal, a rollback or a killed process consumes nothing. A plan shows the next number as **provisional and outside the plan token**, so a concurrent issue never makes another user's plan stale. The global default sequences are created inside the first issue that needs them, never by the migration. | FR-12–15, C3 (domain), I1/I5 |
| AD-05 | **Calculation is one pure function, `wl_domain::finance::calculate`** (§5.4 ALG-2), used for drafts, previews, issue and credit notes. Issued documents store every computed amount (each component's basis and amount, totals, base total) and are never recalculated. | FR-16–18, C4 (domain) |
| AD-06 | **Every settlement is one `fin_settlement` with one or two legs**, each leg on the ledger of one record (invoice, credit note, payment or refund). Each ledger allocates its stored base total cumulatively in leg order (FIN-07, ALG-5). The difference between the two legs is realized FX for payment and refund allocations and a rounding residual for a credit-note reduction (never FX). A reversal is a `fin_reversal` row plus appended `fin_share_adjustment` rows (the *conguaglio*) for the reversed legs and for every later leg whose cumulative share changes. No posted row is ever updated. | FR-21–26, FR-30, FR-35, C2 (domain), I1 |
| AD-07 | **Credit-note base values come from two cumulative sequences** (ALG-7): the credit note's base total is its share of the invoice base in the invoice's credit sequence; its reduction part is the first entry of its own ledger; refunds consume the rest. Credit notes of one invoice are voided latest first, so a void never re-targets another credit note's base. This conserves exactly in every order (§5.4, "Conservation"). | OQ-11, FR-31–35 |
| AD-08 | **Rates are immutable snapshots.** `fin_rate_snapshot` rows (currency, base currency, rate, direction `base_per_unit`, effective date, source, optional catalogue row) are insert-only and referenced by documents, cash movements and fees. The catalogue `fin_exchange_rate` only suggests and values; superseding a catalogue rate changes no snapshot (MC-03). | FR-19, FR-23, FR-36, I2 (domain) |
| AD-09 | **Financial plans carry typed amounts.** `PlanBody` and `Plan` gain `financial: Option<FinancialPreview>`, **bound into the token**, and `provisional: Vec<ProvisionalNumber>`, **not bound**. Every record a financial operation reads for a decision is in `affected` with its revision, and every record it changes has its revision bumped in the same transaction, so a concurrent allocation, credit or job change turns a reviewed plan into `PLAN_STALE`. `Execution::Owner` is refused for every `Financial` operation and for `batch.invoice_commit`: the GUI sends `DryRun`, shows the plan, then sends `Confirm(token)`. | B6, adapters C1/C2, app I1 |
| AD-10 | **Pure simulations are their own Read operations** (`invoice.calculate`, `settlement.simulate`, `batch.*_preview`, `finance.valuation`), available in Read-only. They call the same functions as the plans, so a simulation and the later posting give identical values. `--dry-run` of a `Confirm` operation keeps needing Read & write, as in M3 (OQ-29). | B7, adapters C3, FR-46 |
| AD-11 | **Batches commit per item.** A confirmed batch first stores `fin_batch_run` and one `fin_batch_item` per item (request JSON, status `pending`) with the idempotency record, then applies each item in its own write transaction that also marks the item `applied` or, after a rollback, `failed` with a reason code. A retry with the same key resumes the pending items and returns the stored report. At most 500 items. Batch invoicing only creates drafts. | B6, I2 (app), I3 (persistence), FR-40–42 |
| AD-12 | **Audit by identifier.** The runner still writes one row per operation (subject = primary record) and, new, one row with detail `affected` for each further record the operation changed (`Audited::also_affected`). Number allocation writes its own `number.allocate` row, as `code.allocate` does. Reasons, amounts and names live only in business tables. | FR-48, I3 (app) |
| AD-13 | **Business dates are explicit `CivilDate` values in requests** (issue, due, received, paid, effective, voided, rate, as-of). The only "today" is derived for overdue and for defaults by a new port `LocalCalendar`, implemented in `wl-persistence` as `SELECT date(?1, 'unixepoch', 'localtime')` over the injected clock's instant, so the OS time zone is used without a new crate and tests stay deterministic (OQ-23). | I4 (domain) |
| AD-14 | **Module boundaries.** Arithmetic only in `wl_domain::finance`; contract only in `wl_backend_api::finance`; use cases in `wl_application::finance::*` behind narrow ports (one per aggregate, no default bodies); SQL only in `wl_persistence::repo::finance::*`; `wl-backend-local` composes `FinanceBackend` in its own module. No new workspace crate and no new external dependency; `tests/check_architecture.py` gains only source rules (§4.1). | S1 (app), I6 (persistence), constraint 1 and 16 |
| AD-15 | **Synthetic data follows the new invariants.** Fixture generator version 3 writes M4 rows only (each completed job billed at most once, planted void-and-rebill, cross-currency, partial, credit and refund cases) and no legacy finance rows. Legacy behaviour is exercised by a committed synthetic schema-4 store, `tests/fixtures/schema/v4-rows.sql`, with a stored `paid` status, a job on two invoices, a cancelled job on an invoice and a payment without rate. | B4, I1 (fixtures), I7 (app) |
| AD-16 | **The base currency is `business_setting.default_currency`.** Only the GUI-only `settings.set_base_currency` changes it, and it is refused once any `fin_*` document has been issued, any `fin_payment` or `fin_refund` exists, or any legacy invoice or payment row exists (FR-39). | FR-39 |
| AD-17 | **Reports are computed in Rust from rows**, never with SQL sums, using checked domain arithmetic. Unavailable values are typed (`Availability::Unavailable(reason)`), never zero, and every aggregate carries `complete: bool`. Exports are rendered by the application (CSV via the existing `csv` dependency of persistence behind a port, JSON via the fingerprinter's canonical JSON); the CLI prints them to stdout, and only the GUI-only `save_export` writes a file. | FR-38, FR-44–45, constraint 1 |

<!-- CANON GAP: no canon view defines payment or refund reversal or credit-note void (OQ-25). V111 hosts allocation and movement reversal, V142 gains a void action modelled on V90. -->

### 4.1 Components involved

| Component | New / Existing | Role in this feature |
|-----------|---------------|----------------------|
| `crates/domain` | Existing | New module `finance/`: `percent.rs` (`Percent`), `calculation.rs` (ALG-2/3), `fx.rs` (`RateSnapshot`, `to_base`, `implied_rate`), `ledger.rs` (ALG-5), `settlement.rs` (ALG-6), `credit.rs` (ALG-7), `balance.rs` (ALG-8), `valuation.rs` (ALG-9), `numbering.rs` (ALG-11), `codes.rs` (new code sets). `time.rs` gains `CivilDate::checked_add_days`; `money.rs` gains `zero`, `checked_neg`, `checked_sum`. `summary.rs` gains the new `RecordCounts` fields, each `#[serde(default)]`. Legacy `InvoiceStatus` stays as is. |
| `crates/backend-api` | Existing | New `finance.rs` (DTOs, `FinanceBackend`, `FinanceSettingsAdmin`); `registry.rs` rows and `FieldId`s (§5.1.1); `error.rs` new `RuleViolation`s; `plan.rs` `FinancialPreview`, `ProvisionalNumber`, new `RecordKind` and `ConsequenceCode` values; `values.rs` new identifiers and `Availability`; `query.rs` finance queries; `work.rs` adds `JobBilling` to `JobRow` and `JobView`; `mock.rs`; `CONTRACT_VERSION = 2`. |
| `crates/application` | Existing | New `finance/` with `ports.rs` (`InvoiceTx`, `CreditTx`, `CashTx`, `LedgerTx`, `NumberingTx`, `RateTx`, `FinanceReportTx`, `BatchTx`, `LegacyFinanceTx`, `LocalCalendar`) and services `eligibility.rs`, `invoices.rs`, `credits.rs`, `numbering.rs`, `cash.rs`, `settlement.rs`, `rates.rs`, `accounts.rs`, `reports.rs`, `export.rs`, `batch.rs`, `legacy.rs`, `views.rs`. `runner.rs`: Owner refusal, `also_affected` audit rows, `batched`. `ports.rs`: `CodeSeries::{CreditNote, Refund, Batch}` and the `BusinessStore::Tx` bound. `work.rs`: the billing guards. `reconcile.rs`: new tables. |
| `crates/persistence` | Existing | `migrations/0005_finance.sql`; `migrations.rs` (`SUPPORTED_SCHEMA = 5`, `SCHEMA_5_FINGERPRINT`, three archive fingerprints); `dictionary/finance.rs` and a general `since` in `dictionary/mod.rs`; `records.rs` `TOTALS`, `CODED`, `counts`; repositories `repo/finance/{mod,invoices,credits,cash,ledger,numbering,rates,reports,batch,legacy}.rs`, each implementing one port on `SqliteBusinessTx`; `calendar.rs` (`LocalCalendar`); `bulk_load.rs` loaders and `MUST_BE_EMPTY`. |
| `crates/backend-local` | Existing | `business/finance.rs` (`FinanceBackend` for `LocalBackend`, delegation for `GuiBackend`), `business/finance_settings.rs` (`FinanceSettingsAdmin`, GUI only), one line in `business/mod.rs` adding `FinanceBackend` to the composition; `diagnostics.rs` row count over all generated tables; M4 test suites. |
| `crates/fixtures` | Existing | `GENERATOR_VERSION = 3`, schema 5; `billing.rs` rewritten for `fin_*` rows; manifests; `tests/fixtures/expected-manifests.json`. |
| `crates/authorization`, `crates/backup`, `apps/mcp` | Existing | No code change. MCP advertises no finance tool in M4; its registry exposure is set now (§5.1.1) so M6 only adds tools. `backup` gets a manifest compatibility test only. |
| `apps/cli` | Existing | `commands/{invoices,credit_notes,payments,refunds,settlements,finance,rates,batch}.rs`, `args.rs`, `commands/mod.rs` (§5.1.8). Formatting only. |
| `apps/gui` | Existing | Features `invoices`, `credit_notes`, `payments`, `refunds`, `batch`, `accounts`, `rates` and a numbering and base-currency group in `settings`; `widgets/amount.rs` (the one amount and `Availability` formatter, I5 of adapters); routes, worker and i18n registration. |
| `locales/` | Existing | One fragment per new feature (`invoices`, `credit_notes`, `payments`, `refunds`, `batch`, `accounts`, `rates`) in `fragments/`, `it/` and `en/`, plus `field.*` and `rule.*` entries for the new codes. |
| `tests/` | Existing | `check_architecture.py`: `FinanceSettingsAdmin` and `save_export` forbidden in non-test code under `apps/cli` and `apps/mcp`. `check_traceability.py`: an acceptance reference must carry the requirement ID in the test name, and a `PLANNED` row of a closed milestone fails (fixtures I5). `tests/fixtures/financial/`: hand-written expected values. |
| `docs/recovery/`, `apps/gui/recovery/` | Existing | A third command set for schema 5 (§6.3). |

**GUI scope (canon UI-CANON-0.6, text authoritative over images).** Canon names only; layout and states as the canon defines them:

| Feature folder | Views | Canon components |
|---|---|---|
| `invoices` | V18 list, V19 draft, V63 review, V20 detail, V90 void, correction from V20 | C38–C43 grid, C33 line editor, C32 derived amounts, C62 review, C51 + C12 with required reason, C77 rate provenance, C47, C48, C53 |
| `payments` | V23 list, V24 record, V64 review, V140 detail (read-only), V110 cross-currency, V111 allocation and reversal, V113 bank fee | C61, C82, C84, C77, C62, C30 |
| `credit_notes` | V21 list, V22 draft, V65 review, V142 detail with void | C33, C32, C62, C51 + C12 |
| `refunds` | V25 list, V26 record, V66 review, V141 detail, V112 credit and refund allocation | C61, C82, C84, C62 |
| `batch` | V79 batch invoicing, V80 batch payments | C54 wizard, C38–C43, C60 report |
| `accounts` | V53 client account, V89 fixed summaries, V114 realized FX, V115 potential FX, V116 rate unavailable | C44, C83, C32, C38 |
| `rates` | V95 exchange rates, V96 edit rate | C38, C21, C77 |
| `settings` (existing) | V32 numbering sequences and base currency group | C55 settings group, C51 |

Deferred to M6: saved views, sort and grouping, the dashboard and MCP tools.

**Parallel implementation: file ownership.** Each workstream owns its paths exclusively; a later workstream may read but not edit an earlier one's files. "Stubs" means empty modules created by the owner so that later workstreams fill files without touching `mod.rs`.

| WS | Owns (exclusive) | Depends on |
|----|------------------|-----------|
| WS-1 Contract | `crates/backend-api/src/{finance.rs,registry.rs,error.rs,plan.rs,values.rs,query.rs,work.rs,lib.rs,mock.rs}`, `crates/backend-api/tests/{finance.rs,registry.rs,errors.rs}`; `crates/application/src/finance/{mod.rs,ports.rs}` plus stubs of every `finance/*.rs`; `crates/application/src/{lib.rs,ports.rs}`; `crates/application/tests/support/unused_ports.rs` | — |
| WS-2 Domain | `crates/domain/src/finance/**`, `crates/domain/src/{time.rs,money.rs,lib.rs}` and their tests | — |
| WS-3 Schema | `crates/persistence/migrations/0005_finance.sql`, `crates/persistence/src/{migrations.rs,migration_tests.rs,records.rs,schema4_tests.rs}`, `crates/persistence/src/dictionary/{mod.rs,finance.rs}`, `crates/domain/src/summary.rs`, `crates/application/src/reconcile.rs`, `crates/backend-local/src/{diagnostics.rs,diagnostics_tests.rs}`, `tests/fixtures/schema/v4-rows.sql`, `tests/fixtures/archives/v4-plain.zip`, `crates/backend-local/tests/v4_compat.rs`, `docs/recovery/*`, `apps/gui/recovery/*` | — |
| WS-4 Repositories | `crates/persistence/src/repo/finance/**`, `crates/persistence/src/{repo/mod.rs,store.rs,calendar.rs,lib.rs}`, `crates/persistence/tests/finance_*.rs` | WS-1, WS-3 |
| WS-5a Documents | `crates/application/src/finance/{eligibility,invoices,credits,numbering,views}.rs` | WS-1, WS-2 |
| WS-5b Settlement | `crates/application/src/finance/{cash,settlement,rates,accounts,reports,export,batch,legacy}.rs` | WS-1, WS-2 |
| WS-5c Runner and guards | `crates/application/src/{runner.rs,audit.rs,work.rs}`, `crates/application/tests/runner.rs` | WS-1 |
| WS-6 Composition | `crates/backend-local/src/business/{finance.rs,finance_settings.rs,mod.rs}`, `crates/backend-local/tests/{support/samples.rs,mode_matrix.rs,conformance.rs,access_m4.rs}`, `tests/check_architecture.py`, `tests/test_check_architecture.py` | WS-4, WS-5a/b/c |
| WS-7 Fixtures | `crates/fixtures/src/**`, `crates/domain/src/fixtures.rs`, `crates/persistence/src/bulk_load.rs`, `tests/fixtures/expected-manifests.json`, `tests/fixtures/README.md` | WS-2, WS-3 |
| WS-8 Oracles and acceptance | `tests/fixtures/financial/**`, `crates/backend-local/tests/{m4_fin_t,m4_fin_fx_t,m4_mc01,m4_mc03,m4_properties,m4_invariants,concurrency_m4,nfr01_m4}.rs`, `crates/backend-local/tests/support/failing_store.rs`, `crates/backend-local/Cargo.toml` (`[dev-dependencies]` only), `docs/traceability/requirement-test-matrix.md`, `tests/{check_traceability.py,test_check_traceability.py,traceability_contract.py}` | expected-value files: none; suites: WS-6 |
| WS-9 CLI | `apps/cli/src/{args.rs,commands/mod.rs}`, `apps/cli/src/commands/{invoices,credit_notes,payments,refunds,settlements,finance,rates,batch}.rs`, `apps/cli/tests/finance*.rs` | WS-1 (builds against `MockBackend`), WS-6 for process tests |
| WS-10 GUI shell | `apps/gui/src/{shell/routes.rs,shell/navigation.rs,features/mod.rs,worker.rs,messages.rs,i18n/mod.rs,widgets/mod.rs,widgets/amount.rs}`, stub folders for every new feature and the two stub files in `features/settings/` (with their `mod` lines), `locales/fragments/` and per-language fragment stubs | WS-1 |
| WS-11 GUI features | one task per folder: `apps/gui/src/features/<feature>/**` and its three locale fragments; `settings` only adds `features/settings/numbering.rs` and `features/settings/base_currency.rs` | WS-10 |

### 4.2 Component interactions

Crate dependencies (unchanged direction; new modules in bold names):

```mermaid
flowchart LR
    GUI[apps/gui features] --> API[backend-api finance.rs]
    CLI[apps/cli commands] --> API
    MCP[apps/mcp] -. no finance tool in M4 .-> API
    LB[backend-local business/finance.rs] --> API
    LB --> APP[application finance/*]
    APP --> API
    APP --> DOM[domain finance/*]
    PER[persistence repo/finance/*] --> APP
    PER --> DOM
    LB --> PER
```

Issue an invoice (FR-05, FR-14, FR-47): two CLI invocations or one GUI review. No guard or lock is held between them.

```mermaid
sequenceDiagram
    participant A as CLI or GUI
    participant U as UseCase runner
    participant S as finance::invoices
    participant D as domain finance
    participant T as SqliteBusinessTx
    A->>U: issue_invoice(id, rev, IssueInvoice, key, DryRun)
    U->>T: read tx under guard
    U->>S: plan(tx)
    S->>T: InvoiceTx draft, lines, components, client, settings
    S->>D: calculate(lines, minimum fee, components)
    S->>D: to_base(total, RateSnapshot)
    S->>T: NumberingTx peek next number (no write)
    S-->>U: PlanBody(affected invoice + jobs, financial IssuePreview, provisional number)
    U-->>A: Planned(Plan, token over everything except the provisional number)
    A->>U: issue_invoice(..., Confirm(token))
    U->>T: BEGIN IMMEDIATE, idempotency lookup
    U->>S: plan again, compare token
    alt token differs
        U-->>A: PLAN_STALE (exit 6), nothing written
    else equal
        S->>T: insert fin_rate_snapshot
        S->>T: counter UPDATE RETURNING, insert fin_document_number, audit number.allocate
        S->>T: write component amounts, then draft to issued with frozen fields
        U->>T: audit invoice.issue, idempotency record, COMMIT
        U-->>A: Applied(InvoiceDetail with legal number)
    end
```

Allocation reversal with conguaglio (FR-26, FIN-FX-T08):

```mermaid
sequenceDiagram
    participant A as CLI or GUI
    participant U as UseCase runner
    participant S as finance::settlement
    participant L as domain ledger
    participant T as SqliteBusinessTx
    A->>U: reverse_settlement(id, target rev, Reversal, Confirm(token))
    U->>T: BEGIN IMMEDIATE
    U->>S: plan
    S->>T: LedgerTx settlement, its legs, both ledgers with every leg and adjustment
    S->>L: retarget(ledger without the reversed leg) for each touched ledger
    L-->>S: base deltas for the reversed legs and for later legs
    S->>S: difference deltas by kind and role (ALG-6)
    S-->>U: PlanBody(affected ledgers' records, SettlementPreview before and after)
    U->>U: token check
    S->>T: insert fin_reversal, insert fin_share_adjustment rows, bump revisions
    U->>T: audit settlement.reverse, one affected row per record, COMMIT
```

Batch payments with per-item commit and resume (FR-41, FR-42):

```mermaid
sequenceDiagram
    participant A as CLI or GUI
    participant U as UseCase runner
    participant B as finance::batch
    participant T as SqliteBusinessTx
    A->>U: commit_payment_batch(request, key, Confirm(token))
    U->>T: tx 1: idempotency lookup
    alt key already used with the same payload
        T-->>U: run id
    else first time
        U->>B: plan whole batch, compare token
        B->>T: insert fin_batch_run and fin_batch_item rows (pending), idempotency record, COMMIT
    end
    loop each pending item, in position order
        U->>T: tx i: BEGIN IMMEDIATE
        B->>T: item still pending?
        B->>T: record payment and allocations (same code as payment.record)
        alt success
            B->>T: item applied with result ids, audit, COMMIT
        else business refusal or injected failure
            U->>T: ROLLBACK, then tx i': item failed with reason code, COMMIT
        end
    end
    U->>T: run finished, COMMIT
    U-->>A: Applied(BatchReport)
```

Older archives (AD-01): restore of a schema-3 or schema-4 archive, and upgrade of an existing store.

```mermaid
flowchart TD
    A[Archive manifest schema_version 3 or 4] --> V[verify_staged at the found version and its pinned fingerprint]
    V --> M[migrate staged copy: 0004 if needed, then 0005]
    M --> X[expected = manifest summary, audit_event + 1]
    X --> R{summary at 5 equals expected?}
    R -->|yes: new fin tables empty, no new totals, no new unknown codes| OK[activate]
    R -->|no| REJ[RECONCILIATION_MISMATCH, nothing activated]
```

### 4.3 Data flow

**MC-01, the end-to-end run, through application operations only** (base EUR; every value is checked against `tests/fixtures/financial/mc01.json`, written by hand):

1. A quote is accepted and converted (M3); its jobs are completed. `invoice.billable_jobs` lists them as eligible.
2. `invoice.create_draft` copies each job's stored pricing into `fin_invoice_line` (rate text, quantity, unit, amount) and inserts `fin_job_billing` rows. `invoice.calculate` and the draft view compute totals with ALG-2; nothing is stored but the inputs.
3. `invoice.issue` (dry run, then confirm) freezes totals, snapshots the rate (USD at 0.92), takes the legal number and writes `base_total_minor`.
4. `payment.record` stores the gross receipt, its own rate snapshot and base value, and any fee. `payment.allocate` appends one settlement per invoice: the invoice leg takes the next cumulative share of the invoice base, the payment leg the next share of the payment base, and the difference is the realized FX (ALG-5, ALG-6).
5. `credit_note.issue` takes its base from the invoice credit sequence, splits it into reduction and refundable parts (ALG-7) and appends the reduction settlement. `refund.record` and `refund.allocate` consume the refundable part; refund FX is credit share minus refund share.
6. `settlement.reverse` and `invoice.void` append reversal and adjustment rows; `invoice.correct` creates a linked draft that is issued with a new number.
7. Reads (`invoice.get`, `account.get`, `finance.summary`, `finance.realized_fx`, `finance.valuation`) derive balances, statuses and FX from posted rows with ALG-8 to ALG-10. Nothing derived is ever written.

**Where each number lives.** Native and base totals of documents and cash movements: their header rows. Cumulative shares: `fin_settlement_leg.base_minor` plus `fin_share_adjustment.base_delta_minor`. Realized FX and residuals: `fin_settlement.difference_minor` plus `difference_delta_minor`. Balances, statuses, potential FX and summaries: computed on read.

---

## 5. API / Contracts / Data Model

<!-- OWNER: sp-architect. -->

### 5.1 New or changed API endpoints

There is no HTTP. "Endpoints" are methods of the typed contract in `crates/backend-api`, `CONTRACT_VERSION` ~ 2 (was 1). The M3 rules still apply: request DTOs are `#[serde(deny_unknown_fields)]` and implement `Fields`; responses derive `Serialize`; request decimals are plain text normalized by the backend; amounts are `Amount { currency, amount }`; every update of an existing record takes `expected_revision`. New for M4:
- Business dates are `CivilDate` (`YYYY-MM-DD`); there is no implicit "today" in a write.
- A rate is always **base-currency units per one unit of the other currency**, as decimal text, scale ≤ 12, > 0.
- A value that cannot be known is `Availability::Unavailable(reason)`, never an amount of zero.
- Lists use the M3 keyset `PageRequest`/`Page<T>` (default 100, maximum 500).

#### 5.1.1 Registry (`registry.rs`)

Rows added to `operations!`. Columns as in M3: class, CLI exposure, MCP exposure, revision rule, keyed, field list. "R" = `Read Read`, "C/—" = `Confirm Hidden`, "W/W" = `Write Write`, "W/—" = `Write Hidden`, "—/—" = `Hidden Hidden` (GUI only).

| Operation codes | Class | CLI/MCP | Revision | Keyed | Fields |
|---|---|---|---|---|---|
| `finance.today`, `invoice.list`, `invoice.get`, `invoice.billable_jobs`, `invoice.calculate`, `credit_note.list`, `credit_note.get`, `payment.list`, `payment.get`, `refund.list`, `refund.get`, `settlement.get`, `settlement.simulate`, `account.get`, `account.activity`, `finance.summary`, `finance.realized_fx`, `finance.valuation`, `fx_rate.list`, `fx_rate.suggest`, `batch.invoice_preview`, `batch.payment_preview`, `batch.get` | Read | R | None | no | NONE |
| `numbering.list` | Read | `Read Hidden` | None | no | NONE |
| `finance.export` | Export | `Read Hidden` | None | no | NONE |
| `invoice.create_draft` | Draft | W/W | None | yes | INVOICE_DRAFT |
| `invoice.update_draft` | Draft | W/W | Expected | no | INVOICE_DRAFT_PATCH |
| `invoice.discard_draft` | Draft | W/— | Expected | no | NONE |
| `invoice.correct` | Draft | W/— | Expected | yes | NONE |
| `credit_note.create_draft` | Draft | W/W | None | yes | CREDIT_DRAFT |
| `credit_note.update_draft` | Draft | W/W | Expected | no | CREDIT_DRAFT_PATCH |
| `credit_note.discard_draft` | Draft | W/— | Expected | no | NONE |
| `batch.invoice_commit` | Draft | C/— | None | yes | INVOICE_BATCH |
| `invoice.issue` | Financial | C/— | Expected | yes | INVOICE_ISSUE |
| `invoice.void`, `credit_note.void` | Financial | C/— | Expected | no | DOCUMENT_VOID |
| `credit_note.issue` | Financial | C/— | Expected | yes | CREDIT_ISSUE |
| `payment.record`, `refund.record` | Financial | C/— | None | yes | CASH_NEW |
| `payment.allocate`, `refund.allocate` | Financial | C/— | Expected (movement) | yes | ALLOCATION |
| `payment.reverse`, `refund.reverse` | Financial | C/— | Expected (movement) | no | REVERSAL |
| `adjustment.record` | Financial | C/— | None | yes | ADJUSTMENT |
| `settlement.reverse` | Financial | C/— | Expected (target document) | no | REVERSAL |
| `fx_rate.add` | Financial | C/— | None | yes | RATE |
| `fx_rate.supersede` | Financial | C/— | Expected | no | RATE |
| `batch.payment_commit` | Financial | C/— | None | yes | PAYMENT_BATCH |
| `numbering.define` | Admin | —/— | None | no | NONE |
| `numbering.update`, `numbering.archive`, `numbering.set_next` | Admin | —/— | Expected | no | NONE |
| `settings.set_base_currency` | Admin | —/— | Expected | no | NONE |
| `settings.get_base_currency` | Read | —/— | — | no | NONE |
| `finance.save_export` | Export | —/— | None | no | NONE |

Changed rows and rules (~ = modified):
- ~ `audited` becomes `!matches!(class, Read | Export)`: an export writes nothing to the dataset. No existing row has class `Export`.
- ~ `job.update`, `job.reopen`, `job.cancel`, `job.reassign`: unchanged exposure; they gain the `JOB_BILLED` rule (FR-09).
- The registry test that every non-create mutation is `RevisionRule::Expected` keeps holding: `settlement.reverse` takes the revision of the settlement's target document, allocations and movement reversals the revision of the payment or refund.

**New `FieldId` codes** (`<entity>.<field>`, the request field names):
- `invoice.*`: client, currency, jobs, components, notes, due_on, issue_on, rate
- `credit_note.*`: invoice, scope, lines, notes, issue_on
- `document.*`: voided_on, void_reason
- `cash.*`: client, currency, date, amounts, rate, fee, method, reference, notes, allocations
- `allocation.*`: document, document_amount, cash_amount, effective_on
- `adjustment.*`: invoice, kind, amount, effective_on, reason
- `reversal.*`: effective_on, reason
- `rate.*`: currency, rate, rate_on, note
- `batch.*`: selection, components, items

Writable lists: `INVOICE_DRAFT` = client, currency, jobs, components, notes, due_on; `INVOICE_DRAFT_PATCH` = jobs, components, notes, due_on; `INVOICE_ISSUE` = issue_on, due_on, rate; `CREDIT_DRAFT` = invoice, scope, lines, notes; `CREDIT_DRAFT_PATCH` = scope, lines, notes; `CREDIT_ISSUE` = issue_on; `DOCUMENT_VOID` = voided_on, void_reason; `CASH_NEW` = every `cash.*`; `ALLOCATION` = every `allocation.*`; `REVERSAL` = both `reversal.*`; `ADJUSTMENT` = every `adjustment.*`; `RATE` = every `rate.*`; `INVOICE_BATCH` = selection, components; `PAYMENT_BATCH` = items. Nested payloads count as one field each (`invoice.components`, `cash.allocations`, `batch.items`). MCP gets the same lists for its two draft operations, which matches CAP-03: draft amounts only through their typed rules.

#### 5.1.2 Errors (`error.rs`, additive)

```rust
pub enum RuleViolation { /* M3 variants unchanged */
    // eligibility and billing
    JobNotCompleted, JobAlreadyBilled, JobBilled, JobLegacyBilled, JobHasNoAmount,
    // documents
    NotADraft, DraftEmpty, TotalNotPositive, NegativeNet, NegativeTaxBasis, DueBeforeIssue,
    RateRequired, RateNotAllowed, DocumentNotIssued, DocumentVoid, VoidBlocked, NotVoided,
    LegacyReadOnly, CreditExceedsInvoice, CreditExceedsRefundable, CreditLineExceeded,
    CreditVoidOrder, CreditNothingLeft,
    // numbering and settings
    NumberCollision, SequenceOverlap, SequenceFormat, NextValueUsed, NumberingNotConfigured, BaseCurrencyLocked,
    // settlement
    OverAllocatedDocument, OverAllocatedCash, AllocationBeforePosting, AmountsRequired,
    SameCurrencyAmountsDiffer, AlreadyReversed, ReversalBeforePosting, ActiveAllocations,
    CreditDependsOnPayment, RefundExceedsCredit, NetOnlyNotAllowed,
    // batches
    BatchTooLarge, BatchEmpty,
}
pub enum FieldReason { /* M3 variants unchanged */ Negative, NotPositive, PercentNotAllowed }
```

| Code | Raised when |
|---|---|
| `JOB_NOT_COMPLETED`, `JOB_ALREADY_BILLED`, `JOB_LEGACY_BILLED`, `JOB_HAS_NO_AMOUNT` | a job put on a draft is not billable (FR-01); the reason codes of `ExclusionReason` have the same names |
| `JOB_BILLED` | job pricing, client or currency change, reopen, cancel or reassign on a job with active or legacy billing (FR-09) |
| `NOT_A_DRAFT` | draft update, discard or issue on an issued or void document (FR-04, FR-08) |
| `DRAFT_EMPTY`, `TOTAL_NOT_POSITIVE`, `NEGATIVE_NET`, `NEGATIVE_TAX_BASIS` | issue or calculation stage refusals (ALG-2) |
| `DUE_BEFORE_ISSUE` | due date before issue date (FR-06) |
| `RATE_REQUIRED`, `RATE_NOT_ALLOWED` | foreign currency without rate, or a rate given for the base currency |
| `DOCUMENT_NOT_ISSUED`, `DOCUMENT_VOID` | settlement or credit against a draft or a void document (FR-22, FR-31) |
| `VOID_BLOCKED` | invoice void with active allocations, credit notes or adjustments; credit void with active refund allocations (FR-10, FR-33). The blockers are listed by `InvoiceDetail.void_blockers`, never in the error |
| `NOT_VOIDED` | `invoice.correct` on an invoice that is not void (FR-11) |
| `LEGACY_READ_ONLY` | any write naming a legacy invoice or payment (FR-50) |
| `CREDIT_EXCEEDS_INVOICE`, `CREDIT_EXCEEDS_REFUNDABLE`, `CREDIT_LINE_EXCEEDED`, `CREDIT_NOTHING_LEFT` | ALG-7 limits |
| `CREDIT_VOID_ORDER` | voiding a credit note while a later issued credit note of the same invoice is active (AD-07) |
| `NUMBER_COLLISION` | the number to allocate exists already as a legal number or an internal code (FR-15) |
| `SEQUENCE_OVERLAP`, `SEQUENCE_FORMAT`, `NEXT_VALUE_USED` | numbering settings refusals (FR-12, FR-13); overlap includes a not-yet-created default (ALG-11) |
| `NUMBERING_NOT_CONFIGURED` | issue when the only global sequence of the kind is archived and no client sequence applies (ALG-11, OQ-45) |
| `BASE_CURRENCY_LOCKED` | FR-39 |
| `OVER_ALLOCATED_DOCUMENT`, `OVER_ALLOCATED_CASH` | FR-22, FR-34 |
| `ALLOCATION_BEFORE_POSTING`, `REVERSAL_BEFORE_POSTING` | effective date before the movement, the document or the reversed settlement (FR-21, FR-26) |
| `AMOUNTS_REQUIRED`, `SAME_CURRENCY_AMOUNTS_DIFFER` | FR-23 |
| `ALREADY_REVERSED`, `ACTIVE_ALLOCATIONS` | FR-26, FR-27 |
| `CREDIT_DEPENDS_ON_PAYMENT` | reversing a payment allocation would leave the invoice's refundable credit above its cash received (ALG-7) |
| `REFUND_EXCEEDS_CREDIT` | FR-34 |
| `NET_ONLY_NOT_ALLOWED` | a fee on a net-only movement, or a net-only refund allocation without a confirmed amount |
| `BATCH_TOO_LARGE`, `BATCH_EMPTY` | more than 500 items, or none, after expansion; for an invoice batch the unit is the expanded job, so no draft group can exceed the 500-job draft limit (OQ-49) |
| reused M3 codes | `CLIENT_MISMATCH` (a job, document or movement of another client), `CURRENCY_MISMATCH` (error kind: a job, allocation or fee whose currency does not fit), `RECORD_CANCELLED` (a cancelled job put on a draft) keep their M3 meaning (OQ-52) |
| `Validation(field, DATE_ORDER)` (M3 field reason, exit 2) | credit `issue_on` before the invoice `issue_on`; `voided_on` before the document `issue_on`; `SummaryQuery.from > to`; refund or reversal dates before the record they act on are the rule codes above (OQ-49) |
| `Validation(invoice.components, PERCENT_NOT_ALLOWED)` (exit 2) | a percentage adjustment or expense (OQ-43) |

All map to exit 5 (`RULE_VIOLATION` or `VALIDATION_FAILED`); `PLAN_STALE` stays 6. Validation uses `FieldError { field, reason }` with the new FieldIds; `NEGATIVE` and `NOT_POSITIVE` name amount fields.

#### 5.1.3 Plans (`plan.rs`)

```rust
pub struct Plan {
    pub operation: OperationId,
    pub affected: Vec<PlannedRecord>,
    pub consequences: Vec<Consequence>,
    pub financial: Option<FinancialPreview>,     // + bound into the token
    pub provisional: Vec<ProvisionalNumber>,     // + shown, NOT bound
    pub token: PlanToken,
}
pub struct ProvisionalNumber { pub document: RecordRef, pub number: String }
pub enum FinancialPreview {
    InvoiceIssue(IssuePreview),
    InvoiceVoid(VoidPreview),
    CreditIssue(CreditIssuePreview),
    CreditVoid(VoidPreview),
    Cash(CashPreview),               // payment.record / refund.record, with its allocations
    Settlement(SettlementPreview),   // allocate, adjust, reverse; also returned by settlement.simulate
    CashReversal(CashReversalPreview),
    Rate(RatePreview),
    InvoiceBatch(InvoiceBatchPreview),
    PaymentBatch(PaymentBatchPreview),
}
pub enum RecordKind { /* M3 values */ Invoice, CreditNote, Payment, Refund, Settlement, ExchangeRate,
    NumberingSequence, Batch, LegacyInvoice, LegacyPayment }
pub enum ConsequenceCode { /* M3 values */ NumberAllocated, DocumentIssued, DocumentVoided,
    JobsReserved, JobsReleased, BalanceChanged, SharesAdjusted, DraftsCreated, MovementRecorded,
    MovementReversed, RateSuperseded }
```

~ The runner's token tuple becomes `(operation, payload, lineage, epoch, policy revision, affected revisions, consequences, financial)`. Tokens are never stored, so existing plans only change value.

#### 5.1.4 Values (`values.rs`)

```rust
pub struct InvoiceId(RecordId);  pub struct InvoiceLineId(RecordId);  pub struct CreditNoteId(RecordId);
pub struct PaymentId(RecordId);  pub struct RefundId(RecordId);       pub struct SettlementId(RecordId);
pub struct ExchangeRateId(RecordId); pub struct NumberingId(RecordId); pub struct BatchId(RecordId);
pub struct LegacyInvoiceId(RecordId); pub struct LegacyPaymentId(RecordId);
pub struct RecordRef { pub kind: RecordKind, pub id: RecordId, pub code: Option<String>, pub number: Option<String> }
#[serde(tag = "state", content = "value", rename_all = "snake_case")]
pub enum Availability<T> { Available(T), Unavailable(UnavailableReason) }
pub enum UnavailableReason { NetOnlyMovement, LegacyWithoutRate, NoValuationRate, UnknownCurrency, NotApplicable }
pub struct RateInput { pub rate: String, pub rate_on: CivilDate, pub catalogue_rate: Option<ExchangeRateId> }
pub struct RateSnapshotView { pub currency: String, pub base_currency: String, pub rate: String,
    pub direction: RateDirection /* BasePerUnit */, pub rate_on: CivilDate, pub source: RateSource /* Entered | Catalogue */,
    pub catalogue_rate: Option<ExchangeRateId> }
```

#### 5.1.5 Traits (`finance.rs`)

~ `BusinessBackend` becomes `Backend + CrmBackend + PricingBackend + WorkBackend + QuoteBackend + FinanceBackend`. `LocalBackend`, `GuiBackend` and `MockBackend` implement it. `FinanceSettingsAdmin` is implemented by `GuiBackend` only, like `BusinessSettingsAdmin`.

```rust
pub type Key<'a> = Option<&'a IdempotencyKey>;

pub trait FinanceBackend: Send + Sync {
    // Reads and pure computations (Read; Read-only mode allowed)
    fn finance_today(&self) -> Result<CivilDate>;
    fn billable_jobs(&self, q: &BillableQuery, p: &PageRequest) -> Result<Page<BillableJob>>;
    fn list_invoices(&self, q: &InvoiceQuery, p: &PageRequest) -> Result<Page<InvoiceRow>>;
    fn invoice(&self, id: InvoiceId) -> Result<InvoiceDetail>;
    fn legacy_invoice(&self, id: LegacyInvoiceId) -> Result<LegacyInvoiceView>;
    fn calculate_invoice(&self, r: &CalculateInvoice) -> Result<InvoiceTotalsView>;
    fn list_credit_notes(&self, q: &CreditNoteQuery, p: &PageRequest) -> Result<Page<CreditNoteRow>>;
    fn credit_note(&self, id: CreditNoteId) -> Result<CreditNoteView>;
    fn list_payments(&self, q: &CashQuery, p: &PageRequest) -> Result<Page<CashRow>>;
    fn payment(&self, id: PaymentId) -> Result<CashView>;
    fn legacy_payment(&self, id: LegacyPaymentId) -> Result<LegacyPaymentView>;
    fn list_refunds(&self, q: &CashQuery, p: &PageRequest) -> Result<Page<CashRow>>;
    fn refund(&self, id: RefundId) -> Result<CashView>;
    fn settlement(&self, id: SettlementId) -> Result<SettlementView>;
    fn simulate_settlement(&self, r: &SettlementProposal) -> Result<SettlementPreview>;
    fn client_account(&self, q: &AccountQuery) -> Result<ClientAccountView>;
    fn account_activity(&self, q: &AccountQuery, p: &PageRequest) -> Result<Page<AccountEntry>>;
    fn financial_summary(&self, q: &SummaryQuery) -> Result<FinancialSummaryView>;
    fn realized_fx(&self, q: &SummaryQuery, p: &PageRequest) -> Result<Page<RealizedFxRow>>;
    fn valuation(&self, q: &ValuationQuery) -> Result<ValuationView>;
    fn export_report(&self, r: &ExportRequest) -> Result<ExportDocument>;          // Export class
    fn list_rates(&self, q: &RateQuery, p: &PageRequest) -> Result<Page<ExchangeRateView>>;
    fn suggest_rate(&self, q: &RateKey) -> Result<Option<ExchangeRateView>>;
    fn list_numbering(&self) -> Result<Vec<NumberingView>>;
    fn preview_invoice_batch(&self, r: &InvoiceBatchRequest) -> Result<InvoiceBatchPreview>;
    fn preview_payment_batch(&self, r: &PaymentBatchRequest) -> Result<PaymentBatchPreview>;
    fn batch(&self, id: BatchId) -> Result<BatchReport>;

    // Drafts (Draft)
    fn create_invoice_draft(&self, r: &NewInvoiceDraft, key: Key) -> Result<InvoiceDetail>;
    fn update_invoice_draft(&self, id: InvoiceId, rev: i64, p: &InvoiceDraftPatch) -> Result<InvoiceDetail>;
    fn discard_invoice_draft(&self, id: InvoiceId, rev: i64) -> Result<DiscardedDraft>;
    fn correct_invoice(&self, id: InvoiceId, rev: i64, key: Key) -> Result<InvoiceDetail>;
    fn create_credit_note_draft(&self, r: &NewCreditNoteDraft, key: Key) -> Result<CreditNoteView>;
    fn update_credit_note_draft(&self, id: CreditNoteId, rev: i64, p: &CreditNotePatch) -> Result<CreditNoteView>;
    fn discard_credit_note_draft(&self, id: CreditNoteId, rev: i64) -> Result<DiscardedDraft>;
    fn commit_invoice_batch(&self, r: &InvoiceBatchRequest, key: &IdempotencyKey, ex: Execution) -> Result<Outcome<BatchReport>>;

    // Definitive (Financial; CLI with confirmation, never MCP)
    fn issue_invoice(&self, id: InvoiceId, rev: i64, r: &IssueInvoice, key: Key, ex: Execution) -> Result<Outcome<InvoiceDetail>>;
    fn void_invoice(&self, id: InvoiceId, rev: i64, r: &VoidDocument, ex: Execution) -> Result<Outcome<InvoiceDetail>>;
    fn issue_credit_note(&self, id: CreditNoteId, rev: i64, r: &IssueCreditNote, key: Key, ex: Execution) -> Result<Outcome<CreditNoteView>>;
    fn void_credit_note(&self, id: CreditNoteId, rev: i64, r: &VoidDocument, ex: Execution) -> Result<Outcome<CreditNoteView>>;
    fn record_payment(&self, r: &NewCashMovement, key: Key, ex: Execution) -> Result<Outcome<CashView>>;
    fn record_refund(&self, r: &NewCashMovement, key: Key, ex: Execution) -> Result<Outcome<CashView>>;
    fn allocate_payment(&self, id: PaymentId, rev: i64, r: &[AllocationInput], key: Key, ex: Execution) -> Result<Outcome<Vec<SettlementView>>>;
    fn allocate_refund(&self, id: RefundId, rev: i64, r: &[AllocationInput], key: Key, ex: Execution) -> Result<Outcome<Vec<SettlementView>>>;
    fn record_adjustment(&self, r: &NewAdjustment, key: Key, ex: Execution) -> Result<Outcome<SettlementView>>;
    fn reverse_settlement(&self, id: SettlementId, target_rev: i64, r: &Reversal, ex: Execution) -> Result<Outcome<SettlementView>>;
    fn reverse_payment(&self, id: PaymentId, rev: i64, r: &Reversal, ex: Execution) -> Result<Outcome<CashView>>;
    fn reverse_refund(&self, id: RefundId, rev: i64, r: &Reversal, ex: Execution) -> Result<Outcome<CashView>>;
    fn add_rate(&self, r: &NewExchangeRate, key: Key, ex: Execution) -> Result<Outcome<ExchangeRateView>>;
    fn supersede_rate(&self, id: ExchangeRateId, rev: i64, r: &NewExchangeRate, ex: Execution) -> Result<Outcome<ExchangeRateView>>;
    fn commit_payment_batch(&self, r: &PaymentBatchRequest, key: &IdempotencyKey, ex: Execution) -> Result<Outcome<BatchReport>>;
}

/// GUI only: never implemented for an external caller.
pub trait FinanceSettingsAdmin {
    fn define_numbering(&self, r: &NumberingInput) -> Result<NumberingView>;
    fn update_numbering(&self, id: NumberingId, rev: i64, r: &NumberingInput) -> Result<NumberingView>;
    fn archive_numbering(&self, id: NumberingId, rev: i64) -> Result<NumberingView>;
    fn set_next_number(&self, id: NumberingId, rev: i64, period: &str, next_value: u64) -> Result<NumberingView>;
    fn set_base_currency(&self, currency: &str, rev: i64) -> Result<BaseCurrencyView>;
    fn base_currency(&self) -> Result<BaseCurrencyView>;
    fn save_export(&self, r: &ExportRequest, destination: &std::path::Path) -> Result<ExportSaved>;
}
```

Error cases common to every method: `ACCESS_DENIED` (3) before any read; `NOT_FOUND` (4); `REVISION_CONFLICT` or `PLAN_STALE` (6); `MAINTENANCE_BUSY` (7); `CONFIRMATION_REQUIRED` (9) for an `Unconfirmed` definitive call; `INVALID_REQUEST(CONFIRMATION)` (2) for `Execution::Owner` on a `Financial` operation or a batch commit; `IDEMPOTENCY_KEY_REUSED` (5); `ARITHMETIC_OVERFLOW` (5); `NEEDS_REVIEW_READ_ONLY` (5) when a stored code a write depends on is unknown. Method-specific rule codes are in §5.1.2 and per DTO below.

#### 5.1.6 DTOs (`finance.rs`)

Requests:

```rust
pub enum DocumentKind { Invoice, CreditNote }
pub enum ComponentKind { Discount, Markup, Adjustment, Expense, Tax }          // MinimumFee is computed only
pub enum ComponentValue { Percent(String) /* 0..=100, scale <= 6 */, Fixed(String) /* doc currency */ }
pub struct ComponentInput { pub kind: ComponentKind, pub label: String /* 1..=120 */, pub value: ComponentValue,
    pub taxable: bool /* Adjustment and Expense only; false otherwise */ }
    // Discount and Markup: Percent or Fixed (>= 0). Tax: Percent only. Adjustment (signed) and Expense (>= 0):
    // Fixed only; a Percent value for them is Validation(invoice.components, PERCENT_NOT_ALLOWED) (OQ-43).

pub struct BillableQuery { pub client: Option<ClientId>, pub project: Option<ProjectId>, pub currency: Option<String>, pub include_excluded: bool }
pub struct NewInvoiceDraft { pub client: ClientId, pub currency: String, pub jobs: Vec<JobId> /* 1..=500 */,
    pub components: Vec<ComponentInput> /* <= 20 */, pub notes: Option<String>, pub due_on: Option<CivilDate> }
pub struct InvoiceDraftPatch { pub add_jobs: Vec<JobId>, pub remove_jobs: Vec<JobId>,
    pub components: Option<Vec<ComponentInput>>, pub notes: Patch<String>, pub due_on: Patch<CivilDate> }
pub enum CalculateInvoice { Draft(InvoiceId), Proposed { client: ClientId, currency: String, jobs: Vec<JobId>, components: Vec<ComponentInput> } }
pub struct IssueInvoice { pub issue_on: CivilDate, pub due_on: Option<CivilDate>, pub rate: Option<RateInput> }
pub struct VoidDocument { pub voided_on: CivilDate /* >= document issue_on, else DATE_ORDER */, pub reason: String /* 1..=512 */ }

pub enum CreditScope { Remainder, Lines(Vec<CreditLineInput>) }
pub struct CreditLineInput { pub invoice_line: InvoiceLineId, pub amount: String /* > 0 */ }
pub struct NewCreditNoteDraft { pub invoice: InvoiceId, pub scope: CreditScope, pub notes: Option<String> }
pub struct CreditNotePatch { pub scope: Option<CreditScope>, pub notes: Patch<String> }
pub struct IssueCreditNote { pub issue_on: CivilDate /* >= invoice issue_on, else DATE_ORDER */ }

pub enum CashAmounts { Gross(String) /* > 0 */, NetOnly(String) /* observed, > 0 */ }
pub struct FeeInput { pub currency: String, pub amount: String /* > 0 */, pub rate: Option<RateInput>, pub fee_on: CivilDate }
pub enum DocumentTarget { Invoice(InvoiceId), CreditNote(CreditNoteId) }
pub struct AllocationInput { pub document: DocumentTarget,
    pub document_amount: String /* > 0, document currency */,
    pub cash_amount: Option<String> /* required when currencies differ; must equal document_amount otherwise */,
    pub effective_on: Option<CivilDate> /* default: the later of movement date and document issue date */ }
pub struct NewCashMovement { pub client: ClientId, pub currency: String, pub date: CivilDate /* received or paid */,
    pub amounts: CashAmounts, pub rate: Option<RateInput>, pub fee: Option<FeeInput>,
    pub method: Option<String>, pub reference: Option<String>, pub notes: Option<String>,
    pub allocations: Vec<AllocationInput> /* <= 50; invoices for a payment, credit notes for a refund */ }
pub enum AdjustmentKind { WriteOff, Rounding, LegacyPhantom }
pub struct NewAdjustment { pub invoice: InvoiceId, pub kind: AdjustmentKind, pub amount: String /* > 0 */,
    pub effective_on: CivilDate, pub reason: String /* 1..=512 */ }
pub struct Reversal { pub effective_on: CivilDate, pub reason: String /* 1..=512 */ }

pub enum SettlementProposal {
    Allocate { cash: CashSource, allocations: Vec<AllocationInput> },
    Adjust(NewAdjustment),
    Reverse { settlement: SettlementId, effective_on: CivilDate },
    Credit { draft: CreditNoteId, issue_on: CivilDate },
}
pub enum CashSource { Payment(PaymentId), Refund(RefundId), ProposedPayment(NewCashMovement), ProposedRefund(NewCashMovement) }

pub struct AccountQuery { pub client: ClientId, pub as_of: Option<CivilDate> /* default today */ }
pub struct SummaryQuery { pub from: CivilDate, pub to: CivilDate /* from <= to, else DATE_ORDER */, pub client: Option<ClientId> }
pub struct ValuationQuery { pub as_of: CivilDate, pub client: Option<ClientId>, pub overrides: Vec<RateOverride> /* pure, not stored */ }
pub struct RateOverride { pub currency: String, pub rate: String }
pub enum ReportKind { Account(AccountQuery), Summary(SummaryQuery), RealizedFx(SummaryQuery), Valuation(ValuationQuery) }
pub enum ExportFormat { Csv, Json }
pub struct ExportRequest { pub report: ReportKind, pub format: ExportFormat }

pub struct NewExchangeRate { pub currency: String, pub rate: String, pub rate_on: CivilDate, pub note: Option<String> }
pub struct RateKey { pub currency: String, pub on: CivilDate }
pub struct NumberingInput { pub kind: DocumentKind, pub client: Option<ClientId>, pub prefix: String /* <= 24 */,
    pub suffix: String /* <= 24 */, pub min_digits: u8 /* 1..=12 */, pub reset: ResetPeriod }
pub enum ResetPeriod { Never, Yearly, Monthly }

pub struct BatchSelection { pub clients: Vec<ClientId>, pub projects: Vec<ProjectId>, pub jobs: Vec<JobId> } // union
pub struct InvoiceBatchRequest { pub selection: BatchSelection, pub components: Vec<ComponentInput> }
pub enum PaymentBatchItem {
    New { movement: NewCashMovementDraft },
    Existing { payment: PaymentId, allocations: Vec<AllocationInput> },
}
/// As NewCashMovement, but the received amount is optional so that a missing one is an excluded item.
pub struct NewCashMovementDraft { pub client: ClientId, pub currency: String, pub date: CivilDate,
    pub amounts: Option<CashAmounts>, pub rate: Option<RateInput>, pub fee: Option<FeeInput>,
    pub method: Option<String>, pub reference: Option<String>, pub allocations: Vec<AllocationInput> }
pub struct PaymentBatchRequest { pub items: Vec<PaymentBatchItem> /* 1..=500 */ }
```

Responses (all `Serialize`; amounts as `Amount`; every record also carries its `revision`):

```rust
pub enum DocumentStatus { Draft, Issued, Void }                 // stored
pub enum SettlementState { Open, PartiallySettled, Settled }   // derived
pub enum ExclusionReason { NotCompleted, Cancelled, AlreadyBilled, LegacyBilled, UnknownCurrency, NoAmount,
    ClientMismatch, CurrencyMismatch, AmountRequired }
pub enum JobBilling { Unbilled, Draft { invoice: InvoiceId }, Issued { invoice: InvoiceId, number: String },
    Legacy { invoice: LegacyInvoiceId, code: String } }        // + on JobRow and JobView
pub enum FinanceFlag { LegacyRecord, MissingRate, DuplicateBilling, BilledWhileCancelled, LegacyPaidStatus,
    IncompleteMovement, UnknownCode }

pub struct BillableJob { pub job: JobId, pub code: String, pub client: ClientId, pub client_name: String,
    pub project: Option<ProjectId>, pub currency: String, pub amount: Option<Amount>,
    pub eligible: bool, pub reason: Option<ExclusionReason>, pub billing: JobBilling }
pub struct InvoiceRow { pub id: RecordRef /* Invoice or LegacyInvoice */, pub client: ClientId, pub client_name: String,
    pub status: DocumentStatus, pub settlement: Option<SettlementState>, pub overdue: bool,
    pub currency: String, pub issue_on: Option<CivilDate>, pub due_on: Option<CivilDate>,
    pub total: Option<Amount>, pub outstanding: Option<Amount>, pub flags: Vec<FinanceFlag>, pub revision: i64 }
pub struct ClientSnapshot { pub name: String, pub company: Option<String>, pub address: Option<String>,
    pub country: Option<String>, pub vat_id: Option<String>, pub tax_code: Option<String>, pub payment_terms_days: Option<u32> }
pub struct InvoiceLineView { pub id: InvoiceLineId, pub position: u32, pub job: JobId, pub job_code: String,
    pub description: String, pub pricing_mode: Option<PricingMode>, pub rate: Option<String>, pub quantity: String,
    pub unit: Option<String>, pub price_source: PriceSource, pub amount: Amount, pub credited: Amount }
pub enum ComponentKindView { MinimumFee, Discount, Markup, Adjustment, Expense, Tax }
pub struct ComponentView { pub position: u32, pub kind: ComponentKindView, pub label: String,
    pub percent: Option<String>, pub fixed: Option<Amount>, pub taxable: bool, pub basis: Amount, pub amount: Amount }
pub struct InvoiceTotalsView { pub lines_total: Amount, pub components: Vec<ComponentView>, pub net: Amount,
    pub tax_basis: Amount, pub tax_total: Amount, pub total: Amount, pub calc_policy: String }
pub struct BalanceView { pub as_of: CivilDate, pub outstanding: Amount, pub paid: Amount, pub credited_reduction: Amount,
    pub adjusted: Amount, pub refundable_credit: Amount, pub historical_base_remaining: Amount,
    pub cash_received: Amount /* active payment-allocation amounts */,
    pub refundable_capacity: Amount /* cash_received - refundable granted; the ALG-7 cap (OQ-52) */ }
pub struct InvoiceDetail { pub id: InvoiceId, pub code: String, pub number: Option<String>, pub client: ClientId,
    pub client_snapshot: Option<ClientSnapshot> /* frozen at issue */, pub status: DocumentStatus,
    pub settlement: Option<SettlementState>, pub overdue: bool, pub currency: String,
    pub issue_on: Option<CivilDate>, pub due_on: Option<CivilDate>, pub lines: Vec<InvoiceLineView>,
    pub totals: InvoiceTotalsView /* computed for a draft, stored for an issued document */,
    pub base_total: Option<Amount>, pub rate: Option<RateSnapshotView>, pub balance: Option<BalanceView>,
    pub credit_notes: Vec<RecordRef>, pub settlements: Vec<RecordRef>, pub void_blockers: Vec<RecordRef>,
    pub void: Option<VoidView>, pub corrects: Option<RecordRef>, pub corrected_by: Vec<RecordRef>,
    pub excluded_jobs: Vec<(JobId, ExclusionReason)> /* on a correction draft */, pub flags: Vec<FinanceFlag>, pub revision: i64 }
pub struct VoidView { pub voided_on: CivilDate, pub voided_at: UtcTimestamp, pub reason: String }
pub struct DiscardedDraft { pub id: RecordRef, pub released_jobs: Vec<JobId> }

pub struct CreditNoteRow { pub id: RecordRef, pub invoice: RecordRef, pub client: ClientId, pub status: DocumentStatus,
    pub issue_on: Option<CivilDate>, pub total: Option<Amount>, pub reduction: Option<Amount>,
    pub refundable: Option<Amount>, pub unrefunded: Option<Amount>, pub revision: i64 }
pub struct CreditNoteView { pub row: CreditNoteRow, pub code: String, pub number: Option<String>, pub scope: CreditScopeView,
    pub lines: Vec<CreditLineView>, pub totals: InvoiceTotalsView, pub base_total: Option<Amount>,
    pub rate: Option<RateSnapshotView>, pub reduction_settlement: Option<RecordRef>, pub refunds: Vec<RecordRef>,
    pub void: Option<VoidView>, pub void_blockers: Vec<RecordRef> }

pub enum CashKind { Payment, Refund }
pub struct CashRow { pub id: RecordRef, pub kind: CashKind, pub client: ClientId, pub currency: String, pub date: CivilDate,
    pub gross: Availability<Amount>, pub fee: Option<Amount>, pub net: Availability<Amount>,
    pub unallocated: Amount, pub reversed: bool, pub flags: Vec<FinanceFlag>, pub revision: i64 }
pub struct CashView { pub row: CashRow, pub code: String, pub base_gross: Availability<Amount>,
    pub rate: Option<RateSnapshotView>, pub fee: Option<FeeView>, pub observed_net: Option<Amount>,
    pub method: Option<String>, pub reference: Option<String>, pub notes: Option<String>,
    pub settlements: Vec<SettlementView>, pub reversal: Option<ReversalView> }
pub struct FeeView { pub amount: Amount, pub base: Amount, pub rate: Option<RateSnapshotView>, pub fee_on: CivilDate }

pub enum SettlementKindView { PaymentAllocation, RefundAllocation, CreditReduction, WriteOff, Rounding, LegacyPhantom }
pub enum DifferenceKind { RealizedFx, RoundingResidual, None }
pub enum LegRole { Target, Source }
pub struct LegView { pub role: LegRole, pub record: RecordRef, pub seq: u32, pub amount: Amount,
    pub posted_share: Availability<Amount>, pub effective_share: Availability<Amount> }
pub struct ShareAdjustmentView { pub leg: LegRole, pub settlement: SettlementId, pub base_delta: Amount,
    pub difference_delta: Availability<Amount>, pub effective_on: CivilDate, pub cause: SettlementId }
pub struct SettlementView { pub id: Option<SettlementId> /* None in a preview */, pub kind: SettlementKindView,
    pub client: ClientId, pub effective_on: CivilDate, pub legs: Vec<LegView>, pub difference_kind: DifferenceKind,
    pub posted_difference: Availability<Amount>, pub effective_difference: Availability<Amount>,
    pub implied_rate: Option<String>, pub rates: Vec<RateSnapshotView>, pub policy: String,
    pub reason: Option<String>, pub reversal: Option<ReversalView>, pub adjustments: Vec<ShareAdjustmentView> }
pub struct ReversalView { pub effective_on: CivilDate, pub reason: String, pub at: UtcTimestamp }
pub struct BalanceChange { pub record: RecordRef, pub before: BalanceView, pub after: BalanceView }
pub struct SettlementPreview { pub settlements: Vec<SettlementView>, pub adjustments: Vec<ShareAdjustmentView>,
    pub balances: Vec<BalanceChange>, pub unallocated_before: Option<Amount>, pub unallocated_after: Option<Amount> }

pub struct IssuePreview { pub totals: InvoiceTotalsView, pub base_total: Amount, pub rate: Option<RateSnapshotView>,
    pub issue_on: CivilDate, pub due_on: CivilDate, pub client_snapshot: ClientSnapshot, pub warnings: Vec<IssueWarning> }
pub enum IssueWarning { IssueDateBeforeLastNumber, RateDateAfterIssueDate }
pub struct VoidPreview { pub released_jobs: Vec<JobId>, pub turnover_removed: Amount, pub base_removed: Amount }
pub struct CreditIssuePreview { pub totals: InvoiceTotalsView, pub base_total: Amount, pub reduction: Amount,
    pub refundable: Amount, pub reduction_settlement: SettlementView, pub invoice_after: BalanceView }
pub struct CashPreview { pub movement: CashRow, pub base_gross: Availability<Amount>, pub fee: Option<FeeView>,
    pub settlements: SettlementPreview }
pub struct CashReversalPreview { pub movement: CashRow, pub excluded_from: CivilDate }
pub struct RatePreview { pub rate: ExchangeRateView, pub superseded: Option<ExchangeRateView> }

pub struct ClientAccountView { pub client: ClientId, pub base_currency: String, pub as_of: CivilDate,
    pub balances: Vec<CurrencyBalance>, pub counts: AccountCounts, pub complete: bool }
pub struct CurrencyBalance { pub currency: String, pub open_receivable: Amount, pub overdue: Amount,
    pub unallocated_cash: Amount, pub unrefunded_credit: Amount, pub base_open_receivable: Amount,
    pub base_unrefunded_credit: Amount, pub complete: bool }
pub struct AccountEntry { pub record: RecordRef, pub date: CivilDate, pub native: Availability<Amount>,
    pub base: Availability<Amount>, pub open: Option<Amount>, pub flags: Vec<FinanceFlag> }
pub struct Figure { pub by_currency: Vec<Amount>, pub base: Availability<Amount>, pub complete: bool }
pub struct FinancialSummaryView { pub from: CivilDate, pub to: CivilDate, pub base_currency: String,
    pub net_turnover: Figure, pub gross_receipts: Figure, pub net_receipts: Figure, pub refunds: Figure,
    pub bank_fees: Figure, pub non_cash_adjustments: Figure, pub realized_gains: Figure,
    pub realized_losses: Figure, pub realized_net: Figure,
    pub credit_rounding_residual: Figure /* ALG-6 credit_reduction residuals, never FX (OQ-32, OQ-46) */,
    pub potential: ValuationTotals,
    pub policy: String, pub complete: bool }
pub struct RealizedFxRow { pub settlement: SettlementId, pub kind: SettlementKindView, pub client: ClientId,
    pub effective_on: CivilDate, pub document: RecordRef, pub movement: Option<RecordRef>,
    pub document_rate: Option<RateSnapshotView>, pub movement_rate: Option<RateSnapshotView>,
    pub amount: Availability<Amount>, pub cause: RealizedCause /* Posting | Conguaglio | Reversal */, pub policy: String }
pub enum PositionKind { Receivable, RefundableCredit }
pub struct ValuationPosition { pub record: RecordRef, pub kind: PositionKind, pub currency: String,
    pub native_exposure: Amount, pub historical_base: Amount, pub rate: Option<ValuationRate>,
    pub current_base: Availability<Amount>, pub potential: Availability<Amount> }
pub struct ValuationRate { pub rate: String, pub rate_on: Option<CivilDate>, pub source: ValuationRateSource /* Catalogue(ExchangeRateId) | Override */ }
pub struct ValuationTotals { pub as_of: CivilDate, pub by_currency: Vec<CurrencyExposure>, pub potential: Availability<Amount>,
    pub valued: u32, pub unavailable: u32, pub complete: bool }
pub struct CurrencyExposure { pub currency: String, pub receivable: Amount, pub refundable: Amount,
    pub rate: Option<ValuationRate>, pub potential: Availability<Amount> }
pub struct ValuationView { pub totals: ValuationTotals, pub positions: Vec<ValuationPosition> /* <= 500, then truncated: true */, pub truncated: bool }
pub struct ExportDocument { pub file_name: String, pub media_type: String, pub content: String,
    pub policy: String, pub generated_at: UtcTimestamp }
pub struct ExportSaved { pub file_name: String, pub bytes: u64 }

pub struct ExchangeRateView { pub id: ExchangeRateId, pub currency: String, pub base_currency: String, pub rate: String,
    pub rate_on: CivilDate, pub note: Option<String>, pub superseded: Option<ExchangeRateId>, pub revision: i64 }
/// id and revision are None only for a built-in default that has not been created yet (EC-01, OQ-45).
pub struct NumberingView { pub id: Option<NumberingId>, pub state: NumberingState, pub kind: DocumentKind,
    pub client: Option<ClientId>, pub prefix: String, pub suffix: String, pub min_digits: u8, pub reset: ResetPeriod,
    pub counters: Vec<NumberCounter>, pub example: String, pub revision: Option<i64> }
pub enum NumberingState { DefaultNotCreated, Active, Archived }
pub struct NumberCounter { pub period: String /* "-" | "YYYY" | "YYYY-MM" */, pub next_value: u64, pub last_number: Option<String> }
pub struct BaseCurrencyView { pub currency: String, pub locked: bool, pub revision: i64 }

pub struct DraftGroup { pub client: ClientId, pub currency: String, pub jobs: Vec<JobId>, pub lines_total: Amount, pub totals: InvoiceTotalsView }
pub struct InvoiceBatchPreview { pub groups: Vec<DraftGroup>, pub excluded: Vec<(JobId, ExclusionReason)> }
pub enum BatchItemPlan { Planned(CashPreview), Excluded(ExclusionReason) }
pub struct PaymentBatchPreview { pub items: Vec<(u32, BatchItemPlan)> }
pub enum BatchItemStatus { Pending, Applied, Failed, Excluded }
pub struct BatchItemReport { pub position: u32, pub status: BatchItemStatus, pub results: Vec<RecordRef>, pub reason: Option<String> /* stable code */ }
pub struct BatchReport { pub id: BatchId, pub code: String, pub kind: BatchKind /* InvoiceDrafts | Payments */,
    pub finished: bool, pub items: Vec<BatchItemReport> }
```

**Bounds.** Every `Vec` in a response that can grow with data is either paged or capped at 500 with `truncated`. Labels ≤ 120 characters, reasons ≤ 512, notes ≤ 65 536, all stored verbatim (M3 rule).

#### 5.1.7 Application contract (runner, ports)

**Runner (`runner.rs`, WS-5c).**
- `permit(op, execution)`: `Execution::Owner` is refused with `INVALID_REQUEST(CONFIRMATION)` when `op.spec().capability == Financial` or `op == BatchInvoiceCommit` (AD-09). M3 operations keep accepting `Owner`.
- `PlanBody { affected, consequences, financial: Option<FinancialPreview>, provisional: Vec<ProvisionalNumber> }`; the token covers `financial`, not `provisional`.
- `trait Audited` gains `fn also_affected(&self) -> Vec<AuditSubject> { Vec::new() }`; `mutate` appends one `AuditEntry` with `detail_code = "affected"` per element, in the same transaction.
- New `batched<I, R>(op, fields, key: &IdempotencyKey, execution, payload, plan, items: impl Fn(&R) -> Vec<I>, apply_item, report)`: holds the dataset lock and the gate guard for the whole batch, runs tx 1 (lookup or token check, then run and item rows), then one write transaction per pending item, then the closing transaction (§4.2). A business refusal of an item is caught, rolled back and recorded; a storage error stops the batch and leaves the remaining items `pending` for a retry.

**Test seam (OQ-51).** Atomicity tests use a test-only `FailingStore<S: BusinessStore>` in `crates/backend-local/tests/support/failing_store.rs` (WS-8): it wraps the real SQLite store, delegates every port call, and returns `StorageUnavailable` at the N-th write call, so every write step can be failed without a production failpoint, feature flag or hidden constructor. The application use cases are driven directly with that store; process-kill cases run the CLI binary in a child process. `proptest` (already a workspace dependency) is added by WS-8 to `[dev-dependencies]` of `crates/backend-local/Cargo.toml`, which hosts `m4_properties.rs`.

**Ports (`finance/ports.rs`, WS-1).** No default bodies; `BusinessStore::Tx` adds every one of them. Stored types mirror the tables of §5.2 with typed ids, `String` codes and `i64` minor units.

| Port | Responsibility (methods) |
|---|---|
| `InvoiceTx` | `invoice(id)`, `invoice_lines(id)`, `components(owner)`, `list_invoices(filter, after, limit)`, `insert_invoice_draft`, `replace_draft_lines`, `replace_components`, `update_draft_header`, `delete_draft(id)`, `mark_issued(&IssueStamp)` and `mark_void(&VoidStamp)` (both guarded on the current status, changed-row check), `bump_invoice(id, expected)`, `job_billing(job)`, `insert_job_billing`, `delete_job_billing(job)`, `billable_candidates(filter, after, limit)` |
| `CreditTx` | `credit_note(id)`, `credit_lines(id)`, `credits_of_invoice(id)`, `list_credit_notes`, `insert_credit_draft`, `replace_credit_lines`, `delete_credit_draft`, `mark_credit_issued`, `mark_credit_void`, `bump_credit(id, expected)` |
| `CashTx` | `payment(id)`, `refund(id)`, `list_cash(kind, filter, after, limit)`, `insert_payment`, `insert_refund`, `insert_fee`, `fee_of(movement)`, `insert_cash_reversal`, `cash_reversal_of(movement)`, `bump_cash(kind, id, expected)` |
| `LedgerTx` | `ledger(LedgerRef) -> StoredLedger` (total, base total, every leg in seq order with its settlement kind, dates, reversal and adjustments), `settlement(id)`, `next_seq(LedgerRef)` (increments the owner's `ledger_seq`), `insert_settlement(&StoredSettlement)` with its legs, `insert_reversal`, `insert_share_adjustments` |
| `NumberingTx` | `active_sequence(kind, client)`, `sequences()`, `insert_sequence`, `update_sequence`, `counter(sequence, period)`, `take_number(sequence, period) -> u64` (insert-or-increment, `RETURNING`), `set_counter`, `max_used(sequence, period)`, `number_taken(kind, text)`, `code_exists(text)`, `insert_document_number` |
| `RateTx` | `insert_snapshot`, `snapshot(id)`, `rate(id)`, `list_rates`, `latest_rate(currency, base, on_or_before)`, `insert_rate`, `mark_superseded(id, by, at)` |
| `FinanceReportTx` | row streams for one client or period: `documents_in(from, to, client)`, `movements_in`, `settlement_rows_in` (postings, adjustments and reversals with effective dates), `open_documents(as_of, client)`; rows only, no SQL sums |
| `BatchTx` | `insert_run`, `insert_items`, `run(id)`, `pending_items(run)`, `mark_item`, `finish_run` |
| `LegacyFinanceTx` | `legacy_invoice(id)`, `legacy_lines(id)`, `legacy_allocations(id)`, `legacy_payment(id)`, `list_legacy_invoices`, `list_legacy_payments`, `legacy_billing(job)` (non-void legacy invoices holding the job), `duplicate_billed_jobs(after, limit)` |
| `LocalCalendar` | `local_date(UtcTimestamp) -> CivilDate` (AD-13); not a transaction port, injected into `Ctx` as `today` |

~ `ports.rs`: `CodeSeries` gains `CreditNote` ("credit_note"), `Refund` ("refund") and `Batch` ("batch"); payments keep `Payment` ("payment") and invoice drafts `Invoice` ("invoice"). ~ `Ctx` gains `today: CivilDate`.

**Job guards (`work.rs`, WS-5c).** `update_job` (when the patch has `pricing`, `client` or `currency`), `reopen_job`, `cancel_job` and `reassign_job` first call `InvoiceTx::job_billing` and `LegacyFinanceTx::legacy_billing` in the same transaction and refuse with `JOB_BILLED`. For `cancel_job` the check runs in `plan`, so a dry run already shows the refusal. Work notes, instructions, deadlines and special statuses stay editable (FR-09).

#### 5.1.8 CLI surface (`wordledger-cli <entity> <action>`, WS-9)

Every definitive command takes `--dry-run` or `--confirm <token>` and `--idempotency-key`; drafts take `--idempotency-key`; updates take `--expected-revision`. Complex payloads come from `--input <file.json>`, deserialized into the request DTO, unknown fields refused (exit 2). Output `--format json|csv|table` (table for humans). Exit codes per M3 §5.1.2.

| Command | Operation |
|---|---|
| `invoices list [--client] [--status draft\|issued\|void] [--overdue]`, `invoices show <id>`, `invoices billable [--client] [--project] [--all]`, `invoices calculate --input` | reads |
| `invoices draft create --input`, `invoices draft update <id> --input`, `invoices draft discard <id>`, `invoices correct <id>` | drafts |
| `invoices issue <id> --issue-on D [--due-on D] [--rate R --rate-on D]`, `invoices void <id> --voided-on D --reason T` | definitive |
| `credit-notes list\|show\|draft create\|draft update\|draft discard\|issue\|void` | as invoices |
| `payments list\|show`, `payments record --input`, `payments allocate <id> --input`, `payments reverse <id> --effective-on D --reason T` | |
| `refunds list\|show\|record\|allocate\|reverse` | as payments |
| `settlements show <id>`, `settlements simulate --input`, `settlements reverse <id> --effective-on D --reason T`, `adjustments record --input` | |
| `account show <client> [--as-of D]`, `account activity <client>` | |
| `finance summary --from D --to D [--client]`, `finance fx --from D --to D`, `finance exposure --as-of D [--rate CUR=R]...`, `finance export <summary\|fx\|exposure\|account> ... --format csv\|json` (stdout only), `finance today` | |
| `rates list [--currency]`, `rates suggest <CUR> --on D`, `rates add --currency CUR --rate R --rate-on D`, `rates supersede <id> --rate R --rate-on D` | |
| `batch invoices preview --input`, `batch invoices commit --input --idempotency-key K`, `batch payments preview\|commit`, `batch show <id>` | |
| `numbering list` | read only; changes are GUI only |

The CLI holds no arithmetic: it parses text into DTOs and prints DTOs. A batch prints one JSON object with per-item outcomes (CLI-04).

#### 5.1.9 GUI contract notes

- Every definitive action is a review view (C62) fed by the `DryRun` plan, then `Confirm(token)`; a `PLAN_STALE` reply opens C53 with the entered values kept.
- Each financial draft or entry form owns one `IdempotencyKey`, created when the form opens and reused on every retry of the same commit (adapters I1).
- Amounts, balances, FX and statuses are shown only as received; `widgets/amount.rs` formats `Amount` and `Availability` per locale (Italian `1.234,56`, English `1,234.56`), and `Unavailable` renders the canon "Not available" text, never `0`.
- Gain and loss carry a sign and a word (canon: no colour-only meaning, NFR-07).

### 5.2 Data model changes

**Migration `0005_finance.sql`** (version 5, name `finance`). Conventions of 0004: `STRICT` tables, 32-hex ids, canonical decimal `TEXT` for rates, quantities and percentages, integer minor units for money, `YYYY-MM-DD` dates, RFC 3339 UTC timestamps, no CHECK list on codes (an unknown code is kept and reviewed), CHECKs only for what every row satisfies.

```sql
-- Financial lifecycle (M4). Additive only: new tables, indexes and triggers. The
-- schema-3 tables invoice, invoice_line, payment and allocation are not changed
-- and stay read-only legacy evidence. No counted row is seeded.
INSERT INTO code_series VALUES ('credit_note','CN',1),('refund','RF',1),('batch','BT',1);

CREATE TABLE fin_exchange_rate(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  currency TEXT NOT NULL,
  base_currency TEXT NOT NULL,
  rate TEXT NOT NULL,                          -- base units per one currency unit
  rate_on TEXT NOT NULL,
  note TEXT,
  supersedes_id TEXT REFERENCES fin_exchange_rate(id),
  superseded_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK(currency <> base_currency)) STRICT;
CREATE TABLE fin_rate_snapshot(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  currency TEXT NOT NULL,
  base_currency TEXT NOT NULL,
  rate TEXT NOT NULL,
  direction TEXT NOT NULL,                     -- base_per_unit
  rate_on TEXT NOT NULL,
  source TEXT NOT NULL,                        -- entered | catalogue
  catalogue_rate_id TEXT REFERENCES fin_exchange_rate(id),
  created_at TEXT NOT NULL,
  CHECK(currency <> base_currency)) STRICT;

CREATE TABLE fin_numbering_sequence(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  document_kind TEXT NOT NULL,                 -- invoice | credit_note
  client_id TEXT REFERENCES client(id),        -- NULL = global
  prefix TEXT NOT NULL,
  suffix TEXT NOT NULL,
  min_digits INTEGER NOT NULL CHECK(min_digits BETWEEN 1 AND 12),
  reset_period TEXT NOT NULL,                  -- never | yearly | monthly
  archived_at TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_numbering_counter(
  sequence_id TEXT NOT NULL REFERENCES fin_numbering_sequence(id),
  period_key TEXT NOT NULL,                    -- '-' | 'YYYY' | 'YYYY-MM'
  next_value INTEGER NOT NULL CHECK(next_value >= 1),
  revision INTEGER NOT NULL DEFAULT 0,
  PRIMARY KEY(sequence_id, period_key)) STRICT;
CREATE TABLE fin_document_number(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  document_kind TEXT NOT NULL,
  number TEXT NOT NULL,
  origin TEXT NOT NULL,                        -- issued; 'legacy' reserved for the M6 import
  sequence_id TEXT REFERENCES fin_numbering_sequence(id),
  period_key TEXT,
  value INTEGER CHECK(value >= 1),
  allocated_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL) STRICT;

CREATE TABLE fin_invoice(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- internal, 'invoice' series
  client_id TEXT NOT NULL REFERENCES client(id),
  status TEXT NOT NULL,                        -- draft | issued | void
  currency TEXT NOT NULL,
  corrects_invoice_id TEXT REFERENCES fin_invoice(id),
  notes TEXT,
  due_on TEXT,                                 -- draft: optional entered due date; issued: the due date
  number_id TEXT UNIQUE REFERENCES fin_document_number(id),
  issue_on TEXT,
  issued_at TEXT,
  scale INTEGER CHECK(scale BETWEEN 0 AND 4),
  base_currency TEXT,
  base_scale INTEGER CHECK(base_scale BETWEEN 0 AND 4),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),       -- NULL when currency = base currency
  lines_total_minor INTEGER,
  net_minor INTEGER,
  tax_basis_minor INTEGER,
  tax_total_minor INTEGER,
  total_minor INTEGER CHECK(total_minor > 0),
  base_total_minor INTEGER CHECK(base_total_minor >= 0),
  calc_policy TEXT,
  client_name TEXT, client_company TEXT, client_address TEXT, client_country TEXT,
  client_vat_id TEXT, client_tax_code TEXT, payment_terms_days INTEGER,
  ledger_seq INTEGER NOT NULL DEFAULT 0,       -- last leg position on this invoice
  credit_seq INTEGER NOT NULL DEFAULT 0,       -- last credit-note position on this invoice
  voided_on TEXT, voided_at TEXT, void_reason TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_invoice_line(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  invoice_id TEXT NOT NULL REFERENCES fin_invoice(id),
  position INTEGER NOT NULL CHECK(position >= 1),
  job_id TEXT NOT NULL REFERENCES job(id),
  job_code TEXT NOT NULL,
  description TEXT NOT NULL,
  pricing_mode TEXT,                           -- NULL for a schema-3 job
  rate TEXT,                                   -- canonical decimal, copied from the job
  quantity TEXT NOT NULL,
  unit_kind TEXT,
  unit_name TEXT,
  price_source TEXT NOT NULL,                  -- client | general | manual | none | legacy
  amount_minor INTEGER NOT NULL CHECK(amount_minor >= 0),
  UNIQUE(invoice_id, position),
  UNIQUE(invoice_id, job_id)) STRICT;
CREATE TABLE fin_job_billing(
  job_id TEXT PRIMARY KEY REFERENCES job(id),
  invoice_id TEXT NOT NULL REFERENCES fin_invoice(id),
  line_id TEXT NOT NULL UNIQUE REFERENCES fin_invoice_line(id),
  since TEXT NOT NULL) STRICT;

CREATE TABLE fin_credit_note(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'credit_note' series
  invoice_id TEXT NOT NULL REFERENCES fin_invoice(id),
  client_id TEXT NOT NULL REFERENCES client(id),
  status TEXT NOT NULL,                        -- draft | issued | void
  scope TEXT NOT NULL,                         -- remainder | lines
  currency TEXT NOT NULL,
  notes TEXT,
  number_id TEXT UNIQUE REFERENCES fin_document_number(id),
  issue_on TEXT,
  issued_at TEXT,
  scale INTEGER CHECK(scale BETWEEN 0 AND 4),
  base_currency TEXT,
  base_scale INTEGER CHECK(base_scale BETWEEN 0 AND 4),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),       -- the invoice's snapshot
  lines_total_minor INTEGER,
  net_minor INTEGER,
  tax_basis_minor INTEGER,
  tax_total_minor INTEGER,
  total_minor INTEGER CHECK(total_minor > 0),
  base_total_minor INTEGER CHECK(base_total_minor >= 0),
  reduction_minor INTEGER CHECK(reduction_minor >= 0),
  refundable_minor INTEGER CHECK(refundable_minor >= 0),
  credit_seq INTEGER CHECK(credit_seq >= 1),
  ledger_seq INTEGER NOT NULL DEFAULT 0,
  calc_policy TEXT,
  voided_on TEXT, voided_at TEXT, void_reason TEXT,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_credit_note_line(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  credit_note_id TEXT NOT NULL REFERENCES fin_credit_note(id),
  invoice_line_id TEXT NOT NULL REFERENCES fin_invoice_line(id),
  amount_minor INTEGER NOT NULL CHECK(amount_minor > 0),
  UNIQUE(credit_note_id, invoice_line_id)) STRICT;
CREATE TABLE fin_component(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  invoice_id TEXT REFERENCES fin_invoice(id),
  credit_note_id TEXT REFERENCES fin_credit_note(id),
  position INTEGER NOT NULL CHECK(position >= 1),
  kind TEXT NOT NULL,                          -- minimum_fee | discount | markup | adjustment | expense | tax
  label TEXT NOT NULL,
  percent TEXT,                                -- canonical decimal 0..100
  fixed_minor INTEGER,                         -- entered fixed amount; signed for adjustments
  taxable INTEGER NOT NULL CHECK(taxable IN (0, 1)),
  basis_minor INTEGER,                         -- written at issue
  amount_minor INTEGER,                        -- written at issue
  source_component_id TEXT REFERENCES fin_component(id),      -- credit note: the invoice component
  CHECK((invoice_id IS NULL) <> (credit_note_id IS NULL)),
  CHECK((percent IS NULL) <> (fixed_minor IS NULL))) STRICT;

CREATE TABLE fin_payment(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'payment' series
  client_id TEXT NOT NULL REFERENCES client(id),
  currency TEXT NOT NULL,
  scale INTEGER NOT NULL CHECK(scale BETWEEN 0 AND 4),
  completeness TEXT NOT NULL,                  -- complete | net_only
  gross_minor INTEGER CHECK(gross_minor > 0),
  observed_net_minor INTEGER CHECK(observed_net_minor > 0),
  base_currency TEXT NOT NULL,
  base_scale INTEGER NOT NULL CHECK(base_scale BETWEEN 0 AND 4),
  base_gross_minor INTEGER CHECK(base_gross_minor >= 0),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),
  received_on TEXT NOT NULL,
  method TEXT, reference TEXT, notes TEXT,
  ledger_seq INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK((gross_minor IS NULL) <> (observed_net_minor IS NULL))) STRICT;
CREATE TABLE fin_refund(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'refund' series
  client_id TEXT NOT NULL REFERENCES client(id),
  currency TEXT NOT NULL,
  scale INTEGER NOT NULL CHECK(scale BETWEEN 0 AND 4),
  completeness TEXT NOT NULL,
  gross_minor INTEGER CHECK(gross_minor > 0),
  observed_net_minor INTEGER CHECK(observed_net_minor > 0),
  base_currency TEXT NOT NULL,
  base_scale INTEGER NOT NULL CHECK(base_scale BETWEEN 0 AND 4),
  base_gross_minor INTEGER CHECK(base_gross_minor >= 0),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),
  paid_on TEXT NOT NULL,
  method TEXT, reference TEXT, notes TEXT,
  ledger_seq INTEGER NOT NULL DEFAULT 0,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0,
  CHECK((gross_minor IS NULL) <> (observed_net_minor IS NULL))) STRICT;
CREATE TABLE fin_bank_fee(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  payment_id TEXT UNIQUE REFERENCES fin_payment(id),
  refund_id TEXT UNIQUE REFERENCES fin_refund(id),
  currency TEXT NOT NULL,
  scale INTEGER NOT NULL CHECK(scale BETWEEN 0 AND 4),
  amount_minor INTEGER NOT NULL CHECK(amount_minor > 0),
  base_currency TEXT NOT NULL,
  base_minor INTEGER NOT NULL CHECK(base_minor >= 0),
  fx_snapshot_id TEXT REFERENCES fin_rate_snapshot(id),
  fee_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  CHECK((payment_id IS NULL) <> (refund_id IS NULL))) STRICT;
CREATE TABLE fin_cash_reversal(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  payment_id TEXT UNIQUE REFERENCES fin_payment(id),
  refund_id TEXT UNIQUE REFERENCES fin_refund(id),
  reason TEXT NOT NULL,
  effective_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL,
  CHECK((payment_id IS NULL) <> (refund_id IS NULL))) STRICT;

CREATE TABLE fin_settlement(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  kind TEXT NOT NULL,           -- payment_allocation | refund_allocation | credit_reduction | write_off | rounding | legacy_phantom
  client_id TEXT NOT NULL REFERENCES client(id),
  effective_on TEXT NOT NULL,
  base_currency TEXT NOT NULL,
  difference_kind TEXT NOT NULL,               -- realized_fx | rounding_residual | none
  difference_minor INTEGER,                    -- NULL when unavailable or none
  implied_rate TEXT,                           -- document units per cash unit, 12 digits
  policy TEXT NOT NULL,                        -- fin-alloc/1
  reason TEXT,                                 -- non-cash adjustments
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL) STRICT;
CREATE TABLE fin_settlement_leg(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  settlement_id TEXT NOT NULL REFERENCES fin_settlement(id),
  role TEXT NOT NULL,                          -- target | source
  invoice_id TEXT REFERENCES fin_invoice(id),
  credit_note_id TEXT REFERENCES fin_credit_note(id),
  payment_id TEXT REFERENCES fin_payment(id),
  refund_id TEXT REFERENCES fin_refund(id),
  seq INTEGER NOT NULL CHECK(seq >= 1),        -- position on that record's ledger
  currency TEXT NOT NULL,
  amount_minor INTEGER NOT NULL CHECK(amount_minor > 0),
  base_minor INTEGER CHECK(base_minor >= 0),   -- posted cumulative share; NULL when unavailable
  CHECK((invoice_id IS NOT NULL) + (credit_note_id IS NOT NULL)
      + (payment_id IS NOT NULL) + (refund_id IS NOT NULL) = 1),
  UNIQUE(settlement_id, role)) STRICT;
CREATE TABLE fin_reversal(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  settlement_id TEXT NOT NULL UNIQUE REFERENCES fin_settlement(id),
  cause TEXT NOT NULL,                         -- reversal | credit_void
  reason TEXT NOT NULL,
  effective_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL) STRICT;
CREATE TABLE fin_share_adjustment(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  leg_id TEXT NOT NULL REFERENCES fin_settlement_leg(id),
  reversal_id TEXT NOT NULL REFERENCES fin_reversal(id),
  base_delta_minor INTEGER NOT NULL CHECK(base_delta_minor <> 0),
  difference_delta_minor INTEGER,              -- NULL when the difference is unavailable or none
  effective_on TEXT NOT NULL,
  created_at TEXT NOT NULL,
  audit_seq INTEGER NOT NULL,
  UNIQUE(leg_id, reversal_id)) STRICT;

CREATE TABLE fin_batch_run(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- 'batch' series
  kind TEXT NOT NULL,                          -- invoice_drafts | payments
  actor TEXT NOT NULL,
  status TEXT NOT NULL,                        -- running | finished
  item_count INTEGER NOT NULL CHECK(item_count BETWEEN 1 AND 500),
  plan_token TEXT NOT NULL CHECK(length(plan_token) = 64),
  created_at TEXT NOT NULL,
  finished_at TEXT,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE fin_batch_item(
  run_id TEXT NOT NULL REFERENCES fin_batch_run(id),
  position INTEGER NOT NULL CHECK(position >= 1),
  status TEXT NOT NULL,                        -- pending | applied | failed | excluded
  request TEXT NOT NULL,                       -- canonical JSON of the item request
  result_ids TEXT,                             -- JSON array
  outcome_code TEXT,                           -- exclusion or refusal code
  finished_at TEXT,
  PRIMARY KEY(run_id, position)) STRICT;

CREATE UNIQUE INDEX fin_exchange_rate_active ON fin_exchange_rate(currency, base_currency, rate_on)
  WHERE superseded_at IS NULL;
CREATE UNIQUE INDEX fin_numbering_sequence_active
  ON fin_numbering_sequence(document_kind, coalesce(client_id, '')) WHERE archived_at IS NULL;
CREATE UNIQUE INDEX fin_document_number_issued ON fin_document_number(document_kind, number)
  WHERE origin = 'issued';
CREATE UNIQUE INDEX fin_document_number_value ON fin_document_number(sequence_id, period_key, value)
  WHERE sequence_id IS NOT NULL;
CREATE UNIQUE INDEX fin_credit_note_position ON fin_credit_note(invoice_id, credit_seq)
  WHERE credit_seq IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_invoice ON fin_settlement_leg(invoice_id, seq) WHERE invoice_id IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_credit_note ON fin_settlement_leg(credit_note_id, seq) WHERE credit_note_id IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_payment ON fin_settlement_leg(payment_id, seq) WHERE payment_id IS NOT NULL;
CREATE UNIQUE INDEX fin_leg_refund ON fin_settlement_leg(refund_id, seq) WHERE refund_id IS NOT NULL;
CREATE INDEX fin_exchange_rate_lookup ON fin_exchange_rate(currency, rate_on);
CREATE INDEX fin_document_number_text ON fin_document_number(number);
CREATE INDEX fin_invoice_client ON fin_invoice(client_id, status);
CREATE INDEX fin_invoice_created ON fin_invoice(created_at, id);
CREATE INDEX fin_invoice_due ON fin_invoice(status, due_on);
CREATE INDEX fin_invoice_issue ON fin_invoice(issue_on);
CREATE INDEX fin_invoice_line_job ON fin_invoice_line(job_id);
CREATE INDEX fin_job_billing_invoice ON fin_job_billing(invoice_id);
CREATE INDEX fin_credit_note_invoice ON fin_credit_note(invoice_id);
CREATE INDEX fin_credit_note_created ON fin_credit_note(created_at, id);
CREATE INDEX fin_component_invoice ON fin_component(invoice_id, position);
CREATE INDEX fin_component_credit_note ON fin_component(credit_note_id, position);
CREATE INDEX fin_payment_client ON fin_payment(client_id, received_on);
CREATE INDEX fin_payment_created ON fin_payment(created_at, id);
CREATE INDEX fin_refund_client ON fin_refund(client_id, paid_on);
CREATE INDEX fin_refund_created ON fin_refund(created_at, id);
CREATE INDEX fin_settlement_effective ON fin_settlement(effective_on);
CREATE INDEX fin_settlement_client ON fin_settlement(client_id, effective_on);
CREATE INDEX fin_leg_settlement ON fin_settlement_leg(settlement_id);
CREATE INDEX fin_share_adjustment_leg ON fin_share_adjustment(leg_id);
CREATE INDEX fin_share_adjustment_effective ON fin_share_adjustment(effective_on);
CREATE INDEX legacy_invoice_line_job ON invoice_line(job_id);   -- legacy billing lookup; an index changes no row
```

**Immutability triggers** (same migration; they enter the schema fingerprint). Each raises `ABORT` with the message `posted record`; persistence maps it to `STORAGE_UNAVAILABLE` with a logged correlation id and no row value. No valid application path reaches a trigger, and a test asserts that each one fires.

```sql
CREATE TRIGGER fin_invoice_frozen BEFORE UPDATE OF code, client_id, currency, corrects_invoice_id, number_id,
  issue_on, issued_at, due_on, scale, base_currency, base_scale, fx_snapshot_id, lines_total_minor, net_minor,
  tax_basis_minor, tax_total_minor, total_minor, base_total_minor, calc_policy, client_name, client_company,
  client_address, client_country, client_vat_id, client_tax_code, payment_terms_days
  ON fin_invoice WHEN OLD.status <> 'draft' BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_void_final BEFORE UPDATE OF status, voided_on, voided_at, void_reason
  ON fin_invoice WHEN OLD.status = 'void' BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- Status moves forward only: draft -> issued, issued -> void (OQ-44). Any other change, including
-- issued -> draft, aborts, so frozen columns can never be reopened through a status regression.
CREATE TRIGGER fin_invoice_status_forward BEFORE UPDATE OF status ON fin_invoice
  WHEN NEW.status IS NOT OLD.status
   AND NOT (OLD.status = 'draft' AND NEW.status = 'issued')
   AND NOT (OLD.status = 'issued' AND NEW.status = 'void')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- An issued row must carry its posting facts; a void row must carry its void facts.
CREATE TRIGGER fin_invoice_issue_complete BEFORE UPDATE OF status ON fin_invoice
  WHEN NEW.status = 'issued' AND OLD.status = 'draft'
   AND (NEW.number_id IS NULL OR NEW.issue_on IS NULL OR NEW.issued_at IS NULL OR NEW.due_on IS NULL
        OR NEW.total_minor IS NULL OR NEW.base_total_minor IS NULL OR NEW.calc_policy IS NULL)
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_void_fields BEFORE UPDATE OF voided_on, voided_at, void_reason ON fin_invoice
  WHEN NOT (OLD.status = 'issued' AND NEW.status = 'void')
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_born_draft BEFORE INSERT ON fin_invoice WHEN NEW.status <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_kept BEFORE DELETE ON fin_invoice WHEN OLD.status <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- The same seven for fin_credit_note, its issue check without due_on and with reduction_minor,
-- refundable_minor and credit_seq (frozen columns: code, invoice_id, client_id, scope, currency, number_id,
-- issue_on, issued_at, scale, base_currency, base_scale, fx_snapshot_id, every *_minor, credit_seq, calc_policy).
CREATE TRIGGER fin_invoice_line_frozen BEFORE UPDATE ON fin_invoice_line
  WHEN (SELECT status FROM fin_invoice WHERE id = OLD.invoice_id) <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_invoice_line_kept BEFORE DELETE ON fin_invoice_line
  WHEN (SELECT status FROM fin_invoice WHERE id = OLD.invoice_id) <> 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- No late child: a line can be inserted only while its parent is a draft (OQ-44).
CREATE TRIGGER fin_invoice_line_late BEFORE INSERT ON fin_invoice_line
  WHEN (SELECT status FROM fin_invoice WHERE id = NEW.invoice_id) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- The same three (update, delete, insert) for fin_credit_note_line (parent fin_credit_note) and for
-- fin_component (parent by invoice_id or credit_note_id).
-- Billing reservations: inserted only for a draft invoice; deleted only while the invoice is a draft
-- (discard, job removed) or after it became void (the void transaction runs mark_void first, then
-- releases the jobs).
CREATE TRIGGER fin_job_billing_late BEFORE INSERT ON fin_job_billing
  WHEN (SELECT status FROM fin_invoice WHERE id = NEW.invoice_id) IS NOT 'draft'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_job_billing_kept BEFORE DELETE ON fin_job_billing
  WHEN (SELECT status FROM fin_invoice WHERE id = OLD.invoice_id) = 'issued'
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_job_billing_frozen BEFORE UPDATE ON fin_job_billing
  BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_payment_frozen BEFORE UPDATE OF code, client_id, currency, scale, completeness, gross_minor,
  observed_net_minor, base_currency, base_scale, base_gross_minor, fx_snapshot_id, received_on
  ON fin_payment BEGIN SELECT RAISE(ABORT, 'posted record'); END;
CREATE TRIGGER fin_payment_kept BEFORE DELETE ON fin_payment BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- The same pair for fin_refund (paid_on instead of received_on).
CREATE TRIGGER fin_exchange_rate_frozen BEFORE UPDATE OF currency, base_currency, rate, rate_on, supersedes_id
  ON fin_exchange_rate BEGIN SELECT RAISE(ABORT, 'posted record'); END;
-- Insert-only: one BEFORE UPDATE and one BEFORE DELETE trigger each for fin_rate_snapshot, fin_document_number,
-- fin_bank_fee, fin_cash_reversal, fin_settlement, fin_settlement_leg, fin_reversal, fin_share_adjustment,
-- and BEFORE DELETE for fin_exchange_rate and fin_batch_run.
```


**Table and column changes, in the template notation:**

```
Tables: fin_exchange_rate, fin_rate_snapshot, fin_numbering_sequence, fin_numbering_counter,
        fin_document_number, fin_invoice, fin_invoice_line, fin_job_billing, fin_credit_note,
        fin_credit_note_line, fin_component, fin_payment, fin_refund, fin_bank_fee, fin_cash_reversal,
        fin_settlement, fin_settlement_leg, fin_reversal, fin_share_adjustment, fin_batch_run, fin_batch_item
+ 21 tables       (added)
+ 3 code_series rows: credit_note CN, refund RF, batch BT   (uncounted table)
+ index legacy_invoice_line_job ON invoice_line(job_id)       (no row change)
~ none            (no existing column changes)
- none

Migration: irreversible (forward-only chain, as every migration); the pre-upgrade archive is the way back
Backfill:  no
Downtime:  none beyond the M2 maintenance lock around the upgrade (seconds; one transaction)
```

**Registration (WS-3), every point at once.** A test fails if any new table or column escapes one of them.
- `migrations.rs`: `SUPPORTED_SCHEMA = 5`; `CHAIN` gains `0005_finance.sql`; `SCHEMA_5_FINGERPRINT` pinned; `ARCHIVE_FINGERPRINTS` = [3, 4, 5]; `migration_tests.rs` asserts 5. `crates/fixtures/src/manifest.rs` `SCHEMA_VERSION = 5` (WS-7) with a test that it equals `SUPPORTED_SCHEMA`.
- `dictionary/mod.rs`: `since` becomes a parameter of `table()` and `column()` (3, 4 or 5) instead of the hard-coded `BUSINESS_SCHEMA`; `dictionary/finance.rs` describes every new table and column in Italian and English, in name order. Export of a schema-3 or schema-4 archive keeps its column lists.
- `domain/src/summary.rs`: 21 new `RecordCounts` fields, each `#[serde(default, with = "decimal_string")]`, so manifests written at schema 3 or 4 still decode.
- `records.rs` `TOTALS`, one entry per `*_minor` column with the currency of each value: `fin_invoice.{lines_total,net,tax_basis,tax_total,total}_minor` (currency), `fin_invoice.base_total_minor` (base_currency), `fin_invoice_line.amount_minor` (join invoice), `fin_component.{fixed,basis,amount}_minor` (coalesce of the parent's currency), `fin_credit_note.{lines_total,net,tax_basis,tax_total,total,reduction,refundable}_minor` and `base_total_minor`, `fin_credit_note_line.amount_minor`, `fin_payment.{gross,observed_net}_minor` and `base_gross_minor`, the same three for `fin_refund`, `fin_bank_fee.amount_minor` and `base_minor`, `fin_settlement.difference_minor` (base_currency), `fin_settlement_leg.amount_minor` (currency) and `base_minor` (settlement base_currency), `fin_share_adjustment.{base_delta,difference_delta}_minor` (base currency through leg and settlement). Every query filters `IS NOT NULL`, so an empty or draft-only table adds no total entry.
- `records.rs` `CODED`: `fin_*.currency` and `*base_currency` (currency test); `fin_invoice.status`, `fin_credit_note.status` (`DocumentStatus`); `fin_credit_note.scope`; `fin_component.kind`; `fin_invoice_line.{pricing_mode,unit_kind,price_source}`; `fin_payment.completeness`, `fin_refund.completeness`; `fin_rate_snapshot.{direction,source}`; `fin_numbering_sequence.{document_kind,reset_period}`; `fin_document_number.{document_kind,origin}`; `fin_settlement.{kind,difference_kind}`; `fin_settlement_leg.role`; `fin_reversal.cause`; `fin_batch_run.{kind,status,actor}`; `fin_batch_item.{status,outcome_code}`. `NOT_CODED` gains `fin_numbering_counter.period_key`, `fin_document_number.period_key`, `fin_batch_item.result_ids` and `fin_batch_item.request`. Each code set lives in `wl_domain::finance::codes` and is matched exhaustively.
- `records.rs` `counts`, `application/src/reconcile.rs` `tables()`, `bulk_load.rs` `MUST_BE_EMPTY` (WS-7) and `backend-local/src/diagnostics.rs` row sum: all 21 tables. A new test asserts that `tables()` equals the `RecordCounts` field names minus `audit_event`, and that `MUST_BE_EMPTY` covers them (fixtures I3).
- `schema4_tests.rs` keeps working as is: its "every table counted, every money column totalled, every code column coded" checks run against schema 5.

**Why older archives still restore (B3).** A schema-3 or schema-4 manifest has no `fin_*` counts (decoded as 0), no `fin_*` totals and no `fin_*` unknown values. After 0005 the staged store has 21 empty tables: counts 0, no total entries (the queries see no rows), no coded values. The only difference is the `schema.migrate` audit row that `upgrade_staged` already adds to the expectation. The 0005 index on `invoice_line` changes no row. Tests: restore the committed `v3-plain.zip` (M3) and a new `v4-plain.zip` built from `v4-rows.sql`, then compare every legacy row byte for byte with the source (NFR-05).

**Fixtures (WS-7).** `GENERATOR_VERSION = 3`. For each client: draw invoice jobs **without replacement** from its completed jobs with a known currency; issue most invoices with a legal number from a generated global sequence; leave some drafts; void some and re-bill their jobs on a correction; record payments with their own rate snapshots, partial and cross-currency allocations computed through `wl_domain::finance` (shares and FX), a few credit notes with refunds, fees and one net-only receipt. Rows are appended after the existing draws so earlier ids stay stable. `expected-manifests.json` is regenerated in the same commit. The fixtures' own arithmetic is not an oracle: `tests/fixtures/financial/*.json` is (WS-8).

### 5.3 Events / Messages (if applicable)

Not applicable: there is no message bus. Ordering and idempotency of postings are handled by the IMMEDIATE write transaction, the per-ledger `seq` and `idempotency_record` (AD-11, ALG-5).

### 5.4 Calculation, allocation and FX algorithms (`wl_domain::finance`)

All functions are pure, take and return `Money` (integer minor units with their currency) or exact decimals, use `i128` intermediates with checked operations, and return `DomainError::Overflow` instead of wrapping. `R(x)` is the one rounding rule: half-up with ties away from zero, to the target currency's minor unit, applied once to an exact ratio (FIN-07; `+1.005 → +1.01`, `-1.005 → -1.01`).

**ALG-1 Scaled products.** `percent_of(m, p) = R(m × p / 100)` and `to_base(m, rate) = R(m × rate)`, computed as `m.minor × mantissa` divided by `10^(scale) × 100` (or `10^(scale + currency scale − base scale)`) in one `divide_rounded`. A negative amount is rounded symmetrically: `percent_of(−m, p) = −percent_of(m, p)`. `Percent` is a new type: 0 ≤ p ≤ 100, scale ≤ 6 (zero allowed, unlike `Rate`). `to_base` requires `snapshot.currency == m.currency`; a same-currency amount is its own base and must have no snapshot (`RATE_NOT_ALLOWED`).

**ALG-2 Invoice calculation** `calculate(currency, lines: &[Money], minimum: Option<Money>, components: &[ComponentInput]) -> Calculation`. Stages in this fixed order; inside a stage, by component position:

1. `L = Σ lines` (each line is the job's stored rounded amount; FIN-T04: three jobs of 0.125 were stored as 0.13 each, so `L = 0.39`).
2. Minimum fee: if `minimum` is given (client scope `invoice` and `minimum.currency == currency`) and `L < minimum`, a `MinimumFee` component of `minimum − L`. `S = L + fee`. A job-scope minimum is already inside the job amount and is never applied here (FR-18).
3. Discounts and markups, each on the same basis `S`: percent → `∓percent_of(S, p)`, fixed → `∓f`. `N = S + Σ`. `N < 0` → `NEGATIVE_NET`.
4. Taxable adjustments and taxable expenses, fixed amounts only (adjustments signed; a percentage value for either kind is refused before calculation with `PERCENT_NOT_ALLOWED`, OQ-43): `T = N + Σ`. `T < 0` → `NEGATIVE_TAX_BASIS`.
5. Taxes, each `percent_of(T, q)`, rounded separately, never compounded.
6. Non-taxable adjustments and expenses, fixed amounts only: `total = T + Σ taxes + Σ`. `total < 0` → `TOTAL_NOT_POSITIVE`; issue also refuses `total = 0` and a draft with no line (`DRAFT_EMPTY`).

Every component returns `(basis, amount)`; issue stores both. Checks: FIN-T01 `1000 − 100 − 50 = 850`; FIN-T02 `1000 + 40 + 220 = 1260`; FIN-T03 `1000 − 100 − 50 + 34 + 187 + 15 = 1086` (taxes 4 % and 22 % on 850); FIN-T04B `10.05 + 1.01 + 1.01 = 12.07`; FR-17 `1000 − 100 = 900, + 20 taxable = 920, + 202.40 tax, + 15 = 1137.40`; FR-18 `L = 30, minimum 50 → fee 20` before discounts.

**ALG-3 Credit-note calculation.**
- `Remainder`: each invoice line is credited by its amount less what active credit notes already credited on it; each invoice component by its stored amount less the amounts of earlier active credit-note components with the same `source_component_id`. The credit total is exactly `invoice total − Σ earlier active credit totals`. A remainder component may come out negative by one minor unit when earlier partial credits rounded their taxes up; the total cannot be negative (each earlier credit was capped). Nothing left → `CREDIT_NOTHING_LEFT`.
- `Lines`: each entered line amount must satisfy `0 < a ≤ line amount − already credited` (`CREDIT_LINE_EXCEEDED`). Then `calculate` runs on those amounts with the invoice's **percentage** discounts, markups and taxes copied in their positions; fixed components and the minimum fee are not re-applied (OQ-31).
- Both: cumulative active credits ≤ invoice total, else `CREDIT_EXCEEDS_INVOICE`.

**ALG-4 Rates.** A `RateSnapshot` is `{currency, base, rate > 0 (scale ≤ 12), direction BasePerUnit, rate_on, source}`. The implied cross rate of a two-currency settlement is `document amount / cash amount` (document units per cash unit), rounded half-up to 12 fractional digits; it is informational, and no amount is ever computed from it (FIN-FX-T13: `1000 USD / 800 GBP = 1.25`).

**ALG-5 Ledgers (cumulative shares, FIN-07).** A ledger belongs to one record and has a native total `N > 0` (invoice or credit-note total; payment or refund gross, or the observed net of a net-only movement) and a base total `B ≥ 0` (stored; `None` for a net-only movement). Its legs are kept in `seq` order (registration order, assigned from the owner's `ledger_seq` inside the write transaction). With `S_i` the sum of the amounts of the **active** legs up to and including leg `i`:

```
target(i) = R(B × S_i / N) − R(B × S_(i−1) / N),     S_0 = 0,   0 < S_i ≤ N
```

- **Append** (allocation, reduction, adjustment): the new leg's posted share is `target` with `S_(i−1)` = all active amounts so far. Earlier shares never change, because their prefix sums do not. `S_i > N` is `OVER_ALLOCATED_DOCUMENT` or `OVER_ALLOCATED_CASH`.
- **Effective share** of a leg = posted share + Σ its share adjustments.
- **Retarget** after a leg is deactivated (reversal, or credit void): every active leg after it gets `target(i)` recomputed over the active legs; for each one whose target differs from its effective share, a `fin_share_adjustment` with `base_delta = target − effective` is appended. The deactivated leg gets `base_delta = −effective`. Legs before it are untouched.
- Invariant (property-tested): for every ledger at every moment, `Σ effective shares of active legs = R(B × S_active / N)`; when `S_active = N` this is exactly `B`; the historical base remaining is `B − Σ`.

FIN-FX-T07/T08 (USD 1.00 at 0.92, `B = 0.92`): appending 0.33, 0.33, 0.34 gives `R(0.3036) = 0.30`, `R(0.6072) − 0.30 = 0.31`, `0.92 − 0.61 = 0.31`. Reversing the middle one: active `S` = 0.33, 0.67; targets 0.30 and `R(0.6164) − 0.30 = 0.32`; adjustments `−0.31` (reversed leg) and `+0.01` (third leg); remaining native 0.33, remaining base `0.92 − 0.62 = 0.30`.

**ALG-6 Settlement differences.** Per kind, with `t` and `s` the effective target and source shares:

| Kind | Target leg (ledger) | Source leg (ledger) | Difference | Kind of difference |
|---|---|---|---|---|
| `payment_allocation` | invoice | payment | `s − t` | realized FX (FR-24) |
| `refund_allocation` | credit note | refund | `t − s` | realized FX (FR-35) |
| `credit_reduction` | invoice | credit note | `s − t` | rounding residual, never FX, never cash (FIN-07, FIN-08) |
| `write_off`, `rounding`, `legacy_phantom` | invoice | none | none | none (FR-30) |

A share adjustment of `base_delta` on a leg changes the difference by `+base_delta` if that leg enters the formula with `+`, `−base_delta` otherwise; that value is stored as `difference_delta_minor`. If either share is unavailable (net-only movement), the difference and its deltas are `NULL` and reported as `Unavailable(NetOnlyMovement)`. Same-currency settlements require `document_amount == cash_amount` (`SAME_CURRENCY_AMOUNTS_DIFFER`). A net-only movement's capacity is its observed net, so a same-currency net-only receipt of 945 can settle at most 945 of a 950 invoice; the remaining 5 stays outstanding. M4 never infers a fee from that gap and never records one: the user either reverses the receipt and re-enters it as gross with its known fee, or leaves the residual open, or records an explicit `write_off` that is reported as a non-cash adjustment, not as a fee (OQ-48, **owner decision pending**); two-currency settlements require both (`AMOUNTS_REQUIRED`); no suggested value is used unless the user sent it.

Checks: FIN-FX-T01 `950 − 920 = +30`; T02 `900 − 920 = −20`; T03 `380 − 368 = +12` then `540 − 552 = −12`; T04 `570 − 552 = +18` and `380 − 384 = −4`; T13 GBP 800 at 1.1875 → `950 − 920 = +30`, implied 1.25; T14 payment shares `R(950 × 400/800) = 475` and `950 − 475 = 475`, FX `475 − 460 = +15` and `475 − 480 = −5`; T15 (a USD 1000 invoice at 0.92 settled by a EUR 950 gross receipt): `950 − 920 = +30`, fee 5 apart, net 945.

**ALG-7 Credit notes: split and base values (AD-07).** At credit issue, in the write transaction:

```
C   = credit total (ALG-3)                         P  = Σ totals of active credit notes of the invoice issued before it
out = invoice outstanding (ALG-8)                  cash = Σ active payment-allocation target amounts on the invoice
granted = Σ refundable parts of the other active credit notes of the invoice
r = min(C, out)          f = C − r                 f > cash − granted         → CREDIT_EXCEEDS_REFUNDABLE (the error carries no amounts; both limits are
                                                         read from BalanceView.outstanding and .refundable_capacity, OQ-52)
B_c = R(B_inv × (P + C) / N_inv) − R(B_inv × P / N_inv)                       (credit sequence of the invoice)
reduction settlement (if r > 0): target leg on the invoice ledger (ALG-5 append);
                                 source leg = first leg of the credit-note ledger (N = C, B = B_c): R(B_c × r / C)
refunds: further legs on the credit-note ledger, so the refundable part's carrying value is B_c − R(B_c × r / C)
```

The credit note stores `C`, `B_c`, `r`, `f`, its `credit_seq` and the invoice's rate snapshot (FIN-08: historical rate, not the credit date's). It realizes no FX. Voiding a credit note is allowed only for the active credit note with the highest `credit_seq` on its invoice (`CREDIT_VOID_ORDER`) and without active refund allocations (`VOID_BLOCKED`); it reverses its reduction settlement with `cause = credit_void` (retargeting the invoice ledger, ALG-5) and leaves `P` of every other credit unchanged. Reversing a payment allocation is refused if afterwards `cash < granted` (`CREDIT_DEPENDS_ON_PAYMENT`).

FIN-FX-T12 (USD 1000 at 0.92, `B = 920`, USD 700 paid): the payment leg took `R(920 × 0.7) = 644`; credit 400 gives `r = 300`, `f = 100`; `B_c = R(920 × 0.4) = 368`; reduction: invoice share `920 − 644 = 276`, credit share `R(368 × 300/400) = 276`, residual 0. Refund USD 40 at 0.90 (base 36.00): credit share `R(368 × 340/400) − 276 = 36.80`, FX `+0.80`. Refund USD 60 at 0.95 (57.00): share `368 − 312.80 = 55.20`, FX `−1.80`. FIN-FX-T20: full credit after full payment gives `r = 0`, `f = 1000`, `B_c = 920`; refund at 0.90 gives `920 − 900 = +20`; turnover `920 − 920 = 0`.

**Conservation (answers OQ-11).** Let every ledger be as in ALG-5.
1. *Per ledger, in any order:* the invariant of ALG-5 holds after each append (telescoping) and after each retarget (all later active legs are set to their targets, which telescope over the active set). So a fully consumed ledger has exactly `B` allocated, a partial one `R(B × S/N)` with `B − R(B × S/N)` remaining, whatever the order of postings and reversals.
2. *Credit sequence:* it is a ledger over the invoice (`N_inv`, `B_inv`) whose entries are the credit notes; voids only remove its last active entry, so no entry is ever retargeted, and `Σ active B_c = R(B_inv × Σ C / N_inv)`. A full credit (`Σ C = N_inv`) gives exactly `B_inv` and a base turnover of zero.
3. *Credit note:* its ledger (`C`, `B_c`) holds the reduction leg first and the refunds after it, so reduction plus refunds conserve `B_c` by (1); with `f = 0` the reduction share is `R(B_c × C / C) = B_c`, so no base is stranded.
4. *Links:* for every settlement, target share + difference = source share (payment), source share + difference = target share (refund), target share + residual = source share (reduction). Summed over a client, `Σ payment bases − Σ invoice-side shares = Σ payment FX`, and likewise for refunds; nothing is counted twice because each leg belongs to exactly one ledger.
5. *Residual bound:* `B_c = B_inv × C / N_inv + e₁` and the invoice-side share `= B_inv × r / N_inv + e₂` with `|e₁|, |e₂| ≤ 1` minor unit, so the reduction residual is at most 2 minor units in magnitude; the property suite asserts the bound.

**ALG-8 Balances and derived status** (as of a date `D`; `D` = today for current views). A leg is active at `D` if its settlement's `effective_on ≤ D` and it has no reversal with `effective_on ≤ D`; an adjustment counts if its `effective_on ≤ D`.
- Invoice: `consumed` = Σ active target amounts on its ledger; `outstanding = N − consumed`; `paid`, `credited_reduction` and `adjusted` split `consumed` by kind; historical base remaining `= B − Σ effective target shares counted at D`. `refundable_credit` = Σ unrefunded parts of its active credit notes. State: `Settled` if issued, not void and `outstanding = 0`; `PartiallySettled` if `0 < consumed < N`; `Open` otherwise; `overdue` if `outstanding > 0` and `D > due_on` (FR-07).
- Payment or refund: `unallocated = N − Σ active source amounts`; excluded from cash totals from its reversal's effective date (FR-27).
- Credit note: `unrefunded = f − Σ active refund target amounts`.
- Legacy rows: shown as stored; a stored `paid` reads `Settled` with flag `LegacyPaidStatus`; base and FX of legacy rows without rate are `Unavailable(LegacyWithoutRate)` (FR-50).

**ALG-9 Potential FX (FR-37, FR-38, FIN-10).** For every issued, non-void (at `D`) document in a currency other than the base currency, with `D ≥ issue_on`:
- receivable: `x = outstanding at D`, `h = historical base remaining at D`, `current = to_base(x, ρ)`, `potential = current − h`;
- refundable credit: `x = unrefunded at D`, `h = B_c − Σ effective credit-ledger shares at D`, `potential = h − current`.
`ρ` is the override for that currency, else the latest active catalogue rate with `rate_on ≤ D` (no maximum age, the date is shown; OQ-22). No rate → the position is `Unavailable(NoValuationRate)` with its currency and native exposure, it is counted in `unavailable`, and every total containing it is `complete = false` (FIN-FX-T18). A partly valued total is `Available(sum of the valued positions)` with `complete = false` and the `valued` and `unavailable` counts, never a total that silently treats the missing position as 0 or as fully valued (OQ-47). Positions with `x = 0` are omitted. Nothing is written (FIN-FX-T19). Checks: T16 `980 − 920 = +60`, refundable USD 100 at 0.98: `92 − 98 = −6`; T17 `588 − 552 = +36`.

**ALG-10 Period summaries (FR-44)**, by date in `[from, to]`, per currency and in base:
- net turnover = totals of issued invoices with `issue_on` in the period, less totals of issued credit notes with `issue_on` in the period; void documents are excluded entirely (FIN-T09A);
- gross receipts and refunds = gross of movements dated in the period less gross of movements whose reversal is effective in the period; net receipts = gross − fees; a net-only movement adds its observed net to net receipts and makes gross `complete = false`;
- bank fees = fees of payments and of refunds by `fee_on`, less the fees of movements whose reversal is effective in the period (OQ-36, OQ-47); net receipts = gross receipts − **payment** fees, with the same reversal rule; refund fees count only in bank fees (and in the refund's net outflow), never in net receipts;
- non-cash adjustments by `effective_on`, less their reversals;
- credit rounding residual = Σ `rounding_residual` differences and their deltas by `effective_on`, reported in `credit_rounding_residual` and never in realized FX; `realized_fx` rows (`RealizedFxRow`) list `realized_fx` differences only (OQ-46);
- realized: every posted difference, share-adjustment delta and reversal delta of kind `realized_fx` with its `effective_on` in the period; positive rows add to gains, negative rows to losses, net = gains + losses (OQ-13: a reversal counts in its own period, nothing is restated); rounding residuals are reported separately and never in FX;
- potential = ALG-9 at `to`.
FIN-FX-T20 in one period: turnover 0, receipts 950, refunds 900, payment FX +30, refund FX +20, net +50, nothing open.

**Export rendering (OQ-50).** CSV follows RFC 4180: comma separator, CRLF rows, every field containing a comma, quote, CR or LF is quoted with inner quotes doubled. Columns are typed in the export schema as *numeric* (amounts, rates, counts: canonical decimal text, never prefixed) or *text* (names, labels, numbers, codes, references, reasons, notes). A text cell whose first character is `=`, `+`, `-`, `@`, tab or CR is prefixed with a single quote `'` before quoting, so a spreadsheet never evaluates it; the JSON format is never altered. An unavailable value is an empty cell plus a status column, never `0`.

**ALG-11 Numbering (FR-12–15).**
- Format: `prefix + zero_pad(value, min_digits) + suffix`, where prefix and suffix are literal text (letters, digits, space and `- / . _`) with the tokens `{YYYY}`, `{YY}` and `{MM}` replaced from the document date. `yearly` requires `{YYYY}` or `{YY}`; `monthly` requires a year token and `{MM}`; `never` forbids none (`SEQUENCE_FORMAT`). Defaults (created inside the first issue that needs them): invoices `{YYYY}-`, 4 digits, yearly (`2027-0001`); credit notes `NC-{YYYY}-`, 4 digits, yearly (OQ-05).
- Period key from the document date: `-`, `YYYY` or `YYYY-MM`. Each period has its own counter, starting at 1, so a backdated document takes the counter of its own period (OQ-07; the plan warns with `IssueDateBeforeLastNumber`).
- Choice: the active client sequence for (kind, client) if any, else the active global one (FR-12). If neither exists, the built-in default of that kind is created inside the issue transaction **only if no global sequence of that kind was ever defined**; if one was defined and is now archived, the issue is refused with `NUMBERING_NOT_CONFIGURED` and consumes nothing (OQ-45: an archived numbering is never silently replaced).
- Overlap: `SEQUENCE_OVERLAP` compares a saved sequence with every active sequence of the same kind **and** with the built-in default of that kind while it is still `DefaultNotCreated`, so a client sequence saved before the first issue cannot collide with the later default (OQ-45). `numbering.list` returns the active and archived sequences plus each not-yet-created default; it writes nothing.
- Allocation, inside the issue transaction: `take_number` returns the counter and increments it; render; refuse `NUMBER_COLLISION` if the text is already a legal number of that kind or any internal code; insert `fin_document_number` and audit `number.allocate`. Any refusal rolls back the counter.
- Settings: two active sequences of the same kind may not share both prefix and suffix (`SEQUENCE_OVERLAP`, FR-12 test); a next value ≤ the highest value already used in that period is `NEXT_VALUE_USED`.

**ALG-12 Eligibility (FR-01).** A job is eligible for a draft of client `c` and currency `k` when: status `delivered` (Completed); not cancelled; no `fin_job_billing` row; on no non-void legacy invoice; its currency is known and equals `k`; its client is `c`; it has a stored amount (`Snapshot` pricing, or a `Legacy` amount, priced or zero). Zero-amount jobs may be lines (OQ-02). The reason codes are the `ExclusionReason` values, in the order listed, first match wins.

**ALG-13 Batches (FR-40–42).** Invoice batch: expand the selection to jobs (at most 500 expanded jobs, else `BATCH_TOO_LARGE`; OQ-49), run ALG-12 for each, group eligible ones by (client, currency) in first-appearance order, one draft per group with the given components. Payment batch: each item is `payment.record` with its allocations, or `payment.allocate` for an existing payment; an item without an entered amount is `Excluded(AmountRequired)`, never defaulted from a balance. Execution and resume as in AD-11; per-item outcome codes are the rule codes of §5.1.2.

**Calculation policy versions.** `fin_invoice.calc_policy = "fin-calc/1"` (ALG-2/3) and `fin_settlement.policy = "fin-alloc/1"` (ALG-5/6/7). Any future change of either algorithm introduces a new version and never recomputes rows of an older one.

---

## 6. Edge Cases, Spec Impact & Help Impact

<!-- OWNER: sp-architect for all three subsections (§6.1, §6.2, §6.3).
     sp-qa MUST cover §6.1 with tests in §7.1/§7.2 but MUST NOT modify §6.2 or §6.3.
     §6.2 is conditional — see spec-impact-trigger.md for inclusion rules.
     §6.3 is conditional — see help-impact-trigger.md for inclusion rules. -->

### 6.1 Edge Cases

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-01 | **Empty:** fresh dataset, no invoice, payment, rate or sequence | Lists return an empty page; GUI lists show C47 (no data) with one create action; `finance.summary` returns zero figures marked `complete = true`; `numbering.list` returns the two built-in defaults with `state = DefaultNotCreated`, `id = None` and their example numbers; no row is written by any read. |
| EC-02 | **Empty:** filters match nothing (overdue, one client) | C47 (no matches) keeps the filter; the CLI prints an empty JSON array, exit 0. |
| EC-03 | **Empty:** client with no billable job; batch selection with only excluded jobs | `billable_jobs` lists each job with its reason; batch preview has no group; commit is `BATCH_EMPTY`, nothing written. |
| EC-04 | **Empty:** valuation with no open foreign-currency position | `ValuationTotals.potential = Available(0)`, `valued = 0`, `unavailable = 0`, complete; V115 shows C47 (no data), not V116. |
| EC-05 | Draft holding a job that is then cancelled by another process before the draft was saved | Impossible after save: cancel checks `fin_job_billing` in the same transaction (`JOB_BILLED`). If the cancel committed first, the draft save fails `JOB_NOT_COMPLETED` and nothing is reserved. |
| EC-06 | **Concurrency:** two processes add the same job to two drafts | The `fin_job_billing` primary key admits one; the other transaction fails and maps to `JOB_ALREADY_BILLED` (exit 5), nothing of its draft is stored. |
| EC-07 | **Concurrency:** two processes issue invoices from one sequence (FR-14) | IMMEDIATE transactions serialize; each takes `next_value` with `RETURNING`; numbers are consecutive and unique; a plan's provisional number may differ from the committed one and is reported in the applied result. |
| EC-08 | **Concurrency:** two processes allocate the last 100.00 of an invoice | Both plans are valid; the second confirm sees the bumped invoice revision and gets `PLAN_STALE` (exit 6); with `Owner` impossible, no path skips the check; balances never go negative (re-checked inside the write transaction as well). |
| EC-09 | **Concurrency:** a reviewed GUI plan whose payment was allocated from the CLI meanwhile | `PLAN_STALE`; V64 or V111 shows C53 (conflict) with the entered amounts kept; a new review is needed. |
| EC-10 | **Concurrency:** GUI revokes CLI access while a CLI batch runs | The batch holds the policy SHARED guard (≤ 500 items); the revocation waits for it, then applies. A batch interrupted by a kill leaves pending items for a resume, which re-checks the gate. |
| EC-11 | **Error:** process killed after the number was taken but before commit | Rollback: no counter change, no `fin_document_number`, no audit row; the next issue gets the same number (FR-14, NFR-04). |
| EC-12 | **Error:** disk full or `SQLITE_BUSY` during a posting | `DISK_FULL` or `MAINTENANCE_BUSY`, transaction rolled back; the GUI keeps the review open with C30 and the same idempotency key, so a retry cannot duplicate. |
| EC-13 | **Error:** retry of a payment with the same key and the same payload | The first result is replayed; one payment, one audit row (FR-42, CLI-03). Same key with another payload: `IDEMPOTENCY_KEY_REUSED`. |
| EC-14 | **Error:** batch item fails at execution (FR-42) | That item's transaction rolls back and the item is `failed` with its rule code; the others apply; C60 lists each item with a text status. |
| EC-15 | **Error:** batch killed between items; retried with the same key | Applied items are skipped (status read inside each item transaction), pending ones run, one report covers all items; the plan token is not re-checked on resume (the run already holds it). |
| EC-16 | Foreign-currency draft without rate | The draft is valid; issue is `RATE_REQUIRED` and consumes nothing; the V63 review marks the missing rate with C30. A rate sent for a base-currency invoice is `RATE_NOT_ALLOWED`. |
| EC-17 | Issue date earlier than the last number of the sequence | Allowed (OQ-07); the plan carries `IssueDateBeforeLastNumber`; a yearly sequence takes the counter of the document's year. |
| EC-18 | Configured next value would render a number that exists | `NEXT_VALUE_USED` at save time; if it still happens at issue (a different format), `NUMBER_COLLISION` with nothing committed (FR-15). |
| EC-19 | A rendered legal number equal to a legacy internal code such as `IV-000012` | `NUMBER_COLLISION`; the user changes the prefix. |
| EC-20 | Zero-amount job and an invoice whose lines are all zero | Lines allowed; `calculate` gives total 0; issue `TOTAL_NOT_POSITIVE`. |
| EC-21 | Discount making the net negative, negative tax, percentage above 100, scale above 6 | `NEGATIVE_NET`; `Validation(invoice.components, NEGATIVE / OUT_OF_RANGE / EXCESS_SCALE)`; the component position is in the GUI C30 message. |
| EC-22 | Currencies of scale 0 (JPY) and 3 (KWD), base EUR | Lines, components and shares round to each currency's scale; base values to EUR's; no two-decimal assumption (FR-19). |
| EC-23 | Amount or rate beyond `i64` minor units or `i128` intermediates | `ARITHMETIC_OVERFLOW` before any write (FIN-FX-T09). |
| EC-24 | Allocation effective date before the payment date or the issue date | `ALLOCATION_BEFORE_POSTING`. Omitted date: the later of the two. |
| EC-25 | Allocation registered with an effective date earlier than an older allocation on the same ledger | Accepted; shares follow registration order, the as-of views use effective dates, so a historical view between the two dates shows the later-registered share computed after the earlier one (documented in the realized FX export as `seq` and `effective_on`). |
| EC-26 | Reversing an already reversed settlement, or a credit reduction directly | `ALREADY_REVERSED`; reductions are reversed only by voiding their credit note. |
| EC-27 | Reversal dated before the settlement | `REVERSAL_BEFORE_POSTING`. |
| EC-28 | Reversal of the only allocation of a fully settled invoice | Invoice returns to open with full outstanding; its historical base remaining returns to `B`; FX reversal counted in the reversal's period (OQ-13). |
| EC-29 | Payment allocation reversal that would leave refundable credit uncovered | `CREDIT_DEPENDS_ON_PAYMENT`; void the credit note first. |
| EC-30 | Credit note void while a later credit note on the same invoice is active | `CREDIT_VOID_ORDER`; V142 explains which note to void first. |
| EC-31 | Credit note on a void invoice, on a draft, or on a legacy invoice | `DOCUMENT_VOID`, `DOCUMENT_NOT_ISSUED`, `LEGACY_READ_ONLY`. |
| EC-32 | Credit draft issued after the invoice was paid meanwhile | Split computed at issue: reduction shrinks, refundable grows within the cash cap; the plan shows the split; a stale plan is `PLAN_STALE`. |
| EC-33 | Refund against two credit notes of different currencies | One settlement per credit note, each with both amounts; each ledger conserves on its own (FIN-FX-T12 variant). |
| EC-34 | Net-only receipt allocated with a confirmed document amount | Invoice ledger consumes normally; payment share, FX and gross read `Unavailable(NetOnlyMovement)`; summaries `complete = false`. A fee on it is `NET_ONLY_NOT_ALLOWED`. Same currency: the allocation is capped at the observed net (`OVER_ALLOCATED_CASH` above it); the gap stays outstanding and no fee is ever inferred (OQ-48, owner decision pending). |
| EC-35 | Fee in a currency different from the payment | Allowed with its own rate snapshot; net cash is shown per currency, never as a mixed native sum (C84). |
| EC-36 | Catalogue rate superseded after postings (MC-03) | Only valuations change; snapshots, posted shares and realized FX stay byte-identical (trigger-protected). |
| EC-37 | Valuation date before an invoice's issue date or after its void | The document is not a position at that date. |
| EC-38 | Legacy invoice with stored `paid`, a job on two legacy invoices, a cancelled job on a legacy invoice | Read-only rows flagged `LegacyPaidStatus`, `DuplicateBilling`, `BilledWhileCancelled`; the jobs are not eligible (`JOB_LEGACY_BILLED`); no value is rewritten (FR-50). |
| EC-39 | Legacy row with an unknown currency or status code | Shown with `UnknownCode` and `NEEDS_REVIEW_READ_ONLY` for any write that would depend on it; never coerced (constraint 8). |
| EC-40 | Base currency change attempted after the first issue | `BASE_CURRENCY_LOCKED`; V32 shows the setting read-only with the reason. |
| EC-41 | Client renamed or its currency changed after issue | Issued documents show the frozen snapshot and currency; drafts keep their own currency and take the new client facts at issue (FR-08). |
| EC-42 | `Execution::Owner` sent by the GUI for a financial operation | `INVALID_REQUEST(CONFIRMATION)`; the GUI code path always sends DryRun then Confirm, and a GUI test asserts it. |
| EC-43 | MCP in Read & write calls a definitive finance operation, directly or through a generic update | Not advertised; the registry gives `Hidden`, so `ACCESS_DENIED` before any read (FR-49, NFR-06). |
| EC-44 | Restore of a schema-3 or schema-4 archive into an M4 build | Verified at its own version, migrated, reconciled with the unchanged expectation (AD-01). |
| EC-45 | **UI states** for every M4 view | Loading: C48 with existing rows kept on refresh; load error: the M3 V71 pattern, never C47; unauthorized: C47 (unauthorized); stale reply: dropped by `RequestTag`; unavailable value: C32 "Not available", never 0; incomplete aggregate: C83 coverage label and C44 marked incomplete; gain/loss: sign plus word. |
| EC-46 | **Error:** direct SQL sets an issued invoice back to draft, inserts a line or component under an issued document, inserts an issued row, or deletes the billing reservation of an issued invoice | Each is aborted by a §5.2 trigger (OQ-44) and maps to `STORAGE_UNAVAILABLE` without row values; the application never takes these paths. |
| EC-47 | Credit note dated before its invoice, void dated before issue, summary with `from > to` | `Validation(…, DATE_ORDER)`, exit 2, nothing written (OQ-49). |
| EC-48 | Client name, label, reference or reason starting with `=`, `+`, `-`, `@`, tab or CR in a CSV export | Prefixed with `'` in the CSV text column; stored value and JSON export unchanged; numeric columns never prefixed (OQ-50). |
| EC-49 | The global invoice sequence is archived and no client sequence applies | Issue refused `NUMBERING_NOT_CONFIGURED`, nothing consumed; no default is silently recreated (OQ-45). |
| EC-50 | Percentage value on an adjustment or expense | `Validation(invoice.components, PERCENT_NOT_ALLOWED)` at draft save and calculation (OQ-43). |

### 6.3 Help Impact (conditional)

`AGENTS.md` declares no `help-root` and `docs/help/` does not exist, so the M3 convention applies: the user-facing recovery guide in `docs/recovery/` and its GUI copy in `apps/gui/recovery/`, which must stay identical. Its "Check the database" steps list the tables to count and the `*_minor` columns to sum against `manifest.json` for schema 3 and 4; with schema 5 they miss the 21 `fin_*` tables and their money columns. Paths are relative to the repository root.

```yaml
help-impact:
  - page: docs/recovery/recovery.en.md
    section: 4-check-the-database
    change-type: update
    summary: "Both '4. Check the database' sections (Windows and Linux) gain a third command set, for schema-5 archives only, that counts the 21 fin_* tables and sums their *_minor columns (skipping empty values) so they can be compared with manifest.json; the schema list at the top of the step adds 5. Same edit in apps/gui/recovery/recovery.en.md."
    related-deltas: []
  - page: docs/recovery/recovery.it.md
    section: 4-controllare-il-database
    change-type: update
    summary: "Come per la guida inglese: un terzo gruppo di comandi, solo per gli archivi di schema 5, conta le 21 tabelle fin_* e somma le loro colonne *_minor; l'elenco degli schemi include il 5. Stessa modifica in apps/gui/recovery/recovery.it.md."
    related-deltas: []
```

---

## 7. Test Strategy

<!-- Section 7.3 is initially written by sp-pm.
     Sections 7.1 and 7.2 are written by sp-qa.
     sp-qa enriches 7.3 but does not remove existing tests. -->

### 7.1 Unit tests

<!-- OWNER: sp-qa. Which units need new tests? What behaviour must be covered? -->

Naming: every test carries its parent requirement ID (`fr_fin_NN`) and, where applicable, the FIN-T / FIN-FX-T id (§4.1, `check_traceability.py`). Expected values are hand-written literals or `tests/fixtures/financial/*.json`; no expected value may be computed by calling `wl_domain::finance`. Amounts below are EUR base unless stated; OQ references mark assumed behaviour.

**Domain (`wl_domain`, WS-2)**

- [ ] `finance::percent_of` / `to_base` (ALG-1) — FIN-FX-T09: 10% of 10.05 = 1.01, of -10.05 = -1.01; 10% of JPY 1005 = 101; KWD 1.005 at rate 3 → EUR 3.02 (negative: -3.02); `i64::MAX` × rate 2 → `Overflow` (EC-22, EC-23).
- [ ] `Percent`, rate parsing, `RateSnapshot` — accept 0 and 100; reject -1 (`NEGATIVE`), 100.000001 (`OUT_OF_RANGE`), 7 decimals (`EXCESS_SCALE`), exponent or comma text; rate 0, negative or 13 decimals refused; snapshot with currency = base → `RATE_NOT_ALLOWED`; currency mismatch refused (EC-21); a `Percent` value on `Adjustment` or `Expense` → `PERCENT_NOT_ALLOWED` (EC-50, OQ-43).
- [ ] `finance::calculate` (ALG-2) — FIN-T01 850.00, T02 1260.00, T03 1086.00 (taxes 34.00 and 187.00), T04 0.39, T04B 12.07; FR-17 case 1137.40 with basis per component; minimum fee 30 → 50 before discounts, none when currency differs or `L ≥ minimum`.
- [ ] `finance::calculate` refusals — `NEGATIVE_NET`, `NEGATIVE_TAX_BASIS`, `TOTAL_NOT_POSITIVE` (negative non-taxable adjustment), total 0 returned by calculate and refused only at issue (EC-20); position order changes no total between same-stage discounts; overflow returns `Overflow`, never wraps.
- [ ] Credit calculation (ALG-3) — invoice lines 600 + 400, discount 10%, tax 22% (total 1098.00): line credit 100 on line 1 → 109.80; following `Remainder` → 988.20; line credit 601 → `CREDIT_LINE_EXCEEDED`; remainder after full credit → `CREDIT_NOTHING_LEFT`; fixed components and minimum fee not re-applied to a line credit, and the cumulative cap gives `CREDIT_EXCEEDS_INVOICE` when that would overshoot.
- [ ] Ledger append (ALG-5) — FIN-FX-T07 shares 0.30/0.31/0.31; same vector on each of the four ledger kinds, scale 0 and 3; `S_i > N` → `OVER_ALLOCATED_DOCUMENT` / `_CASH`; `B = 0` conserves; `N = 0` refused; `B = None` gives no share.
- [ ] Ledger retarget (ALG-5) — FIN-FX-T08: deltas -0.31 (reversed) and +0.01 (third), earlier leg untouched, remaining base 0.30; deactivating the last leg gives one delta only; deactivating an already inactive leg refused.
- [ ] Settlement difference (ALG-6) — sign per kind: FIN-FX-T01 +30.00, T02 -20.00, T10 +20.00, T11 -30.00, T13 +30.00 with implied rate `1.25`, T14 +15.00 / -5.00, T15 +30.00 (fee ignored); net-only → `Unavailable(NetOnlyMovement)`; same currency with unequal amounts → `SAME_CURRENCY_AMOUNTS_DIFFER`; two currencies with one amount → `AMOUNTS_REQUIRED`.
- [ ] Credit split and base (ALG-7) — FIN-FX-T12: r 300, f 100, `B_c` 368.00, residual 0; T20: r 0, f 1000, `B_c` 920.00; non-zero residual vector: USD 1.00 at 0.92, 0.07 paid (base 0.06), credit 0.94 → r 0.93, f 0.01, `B_c` 0.86, invoice share 0.86, credit share 0.85, residual -0.01, realized FX none; `f > cash − granted` → `CREDIT_EXCEEDS_REFUNDABLE`.
- [ ] Balances and status (ALG-8) — Open / PartiallySettled / Settled; not overdue on `due_on`, overdue the next day (FR-07); as-of between two effective dates when registration order differs (EC-25); reversal effective after `D` still counts the leg; fully reversed invoice back to Open with base remaining = `B` (EC-28).
- [ ] Valuation (ALG-9) — FIN-FX-T16 +60.00 and -6.00, T17 +36.00; override beats catalogue; rate dated `D` used, `D+1` ignored; position before issue or after void omitted (EC-37); no open position → `Available(0)` (EC-04); missing rate → `Unavailable(NoValuationRate)` (T18).
- [ ] Numbering format and period (ALG-11) — `{YYYY}-` 4 digits → `2027-0001`, `NC-2027-0001`; value wider than `min_digits` not truncated; period keys `-`, `2027`, `2027-01`; yearly without year token, monthly without `{MM}`, forbidden literal characters → `SEQUENCE_FORMAT`.
- [ ] Eligibility (ALG-12) — one failing case per `ExclusionReason`; a job matching several returns the first in the stated order; zero-amount and legacy-priced jobs eligible.
- [ ] `finance::codes` and `CivilDate` — every stored code round-trips; unknown code yields unknown, never a default (EC-39); invalid dates (`2027-02-29`) refused; 2027-01-10 + 60 days = 2027-03-11.
- [ ] `DomainSummary` / `RecordCounts` — manifest without the 21 new counts decodes as zeros; `tables()` and `MUST_BE_EMPTY` equal the field set minus `audit_event`.

**Contract, application and adapters (WS-1, WS-5, WS-9 to WS-11)**

- [ ] `wl_backend_api::finance` DTOs — every request refuses unknown fields; `Fields` yields the §5.1.1 writable lists; `Availability` serializes tagged, never as 0; the new `RuleViolation` and `FieldReason` values have stable codes and exit codes.
- [ ] `registry.rs` — each new operation has the stated class, CLI/MCP exposure, revision rule, keyed flag; no `Financial` operation exposed to MCP; only `Read` and `Export` unaudited (NFR-06, EC-43).
- [ ] Runner (`runner.rs`) — `Owner` refused for every `Financial` operation and `batch.invoice_commit` (EC-42); token changes when `financial` changes and not when only `provisional` changes (EC-07); `also_affected` writes one `affected` row each; replay with the same key returns before the token check; same key, other payload → `IDEMPOTENCY_KEY_REUSED` (EC-13).
- [ ] `batched` runner — business refusal marks one item `failed` and continues; storage error stops and leaves the rest `pending`; resume skips applied items and does not re-check the token (EC-14, EC-15); 501 items → `BATCH_TOO_LARGE`, 0 → `BATCH_EMPTY` (EC-03).
- [ ] Job guards (`work.rs`) — `update_job` with pricing, client or currency, `reopen_job`, `cancel_job` (already at plan) and `reassign_job` → `JOB_BILLED` for draft, issued and legacy billing; notes and deadline edits succeed.
- [ ] `finance::{eligibility,invoices,credits,numbering,views}` — each §5.1.2 code raised by its stated trigger; including `DATE_ORDER` (EC-47), `NUMBERING_NOT_CONFIGURED` and overlap with a not-yet-created default (EC-49, OQ-45); a refused operation makes no write call on the port (recording fake).
- [ ] `finance::{cash,settlement,rates,accounts,reports,export,batch,legacy}` — same trigger rule; summaries (ALG-10) count postings, conguagli and reversals in their own period, gains and losses by sign, residuals never in FX; net-only sets `complete = false`; legacy `paid` reads Settled with flag and no write (EC-38).
- [ ] Export rendering — CSV quotes separators, quotes and newlines; any text cell starting with `=`, `+`, `-`, `@`, tab or CR is prefixed with `'` while numeric columns are never prefixed (OQ-50, EC-48); unavailable cells are never `0`; policy version, rate, rate date and completeness present.
- [ ] CLI parsing (`commands/*`) — `--input` with unknown field, malformed JSON or missing file → exit 2 with no file path content echoed; a definitive command without `--dry-run` or `--confirm` → exit 9; no arithmetic in the CLI (architecture check).
- [ ] `widgets/amount.rs` — `1.234,56` (it) and `1,234.56` (en), scale 0 and 3, negative sign; `Unavailable` renders "Not available" and its Italian equivalent; gain/loss carries sign and word (NFR-07, NFR-08).
- [ ] GUI view models — each financial form keeps one idempotency key across retries; commit disabled until a `DryRun` plan is shown; `PLAN_STALE` keeps entered values; stale `RequestTag` replies dropped (EC-09, EC-45).
- [ ] `check_architecture.py` / `check_traceability.py` — a planted `FinanceSettingsAdmin` or `save_export` use in `apps/cli` or `apps/mcp` fails; an M4 reference without the requirement ID in the test name fails.

### 7.2 Integration tests

<!-- OWNER: sp-qa. -->

Process and store tests use real SQLite and, for concurrency and kill cases, two real processes with synthetic data only. Fault injection: a test-only `BusinessStore` wrapper fails or aborts the process at the N-th port write (OQ-51). "Unchanged" means row dump of every table and counter equal before and after.

**Contract surface (`conformance.rs`, `mode_matrix.rs`, `access_m4.rs`; run on `LocalBackend`, `GuiBackend` and `MockBackend` for shape)**

| Methods (§5.1.5) | Success scenario | Error scenarios |
|---|---|---|
| `finance_today`, `billable_jobs`, `list_invoices`, `invoice`, `legacy_invoice`, `calculate_invoice` | injected clock date; paged rows with reasons; stored totals on issued, computed on draft; calculate writes nothing | unknown id → 4; limit 501 refused; Disabled → 3 |
| `create_invoice_draft`, `update_invoice_draft`, `discard_invoice_draft`, `correct_invoice` | jobs reserved, released, correction linked | stale revision → 6; `NOT_A_DRAFT`; `NOT_VOIDED`; mismatch leaves nothing stored |
| `issue_invoice`, `void_invoice` | plan totals equal applied result | `RATE_REQUIRED`, `DRAFT_EMPTY`, `DUE_BEFORE_ISSUE`, `VOID_BLOCKED`, stale → `PLAN_STALE` |
| `list_credit_notes`, `credit_note`, `create_credit_note_draft`, `update_credit_note_draft`, `discard_credit_note_draft`, `issue_credit_note`, `void_credit_note` | split and `B_c` as previewed | `DOCUMENT_VOID`, `DOCUMENT_NOT_ISSUED`, `LEGACY_READ_ONLY`, `CREDIT_VOID_ORDER` (EC-30, EC-31) |
| `list_payments`, `payment`, `legacy_payment`, `record_payment`, `allocate_payment`, `reverse_payment` | gross, fee, net, unallocated exact | `OVER_ALLOCATED_*`, `ALLOCATION_BEFORE_POSTING`, `ACTIVE_ALLOCATIONS`, `NET_ONLY_NOT_ALLOWED` |
| `list_refunds`, `refund`, `record_refund`, `allocate_refund`, `reverse_refund` | refund FX and remaining credit | `REFUND_EXCEEDS_CREDIT`, other client refused, `ALREADY_REVERSED` |
| `settlement`, `simulate_settlement`, `record_adjustment`, `reverse_settlement` | all four proposals equal the later posting, in Read-only | `REVERSAL_BEFORE_POSTING`, `ALREADY_REVERSED`, `CREDIT_DEPENDS_ON_PAYMENT` (EC-26, EC-27, EC-29) |
| `client_account`, `account_activity`, `financial_summary`, `realized_fx`, `valuation`, `export_report` | match MC-01 fixture; export equals views | `from > to` refused (OQ-49); Disabled → 3; MCP has no export |
| `list_rates`, `suggest_rate`, `add_rate`, `supersede_rate` | latest dated ≤ date; superseded not suggested | zero or base-currency rate refused; duplicate active (currency, date) refused; stale revision |
| `list_numbering`, `define_numbering`, `update_numbering`, `archive_numbering`, `set_next_number`, `set_base_currency` | client sequence precedence; read creates no row (EC-01) | `SEQUENCE_OVERLAP`, `SEQUENCE_FORMAT`, `NEXT_VALUE_USED`, `BASE_CURRENCY_LOCKED` (EC-18, EC-40) |
| `preview_invoice_batch`, `commit_invoice_batch`, `preview_payment_batch`, `commit_payment_batch`, `batch` | per-item report, resume | `BATCH_EMPTY`, `BATCH_TOO_LARGE`, stale preview |
| `save_export` (GUI only) | atomic file, bytes reported | destination inside the profile, relative path, unwritable or full disk → refused, no partial file |

**Mode and security matrix**

- [ ] `mode_matrix.rs` — every new operation × CLI/MCP × Disabled, Read-only, Read and write: result equals the registry; denial precedes any read; `--dry-run` of a Confirm operation in Read-only is denied (OQ-29) while simulations succeed.
- [ ] `apps/mcp/tests/stdio_protocol.rs` — no finance tool advertised; calling a definitive name or patching status or amounts through a generic tool is denied and the store is unchanged (EC-43).
- [ ] Error and log safety (NFR-06) — provoke each error class including a trigger abort with sentinel client name, amount and reason: stderr, logs and `audit_event` contain none of them, no SQL text or path; injection strings in labels, references and reasons are stored verbatim.

**Persistence and schema (`finance_*.rs`, `migration_tests.rs`)**

- [ ] Migration 0005 — fresh and schema 3 and 4 stores reach 5 with the pinned fingerprint, 21 empty tables, three code series, no seeded counted row, one `schema.migrate` audit row; an injected failure mid-migration leaves the old version intact.
- [ ] Triggers — each §5.2 trigger fires on direct SQL (including line, component and ledger rows) and maps to `STORAGE_UNAVAILABLE` without row values; status regression from issued to draft, an issued insert, a late line, component or billing insert, and deleting an issued invoice's billing reservation are also attempted (OQ-44, EC-46).
- [ ] Constraints — second `fin_job_billing` row, duplicate issued number, duplicate `(ledger, seq)`, duplicate active rate or sequence are rejected by the index.
- [ ] Registration completeness — every new table and money and code column appears in dictionary (it and en), `TOTALS`, `CODED`/`NOT_CODED`, counts, reconcile, diagnostics.
- [ ] Older archives (`v4_compat.rs`, `v3_compat.rs`) — restore `v3-plain.zip` and `v4-plain.zip`: reconciliation passes, legacy rows byte-identical, flags `DuplicateBilling`, `BilledWhileCancelled`, `LegacyPaidStatus`; legacy billed job → `JOB_LEGACY_BILLED`; unknown code → `UnknownCode` and `NEEDS_REVIEW_READ_ONLY` (EC-38, EC-39, EC-44, NFR-05).
- [ ] M4 round trip — populated schema-5 dataset: backup, verify, restore, export; 0 count and per-currency total differences (NFR-05). Tampered `fin_*` total → `RECONCILIATION_MISMATCH`, nothing activated.
- [ ] Recovery guides — the schema-5 commands of §6.3 run against a test archive give the manifest counts and sums; `docs/recovery` and `apps/gui/recovery` identical.
- [ ] Fixtures generator 3 — deterministic per seed; no job billed twice; `diagnostics check` passes; manifests match.

**Acceptance suites (`backend-local/tests/m4_*`, `apps/cli/tests/finance*.rs`)**

- [ ] `m4_fin_t.rs` — FIN-T01–T09A (T05, T05B, T06, T07, T08 included) through application operations.
- [ ] `m4_fin_fx_t.rs` — FIN-FX-T01–T05 and T07–T20 through application operations; T12 includes one refund over two credit notes in different currencies (EC-33).
- [ ] `m4_mc01.rs` — quote → jobs → invoice → partial payments → credit → refund → void → correction → new number, every value from `mc01.json`; repeated through CLI processes.
- [ ] `m4_mc03.rs` — dump posted tables, add and supersede rates, compare byte for byte; realized rows equal; only valuation differs (EC-36).
- [ ] `m4_properties.rs` (MC-02, ≥10000 cases each, asserted count) — ledger invariant after every append and retarget; monotonic shares; credit-sequence conservation in every order; residual magnitude ≤2 minor units; links of §5.4 Conservation 4; credit totals never above the invoice; same input order gives same output; no FX on unallocated or non-cash.
- [ ] `m4_invariants.rs` — random operation sequences on a real store: no negative balance, no double billing, no gap or duplicate number, derived reads write nothing.
- [ ] `concurrency_m4.rs` (≥100 iterations, 2 processes) — same job on two drafts (EC-06); parallel issue, 100 numbers consecutive (EC-07); last 100.00 allocated twice → one `PLAN_STALE` or `OVER_ALLOCATED_*` (EC-08); job cancel against draft save, both orders (EC-05); CLI allocation under an open GUI review (EC-09); access revocation during a running batch waits, then denies the resume (EC-10).
- [ ] Atomicity (NFR-04) — fail and kill at every write step of issue, void, credit issue and void, payment with fee and allocations, reversal, adjustment, batch item: unchanged store, no consumed number, committed results survive restart (EC-11, EC-14, EC-15).
- [ ] Storage failures — `SQLITE_BUSY` past timeout → `MAINTENANCE_BUSY`, simulated disk full → `DISK_FULL`; rollback, then retry with the same key gives exactly one effect (EC-12, EC-13).
- [ ] CLI process contract — exit codes 0/2/3/4/5/6/7/9, JSON shape of §5.1.6, batch prints one object, empty lists print `[]` (EC-02).
- [ ] `nfr01_m4.rs` (NFR-01) — release build, 100k-job fixture, thresholds of §3, no page above 500; record dataset, hardware, git SHA.
- [ ] GUI (`acceptance_tests.rs`) — headless flows for FR-51 to FR-55: empty, no-match, loading, load-error, unauthorized, unavailable states (EC-01, EC-02, EC-04, EC-45); DryRun then Confirm, never `Owner` (EC-42); `C53` on stale plan; missing rate, negative net and credit order messages (EC-16, EC-21, EC-30, EC-32); locked base currency (EC-40); renamed client keeps snapshot (EC-41); keyboard, it/en catalogue parity, 900x640 and 200% (NFR-07, NFR-08). Contrast and clipping are checked manually and recorded.

**Remaining edge cases, asserted in the named suites**

- [ ] Eligibility and batch — EC-03: client with no billable job lists reasons; commit `BATCH_EMPTY`, nothing written.
- [ ] Posting — EC-16 issue without rate consumes no number; EC-17 backdated issue warns `IssueDateBeforeLastNumber` and uses its year's counter; EC-19 number equal to legacy code `IV-000012` → `NUMBER_COLLISION`; EC-24 omitted effective date = later of the two dates; EC-32 credit drafted before payment, issued after: split recomputed, old token stale.
- [ ] Cash — EC-34 net-only allocation gives unavailable share and FX, fee refused; EC-35 GBP fee on a USD payment keeps its own snapshot, no mixed native net.

### 7.3 Acceptance tests

UI-visible behaviour is asserted on the GUI FRs (FR-51 to FR-55) against `docs/canon/ui-design-bible.md` (UI-CANON-0.6). Other FRs are verified through application operations, with CLI or backend checks where stated. Expected values are hand-written from v0.18 §5.2 and §5.4, never produced by the code under test. Each FIN-T and FIN-FX-T test carries its ID in its name. FIN-T09B is legacy evidence only: WordLedger has no deletion of issued records. FIN-FX-T06 (import) belongs to M6.

| FR | Given | When | Then | Existing tests affected |
|----|-------|------|------|------------------------|
| FR-01 | a client with a completed unbilled job, an open job, a cancelled job and an already billed job | the billable jobs are listed | only the first is eligible and each of the other three is shown with a distinct reason |  |
| FR-01 | an open job | it is added to a draft by ID through CLI | the request is refused as a business-rule violation (exit 5) and no draft or billing link changes |  |
| FR-02 | two completed jobs of one client in EUR, one priced 1000 words at 0.085, whose catalogue price has since changed | a draft is created | it has two lines, the first shows rate 0.085 and amount 85.00, and no amount is recomputed from the catalogue | fixtures billing tests; tests/fixtures/expected-manifests.json |
| FR-02 | jobs of two clients, or of one client in two currencies | a draft is created from them | it is refused, naming the mismatch, and nothing is stored |  |
| FR-03 | a job on draft A | the job is added to draft B, or two processes add it to two drafts at once | exactly one draft holds it and the other request is refused | fixtures billing tests (jobs currently billed repeatedly) |
| FR-03 | a job on a draft | the draft is discarded | the job is eligible again |  |
| FR-04 | a sequence whose next number is N | a draft is created, edited and discarded | the next issued invoice receives N |  |
| FR-04 | an issued invoice | discard is requested on it | it is refused and the invoice is unchanged |  |
| FR-05 | a valid USD draft with rate 0.92 entered | the plan is reviewed and confirmed | the invoice is issued with a number, issue date, total USD 1000.00 and base EUR 920.00, all as shown in the plan |  |
| FR-05 | a USD draft with no rate, or a draft with no lines or a total of zero or less | issue is requested | it is refused with the missing fact named and no number is consumed |  |
| FR-06 | a client with 60-day terms | an invoice is issued on 2027-01-10 | the due date is 2027-03-11 |  |
| FR-06 | an issue date of 2027-01-10 | a due date of 2027-01-09 is entered | it is refused |  |
| FR-07 | an issued invoice past its due date with a balance | it is read | it is overdue; after the balance is fully allocated it reads settled without any status being written by the user | crates/fixtures/src/billing.rs writes paid status |
| FR-07 | any invoice | a caller tries to set it paid or settled directly | no such operation exists and the status changes only through allocations, credits or adjustments |  |
| FR-07 | the MC-01 script: quote converted to jobs, jobs completed, invoices issued, partial payments across invoices, credit, refund, void and correction | it runs through application operations | every balance, base value, FX figure, summary and number equals a hand-written expected value to the minor unit |  |
| FR-08 | an issued invoice | update is attempted through GUI, CLI and the backend contract | each is refused and the stored record is byte-identical |  |
| FR-08 | an issued invoice | the client is renamed or its currency changed | the issued invoice still shows the frozen client facts and currency |  |
| FR-09 | a job on an issued invoice | its work notes are edited | the edit succeeds and the invoice is unchanged | crates/persistence/src/repo/work.rs and application job tests; registry mode tests for job.update |
| FR-09 | a job on a draft or issued invoice | price change, reopen, cancel and client reassign are attempted through GUI and CLI | each is refused as a business-rule violation and the job is unchanged |  |
| FR-10 | an issued invoice with no allocations or credits | it is voided with a reason (FIN-T09A) | number, lines and reason are retained, its jobs are eligible again, turnover excludes it and the number is never issued again |  |
| FR-10 | an issued invoice with a payment allocation | void is requested | it is refused and the blocking records are listed |  |
| FR-11 | a voided invoice | a corrected draft is created and issued | the new invoice has a new number and both records link to each other |  |
| FR-11 | a voided invoice whose job was since billed elsewhere | a corrected draft is created | that job is listed as excluded and is not billed twice |  |
| FR-12 | global invoice sequence at 7 and a client sequence at 3 | that client and another client are invoiced | they receive 3 and 7 respectively, and credit note numbering is unaffected |  |
| FR-12 | a client sequence configured with the same rendered format as the global one | it is saved | it is refused because it could produce a duplicate number |  |
| FR-13 | a yearly sequence formatted 2027-0001 onwards | invoices dated 2027-12-31 and 2028-01-01 are issued | they are numbered 2027-.... and 2028-0001 |  |
| FR-13 | a yearly or monthly sequence whose format lacks the year (and month), or a next value at or below a used one | it is saved | it is refused |  |
| FR-14 | two processes issuing 100 invoices concurrently from one sequence | they finish | the numbers are unique and consecutive with no gap | code allocation concurrency test (extend) |
| FR-14 | a dry run, a failed issue and a process killed before commit | the next invoice is issued | it receives the number those attempts showed or would have taken |  |
| FR-15 | a dataset holding invoices with legacy codes and no legal number | it is upgraded and a new invoice is issued | legacy codes are unchanged and searchable and the new number differs from all of them |  |
| FR-15 | a configured next value that would render an existing number | issue is requested | it is refused with an actionable message and nothing is committed |  |
| FR-16 | FIN-T01, T02 and T03 inputs | the drafts are calculated | totals are EUR 850.00, 1260.00 and 1086.00 |  |
| FR-16 | FIN-T04 (three amounts of 0.125) and FIN-T04B (10.05 with two 10% taxes) | they are calculated | totals are EUR 0.39 and 12.07, not the sum-then-round or compounded results |  |
| FR-17 | a draft with a 10% discount, a taxable expense of 20.00, a 22% tax and a non-taxable expense of 15.00 on 1000.00 | it is calculated | the tax basis is 920.00, tax 202.40 and total 1137.40, and each component is listed with its basis |  |
| FR-17 | a negative percentage tax, a discount that makes the net negative, or an amount beyond checked range | it is entered | it is refused with the component named |  |
| FR-18 | a client with invoice-scope minimum EUR 50 and lines totalling 30.00 | a draft is calculated | a 20.00 minimum-fee component appears before discounts |  |
| FR-18 | a job raised by a job-scope minimum, or an invoice in a currency other than the client's | a draft is calculated | no extra minimum is added |  |
| FR-19 | invoices in EUR, JPY (scale 0) and KWD (scale 3) with base EUR | they are issued and read back | each shows exact native and base amounts at the currency's scale with its rate snapshot |  |
| FR-19 | records in two currencies | a total across them is requested | only per-currency and base totals are returned, never a native mixed sum |  |
| FR-20 | a client advance of EUR 500 | it is recorded with no invoice | it shows EUR 500 unallocated and no realized FX |  |
| FR-20 | a zero or negative amount, or a foreign-currency payment with no rate | it is recorded without being declared incomplete | it is refused |  |
| FR-21 | a payment of EUR 1200 and invoices A and B | EUR 1000 goes to A and EUR 200 to B (FIN-T06, AT MC-01) | both balances and the payment's unallocated amount are exact |  |
| FR-21 | an effective date before the payment date or before the issue date | the allocation is confirmed | it is refused |  |
| FR-22 | an invoice with 100.00 outstanding | 100.00 is allocated | it is accepted and the invoice is settled |  |
| FR-22 | the same invoice | 100.01 is allocated, or another client's payment, a draft or a void invoice is used, or two processes allocate 100.00 at once | the excess or invalid request is refused and balances never go negative |  |
| FR-23 | FIN-FX-T13: USD 1000 invoice at 0.92 and GBP 800 receipt at 1.1875 | USD 1000 and GBP 800 are confirmed | outstanding is USD 0, implied rate 1.25 USD/GBP and realized FX EUR +30 |  |
| FR-23 | a cross-currency allocation with only one amount supplied | it is submitted | it is refused and no balance changes |  |
| FR-23 | FIN-FX-T14: GBP 800 at 1.1875 split GBP 400 to a USD 500 invoice at 0.92 and 400 to a EUR 480 invoice | it is posted | base shares are EUR 475 each, FX +15 and -5 (net +10), and over-allocation in either currency or cross-client links are refused |  |
| FR-23 | the FIN-FX-T13 figures applied to a cross-currency refund and to a partial settlement | both are posted | both native amounts, rates and implied cross rate are stored and each residual is exact |  |
| FR-24 | FIN-FX-T01, T02 and T05B | the payments are allocated | realized FX is EUR +30.00, -20.00 and +30.00 and the invoice snapshot is unchanged |  |
| FR-24 | FIN-FX-T03 and T04 | the partial and two-invoice allocations are posted | gains and losses are +12 and -12 (net 0) and +18 and -4 (net +14), each counted once |  |
| FR-25 | FIN-FX-T07: USD 1.00 posted at EUR 0.92 | 0.33, 0.33 and 0.34 are allocated | base shares are 0.30, 0.31 and 0.31 and appending changed no earlier share |  |
| FR-25 | FIN-FX-T09 values +1.005 and -1.005, currencies of scale 0 and 3, and an overflowing input | they are computed | results are +1.01 and -1.01, partials conserve the total and overflow is refused without writing |  |
| FR-25 | FIN-FX-T05: advances, multiple partial allocations, a non-cash adjustment, a reversal and a later catalogue change | the run is reconciled | native and base totals conserve exactly, nothing is counted twice and the original invoice snapshot is unchanged |  |
| FR-25 | generated sequences of allocations, reversals, credits and refunds (MC-02, at least 10000 cases per property) | property suites run | cumulative shares are monotonic and conserve totals, ordering is deterministic and no side exceeds its limit |  |
| FR-26 | the three allocations of FIN-FX-T07 | the middle one is reversed (FIN-FX-T08) | a linked adjustment raises the third share to 0.32, remaining base is 0.30 and before and after values are visible |  |
| FR-26 | an already reversed allocation | it is reversed again | it is refused and no second FX reversal is recorded |  |
| FR-27 | a payment with no active allocation | it is reversed | it remains listed as reversed and receipts exclude it from the reversal date |  |
| FR-27 | a payment with an active allocation | reversal is requested | it is refused listing the allocations |  |
| FR-28 | FIN-FX-T15: EUR 920 invoice, EUR 950 gross, EUR 5 fee | it is posted | FX is EUR +30, fee 5, net receipt 945 and turnover unaffected |  |
| FR-28 | a refund with a fee | it is posted | net outflow is gross plus fee and refund FX ignores the fee |  |
| FR-29 | a net-only receipt | it is recorded and allocated with a confirmed settled amount | gross, fee and FX read unavailable and summaries flag incomplete coverage |  |
| FR-29 | a net-only receipt | totals of realized FX and fees are read | it contributes no zero-valued FX or fee and is counted as incomplete |  |
| FR-29 | a EUR 950 invoice and a EUR net-only receipt with observed net 945 | 950 is allocated, then 945 | 950 is refused `OVER_ALLOCATED_CASH`; 945 leaves 5 outstanding and no fee is recorded (OQ-48, owner decision pending) |  |
| FR-30 | FIN-T08: EUR 1000 invoice, EUR 997 payment | a EUR 3 adjustment is confirmed | the invoice is settled, receipts are 997, turnover 1000 and the adjustment is visible on the invoice |  |
| FR-30 | an adjustment above the outstanding amount or without a reason | it is submitted | it is refused |  |
| FR-31 | an issued USD invoice at 0.92 | a full credit is drafted after the current rate changed | it reproduces the original native and base totals exactly |  |
| FR-31 | prior credits covering part of the invoice | a credit above the remainder, or one on a draft or void invoice, is submitted | it is refused |  |
| FR-32 | FIN-FX-T12: USD 1000 invoice with USD 700 paid | a USD 400 credit is issued | USD 300 reduces the balance, USD 100 is refundable and realized FX is unchanged |  |
| FR-32 | an invoice partly settled by write-off | a credit would exceed outstanding plus refundable cap | it is refused `CREDIT_EXCEEDS_REFUNDABLE` and the invoice view shows both limits (`outstanding`, `refundable_capacity`) (OQ-52) |  |
| FR-33 | an unrefunded credit note | it is voided | the invoice balance returns to its prior value and the number is not reused |  |
| FR-33 | a partly refunded credit note | void is requested | it is refused |  |
| FR-34 | two credit notes with refundable amounts | one refund is allocated across both (FIN-T07) | each remaining refundable amount and the refund residual are exact |  |
| FR-34 | a refund exceeding the refundable amount, or another client's credit | it is confirmed | it is refused |  |
| FR-35 | FIN-FX-T10 and T11: USD 1000 credit of EUR 920 | refunds at 0.90 and 0.95 are posted | FX is EUR +20 and -30 |  |
| FR-35 | FIN-FX-T12 refunds of USD 40 at 0.90 and USD 60 at 0.95 | they are posted | FX is EUR +0.80 and -1.80, payment FX on the invoice is unchanged and neither is counted twice |  |
| FR-36 | posted invoices, payments, refunds and allocations | a rate is added or superseded (MC-03, FIN-FX-T19) | every posted amount and realized difference is identical and only potential valuation changes |  |
| FR-36 | a zero or negative rate, or a pair identical on both sides | it is saved | it is refused |  |
| FR-36 | a FIN-T05 invoice in a foreign currency (USD 1000 at 0.92) | the catalogue rate changes | the invoice still reads EUR 920.00 |  |
| FR-37 | FIN-FX-T16 and T17 inputs | valuation at 0.98 is requested | results are +60 receivable, -6 refundable credit and, after a USD 400 payment, +36 with +12 realized shown separately |  |
| FR-37 | an as-of date before a later settlement, and a fully settled or void invoice | valuation is requested | the earlier date shows the then-open residual and settled or void invoices are excluded |  |
| FR-38 | one currency with a rate and one without (FIN-FX-T18) | valuation runs | the first is valued, the second is unavailable and coverage is flagged |  |
| FR-38 | no rate for any open position | valuation runs | the total reads unavailable, never 0.00 |  |
| FR-39 | a dataset with no posted records | the base currency is changed | it succeeds |  |
| FR-39 | a dataset with one issued invoice | a change is attempted | it is refused |  |
| FR-40 | eligible and ineligible jobs across two clients and two currencies | the batch is previewed and confirmed | one draft per client-currency group is created and no number is assigned |  |
| FR-40 | a preview followed by a change to one selected job | the old plan is confirmed | it is refused as stale and nothing is created |  |
| FR-41 | three payments entered with amounts and links | the batch is previewed and confirmed | all three are posted with stable identifiers and reconcile to the preview |  |
| FR-41 | an item with no entered amount | the batch is confirmed | no amount is defaulted from the invoice balance and that item is excluded with its reason |  |
| FR-42 | a batch of three where the second fails at execution | it is confirmed | items one and three are applied, item two leaves no effect and the report names its reason |  |
| FR-42 | a batch interrupted by a process kill | it is retried with the same key | already applied items are not duplicated, the rest complete and one report covers all items |  |
| FR-43 | a client after the MC-01 run | the account is read | every balance equals the hand-computed value to the minor unit |  |
| FR-43 | a client with legacy records lacking rates | the account is read | affected base and FX values are marked incomplete, not zero |  |
| FR-44 | FIN-FX-T20 records | the period summary is read | turnover 0, receipts EUR 950, refunds EUR 900, payment FX +30, refund FX +20, net FX +50 and no open balance |  |
| FR-44 | a period containing advances and non-cash adjustments | it is read | they add no realized FX and adjustments add no cash |  |
| FR-45 | FIN-FX-T01 and T19 data | an authorized export is made | values match the views and include valuation date and rates |  |
| FR-45 | MCP or CLI mode Disabled | an export is requested | it is denied (exit 3) and no file is written |  |
| FR-46 | Read-only CLI mode | a simulation is requested | it returns the same values the later confirmed posting produces and the dataset is unchanged |  |
| FR-46 | an over-allocating proposal | it is simulated | the same refusal reason as posting is returned |  |
| FR-47 | a reviewed payment plan | it is confirmed unchanged | the posted values equal the plan |  |
| FR-47 | a plan whose invoice received another allocation meanwhile | it is confirmed | it is refused as a revision conflict (exit 6) with nothing written |  |
| FR-48 | the MC-01 run | the audit trail is inspected | each step and each affected record ID is present and no business text or amount appears |  |
| FR-48 | an operation that is refused or rolled back | the audit trail and data are inspected | no record claims a completed write or an allocated number |  |
| FR-49 | CLI in Read and write with confirmation | an issue is planned and confirmed | it succeeds with structured output |  |
| FR-49 | MCP in Read and write | issue, void, payment, refund, allocation or adjustment is attempted directly or through a generic update | it is denied and nothing changes |  |
| FR-50 | a schema 4 dataset with legacy invoices, a paid status and a job billed twice | it is upgraded | stored values are unchanged, the invoice reads settled, duplicates are reported and the job is not eligible | migration_tests.rs (asserts schema 4); schema4_tests.rs; v3_compat.rs; fixtures manifests |
| FR-50 | a legacy invoice | void, credit or allocation is attempted | it is refused as legacy evidence and unchanged |  |
| FR-51 | the views V18, V19, V20, V63 and V90 in Italian and English | a draft is built, issued and voided by keyboard | they match canon §9 and §11: C38 grid with C47 and C48 states, C43 text status labels, C62 review, C51 confirmation with C12 and a required reason, and C32 derived amounts with no UI arithmetic |  |
| FR-51 | a stale plan or a blocked void | the user commits | C53 or a C30 message names the cause, entered values are kept and nothing is committed |  |
| FR-52 | V23, V24, V64, V110, V111, V113 and V140 | FIN-FX-T13 and T15 are entered and reviewed | they follow canon: C61 and C82 allocation editors, C84 cash breakdown, C77 FX provenance, V140 read-only, and gain or loss shown with sign and word, not colour alone |  |
| FR-52 | a missing rate or net-only receipt | the views render | the value reads Not available per canon V140 and V113, never zero |  |
| FR-53 | V21, V22, V65, V142, V25, V26, V66, V112 and V141 | FIN-FX-T12 is performed | the split, limits and both FX figures appear as separately labelled C32 values with C62 review, per canon |  |
| FR-53 | a refund above the remaining credit | review is requested | a C30 validation message appears beside the allocation and the commit action is unavailable |  |
| FR-54 | V79 and V80 | a batch with exclusions is previewed and committed | they use C38 to C43, C54 and C60 per canon and list included and excluded IDs with reasons before commit |  |
| FR-54 | a batch with one failed item | it finishes | the C60 report shows each outcome with text status and can be reopened |  |
| FR-55 | V53, V89, V114, V115, V95, V96 and V32 | summaries and a valuation are viewed | figures are separate per canon V89, C44 and C83 show coverage, and CSV export is offered |  |
| FR-55 | a missing valuation rate | V115 opens | the V116 state shows currency, date and native exposure and marks the aggregate incomplete |  |
| FR-01 | a job on a non-void legacy invoice | billable jobs are listed | it is excluded as legacy billed and adding it gives `JOB_LEGACY_BILLED` |  |
| FR-05 | a EUR draft with base EUR | issue is requested with a rate | it is refused `RATE_NOT_ALLOWED` and no number is consumed |  |
| FR-05 | a reviewed issue plan and another invoice issued meanwhile from the same sequence | the plan is confirmed | it applies and reports the number actually taken |  |
| FR-06 | a client without payment terms | an invoice is issued on 2027-01-10 | the due date is 2027-02-09 |  |
| FR-10 | a draft, or an issued invoice and an empty reason | void is requested | it is refused and nothing changes |  |
| FR-26 | FIN-FX-T12 state (USD 700 paid, USD 100 refundable) | the payment allocation is reversed | it is refused `CREDIT_DEPENDS_ON_PAYMENT` |  |
| FR-31 | lines 600 and 400 with 10% discount and 22% tax (total 1098.00) | a line credit of 100 and then a remainder credit are issued | they total 109.80 and 988.20 |  |
| FR-32 | USD 1.00 invoice at 0.92 with USD 0.07 paid | a USD 0.94 credit is issued | reduction is 0.93, refundable 0.01, credit base EUR 0.86, rounding residual EUR -0.01 and no realized FX |  |
| FR-33 | two issued credit notes on one invoice | the earlier one is voided | it is refused `CREDIT_VOID_ORDER`; after voiding the later one it succeeds |  |
| FR-34 | a repeated refund request with the same idempotency key | it is confirmed twice | one refund exists and the first result is returned |  |
| FR-37 | a catalogue rate dated after the as-of date only | valuation is requested | the position is unavailable and coverage is incomplete |  |
| FR-44 | a FIN-FX-T01 gain posted in January and reversed in February | both months are summarized | January shows gain 30, February loss 30, and January is not restated |  |
| FR-51 | Read-only access, an empty dataset and a load failure | V18, V19 and V20 are opened | C47 (no data or unauthorized) and the load-error state are distinct, C48 keeps existing rows on refresh and no write action is offered, per canon §9 |  |
| FR-52 | a payment review whose commit fails with `MAINTENANCE_BUSY` | the user retries | C30 shows the cause, V64 keeps the values and exactly one payment exists |  |
| FR-53 | a later credit note on the same invoice, or a plan gone stale | void or commit is requested on V142 or V66 | a C30 message or C53 names the cause per canon §6 and §9 and nothing changes |  |
| FR-54 | V79 and V80 with only excluded items, or a preview gone stale | commit is attempted | commit is unavailable or C53 is shown, entries are kept and nothing is created |  |
| FR-55 | an empty period, no open foreign position and a locked base currency | V89, V115 and V32 are opened | zero figures are complete, V115 shows C47 (not V116) and the base currency is read-only with its reason, per canon §6 and §9 |  |

---

## 8. Open Questions

Items marked **[COSTLY TO REVERSE]** fix stored data or legal numbering and should be confirmed at the spec gate.

- [ ] **OQ-01** — Vision gap: docs/canon/product-vision.md does not exist. Alignment was checked against the parent LP §2 and v0.18; no conflict with a non-goal was found.
- [ ] **OQ-02** — [ASSUMED] Billable jobs are completed, non-cancelled jobs only; open jobs cannot be invoiced in advance. Zero-amount (free) jobs may be lines but an invoice total must be above zero.
- [ ] **OQ-03** — [ASSUMED] **[COSTLY TO REVERSE]** A draft reserves its jobs (the active-billing link starts at draft, ends at line removal, discard or void). Drafts have internal codes only, no legal number, and may lack a rate until issue.
- [ ] **OQ-04** — [ASSUMED] **[COSTLY TO REVERSE]** Legal numbering applies to invoices and credit notes; payments and refunds are identified by their independent internal codes. Internal codes and legal numbers stay separate.
- [ ] **OQ-05** — [ASSUMED] **[COSTLY TO REVERSE]** Default sequences are global, yearly, formatted YYYY-NNNN for invoices and NC-YYYY-NNNN for credit notes; reset period may be never, yearly or monthly, keyed on the document date. Owner must confirm before real invoices are issued.
- [ ] **OQ-06** — [ASSUMED] **[COSTLY TO REVERSE]** A legal number is unique per document type across newly issued documents. Preserved legacy numbers may repeat across clients, as TO3000 5D allows (unique per number and client), so the stored constraint must not forbid that.
- [ ] **OQ-07** — [ASSUMED] **[COSTLY TO REVERSE]** Issue dates may be backdated, even before the date of an earlier number in the sequence; the plan warns but does not refuse. WordLedger certifies no fiscal numbering rule.
- [ ] **OQ-08** — [ASSUMED] **[COSTLY TO REVERSE]** M4 issue freezes a structured snapshot only; the rendered original required by FR-FIN-02 is produced in M5 from that snapshot. The snapshot holds client facts and any business identity already stored; no issuer identity fields were found in the assessed scope, so M5 rendering of M4-issued invoices needs the owner and architect to decide what issuer data is frozen now.
- [ ] **OQ-09** — [ASSUMED] **[COSTLY TO REVERSE]** Components are entered per document. Tax percentages are zero or positive: withholding (ritenuta d'acconto) as a negative tax is not supported. Owner please confirm, as Italian translators may need it.
- [ ] **OQ-10** — [ASSUMED] **[COSTLY TO REVERSE]** A taxable expense or adjustment enters the tax basis after discounts and markups; non-taxable items are added after tax. A negative net or total is refused.
- [ ] **OQ-11** — [ASSUMED] **[COSTLY TO REVERSE]** Credit notes are a full credit or a net amount per invoice line. The credit base value comes from cumulative allocation of the invoice base total; the refundable part's base is the credit base minus the reduction part's invoice-side base. The architect must show this conserves exactly in all orders.
- [ ] **OQ-12** — [ASSUMED] **[COSTLY TO REVERSE]** Refundable credit is capped by cash received on the invoice less refundable credit already granted; write-offs do not create refundable credit.
- [ ] **OQ-13** — [ASSUMED] **[COSTLY TO REVERSE]** A reversal is dated by the user and its FX counts in the period of that date; earlier period summaries are not restated. Allocation effective date defaults to the later of payment and issue date.
- [ ] **OQ-14** — [ASSUMED] A payment or refund is corrected only by reversal and re-entry; amounts are never edited.
- [ ] **OQ-15** — [ASSUMED] **[COSTLY TO REVERSE]** A net-only receipt may be allocated after the user confirms the settled document amount; its base and FX values stay unavailable until it is reversed and re-recorded with the split.
- [ ] **OQ-16** — [ASSUMED] Non-cash adjustments apply to invoice balances only, not to refundable credit. Turnover is the document total including taxes and expenses, of issued non-void invoices less issued credit notes.
- [ ] **OQ-17** — [ASSUMED] **[COSTLY TO REVERSE]** Batch execution is per item all-or-nothing (not whole-batch), with a persisted report; batch invoicing creates drafts only, one per client and currency, and never issues.
- [ ] **OQ-18** — [ASSUMED] **[COSTLY TO REVERSE]** Pre-M4 invoice, payment and allocation rows are read-only legacy evidence: no backfill, no new credit, allocation or void against them; their FX is incomplete. Real imported data needing operations is an M6 import decision.
- [ ] **OQ-19** — [ASSUMED] M4 ships the GUI views for its own workflows (canon V18 to V26, V32, V53, V63 to V66, V79, V80, V89, V90, V95, V96, V110 to V116, V140 to V142) although M6 is GUI completion, following the M3 precedent.
- [ ] **OQ-20** — Owner decision needed: v0.18 MVP and canon V51 and V81 include a business-expense register, but the parent LP assigns no M4 FR to it. It is left out; assign it to a milestone.
- [ ] **OQ-21** — [ASSUMED] No refund of an unallocated advance or overpayment exists (v0.18 allocates refunds only against credit notes). Until decided, the excess stays as unallocated cash; returning it cannot be recorded.
- [ ] **OQ-22** — [ASSUMED] Potential FX uses the latest catalogue rate dated on or before the as-of date with no maximum age; the rate date is always shown.
- [ ] **OQ-23** — [ASSUMED] Payment terms default to 30 days when the client has none; overdue compares the due date with the local civil date from the injected clock.
- [ ] **OQ-24** — [ASSUMED] The NFR-01 thresholds, including batch and valuation figures, have no source in v0.18.
- [ ] **OQ-25** — [ASSUMED] Canon gaps and staleness: no canon view defines payment or refund reversal or credit note void (V140 to V142 forbid actions there; V111 is assumed to host allocation and movement correction, V90 pattern for credit void), and V21, V23 and V25 mockups are stale, so canon text is authoritative. A canon amendment is needed.
- [ ] **OQ-26** — [ASSUMED] **[COSTLY TO REVERSE]** (sp-architect, AD-01) Pre-M4 invoice, payment and allocation rows stay in their schema-3 tables, untouched and read-only; M4 never converts them into `fin_*` rows. Whether real imported history becomes operable records is the M6 import decision.
- [ ] **OQ-27** — [ASSUMED] (sp-architect, AD-02) Discarding a draft deletes its rows; its internal code stays allocated, so internal codes (not legal numbers) can show gaps.
- [ ] **OQ-28** — [ASSUMED] (sp-architect, AD-04) The provisional legal number in a plan is shown but not bound into the plan token, so concurrent issues do not make each other's plans stale; the applied result reports the number actually taken.
- [ ] **OQ-29** — [ASSUMED] (sp-architect, AD-10) `--dry-run` of a definitive operation still requires Read & write (M3 behaviour); in Read-only mode the user runs the separate Read simulations, which return the same values. Owner to confirm against v0.18 §10.3.
- [ ] **OQ-30** — [ASSUMED] **[COSTLY TO REVERSE]** (sp-architect, AD-07) Credit notes of one invoice are voided latest first. This keeps every credit note's base value fixed; voiding an earlier one requires voiding the later ones first.
- [ ] **OQ-31** — [ASSUMED] **[COSTLY TO REVERSE]** (sp-architect, ALG-3) A per-line credit re-applies the invoice's percentage discounts, markups and taxes; fixed components and the minimum fee are credited only by a remainder (full) credit.
- [ ] **OQ-32** — [ASSUMED] (sp-architect, ALG-6/7) The difference between the invoice-side and credit-side base shares of a credit reduction (at most 2 minor units) is reported as a rounding residual, never as realized FX or cash.
- [ ] **OQ-33** — [ASSUMED] (sp-architect, ALG-7) Reversing a payment allocation is refused while it would leave the invoice's refundable credit above the cash still received on it.
- [ ] **OQ-34** — [ASSUMED] (sp-architect, AD-13) "Today" for overdue and defaults is the OS local date of the injected instant, computed through SQLite's `localtime`; no time-zone crate is added.
- [ ] **OQ-35** — [ASSUMED] (sp-architect, AD-11) A batch (at most 500 items) holds the CLI or MCP policy guard while it runs, so a GUI revocation waits for its end, as M3 already accepts for single operations.
- [ ] **OQ-36** — [ASSUMED] (sp-architect) A bank fee is recorded only together with its payment or refund; a wrong fee is corrected by reversing and re-entering the movement, and a reversed movement removes its fee from the totals from the reversal date.
- [ ] **OQ-37** — [ASSUMED] (sp-architect, ALG-6) FIN-FX-T15 is read as a USD 1,000 invoice at 0.92 (EUR 920 historical) settled by a EUR 950 gross receipt with a EUR 5 fee; an EUR-denominated invoice cannot produce FX in an EUR base.
- [ ] **OQ-38** — [ASSUMED] (sp-architect, §5.1.1) Registry exposure for MCP follows the v0.18 catalogue now (reads R, invoice and credit drafts W, everything definitive hidden), but `apps/mcp` advertises no finance tool until M6.
- [ ] **OQ-39** — [ASSUMED] (sp-architect, AD-17) CLI exports go to stdout only; the GUI saves an export through the GUI-only `save_export`, which writes atomically to the chosen absolute path outside the profile folder.
- [ ] **OQ-40** — [ASSUMED] **[COSTLY TO REVERSE]** (sp-architect, follows OQ-08) The issue snapshot freezes client facts and payment terms only, because no issuer identity is stored today; M5 must either add an issuer snapshot before rendering M4-issued invoices or render them with the current identity, labelled as such.
- [ ] **OQ-41** — [ASSUMED] (sp-architect, AD-15) Fixture generator version 3 writes only M4 finance rows; legacy behaviour is tested from the committed synthetic `v4-rows.sql`. Profiles seeded by an older generator become uncheckable by `diagnostics check`, as with every generator bump.
- [ ] **OQ-42** — [ASSUMED] (sp-architect, ALG-10) Realized gains and losses in a period are the positive and negative rows (postings, conguagli, reversals) dated in it; a reversal of an earlier gain therefore shows as a loss in the reversal's period, and the net is unaffected.
- [ ] **OQ-43** — **(blocks tests)** (sp-qa, §5.4 ALG-2 vs §5.1.6) `ComponentValue::Percent` is allowed for adjustments and expenses, but ALG-2 stages 4 and 6 define only fixed amounts, so their percentage basis is undefined. Refuse the combination or define the basis. → [ASSUMED] (sp-architect) Refused: `Adjustment` and `Expense` take fixed amounts only; a percentage is `Validation(invoice.components, PERCENT_NOT_ALLOWED)` (§5.1.6, ALG-2 stages 4 and 6, EC-50). Rationale: no basis is defined for them, and refusing is reversible later by adding a basis; guessing one is not.
- [ ] **OQ-44** — (sp-qa, §5.2) `fin_invoice_frozen` and the credit-note equivalent do not list `status`, so direct SQL can set issued back to draft and then edit frozen columns; line and component triggers cover update and delete but not insert. Confirm whether the triggers must close this. → [ASSUMED] (sp-architect) Closed by triggers (§5.2): status moves only draft→issued→void; an issued row must carry its posting facts; rows are born draft; void fields change only with the issued→void move; lines, components and credit lines refuse late inserts; billing reservations are inserted only for drafts and kept while the invoice is issued (EC-46). Rationale: fail-closed against direct SQL, at no cost to valid paths.
- [ ] **OQ-45** — **(blocks tests)** (sp-qa, §5.1.6 vs EC-01) `NumberingView` requires an `id` and has no "not yet created" state, so `numbering.list` cannot express EC-01. Related: a client sequence saved before the lazy global default exists is not checked by `SEQUENCE_OVERLAP` against it (FR-12). → [ASSUMED] (sp-architect) `NumberingView` has `id: Option`, `revision: Option` and `state: DefaultNotCreated | Active | Archived`; `SEQUENCE_OVERLAP` also checks not-yet-created defaults; a default is created lazily only if no global sequence of that kind was ever defined, otherwise issue is `NUMBERING_NOT_CONFIGURED` (ALG-11, EC-01, EC-49). Rationale: never silently replace an archived numbering the owner chose.
- [ ] **OQ-46** — (sp-qa, §5.1.6 vs ALG-10, OQ-32) `FinancialSummaryView` and `RealizedFxRow` have no field for the rounding residual that ALG-10 says is reported separately. Tests assert it only on `SettlementView` until a field exists. → [ASSUMED] (sp-architect) `FinancialSummaryView.credit_rounding_residual: Figure` added; `RealizedFxRow` lists only `realized_fx` differences (ALG-10). Rationale: residuals stay visible but are never mixed into FX.
- [ ] **OQ-47** — (sp-qa, ALG-10 vs OQ-36) ALG-10 counts fees by `fee_on` and does not subtract fees of reversed movements from fees or net receipts; OQ-36 says they leave the totals from the reversal date (tests follow OQ-36). "net receipts = gross − fees" also does not say whether refund fees are included (tests assume payment fees only). For a partly valued valuation total, tests assume `Available(sum of valued)` with `complete = false`. → [ASSUMED] (sp-architect) As the tests assume: fees of reversed movements leave bank fees and net receipts from the reversal's effective date; net receipts subtract payment fees only, refund fees count in bank fees; a partly valued valuation total is `Available(sum of valued)` with `complete = false` and counts (ALG-9, ALG-10). Rationale: follows OQ-36 and never presents a partial figure as complete.
- [ ] **OQ-48** — **(owner)** (sp-qa, ALG-6 vs OQ-15) For a same-currency net-only receipt, `document_amount` must equal `cash_amount` and cannot exceed the observed net, so an invoice of 950 paid with net 945 cannot be settled except by a non-cash adjustment that misstates a fee. Confirm. → [ASSUMED] **[OWNER DECISION NEEDED]** (sp-architect) Safe behaviour kept: a net-only receipt settles at most its observed net; the gap stays outstanding; no fee is ever inferred or recorded. The user may reverse and re-enter the receipt as gross with a known fee, leave the gap open, or record an explicit `write_off` reported as a non-cash adjustment, never as a fee (ALG-6, EC-34, §7 FR-29 row). The owner must decide whether M4 should offer a dedicated "unexplained bank charge" settlement kind.
- [ ] **OQ-49** — (sp-qa, §5.1.6) Date ordering is undefined for credit `issue_on` before the invoice issue date, `voided_on` before `issue_on`, `from > to` in `SummaryQuery`, and the unit of the 500 limit in an invoice batch (groups or jobs; one group may exceed the 500-job draft limit). Tests assume refusal with `DATE_ORDER` and a limit on expanded jobs. → [ASSUMED] (sp-architect) Refused with `Validation(…, DATE_ORDER)` (exit 2) for credit `issue_on` before the invoice's, `voided_on` before `issue_on`, and `from > to`; the invoice-batch limit is 500 expanded jobs, so no group exceeds the 500-job draft limit (§5.1.2, ALG-13, EC-47). Rationale: refusing undefined orderings is the fail-closed choice.
- [ ] **OQ-50** — (sp-qa, §6.1) CSV export neutralization of formula-like text is not specified; tests require it for any free-text column. → [ASSUMED] (sp-architect) Specified in §5.4 "Export rendering": text cells starting with `=`, `+`, `-`, `@`, tab or CR get a leading `'`; numeric columns and JSON are never altered (EC-48). Rationale: OWASP CSV-injection guidance; stored data stay verbatim.
- [ ] **OQ-51** — (sp-qa, NFR-04) Kill and failure at every write step needs a test-only failing `BusinessStore` wrapper; WS-1 ports must allow it without a production failpoint. `proptest` (already a workspace dependency) becomes a dev-dependency of the crate hosting `m4_properties`. → [ASSUMED] (sp-architect) Test-only `FailingStore<S: BusinessStore>` in `crates/backend-local/tests/support/failing_store.rs` (WS-8) wraps the real store and fails the N-th write call; kills use a CLI child process; WS-8 adds `proptest` to `[dev-dependencies]` of `crates/backend-local/Cargo.toml` (§5.1.7, §4.1). Rationale: no production failpoint or hidden constructor.
- [ ] **OQ-52** — (sp-qa, §5.1.2, FR-32, FR-02) `CREDIT_EXCEEDS_REFUNDABLE` carries no amounts and no DTO exposes the cash cap, so "both limits shown" has no source (tests assert the code and the invoice balance). Draft mismatch and cancelled-job refusals are assumed to use the existing `CLIENT_MISMATCH`, `CURRENCY_MISMATCH` and `RECORD_CANCELLED`; §5.1.2 does not say. OQ-11 wording (refundable base from the invoice-side share) is superseded by ALG-7 (credit-side share). → [ASSUMED] (sp-architect) `BalanceView` gains `cash_received` and `refundable_capacity`; the error keeps no amounts (NFR-06) and the GUI and CLI show both limits from the invoice view; `CLIENT_MISMATCH`, `CURRENCY_MISMATCH` and `RECORD_CANCELLED` are reused with their M3 meaning (§5.1.2). OQ-11's wording is superseded by ALG-7: the refundable part's carrying value is the credit-side share `B_c − R(B_c × r / C)`.

---

## 9. Glossary

**Conditional** — omit this section if `parent_spec` is set and its §9 covers every domain term used in this spec.

<!-- If a parent_spec exists, inherit its glossary (spec §9).
     Only add terms here that are new to THIS spec or that refine
     a parent definition for this specific context.
     Do not redefine terms from the parent — reference them. -->


| Term | Definition |
|------|------------|
| | |
