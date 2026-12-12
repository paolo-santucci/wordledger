> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-PLAN] WordLegger M3 — CRM, pricing, workflow, quotations and jobs

```yaml
# metadata
project: wordlegger
version: 1.0.0
context-priority: high
parent_plan: docs/plans/lp-20261207-wordlegger-mvp-plan.md
parent_milestone: 3
```

**Date**: 2026-12-12
**Author**: sp-planner
**Status**: archived
**Archived-date**: 2026-12-12
**Spec ref**: `docs/specs/sp-20261212-wordlegger-m3-business-workflows-spec.md`

---

## 1. Context

Milestone 3 of the parent LP plan: clients and prospects, service catalogue and prices, the three workflow modes, projects, multi-item quotes and jobs, behind a closed operation registry, with CLI and GUI adapters. Exit criteria are MC-01 (GUI-created job verified through the CLI), MC-02 (nine CLI/MCP mode pairs and the AUTH-T01–T07 subset) and MC-03 (price and unit changes never alter a posted job). Tech debt is ordered first, following the spec §4.2 ownership table (S0a, S0b, S0c, S1, S2/S3, adapters, S5): version-aware schema handling precedes migration 0004, and every shared signature change is a serial task. "FR-nn" below are the spec §2 IDs; they map to the parent FRs FR-CRM-01/02, FR-PRICE-01–03, FR-WF-01–05, FR-ARCH-01/02, FR-ACCESS-01/02 and FR-CLI-01/02 as listed there. The spec §8 "Orchestrator resolutions" entry is binding. Section numbers such as §5.1.1 refer to the spec.

> ⚠️ Spec gaps (assumptions applied, none blocks a task):
> - The orchestrator resolution makes a status with a non-matching `applies_to` a field validation error but names no `FieldReason`; [ASSUMED] `OutOfRange` on the `special_statuses` field (TASK-23).
> - `DATE_ORDER` pairs are only assumed (OQ-35); the plan uses those pairs.
> - The spec is in status `review` with its "Approved by" line blank; owner-revisitable assumptions (OQ-01–OQ-40) are applied as written.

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
    T01 --> T02
    T02 --> T03
    T03 --> T05
    T05 --> T06
    T06 --> T07
    T04 --> T07
    T07 --> T08
    T07 --> T09
    T08 --> T10
    T10 --> T11
    T09 --> T11
    T11 --> T12
    T12 --> T13
    T10 --> T14
    T13 --> T15
    T14 --> T15
    T15 --> T16
    T15 --> T17
    T15 --> T18
    T15 --> T19
    T16 --> T20
    T17 --> T21
    T17 --> T22
    T18 --> T23
    T23 --> T24
    T22 --> T24
    T20 --> T24
    T23 --> T25
    T22 --> T25
    T20 --> T25
    T15 --> T26
    T15 --> T27
    T24 --> T28
    T25 --> T28
    T27 --> T29
    T26 --> T30
    T20 --> T30
    T26 --> T31
    T21 --> T31
    T22 --> T31
    T26 --> T32
    T24 --> T32
    T25 --> T32
    T26 --> T33
    T28 --> T33
    T29 --> T34
    T20 --> T34
    T29 --> T35
    T21 --> T35
    T22 --> T35
    T29 --> T36
    T23 --> T36
    T29 --> T37
    T24 --> T37
    T29 --> T38
    T25 --> T38
    T35 --> T38
    T24 --> T38
    T29 --> T39
    T28 --> T39
    T38 --> T39
    T28 --> T40
    T30 --> T40
    T31 --> T40
    T32 --> T40
    T33 --> T40
    T40 --> T41
    T40 --> T42
    T39 --> T42
    T34 --> T43
    T35 --> T43
    T36 --> T43
    T37 --> T43
    T38 --> T43
    T39 --> T43
    T06 --> T44
    T40 --> T44
    T41 --> T45
    T42 --> T45
    T43 --> T45
    T44 --> T45
    T45 --> T46
    T45 --> T47
```

---

## 3. Execution Waves

### Wave 1 — v3 compatibility fixtures, on the untouched M2 code

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-01 | Commit schema-3 fixtures and characterization tests | — | — |

### Wave 2 — Tech debt first: version-aware schema handling (AD-01, blocking C1/C2)

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-02 | Version-aware dictionary, export, summary, inspection and staged verification | — | TASK-01 |

### Wave 3 — Domain values and source rules

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-03 | Domain: UnitPrice, price_item, CivilDateTime, locale input, code sets | ✓ | TASK-02 |
| TASK-04 | Architecture check: adapter source rules and float-free backend-api | ✓ | — |

### Wave 4 — Schema 4

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-05 | Migration 0004 and every table-registration list; upgrade and v3 restore tests | — | TASK-03 |

### Wave 5 — Fixtures cover schema 4

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-06 | Synthetic fixtures populate every new table; schema-4 round trip | — | TASK-05 |

### Wave 6 — Contract core

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-07 | backend-api: registry, errors, paging, plan and value types | — | TASK-06, TASK-04 |

### Wave 7 — CRM and pricing contract; authorization hardening

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-08 | backend-api: CRM and pricing DTOs and traits | ✓ | TASK-07 |
| TASK-09 | Authorization hardening: precheck, busy mapping, permissive unversioned store | ✓ | TASK-07 |

### Wave 8 — Work and quote contract

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-10 | backend-api: work and quote DTOs, traits, BusinessSettingsAdmin | — | TASK-08 |

### Wave 9 — Registry-driven gate (signature change, serial)

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-11 | Switch the access gate to operation ids, add pre-check, fingerprint and business audit action | — | TASK-10, TASK-09 |

### Wave 10 — Store ports and module stubs (serial)

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-12 | Application store ports, shared repositories and stubbed modules | — | TASK-11 |

### Wave 11 — Use-case runner and mock backend

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-13 | UseCase runner and keyset cursor | ✓ | TASK-12 |
| TASK-14 | MockBackend behind the `mock` feature | ✓ | TASK-10 |

### Wave 12 — Composition skeleton (serial)

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-15 | backend-local business composition with delegating trait impls | — | TASK-13, TASK-14 |

### Wave 13 — Repositories (parallel, stubbed files)

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-16 | CRM repository | ✓ | TASK-15 |
| TASK-17 | Pricing repository | ✓ | TASK-15 |
| TASK-18 | Work and settings repository | ✓ | TASK-15 |
| TASK-19 | Quote repository | ✓ | TASK-15 |

### Wave 14 — Services, first tranche

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-20 | CRM service | ✓ | TASK-16 |
| TASK-21 | Service catalogue, units and conversion ratios service | ✓ | TASK-17 |
| TASK-22 | Price service, resolution, preview and snapshot | ✓ | TASK-17 |
| TASK-23 | Workflow mode rules, settings and special statuses | ✓ | TASK-18 |

### Wave 15 — Work services, CLI core, GUI base

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-24 | Project service and lifecycle | ✓ | TASK-23, TASK-22, TASK-20 |
| TASK-25 | Job service, lifecycle, reassignment and legacy rows | ✓ | TASK-23, TASK-22, TASK-20 |
| TASK-26 | CLI core: modules, arguments, exit codes, output formats, command skeletons | ✓ | TASK-15 |
| TASK-27 | GUI base: design tokens, translation fragments, draft forms and regional input | ✓ | TASK-15 |

### Wave 16 — Quotes service, GUI shell, first CLI commands

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-28 | Quote service: items, decide, clone, atomic conversion | ✓ | TASK-24, TASK-25 |
| TASK-29 | GUI shell, shared widgets, nested worker and feature stubs | ✓ | TASK-27 |
| TASK-30 | CLI commands: clients, contacts, history | ✓ | TASK-26, TASK-20 |
| TASK-31 | CLI commands: catalogue and prices | ✓ | TASK-26, TASK-21, TASK-22 |

### Wave 17 — Remaining CLI commands; first GUI features

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-32 | CLI commands: workflow, special statuses, projects, jobs | ✓ | TASK-26, TASK-24, TASK-25 |
| TASK-33 | CLI commands: quotes | ✓ | TASK-26, TASK-28 |
| TASK-34 | GUI: clients, contacts, marketing history | ✓ | TASK-29, TASK-20 |
| TASK-35 | GUI: catalogue, units, prices and the shared pricing editor | ✓ | TASK-29, TASK-21, TASK-22 |

### Wave 18 — GUI work features

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-36 | GUI: workflow mode, membership and special statuses | ✓ | TASK-29, TASK-23 |
| TASK-37 | GUI: projects | ✓ | TASK-29, TASK-24 |
| TASK-38 | GUI: jobs and reassignment | ✓ | TASK-29, TASK-25, TASK-35, TASK-24 |

### Wave 19 — Quote GUI and interface matrix

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-39 | GUI: quotes, items and conversion | ✓ | TASK-29, TASK-28, TASK-38 |
| TASK-40 | Nine-mode matrix, operation samples and mock conformance (MC-02) | ✓ | TASK-28, TASK-30, TASK-31, TASK-32, TASK-33 |

### Wave 20 — Acceptance and non-functional verification

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-41 | AUTH-T02 to T06 and concurrency tests | ✓ | TASK-40 |
| TASK-42 | MC-01 and MC-03 end to end, mode switching, restore with old state | ✓ | TASK-40, TASK-39 |
| TASK-43 | Headless GUI acceptance: keyboard, accessibility, scaling, language | ✓ | TASK-34, TASK-35, TASK-36, TASK-37, TASK-38, TASK-39 |
| TASK-44 | NFR-01 measurement on a 100k-job fixture | ✓ | TASK-06, TASK-40 |

### Wave 21 — Traceability, architecture doc and full gate

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-45 | Traceability matrix, architecture doc and full verification | — | TASK-41, TASK-42, TASK-43, TASK-44 |

### Wave 22 — Help docs update

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-46 | Update docs/recovery/recovery.en.md §4-check-the-database (and embedded copy) | ✓ | TASK-45 |
| TASK-47 | Update docs/recovery/recovery.it.md §4-controllare-il-database (and embedded copy) | ✓ | TASK-45 |

---

## 4. Tasks

### TASK-01 — Commit schema-3 fixtures and characterization tests

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: —
**Spec refs**: FR-38, FR-39
**Files in scope**: `tests/fixtures/schema/v3-rows.sql`, `tests/fixtures/archives/v3-plain.zip`, `tests/fixtures/README.md`, `crates/backend-local/tests/v3_compat.rs`, `.gitattributes` (only if needed to keep the zip binary)
**Agent**: rust-engineer
**Tech context**: Rust integration tests, SQLite fixtures, M2 backup format

**Description**:
Slice S0a. Must run before any production code changes: the archive is produced by the M2 build at `e66066a` (check `git status` shows no change under `crates/` or `apps/`). `v3-rows.sql` is a synthetic schema-3 store built over `CHAIN[..3]` with clients, jobs, unknown status codes and unknown currencies. `v3-plain.zip` is a plaintext M2 archive of synthetic data; record its SHA-256 and how it was produced in the README. Out: any production code.

**Test to write first** (TDD):
```
v3_rows_load_as_a_schema_3_store: build a store from v3-rows.sql -> inspection reports schema 3, the row counts equal literals in the test, unknown codes are stored byte for byte.
m2_archive_restores_on_the_m2_build: SHA-256 of v3-plain.zip equals the pinned literal; stage and activate it through the public backend -> success, restored counts and totals equal literals, archive bytes unchanged.
Red: both fail while the fixture files are absent.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] The fixtures contain synthetic data only
- [x] `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked --test v3_compat` passes on unchanged production code

---

### TASK-02 — Version-aware dictionary, export, summary, inspection and staged verification

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-01
**Spec refs**: FR-38, FR-39, FR-40
**Files in scope**: `crates/persistence/src/{dictionary,records,export,staged,inspection,snapshot,profile_backup,migrations,lib}.rs`, `crates/persistence/tests/`, `crates/application/src/{dataset,backup_run,restore,backup,reconcile,dataset_ports,backup_ports,lib}.rs`, `crates/application/tests/`, `crates/backend-local/src/` (only call sites broken by the signature change)
**Agent**: rust-engineer
**Tech context**: SQLite schema versioning, Rust ports

**Description**:
Slice S0b, AD-01. Each dictionary table and column records `since` (3 for everything today). Export, summary, inspection and staged verification take the schema version as a parameter and accept `OLDEST_ARCHIVE_SCHEMA = 3 ..= SUPPORTED_SCHEMA`, each with its own pinned fingerprint and ledger prefix. A pre-operation archive is taken at the version found; a staged archive is verified at its own version, then migrated and verified again before activation; the archive file is never written. `SUPPORTED_SCHEMA` stays 3 in this task.

**Test to write first** (TDD):
```
Version-parameterized export and summary of a store built from v3-rows.sql at version 3 list exactly the 13 M2 tables; version 2 and SUPPORTED+1 are refused. With a fake dataset port reporting found = 3, the pre-operation backup path passes 3 (not the SUPPORTED constant) to export, summary and the manifest. A staged copy whose ledger is not the version-3 prefix is rejected and the active dataset is unchanged.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] No behaviour change for a current schema-3 dataset; `v3_compat` still passes
- [x] `cargo test -p wl-persistence -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked` pass
- [x] No fallback from a failed pre-operation backup to a protection snapshot

---

### TASK-03 — Domain: UnitPrice, price_item, CivilDateTime, locale input, code sets

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-02
**Spec refs**: FR-08, FR-11, FR-43, FR-07, FR-18, FR-22, NFR-06, NFR-07
**Files in scope**: `crates/domain/` (not `summary.rs`, not `fixtures.rs`, do not remove `Capability`)
**Agent**: rust-engineer
**Tech context**: exact decimal arithmetic (rust_decimal), property tests

**Description**:
AD-03, AD-10, AD-11, §5.1.5. `UnitPrice` (currency plus non-negative decimal, scale <= 6); `price_item` rounding once on the total, half-up with ties away from zero; `CivilDateTime` (`YYYY-MM-DDTHH:MM`); module `input` (`RegionalFormat`, parse/format of decimal, date, date-time, OQ-28); code sets `PartyKind`, `QuoteStatus`, `PricingMode`, `PriceSource`, `UnitKind`, `WorkflowMode`, `MinimumFeeScope`, `InvoicePeriod`, `HistoryKind`, `ChannelKind` and job/project status codes (`delivered` = Completed). Additive only; keep existing modules compiling at every save.

**Test to write first** (TDD):
```
1000 x 0.0855 EUR = 85.50; 1000 x 0.085 = 85.00; 1 x 0.005 = 0.01; 7 decimals -> ExcessScale; flat 10.005 EUR -> ExcessScale; negative quantity -> OutOfRange; overflow -> ARITHMETIC_OVERFLOW; scale-0 and scale-3 currencies. Property: total equals one rounding of the exact product, monotonic in quantity, never panics. it `1.234,5` and en `1,234.5` -> canonical `1234.5`; `1.5` under it, two-digit year, `31/02/2026`, `24:00` -> Malformed; parse(format(x)) = x. Every code set round-trips; an unknown code is reported as unknown with the raw text.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] No float types, no `unwrap` on input
- [x] `cargo test -p wl-domain --locked` passes

---

### TASK-04 — Architecture check: adapter source rules and float-free backend-api

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-26, NFR-07
**Files in scope**: `tests/check_architecture.py`, `tests/test_check_architecture.py`
**Agent**: rust-engineer
**Tech context**: Python source checks

**Description**:
§4.1. Ban `GuiBackend`, `PolicyAdmin`, `BusinessSettingsAdmin`, `set_policy`, `UserConfirmed` in non-test code under `apps/cli` and `apps/mcp`; add `backend-api` to `FLOAT_FREE_CRATES`. `EXPECTED_INTERNAL` and `ALLOWED_EXTERNAL` unchanged.

**Test to write first** (TDD):
```
For each banned name a fixture tree with it in apps/cli non-test code yields one error; the same name inside `#[cfg(test)]` or a tests directory yields none. An `f64` in crates/backend-api yields an error.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `python3 tests/check_architecture.py` and `python3 -m unittest tests/test_check_architecture.py` pass

---

### TASK-05 — Migration 0004 and every table-registration list; upgrade and v3 restore tests

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-03
**Spec refs**: FR-38, FR-39, FR-40, FR-02, FR-07, FR-08, FR-21
**Files in scope**: `crates/persistence/migrations/0004_business_core.sql`, `crates/persistence/src/{migrations,records,export,staged,inspection,bulk_load}.rs`, `crates/persistence/src/dictionary.rs` -> `dictionary/{mod,core,crm,pricing,work,quotes}.rs`, persistence `*_tests.rs` and `tests/`, `crates/domain/src/{summary,value_tests}.rs`, `crates/application/src/reconcile.rs`, `crates/fixtures/src/{manifest,lib,tests}.rs`, `tests/fixtures/expected-manifests.json`, `apps/diagnostics/`, `crates/backup/src/manifest.rs` (tests only), `crates/backend-local/src/` and `tests/` (literals and new tests in `v3_compat.rs`)
**Agent**: rust-engineer
**Tech context**: SQLite STRICT migration, checksummed ledger, backup manifest compatibility

**Description**:
AD-02 and §5.2 verbatim. `SUPPORTED_SCHEMA = 4`, second fingerprint, `since: 4` entries with IT and EN text, `TOTALS`, `CODED`, counts, `probe_query`, `#[serde(default)]` counters in `RecordCounts`, `reconcile::tables()`. Bump `GENERATOR_VERSION` to 2 and regenerate hashes (rows for new tables come in the next task). Never edit 0001-0003.

**Test to write first** (TDD):
```
REG-8: schema-3 store from v3-rows.sql with a destination -> pre-operation archive has schema_version 3 and verifies, then schema 4, every old row equal, workflow_mode mixed. Destination unwritable or fault before commit -> still a reopenable schema-3 store. REG-9: v3-plain.zip verifies at 3, migrated copy verifies at 4, archive SHA-256 unchanged. REG-2: a v3 manifest without new counters decodes to zeros; an unknown key is rejected. Completeness: every sqlite_schema table is counted or exempt, every *_minor column is in TOTALS, every code column in CODED. Direct inserts of a second primary channel, active price key, active ratio or origin_quote_item_id fail. Schema 5 is refused.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-persistence -p wl-domain -p wl-fixtures -p wl-backup -p wordlegger-diagnostics --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked` pass
- [x] The test forbidding SQL SUM/TOTAL still passes
- [x] `cargo build --workspace --locked` passes

---

### TASK-06 — Synthetic fixtures populate every new table; schema-4 round trip

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-05
**Spec refs**: FR-40, NFR-07, NFR-01
**Files in scope**: `crates/fixtures/`, `crates/domain/src/{fixtures,fixture_tests}.rs`, `crates/persistence/src/bulk_load.rs`, `tests/fixtures/expected-manifests.json`, `apps/diagnostics/` (count literals), `crates/backend-local/tests/{mc01,recovery}.rs` (literals only)
**Agent**: rust-engineer
**Tech context**: deterministic fixture generator, bulk load

**Description**:
Rows for every M3 table, including priced jobs with full snapshots (`unit_price_minor = 0`) and some legacy-shaped jobs (`pricing_mode` NULL). `GENERATOR_VERSION` stays 2 (unreleased); regenerate hashes. A 100k-job size must be reachable for NFR-01.

**Test to write first** (TDD):
```
A seeded fixture has a non-zero count in every M3 table; export -> archive -> restore reconciles counts, TOTALS, data dictionary and values; diagnostics `check` passes; two builds give identical manifest hashes equal to expected-manifests.json.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-fixtures -p wl-persistence -p wl-domain -p wordlegger-diagnostics --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked` pass
- [x] Synthetic data only

---

### TASK-07 — backend-api: registry, errors, paging, plan and value types

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-06, TASK-04
**Spec refs**: FR-26, FR-27, FR-32, FR-33, FR-34, FR-35, FR-28
**Files in scope**: `crates/backend-api/src/{lib,registry,error,query,plan,values}.rs`, `crates/backend-api/tests/`, `apps/cli/src/main.rs` and `apps/mcp/src/main.rs` (match arms only), `apps/gui/src/messages.rs`, `locales/`
**Agent**: rust-engineer
**Tech context**: Rust typed API contract, gettext catalogs

**Description**:
§5.1.1-§5.1.5: closed `OperationId`/`FieldId` with exhaustive `spec()`, `Exposure::permits`, `Fields` trait, new `BackendError` variants with `reason_code`/`field_code`, `PageRequest`/`Cursor`/`Page`/filters, `IdempotencyKey`, `PlanToken`, `Execution`, `Outcome`, `Plan`, `Amount`, `Coded`, `Patch`, `ChannelInput`, `CONTRACT_VERSION = 1`, re-exports (`Serialize`, ids, `input`). `ConsequenceCode::ActivePriceReplaced` is dropped (OQ-37). Add it/en messages for every new error, reason and field code so the GUI compiles and stays complete.

**Test to write first** (TDD):
```
Codes are unique `<entity>.<action>`; class and CLI/MCP exposure equal a literal copy of the §5.1.1 table; every mutation audited; MCP client fields contain no FIN field. Full Exposure x AccessMode table. Patch: absent/null/value -> Keep/Clear/Set. Each error -> exact code, no paths or entered text when serialized. limit absent -> 100, 1 and 500 pass, 0 and 501 fail; key length 0 and 65 fail; token must be 64 lowercase hex.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-backend-api --locked` and `cargo build --workspace --locked` pass
- [x] `msgfmt --check` passes on every catalog
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-08 — backend-api: CRM and pricing DTOs and traits

**Wave**: 7
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-07
**Spec refs**: FR-26, FR-01, FR-02, FR-04, FR-06, FR-07, FR-08, FR-09, FR-10, FR-36
**Files in scope**: `crates/backend-api/src/{lib,crm,pricing}.rs`, `crates/backend-api/tests/`
**Agent**: rust-engineer
**Tech context**: serde DTOs, trait contract

**Description**:
§5.1.6 and §5.1.7 for `CrmBackend` and `PricingBackend`: every request (`deny_unknown_fields`, `Fields`), patch, view, row, query and trait method with its `OperationId` in the doc comment.

**Test to write first** (TDD):
```
A DTO with every field set reports every writable field of its operation; Keep is not reported, Clear/Set are; unknown fields including a caller identity are rejected; money is `{currency, amount}` with string amounts.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-backend-api --locked` passes

---

### TASK-09 — Authorization hardening: precheck, busy mapping, permissive unversioned store

**Wave**: 7
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-07
**Spec refs**: FR-28, FR-29
**Files in scope**: `crates/authorization/`
**Agent**: rust-engineer
**Tech context**: SQLite policy store, fail-closed authorization

**Description**:
AD-12 and OQ-36, additive only (the `guarded` signature changes in the gate task). New `precheck(path, interface, Exposure)` with no write, lock or directory creation; `SQLITE_BUSY` in `guarded` maps to `Busy`; `initialize` refuses a `user_version=0` store with existing permissive rows. Policy schema unchanged, DELETE journal mode.

**Test to write first** (TDD):
```
REG-3: precheck on missing, Disabled, corrupt and unknown-code policy denies and leaves a recursive listing with modes and mtimes identical. REG-4: a locked policy store -> Busy, action not run. REG-5: unversioned store with ReadWrite rows -> AccessDenied and file bytes unchanged.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-authorization --locked` passes

---

### TASK-10 — backend-api: work and quote DTOs, traits, BusinessSettingsAdmin

**Wave**: 8
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-08
**Spec refs**: FR-26, FR-14, FR-18, FR-20, FR-22, FR-23, FR-25
**Files in scope**: `crates/backend-api/src/{lib,work,quotes}.rs`, `crates/backend-api/tests/`
**Agent**: rust-engineer
**Tech context**: serde DTOs, trait contract

**Description**:
`WorkBackend`, `QuoteBackend`, `BusinessBackend` blanket trait and GUI-only `BusinessSettingsAdmin` with all DTOs of §5.1.7 (Work, Quotes). `JobPatch` excludes client, project and currency (OQ-29).

**Test to write first** (TDD):
```
Same field-report and unknown-field checks as CRM for NewJob, JobPatch, NewProject, ProjectPatch, NewQuote, QuotePatch; `job.pricing` and `quote.items` report one field each; `JobPatch` JSON with `client` is rejected.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-backend-api --locked` passes

---

### TASK-11 — Switch the access gate to operation ids, add pre-check, fingerprint and business audit action

**Wave**: 9
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-10, TASK-09
**Spec refs**: FR-27, FR-28, FR-29, FR-34, FR-37
**Files in scope**: `crates/domain/src/lib.rs` (remove `Capability`), `crates/authorization/`, `crates/application/src/{ports,audit,demo,lib}.rs`, `crates/application/tests/`, `crates/persistence/src/{fingerprint,lib,profile_tests}.rs`, `crates/backend-local/src/{lib,process_tests}.rs`, `apps/mcp/`, `apps/cli/src/main.rs` (only if a call breaks)
**Agent**: rust-engineer
**Tech context**: authorization gate, SHA-256 canonical JSON

**Description**:
AD-04, AD-07, AD-12, §5.1.8. `AccessGate::guarded(op, fields, FnOnce(Grant))`; `wl_authorization::guarded` takes `Exposure`; `CallerGate` driven by `OperationId::spec` (exposure, mode, field allowlist); external `LocalBackend` runs `precheck` before any lock; `AuditAction::Business(OperationId)` in category business; `Fingerprinter` port and `persistence::fingerprint`; demo service and MCP use `demo.read`, `demo.increment`, `session.check`.

**Test to write first** (TDD):
```
CallerGate denies: unexposed operation, insufficient mode, a field outside the interface allowlist (MCP client.update with client.currency) -> ACCESS_DENIED and action not run; GUI and diagnostics allowed. External call on an absent profile -> ACCESS_DENIED with nothing created. Fingerprint is stable across key order and changes with any value. Business action category is Business. MCP tool list unchanged; unregistered tool denied.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Existing demo mode-pair and guard tests pass without being renamed
- [x] `cargo build --workspace --locked`; `cargo test -p wl-authorization -p wl-application -p wl-persistence -p wordlegger-mcp -p wordlegger-cli --locked`; `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked`

---

### TASK-12 — Application store ports, shared repositories and stubbed modules

**Wave**: 10
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-11
**Spec refs**: FR-35, FR-36, FR-26, FR-22
**Files in scope**: `crates/application/src/{lib,ports,reference_ports,crm_ports,pricing_ports,work_ports,quote_ports,settings_ports,idempotency_ports}.rs`, stubs `crates/application/src/{query,runner,crm,catalog,pricing,projects,work,work_rules,settings,quotes}.rs`, `crates/application/tests/demo_service.rs`, `crates/persistence/src/{lib,store}.rs`, `crates/persistence/src/repo/{mod,reference,idempotency,crm,pricing,work,quotes,settings}.rs`
**Agent**: rust-engineer
**Tech context**: Rust repository ports, GAT store

**Description**:
AD-08 and the §5.1.8 port table. All `Stored*` types and port methods, no default bodies; `CodeSeries::{Project, Quote}`; extended `BusinessStore::Tx` bound (update the fake in demo_service). Full implementations of `ReferenceTx` and `IdempotencyTx`; the other repo files implement their port returning `Unsupported`. Create every application module file and `mod` line so later tasks never edit `lib.rs` or `mod.rs`.

**Test to write first** (TDD):
```
On a schema-4 temp store: party/contact_owner/project_owner return inserted refs and None for unknown ids; lineage_id is stable; insert_idempotency then lookup returns digest and ids, scoped by actor and operation; a rolled-back transaction leaves no record; allocate_code gives PJ and QT codes.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-persistence -p wl-application --locked` and `cargo build --workspace --locked` pass

---

### TASK-13 — UseCase runner and keyset cursor

**Wave**: 11
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-12
**Spec refs**: FR-29, FR-33, FR-34, FR-35, FR-37
**Files in scope**: `crates/application/src/{runner,query}.rs`, `crates/application/tests/runner.rs`
**Agent**: rust-engineer
**Tech context**: transaction orchestration, idempotency, plan tokens

**Description**:
`read`, `write`, `write_keyed`, `sensitive`, `sensitive_keyed` as in §5.1.8 and §5.1.4. Order: lock, gate, transaction, audit. For keyed Confirm: authorization, then idempotency lookup, then plan/revision checks (OQ-33). Cursor encode/decode bound to the operation.

**Test to write first** (TDD):
```
Denying gate -> no transaction; failing work or audit insert commits nothing; Unconfirmed -> ConfirmationRequired; DryRun writes nothing; Confirm with changed revision, policy revision, lineage or epoch -> PlanStale; Owner from external -> AccessDenied; replay calls no work and writes no audit; changed payload -> IdempotencyMismatch; retried keyed Confirm replays before the plan is recomputed. Cursor from another operation, tampered, non-ASCII or >512 bytes -> InvalidRequest(Cursor).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-application --locked` passes

---

### TASK-14 — MockBackend behind the `mock` feature

**Wave**: 11
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-10
**Spec refs**: FR-26, FR-33, FR-35, FR-36
**Files in scope**: `crates/backend-api/src/{mock,lib}.rs`, `crates/backend-api/Cargo.toml`, `crates/backend-api/tests/mock.rs`
**Agent**: rust-engineer
**Tech context**: in-memory test double

**Description**:
§5.1.7 Mock: demo, clients and jobs (create, get, list with paging and cursors, update with revisions, NotFound, keyed replay and mismatch); everything else `Unsupported`. No new dependencies.

**Test to write first** (TDD):
```
250 clients page 100/100/50 without gaps; unknown id -> NotFound; stale revision -> Conflict; same key and payload replays, different payload -> IdempotencyMismatch; a pricing method -> Unsupported.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-backend-api --features mock --locked` passes
- [x] Feature enabled only from dev-dependencies; `python3 tests/check_architecture.py` passes

---

### TASK-15 — backend-local business composition with delegating trait impls

**Wave**: 12
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-13, TASK-14
**Spec refs**: FR-26
**Files in scope**: `crates/backend-local/src/lib.rs`, `crates/backend-local/src/business/{mod,crm,catalog,pricing,projects,work,quotes,settings,test_support}.rs`, `crates/backend-local/Cargo.toml` (mock dev-dependency)
**Agent**: rust-engineer
**Tech context**: composition root, trait delegation

**Description**:
Implement `CrmBackend`, `PricingBackend`, `WorkBackend`, `QuoteBackend` for `LocalBackend`, delegating for `GuiBackend`, which alone implements `BusinessSettingsAdmin`. A trait impl cannot be split, so write each impl block once here, each method calling a `pub(crate)` function in the owning file: crm.rs; catalog.rs (groups, services, units, ratios); pricing.rs (prices, resolve, preview); projects.rs; work.rs (jobs); settings.rs (workflow, special statuses); quotes.rs. All return `Unsupported`. `test_support.rs` (cfg(test)) creates a synthetic profile with GUI and external callers.

**Test to write first** (TDD):
```
Through the trait object, one method per trait returns Unsupported for the GUI caller on a synthetic profile; a Disabled CLI caller on an absent profile gets AccessDenied and creates nothing.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Later service tasks need to edit only their own `business/*.rs` and application module
- [x] `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked` passes

---

### TASK-16 — CRM repository

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-01, FR-02, FR-04, FR-33
**Files in scope**: `crates/persistence/src/repo/crm.rs`
**Agent**: rust-engineer
**Tech context**: rusqlite repository

**Description**:
Replace the `Unsupported` stub with the full port implementation: whole-row insert/update, keyset `list_*`, stored codes passed through raw, decimals as canonical text. Tests live in the same file. No SQL SUM/TOTAL, no joins to live pricing from job or quote item reads.

**Test to write first** (TDD):
```
Client, contact and history round-trip every column; CRLF/emoji/RTL text byte-equal; replace_channels and replace_categories replace the whole set; 250 rows page in (key,id) order with inserts between pages; unknown kind code survives an update.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-persistence --locked repo::crm` passes

---

### TASK-17 — Pricing repository

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-06, FR-07, FR-08, FR-09, FR-33
**Files in scope**: `crates/persistence/src/repo/pricing.rs`
**Agent**: rust-engineer
**Tech context**: rusqlite repository

**Description**:
Replace the `Unsupported` stub with the full port implementation: whole-row insert/update, keyset `list_*`, stored codes passed through raw, decimals as canonical text. Tests live in the same file. No SQL SUM/TOTAL, no joins to live pricing from job or quote item reads.

**Test to write first** (TDD):
```
Groups, services, units, ratios, prices round-trip; active_price and active_ratio ignore archived rows; group_ancestors returns the chain; open_items_referencing counts open job and quote items.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-persistence --locked repo::pricing` passes

---

### TASK-18 — Work and settings repository

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-14, FR-22, FR-23, FR-25, FR-17
**Files in scope**: `crates/persistence/src/repo/work.rs`, `crates/persistence/src/repo/settings.rs`
**Agent**: rust-engineer
**Tech context**: rusqlite repository

**Description**:
Replace the `Unsupported` stub with the full port implementation: whole-row insert/update, keyset `list_*`, stored codes passed through raw, decimals as canonical text. Tests live in the same file. No SQL SUM/TOTAL, no joins to live pricing from job or quote item reads.

**Test to write first** (TDD):
```
Project, job (all P columns and legacy NULL pricing) and special status round-trip; replace_special_statuses; insert_membership_change; counts; settings read default mixed/EUR and update advances revision.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-persistence --locked repo::work` passes

---

### TASK-19 — Quote repository

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-18, FR-20, FR-21
**Files in scope**: `crates/persistence/src/repo/quotes.rs`
**Agent**: rust-engineer
**Tech context**: rusqlite repository

**Description**:
Replace the `Unsupported` stub with the full port implementation: whole-row insert/update, keyset `list_*`, stored codes passed through raw, decimals as canonical text. Tests live in the same file. No SQL SUM/TOTAL, no joins to live pricing from job or quote item reads.

**Test to write first** (TDD):
```
Quote and items round-trip in position order; replace_items refused after conversion; mark_converted returns true once then false; item pricing columns byte-equal.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-persistence --locked repo::quotes` passes

---

### TASK-20 — CRM service

**Wave**: 14
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-16
**Spec refs**: FR-01, FR-02, FR-03, FR-04, FR-05, FR-36, FR-37
**Files in scope**: `crates/application/src/crm.rs`, `crates/backend-local/src/business/crm.rs`
**Agent**: rust-engineer
**Tech context**: application use cases + composition

**Description**:
All `CrmBackend` methods: clients and prospects, FIN fields, channels, categories, PM contact, prospect conversion, history and follow-ups, archive (sensitive plan for client) and unarchive, filters and search.

**Test to write first** (TDD):
```
Zero or two primaries -> PrimaryChannelRequired; foreign PM contact -> ClientMismatch; currency change without restating money -> FinancialRestatementRequired; convert keeps id, contacts, history; converting a client -> NotAProspect; due_on on a Note refused; due before occurred -> DateOrder; 512/65536 chars accepted, one more TooLong, NUL Malformed; client.archive without flag -> ConfirmationRequired, dry-run writes nothing.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every operation has one success test (response and one audit row for mutations, none for reads), one error test with exact code and unchanged database, and REVISION_CONFLICT for every Expected operation
- [x] `cargo test -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked business::crm` pass

---

### TASK-21 — Service catalogue, units and conversion ratios service

**Wave**: 14
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-17
**Spec refs**: FR-05, FR-06, FR-07, FR-34, FR-36, FR-37
**Files in scope**: `crates/application/src/catalog.rs`, `crates/backend-local/src/business/catalog.rs`
**Agent**: rust-engineer
**Tech context**: application use cases + composition

**Description**:
Service groups, services, units, ratios, with archive/unarchive; unit and ratio writes are sensitive (plan, confirm, `OpenItemsReferencing`), keyed where the registry says.

**Test to write first** (TDD):
```
Self and transitive group cycles -> HierarchyCycle; ratio zero, negative, >10 decimals or from = to refused; duplicate active unit name or ratio -> DuplicateName/DuplicateActiveRatio, also on unarchive; unit.create without flag -> ConfirmationRequired; stale token -> PlanStale; keyed confirm retry replays.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every operation has one success test (response and one audit row for mutations, none for reads), one error test with exact code and unchanged database, and REVISION_CONFLICT for every Expected operation
- [x] `cargo test -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked business::catalog` pass

---

### TASK-22 — Price service, resolution, preview and snapshot

**Wave**: 14
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-17
**Spec refs**: FR-08, FR-09, FR-10, FR-11, FR-12, FR-13, FR-34
**Files in scope**: `crates/application/src/pricing.rs`, `crates/backend-local/src/business/pricing.rs`
**Agent**: rust-engineer
**Tech context**: application use cases + composition

**Description**:
General and client prices, copy_to_client, resolve, preview_item, and the shared `pricing::snapshot(tx, client, currency, &ItemPricing)` with job-scope minimum fee (OQ-26). Client prices are refused for archived references.

**Test to write first** (TDD):
```
Client then general then None (other unit/currency -> None, never zero); per-unit/flat/free/manual record price_source; quantity xor conversion, wrong ratio target -> UnitMismatch, ratio and source quantity captured; minimum raises EUR 10 to 30 with minimum_fee_applied, not at 30, other currency, invoice scope, flat or free; second active key -> DuplicateActivePrice; copy is atomic when one source fails.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every operation has one success test (response and one audit row for mutations, none for reads), one error test with exact code and unchanged database, and REVISION_CONFLICT for every Expected operation
- [x] `cargo test -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked business::pricing` pass

---

### TASK-23 — Workflow mode rules, settings and special statuses

**Wave**: 14
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-18
**Spec refs**: FR-14, FR-15, FR-17, FR-25
**Files in scope**: `crates/application/src/work_rules.rs`, `crates/application/src/settings.rs`, `crates/backend-local/src/business/settings.rs`
**Agent**: rust-engineer
**Tech context**: application use cases + composition

**Description**:
Pure mode and same-client rules (§5.1.7 Mode, Same client) as public functions for Projects, Jobs and Quotes; `workflow.get/set`, special status list/define/update/archive (GUI only, AD-09). Assigning a status whose `applies_to` excludes the record is a field validation error (orchestrator resolution).

**Test to write first** (TDD):
```
Table over 3 modes x {create project, job with/without project, attach, move, detach, convert to each target} -> allowed or exact Mode* rule; other-client project/contact -> ClientMismatch; duplicate active status name -> DuplicateName; mode change changes no existing row; CLI/MCP workflow.set denied.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every operation has one success test (response and one audit row for mutations, none for reads), one error test with exact code and unchanged database, and REVISION_CONFLICT for every Expected operation
- [x] `cargo test -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked business::settings` pass

---

### TASK-24 — Project service and lifecycle

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-23, TASK-22, TASK-20
**Spec refs**: FR-22, FR-24, FR-25, FR-16, FR-34
**Files in scope**: `crates/application/src/projects.rs`, `crates/backend-local/src/business/projects.rs`
**Agent**: rust-engineer
**Tech context**: application use cases + composition

**Description**:
Project list/get/create/update/complete/reopen/cancel with PJ codes.

**Test to write first** (TDD):
```
Create allowed only in Project/Mixed; update and lifecycle ignore mode; deadline before start -> DateOrder; repeat complete or reopen of open -> InvalidTransition; cancel of completed -> InvalidTransition (OQ-34); cancelled refuses update -> RecordCancelled; cancel needs plan and confirm; codes unique and increasing across rolled-back creates (property).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every operation has one success test (response and one audit row for mutations, none for reads), one error test with exact code and unchanged database, and REVISION_CONFLICT for every Expected operation
- [x] `cargo test -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked business::projects` pass

---

### TASK-25 — Job service, lifecycle, reassignment and legacy rows

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-23, TASK-22, TASK-20
**Spec refs**: FR-13, FR-15, FR-16, FR-17, FR-23, FR-24, FR-10, FR-05
**Files in scope**: `crates/application/src/work.rs`, `crates/backend-local/src/business/work.rs`
**Agent**: rust-engineer
**Tech context**: application use cases + composition

**Description**:
Job list/get/create/update/complete/reopen/reassign/cancel using `pricing::snapshot` and `work_rules`; membership change record and audit detail attach/detach/move; legacy pricing (OQ-30), unknown codes as needs-review.

**Test to write first** (TDD):
```
Mode and same-client rules on create and reassign; prospect -> ProspectNotAllowed; archived reference -> ArchivedReference; `pricing: None` keeps snapshot bytes; lifecycle as OQ-34; v3-rows job reads price_source=legacy with exact rate, Keep patch preserves raw bytes, first pricing edit writes full snapshot and unit_price_minor=0; unknown currency pricing edit -> NEEDS_REVIEW_READ_ONLY; verbatim CRLF/emoji/RTL notes.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every operation has one success test (response and one audit row for mutations, none for reads), one error test with exact code and unchanged database, and REVISION_CONFLICT for every Expected operation
- [x] `cargo test -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked business::work` pass

---

### TASK-26 — CLI core: modules, arguments, exit codes, output formats, command skeletons

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-30, FR-31, FR-32, FR-33, FR-34, FR-35, FR-36
**Files in scope**: `apps/cli/` (`Cargo.toml`, `src/{main,args,exit,output}.rs`, `src/commands/{mod,clients,contacts,history,catalog,prices,work,quotes,demo}.rs`, `tests/cli_process.rs`, `tests/support/`)
**Agent**: rust-engineer
**Tech context**: clap CLI adapter

**Description**:
§5.1.9 and §5.1.2. `run<B: BusinessBackend>`; declare every subcommand with its `const OP` and options; handlers in the six aggregate files return `Unsupported`. json/csv/table output with dotted keys; one JSON error line on stderr; `DATASET_NOT_INITIALIZED` exits 1 (REG-6, OQ-25). No `--profile` or path option.

**Test to write first** (TDD):
```
Declared OPs == OperationId::ALL with cli != Hidden; every error -> its exit code; --input >1 MiB, unreadable, ill-typed or unknown field -> exit 2; --dry-run with --confirm -> 2; CSV escapes delimiter, quote, newline; real binary with --profile exits 2; mock unsupported -> 10.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wordlegger-cli --locked` passes
- [x] `python3 tests/check_architecture.py` passes

---

### TASK-27 — GUI base: design tokens, translation fragments, draft forms and regional input

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-41, FR-42, FR-43, NFR-05, NFR-06
**Files in scope**: `crates/design-system/`, `apps/gui/src/i18n/`, `apps/gui/src/forms/{mod,draft,input}.rs`, `apps/gui/src/main.rs` (mod lines), `locales/` (loader layout, README), `.github/workflows/ci.yml` (msgfmt over fragments)
**Agent**: rust-engineer
**Tech context**: egui/eframe, gettext

**Description**:
Canon §2.2-2.4 token constants (no dependencies); loader merging `locales/<lang>/LC_MESSAGES/fragments/<feature>.po` under one domain, with templates `locales/fragments/<feature>.pot`, so each feature owns its own files; `Draft<T>` with dirty tracking, field errors, one save in flight; regional decimal/date input via `wl_backend_api::input`.

**Test to write first** (TDD):
```
Duplicate msgctxt+msgid across fragments, a missing it/en entry or placeholder mismatch fails the parity test; failed save keeps every entry and dirty state; second submit while in flight is ignored; `1.5` under it -> field error, never reinterpreted; token pairs meet 4.5:1 text and 3:1 non-text contrast.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wordlegger -p wl-design-system --locked` passes
- [x] msgfmt --check passes for every catalog and fragment
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-28 — Quote service: items, decide, clone, atomic conversion

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-24, TASK-25
**Spec refs**: FR-18, FR-19, FR-20, FR-21
**Files in scope**: `crates/application/src/quotes.rs`, `crates/backend-local/src/business/quotes.rs`
**Agent**: rust-engineer
**Tech context**: application use cases + composition

**Description**:
Quote list/get/create/update/decide/clone/convert with QT codes, up to 200 items, byte-for-byte snapshot copy on conversion, `origin_quote_item_id`. Accepted unconverted quote may return to Received; converted -> InvalidTransition (OQ-34). Archived price/unit/ratio do not block clone or convert; archived client/contact/service do (OQ-39).

**Test to write first** (TDD):
```
Total equals item sum at 0/1/200, 201 refused; omitted ids removed, order kept; accepted items -> QuoteNotEditable; QuoteNotAccepted, QuoteEmpty, prospect -> ProspectNotAllowed, mode-forbidden target; second convert -> QuoteAlreadyConverted, same key replays ids; failure on item 2 or code allocation leaves no project, job, code or audit row; answered before requested -> DateOrder.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every operation has one success test (response and one audit row for mutations, none for reads), one error test with exact code and unchanged database, and REVISION_CONFLICT for every Expected operation
- [x] `cargo test -p wl-application --locked` and `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked business::quotes` pass

---

### TASK-29 — GUI shell, shared widgets, nested worker and feature stubs

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-27
**Spec refs**: FR-41, FR-42, NFR-05
**Files in scope**: `apps/gui/src/{main,app,main_view,messages,worker}.rs`, `apps/gui/src/shell/`, `apps/gui/src/widgets/`, `apps/gui/src/forms/{mod,pricing_editor}.rs` (stub), `apps/gui/src/features/{mod,clients,catalog,prices,projects,jobs,quotes,settings}/` (stubs), `apps/gui/Cargo.toml`, `locales/**/fragments/{shell,clients,catalog,prices,projects,jobs,quotes,settings}.po[t]`
**Agent**: rust-engineer
**Tech context**: egui/eframe

**Description**:
C01 window, C04 module navigation, route stack, V43 guard; widgets C19, C20, C21, C26-C32, C38-C43, C47/C48/C74, C51, C53, C81; `Command::<Feature>(..)`/`Event` variants with `RequestTag{view,seq}`; each feature has `{model,view,worker}.rs` stubs wired into navigation and worker so feature tasks edit only their own folder and fragments. C20 has no "Now" shortcut (OQ-24, CANON GAP).

**Test to write first** (TDD):
```
Dirty form + navigate/close/retry/restore -> V43 with Keep editing focused; stale RequestTag reply dropped; error event never becomes empty state; epoch change drops cached pages and keeps drafts; no-data and no-matches C47 variants distinct.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wordlegger --locked` passes
- [x] Keyboard reaches every shell and widget control with a name/role
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-30 — CLI commands: clients, contacts, history

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-26, TASK-20
**Spec refs**: FR-30, FR-31, FR-32, FR-34
**Files in scope**: `apps/cli/src/commands/{clients,contacts,history}.rs`, `apps/cli/tests/cli_crm.rs`
**Agent**: rust-engineer
**Tech context**: clap CLI adapter

**Description**:
Replace the skeleton handlers: parse, one typed backend call, render. No rules or arithmetic in the adapter. Process tests in the new test file use `WORDLEGGER_DEV_PROFILE` on a synthetic profile.

**Test to write first** (TDD):
```
create with --input then show returns equal JSON; list --kind/--search/--limit/--cursor; archive without flag exit 9, --dry-run then --confirm exit 0; stale --expected-revision exit 6; Read-only mode write exit 3; unknown id exit 4; csv and table share dotted keys.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Each noun has one success and one failure on the real binary; empty stdout and one JSON stderr line on failure
- [x] `cargo test -p wordlegger-cli --locked` passes

---

### TASK-31 — CLI commands: catalogue and prices

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-26, TASK-21, TASK-22
**Spec refs**: FR-30, FR-31, FR-32, FR-34, FR-35
**Files in scope**: `apps/cli/src/commands/{catalog,prices}.rs`, `apps/cli/tests/cli_pricing.rs`
**Agent**: rust-engineer
**Tech context**: clap CLI adapter

**Description**:
Replace the skeleton handlers: parse, one typed backend call, render. No rules or arithmetic in the adapter. Process tests in the new test file use `WORDLEGGER_DEV_PROFILE` on a synthetic profile.

**Test to write first** (TDD):
```
unit and price create via dry-run/confirm; wrong token exit 6; duplicate key exit 5 with reason; prices resolve reports source; preview total 85.00 for 1000 x 0.085; idempotent retry returns same id.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Each noun has one success and one failure on the real binary; empty stdout and one JSON stderr line on failure
- [x] `cargo test -p wordlegger-cli --locked` passes

---

### TASK-32 — CLI commands: workflow, special statuses, projects, jobs

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-26, TASK-24, TASK-25
**Spec refs**: FR-30, FR-32, FR-34, FR-36
**Files in scope**: `apps/cli/src/commands/work.rs`, `apps/cli/tests/cli_work.rs`
**Agent**: rust-engineer
**Tech context**: clap CLI adapter

**Description**:
Replace the skeleton handlers: parse, one typed backend call, render. No rules or arithmetic in the adapter. Process tests in the new test file use `WORDLEGGER_DEV_PROFILE` on a synthetic profile.

**Test to write first** (TDD):
```
jobs create/show/list with --client/--project/--independent/--status; reassign, complete, reopen; cancel needs plan; mode violation exit 5 reason MODE_*; `workflow set` does not exist (exit 2).
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Each noun has one success and one failure on the real binary; empty stdout and one JSON stderr line on failure
- [x] `cargo test -p wordlegger-cli --locked` passes

---

### TASK-33 — CLI commands: quotes

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-26, TASK-28
**Spec refs**: FR-30, FR-32, FR-35
**Files in scope**: `apps/cli/src/commands/quotes.rs`, `apps/cli/tests/cli_quotes.rs`
**Agent**: rust-engineer
**Tech context**: clap CLI adapter

**Description**:
Replace the skeleton handlers: parse, one typed backend call, render. No rules or arithmetic in the adapter. Process tests in the new test file use `WORDLEGGER_DEV_PROFILE` on a synthetic profile.

**Test to write first** (TDD):
```
create, accept, convert with --idempotency-key twice returns the same ids; convert without key on converted quote exit 5; reject, clone; missing id exit 4.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Each noun has one success and one failure on the real binary; empty stdout and one JSON stderr line on failure
- [x] `cargo test -p wordlegger-cli --locked` passes

---

### TASK-34 — GUI: clients, contacts, marketing history

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-29, TASK-20
**Spec refs**: FR-41, FR-42, FR-01, FR-02, FR-03, FR-04, FR-05
**Files in scope**: `apps/gui/src/features/clients/`, `locales/**/fragments/clients.po[t]`
**Agent**: rust-engineer
**Tech context**: egui/eframe

**Description**:
V05-V09, V52, V57, V58, V78, V92, V94 (basic form). Model, view (returns intents) and worker only; no backend call, rule or total computed in view code; errors beside fields; `labelled_by` on every field; safe action focused first.

**Test to write first** (TDD):
```
Save failure keeps draft; conflict -> V73/C53; second primary selection moves primary; convert review and archive use C51; archived shown as C43 text.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Draft, stale-reply and keyboard tests for every action; it and en catalog entries complete
- [x] `cargo test -p wordlegger --locked` passes
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-35 — GUI: catalogue, units, prices and the shared pricing editor

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-29, TASK-21, TASK-22
**Spec refs**: FR-41, FR-42, FR-43, FR-06, FR-07, FR-08, FR-09, FR-10
**Files in scope**: `apps/gui/src/features/catalog/`, `locales/**/fragments/catalog.po[t]`, `apps/gui/src/features/prices/`, `locales/**/fragments/prices.po[t]`, `apps/gui/src/forms/pricing_editor.rs`
**Agent**: rust-engineer
**Tech context**: egui/eframe

**Description**:
V10, V11, V33, V34, V41, V59; pricing editor (C21, C22, C32) showing totals from `preview_item` only, for jobs and quotes. Model, view (returns intents) and worker only; no backend call, rule or total computed in view code; errors beside fields; `labelled_by` on every field; safe action focused first.

**Test to write first** (TDD):
```
Confirm ops go through C51 with Owner(UserConfirmed); no-price result shown per C22, not zero; it input `0,0855` sends canonical `0.0855`; stale preview reply ignored.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Draft, stale-reply and keyboard tests for every action; it and en catalog entries complete
- [x] `cargo test -p wordlegger --locked` passes
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-36 — GUI: workflow mode, membership and special statuses

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-29, TASK-23
**Spec refs**: FR-41, FR-14, FR-25
**Files in scope**: `apps/gui/src/features/settings/`, `locales/**/fragments/settings.po[t]`
**Agent**: rust-engineer
**Tech context**: egui/eframe

**Description**:
V35, V75, V137; C81 selection is a draft until Apply; six named colours always shown with text (CANON GAP V137). Model, view (returns intents) and worker only; no backend call, rule or total computed in view code; errors beside fields; `labelled_by` on every field; safe action focused first.

**Test to write first** (TDD):
```
Selecting a mode changes nothing until Apply; V75 shows counts; duplicate status name shown beside field.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Draft, stale-reply and keyboard tests for every action; it and en catalog entries complete
- [x] `cargo test -p wordlegger --locked` passes
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-37 — GUI: projects

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-29, TASK-24
**Spec refs**: FR-41, FR-42, FR-22, FR-24, FR-16
**Files in scope**: `apps/gui/src/features/projects/`, `locales/**/fragments/projects.po[t]`
**Agent**: rust-engineer
**Tech context**: egui/eframe

**Description**:
V12-V14, V60. Model, view (returns intents) and worker only; no backend call, rule or total computed in view code; errors beside fields; `labelled_by` on every field; safe action focused first.

**Test to write first** (TDD):
```
Lifecycle actions enabled by status; cancel uses C51; dates entered in regional format are sent canonical; deadline error beside field.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Draft, stale-reply and keyboard tests for every action; it and en catalog entries complete
- [x] `cargo test -p wordlegger --locked` passes
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-38 — GUI: jobs and reassignment

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-29, TASK-25, TASK-35, TASK-24
**Spec refs**: FR-41, FR-42, FR-43, FR-15, FR-17, FR-23, FR-24
**Files in scope**: `apps/gui/src/features/jobs/`, `locales/**/fragments/jobs.po[t]`
**Agent**: rust-engineer
**Tech context**: egui/eframe

**Description**:
V01-V04, V109 using the pricing editor; pickers list only the job client records; V75 rule beside Project. Model, view (returns intents) and worker only; no backend call, rule or total computed in view code; errors beside fields; `labelled_by` on every field; safe action focused first.

**Test to write first** (TDD):
```
Keyboard-only job creation in each of the three modes; mode error keeps draft; editing notes sends `pricing: None`; legacy and needs-review rows read-only with C43.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Draft, stale-reply and keyboard tests for every action; it and en catalog entries complete
- [x] `cargo test -p wordlegger --locked` passes
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-39 — GUI: quotes, items and conversion

**Wave**: 19
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-29, TASK-28, TASK-38
**Spec refs**: FR-41, FR-42, FR-18, FR-19, FR-20, FR-21
**Files in scope**: `apps/gui/src/features/quotes/`, `locales/**/fragments/quotes.po[t]`
**Agent**: rust-engineer
**Tech context**: egui/eframe

**Description**:
V15-V17, V61, V62, V74. Model, view (returns intents) and worker only; no backend call, rule or total computed in view code; errors beside fields; `labelled_by` on every field; safe action focused first.

**Test to write first** (TDD):
```
Items read-only after accept; V74 preview commits nothing before confirm; double activation sends one convert; converted state shown.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Draft, stale-reply and keyboard tests for every action; it and en catalog entries complete
- [x] `cargo test -p wordlegger --locked` passes
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-40 — Nine-mode matrix, operation samples and mock conformance (MC-02)

**Wave**: 19
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-28, TASK-30, TASK-31, TASK-32, TASK-33
**Spec refs**: FR-27, FR-28, FR-26, FR-32, FR-33
**Files in scope**: `crates/backend-local/tests/{mode_matrix,conformance}.rs`, `crates/backend-local/tests/support/{samples,profile}.rs`
**Agent**: rust-engineer
**Tech context**: integration tests

**Description**:
One sample request per OperationId (exhaustive match, success and error case); 9 CLI x MCP mode pairs x every operation x both callers (AUTH-T01); field allowlist; check order 3,2,4,6,9,5 (OQ-38); AUTH-T07 conformance on MockBackend and LocalBackend; paging over every list.

**Test to write first** (TDD):
```
Outcome equals §5.1.1 exposure for the caller mode only; denials leave database, audit and profile unchanged; MCP client.create/update with each FIN field denied; conformance cases give identical results; empty lists `{rows: [], next: null}`.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked --test mode_matrix --test conformance` passes

---

### TASK-41 — AUTH-T02 to T06 and concurrency tests

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-40
**Spec refs**: FR-29, FR-21, FR-36, FR-28
**Files in scope**: `crates/backend-local/tests/{access_m3,concurrency_m3}.rs`
**Agent**: rust-engineer
**Tech context**: multi-process tests

**Description**:
Child-process guard holders, kills, revocation under load, read-only connection, restriction during max-page read and 200-item conversion, two-process update and concurrent conversion, real CLI no-side-effect check. Large-export, file-operation and Windows/Flatpak cases are not run and must be reported so (OQ-40).

**Test to write first** (TDD):
```
GUI restriction returns only after commit or rollback and the next call exits 3; no commit after acknowledged restriction; killed holder leaves no partial rows or codes; concurrent conversion over many iterations yields exactly one job set; Disabled/absent/corrupt profile and held maintenance lock -> exit 3 with identical filesystem snapshot.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked --test access_m3 --test concurrency_m3` passes three consecutive times

---

### TASK-42 — MC-01 and MC-03 end to end, mode switching, restore with old state

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-40, TASK-39
**Spec refs**: FR-30, FR-13, FR-14, FR-16, FR-17, FR-37, FR-39, FR-41
**Files in scope**: `crates/backend-local/tests/{m3_mc01,m3_invariants}.rs`
**Agent**: rust-engineer
**Tech context**: end-to-end tests

**Description**:
MC-01: create through GuiBackend, verify with the real CLI binary. MC-03 immutability. WF-T01-T03 (except M4 invoicing). Audit and restore behaviour.

**Test to write first** (TDD):
```
Price snapshot, notes, timeline, client, project, contact, totals equal in each mode, forbidden creation refused identically; after price/unit/ratio/currency/minimum changes all job and quote_item pricing columns byte-identical; audit rows carry identifiers only; restore warns of unbacked business writes, old revisions -> REVISION_CONFLICT, old tokens -> PLAN_STALE.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo build -p wordlegger-cli --locked` then `WL_ALLOW_MISSING_AGE=1 cargo test -p wl-backend-local --locked --test m3_mc01 --test m3_invariants` passes

---

### TASK-43 — Headless GUI acceptance: keyboard, accessibility, scaling, language

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-34, TASK-35, TASK-36, TASK-37, TASK-38, TASK-39
**Spec refs**: FR-41, FR-42, FR-43, NFR-05, NFR-06
**Files in scope**: `apps/gui/src/acceptance_tests.rs`, `apps/gui/src/main.rs` (mod line); fixes anywhere under `apps/gui/src/` (only GUI task in this wave)
**Agent**: rust-engineer
**Tech context**: egui headless ctx.run harness

**Description**:
No new test crate (AD-13). Record screen-reader and visual sessions as not run unless performed (OQ-40).

**Test to write first** (TDD):
```
For every M3 view at 900x640 and 200% in it and en: ordered visible focus, every control has AccessKit name/role/value, no clipped widget; keyboard-only job creation in each mode; V43 on navigation, close, retry, restore; identical amounts in both languages.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wordlegger --locked` passes
- [x] List of checks not run is in the task report
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-44 — NFR-01 measurement on a 100k-job fixture

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-06, TASK-40
**Spec refs**: NFR-01, FR-33
**Files in scope**: `crates/backend-local/tests/nfr01_m3.rs`
**Agent**: rust-engineer
**Tech context**: release-mode performance test

**Description**:
Ignored release test. If a threshold fails, report the numbers to the orchestrator; do not add indexes or change code here.

**Test to write first** (TDD):
```
Over >=100 runs: first list page p95 <= 500 ms, detail p95 <= 150 ms, no page above 500 rows; print dataset size, hardware and git SHA.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `cargo test -p wl-backend-local --release --locked --test nfr01_m3 -- --ignored` run and its output recorded

---

### TASK-45 — Traceability matrix, architecture doc and full verification

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-41, TASK-42, TASK-43, TASK-44
**Spec refs**: NFR-07, NFR-01, NFR-05, NFR-06
**Files in scope**: `docs/traceability/`, `docs/ARCHITECTURE.md`
**Agent**: rust-engineer
**Tech context**: traceability contract

**Description**:
Record M3 rows (FR-CRM, FR-PRICE, FR-WF, FR-ARCH-01/02, FR-ACCESS, FR-CLI, NFRs, AUTH-T) with real test names, commands, results and blockers; uncommitted results stay `unrecorded` and not PASS; document contract, registry and schema 4. Code failures are reported, not fixed here.

**Test to write first** (TDD):
```
`python3 tests/check_traceability.py` fails if any cited rust test is missing from `cargo test -- --list`; it passes after the update.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] cargo fmt --check; cargo clippy --locked --all-targets -- -D warnings; WL_ALLOW_MISSING_AGE=1 cargo test --locked --workspace (state that age-dependent tests were not run)
- [ ] python3 tests/check_architecture.py; python3 tests/check_traceability.py; python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py; python3 tests/test_package_sources.py

---

### TASK-46 — Update docs/recovery/recovery.en.md §4-check-the-database (and embedded copy)

**Wave**: 22
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-45
**Spec refs**: §6.3 (serves FR-40)
**Files in scope**: `docs/recovery/recovery.en.md`, `apps/gui/recovery/recovery.en.md`
**Agent**: rust-engineer
**Tech context**: recovery guide, sqlite3 commands (en)

**Description**:
Both "4. Check the database" sections (Windows and Linux) cover the new tables and `*_minor` columns and say which command set fits a schema-3 and which a schema-4 archive (manifest `schema_version`).

**Acceptance criteria**:
- [ ] The file at `docs/recovery/recovery.en.md` reflects the change per the summary; verify by reading it; the embedded copy is byte-identical
- [ ] Documented count and sum commands run with `sqlite3` against a schema-3 and a schema-4 export match `manifest.json`; `cargo test -p wordlegger --locked recovery_guide` passes

---

### TASK-47 — Update docs/recovery/recovery.it.md §4-controllare-il-database (and embedded copy)

**Wave**: 22
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-45
**Spec refs**: §6.3 (serves FR-40)
**Files in scope**: `docs/recovery/recovery.it.md`, `apps/gui/recovery/recovery.it.md`
**Agent**: rust-engineer
**Tech context**: recovery guide, sqlite3 commands (it)

**Description**:
Come per la guida inglese: i comandi di conteggio e somma includono le nuove tabelle e colonne `*_minor` e distinguono gli archivi di schema 3 e 4.

**Acceptance criteria**:
- [ ] The file at `docs/recovery/recovery.it.md` reflects the change per the summary; verify by reading it; the embedded copy is byte-identical
- [ ] Documented count and sum commands run with `sqlite3` against a schema-3 and a schema-4 export match `manifest.json`; `cargo test -p wordlegger --locked recovery_guide` passes

---

## 5. Conformance Rules

1. No task in wave N+1 may start before all tasks in wave N are `[x]`.
2. Any work not in this plan must be added to section 6 before it starts.
3. A task is complete only when all its acceptance criteria are checked.
4. Deviations are logged in section 6 before the deviating work begins.
5. Implementers must not act on assessment findings, tech debt, or code quality issues that are not listed in their task's spec refs and acceptance criteria.
6. Implementers must not modify files outside their task's "Files in scope" list. A defect found outside it is reported to the orchestrator, which adds a fix task in section 6.
7. One shared working tree and one cargo target directory, no worktrees: no `git stash`, `checkout`, `restore`, `reset` or `clean`; no `cargo clean`; no workspace-wide `cargo fmt` during a parallel wave (run `rustfmt --edition 2024` on owned files only, matching the workspace edition).
8. In a parallel wave, keep your own modules compiling at every save. A build error in a file outside your scope is another task in progress: wait and re-run, never edit it.
9. Verification uses scoped cargo commands with `--locked`. `age` is not installed here: set `WL_ALLOW_MISSING_AGE=1` for backend-local and workspace tests and report that those checks did not run. Never report unexecuted checks (Windows, Flatpak, CI, screen reader) as passed.
10. After each wave the orchestrator runs `cargo build --workspace --locked` and the scoped tests of that wave. After waves that change shared contracts (4, 6, 9, 10, 12) it runs `cargo test --locked` for the whole workspace.
11. Final gate, after the last wave: `cargo fmt --check`; `cargo clippy --locked --all-targets -- -D warnings`; `cargo test --locked` (workspace); `python3 tests/check_architecture.py`; `python3 tests/check_traceability.py`; `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py`; `python3 tests/test_package_sources.py`.
12. Synthetic data only. Do not rename tests cited in `docs/traceability`. No new external crates or workspace crates (AD-13). No `unwrap` on user input. Never edit migrations 0001–0003, and after TASK-05 change 0004 only through a section 6 entry (its checksum and fingerprint are pinned).
13. Wave 22 (Help docs update) tasks are **advisory**. The plan may be marked complete even if these tasks remain unchecked. They exist to record what user-facing documentation needs updating; if the operator decides to defer the help-update, they mark the wave as `[deferred]` rather than `[x]`. Help-update task failure does NOT block plan completion.

---

## 6. Plan Changes

- 2026-12-12 — TASK-52 (fix, wave 22, orchestrator): recovery test appended its own schema-4 SQL although TASK-46/47 added it to the guides, double counting; duplicate removed from crates/backend-local/tests/recovery.rs, so the test now runs only the guide's commands.

- 2026-12-12 — TASK-50 (fix, after wave 21, rust-engineer): final-gate failures and defects found by waves 17-21: clippy (`unused unsupported` in apps/cli/src/commands/mod.rs, concurrency_m3.rs lint, unused `anyhow`), `tests/test_package_sources.py` (v3-rows.sql not staged), ConfirmationRequired must precede field validation (spec 5.1.2), request unit prices such as "0.10" must be normalized (spec 5.1), flaky lock test helper.
- 2026-12-12 — TASK-51 (fix, after wave 21, rust-engineer): FR-25 (Must) gap: the GUI job form and record cannot show or assign special statuses.

- 2026-12-12 — TASK-49 (fix, after wave 15, rust-engineer): TASK-25 left `reassign_job` returning `Unsupported` because the membership change record needs the audit row's sequence number, which `UseCase::write` creates after the work closure. Extends scope to `crates/application/src/runner.rs`. Also make the two placeholder tests in `backend-local/src/business/mod.rs` independent of which operations are unimplemented.

- 2026-12-12 — TASK-48 (fix, after wave 14, rust-engineer): the two `Unsupported` tests in `crates/backend-local/src/business/mod.rs` name operations wave 14 implemented; point them at still-unimplemented ones. Also reproduce and fix a suspected paging defect: a long accented sort key at a page boundary overflows the 512-byte cursor (`crates/application/src/query.rs`, `crates/backend-api/src/query.rs`).

- 2026-12-12 | TASK-46, TASK-47 | changed | `technical-writer`, the canonical help-doc specialist, is not deployed in `.claude/agents/`; `rust-engineer` is assigned explicitly because the guides are embedded in the GUI and checked by Rust tests
- 2026-12-12 | TASK-46, TASK-47 | changed | [fallback] `AGENTS.md` declares no `help-root`; the `docs/help/` fallback does not exist, so the tasks use the paths named in spec §6.3 (OQ-32), each covering its embedded copy
- 2026-12-12 | TASK-03 | changed | `UnitPrice` and `price_item` move from slice S1 Pricing to the domain task, so the pricing service only consumes them
- 2026-12-12 | TASK-05, TASK-06 | changed | `GENERATOR_VERSION = 2` lands with migration 0004; rows for new tables follow in TASK-06 with regenerated hashes
- 2026-12-12 | TASK-21, TASK-24 | added | modules `application/catalog.rs` and `application/projects.rs` (with matching `backend-local/business` files) split the pricing and work slices into single-agent tasks
- 2026-12-12 | TASK-27, TASK-29 | changed | translation templates are also per feature (`locales/fragments/<feature>.pot`), so parallel GUI tasks share no catalog file
- 2026-12-12 | TASK-16..TASK-25, TASK-30..TASK-38 | changed | parallel tasks edit the same crate only in separately stubbed files (created by TASK-12, TASK-15, TASK-26, TASK-29)
