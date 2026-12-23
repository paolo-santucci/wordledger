> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-PLAN] WordLedger M2: persistence, exact money, fixtures, backup and migration safety

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_plan: docs/plans/lp-20261207-wordledger-mvp-plan.md
parent_milestone: 2
```

**Date**: 2026-12-12
**Author**: sp-planner
**Status**: archived
**Archived-date**: 2026-12-12
**Spec ref**: `docs/specs/sp-20261212-wordledger-m2-foundation-safety-spec.md`

---

## 1. Context

Implements LP milestone 2 (MC-01..03) as specified in the SP spec; FR and NFR numbers below are the **spec's** IDs (its §2 and §3 map them to parent IDs), and every § reference without a prefix is a spec section. Three tranches, strictly ordered: **(a)** TASK-01..14 (waves 1-10), **(b)** TASK-15..19 (waves 11-14), **(c)** TASK-20..33 (waves 15-22). Each ends with the gate of §5 rule 7, after which the orchestrator commits. Before wave 1 the orchestrator commits pending M1 work by explicit paths (`.claude/`, `.opencode/`, `.agents-*` are never added) and confirms the M2 branch (currently `claude/m2-foundation-safety`); after the tranche (c) gate it pushes and opens a draft PR, never merged. Assessment inputs: `docs/specs/sp-20261212-wordledger-m2-foundation-safety-assessment/consolidated-inputs.md`; its debt (EV-C1, EV-C2, initialize-on-open, lock design) is scheduled first. Spec §6.2 and §6.3 are absent, so there is no help-update wave.

> ⚠️ **Spec gaps** (planner resolutions; change them through §6)
> - **G1** §5.1.3 uses `FixtureBatch` and `KnownValueProbe` in an application port while `wl-fixtures` may depend only on `wl-domain` (§5.4): both types go in `wl-domain`.
> - **G2** §5.1.5 asks for Unicode NFC duplicate detection but §5.4 allows no normalization crate. The archive layout allows only ASCII names, so non-ASCII entry names are rejected `UnsafePath` and duplicates are compared ASCII-case-folded.
> - **G3** §4.1 puts copy-aside in `wl-platform`, whose allowlist has no hashing or JSON, and §5.1.3 has no copy-aside port: it is `DatasetFiles::copy_aside` in `wl-persistence`.
> - **G4** The §5.1.3 port lists do not cover destinations, protection snapshots, staged-restore rows or dataset state changes: the implementing task adds those methods and logs them in §6.
> - **G5** Spec approval is pending and OQ-01..18, OQ-26 and OQ-45 remain `[ASSUMED]`; the plan follows them as written.
> - **G6** FR-16 is tagged tranche (b), but `SUPPORTED_SCHEMA = 3` needs `0003_core_audit.sql` in tranche (a): the SQL ships in TASK-08, record operations and their tests in TASK-17.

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
    T01 --> T03
    T01 --> T04
    T03 --> T05
    T05 --> T06
    T06 --> T07
    T04 --> T07
    T07 --> T08
    T07 --> T09
    T08 --> T10
    T10 --> T11
    T09 --> T12
    T11 --> T12
    T12 --> T13
    T12 --> T14
    T13 --> T15
    T14 --> T15
    T15 --> T16
    T15 --> T17
    T16 --> T18
    T17 --> T18
    T18 --> T19
    T19 --> T20
    T20 --> T21
    T13 --> T22
    T20 --> T22
    T20 --> T23
    T20 --> T24
    T20 --> T25
    T21 --> T26
    T23 --> T27
    T24 --> T27
    T25 --> T27
    T26 --> T27
    T27 --> T28
    T22 --> T29
    T27 --> T29
    T28 --> T30
    T29 --> T30
    T28 --> T31
    T22 --> T32
    T31 --> T32
    T29 --> T33
    T30 --> T33
    T32 --> T33
```

---

## 3. Execution Waves

### Wave 1 — (a) assessment debt and environment

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-01 | EV-C1: application behind a repository port (debt first) | ✓ | — |
| TASK-02 | Container, CI and repository hygiene for M2 | ✓ | — |

### Wave 2 — (a) money and architecture rules

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-03 | Exact money, decimals, rounding and FX in `wl-domain` | ✓ | TASK-01 |
| TASK-04 | EV-C2: third-party dependency and source rules | ✓ | TASK-01 |

### Wave 3 — (a) domain types

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-05 | Domain time, identity, unknown values and summaries | — | TASK-03 |

### Wave 4 — (a) error and admin contracts

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-06 | Closed error set, admin contracts and adapter mapping | — | TASK-05 |

### Wave 5 — (a) ports

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-07 | Application ports, DatasetService and revision encoding | — | TASK-06, TASK-04 |

### Wave 6 — (a) migrations and platform

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-08 | Migration chain, create/migrate, connections and audit table | ✓ | TASK-07 |
| TASK-09 | Profile layout, maintenance/dataset locks, clock and ids | ✓ | TASK-07 |

### Wave 7 — (a) inspection and snapshot

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-10 | Non-mutating inspection and Backup-API snapshot | — | TASK-08 |

### Wave 8 — (a) registry and audit

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-11 | `profile.sqlite` catalog and transactional demo/audit | — | TASK-10 |

### Wave 9 — (a) composition

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-12 | Composition: startup, create, upgrade, adoption, lock order | — | TASK-09, TASK-11 |

### Wave 10 — (a) GUI states and fault suites — GATE A, commit

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-13 | GUI: startup states, create and upgrade confirmation | ✓ | TASK-12 |
| TASK-14 | Tranche (a) fault, lock and refusal suites | ✓ | TASK-12 |

### Wave 11 — (b) contracts and skeletons

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-15 | Tranche (b) contracts and crate skeletons | — | TASK-13, TASK-14 |

### Wave 12 — (b) generator and records

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-16 | Deterministic fixture generator | ✓ | TASK-15 |
| TASK-17 | Core records: code allocation, summary, bulk load | ✓ | TASK-15 |

### Wave 13 — (b) diagnostics backend

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-18 | Diagnostics backend: seed, check, info, benchmark | — | TASK-16, TASK-17 |

### Wave 14 — (b) diagnostics CLI — GATE B, commit

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-19 | `wordledger-diagnostics` CLI: seed, check, info, benchmark | — | TASK-18 |

### Wave 15 — (c) contracts and settings catalog

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-20 | Tranche (c) contracts, ports, dependencies and settings catalog | — | TASK-19 |

### Wave 16 — (c) independent implementations

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-21 | Archive codec: deterministic ZIP, manifest, age | ✓ | TASK-20 |
| TASK-22 | it/en gettext catalogs and recovery guides | ✓ | TASK-13, TASK-20 |
| TASK-23 | Export and staged-database verification | ✓ | TASK-20 |
| TASK-24 | Path policy and staging/partial cleanup | ✓ | TASK-20 |
| TASK-25 | Retention, schedule and health rules | ✓ | TASK-20 |

### Wave 17 — (c) extraction and publication

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-26 | Hostile-safe extraction and no-clobber publication | — | TASK-21 |

### Wave 18 — (c) backup composition

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-27 | Backup composition: identity, destinations, run, scheduler data | — | TASK-23, TASK-24, TASK-25, TASK-26 |

### Wave 19 — (c) restore and backup screens

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-28 | Restore composition and damaged-database handling | ✓ | TASK-27 |
| TASK-29 | GUI: backup setup, manual backup and destination status | ✓ | TASK-22, TASK-27 |

### Wave 20 — (c) restore screens and MC-01

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-30 | GUI: restore review and damaged-database actions | ✓ | TASK-28, TASK-29 |
| TASK-31 | Diagnostics backup/restore and MC-01 end to end | ✓ | TASK-28 |

### Wave 21 — (c) independent recovery

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-32 | Independent recovery test and cross-OS restore job | — | TASK-22, TASK-31 |

### Wave 22 — (c) documentation — GATE C, commit, draft PR

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-33 | Documentation and traceability with actual evidence | — | TASK-29, TASK-30, TASK-32 |

---

## 4. Tasks

### TASK-01 — EV-C1: application behind a repository port (debt first)

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-07, FR-08
**Files in scope**: `crates/application/**`, `crates/persistence/src/**`, `crates/backend-local/src/**`, `Cargo.toml`, `Cargo.lock`, `crates/{application,persistence,backend-local}/Cargo.toml`, `tests/check_architecture.py (EXPECTED_INTERNAL only)`
**Agent**: rust-engineer
**Tech context**: Rust traits with GATs; behaviour-preserving refactor; dependency owner for wave 1

**Description**:
Behaviour-preserving inversion of the `wl-application → wl-persistence` edge (§4.1, §5.1.3): define `BusinessStore`/`BusinessTx` (only `epoch`, `demo`, `store_demo`), `ProfileLock`/`LockKind`/`HeldLock`, `AccessGate`; make `DemoService` generic over them; `wl-persistence` implements the store over the existing v1 schema (`epoch` = 0); `wl-persistence` gains the `wl-application` edge; `wl-backend-local` wires it with a pass-through lock. Cargo forbids a temporary cycle, so all three crates change together. Out: new errors, migrations, locking.

**Test to write first** (TDD):
```
DemoService over fake store/lock/gate: increment(3) on stored revision 3 records exactly lock → gate → begin → demo → store_demo → commit → release and returns revision 4; increment(2) returns Conflict with no commit; a denying gate yields AccessDenied and no begin; a store error after the first write commits nothing and a second call can lock again.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] All existing tests stay green; no cited `rust:` test is renamed
- [x] `wl-application` has no persistence or SQLite dependency in `cargo metadata`; `check_architecture.py` passes

---

### TASK-02 — Container, CI and repository hygiene for M2

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-36, FR-22
**Files in scope**: `container/Containerfile`, `container/smoke-test.sh`, `CONTAINER.md`, `README.md (container section)`, `.github/workflows/ci.yml`, `scripts/setup-dev.sh`, `.gitattributes`, `.gitignore`
**Agent**: infra-ops
**Tech context**: Containerfile, GitHub Actions, shell

**Description**:
Add `age` to the image, smoke test and `setup-dev.sh`; confirm `sqlite3` and `unzip`; CI installs `age`, `sqlite3`, `unzip` on both OSes and runs `age --version`, `sqlite3 --version`, `unzip -v` before tests (§7.2); add a CI step `python -m unittest tests/test_check_architecture.py` (file arrives in TASK-04); `*.sql text eol=lf`; ignore patterns for identity files. `CONTAINER.md` in the same change. Never edit `container/common/`.

**Test to write first** (TDD):
```
Smoke test with an age/age-keygen check: run against a PATH without age it exits non-zero naming age; with age present the check passes. Parse ci.yml and container.yml as YAML; git check-attr eol -- x.sql prints lf; git check-ignore matches a sample identity file name.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `shellcheck container/*.sh` and `bash -n` pass on changed scripts
- [x] `CONTAINER.md` updated per `container/common/RULES.md` §12 (read from the upstream rules if the submodule is absent; report it)
- [x] Image build is proven only by the `Container image` workflow on the draft PR; do not claim it locally

---

### TASK-03 — Exact money, decimals, rounding and FX in `wl-domain`

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-01, FR-02, FR-03, NFR-04
**Files in scope**: `crates/domain/src/**`, `crates/domain/Cargo.toml`, `Cargo.toml`, `Cargo.lock`
**Agent**: rust-engineer
**Tech context**: Exact decimal arithmetic, proptest; dependency owner for wave 2 (`rust_decimal`, `proptest`, §5.4 pins)

**Description**:
§5.1.4: `CurrencyCode`, `CurrencyTable`, `Money`, `ExactDecimal`, `Rate`, `Quantity`, `extend`, `apply_rate`, `convert`, `cumulative_share`, `DomainError`, serde as strings. No floats.

**Test to write first** (TDD):
```
The §7.1 tranche-(a) money bullets, e.g. convert(USD 1000.00, 0.92)=EUR 920.00, at 0.95 = 950.00 (from tests/fixtures/financial/fx.json); ±1.005 → ±1.01; thirds of 100.00 → 33.33, 33.34, 33.33; "12.345" EUR → ExcessScale; i64::MAX + 1 → Overflow; 29+ significant digits rejected, not rounded; five proptest properties at ≥10,000 cases with the count asserted.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] No `f32`/`f64` in `crates/domain`

---

### TASK-04 — EV-C2: third-party dependency and source rules

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-08, FR-04, NFR-04, NFR-09
**Files in scope**: `tests/check_architecture.py`, `tests/test_check_architecture.py`
**Agent**: infra-ops
**Tech context**: Python stdlib, `cargo metadata` resolved graph

**Description**:
§5.4: direct allowlists, transitive ban on the resolved graph, SQLite owners, source rules (`SystemTime::now`, `CURRENT_TIMESTAMP`, float tokens) with the OQ-30 test-code exemption, diagnostics absent from the three package lists. Refactor so the checks take metadata and a source root as inputs.

**Test to write first** (TDD):
```
Synthetic metadata with wl-application → wl-persistence, egui direct in wl-domain, rusqlite two hops from wl-domain, an unreviewed member: each fails naming crate and dependency; the clean document passes. SystemTime::now inside an inline #[cfg(test)] module passes, the same call after it fails; f64 in crates/persistence production code fails.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `python3 tests/check_architecture.py` passes on the workspace

---

### TASK-05 — Domain time, identity, unknown values and summaries

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-03
**Spec refs**: FR-04, FR-05, FR-06
**Files in scope**: `crates/domain/src/**`
**Agent**: rust-engineer
**Tech context**: Pure domain types

**Description**:
§5.1.4: `UtcTimestamp`, `CivilDate`, `Clock`, `FixedClock`, `RecordId`, `IdSource`, `HumanCode`, `RawCode`, `Coded<T>`, `StoredMoney`, known code sets, `TotalsByCurrency`, `DatasetSummary`. No new dependency.

**Test to write first** (TDD):
```
2024-12-30 → ISO week 2025-W01; a +01:00 offset is rejected; Coded::<JobStatus>::from_stored(" open") is Unknown, byte-identical, and require_known → NeedsReview; 257-byte and empty raw codes are preserved; HumanCode pads to 6 digits and grows past 999999; totals keep an unknown currency under its raw code and one currency overflowing leaves the others correct.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-06 — Closed error set, admin contracts and adapter mapping

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-05
**Spec refs**: FR-12, FR-14, FR-07, FR-37
**Files in scope**: `crates/backend-api/**`, `apps/cli/**`, `apps/mcp/**`, `apps/gui/src/main.rs (error mapping only)`
**Agent**: rust-engineer
**Tech context**: Public Rust API contract; CLI exit codes; MCP supervisor

**Description**:
§5.1.1 full `BackendError` with `code`/`reason_code` and reason enums; §5.1.2 `DatasetAdmin`, `PreferenceAdmin`, `UserConfirmed`, `ProgressSink`, `CancelToken`, `OperationStage` and tranche-(a) DTOs; document opaque revision semantics. CLI exit codes, MCP code plus `reason`, MCP monitor ends the session on `ACCESS_DENIED` only, GUI exhaustive it/en match. Backup/restore/fixture traits come later.

**Test to write first** (TDD):
```
Table test over every variant: Display == code(), codes unique, Copy; Busy → CLI exit 7, SchemaTooNew → 8, DatasetNotInitialized → 4; the MCP monitor decision function keeps the session for Busy and DatasetDamaged and ends it for AccessDenied; every variant has distinct non-empty it and en GUI messages.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-07 — Application ports, DatasetService and revision encoding

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-06, TASK-04
**Spec refs**: FR-07, FR-09, FR-10, FR-13, FR-14, FR-35
**Files in scope**: `crates/application/**`, `crates/platform/Cargo.toml`, `crates/persistence/Cargo.toml`, `crates/application/Cargo.toml`, `crates/authorization/Cargo.toml`, `Cargo.toml`, `Cargo.lock`, `tests/check_architecture.py (EXPECTED_INTERNAL only)`
**Agent**: rust-engineer
**Tech context**: Ports and use cases over fakes; dependency owner for wave 5

**Description**:
§5.1.3 tranche-(a) ports: `DatasetFiles` (include `copy_aside`, see Context gap G3; `export`/`verify_staged` are added by TASK-23), `ProfileCatalog` (dataset and language methods), `PathPolicy` is later. `DatasetService` (status, create, upgrade with pre-operation snapshot), revision `(epoch<<32)|stored`. Do not extend `BusinessStore`/`BusinessTx` here (TASK-11 and TASK-17 do, with their implementations). Add every manifest change tranche (a) needs, so waves 6-10 touch no manifest: `sha2`, `rusqlite` `backup`, `getrandom`, `platform → application/domain`, dev-dependencies.

**Test to write first** (TDD):
```
With fakes: create_dataset re-inspects inside the lock and creates only from NotInitialized or copied-aside Damaged; a failing snapshot yields PreOperationBackupFailed with zero migrate calls; TooNew/Foreign cause no port write; epoch 0 exposes the stored value, epoch 1048575 with stored 2^32−1 is below 2^53, stored 2^32 is refused, a same-low-bits revision from another epoch is Conflict.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `check_architecture.py` passes

---

### TASK-08 — Migration chain, create/migrate, connections and audit table

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-07
**Spec refs**: FR-11, FR-12, FR-16, FR-17
**Files in scope**: `crates/persistence/src/**`, `crates/persistence/migrations/**`, `tests/fixtures/schema/m1.sql`, `docs/traceability/requirement-test-matrix.md (only references to renamed tests)`
**Agent**: rust-engineer
**Tech context**: SQLite schema, WAL, transactional migrations

**Description**:
§5.2: `0001_demo`..`0003_core_audit`, ledger with LF-normalised SHA-256, one `BEGIN IMMEDIATE` for all pending steps, `create`/`migrate` (as inherent functions; TASK-10 completes `impl DatasetFiles`), per-connection pragmas, SQLite error mapping, schema fingerprint constant, audit insert with category derived from action. The 0003 SQL ships here; record operations are TASK-17.

**Test to write first** (TDD):
```
Build a v1 store from m1.sql (value 7, revision N), migrate → user_version 3, application_id WLGD, demo unchanged, ledger v1 applied_at NULL; a failing statement injected in step 3 leaves user_version, application_id and sqlite_schema unchanged; checksums equal for CRLF and LF, differ for any other byte; read-only connections report foreign_keys=1; SQLITE_FULL → DiskFull, NOTADB → DatasetDamaged.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `create` fails if the file exists

---

### TASK-09 — Profile layout, maintenance/dataset locks, clock and ids

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-07
**Spec refs**: FR-14, FR-20, FR-04, NFR-07
**Files in scope**: `crates/platform/src/**`
**Agent**: rust-engineer
**Tech context**: `File::try_lock`, Unix modes, Windows ACL location

**Description**:
§4.3 `ProfileLayout` and lock table (`maintenance.lock`, `dataset.lock`, `review.lock`; 50 ms poll, 2 s), owner-only permissions, `SystemClock`, `RandomIdSource`, staging enumeration/cleanup primitives.

**Test to write first** (TDD):
```
shared+shared succeeds; shared+exclusive and exclusive+exclusive return Busy after about 2 s and under 5 s; drop releases; unwritable lock directory → PermissionDenied; under umask 000 and a pre-existing 0755 directory, dirs end 0700 and files 0600; an id cannot escape datasets/; 10,000 ids distinct.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-10 — Non-mutating inspection and Backup-API snapshot

**Wave**: 7
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-08
**Spec refs**: FR-09, FR-12, FR-15, FR-13, FR-19
**Files in scope**: `crates/persistence/src/**`, `crates/persistence/tests/**`
**Agent**: rust-engineer
**Tech context**: SQLite read-only open, Backup API

**Description**:
§4.3 inspection classifier (both depths, registry checks may use the profile.sqlite `application_id` constant), `snapshot`/`verify_snapshot` and the `copy_aside` primitive (byte copy plus `copy.json`, OQ-41); complete `impl DatasetFiles` (§5.1.3).

**Test to write first** (TDD):
```
One case per state (absent, legacy v1, missing, zero length with leftover -wal, bad header, foreign id, id 0 with wrong shape in WAL and rollback mode, non-WAL, newer, older, checksum mismatch, quick_check and fingerprint failures, permission denied, registry absent with non-empty datasets/, corrupt registry): expected DatasetState, main file bytes unchanged. Snapshot under a concurrent writer contains WAL-only committed rows, passes integrity_check; disk-full target leaves no partial file; copy_aside of a damaged instance lists SHA-256 per file, marks absent files "missing", leaves originals unchanged.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] REG-2 (foreign adoption) covered

---

### TASK-11 — `profile.sqlite` catalog and transactional demo/audit

**Wave**: 8
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-10
**Spec refs**: FR-07, FR-09, FR-17, FR-18, FR-35
**Files in scope**: `crates/persistence/src/**`, `crates/persistence/migrations/profile/**`, `crates/application/src/**`, `crates/backend-local/src/lib.rs (compile adjustments only)`
**Agent**: rust-engineer
**Tech context**: Second SQLite store, registry transaction

**Description**:
§5.2 profile store (full DDL, one embedded chain), `ProfileCatalog` active/register_and_activate/language, `BusinessTx::append_audit` and epoch from the registry; `DemoService::increment` appends `demo.increment` in the same transaction.

**Test to write first** (TDD):
```
set_language on a fresh profile creates profile.sqlite with no dataset row; register_and_activate is one transaction (injected failure leaves the previous active row); increment commits value and exactly one audit row with fixed-clock time and actor; injected audit failure rolls back value and revision; stale revision writes no success row.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Dataset rows are never deleted

---

### TASK-12 — Composition: startup, create, upgrade, adoption, lock order

**Wave**: 9
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-09, TASK-11
**Spec refs**: FR-04, FR-07, FR-09, FR-10, FR-11, FR-12, FR-13, FR-14, FR-19
**Files in scope**: `crates/backend-local/src/**`, `crates/authorization/src/**`, `crates/application/src/**`, `apps/cli/tests/**`, `apps/mcp/tests/**`, `apps/gui/src/main.rs (constructor call sites only)`, `docs/traceability/requirement-test-matrix.md (only references to renamed tests)`
**Agent**: rust-engineer
**Tech context**: Composition root, lock order (§4.3), legacy adoption

**Description**:
`LocalBackend`/`GuiBackend` implement `DatasetAdmin`/`PreferenceAdmin`; remove initialize-on-open; startup cleanup; pre-operation protection snapshot (configured full backup arrives in TASK-27); legacy adoption; `copy_aside_damaged` and create-after-damage (over TASK-10); `set_policy` takes its time from the clock. Existing CLI/MCP tests create the dataset explicitly.

**Test to write first** (TDD):
```
GUI, CLI and MCP against absent and zero-length stores create and modify nothing (REG-1); GuiBackend::open succeeds on each bad store (REG-3); adopting an M1 store preserves value and revision, leaves the root file byte-identical and records a snapshot SHA-256 first; two processes confirming create yield one dataset; policy_history.changed_at equals the fixed clock.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Lock order and lock table of §4.3 followed; no lock held across user input
- [x] Tests cited in the matrix that are replaced (e.g. `concurrent_initialization_keeps_the_first_store`) have their references updated

---

### TASK-13 — GUI: startup states, create and upgrade confirmation

**Wave**: 10
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-12
**Spec refs**: FR-10, FR-11, FR-19, FR-37, NFR-10
**Files in scope**: `apps/gui/**`
**Agent**: rust-engineer
**Tech context**: egui; canon V139, V126, C01, C10, C11, C29, C48, C50, C51

**Description**:
Split `main.rs` into modules; pure state → view-model functions; V139 states, create-dataset confirmation, upgrade confirmation and "rollback confirmed" / "state not confirmed"; long operations off the UI thread. Strings stay inline it/en until TASK-22.

**Test to write first** (TDD):
```
View model per DatasetState: correct V139 state, safe action first, no business data; TooNew offers no restore; Enter never maps to create or upgrade; a completion with an older generation is discarded; NotInitialized without confirmation calls no create_dataset.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Existing 4 GUI tests stay green or are updated with their matrix references
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-14 — Tranche (a) fault, lock and refusal suites

**Wave**: 10
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-12
**Spec refs**: FR-12, FR-14, FR-18, NFR-01, NFR-07
**Files in scope**: `crates/backend-local/src/process_tests.rs`, `crates/backend-local/tests/**`, `apps/cli/tests/**`, `apps/mcp/tests/**`
**Agent**: rust-engineer
**Tech context**: Child-process tests, test-only fault hooks (hooks may be added under `cfg(test)`/test feature in `crates/backend-local/src` and `crates/persistence/src`)

**Description**:
§7.2 tranche (a): kill-after-commit, upgrade kill and failure injection, cross-process lock, refusal matrix, policy-versus-maintenance, REG-4.

**Test to write first** (TDD):
```
≥100 iterations (count asserted): child increments, prints revision, is killed; reopened value equals it and integrity_check=ok. Child holding both exclusive locks → CLI exit 7 within 5 s, MCP MAINTENANCE_BUSY with session alive; newer/foreign/damaged/checksum/older/absent each return their code in CLI and MCP with every file hash unchanged; restrictive policy change commits within 3 s during a slowed migration.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Failures found here are fixed in the owning crate and logged in §6

---

### TASK-15 — Tranche (b) contracts and crate skeletons

**Wave**: 11
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-13, TASK-14
**Spec refs**: FR-21, FR-22, FR-23
**Files in scope**: `crates/domain/src/**`, `crates/backend-api/src/**`, `crates/fixtures/{Cargo.toml,src/lib.rs}`, `apps/diagnostics/{Cargo.toml,src/main.rs}`, `crates/backend-local/Cargo.toml`, `Cargo.toml`, `Cargo.lock`, `tests/check_architecture.py (EXPECTED_INTERNAL and allowlists)`
**Agent**: rust-engineer
**Tech context**: Workspace members, DTO contracts; dependency owner for wave 11

**Description**:
`FixtureSize`, `FixtureBatch` row types and `KnownValueProbe` in `wl-domain` (gap G1); `FixtureAdmin`, report DTOs, `BenchmarkOperation`; empty `wl-fixtures` and `wordledger-diagnostics` members with all tranche-(b) dependencies and edges.

**Test to write first** (TDD):
```
Serde round trip: a FixtureBatch job row with quantity "1.5" and minor units serializes numbers as strings; report DTOs serialize keys in declared order. Architecture check passes with the two new members and fails if diagnostics is added to scripts/package.sh.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-16 — Deterministic fixture generator

**Wave**: 12
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-21, NFR-03
**Files in scope**: `crates/fixtures/**`, `tests/fixtures/expected-manifests.json`
**Agent**: rust-engineer
**Tech context**: SplitMix64, byte-exact manifest, hand-built PDFs

**Description**:
§5.5: pure generator of rows, synthetic files and manifest for three sizes; no I/O, no SQL, no floats.

**Test to write first** (TDD):
```
SplitMix64(0) equals published vectors; counts equal the §5.5 table (large: 100,000 jobs, 2,000 clients, 20,000 invoices); 3/10/100 unknown values; one KWD client; a partially allocated cross-currency invoice; PDF xref offsets correct; line sums and allocation limits hold; manifest SHA-256 per size equals the expected file, seed 1 differs, no BOM or CR.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-17 — Core records: code allocation, summary, bulk load

**Wave**: 12
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-15
**Spec refs**: FR-05, FR-06, FR-16, FR-17, FR-23
**Files in scope**: `crates/persistence/src/**`, `crates/persistence/tests/**`, `crates/application/src/**`
**Agent**: rust-engineer
**Tech context**: STRICT tables, streaming exact totals

**Description**:
Add `allocate_code`, `summary`, `known_value`, `bulk_load` to `BusinessTx` and implement them; schema and audit behaviour tests (§7.1 tranche b).

**Test to write first** (TDD):
```
2 threads × 500 allocations → 1,000 distinct codes; a committed code is never reissued after its record is deleted; dangling client_id and duplicate (invoice_id,line_no) rejected, unknown status accepted; summary over unknown currencies and near-i64::MAX values is exact; bulk_load on non-empty → DatasetNotEmpty, non-synthetic → SyntheticRequired, failing last row rolls back all; business text never appears in audit columns.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Source test: no SQL `SUM(`/`TOTAL(` in the crate

---

### TASK-18 — Diagnostics backend: seed, check, info, benchmark

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-16, TASK-17
**Spec refs**: FR-17, FR-21, FR-22, FR-23
**Files in scope**: `crates/application/src/**`, `crates/backend-local/src/**`, `crates/backend-local/tests/**`
**Agent**: rust-engineer
**Tech context**: ReconcileService, DiagnosticsBackend, synthetic guard

**Description**:
`ReconcileService` and `DiagnosticsBackend` implementing `FixtureAdmin` (§4.3 fixtures, §5.5 load): one-transaction load, content-addressed files, manifest beside the database.

**Test to write first** (TDD):
```
Seed small then check passes; each single mutation (amount, deleted row, file byte, missing file, raw unknown value, known value) names its oracle; second seed → DatasetNotEmpty; every method on a non-synthetic dataset → SyntheticRequired with files unchanged; injected disk full leaves no rows and no manifest.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Medium seed+check also passes (may be `#[ignore]`, then run once and record it)

---

### TASK-19 — `wordledger-diagnostics` CLI: seed, check, info, benchmark

**Wave**: 14
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-18
**Spec refs**: FR-22, FR-23, NFR-06
**Files in scope**: `apps/diagnostics/**`
**Agent**: rust-engineer
**Tech context**: clap, stable JSON, exit codes

**Description**:
§5.1.6 for the four tranche-(b) commands; `build.rs` toolchain channel and git SHA.

**Test to write first** (TDD):
```
Process tests: each command prints one JSON object plus newline with fixed key order and string integers; oracle mismatch → exit 20; --profile ../x → refused without creating anything; missing profile → 4; non-synthetic → 5; busy → 7; benchmark output has elapsed_ms, rows, seed, size, git_sha, toolchain, profile, os, arch, cpus.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `check_architecture.py` confirms the binary is in no package list

---

### TASK-20 — Tranche (c) contracts, ports, dependencies and settings catalog

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-19
**Spec refs**: FR-24, FR-27, FR-30, FR-33, FR-34
**Files in scope**: `crates/backend-api/src/**`, `crates/application/src/**`, `crates/persistence/src/**`, `crates/backup/Cargo.toml`, `crates/{backend-local,persistence,platform,application}/Cargo.toml`, `Cargo.toml`, `Cargo.lock`, `tests/check_architecture.py (EXPECTED_INTERNAL only)`
**Agent**: rust-engineer
**Tech context**: API contract first; dependency owner for wave 15 and all of tranche (c)

**Description**:
§5.1.2 `BackupAdmin`/`RestoreAdmin` and DTOs; §5.1.3 `ArchiveCodec`, `Publisher`, `PathPolicy` (`ArchiveCodec::extract` is added by TASK-26), backup methods of `ProfileCatalog` with their persistence implementation; §5.4 `age`, `zip`, `csv` and edges. Review licences and advisories of the `age` tree and report them; no licence acceptance on the owner's behalf.

**Test to write first** (TDD):
```
Settings default 24 h and 14/8/12, encryption Unset; update_settings with stale revision → Conflict; removing a destination keeps copy history and frees its path; record_run then copies(destination) returns it after reopen; DTOs serialize timestamps as RFC 3339.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] No signature in §5.1 changes after this task without a §6 entry

---

### TASK-21 — Archive codec: deterministic ZIP, manifest, age

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-20
**Spec refs**: FR-24, FR-25, FR-26, NFR-08
**Files in scope**: `crates/backup/**`
**Agent**: rust-engineer
**Tech context**: zip, age X25519, SHA-256

**Description**:
§5.1.5 and `ArchiveCodec` `build`, `verify`, `seal`, `open`, `generate_identity`.

**Test to write first** (TDD):
```
Two builds of the same staging tree are byte-identical; manifest key order and files.digest per §5.1.5; a changed, missing or extra file fails verify; seal/open round trip; wrong identity → DecryptionFailed; passphrase file rejected without prompt; identity written with create_new, mode 0600, age-keygen shape; a private key as recipient → RecipientInvalid, not echoed; truncated inputs never panic.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-22 — it/en gettext catalogs and recovery guides

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-13, TASK-20
**Spec refs**: FR-36, FR-38, NFR-10
**Files in scope**: `apps/gui/**`, `locales/**`, `docs/recovery/recovery.it.md`, `docs/recovery/recovery.en.md`
**Agent**: rust-engineer
**Tech context**: `.po` subset parser; bilingual recovery procedure

**Description**:
§5.1.7 loader, catalogs and migration of all inline pairs; first version of both recovery guides (Windows and Linux; `age`/`rage`, unzip, `sqlite3` incl. `.recover`; moving a damaged registry aside).

**Test to write first** (TDD):
```
Parser handles msgctxt, plurals, multi-line and escapes; malformed input errors; parity test fails on a seeded catalog with a missing context, empty msgstr or differing {name} set and checks every context used in code; guide test fails on a missing section or divergent command block between it and en.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] `msgfmt --check` passes on both `.po` files
- [x] Italian default, never from OS locale
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-23 — Export and staged-database verification

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-20
**Spec refs**: FR-24, FR-05, FR-15, FR-34
**Files in scope**: `crates/persistence/src/**`, `crates/persistence/tests/**`, `crates/application/src/ (DatasetFiles declaration only)`
**Agent**: rust-engineer
**Tech context**: JSON/CSV export, data dictionary, hostile-database checks

**Description**:
`export` and `verify_staged` (§5.1.3, §5.1.5, OQ-39), added to `DatasetFiles` in the ports file together with the implementation.

**Test to write first** (TDD):
```
Exports read the snapshot only; values are strings or null; CSV CRLF/RFC 4180 keeps =1+1, quotes, newlines, i64::MAX; an undocumented column fails the dictionary test; wrong application_id, version 4, broken FK, altered total, extra trigger/view, altered ledger row → the §7.2 rejection.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-24 — Path policy and staging/partial cleanup

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-20
**Spec refs**: FR-29, FR-26, FR-28
**Files in scope**: `crates/platform/src/**`
**Agent**: rust-engineer
**Tech context**: Canonicalisation, case-insensitive volumes, symlinks

**Description**:
`PathPolicy` (§5.1.3) and filesystem primitives for staging with `review.lock` and partial-file removal (§4.3 startup).

**Test to write first** (TDD):
```
Accepts a normal folder; rejects relative, missing, file, unwritable, equal/inside/containing profile, symlinked into it, case variant, duplicate; identity inside a destination or existing is rejected; each returns its PathRejection. Cleanup skips a staging whose review.lock is held and removes one whose holder died.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-25 — Retention, schedule and health rules

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-20
**Spec refs**: FR-30, FR-31, FR-32, FR-33
**Files in scope**: `crates/application/src/{retention,schedule,health}.rs`, `crates/application/src/lib.rs (module lines only)`
**Agent**: rust-engineer
**Tech context**: Pure functions with `FixedClock`

**Description**:
`retention::keep_set`, schedule arithmetic and `BackupHealth` derivation (§5.1.2, OQ-33).

**Test to write first** (TDD):
```
400 daily copies → exactly the hand-computed 14/8/12 set; 0 or 1 copies prune nothing; newest verified kept with future dates; due at last+interval, not 1 ms earlier; intervals 0/169 → InvalidValue; retry after 1 h increments missed_runs; Stale at exactly 48 h per destination; precedence order per §5.1.2.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-26 — Hostile-safe extraction and no-clobber publication

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-21
**Spec refs**: FR-27, FR-28, FR-32, FR-34, NFR-08
**Files in scope**: `crates/backup/**`, `crates/application/src/ (ArchiveCodec::extract declaration only)`
**Agent**: rust-engineer
**Tech context**: Zip-slip/bomb defence, atomic publish

**Description**:
Add `ArchiveCodec::extract` (declaration in the ports file) with `ExtractLimits`, and `Publisher::publish`/`prune` (§5.1.5, §5.2 pruning rules; ASCII-only layout, see G2).

**Test to write first** (TDD):
```
Each §7.1 hostile entry returns its ArchiveRejection and writes nothing outside staging; corrupted read-back → VerificationMismatch; existing final name → NameCollision with old bytes intact (also in the no-hard-link path); disk full removes the partial; prune deletes only files matching their record, nothing if the current copy fails re-check.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests

---

### TASK-27 — Backup composition: identity, destinations, run, scheduler data

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-23, TASK-24, TASK-25, TASK-26
**Spec refs**: FR-13, FR-17, FR-18, FR-24, FR-25, FR-26, FR-27, FR-29, FR-30, FR-31, FR-32, FR-33
**Files in scope**: `crates/application/src/**`, `crates/backend-local/src/**`, `crates/backend-local/tests/**`, `crates/persistence/src/** (audit/run rows only)`
**Agent**: rust-engineer
**Tech context**: `BackupService` over ports, run phasing

**Description**:
`BackupAdmin` end to end (§4.2 backup sequence), pre-operation full backup for upgrade (OQ-35), audit and overview.

**Test to write first** (TDD):
```
Two destinations receive identical verified bytes, staging empty; one failing → Partial, earlier copies untouched; missing recipient → RECIPIENT_INVALID before any write; injected encryption failure publishes no plaintext; kill during partial write → next start failed(Interrupted); cancel before link → OPERATION_CANCELLED; profile/destinations never contain AGE-SECRET-KEY.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Policy guard never held during backup; a policy change commits within 3 s during a run

---

### TASK-28 — Restore composition and damaged-database handling

**Wave**: 19
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-27
**Spec refs**: FR-13, FR-17, FR-18, FR-19, FR-34, FR-35
**Files in scope**: `crates/application/src/**`, `crates/backend-local/src/**`, `crates/backend-local/tests/**`, `crates/persistence/src/**`
**Agent**: rust-engineer
**Tech context**: `RestoreService`, activation commit boundary, copy-aside

**Description**:
`RestoreAdmin` (stage, activate, discard), copy-aside, create-after-damage, restore-into-damaged (§4.2, §4.3, OQ-36/40/41).

**Test to write first** (TDD):
```
Activate → epoch+1, prior retained, access.sqlite and settings unchanged, one restore.activate row; old revision → REVISION_CONFLICT (REG-6); tampered staged DB → HashMismatch, no change; kill before/after registry commit leaves exactly one complete dataset; damaged DB with no backup refuses writes, originals unchanged, create only after copy-aside; missing DB file still copies aside.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Every `ArchiveRejection` variant is produced through `stage_restore` with staging deleted

---

### TASK-29 — GUI: backup setup, manual backup and destination status

**Wave**: 19
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-22, TASK-27
**Spec refs**: FR-30, FR-31, FR-33, FR-37, FR-38, NFR-05, NFR-10
**Files in scope**: `apps/gui/**`, `locales/**`
**Agent**: rust-engineer
**Tech context**: egui; canon V37, V85, V86, V124, V126; C43, C48, C50, C59, C88

**Description**:
Onboarding, destinations (plain path field), identity/recipient/plaintext warning, run with named stages on the long-job thread, status rows, warning banner, 60 s schedule check.

**Test to write first** (TDD):
```
View models: each BackupHealth, CopyFailure and PathRejection has a distinct it/en message; Synced shows remote unknown; plaintext requires the warned confirmation; deferred onboarding keeps C88; headless egui frames reach every action by Tab with the safe default first; no percentage field.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] No filesystem, SQL or schedule formula in the GUI (backend supplies `next_due_at`)
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-30 — GUI: restore review and damaged-database actions

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-28, TASK-29
**Spec refs**: FR-19, FR-34, FR-35, FR-37, FR-38
**Files in scope**: `apps/gui/**`, `locales/**`
**Agent**: rust-engineer
**Tech context**: egui; canon V70, V139, C51

**Description**:
Archive and identity-file fields, staged review, activation/cancel, copy aside, manual recovery text from `docs/recovery`, create new dataset.

**Test to write first** (TDD):
```
Enter never activates, Cancel discards staging; every ArchiveRejection has a distinct it/en message; "Create new dataset" disabled until copy-aside succeeded and needs a second confirmation; RegistryDamaged offers only Close, Copy aside, manual recovery.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Parity test and `msgfmt --check` pass
- [x] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-31 — Diagnostics backup/restore and MC-01 end to end

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: yes
**Depends on**: TASK-28
**Spec refs**: FR-22, FR-23, FR-34, FR-35, NFR-06
**Files in scope**: `apps/diagnostics/**`, `crates/backend-local/src/**`, `crates/backend-local/tests/mc01.rs`
**Agent**: rust-engineer
**Tech context**: CLI commands, synthetic guard sweep

**Description**:
`backup`, `restore`, benchmark backup/restore (§5.1.6); TASK-30 runs beside this: do not edit `apps/gui`.

**Test to write first** (TDD):
```
Seed medium, back up, restore into a second profile: summary and file digest equal the archive manifest except counts.audit_event = +1, and check passes; non-synthetic dataset or archive → SYNTHETIC_DATASET_REQUIRED with nothing changed; restore without --confirm refused.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] Large-fixture release benchmarks run once and recorded (dataset, seed, hardware, SHA, toolchain), or recorded as not run

---

### TASK-32 — Independent recovery test and cross-OS restore job

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-22, TASK-31
**Spec refs**: FR-36, FR-34, NFR-02, NFR-03, NFR-08
**Files in scope**: `crates/backend-local/tests/recovery.rs`, `.github/workflows/ci.yml`, `docs/recovery/**`
**Agent**: rust-engineer
**Tech context**: External-tool test; CI artifact exchange (the YAML is a small part)

**Description**:
§7.2 recovery test and cross-OS restore job with throwaway identity (1-day retention, never committed).

**Test to write first** (TDD):
```
Publish an encrypted archive, then run the guide's commands (age -d -i, unzip, sqlite3) → counts, totals, hashes equal the manifest; wrong identity and a flipped byte fail; missing age fails unless WL_ALLOW_MISSING_AGE=1, which fails when CI is set; commands extracted from both guides are equal.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] A local opt-out run is reported as "not run"
- [x] Windows↔Linux result is claimed only from a CI run

---

### TASK-33 — Documentation and traceability with actual evidence

**Wave**: 22
**Status**: archived
**Archived-date**: 2026-12-12
**Parallel**: no
**Depends on**: TASK-29, TASK-30, TASK-32
**Spec refs**: FR-20, FR-36, FR-37
**Files in scope**: `docs/recovery/**`, `docs/ARCHITECTURE.md`, `docs/traceability/**`, `locales/README.md`, `README.md`, `CONTAINER.md (only if the Containerfile changed again)`
**Agent**: rust-engineer
**Tech context**: Docs it/en; evidence discipline

**Description**:
Reconcile recovery guides with shipped behaviour; document ports, lock order, layout, same-user limitation; update matrices only with commands actually run, leaving manual NFR checks (keyboard/200 %, frame timer, `strace` offline, Windows) as planned/blocked unless run.

**Test to write first** (TDD):
```
python3 tests/check_traceability.py and python3 -m unittest tests/test_check_traceability.py pass; every new PASS row names an existing test or a recorded command; the guide parity test still passes.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] No PASS without a recorded command and result

---

## 5. Conformance Rules

1. No task in wave N+1 may start before all tasks in wave N are `[x]`.
2. Any work not in this plan must be added to section 6 before it starts.
3. A task is complete only when all its acceptance criteria are checked.
4. Deviations are logged in section 6 before the deviating work begins.
5. Implementers must not act on assessment findings, tech debt, or code quality issues that are not listed in their task's spec refs and acceptance criteria.
6. Implementers must not modify files outside their task's "Files in scope" list.
7. **Tranche gate** (after waves 10, 14 and 22), all must pass, then the orchestrator commits (sub-agents never commit): `cargo fmt --all -- --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --locked`; `python3 tests/check_architecture.py`; `python3 -m unittest tests/test_check_architecture.py` (from TASK-04); `python3 tests/check_traceability.py`.
8. Parallel tasks share one checkout and one cargo target. A build error in a file outside a task's scope while a sibling runs is treated as transient: wait and retry, never edit it. Workspace-wide `cargo fmt`/`clippy --fix` are not run inside a parallel wave (use `-p <crate>`).
9. `Cargo.toml` and `Cargo.lock` change only in the named dependency-owner task of a wave (TASK-01, 03, 07, 15, 20). Any other need is logged in §6 and serialized.
10. Each task's TDD also covers the spec §7.1/§7.2 bullets and §6.1 edge cases for its tranche and files; the block in §4 is the minimum first failing test.
11. `rust:` test references in the traceability matrix must keep resolving: a task that renames or removes a cited test updates that reference in the same change.
12. Only commands actually run are reported; anything not run (image build, Windows, cross-OS, manual NFR checks) is stated as not run. Synthetic data only; no identities or keys in the repository.

---

## 6. Plan Changes

- TASK-32: added a totals query to step 4 of the recovery guides (no command produced the money totals), copied to apps/gui/recovery. CI uses official SQLite 3.55.0 tools pinned by SHA3-256. Encrypted recovery, .recover and Windows/Linux exchange are proven only by CI (age missing and sqlite3 3.45.1 locally).

- TASK-30: recovery guides copied to apps/gui/recovery (docs/ is not in the Flatpak sources; a test checks the copies match, so docs/recovery edits must be copied). Restore also offered on Protection page, fresh profile and after an unconfirmed upgrade failure.
- TASK-31: --archive/--identity do not pass PathPolicy (no read-check in the policy; spec §5.1.6 says all paths do): open for owner. Medium MC-01 is #[ignore]; a small variant runs by default. Large release benchmarks once: seed 63.5 s, check 0.4 s, backup 7.7 s, restore 71.2 s (tree 1d42182-dirty, 4 CPUs, shared machine).
- TASK-35: synthetic-data refusals are not audited; no dataset audit row without a registered dataset or over a legacy/damaged store; unplugged destinations are not cleaned.

- TASK-28: scope extended to wl-platform lock.rs/layout.rs (match arm for LockKind::StagingReview); new DatasetFiles/ProfileCatalog methods and a RestoreWorkspace port; TooNew/Foreign active stores refused at staging. Open for owner: creating a new dataset after damage restarts the revision epoch at 0, so an old revision could be accepted again.
- TASK-35 scope additions: refused/failed restore rows; a kill just after activation commit must not record the staged_restore row as discarded; a run refused before being recorded must retry after 1 h, not every 60 s.
- TASK-30 scope addition: V126 "Choose backup destination" action on the blocked-upgrade screen (spec requires it; no task covered it).

- TASK-27 (G4): new BackupWorkspace and PreOperationArchive ports, ProfileCatalog::runs(). Choices accepted: cancel honoured only until the first copy is published; busy scheduled runs saved as failed (MAINTENANCE_BUSY); no destination gives INVALID_VALUE.
- TASK-35 (added, runs with wave 20): write the missing audit rows (backup.snapshot and refused; FR-17) and remove, at recovery, a published file left unrecorded by a kill between link and record, as the spec requires.

- TASK-21: enabled age's "legacy" feature in crates/backup/Cargo.toml (age 0.13 has X25519 only there). Truncated and altered ciphertext both report Truncated.
- TASK-22: sqlite3 3.45.1 (Ubuntu 24.04, this container and CI apt) cannot run '.recover' (no sqlite_dbpage). Guides say to use official sqlite.org tools; the .recover path is NOT verified. TASK-32 must give CI a capable, checksum-pinned sqlite3 for that test or report it as not run; TASK-33 records the limitation.
- TASK-23: ExportReport carries summary, lineage_id, synthetic; verify_staged also requires WAL mode; schema.sql is not replayable as a script (guides must not tell users to execute it).
- TASK-24: TASK-27 must build the path policy with_destinations; partial file name is .wordledger-partial-<run-id>.tmp.
- TASK-25 choices accepted: undated/future copies are kept and take no retention slot; retention counts periods that hold a copy.

- TASK-20: ProfileCatalog gained destinations/add_destination/remove_destination; port types add CopyState::MissingOrChanged and CopyId = BackupRunId; new methods fail closed by default. TASK-27 must add a way to read backup runs back (latest, and runs left 'running' after a crash).
- TASK-26 decision (orchestrator): no free-space pre-check (no allowed crate offers it; no new dependency). Disk-full during extraction must fail as DiskFull, delete staging and leave active data untouched; this is tested instead. Deviation from spec to report to the owner.

- TASK-32 addendum (orchestrator): also add CI steps for tests/test_package_sources.py and tests/check_traceability.py (+ its unittest), so those checks run on the PR.

- TASK-18: accepted wl_persistence::sha256_hex (wl-backend-local may not depend on sha2). benchmark --operation seed may create the profile (spec says benchmark refuses a missing one; seed could otherwise never be benchmarked). Column/currency naming in the totals oracle is not available yet (limitation).

- TASK-17: allocate_code/bulk_load take (at, actor) beyond spec §5.1.3 (audit needs both); new port methods default to Storage; bulk_load writes the fixture.seed audit row; previously allocated codes make a dataset non-empty.
- TASK-18: scope extended to crates/persistence/src/** so the profile registry lineage_id is updated after seeding a reused dataset (stale-lineage finding).

- TASK-15 finding (orchestrator, 2026-12-12): scripts/package.sh stages only manifests and src/*, so crates/persistence/migrations (and a future apps/diagnostics/build.rs) are missing from the Flatpak build. Added TASK-34 (infra-ops, scripts/package.sh only; decision A4).

- TASK-12: scope extended to crates/persistence/src/** (orchestrator, 2026-12-12) to apply the lineage_id / registered_instances patch (plan gap G4).
- TASK-14: scope extended to write snapshot.json beside protection snapshots (spec §4.3) and to remove the public wl_persistence::initialize, which can adopt a foreign database (tests move to the explicit create path).

- TASK-10 finding: read-only quick_check/integrity_check did not report CHECK-constraint violations. TASK-23 (verify_staged) must run integrity checks on the staged copy through a read-write connection and test that a CHECK violation is rejected. Inspection of the live store keeps the read-only check (limitation to report).
- TASK-09 finding: LockKind::StagingReview(StagedRestoreId) is not yet in the wl-application port; TASK-28 adds it (ProfileLayout::lock_review already exists).

- 2026-12-12 | ALL | note | 33 tasks instead of the suggested 15-25: the spec has 38 FRs, and fewer tasks would exceed the one-pass (about 2 h) size limit
- 2026-12-12 | ALL | note | no separate translation-review task: native Italian review is out of M2 scope (OQ-24); parity is enforced by TASK-22 tests
