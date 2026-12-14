> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-PLAN] WordLegger M4 — Financial lifecycle, FX and corrections

```yaml
# metadata
project: wordlegger
version: 1.0.0
context-priority: high
parent_plan: docs/plans/lp-20261207-wordlegger-mvp-plan.md
parent_milestone: 4
```

**Date**: 2026-12-13
**Author**: sp-planner
**Status**: archived
**Archived-date**: 2026-12-14
**Spec ref**: `docs/specs/sp-20261213-wordlegger-m4-financial-lifecycle-spec.md`

---

## 1. Context

LP milestone 4: invoicing, legal numbering, allocations, credits, refunds, realized and potential FX, fees, batches and corrections, reconciled to the minor unit (spec FR-01..55, NFR-01..08; parent FR-FIN-01..16, FR-DOM-04, FR-DATA-08; MC-01..03). The spec binds design through AD-01..AD-17 and ALG-1..13; task descriptions cite them and do not restate them. Blocking debt comes first (assessment B1-B8): oracles and schema-4 fixtures, migration and registration, contract with typed plans, billing guards.

The crates form one dependency chain (domain, backend-api, application, persistence, backend-local, then CLI and GUI), so the backend is mostly serial. A wave runs tasks in parallel only when they cannot break each other's build: files not yet compiled, independent crates (fixtures; CLI and GUI), or integration-test binaries.

> ⚠️ Spec gaps and open decisions (planned on the spec's stated assumption, none invented):
> - OQ-48 (owner decision pending): a net-only receipt settles at most its observed net; no fee is inferred.
> - OQ-25: no canon view for payment/refund reversal or credit-note void; V111 and V90 patterns are assumed and marked `<!-- CANON GAP -->`.
> - OQ-40: the issue snapshot has no issuer identity (M5 concern).
> - The spec is in status `review` with no approver recorded; items tagged COSTLY TO REVERSE (OQ-26, 30, 31, 40) are not owner-confirmed.

---

## 2. Dependency Graph

```mermaid
graph TD
    T01["TASK-01"]
    T02["TASK-02"]
    T03["TASK-03"]
    T04["TASK-04"]
    T05["TASK-05"]
    T06["TASK-06"]
    T07["TASK-07"]
    T08["TASK-08"]
    T09["TASK-09"]
    T10["TASK-10"]
    T11["TASK-11"]
    T12["TASK-12"]
    T13["TASK-13"]
    T14["TASK-14"]
    T15["TASK-15"]
    T16["TASK-16"]
    T17["TASK-17"]
    T18["TASK-18"]
    T19["TASK-19"]
    T20["TASK-20"]
    T21["TASK-21"]
    T22["TASK-22"]
    T23["TASK-23"]
    T24["TASK-24"]
    T25["TASK-25"]
    T26["TASK-26"]
    T27["TASK-27"]
    T28["TASK-28"]
    T29["TASK-29"]
    T30["TASK-30"]
    T31["TASK-31"]
    T32["TASK-32"]
    T33["TASK-33"]
    T34["TASK-34"]
    T35["TASK-35"]
    T36["TASK-36"]
    T37["TASK-37"]
    T38["TASK-38"]
    T39["TASK-39"]
    T40["TASK-40"]
    T41["TASK-41"]
    T42["TASK-42"]
    T43["TASK-43"]
    T44["TASK-44"]
    T45["TASK-45"]
    T46["TASK-46"]
    T47["TASK-47"]
    T48["TASK-48"]
    T02 --> T04
    T01 --> T05
    T04 --> T06
    T06 --> T07
    T03 --> T07
    T07 --> T08
    T08 --> T09
    T05 --> T10
    T09 --> T10
    T10 --> T11
    T11 --> T12
    T11 --> T13
    T12 --> T14
    T14 --> T15
    T15 --> T16
    T16 --> T17
    T17 --> T18
    T13 --> T19
    T18 --> T19
    T19 --> T20
    T19 --> T21
    T19 --> T22
    T02 --> T22
    T20 --> T23
    T21 --> T24
    T19 --> T25
    T02 --> T25
    T23 --> T26
    T02 --> T26
    T24 --> T27
    T22 --> T28
    T25 --> T28
    T27 --> T29
    T19 --> T30
    T29 --> T31
    T28 --> T32
    T19 --> T32
    T31 --> T33
    T19 --> T34
    T33 --> T35
    T19 --> T36
    T13 --> T36
    T35 --> T37
    T13 --> T38
    T19 --> T38
    T37 --> T39
    T39 --> T40
    T40 --> T41
    T36 --> T42
    T38 --> T42
    T41 --> T43
    T43 --> T44
    T26 --> T44
    T30 --> T44
    T32 --> T44
    T34 --> T44
    T36 --> T44
    T38 --> T44
    T42 --> T45
    T44 --> T45
    T45 --> T46
    T46 --> T47
    T46 --> T48
```

---

## 3. Execution Waves

Wave N+1 starts only when wave N is complete, so chains are ordered by wave even where no edge is drawn.

### Wave 1 — Fixtures on untouched code, oracles, checks

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-01 | Schema-4 compatibility fixtures on the untouched M3 code | dba | ✓ | — |
| TASK-02 | Hand-written financial oracles | test-writer-fixer | ✓ | — |
| TASK-03 | Architecture and traceability check rules | test-writer-fixer | ✓ | — |

### Wave 2 — Domain arithmetic; migration SQL (unregistered)

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-04 | Domain: calculation, rates, numbering, codes, time and money | rust-engineer | ✓ | TASK-02 |
| TASK-05 | Migration 0005 SQL (not yet registered) | dba | ✓ | TASK-01 |

### Wave 3 — Domain ledgers

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-06 | Domain: ledgers, settlement differences, credit split, balances, valuation | rust-engineer | — | TASK-04 |

### Wave 4 — Contract types (contract-first)

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-07 | Contract types: finance DTOs, traits, ids, errors, registry | rust-engineer | — | TASK-06, TASK-03 |

### Wave 5 — Contract wiring and stubs

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-08 | Contract wiring: composition stubs, Plan fields, JobBilling, scripted mock | rust-engineer | — | TASK-07 |

### Wave 6 — Ports and repository stubs

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-09 | Application ports, persistence stubs and LocalCalendar | rust-engineer | — | TASK-08 |

### Wave 7 — Schema 5 registration (blocking tech debt)

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-10 | Register schema 5 across migrations, dictionary, records, counts, reconciliation | dba | — | TASK-05, TASK-09 |

### Wave 8 — Fixture row types and loaders

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-11 | Fixture row types and bulk loaders for finance tables | rust-engineer | — | TASK-10 |

### Wave 9 — Document repositories; fixture generator

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-12 | Repositories: documents, numbering and rates | dba | ✓ | TASK-11 |
| TASK-13 | Fixture generator version 3 | rust-engineer | ✓ | TASK-11 |

### Wave 10 — Cash and ledger repositories

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-14 | Repositories: cash, ledger, reports, batch and legacy | dba | — | TASK-12 |

### Wave 11 — Runner and billing guards

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-15 | Runner: confirmation rules, affected audit, batched execution, job guards | rust-engineer | — | TASK-14 |

### Wave 12 — Document services

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-16 | Services: eligibility, invoices, credit notes, numbering | rust-engineer | — | TASK-15 |

### Wave 13 — Settlement services

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-17 | Services: cash, settlement and rates | rust-engineer | — | TASK-16 |

### Wave 14 — Report, batch and legacy services

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-18 | Services: accounts, summaries, export, batch and legacy views | rust-engineer | — | TASK-17 |

### Wave 15 — Backend composition

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-19 | Backend composition: FinanceBackend and settings over the local profile | rust-engineer | — | TASK-13, TASK-18 |

### Wave 16 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-20 | CLI: invoices, credit notes and rates/numbering commands | rust-engineer | ✓ | TASK-19 |
| TASK-21 | GUI shell: routes, navigation, feature stubs, amount widget | rust-engineer | ✓ | TASK-19 |
| TASK-22 | Acceptance: FIN-T01 to T09A | test-writer-fixer | ✓ | TASK-19, TASK-02 |

### Wave 17 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-23 | CLI: payments, refunds, settlements, finance and batch commands | rust-engineer | ✓ | TASK-20 |
| TASK-24 | GUI invoices: list and detail | ui-designer | ✓ | TASK-21 |
| TASK-25 | Acceptance: FIN-FX-T01-T05 and T07-T20 | test-writer-fixer | ✓ | TASK-19, TASK-02 |

### Wave 18 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-26 | CLI process contract and MC-01 through CLI | test-writer-fixer | ✓ | TASK-23, TASK-02 |
| TASK-27 | GUI invoices: draft, review, void and correction | ui-designer | ✓ | TASK-24 |
| TASK-28 | Acceptance: MC-01 end to end and MC-03 | test-writer-fixer | ✓ | TASK-22, TASK-25 |

### Wave 19 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-29 | GUI payments: list, record and detail | ui-designer | ✓ | TASK-27 |
| TASK-30 | MC-02 property suites | test-writer-fixer | ✓ | TASK-19 |

### Wave 20 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-31 | GUI payments: cross-currency, allocation and bank fee | ui-designer | ✓ | TASK-29 |
| TASK-32 | Invariants and two-process concurrency | test-writer-fixer | ✓ | TASK-28, TASK-19 |

### Wave 21 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-33 | GUI credit notes: list, draft, review, detail and void | ui-designer | ✓ | TASK-31 |
| TASK-34 | Atomicity, process kill and storage failures | test-writer-fixer | ✓ | TASK-19 |

### Wave 22 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-35 | GUI refunds: list, record, review, detail and credit allocation | ui-designer | ✓ | TASK-33 |
| TASK-36 | Surface, security, compatibility and round trip | test-writer-fixer | ✓ | TASK-19, TASK-13 |

### Wave 23 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-37 | GUI batch invoicing and batch payments | ui-designer | ✓ | TASK-35 |
| TASK-38 | NFR-01 finance performance | test-writer-fixer | ✓ | TASK-13, TASK-19 |

### Wave 24 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-39 | GUI client account, summaries, realized and potential FX | ui-designer | — | TASK-37 |

### Wave 25 — CLI, GUI and acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-40 | GUI exchange rates, numbering and base currency settings | ui-designer | — | TASK-39 |

### Wave 26 — String review; architecture doc

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-41 | Italian/English review of all M4 strings | en-it-software-translator | ✓ | TASK-40 |
| TASK-42 | Update docs/ARCHITECTURE.md | rust-engineer | ✓ | TASK-36, TASK-38 |

### Wave 27 — GUI acceptance

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-43 | GUI acceptance, accessibility and localization | test-writer-fixer | — | TASK-41 |

### Wave 28 — Defect remediation

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-44 | Defect remediation from acceptance waves | rust-engineer | — | TASK-43, TASK-26, TASK-30, TASK-32, TASK-34, TASK-36, TASK-38 |

### Wave 29 — Traceability

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-45 | Traceability matrix for M4 | test-writer-fixer | — | TASK-42, TASK-44 |

### Wave 30 — Final gate

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-46 | Final gate | test-writer-fixer | — | TASK-45 |

### Wave 31 — Help docs update (advisory)

| Task | Description | Agent | Parallel | Depends on |
|------|-------------|-------|----------|------------|
| TASK-47 | Update docs/recovery/recovery.en.md §4-check-the-database (and GUI copy) | en-it-software-translator | ✓ | TASK-46 |
| TASK-48 | Update docs/recovery/recovery.it.md §4-controllare-il-database (and GUI copy) | en-it-software-translator | ✓ | TASK-46 |

---

## 4. Tasks

### TASK-01 — Schema-4 compatibility fixtures on the untouched M3 code

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-50, NFR-05
**Files in scope**: `tests/fixtures/schema/v4-rows.sql`, `tests/fixtures/archives/v4-plain.zip`, `tests/fixtures/README.md`
**Agent**: dba
**Tech context**: SQLite seed rows and a synthetic backup archive written by the M3 build

**Description**:
Hand-write synthetic schema-4 rows (spec AD-15): a legacy invoice with stored `paid`, one job on two invoices, a cancelled job on an invoice, a payment without rate, unknown currency and status codes. Build the archive with the current (schema-4) diagnostics binary, following the README procedure used for v3; record the SHA-256. Must be done before any M4 code exists.

**Test to write first** (TDD):
```
In the scratchpad, apply migrations 0001-0004 with `sqlite3 -bail`, load v4-rows.sql, assert: job J is on 2 invoice_line rows, 1 invoice has status paid, 1 cancelled job is invoiced, 1 payment has no rate. Back the profile up with the diagnostics tool and `unzip` the archive: manifest schema_version = 4.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Archive produced by the pre-M4 build; SHA-256 and procedure recorded in the README

---

### TASK-02 — Hand-written financial oracles

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: —
**Spec refs**: NFR-02, FR-16..18, FR-23..26, FR-31..35, FR-37, FR-44
**Files in scope**: `tests/fixtures/financial/{fin_t,fin_fx_t,mc01}.json` (new)
**Agent**: test-writer-fixer
**Tech context**: Expected-value fixtures; decimal strings, synthetic only

**Description**:
Transcribe expected values for FIN-T01-T09A (incl. T04B, T05B), FIN-FX-T01-T05 and T07-T20, and the MC-01 script of spec §4.3 (inputs, every balance, base value, FX, number, period summary), from the spec §5.4 / §7 and product rules 5.2/5.4. Never computed by code. One documented JSON shape (top-level key = test id: inputs + expected).

**Test to write first** (TDD):
```
A stdlib-only check in the scratchpad parses the three files and asserts every required id is present exactly once and every amount is a decimal string; samples: FIN-T03 total "1086.00", FIN-T04B "12.07", FIN-FX-T07 shares ["0.30","0.31","0.31"], T20 {turnover "0.00", receipts "950.00", refunds "900.00", fx_net "50.00"}.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No float literals; each value traceable to a spec line; contradictions found are reported, not resolved silently

---

### TASK-03 — Architecture and traceability check rules

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-49, NFR-06
**Files in scope**: `tests/check_architecture.py`, `tests/test_check_architecture.py`, `tests/check_traceability.py`, `tests/test_check_traceability.py`, `tests/traceability_contract.py`
**Agent**: test-writer-fixer
**Tech context**: Python source-rule checkers

**Description**:
Forbid `FinanceSettingsAdmin` and `save_export` in non-test code under `apps/cli` and `apps/mcp`; require an acceptance reference to carry the requirement ID in the test name (new M4 references only, existing cited tests are not renamed); fail a `PLANNED` row of a closed milestone (spec §4.1).

**Test to write first** (TDD):
```
Planted `use wl_backend_api::FinanceSettingsAdmin;` in a temp apps/cli tree -> check fails naming the file; same line under `#[cfg(test)]` passes; an M4 row FR-FIN-01 citing `rust:foo` fails, `rust:fr_fin_01_foo` passes; a PLANNED M3 row fails; the current repository passes both checks.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Both checks pass on the current tree

---

### TASK-04 — Domain: calculation, rates, numbering, codes, time and money

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-02
**Spec refs**: FR-12, FR-13, FR-16..19, FR-25, NFR-02
**Files in scope**: `crates/domain/src/finance/{mod,percent,calculation,fx,numbering,codes}.rs`, `crates/domain/src/{lib,time,money}.rs` and their tests
**Agent**: rust-engineer
**Tech context**: Pure exact-decimal Rust (i128, checked); no dependency on backend-api

**Description**:
ALG-1, ALG-2, ALG-3, ALG-4, ALG-11 (format, period key) and `finance::codes`; `CivilDate::checked_add_days`; `Money::{zero,checked_neg,checked_sum}`. Domain defines its own component/input types.

**Test to write first** (TDD):
```
percent_of(10.05,10) = 1.01 and of -10.05 = -1.01; KWD 1.005 x rate 3 = EUR 3.02; calculate: FIN-T01 850.00, T02 1260.00, T03 1086.00, T04 0.39, T04B 12.07, FR-17 1137.40, minimum 50 over lines 30 -> fee 20; lines 600+400, -10%, tax 22%: line credit 100 -> 109.80, then Remainder -> 988.20; percentage Expense -> PERCENT_NOT_ALLOWED; i64::MAX x 2 -> Overflow; `{YYYY}-` 4 digits value 1 in 2027 -> "2027-0001"; yearly without year token -> SEQUENCE_FORMAT; 2027-01-10 + 60 days = 2027-03-11; unknown code stays unknown. Expected values literal or from tests/fixtures/financial.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wl-domain --locked` and clippy on wl-domain pass

---

### TASK-05 — Migration 0005 SQL (not yet registered)

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-03, FR-08, FR-14, FR-19, FR-48
**Files in scope**: `crates/persistence/migrations/0005_finance.sql` (new)
**Agent**: dba
**Tech context**: SQLite STRICT tables, partial unique indexes, immutability triggers

**Description**:
Write the full DDL of spec §5.2: 21 tables, 3 code_series rows, indexes and every trigger (including the ones described in comments: credit note set, late-child, insert-only pairs). No ALTER, rebuild or backfill. The file is not referenced by Rust until TASK-10, so it cannot affect sibling builds.

**Test to write first** (TDD):
```
Scratchpad sqlite3 script over 0001-0005 plus v4-rows.sql: 21 new tables empty, legacy rows byte-identical; a second fin_job_billing row for a job fails; issued->draft, update of total_minor on an issued row, line insert under an issued invoice, delete of an issued billing reservation and update of a fin_settlement_leg each abort with "posted record".
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Every §5.2 trigger is fired at least once by the script; script kept for TASK-10 to port

---

### TASK-06 — Domain: ledgers, settlement differences, credit split, balances, valuation

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-04
**Spec refs**: FR-07, FR-24..26, FR-31..35, FR-37, FR-38, NFR-02
**Files in scope**: `crates/domain/src/finance/{ledger,settlement,credit,balance,valuation}.rs`, `finance/mod.rs`, `crates/domain/src/lib.rs`
**Agent**: rust-engineer
**Tech context**: Pure exact-decimal Rust

**Description**:
ALG-5 (append, retarget), ALG-6, ALG-7 split and base values, ALG-8, ALG-9 and the pure part of ALG-10.

**Test to write first** (TDD):
```
B=0.92 on USD 1.00, append .33/.33/.34 -> .30/.31/.31; deactivate middle -> deltas -0.31 and +0.01, remaining base 0.30; FX T01 +30, T02 -20, T13 +30 with implied "1.25", T14 +15/-5; T12 r=300 f=100 Bc=368 residual 0; USD 1.00@0.92, 0.07 paid, credit 0.94 -> r .93, f .01, Bc .86, residual -0.01; T16 +60/-6; T17 +36; missing rate -> Unavailable(NoValuationRate); net-only -> Unavailable(NetOnlyMovement); over-allocation -> OVER_ALLOCATED_DOCUMENT/_CASH; not overdue on due_on, overdue next day.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] In-crate property tests for the ledger invariant and residual bound <= 2 minor units

---

### TASK-07 — Contract types: finance DTOs, traits, ids, errors, registry

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-06, TASK-03
**Spec refs**: FR-46, FR-47, FR-49, NFR-06
**Files in scope**: `crates/backend-api/src/{finance.rs,values.rs,error.rs,plan.rs,query.rs,registry.rs,lib.rs}`, `crates/backend-api/tests/{finance,registry,errors,values}.rs`; `apps/gui/src/messages.rs`; `locales/` (new `rule.*`/`field.*` entries, it+en+pot); `apps/cli/src/commands/mod.rs` (test only); `crates/backend-local/tests/{mode_matrix.rs,support/samples.rs}`
**Agent**: rust-engineer
**Tech context**: Typed Rust contract (serde, deny_unknown_fields)

**Description**:
Spec §5.1.1-5.1.6: all DTOs, `FinanceBackend` and `FinanceSettingsAdmin` traits (not yet part of `BusinessBackend`), identifiers, `Availability`, `FinancialPreview`/`ProvisionalNumber` types, RuleViolation/FieldReason/FieldId additions, every registry row. Keep the workspace compiling: rule message keys in the GUI catalogs; an explicit `M4_PENDING` operation list in the CLI coverage test and mode_matrix (removed by TASK-19/20/23).

**Test to write first** (TDD):
```
`IssueInvoice` with an unknown field fails to deserialize; `Availability::Unavailable` serializes as {"state":"unavailable",...}, never 0; registry: `invoice.issue` is Financial, CLI Confirm, MCP Hidden, keyed; no Financial op has MCP exposure; CREDIT_VOID_ORDER is exit 5; GUI catalogue test finds it+en text for every new rule.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test --locked` passes for the workspace
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-08 — Contract wiring: composition stubs, Plan fields, JobBilling, scripted mock

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-07
**Spec refs**: FR-09, FR-46, FR-47
**Files in scope**: `crates/backend-api/src/{lib.rs,plan.rs,work.rs,mock.rs}` and tests; `crates/backend-local/src/business/{mod.rs,finance.rs,finance_settings.rs}`; `crates/application/src/{runner,crm,work,catalog,pricing,projects}.rs` (PlanBody/JobView literals and token input only); `apps/gui/src/` (match arms and test literals); `locales/` (new consequence keys); test literals in `crates/*/tests`
**Agent**: rust-engineer
**Tech context**: Cross-crate compile wiring; no business behaviour

**Description**:
`Plan`/`PlanBody` gain `financial` (in token) and `provisional` (not in token); new `RecordKind`/`ConsequenceCode`; `billing: JobBilling` on JobRow/JobView (Unbilled); `CONTRACT_VERSION = 2`; `BusinessBackend` adds FinanceBackend, implemented by LocalBackend, GuiBackend (stubs: admit caller, then Unsupported) and MockBackend. The mock finance side is generic and scripted (queued result per method plus call log, FinanceSettingsAdmin too) so CLI and GUI tasks never need to edit it.

**Test to write first** (TDD):
```
Token differs when `financial` changes and is equal when only `provisional` changes; a mock with a queued InvoiceDetail returns it once and logs `issue_invoice`; a Disabled CLI caller calling `list_invoices` on LocalBackend gets ACCESS_DENIED before any read; CONTRACT_VERSION = 2.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test --locked` passes for the workspace
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-09 — Application ports, persistence stubs and LocalCalendar

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-08
**Spec refs**: FR-07, FR-14, FR-50
**Files in scope**: `crates/application/src/{lib.rs,ports.rs,runner.rs}`, `crates/application/src/finance/*` (new: `mod.rs`, `ports.rs`, empty service modules); `crates/application/tests/support/unused_ports.rs`; `crates/persistence/src/repo/finance/*` (new stubs), `src/{repo/mod.rs,store.rs,calendar.rs,export.rs,lib.rs}`; `crates/backend-local/src/business/mod.rs`
**Agent**: rust-engineer
**Tech context**: Rust ports; one trait impl per port written whole, delegating to per-file functions

**Description**:
All ports of §5.1.7 (no default bodies), stored types, `CodeSeries::{CreditNote,Refund,Batch}`, the CSV rendering port implemented in `wl-persistence` with the existing `csv` dependency (`src/{export.rs,lib.rs}`, AD-17), `BusinessStore::Tx` bound, `Ctx.today` through `LocalCalendar` (real impl with `SELECT date(?1,'unixepoch','localtime')`). Every SqliteBusinessTx port impl is complete and delegates to `todo!()` functions in the file that will own them, so later tasks fill bodies only.

**Test to write first** (TDD):
```
`local_date(2027-01-10T23:30:00Z)` with TZ=Europe/Rome -> 2027-01-11, with TZ=UTC -> 2027-01-10; `CodeSeries::CreditNote.name()` = "credit_note"; existing demo/version-aware tests pass with the extended unused_ports.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test --locked` passes; no M3 path reaches a `todo!()`

---

### TASK-10 — Register schema 5 across migrations, dictionary, records, counts, reconciliation

**Wave**: 7
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-05, TASK-09
**Spec refs**: FR-08, FR-50, NFR-05
**Files in scope**: `crates/persistence/src/{migrations.rs,migration_tests.rs,records.rs,schema4_tests.rs,dictionary/}`, `crates/persistence/tests/finance_schema.rs`, `crates/domain/src/{summary.rs,value_tests.rs}`, `crates/application/src/reconcile.rs`, `crates/backend-local/src/{diagnostics.rs,diagnostics_tests.rs}`, `crates/backend-local/tests/{v4_compat.rs,v3_compat.rs,recovery.rs,mc01.rs}`, `apps/diagnostics/src/main.rs` (literals), `crates/fixtures/src/manifest.rs` and `tests/fixtures/expected-manifests.json` (schema version only), `tests/fixtures/schema/v5-recovery-queries.sql`
**Agent**: dba
**Tech context**: Migration chain, schema fingerprint, data dictionary (it/en), restore reconciliation

**Description**:
Spec §5.2 "Registration": SUPPORTED_SCHEMA 5, pinned fingerprint, archive fingerprints 3/4/5, `since` parameter, 21 serde-default counts, TOTALS, CODED/NOT_CODED, reconcile tables, diagnostics row sum. Also write the schema-5 count and sum queries that the recovery guides (TASK-47/48) will copy verbatim.

**Test to write first** (TDD):
```
Fresh, v3 and v4 stores reach 5 with the pinned fingerprint and one schema.migrate audit row; restoring v3-plain.zip and v4-plain.zip reconciles and legacy rows are byte-identical; a manifest without the new counts decodes as zeros; `tables()` equals RecordCounts fields minus audit_event; every §5.2 trigger fires and maps to STORAGE_UNAVAILABLE without row values; an injected failure mid-0005 leaves version 4; v5-recovery-queries.sql on a test database returns the manifest counts and sums.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] A completeness test fails if a new table or column is unregistered
- [ ] Workspace tests pass

---

### TASK-11 — Fixture row types and bulk loaders for finance tables

**Wave**: 8
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-10
**Spec refs**: FR-50, NFR-05
**Files in scope**: `crates/domain/src/{fixtures,fixture_tests}.rs`, `crates/persistence/src/bulk_load.rs`, `crates/fixtures/src/**` (compile fixes only)
**Agent**: rust-engineer
**Tech context**: Bulk-load path used by the synthetic generator

**Description**:
Row types for the M4 fin_* tables, their loaders and `MUST_BE_EMPTY` entries. Legacy finance rows stay loadable until TASK-13 stops producing them.

**Test to write first** (TDD):
```
Loading one synthetic issued invoice (draft inserted, lines, then issued, so triggers hold), one payment and one settlement with two legs gives counts 1/1/1/2; `MUST_BE_EMPTY` covers all 21 tables; loading into a non-empty fin_invoice is refused.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wl-domain -p wl-persistence -p wl-fixtures --locked` passes

---

### TASK-12 — Repositories: documents, numbering and rates

**Wave**: 9
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-11
**Spec refs**: FR-02..06, FR-10, FR-12..15, FR-31..33, FR-36
**Files in scope**: `crates/persistence/src/repo/finance/{invoices,credits,numbering,rates}.rs`, `crates/persistence/tests/finance_documents.rs`
**Agent**: dba
**Tech context**: rusqlite repositories; keyset lists; no SQL SUM

**Description**:
InvoiceTx, CreditTx, NumberingTx, RateTx bodies: guarded status transitions with changed-row check, `take_number` as insert-or-increment RETURNING.

**Test to write first** (TDD):
```
`take_number` twice -> 1 then 2, rolled back write -> next is still 1; `mark_issued` on a non-draft changes 0 rows and errors; second job_billing insert -> JOB_ALREADY_BILLED mapping; `latest_rate(USD,EUR,D)` returns the D rate, ignores D+1 and superseded rows; keyset list of 501 rows pages 500 + 1; unknown status code is returned raw.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wl-persistence --test finance_documents --locked` passes

---

### TASK-13 — Fixture generator version 3

**Wave**: 9
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-11
**Spec refs**: FR-03, FR-50, NFR-01
**Files in scope**: `crates/fixtures/src/**`, `tests/fixtures/expected-manifests.json`, `tests/fixtures/README.md`, `crates/backend-local/tests/{mc01,recovery}.rs` (literals only)
**Agent**: rust-engineer
**Tech context**: Deterministic synthetic data generator (depends on wl-domain only)

**Description**:
Spec §5.2 "Fixtures (WS-7)" and AD-15: draw invoice jobs without replacement, numbers, drafts, void-and-rebill, cross-currency and partial allocations, credits, refunds, fees, one net-only receipt, all via `wl_domain::finance`; no legacy finance rows.

**Test to write first** (TDD):
```
Same seed twice -> identical manifest; no job id appears in two active job_billing rows; no cancelled or open job is billed; at least one void+rebill, one credit+refund, one net-only receipt; legal numbers per sequence are consecutive.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wl-fixtures --locked` passes; manifests regenerated in the same change

---

### TASK-14 — Repositories: cash, ledger, reports, batch and legacy

**Wave**: 10
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-12
**Spec refs**: FR-20..30, FR-42..44, FR-50
**Files in scope**: `crates/persistence/src/repo/finance/{cash,ledger,reports,batch,legacy}.rs`, `crates/persistence/tests/finance_cash.rs`
**Agent**: dba
**Tech context**: rusqlite repositories; rows only, sums computed in Rust

**Description**:
CashTx, LedgerTx, FinanceReportTx, BatchTx, LegacyFinanceTx bodies.

**Test to write first** (TDD):
```
`next_seq` on one ledger -> 1, 2; duplicate (ledger,seq) rejected; `ledger()` returns legs in seq order with reversal and adjustments; `legacy_billing(job)` on the v4 rows returns both invoices, `duplicate_billed_jobs` returns that job once; `pending_items` excludes applied items; no legacy row changes (dump compare).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No `todo!()` left under repo/finance; `cargo test -p wl-persistence --locked` passes

---

### TASK-15 — Runner: confirmation rules, affected audit, batched execution, job guards

**Wave**: 11
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-14
**Spec refs**: FR-09, FR-42, FR-47..49
**Files in scope**: `crates/application/src/{runner,audit,work}.rs`, `crates/application/tests/{runner.rs,support/}`
**Agent**: rust-engineer
**Tech context**: Use-case runner; transactional audit and idempotency

**Description**:
Spec §5.1.7: refuse `Execution::Owner` for Financial ops and batch.invoice_commit; `Audited::also_affected`; `batched` runner with per-item transaction and resume; `JOB_BILLED` guards in update/reopen/cancel/reassign job (AD-03).

**Test to write first** (TDD):
```
Owner on invoice.issue -> INVALID_REQUEST(CONFIRMATION); 2 affected records -> 3 audit rows; batch of 3 with item 2 refused -> applied/failed/applied; storage error at item 2 leaves 2 and 3 pending, retry same key runs only them without token check; cancel_job dry run on a billed job -> JOB_BILLED; editing notes succeeds.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No amounts, names or reasons in audit rows
- [ ] `cargo test -p wl-application --locked` passes

---

### TASK-16 — Services: eligibility, invoices, credit notes, numbering

**Wave**: 12
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-15
**Spec refs**: FR-01..15, FR-16..19, FR-31..33, FR-39, FR-46, FR-51
**Files in scope**: `crates/application/src/finance/{eligibility,invoices,credits,numbering,views}.rs`, `crates/application/tests/finance_documents.rs`, `crates/application/tests/support/finance_fake.rs`
**Agent**: rust-engineer
**Tech context**: Use cases over narrow ports; arithmetic only from wl_domain::finance

**Description**:
Drafts, calculate, issue (rate snapshot, numbering inside the transaction, provisional number), void, correct, credit draft/issue/void, ALG-11/ALG-12, numbering settings and base-currency lock. Build the in-memory recording fake for all finance ports.

**Test to write first** (TDD):
```
Jobs open/billed/cancelled are listed with NotCompleted/AlreadyBilled/Cancelled; USD issue without rate -> RATE_REQUIRED and no write call; issue with client terms 60 on 2027-01-10 -> due 2027-03-11; plan twice -> same provisional number, no counter write; void with allocation -> VOID_BLOCKED; archived global sequence -> NUMBERING_NOT_CONFIGURED; FIN-FX-T12 credit preview r=300, f=100, base 368.00.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Each §5.1.2 document/numbering code has one raising test
- [ ] Test names carry parent ids (`fr_fin_NN_...`)

---

### TASK-17 — Services: cash, settlement and rates

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-16
**Spec refs**: FR-20..30, FR-34..36, FR-46, FR-47
**Files in scope**: `crates/application/src/finance/{cash,settlement,rates}.rs`, `crates/application/tests/{finance_settlement.rs,support/finance_fake.rs}`
**Agent**: rust-engineer
**Tech context**: Settlement engine over LedgerTx

**Description**:
Record payment/refund with fee, allocate, adjust, reverse (conguaglio), cash reversal, simulate (same code as plan), rate add/supersede.

**Test to write first** (TDD):
```
FIN-FX-T01 allocation -> FX +30.00; T08 reversal -> adjustments -0.31 and +0.01; 100.01 against 100.00 -> OVER_ALLOCATED_DOCUMENT; one amount cross-currency -> AMOUNTS_REQUIRED; net-only 945 against 950 -> 950 refused OVER_ALLOCATED_CASH, 945 leaves 5.00 and no fee; reversal under refundable credit -> CREDIT_DEPENDS_ON_PAYMENT; simulate result equals the later posted view.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Each settlement/cash code has one raising test; refused calls write nothing

---

### TASK-18 — Services: accounts, summaries, export, batch and legacy views

**Wave**: 14
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-17
**Spec refs**: FR-37, FR-38, FR-40..45, FR-50
**Files in scope**: `crates/application/src/finance/{accounts,reports,export,batch,legacy}.rs`, `crates/application/tests/{finance_reports.rs,support/finance_fake.rs}`
**Agent**: rust-engineer
**Tech context**: Read models (ALG-9, ALG-10, ALG-13), CSV/JSON rendering

**Description**:
Client account and activity, summary, realized and potential FX, export with formula neutralisation (CSV writing through the port delivered by TASK-09), invoice and payment batch preview/commit, legacy read views and flags.

**Test to write first** (TDD):
```
FIN-FX-T20 rows -> turnover 0, receipts 950, refunds 900, payment FX +30, refund FX +20, net +50; Jan gain/Feb reversal -> +30 and -30 in their months; cell "=SUM(A1)" exported as "'=SUM(A1)", numeric "-5.00" unprefixed; batch item without amount -> Excluded(AmountRequired); 501 jobs -> BATCH_TOO_LARGE; legacy paid reads Settled with flag, no write.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Unavailable never rendered as 0; `cargo test -p wl-application --locked` passes

---

### TASK-19 — Backend composition: FinanceBackend and settings over the local profile

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-13, TASK-18
**Spec refs**: FR-05, FR-41, FR-46, FR-49, NFR-06
**Files in scope**: `crates/backend-local/src/business/{finance.rs,finance_settings.rs,mod.rs}`, `crates/backend-local/Cargo.toml` (`proptest` dev-dependency) and `Cargo.lock`, `crates/backend-local/tests/{support/samples.rs,mode_matrix.rs,conformance.rs,access_m4.rs}`
**Agent**: rust-engineer
**Tech context**: Composition and authorization gate

**Description**:
Replace every stub with runner calls (delegation for GuiBackend); GUI-only `set_base_currency`, numbering settings and `save_export` (atomic, outside profile). Remove the finance entries of `M4_PENDING` in mode_matrix.

**Test to write first** (TDD):
```
For every new op x CLI/MCP x Disabled/Read-only/Read-write the result equals the registry and denial precedes reads; dry-run of invoice.issue in Read-only denied while settlement.simulate succeeds; create draft then issue then payment.record through LocalBackend gives a settled invoice; save_export into the profile folder is refused with no file.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No SQL or arithmetic in backend-local
- [ ] `cargo test -p wl-backend-local --locked` passes

---

### TASK-20 — CLI: invoices, credit notes and rates/numbering commands

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-19
**Spec refs**: FR-04, FR-05, FR-10, FR-49
**Files in scope**: `apps/cli/src/{args.rs,commands/mod.rs}`, `apps/cli/src/commands/{invoices,credit_notes,rates}.rs`
**Agent**: rust-engineer
**Tech context**: clap subcommands; parsing and printing only

**Description**:
Spec §5.1.8 rows for invoices, credit-notes, rates and `numbering list`; `--input` JSON into DTOs; `--dry-run`/`--confirm`.

**Test to write first** (TDD):
```
Against the scripted mock: `invoices issue ID --issue-on 2027-01-10 --dry-run` calls issue_invoice with DryRun; without --dry-run/--confirm -> exit 9; `--input` with an unknown field -> exit 2 without echoing file content or path.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Those operations leave `M4_PENDING`; `cargo test -p wordlegger-cli --locked` (actual package name) passes

---

### TASK-21 — GUI shell: routes, navigation, feature stubs, amount widget

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-19
**Spec refs**: FR-51..55, NFR-07, NFR-08
**Files in scope**: `apps/gui/src/{shell/,features/mod.rs,worker.rs,messages.rs,i18n/,widgets/}`, stub `apps/gui/src/features/{invoices,credit_notes,payments,refunds,batch,accounts,rates}/`, `locales/` stub fragments
**Agent**: rust-engineer
**Tech context**: Rust libcosmic GUI

**Description**:
Register routes, navigation entries, fragments and `widgets/amount.rs` (the single Amount/Availability formatter).

**Test to write first** (TDD):
```
it "1.234,56", en "1,234.56", scale 0 and 3, negative sign; Unavailable renders "Non disponibile"/"Not available", never 0; gain and loss carry sign and word; every new route is keyboard reachable; i18n fragment parity test passes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-22 — Acceptance: FIN-T01 to T09A

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-19, TASK-02
**Spec refs**: FR-16..18, FR-10, FR-21, FR-30, FR-34, NFR-02
**Files in scope**: `crates/backend-local/tests/m4_fin_t.rs`
**Agent**: test-writer-fixer
**Tech context**: Acceptance through application operations

**Description**:
Every FIN-T id (incl. T04B, T05B, T09A) against `fin_t.json`; no expected value computed by wl_domain::finance.

**Test to write first** (TDD):
```
T03 issue -> total 1086.00; T05 catalogue change -> invoice still 920.00; T06 payment 1200 -> A 1000, B 200; T08 997 + write-off 3 -> settled, receipts 997; T09A void -> number kept, jobs eligible, turnover 0.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Each test name carries FIN-Txx and fr_fin_NN
- [ ] `cargo test -p wl-backend-local --test m4_fin_t --locked` passes

---

### TASK-23 — CLI: payments, refunds, settlements, finance and batch commands

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-20
**Spec refs**: FR-20..30, FR-40..46, FR-49
**Files in scope**: `apps/cli/src/{args.rs,commands/mod.rs}`, `apps/cli/src/commands/{payments,refunds,settlements,finance,batch}.rs`
**Agent**: rust-engineer
**Tech context**: clap subcommands; parsing and printing only

**Description**:
Remaining §5.1.8 rows including `adjustments record`, `finance export` to stdout, batch outcomes as one JSON object.

**Test to write first** (TDD):
```
`payments record --input p.json --confirm T --idempotency-key K` calls record_payment with Confirm(T); `finance exposure --as-of D --rate USD=0.98` sends one override; batch commit prints one object with per-item status; empty list prints [].
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `M4_PENDING` in the CLI test is empty and removed

---

### TASK-24 — GUI invoices: list and detail

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-21
**Spec refs**: FR-07, FR-51, NFR-07
**Files in scope**: `apps/gui/src/features/invoices/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/invoices.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V18, V20

**Description**:
Grid with text status labels, overdue/legacy flags, detail with totals, balance and settlements; backend values only.

**Test to write first** (TDD):
```
Headless with scripted mock: empty -> C47 no data; filter with no match keeps filter; load error distinct from empty; Read-only offers no write action; detail shows 920.00 base exactly as received; legacy row is read-only.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-25 — Acceptance: FIN-FX-T01-T05 and T07-T20

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-19, TASK-02
**Spec refs**: FR-23..26, FR-28, FR-31, FR-35..38, FR-44, NFR-02
**Files in scope**: `crates/backend-local/tests/m4_fin_fx_t.rs`
**Agent**: test-writer-fixer
**Tech context**: Acceptance through application operations

**Description**:
All FX ids in M4 scope (T06 is M6) against `fin_fx_t.json`; T12 includes a refund over two credit notes of different currencies.

**Test to write first** (TDD):
```
T01 +30.00; T08 third share .32, remaining base .30; T13 GBP 800 -> implied 1.25, +30; T18 one currency unavailable, complete=false; T20 net +50, nothing open.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Test names carry FIN-FX-Txx and fr_fin_NN
- [ ] `--test m4_fin_fx_t` passes

---

### TASK-26 — CLI process contract and MC-01 through CLI

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-23, TASK-02
**Spec refs**: FR-46, FR-47, FR-49
**Files in scope**: `apps/cli/tests/finance*.rs`
**Agent**: test-writer-fixer
**Tech context**: Real processes over a synthetic profile

**Description**:
Exit codes, JSON shapes, confirmation and stale-plan behaviour, MC-01 repeated through CLI commands against `mc01.json`.

**Test to write first** (TDD):
```
dry-run then confirm issue -> exit 0 and number "2027-0001"; second allocation between them -> exit 6 and nothing written; Disabled mode -> exit 3, no file; Read-only simulate equals later posting.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Every value equals mc01.json

---

### TASK-27 — GUI invoices: draft, review, void and correction

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-24
**Spec refs**: FR-02..06, FR-10, FR-11, FR-47, FR-51
**Files in scope**: `apps/gui/src/features/invoices/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/invoices.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V19, V63, V90, C53, C62

**Description**:
Job picker, line and component editor, review from DryRun plan then Confirm(token), void with required reason, correction from detail.

**Test to write first** (TDD):
```
Commit disabled until a plan is shown; request log is DryRun then Confirm, never Owner; PLAN_STALE -> C53 with entered values kept; retry reuses the same idempotency key; missing rate shows C30 on the rate field; NEGATIVE_NET names the component.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-28 — Acceptance: MC-01 end to end and MC-03

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-22, TASK-25
**Spec refs**: FR-07, FR-11, FR-36, FR-43, FR-44, FR-48
**Files in scope**: `crates/backend-local/tests/{m4_mc01,m4_mc03}.rs`
**Agent**: test-writer-fixer
**Tech context**: Acceptance through application operations

**Description**:
Quote -> jobs -> invoices -> partials -> credit -> refund -> reversal -> void -> correction; then catalogue changes. Audit trail inspected.

**Test to write first** (TDD):
```
Every balance/base/FX/summary/number equals mc01.json; dump of posted fin_* tables is byte-identical before and after add+supersede rate; realized FX rows equal; only valuation differs; audit holds each record id and no amount, name or reason.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `--test m4_mc01 --test m4_mc03` pass

---

### TASK-29 — GUI payments: list, record and detail

**Wave**: 19
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-27
**Spec refs**: FR-20, FR-27, FR-29, FR-52
**Files in scope**: `apps/gui/src/features/payments/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/payments.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V23, V24, V64, V140

**Description**:
List, record form with review, read-only detail, movement reversal (hosted per OQ-25 on V111 pattern).

**Test to write first** (TDD):
```
Net-only receipt renders gross/FX "Not available"; MAINTENANCE_BUSY then retry -> C30, values kept, one commit with the same key; reversal requires a reason; detail has no edit action.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-30 — MC-02 property suites

**Wave**: 19
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-19
**Spec refs**: FR-12..14, FR-25, FR-32, NFR-02, NFR-03
**Files in scope**: `crates/backend-local/tests/m4_properties.rs`
**Agent**: test-writer-fixer
**Tech context**: proptest, at least 10000 cases per property

**Description**:
Rounding, cumulative residuals, allocation, credit-sequence conservation, numbering determinism and uniqueness.

**Test to write first** (TDD):
```
Random append/retarget sequences keep sum(effective) = R(B*S/N); partials plus residual = B; credit residual <= 2 minor units; credits never exceed invoice; FIN-T/ T09 vectors +1.005 -> +1.01, -1.005 -> -1.01; case counter asserts >= 10000.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `--test m4_properties` passes

---

### TASK-31 — GUI payments: cross-currency, allocation and bank fee

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-29
**Spec refs**: FR-21..23, FR-26, FR-28, FR-52
**Files in scope**: `apps/gui/src/features/payments/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/payments.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V110, V111, V113, C61, C82, C84, C77

**Description**:
Dual-amount entry, allocation editor, allocation reversal, fee breakdown.

**Test to write first** (TDD):
```
FIN-FX-T13 entry sends both 1000 and 800, review shows implied 1.25 and +30 gain with word; one amount only -> commit unavailable; T15 shows gross 950, fee 5, net 945 as received; reversal review shows before/after.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-32 — Invariants and two-process concurrency

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-28, TASK-19
**Spec refs**: FR-03, FR-14, FR-22, FR-47, NFR-03
**Files in scope**: `crates/backend-local/tests/{m4_invariants,concurrency_m4}.rs`
**Agent**: test-writer-fixer
**Tech context**: Real SQLite, two processes, >= 100 iterations

**Description**:
EC-05..EC-10 and random operation sequences.

**Test to write first** (TDD):
```
Same job on two drafts -> one JOB_ALREADY_BILLED; 100 parallel issues -> 100 consecutive numbers; last 100.00 allocated twice -> one PLAN_STALE or OVER_ALLOCATED; revocation during a batch waits then denies the resume; no negative balance; reads write nothing.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] 0 duplicate or skipped numbers, over-allocations, double billings

---

### TASK-33 — GUI credit notes: list, draft, review, detail and void

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-31
**Spec refs**: FR-31..33, FR-53
**Files in scope**: `apps/gui/src/features/credit_notes/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/credit_notes.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V21, V22, V65, V142, C51+C12

**Description**:
Canon text over stale V21 mockup.

**Test to write first** (TDD):
```
T12: review shows reduction 300 and refundable 100 as separate C32 values; CREDIT_VOID_ORDER names the later note; CREDIT_EXCEEDS_REFUNDABLE shows outstanding and refundable_capacity from the invoice view.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-34 — Atomicity, process kill and storage failures

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-19
**Spec refs**: FR-14, FR-42, FR-48, NFR-04
**Files in scope**: `crates/backend-local/tests/m4_atomicity.rs`, `crates/backend-local/tests/support/failing_store.rs`
**Agent**: test-writer-fixer
**Tech context**: Test-only FailingStore wrapper (OQ-51); CLI child process for kills; no production failpoint

**Description**:
Fail at every write step of issue, void, credit issue/void, payment with fee, allocation, reversal, adjustment, batch item.

**Test to write first** (TDD):
```
For each N the row dump and counters are unchanged and the next issue gets the same number; kill before commit leaves no audit row; SQLITE_BUSY -> MAINTENANCE_BUSY, disk full -> DISK_FULL, retry same key -> one effect; killed batch resumes without duplicates.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] 0 partial records

---

### TASK-35 — GUI refunds: list, record, review, detail and credit allocation

**Wave**: 22
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-33
**Spec refs**: FR-34, FR-35, FR-53
**Files in scope**: `apps/gui/src/features/refunds/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/refunds.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V25, V26, V66, V112, V141

**Description**:
Refund entry, many-to-many credit allocation, reversal.

**Test to write first** (TDD):
```
T12 refunds show +0.80 and -1.80 with sign and word; amount above remaining credit -> C30 beside allocation and commit unavailable; stale plan -> C53.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-36 — Surface, security, compatibility and round trip

**Wave**: 22
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-19, TASK-13
**Spec refs**: FR-45, FR-48..50, NFR-05, NFR-06
**Files in scope**: `crates/backend-local/tests/{access_m4,conformance,v4_compat,v3_compat,m4_roundtrip}.rs`, `apps/mcp/tests/stdio_protocol.rs`
**Agent**: test-writer-fixer
**Tech context**: Contract and security tests

**Description**:
Error/log safety with sentinels, MCP refusal, legacy flags and read-only refusals, schema-5 backup/restore/export round trip with the v3 generator profile.

**Test to write first** (TDD):
```
MCP lists no finance tool and a definitive call is denied with the store unchanged; sentinel client name/amount/reason absent from stderr, logs, audit; v4 restore shows DuplicateBilling, BilledWhileCancelled, LegacyPaidStatus and void on legacy -> LEGACY_READ_ONLY; round trip 0 count and total differences; tampered fin total -> RECONCILIATION_MISMATCH.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Named test files pass

---

### TASK-37 — GUI batch invoicing and batch payments

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-35
**Spec refs**: FR-40..42, FR-54
**Files in scope**: `apps/gui/src/features/batch/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/batch.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V79, V80, C54, C60

**Description**:
Wizard with preview, explicit commit, per-item report that can be reopened.

**Test to write first** (TDD):
```
Preview lists included and excluded ids with reasons; only-excluded -> commit unavailable; stale preview -> C53; failed item shows text status; retry reuses the key.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-38 — NFR-01 finance performance

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-13, TASK-19
**Spec refs**: NFR-01
**Files in scope**: `crates/backend-local/tests/nfr01_m4.rs`
**Agent**: test-writer-fixer
**Tech context**: Release-mode ignored test on the 100k-job fixture

**Description**:
Measure list, detail, account, 500-item batch preview, summary, valuation.

**Test to write first** (TDD):
```
Thresholds: list p95 <= 500 ms, detail <= 150 ms, account <= 1 s, batch preview <= 2 s, summary/valuation <= 5 s, no page > 500; print dataset, hardware, git SHA.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Run with `--release -- --ignored --nocapture`; a miss is reported as a defect, thresholds are not relaxed; re-run on an idle tree if a sibling build skewed it

---

### TASK-39 — GUI client account, summaries, realized and potential FX

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-37
**Spec refs**: FR-37, FR-38, FR-43..45, FR-55
**Files in scope**: `apps/gui/src/features/accounts/**`, `apps/gui/src/{worker,messages}.rs`, `locales/**/accounts.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V53, V89, V114, V115, V116, C44, C83

**Description**:
Figures separate, coverage labels, CSV/JSON export through `save_export`.

**Test to write first** (TDD):
```
Empty period -> zero figures complete; missing rate -> V116 with currency, date, exposure and incomplete mark; no open position -> C47 not V116; export calls save_export with the chosen absolute path.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-40 — GUI exchange rates, numbering and base currency settings

**Wave**: 25
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-39
**Spec refs**: FR-12, FR-13, FR-36, FR-39, FR-55
**Files in scope**: `apps/gui/src/features/rates/**`, `apps/gui/src/features/settings/{numbering,base_currency}.rs` and their `mod` lines, `apps/gui/src/{worker,messages}.rs`, `locales/**/{rates,settings}.po*`
**Agent**: ui-designer
**Tech context**: Rust libcosmic; canon V95, V96, V32, C55

**Description**:
Rate list/add/supersede; numbering sequences; locked base currency.

**Test to write first** (TDD):
```
Zero rate refused with C30; SEQUENCE_OVERLAP and NEXT_VALUE_USED shown at the field; default sequences listed as not yet created; locked base currency read-only with reason.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-41 — Italian/English review of all M4 strings

**Wave**: 26
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-40
**Spec refs**: NFR-08
**Files in scope**: `locales/**` (text only; msgctxt and placeholders unchanged)
**Agent**: en-it-software-translator
**Tech context**: gettext catalogues; accounting terminology

**Description**:
Terminology consistency (fattura, nota di credito, rimborso, storno, differenza cambio), equivalence, plurals.

**Test to write first** (TDD):
```
`msgfmt --check` passes on every .po/.pot; a script shows equal msgctxt sets and placeholder sets in it and en; no empty or msgid-copied Italian msgstr.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordlegger --locked` catalogue tests pass
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-42 — Update docs/ARCHITECTURE.md

**Wave**: 26
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-36, TASK-38
**Spec refs**: FR-50, NFR-03
**Files in scope**: `docs/ARCHITECTURE.md`
**Agent**: rust-engineer
**Tech context**: Architecture documentation

**Description**:
Record AD-01..AD-17 as built: fin_* tables, legacy read-only, ledger/conguaglio, numbering, typed plans, batch, module boundaries, schema 5.

**Test to write first** (TDD):
```
Grep check: the document names migration 0005, `wl_domain::finance`, `FinanceBackend`, `fin_settlement`, CONTRACT_VERSION 2; every path it mentions exists.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No claim of unrun verification

---

### TASK-43 — GUI acceptance, accessibility and localization

**Wave**: 27
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-41
**Spec refs**: FR-51..55, NFR-07, NFR-08
**Files in scope**: `apps/gui/src/acceptance_tests.rs`, `apps/gui/src/features/*/` test modules
**Agent**: test-writer-fixer
**Tech context**: Headless libcosmic flows

**Description**:
Spec §7.3 rows FR-51..55 and EC-45 states for every M4 view in it and en.

**Test to write first** (TDD):
```
Keyboard-only draft -> issue -> pay -> credit -> refund completes against the scripted mock; identical amounts in it and en after locale formatting; no Owner execution in any request log. Contrast, clipping at 900x640/200% are manual: record as done or not run.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordlegger --locked` passes
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-44 — Defect remediation from acceptance waves

**Wave**: 28
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-43, TASK-26, TASK-30, TASK-32, TASK-34, TASK-36, TASK-38
**Spec refs**: all FR/NFR with a failing test
**Files in scope**: production files named by the recorded defects (each listed in section 6 before editing)
**Agent**: rust-engineer
**Tech context**: Serial fix slot; no sibling tasks

**Description**:
Fix defects reported by TASK-22..43 that were not handled by an inserted fix task. Tests are never weakened. If none, mark done with "no defects".

**Test to write first** (TDD):
```
For each defect the already-failing acceptance test (e.g. expected 30.00, got other) is the red test; it goes green with no other test changed.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test --workspace --locked` passes

---

### TASK-45 — Traceability matrix for M4

**Wave**: 29
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-42, TASK-44
**Spec refs**: FR-FIN-01..16, FR-DOM-04, FR-DATA-08, NFR-01..08
**Files in scope**: `docs/traceability/{requirement-test-matrix,canon-coverage-matrix,README}.md`
**Agent**: test-writer-fixer
**Tech context**: Requirement-to-test evidence

**Description**:
Replace planned rows with cited test names, commands, results, commit and environment; leave unrun items PARTIAL with the blocker.

**Test to write first** (TDD):
```
`python3 tests/check_traceability.py` exits 0; no M4 row (FR-FIN-*, FIN-T*, FIN-FX-T except T06) remains PLANNED without a stated blocker; every cited rust: name is found by grep.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Only executed commands are recorded

---

### TASK-46 — Final gate

**Wave**: 30
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: no
**Depends on**: TASK-45
**Spec refs**: NFR-02, NFR-03
**Files in scope**: no source changes; test-only fixes need a section 6 entry
**Agent**: test-writer-fixer
**Tech context**: Full project verification

**Description**:
Run the real gate and report exact commands, results and blockers.

**Test to write first** (TDD):
```
All exit 0: `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --locked --no-fail-fast` (WL_ALLOW_MISSING_AGE=1 only if age is absent, reported); `cargo test -p wl-backend-local --locked --test mc01 -- --ignored`; `cargo build --workspace --release --locked`; `python3 tests/check_traceability.py`; `python3 tests/check_architecture.py`; `python3 -m unittest tests/test_check_traceability.py tests/test_check_architecture.py`; `python3 tests/test_package_sources.py`; `msgfmt --check` on all catalogues.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Windows, Flatpak, CI and screen-reader checks reported as not run unless actually run

---

### TASK-47 — Update docs/recovery/recovery.en.md §4-check-the-database (and GUI copy)

**Wave**: 31
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-46
**Spec refs**: spec §6.3
**Files in scope**: `docs/recovery/recovery.en.md`, `apps/gui/recovery/recovery.en.md`
**Agent**: en-it-software-translator
**Tech context**: User-facing recovery guide; shell and SQL commands copied verbatim

**Description**:
Both "4. Check the database" sections (Windows and Linux) gain a third command set, for schema-5 archives only, counting the 21 fin_* tables and summing their *_minor columns (skipping empty values) for comparison with manifest.json; the schema list at the top of the step adds 5. Copy the SQL from `tests/fixtures/schema/v5-recovery-queries.sql` unchanged, so both languages carry identical command blocks. Advisory task.

**Acceptance criteria**:
- [ ] The files at `docs/recovery/recovery.en.md` and its GUI copy reflect the change and are identical to each other; verify by reading them (after both tasks, `cargo test -p wordlegger --locked recovery` passes).

---

### TASK-48 — Update docs/recovery/recovery.it.md §4-controllare-il-database (and GUI copy)

**Wave**: 31
**Status**: archived
**Archived-date**: 2026-12-14
**Parallel**: yes
**Depends on**: TASK-46
**Spec refs**: spec §6.3
**Files in scope**: `docs/recovery/recovery.it.md`, `apps/gui/recovery/recovery.it.md`
**Agent**: en-it-software-translator
**Tech context**: User-facing recovery guide; shell and SQL commands copied verbatim

**Description**:
Come per la guida inglese: un terzo gruppo di comandi, solo per gli archivi di schema 5, conta le 21 tabelle fin_* e somma le loro colonne *_minor; l'elenco degli schemi include il 5. Copy the SQL from `tests/fixtures/schema/v5-recovery-queries.sql` unchanged, so both languages carry identical command blocks. Advisory task.

**Acceptance criteria**:
- [ ] The files at `docs/recovery/recovery.it.md` and its GUI copy reflect the change and are identical to each other; verify by reading them (after both tasks, `cargo test -p wordlegger --locked recovery` passes).

---

## 5. Conformance Rules

1. No task in wave N+1 may start before all tasks in wave N are `[x]`.
2. Any work not in this plan must be added to section 6 before it starts.
3. A task is complete only when all its acceptance criteria are checked.
4. Deviations are logged in section 6 before the deviating work begins.
5. Implementers must not act on assessment findings, tech debt, or code quality issues that are not listed in their task's spec refs and acceptance criteria.
6. Implementers must not modify files outside their task's "Files in scope" list.
7. One shared working tree and one cargo target directory, no worktrees: no `git stash`, `checkout`, `restore`, `reset` or `clean`; no `cargo clean`; no workspace-wide `cargo fmt` while siblings run (`rustfmt --edition 2024` on owned files).
8. In a parallel wave, a build or test error in a file outside your scope is a sibling in progress: wait and re-run, never edit it. Use scoped commands (`-p`, `--test`) with `--locked`.
9. Acceptance tasks in parallel waves (TASK-22 onwards) never edit production code. They report a defect with its failing test; the orchestrator either inserts a serial fix task between waves (section 6) or leaves it to TASK-44. A wave may close with such a reported red test.
10. After each wave the orchestrator runs `cargo build --workspace --locked` and the wave's scoped tests; after waves 4-7, 11 and 15 also `cargo test --workspace --locked`.
11. AGENTS.md applies: no SQL or financial formulas in adapters, exact decimals only, synthetic fixtures only, Italian and English strings equivalent, no new workspace crate or external dependency, never edit `container/common/` or migrations 0001-0004. After TASK-10, change 0005 only through a section 6 entry (fingerprint pinned). Do not rename tests cited in `docs/traceability`.
12. Record only commands actually run; `age`-dependent, Windows, Flatpak, CI and screen-reader checks that did not run are reported as such.
13. Wave 31 (Help docs update) tasks are **advisory**. The plan may be marked complete even if these tasks remain unchecked. They exist to record what user-facing documentation needs updating; if the operator decides to defer the help-update, they mark the wave as `[deferred]` rather than `[x]`. Help-update task failure does NOT block plan completion. If TASK-47/48 run after TASK-46, re-run `cargo test -p wordlegger --locked`.

---

## 6. Plan Changes

- 2026-12-14 | TASK-46 | gate result | 9 of 10 commands exit 0 (1736 passed, 6 ignored); tests/test_package_sources.py fails on the real index only because M4 files are untracked (passes with a temporary index); rerun after commit

- 2026-12-14 | FIX-7 | added | realized FX CSV reports the payment currency as document_currency for base-currency invoices (found by FIX-6 test fr_45_...)

- 2026-12-14 | TASK-45 / FIX-6 | added | prove claims no test covered (rate provenance on realized FX, rounding adjustment, quantity/unit rate read-back, separate FX in GUI and export, valuation date and rates in export) and give FR-FIN-03/06/13 tests that carry their IDs

- 2026-12-14 | TASK-44 | owner | GUI batch invoice preview with 500 job names takes 3.70 s (2 s budget; backend operation alone 79 ms); one process_tests assertion changed Storage -> Busy

- 2026-12-14 | TASK-44 | defects and files (listed before editing) | (a) EC-10: a policy write that cannot get the lock reports Storage, not Busy, and the GUI gives up after one 3 s wait: crates/authorization/src/lib.rs, apps/gui/src/worker.rs; the assertion in crates/backend-local/src/process_tests.rs changes Storage to Busy (same condition, owner to confirm). (b) FR-50: list_payments omits legacy payments: crates/application/src/finance/{cash,legacy}.rs, apps/gui/src/features/payments/view.rs. (c) C53 missing on the payment record form: apps/gui/src/features/payments/{model,view_form}.rs
- 2026-12-14 | TASK-44 | open, not changed | GUI batch invoice preview reads 500 job names one at a time: p95 3.70 s on the large fixture against 79 ms for the backend preview (NFR-01 budget 2 s is measured on the backend operation); a fix needs names from a new read or in the preview DTO, owner decision. Batch commit exit 0 with failed items: the CLI-04 table has no partial-failure code. No GUI-to-real-backend export test: access_m4 and m4_roundtrip cover save_export, accounts_tests covers the GUI call

- 2026-12-13 | TASK-41 | observation | "job" is Commessa (Jobs screen), Incarico (settings, projects, design bible) and Lavoro (M4 strings): owner decision; data dictionary says imputazione / valuta di riferimento, UI says allocazione / valuta base

- 2026-12-13 | FIX-5 | done | added GUI-only read settings.get_base_currency; spec §5.1.1 and §5.1.5 updated to match

- 2026-12-13 | TASK-40 / FIX-5 | added | FR-55/EC-40: no backend read exposes the base-currency lock, so settings shows it read-only only after a refused change; add a BaseCurrencyView read and use it in the GUI

- 2026-12-13 | FIX-4 | done | nfr01_m4 rerun passes (billable jobs p95 46 ms, realized FX 24 ms). Side effects: realized FX cursors issued before the change are invalid; three eligibility conditions are duplicated in SQL (open_billable_candidates) and must follow any change of billing rules

- 2026-12-13 | TASK-38 / FIX-4 | added | NFR-01 misses on the large fixture: billable jobs first page p95 4.67 s (budget 500 ms), realized FX first page p95 2.16 s (500 ms); fix runs beside wave 24, then nfr01_m4 is rerun
- 2026-12-13 | TASK-37 | deviation | batch invoicing has no components input; a batch payment item settles one invoice with no fee/method/reference; preview gives no reason for a refused payment item; only current-session reports reopen

- 2026-12-13 | TASK-35/36 | for TASK-44 | intermittent concurrency_m4 ec_10: set_policy returned a non-Busy error once during a long batch; list_payments omits legacy payments (list_invoices includes legacy invoices); payments record form shows plain failure text on stale plan instead of the C53 conflict

- 2026-12-13 | FIX-3 | scope widened | crates/domain: read-only calculation variant so a draft invoice made invalid by a changed minimum fee (NegativeNet) can still be opened; save and issue still refused
- 2026-12-13 | TASK-33 | deviation | GUI is egui, not libcosmic; void action on detail per FR-33; dry-run/confirm logic now exists in three copies

- 2026-12-13 | FIX-3 | added | stale credit draft cannot be opened: credit_note(id) fails CreditLineExceeded after a sibling draft is issued (found by TASK-32)
- 2026-12-13 | TASK-32 | observation | set_policy waits only 3 s for the policy store, so revocation during a long batch returns Busy instead of waiting (EC-10); read from code, not observed; for TASK-44

- 2026-12-13 | FIX-2 | added | serial fix after wave 18: credit_note.issue/void do not audit the reduction settlement; fx_rate.supersede does not audit the replaced rate (TASK-28); legacy invoice/payment show fails through CLI (TASK-26)

- 2026-12-13 | FIX-1 | added | serial fix between waves 17 and 18 for two defects found by TASK-25: invoice issue refuses rate "1.20" (no normalization); net-only receipt reports bank fees 0.00 as complete
- 2026-12-13 | TASK-27, 29, 31, 33, 35, 37, 39, 40 | changed | also in scope: apps/gui/src/app.rs (Event arm) and apps/gui/src/shell/shell_tests.rs

- 2026-12-13 | TASK-18 | added | close the TASK-17 gap: simulating a proposed credit note returns Unsupported; add a pub(crate) preview in application/src/finance/credits.rs and use it from settlement.rs

- 2026-12-13 | TASK-16 | deviation | tests were written after the code (verified by breaking four behaviours); Cancelled is checked before NotCompleted so a cancelled job reports Cancelled
- 2026-12-13 | TASK-18 | changed | may edit application/src/finance/invoices.rs to merge legacy invoices into the list (FR-50)
- 2026-12-13 | TASK-18 | deviation | wl-application has no serializer: the new ports BatchCodec (finance/batch.rs) and ReportCodec (finance/export.rs) are implemented in crates/persistence/src/export.rs and re-exported by its lib.rs; visibility-only and helper edits in application/src/finance/{cash,settlement}.rs for the payment batch and the credit simulation
- 2026-12-13 | TASK-18 | added | DATE_ORDER on a summary period needs a field: FieldId::SummaryTo ("summary.to") in backend-api/src/registry.rs with its label in locales/{wordlegger.pot,it,en}; ledger helpers in finance/views.rs and is_item_refusal made pub(crate) in runner.rs; literal-only update of the field list in crates/backend-api/tests/registry.rs

- 2026-12-13 | TASK-15 | changed | the five price.* operations are classed Financial but keep accepting Execution::Owner (M3 behaviour), via an explicit exemption list; new financial operations are refused by default

- 2026-12-13 | TASK-10 | changed | tests outside its file list pin schema 4 (version literals, table list, counter JSON); literal-only updates in `crates/backend-local/src/{composition_tests,restore_tests}.rs`, `crates/persistence/tests/{export,inspection,records}.rs`, `apps/diagnostics/tests/process.rs`
- 2026-12-13 | TASK-05 | added | close four direct-SQL bypasses found by TASK-05 (void without facts, child re-parenting onto a posted row, INSERT OR REPLACE) before TASK-10 pins the fingerprint

- 2026-12-13 | TASK-47, TASK-48 | changed | technical-writer is not in the allowed agent set for this plan; en-it-software-translator assigned
- 2026-12-13 | TASK-47, TASK-48 | changed | `help-root` absent and `docs/help/` missing: [fallback] spec §6.3 convention used (`docs/recovery/` and `apps/gui/recovery/`)
- 2026-12-13 | TASK-21, 24, 27, 29, 31, 33, 35, 37, 39, 40 | changed | spec §4.1 gives worker.rs, messages.rs and i18n to one GUI shell owner; GUI tasks are serial here, so each may extend them with its feature
- 2026-12-13 | TASK-07, TASK-08, TASK-09 | changed | spec WS-1 split into types, wiring and ports so the workspace compiles after every wave
- 2026-12-13 | TASK-34 | added | atomicity suite placed in `m4_atomicity.rs` (spec names only the failing_store support file)
- 2026-12-13 | TASK-13 | changed | finance rows break consumers outside its file list (TASK-10 handoff): `crates/backend-local/src/diagnostics.rs` takes the fixture counts including `fin_*`; `diagnostics_tests.rs` mutates a finance row instead of the legacy allocation
