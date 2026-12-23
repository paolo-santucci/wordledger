> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-PLAN] WordLedger M6: GUI completion, CLI/MCP catalogue, ancillary MVP and packaging

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_plan: docs/plans/lp-20261207-wordledger-mvp-plan.md
parent_milestone: 6
```

**Date**: 2026-12-16
**Author**: sp-planner
**Status**: archived
**Archived-date**: 2026-12-17
**Spec ref**: `docs/specs/sp-20261216-wordledger-m6-ux-interfaces-package-spec.md`

---

## 1. Context

This plan implements LP milestone 6 (parent plan `docs/plans/lp-20261207-wordledger-mvp-plan.md`): the capability catalogue with MCP generated from the registry and Action Proposals, the asynchronous executor and paged grid, UX and i18n completion, the ancillary MVP (FR-OTHER-01..06), the TO3000 import engine on synthetic 5D-shaped fixtures including FIN-FX-T06, and the packaging artefacts with their CI jobs, plus the M5 carry-overs of owner decision 2. It follows the spec (`docs/specs/sp-20261216-wordledger-m6-ux-interfaces-package-spec.md`, 105 functional and 16 non-functional requirements) and the code assessment (`docs/specs/sp-20261216-wordledger-m6-ux-interfaces-package-assessment/consolidated-inputs.md`). The owner's six ordered waves W1..W6 are kept as six **phases** (A..F); inside each phase the plan uses finer execution waves so that every wave opens with the contract and wiring tasks that alone edit the shared hot files (registry, errors, trait list, mock, CLI dispatch, GUI worker, i18n registration) and leaves compilable stubs, after which feature tasks own disjoint new files. Each phase ends with an exit task that runs the verification commands and records them in `docs/traceability/m6-run-log.md`; the next phase starts only after that record exists. The first task of the milestone re-verifies the two stale M5 claims by command. The final waves hold the traceability tooling, the architecture document, the canon amendment (flagged awaiting ratification), the full verification run, the matrix update, and the advisory help-docs wave. Nothing is committed or pushed by this plan (owner decision 5). Evidence limits (owner decision 4): the Flatpak build, installer run, native Windows/Linux performance and accessibility, offline strace, veraPDF and physical Windows are not available in this container; those gates are built as CI jobs and scripts and stay PARTIAL naming their job; the PDF/A-2u independent validation stays "not evidenced". The UI canon is present (`docs/canon/ui-design-bible.md`, UI-CANON-0.6 ratified), so no canon-absent notice applies.

**Phase map.** A = spec W1 (waves 1-8); B = spec W2 (waves 9-14); C = spec W3 (waves 15-19); D = spec W4 (waves 20-26); E = spec W5 (waves 27-32); F = spec W6 (waves 33-34); final waves 35-37; help wave 38. Totals: 116 tasks in 38 waves.

**⚠️ Spec gaps** (flagged, not invented; the plan proceeds with what is defined):

- **OQ-39** — EC-46 names `IMPORT_UNSAFE_ENTRY` but spec 5.1.3 does not list it. Resolved in TASK-56 by adding the code additively; recorded in section 6.
- **OQ-40** — five PM rows conflict with the architecture (FR-09 row 1 proposes a VOID; FR-77 row 1 expects a CLI Read-only refusal of export; FR-01 row 2; FR-84 row 1 expects a Windows notification; FR-65 row 2). The plan follows spec sections 5 and 6 (architecture), not those rows; the owner may change the architecture instead.
- **OQ-29 / spec canon absent** — `docs/canon/spec/` does not exist, so section 6.2 of the spec holds no spec-delta; no spec-changelog work is planned.
- **OQ-06** — `docs/canon/product-vision.md` is absent (vision gap, not a blocker).
- **OQ-10** — the real 5D column mappings are not in the repository; the mapping sheet `to3000.v1.json` is derived from the spec text and synthetic fixtures; validation against the real dataset is M7.
- **57 missing conformance samples** — the count is a recorded claim that the reviewers could not confirm (one review found every operation sampled). TASK-01 re-verifies it by command; TASK-20 and TASK-21 are sized from the list it records, and reduce to regression assertions if the list is empty.
- **Exhaustive-match sites** — the files that rustc will report for each new `OperationId` variant (MCP routing, GUI invalidation table, audit code table, CLI declarations) cannot be enumerated statically; each contract task lists the reported sites in section 6 before editing them.
- **FR-32** (global search box) sits in spec wave W2 but needs the search backend of W4; it is delivered by TASK-79 in phase D [ASSUMED].
- **NFR-01 FAIL** (500-job batch preview over 2 s) predates M6; TASK-32 attempts the fix and otherwise leaves the visible FAIL with measured numbers (OQ-15).
- **Open blockers recorded, not resolved** (owner decision 3): licence decision (OQ-01, packaging stays not-releasable), native Italian review (OQ-02), UI canon ratification (OQ-03).

---

## 2. Dependency Graph

```mermaid
graph TD
    T01["TASK-01 verify"]
    T02["TASK-02 dom_proposal"]
    T03["TASK-03 reg_w1"]
    T04["TASK-04 offered_policy"]
    T05["TASK-05 v6_fixture"]
    T06["TASK-06 api_w1"]
    T07["TASK-07 sql_w1"]
    T08["TASK-08 wire_w1"]
    T09["TASK-09 app_ports_w1"]
    T10["TASK-10 sch_a"]
    T11["TASK-11 prop_app1"]
    T12["TASK-12 prop_repo"]
    T13["TASK-13 sch_b"]
    T14["TASK-14 conform_k1"]
    T15["TASK-15 mcp_core"]
    T16["TASK-16 cli_reads"]
    T17["TASK-17 gui_prop_model"]
    T18["TASK-18 prop_exec_fin"]
    T19["TASK-19 prop_exec_other"]
    T20["TASK-20 conform_k2"]
    T21["TASK-21 conform_k3"]
    T22["TASK-22 mock_fam_a"]
    T23["TASK-23 mock_fam_b"]
    T24["TASK-24 mcp_safety"]
    T25["TASK-25 cli_prop"]
    T26["TASK-26 gui_prop_view"]
    T27["TASK-27 prop_local"]
    T28["TASK-28 contract_suite"]
    T29["TASK-29 exit_a"]
    T30["TASK-30 b_api"]
    T31["TASK-31 b_exec_core"]
    T32["TASK-32 b_read_perf"]
    T33["TASK-33 b_wire"]
    T34["TASK-34 b_exec_int"]
    T35["TASK-35 b_grid_model"]
    T36["TASK-36 b_list_jobs"]
    T37["TASK-37 b_views"]
    T38["TASK-38 b_open"]
    T39["TASK-39 b_inv_list"]
    T40["TASK-40 b_grid_view"]
    T41["TASK-41 b_jobs_ui"]
    T42["TASK-42 b_inv_ui"]
    T43["TASK-43 exit_b"]
    T44["TASK-44 c_lang_be"]
    T45["TASK-45 c_catalog"]
    T46["TASK-46 c_fragments"]
    T47["TASK-47 c_lang_gui"]
    T48["TASK-48 c_literal_rule"]
    T49["TASK-49 c_equiv"]
    T50["TASK-50 c_deadcode"]
    T51["TASK-51 c_it_review"]
    T52["TASK-52 c_a11y"]
    T53["TASK-53 exit_c"]
    T54["TASK-54 d_deps"]
    T55["TASK-55 d_api1"]
    T56["TASK-56 d_api2"]
    T57["TASK-57 tab_csv"]
    T58["TASK-58 loc_parse"]
    T59["TASK-59 search_dom"]
    T60["TASK-60 timer_dom"]
    T61["TASK-61 d_wire"]
    T62["TASK-62 tab_xlsx"]
    T63["TASK-63 d_wire_ui"]
    T64["TASK-64 srch_app"]
    T65["TASK-65 time_app"]
    T66["TASK-66 kb_app"]
    T67["TASK-67 kb_repo"]
    T68["TASK-68 xfer_app"]
    T69["TASK-69 xfer_repo"]
    T70["TASK-70 cal_app"]
    T71["TASK-71 dash_app"]
    T72["TASK-72 srch_local"]
    T73["TASK-73 time_local"]
    T74["TASK-74 kb_local"]
    T75["TASK-75 xfer_local"]
    T76["TASK-76 cal_local"]
    T77["TASK-77 mock_d"]
    T78["TASK-78 g_dash"]
    T79["TASK-79 g_search"]
    T80["TASK-80 g_cal"]
    T81["TASK-81 g_time"]
    T82["TASK-82 g_kb"]
    T83["TASK-83 g_xfer"]
    T84["TASK-84 g_help"]
    T85["TASK-85 cli_d1"]
    T86["TASK-86 cli_d2"]
    T87["TASK-87 cli_d3"]
    T88["TASK-88 mcp_d_tests"]
    T89["TASK-89 conform_d"]
    T90["TASK-90 exit_d"]
    T91["TASK-91 e_api"]
    T92["TASK-92 e_fix_gen"]
    T93["TASK-93 e_engine_a"]
    T94["TASK-94 e_wire"]
    T95["TASK-95 e_engine_b"]
    T96["TASK-96 e_engine_c"]
    T97["TASK-97 e_persist"]
    T98["TASK-98 e_gui"]
    T99["TASK-99 e_local_a"]
    T100["TASK-100 e_local_b"]
    T101["TASK-101 e_cli"]
    T102["TASK-102 conform_e"]
    T103["TASK-103 exit_e"]
    T104["TASK-104 f_win"]
    T105["TASK-105 f_flatpak"]
    T106["TASK-106 f_marker"]
    T107["TASK-107 f_harness"]
    T108["TASK-108 f_ci"]
    T109["TASK-109 z_trace_tool"]
    T110["TASK-110 z_arch_doc"]
    T111["TASK-111 z_canon"]
    T112["TASK-112 z_it_final"]
    T113["TASK-113 z_verify"]
    T114["TASK-114 z_matrix_rows"]
    T115["TASK-115 h_en"]
    T116["TASK-116 h_it"]
    T01 --> T02
    T01 --> T03
    T01 --> T04
    T01 --> T05
    T02 --> T06
    T03 --> T06
    T02 --> T07
    T05 --> T07
    T06 --> T08
    T06 --> T09
    T07 --> T10
    T02 --> T10
    T05 --> T10
    T09 --> T11
    T02 --> T11
    T09 --> T12
    T10 --> T12
    T10 --> T13
    T03 --> T14
    T01 --> T14
    T08 --> T14
    T04 --> T15
    T03 --> T15
    T08 --> T15
    T03 --> T16
    T08 --> T16
    T06 --> T17
    T08 --> T17
    T11 --> T18
    T12 --> T18
    T11 --> T19
    T12 --> T19
    T14 --> T20
    T01 --> T20
    T14 --> T21
    T01 --> T21
    T08 --> T22
    T08 --> T23
    T15 --> T24
    T11 --> T24
    T16 --> T25
    T08 --> T25
    T17 --> T26
    T18 --> T27
    T19 --> T27
    T12 --> T27
    T11 --> T27
    T20 --> T27
    T21 --> T27
    T23 --> T27
    T24 --> T27
    T25 --> T27
    T22 --> T28
    T23 --> T28
    T20 --> T28
    T21 --> T28
    T08 --> T28
    T27 --> T29
    T28 --> T29
    T26 --> T29
    T24 --> T29
    T25 --> T29
    T13 --> T29
    T29 --> T30
    T29 --> T31
    T29 --> T32
    T30 --> T33
    T31 --> T34
    T30 --> T35
    T33 --> T36
    T32 --> T36
    T33 --> T37
    T13 --> T37
    T34 --> T38
    T36 --> T39
    T35 --> T40
    T38 --> T40
    T37 --> T40
    T40 --> T41
    T36 --> T41
    T38 --> T41
    T40 --> T42
    T39 --> T42
    T38 --> T42
    T41 --> T43
    T42 --> T43
    T37 --> T43
    T39 --> T43
    T32 --> T43
    T43 --> T44
    T43 --> T45
    T43 --> T46
    T44 --> T47
    T46 --> T47
    T44 --> T48
    T43 --> T49
    T47 --> T50
    T48 --> T50
    T45 --> T51
    T47 --> T51
    T50 --> T52
    T51 --> T52
    T41 --> T52
    T42 --> T52
    T52 --> T53
    T49 --> T53
    T45 --> T53
    T53 --> T54
    T53 --> T55
    T55 --> T56
    T54 --> T57
    T54 --> T58
    T54 --> T59
    T54 --> T60
    T55 --> T61
    T56 --> T61
    T57 --> T62
    T61 --> T63
    T61 --> T64
    T59 --> T64
    T13 --> T64
    T61 --> T65
    T60 --> T65
    T10 --> T65
    T61 --> T66
    T54 --> T66
    T61 --> T67
    T13 --> T67
    T61 --> T68
    T57 --> T68
    T62 --> T68
    T58 --> T68
    T61 --> T69
    T13 --> T69
    T61 --> T70
    T13 --> T70
    T61 --> T71
    T64 --> T72
    T61 --> T72
    T65 --> T73
    T61 --> T73
    T66 --> T74
    T67 --> T74
    T61 --> T74
    T68 --> T75
    T69 --> T75
    T61 --> T75
    T70 --> T76
    T71 --> T76
    T61 --> T76
    T61 --> T77
    T63 --> T78
    T56 --> T78
    T63 --> T79
    T56 --> T79
    T63 --> T80
    T56 --> T80
    T63 --> T81
    T56 --> T81
    T63 --> T82
    T56 --> T82
    T63 --> T83
    T56 --> T83
    T63 --> T84
    T56 --> T84
    T72 --> T85
    T76 --> T85
    T63 --> T85
    T73 --> T86
    T74 --> T86
    T63 --> T86
    T75 --> T87
    T63 --> T87
    T72 --> T88
    T73 --> T88
    T74 --> T88
    T76 --> T88
    T75 --> T88
    T72 --> T89
    T73 --> T89
    T74 --> T89
    T76 --> T89
    T75 --> T89
    T77 --> T89
    T85 --> T90
    T86 --> T90
    T87 --> T90
    T88 --> T90
    T89 --> T90
    T78 --> T90
    T79 --> T90
    T80 --> T90
    T81 --> T90
    T82 --> T90
    T83 --> T90
    T84 --> T90
    T90 --> T91
    T90 --> T92
    T90 --> T93
    T54 --> T93
    T91 --> T94
    T93 --> T95
    T92 --> T95
    T93 --> T96
    T91 --> T96
    T92 --> T96
    T96 --> T97
    T91 --> T97
    T10 --> T97
    T94 --> T98
    T97 --> T99
    T95 --> T99
    T94 --> T99
    T97 --> T100
    T94 --> T100
    T92 --> T100
    T99 --> T101
    T99 --> T102
    T100 --> T102
    T94 --> T102
    T101 --> T103
    T102 --> T103
    T98 --> T103
    T100 --> T103
    T103 --> T104
    T103 --> T105
    T103 --> T106
    T103 --> T107
    T104 --> T108
    T105 --> T108
    T106 --> T108
    T107 --> T108
    T108 --> T109
    T108 --> T110
    T108 --> T111
    T103 --> T112
    T109 --> T113
    T110 --> T113
    T111 --> T113
    T112 --> T113
    T113 --> T114
    T114 --> T115
    T114 --> T116
```

---

## 3. Execution Waves

### Wave 1 — Phase A (spec W1) - verification of stale carry-over claims

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-01 | Re-verify the two stale M5 carry-over claims by command and fix what still fails | — | — |

### Wave 2 — Phase A - registry, domain, accessor and fixture foundations

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-02 | Domain: proposal states, reasons and effective-state rule | ✓ | TASK-01 |
| TASK-03 | Registry: proposal operations, four CLI flips, MCP class assertion | ✓ | TASK-01 |
| TASK-04 | Backend-local offered() accessor and policy revision accessor | ✓ | TASK-01 |
| TASK-05 | Capture the schema-6 archive fixture before the schema bump | ✓ | TASK-01 |

### Wave 3 — Phase A - backend contract and schema DDL

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-06 | backend-api contract: proposals types and traits, contract helpers, CONTRACT_VERSION 4 | ✓ | TASK-02, TASK-03 |
| TASK-07 | Schema 7: 0007_m6.sql DDL for every M6 table (not yet registered) | ✓ | TASK-02, TASK-05 |

### Wave 4 — Phase A - wiring, ports and schema registration

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-08 | Wire proposals into BusinessBackend, mock directory split and local stubs | ✓ | TASK-06 |
| TASK-09 | Application: proposal ports and module stubs | ✓ | TASK-06 |
| TASK-10 | Persistence: register schema 7, counts, dictionary, MUST_BE_EMPTY | ✓ | TASK-07, TASK-02, TASK-05 |

### Wave 5 — Phase A - proposal services, MCP catalogue, CLI reads, conformance base, GUI model

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-11 | Application: prepare, canonical payload codec, effective-state revalidation | ✓ | TASK-09, TASK-02 |
| TASK-12 | Persistence: proposal repository with transactional execute hook | ✓ | TASK-09, TASK-10 |
| TASK-13 | Persistence: export, inspection, catalogue guard and v6 compatibility | ✓ | TASK-10 |
| TASK-14 | Conformance: typed exemptions, split samples, registry-wide denial test | ✓ | TASK-03, TASK-01, TASK-08 |
| TASK-15 | MCP: tool list, schemas and routing generated from the registry | ✓ | TASK-04, TASK-03, TASK-08 |
| TASK-16 | CLI: document preview (PAM), issuer, template get and resolve | ✓ | TASK-03, TASK-08 |
| TASK-17 | GUI: proposals feature model, worker commands and route registration | ✓ | TASK-06, TASK-08 |

### Wave 6 — Phase A - proposal execution, mocks, MCP safety, CLI proposals, GUI views

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-18 | Application: proposal execution of the nine finance variants | ✓ | TASK-11, TASK-12 |
| TASK-19 | Application: proposal execution of the five price, client and cancel variants | ✓ | TASK-11, TASK-12 |
| TASK-20 | Conformance samples: CRM, pricing, work, quotes, catalog and settings families | ✓ | TASK-14, TASK-01 |
| TASK-21 | Conformance samples: finance, documents, templates, files and backup families | ✓ | TASK-14, TASK-01 |
| TASK-22 | Mock backend: CRM, pricing, work and quotes families through contract helpers | ✓ | TASK-08 |
| TASK-23 | Mock backend: finance, documents, templates, files and proposals families | ✓ | TASK-08 |
| TASK-24 | MCP: structured errors, page bounds, forbidden-class and path-free results | ✓ | TASK-15, TASK-11 |
| TASK-25 | CLI: proposal simulate, create, list and get | ✓ | TASK-16, TASK-08 |
| TASK-26 | GUI: proposal inbox, review diff and outcome views | ✓ | TASK-17 |

### Wave 7 — Phase A - proposal composition and contract suite

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-27 | Backend-local: proposal composition and lifecycle integration tests | ✓ | TASK-18, TASK-19, TASK-12, TASK-11, TASK-20, TASK-21, TASK-23, TASK-24, TASK-25 |
| TASK-28 | Conformance: one generic contract suite on the local and mock backends | ✓ | TASK-22, TASK-23, TASK-20, TASK-21, TASK-08 |

### Wave 8 — Phase A - exit run

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-29 | Exit run for the capability and proposals phase | — | TASK-27, TASK-28, TASK-26, TASK-24, TASK-25, TASK-13 |

### Wave 9 — Phase B (spec W2) - query contract, executor core, read-during-write

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-30 | backend-api contract: typed list queries, cursor v2 binding, view contract | ✓ | TASK-29 |
| TASK-31 | GUI executor core: lanes, job registry, cancel, progress and invalidation table | ✓ | TASK-29 |
| TASK-32 | Persistence: reads while a write is open, and the NFR-01 batch preview FAIL | ✓ | TASK-29 |

### Wave 10 — Phase B - view wiring, executor integration, grid model

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-33 | Wire the view contract: local and mock stubs, application ports | ✓ | TASK-30 |
| TASK-34 | GUI: move all business commands onto the executor, remove demo-era shell items | ✓ | TASK-31 |
| TASK-35 | GUI grid model: sort, filter, column layout, grouping, selection (no drawing) | ✓ | TASK-30 |

### Wave 11 — Phase B - keyset core and job list, saved views, open records

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-36 | Persistence and application: query-bound keyset core and the job list | ✓ | TASK-33, TASK-32 |
| TASK-37 | Saved views: repository, service and local composition | ✓ | TASK-33, TASK-13 |
| TASK-38 | GUI: open-record model keyed by draft id, strip and per-record guards | ✓ | TASK-34 |

### Wave 12 — Phase B - invoice list and grid widget

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-39 | Persistence: invoice list sort, search, date range and total | ✓ | TASK-36 |
| TASK-40 | GUI grid widget: header, keyboard, grouping, selection and saved-view bar | ✓ | TASK-35, TASK-38, TASK-37 |

### Wave 13 — Phase B - jobs and invoices on the shared grid

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-41 | GUI: jobs grid on the shared grid and the job editor | ✓ | TASK-40, TASK-36, TASK-38 |
| TASK-42 | GUI: invoices grid on the shared grid with bulk actions | ✓ | TASK-40, TASK-39, TASK-38 |

### Wave 14 — Phase B - exit run

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-43 | Exit run for the executor and grid phase | — | TASK-41, TASK-42, TASK-37, TASK-39, TASK-32 |

### Wave 15 — Phase C (spec W3) - format setting, catalog gate, fragments registry

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-44 | Backend: regional format setting and language persistence contract | ✓ | TASK-43 |
| TASK-45 | Catalog completeness gate and CI step | ✓ | TASK-43 |
| TASK-46 | GUI i18n: one fragments! registration list | ✓ | TASK-43 |

### Wave 16 — Phase C - language UI, literal rule, equivalence

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-47 | GUI: language and format settings, persisted language, Italian default | ✓ | TASK-44, TASK-46 |
| TASK-48 | Architecture rule: no user-facing sentences in domain and persistence | ✓ | TASK-44 |
| TASK-49 | Italian and English equivalence of authoritative amounts | ✓ | TASK-43 |

### Wave 17 — Phase C - dead-code removal and Italian pass

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-50 | GUI: remove module-wide dead_code allowances | ✓ | TASK-47, TASK-48 |
| TASK-51 | Italian catalogue pass for all new fragments (review status pending) | ✓ | TASK-45, TASK-47 |

### Wave 18 — Phase C - keyboard and accessibility workflows

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-52 | GUI: keyboard-complete primary workflows and AccessKit names | — | TASK-50, TASK-51, TASK-41, TASK-42 |

### Wave 19 — Phase C - exit run

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-53 | Exit run for the UX and i18n phase | — | TASK-52, TASK-49, TASK-45 |

### Wave 20 — Phase D (spec W4) - dependencies and first contract

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-54 | Dependencies and architecture rules for the ancillary and import crates | ✓ | TASK-53 |
| TASK-55 | backend-api contract: search, dashboard, calendar, reminders and time | ✓ | TASK-53 |

### Wave 21 — Phase D - second contract, tabular core and domain pieces

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-56 | backend-api contract: knowledge and transfer | ✓ | TASK-55 |
| TASK-57 | wl-tabular: bounded CSV and JSON, encodings, neutralisation, renderer delegation | ✓ | TASK-54 |
| TASK-58 | Domain: locale-aware decimal and date parsing | ✓ | TASK-54 |
| TASK-59 | Domain: SearchText newtype | ✓ | TASK-54 |
| TASK-60 | Domain: timer interval arithmetic in integer seconds | ✓ | TASK-54 |

### Wave 22 — Phase D - wiring and XLSX

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-61 | Wire ancillary traits: BusinessBackend, mock and local stubs, application ports | ✓ | TASK-55, TASK-56 |
| TASK-62 | wl-tabular: bounded XLSX reader and writer | ✓ | TASK-57 |

### Wave 23 — Phase D - adapter stubs and application services

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-63 | Adapters: GUI and CLI stubs and catalog fragments for the ancillary features | ✓ | TASK-61 |
| TASK-64 | Search: application service and derived FTS5 index | ✓ | TASK-61, TASK-59, TASK-13 |
| TASK-65 | Time tracking: application service and repository | ✓ | TASK-61, TASK-60, TASK-10 |
| TASK-66 | Knowledgebase: application service, Markdown blocks and external-edit detection | ✓ | TASK-61, TASK-54 |
| TASK-67 | Knowledgebase: repository | ✓ | TASK-61, TASK-13 |
| TASK-68 | Transfer: export and structured import application services | ✓ | TASK-61, TASK-57, TASK-62, TASK-58 |
| TASK-69 | Transfer: import run repository | ✓ | TASK-61, TASK-13 |
| TASK-70 | Calendar and reminders: application service, reminder store, notifier port | ✓ | TASK-61, TASK-13 |
| TASK-71 | Dashboard: application service over authoritative finance views | ✓ | TASK-61 |

### Wave 24 — Phase D - backend composition, mocks and GUI features

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-72 | Backend-local: search composition, index catch-up hook and integration tests | ✓ | TASK-64, TASK-61 |
| TASK-73 | Backend-local: time tracking composition and integration tests | ✓ | TASK-65, TASK-61 |
| TASK-74 | Backend-local: knowledgebase composition and integration tests | ✓ | TASK-66, TASK-67, TASK-61 |
| TASK-75 | Backend-local: export, import and account statement composition | ✓ | TASK-68, TASK-69, TASK-61 |
| TASK-76 | Backend-local: calendar, reminders and dashboard composition | ✓ | TASK-70, TASK-71, TASK-61 |
| TASK-77 | Mock backend: search, time, knowledge, calendar, dashboard and transfer families | ✓ | TASK-61 |
| TASK-78 | GUI: dashboard and customisable widget order | ✓ | TASK-63, TASK-56 |
| TASK-79 | GUI: global search box and results | ✓ | TASK-63, TASK-56 |
| TASK-80 | GUI: calendar views, reminders and in-app notifications | ✓ | TASK-63, TASK-56 |
| TASK-81 | GUI: timer, time entries, recovery prompt and apply to job line | ✓ | TASK-63, TASK-56 |
| TASK-82 | GUI: knowledgebase tree, Markdown view, conflict compare and attachments | ✓ | TASK-63, TASK-56 |
| TASK-83 | GUI: export, import wizard, field mapping, error report and account statement | ✓ | TASK-63, TASK-56 |
| TASK-84 | GUI: context help, F1 and guided creation flows | ✓ | TASK-63, TASK-56 |

### Wave 25 — Phase D - CLI, MCP tests and conformance

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-85 | CLI: search, dashboard, calendar and reminder commands | ✓ | TASK-72, TASK-76, TASK-63 |
| TASK-86 | CLI: timer, time and knowledgebase commands | ✓ | TASK-73, TASK-74, TASK-63 |
| TASK-87 | CLI: export and import commands | ✓ | TASK-75, TASK-63 |
| TASK-88 | MCP: ancillary tools tests (list, modes, bounds, results) | ✓ | TASK-72, TASK-73, TASK-74, TASK-76, TASK-75 |
| TASK-89 | Conformance: samples, exemptions and contract suite for the ancillary families | ✓ | TASK-72, TASK-73, TASK-74, TASK-76, TASK-75, TASK-77 |

### Wave 26 — Phase D - exit run

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-90 | Exit run for the ancillary services phase | — | TASK-85, TASK-86, TASK-87, TASK-88, TASK-89, TASK-78, TASK-79, TASK-80, TASK-81, TASK-82, TASK-83, TASK-84 |

### Wave 27 — Phase E (spec W5) - migration contract, fixtures, engine decoding

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-91 | backend-api and application contract: migration operations and dataset origin | ✓ | TASK-90 |
| TASK-92 | Synthetic 5D-shaped TO3000 fixtures, oracles and the FIN-FX-T06 entry | ✓ | TASK-90 |
| TASK-93 | wl-migration: decoding, source values and the mapping sheet | ✓ | TASK-90, TASK-54 |

### Wave 28 — Phase E - wiring and engine stages

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-94 | Wire migration traits: BusinessBackend, mock, local stubs and adapter stubs | ✓ | TASK-91 |
| TASK-95 | wl-migration: inventory, dry run and mapping report | ✓ | TASK-93, TASK-92 |
| TASK-96 | wl-migration: staging rows, deterministic ids, skip denylist and reconciliation | ✓ | TASK-93, TASK-91, TASK-92 |

### Wave 29 — Phase E - persistence staging and GUI

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-97 | Persistence: imported-origin staging, provenance tables and import load | ✓ | TASK-96, TASK-91, TASK-10 |
| TASK-98 | GUI: migration views (inventory, mapping, staging, reconciliation, signoff) | ✓ | TASK-94 |

### Wave 30 — Phase E - backend composition and activation

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-99 | Backend-local: inventory, dry run, staging and report composition | ✓ | TASK-97, TASK-95, TASK-94 |
| TASK-100 | Backend-local: signoff, activation and the FIN-FX-T06 oracle | ✓ | TASK-97, TASK-94, TASK-92 |

### Wave 31 — Phase E - CLI and conformance

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-101 | CLI: migration inventory, dry-run, stage and report | ✓ | TASK-99 |
| TASK-102 | Conformance: migration family samples, mock and contract suite | ✓ | TASK-99, TASK-100, TASK-94 |

### Wave 32 — Phase E - exit run

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-103 | Exit run for the TO3000 import phase | — | TASK-101, TASK-102, TASK-98, TASK-100 |

### Wave 33 — Phase F (spec W6) - packaging artefacts and harnesses

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-104 | Windows installer script: per-user, static C runtime, Italian and English | ✓ | TASK-103 |
| TASK-105 | Flatpak manifest: metainfo, icon, narrow permissions, offline build inputs | ✓ | TASK-103 |
| TASK-106 | Not-releasable marker: RELEASE-STATUS, package.sh injection and the guard check | ✓ | TASK-103 |
| TASK-107 | Native performance and accessibility harnesses (ignored tests writing JSON) | ✓ | TASK-103 |

### Wave 34 — Phase F - CI jobs

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-108 | CI jobs: flatpak, windows-installer, packaged-gates, native-perf, native-a11y, offline | — | TASK-104, TASK-105, TASK-106, TASK-107 |

### Wave 35 — Final - traceability tooling, architecture doc, canon amendment, Italian pass

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-109 | Traceability tooling: evidence rules for PASS, PARTIAL and CI-only gates | ✓ | TASK-108 |
| TASK-110 | Architecture document: new crates, edges, executor, derived search index | ✓ | TASK-108 |
| TASK-111 | UI canon amendment for the OQ-16 and OQ-28 gaps (awaiting ratification) | ✓ | TASK-108 |
| TASK-112 | Italian catalogue pass for the ancillary and migration fragments (review pending) | ✓ | TASK-103 |

### Wave 36 — Final - full verification

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-113 | Full verification run of the milestone | — | TASK-109, TASK-110, TASK-111, TASK-112 |

### Wave 37 — Final - traceability matrix and blockers

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-114 | Traceability matrix rows, open blockers and plan close-out data | — | TASK-113 |

### Wave 38 — Help docs update (advisory)

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-115 | Help update (advisory): English recovery guide, schema 7 and TO3000 payloads | ✓ | TASK-114 |
| TASK-116 | Help update (advisory): Italian recovery guide, schema 7 and TO3000 payloads | ✓ | TASK-114 |

---

## 4. Tasks

### TASK-01 — Re-verify the two stale M5 carry-over claims by command and fix what still fails

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: —
**Spec refs**: FR-18, FR-21, FR-22, OQ-21
**Files in scope**:
- tests/test_package_sources.py
- docs/traceability/README.md
- docs/traceability/requirement-test-matrix.md (preamble only)
- this plan, section 6 (append-only)
**Agent**: test-writer-fixer
**Tech context**: python unittest, traceability docs, conformance sample audit

**Description**:
First task of the milestone; nothing else is sized before its result is recorded. (a) Run `python3 -m unittest tests/test_package_sources.py -v` and record whether it fails today on the `concat!` include. (b) Count the operations that lack a conformance success or refusal sample: run `cargo test -p wl-backend-local --locked --test conformance --test mode_matrix` and list `OperationId::ALL` entries absent from `crates/backend-local/tests/support/samples.rs` that are not exempt (`samples::is_exempt`); record the exact list or "0 missing" as a `[VERIFIED]` line in section 6 with command, date and result. (c) Make `tests/test_package_sources.py` resolve `include*!(concat!(env!("CARGO_MANIFEST_DIR"), "<literal>"))` and concatenations of string literals, and fail with `file:line` on any other computed path (AD-29). (d) Correct the README lines about 51 and 53 and the matrix preamble so they no longer describe fixed M5 items as open. Out of scope: adding samples (tasks TASK-20 and TASK-21 do it from the recorded list).

**Test to write first** (TDD):
```
Python unit tests: file containing `include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/x.typ"))` -> resolved path `<crate dir>/x.typ`; `include_str!(concat!("a/", "b"))` -> `a/b`; plain literal -> unchanged; `include_str!(path_var)` -> test expects a failure whose message contains the file name and line number. The first step stores the pre-change result of the existing test (pass or fail) in section 6.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Section 6 holds one `[VERIFIED]` line per claim (command, date, result); if a claim is already fixed only a regression test is added
- [ ] `python3 -m unittest tests/test_package_sources.py` passes
- [ ] README and matrix preamble list no fixed item as open

---

### TASK-02 — Domain: proposal states, reasons and effective-state rule

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-08, FR-11, FR-12, FR-13, NFR-M6-05
**Files in scope**:
- crates/domain/src/proposal.rs
- crates/domain/src/lib.rs
**Agent**: rust-engineer
**Tech context**: pure domain Rust, state machine, injected clock

**Description**:
Add `ProposalState` (prepared, approved, rejected, executed, stale, expired), `StaleReason` (RevisionChanged, PlanChanged, SourceRevoked, PolicyChanged, DatasetReplaced), a total `transition(from,to)` function, the expiry rule `expires_at = created_at + 24 h`, and `effective_state(stored, now, instance, source_mode, source_policy_rev, current_revs)` evaluating checks in the order of AD-26. Exported `STATE_NAMES` and `REASON_NAMES` const arrays feed the SQL CHECK-mirror test. No I/O, no clock reads.

**Test to write first** (TDD):
```
`fr_prop_02_transition_table`: over all 36 (from,to) pairs only prepared->approved|rejected|stale|expired and approved->executed|stale|expired succeed; every other pair, and any move out of rejected|executed|stale|expired, returns INVALID_TRANSITION. `fr_prop_02_effective_state_*`: now == expires_at -> Expired (FixedClock); policy revision 4 stored, 5 current -> Stale(PolicyChanged); mode ReadOnly -> Stale(SourceRevoked); instance differs -> Stale(DatasetReplaced); a record revision 3 -> 4 -> Stale(RevisionChanged); executed and rejected rows returned unchanged; when several apply the first in AD-26 order wins.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Property: effective_state never returns Executed for a stored state other than approved
- [ ] Exported name arrays are stable strings used by the SQL mirror test

---

### TASK-03 — Registry: proposal operations, four CLI flips, MCP class assertion

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-05, FR-06, FR-09, FR-10, FR-15, FR-17, NFR-M6-04, NFR-M6-14
**Files in scope**:
- crates/backend-api/src/registry.rs
- crates/backend-api/src/plan.rs
- crates/backend-api/tests/registry.rs
- crates/backend-api/tests/m5_contract.rs
- crates/backend-local/tests/m5_templates.rs
- crates/backend-local/tests/mode_matrix.rs
- crates/backend-local/tests/support/samples.rs
- apps/cli/src/commands/mod.rs (temporary pending list only)
- exhaustive-match sites that rustc reports for the new variants (listed in section 6 first)
**Agent**: rust-engineer
**Tech context**: operation registry, capability exposure, compile-time invariant

**Description**:
Add the W1 rows of spec 5.1.1: `proposal.simulate/list/get` (Read, CLI R / MCP R), `proposal.create` (Write, keyed, CLI W / MCP W), `proposal.approve/reject` (Write, Expected, Hidden/Hidden), `proposal.execute` (Financial, Expected, keyed `proposal:<id>`, Hidden/Hidden). Flip CLI exposure of document.preview, issuer.get, template.get, template.resolve from Hidden to Read (MCP stays Hidden) and update the four test sites that pinned Hidden. Add FieldIds `proposal.kind/payload/note`, `RecordKind::Proposal`, `ConsequenceCode::{ProposalPrepared,ProposalExecuted}`. Add the compile-time invariant: class in {Financial, Destructive, Maintenance, Admin, Export} implies MCP Hidden (`const _: () = assert!(...)`). The demo.* MCP exposure is NOT touched here (task TASK-15). Keep every enumerating test green with temporary pending entries for the new operations in mode_matrix, samples and the CLI declared-equals-offered test, each tagged `PENDING(W1)` and removed by the tasks named in section 6.

**Test to write first** (TDD):
```
`fr_cli_01_flipped_reads`: the four operations have CLI Read and MCP Hidden. `fr_mcp_02_class_invariant`: a const fn `mcp_class_ok(&[OperationSpec])` returns true for the real table and false for a literal table containing a Financial row with MCP Write. `fr_prop_01_rows`: proposal.approve/reject/execute are Hidden for CLI and MCP; proposal.create is keyed Write for both; FieldId proposal.payload exists. Existing registry shape tests (declared equals offered, audit derived from class) stay green.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Every temporary pending entry is tagged `PENDING(W1)` and listed in section 6
- [ ] No MCP exposure changed except those of the table

---

### TASK-04 — Backend-local offered() accessor and policy revision accessor

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-01, FR-11, FR-12, NFR-M6-04
**Files in scope**:
- crates/backend-local/src/lib.rs
- crates/backend-local/tests/access_offered.rs
- crates/authorization/src/**
**Agent**: rust-engineer
**Tech context**: authorization policy store, fail-closed read

**Description**:
Add `LocalBackend::offered(ExternalInterface) -> Result<Vec<OperationId>>` that re-reads the policy on every call (Disabled gives an empty list, an unreadable policy store fails closed with ACCESS_DENIED) and `policy_revision(ExternalInterface)` in the authorization crate (the revision changes on every committed policy change, including off then on). No schema change.

**Test to write first** (TDD):
```
`fr_mcp_01_offered_matches_registry`: for MCP mode ReadOnly, ReadWrite and Disabled the returned set equals the set computed independently from registry exposures with `Exposure::permits(mode)` (hand-built expected lists for 3 sample operations plus a full-set comparison). Rewriting the policy file between two calls changes the second result. Corrupt policy file -> ACCESS_DENIED and nothing offered. `fr_prop_02_policy_revision`: revision 4, then off, then on, gives 6, never 4.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No new field or table in access.sqlite

---

### TASK-05 — Capture the schema-6 archive fixture before the schema bump

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: NFR-M6-09, FR-08
**Files in scope**:
- tests/fixtures/archives/v6-plain.zip
- tests/fixtures/archives/v6-plain.README.txt
**Agent**: test-writer-fixer
**Tech context**: archive fixture, backup tooling

**Description**:
Generate `v6-plain.zip` with the same method that produced `v5-plain.zip` (read the header of `crates/backend-local/tests/v5_compat.rs`), from the current schema-6 code, before task TASK-10 changes `SUPPORTED_SCHEMA`. Record the exact generation command, git commit and SHA-256 in the README text file. Synthetic data only. No generator is left in the tree.

**Test to write first** (TDD):
```
Before the bump: restoring v6-plain.zip with the current code gives schema 6 and a DatasetSummary equal to the counts recorded by hand in the README next to the SHA-256. A second generation run gives a byte-identical archive or, if archives embed timestamps, the same table counts.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] v6-plain.zip exists under tests/fixtures/archives with SHA-256 recorded
- [ ] The task ran before any schema-7 change (wave order)

---

### TASK-06 — backend-api contract: proposals types and traits, contract helpers, CONTRACT_VERSION 4

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-02, TASK-03
**Spec refs**: FR-08, FR-09, FR-10, FR-14, FR-19, NFR-M6-14
**Files in scope**:
- crates/backend-api/src/proposals.rs
- crates/backend-api/src/contract.rs
- crates/backend-api/src/lib.rs
- crates/backend-api/tests/proposals.rs
- crates/backend-api/tests/contract.rs
**Agent**: rust-engineer
**Tech context**: typed backend contract, serde deny_unknown_fields

**Description**:
Write spec 5.1.2: `ProposedAction` (14 variants wrapping the existing typed requests), `CreateProposal`, `ProposalView`, `ProposalReview`, `ProposalResult`, `ProposalOutcome`, `ProposalQuery`, traits `ProposalBackend` (CLI, MCP, GUI) and `ProposalReview` (GUI only), declared but NOT yet added to `BusinessBackend` (task TASK-08 does that, so the workspace keeps compiling). Add `contract.rs` helpers shared by backends and the mock: page-bounds check, not-found, revision-conflict, Hidden-for-interface denial. Bump `CONTRACT_VERSION` to 4. No existing field is removed or renamed.

**Test to write first** (TDD):
```
`fr_prop_01_target_exposure`: for each of the 14 `ProposedAction` variants `target()` returns an OperationId whose CLI exposure is Confirm and MCP is Hidden; a table containing a variant that targets an MCP-offered op fails naming the variant. `fr_prop_01_payload_strict`: a JSON payload with an unknown field is rejected; an operation code outside the 14 does not deserialize; a note of 2001 chars fails validation. `fr_arch_06_contract_helpers`: page limit 501 -> page-size refusal, limit 500 ok; revision 7 vs expected 6 -> REVISION_CONFLICT. `CONTRACT_VERSION == 4`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Serialization of ProposalState and StaleReason equals the name arrays exported by TASK-02

---

### TASK-07 — Schema 7: 0007_m6.sql DDL for every M6 table (not yet registered)

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-02, TASK-05
**Spec refs**: FR-08, FR-25, FR-66, NFR-M6-09, NFR-M6-12
**Files in scope**:
- crates/persistence/migrations/0007_m6.sql
- crates/persistence/tests/m6_ddl.rs
**Agent**: dba
**Tech context**: SQLite STRICT DDL, triggers, partial unique index

**Description**:
Write `0007_m6.sql` whole (spec 5.2): act_proposal and act_proposal_target with immutability and transition triggers, ui_saved_view, time_session (partial unique index `one_active`), time_interval, time_entry, time_entry_correction (insert-only), kb_article, kb_attachment, cal_reminder, imp_run, imp_row, mig_run, mig_source_file, mig_id_map, mig_payload, mig_skipped, mig_signoff (insert-only). All tables STRICT, ids `TEXT CHECK(length(id)=32)`, no `*_minor` column, no ALTER of existing tables, no seeded row. The file is NOT registered in the migration chain here (TASK-10 does it); the test applies 0001..0007 on an in-memory database through plain-literal `include_str!`.

**Test to write first** (TDD):
```
`m6_ddl`: all 18 tables exist and are STRICT. act_proposal with kind `vat.report` -> CHECK fails; updating payload or plan_sha256 of a stored proposal -> trigger abort; executed -> approved -> abort; prepared -> executed -> abort. Two time_session rows in states running and paused -> unique violation; one running plus one stopped is allowed. UPDATE of mig_signoff -> abort. imp_row has no column that can hold a cell value. The proposal state CHECK list equals `STATE_NAMES` of TASK-02.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No existing table altered; replaying the chain 0001..0007 twice on a fresh database gives the same schema

---

### TASK-08 — Wire proposals into BusinessBackend, mock directory split and local stubs

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-06
**Spec refs**: FR-09, FR-10, FR-19
**Files in scope**:
- crates/backend-api/src/mock/**
- crates/backend-api/src/lib.rs
- crates/backend-api/tests/mock.rs
- crates/backend-local/src/business/mod.rs
- crates/backend-local/src/business/proposals.rs
- crates/backend-local/src/lib.rs
**Agent**: rust-engineer
**Tech context**: trait composition, mock backend structure

**Description**:
Convert `mock.rs` into `mock/mod.rs` plus one stub file per family (crm, pricing, work, quotes, finance, documents, templates, files, proposals, views, search, time, knowledge, calendar, transfer, migration), behaviour unchanged. Add `ProposalBackend` to the `BusinessBackend` supertrait list. `MockBackend` and `LocalBackend` implement it through per-file functions that return `Unsupported`; `LocalBackend` also implements the GUI-only `ProposalReview` as `Unsupported`. Update the trait-completeness test in `tests/mock.rs` first.

**Test to write first** (TDD):
```
`tests/mock.rs::other_operations_are_unsupported` lists proposal.* as Unsupported on the mock and fails if a listed operation succeeds. `fr_prop_01_local_stub`: `LocalBackend::create_proposal` returns Unsupported (placeholder until TASK-27). Existing mock tests (demo, clients, jobs) pass unchanged.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No behaviour change outside the stubs

---

### TASK-09 — Application: proposal ports and module stubs

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-06
**Spec refs**: FR-08, FR-11, FR-13
**Files in scope**:
- crates/application/src/proposals/**
- crates/application/src/lib.rs
**Agent**: rust-engineer
**Tech context**: application ports, hexagonal boundary

**Description**:
Create `proposals/{mod,ports,prepare,codec,effective}.rs` and `proposals/execute/{mod,finance,other}.rs`. `ports.rs` defines the object-safe ports: `ProposalStore` (insert, get, list, transition, `mark_executed_in_tx`), `PolicySource` (mode and revision per interface), `RevisionLookup`, `DryRunner` (target dry run returning plan and digest), `Executor`. `execute/mod.rs` holds the exhaustive wildcard-free `match` over the 14 `ProposedAction` variants delegating to stub functions in `finance.rs` (9 variants) and `other.rs` (5 variants) that return `Unsupported`. The other files are empty stubs so later tasks own them without touching `mod.rs`.

**Test to write first** (TDD):
```
`fr_prop_01_ports_object_safe`: an in-memory fake implementing every port compiles and is used as `&dyn`. `fr_prop_02_dispatch_table`: a test table lists each of the 14 variants with the module (`finance` or `other`) that must handle it; the dispatch returns that module stub marker for each. Adding a 15th variant fails compilation (exhaustive match).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No wildcard arm in the dispatch match

---

### TASK-10 — Persistence: register schema 7, counts, dictionary, MUST_BE_EMPTY

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-07, TASK-02, TASK-05
**Spec refs**: FR-08, FR-25, NFR-M6-09
**Files in scope**:
- crates/persistence/src/migrations.rs
- crates/persistence/src/migration_tests.rs
- crates/persistence/src/records.rs
- crates/persistence/src/bulk_load.rs (MUST_BE_EMPTY list only)
- crates/persistence/src/dictionary/mod.rs
- crates/persistence/src/dictionary/m6.rs
- crates/persistence/src/repo/mod.rs
- crates/persistence/src/repo/{proposals,views,time,knowledge,reminders,transfer,migration}.rs (empty stubs)
- crates/domain/src/summary.rs
- crates/application/src/reconcile.rs
- crates/backend-local/tests/v3_compat.rs
- crates/backend-local/tests/v4_compat.rs
- crates/backend-local/tests/v5_compat.rs
**Agent**: rust-engineer
**Tech context**: migration chain, archive fingerprint, DatasetSummary

**Description**:
Register `0007_m6.sql` in the chain, `SUPPORTED_SCHEMA = 7`, refresh the archive fingerprint, add 18 `RecordCounts` fields with `#[serde(default)]` and the DatasetSummary pinned JSON, count them in `records.rs` and `reconcile.rs`, add each table to `MUST_BE_EMPTY`, write dictionary entries (`dictionary/m6.rs`), and create empty repository stub files so later tasks never edit `repo/mod.rs`. Update the v3/v4/v5 compatibility expectations (upgrade now ends at 7 with one `schema.migrate` audit row). Do not touch bulk_load.rs beyond the list; no DDL.

**Test to write first** (TDD):
```
`fr_arch_06_schema7`: `SUPPORTED_SCHEMA == 7`; a fresh database reports all 18 new count fields as 0; pinned DatasetSummary JSON written without the new fields deserializes to zeros; every new table is in `MUST_BE_EMPTY` and has a dictionary entry; the fingerprint recomputed by the test from the chain equals the pinned constant. v3, v4 and v5 compat tests pass with schema 7.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Migration remains additive and forward-only; old binaries refuse schema 7 as today

---

### TASK-11 — Application: prepare, canonical payload codec, effective-state revalidation

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-09, TASK-02
**Spec refs**: FR-08, FR-09, FR-11, FR-12, NFR-M6-05
**Files in scope**:
- crates/application/src/proposals/prepare.rs
- crates/application/src/proposals/codec.rs
- crates/application/src/proposals/effective.rs
**Agent**: rust-engineer
**Tech context**: use-case service with ports, canonical JSON, SHA-256

**Description**:
Implement prepare (run the target dry run through `DryRunner`, store canonical payload with sorted keys and decimals as strings, SHA-256 of payload and plan, expected revisions of every affected record, source interface, source policy revision, dataset instance, `expires_at = created + 24 h`; write only the proposal rows and one audit row `proposal.create`), approve and reject, and effective-state computation on every read in the order of AD-26. Test seam: failure injection on `PolicySource` (EC-12).

**Test to write first** (TDD):
```
`fr_prop_01_prepare_inert`: with fakes, prepare stores exactly one proposal insert plus one audit row and calls no number allocator, ledger or business writer (fake counters stay 0). Payload of 256 KiB + 1 byte -> VALIDATION_FAILED, nothing stored; same key with a different payload -> IDEMPOTENCY_KEY_REUSED; target dry run failing with NOT_FOUND -> that code, nothing stored. `fr_prop_02_effective_on_read`: PolicySource failing -> ACCESS_DENIED and stored state unchanged; the canonical codec gives byte-identical output on two runs.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No business write path is reachable from prepare (it takes only the proposal ports)

---

### TASK-12 — Persistence: proposal repository with transactional execute hook

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-09, TASK-10
**Spec refs**: FR-08, FR-13, NFR-M6-09
**Files in scope**:
- crates/persistence/src/repo/proposals.rs
- crates/persistence/tests/m6_proposals_repo.rs
**Agent**: rust-engineer
**Tech context**: rusqlite repository, keyset paging, transactions

**Description**:
Implement the `ProposalStore` port over `act_proposal` and `act_proposal_target`: insert with unique idempotency key, get, keyset list by state and source (page 100, max 500), revision-checked transitions, and `mark_executed_in_tx` that runs a business closure and the `executed` transition in one transaction (rollback of both on failure).

**Test to write first** (TDD):
```
`fr_prop_02_repo_roundtrip`: insert -> get returns equal payload bytes and sha256; transition prepared->approved bumps revision 1->2; a second transition with expected revision 1 -> REVISION_CONFLICT. Updating payload directly -> trigger error surfaces as a typed error. `mark_executed_in_tx` with a failing closure -> row still `approved` and no business row written (uses `failing_store`). A list of 120 rows pages 100 + 20 in stable order.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No SQL outside crates/persistence

---

### TASK-13 — Persistence: export, inspection, catalogue guard and v6 compatibility

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-10
**Spec refs**: FR-08, FR-25, NFR-M6-09
**Files in scope**:
- crates/persistence/src/export.rs (new tables only)
- crates/persistence/src/inspection.rs
- crates/persistence/tests/m6_catalogue_guard.rs
- crates/backend-local/tests/v6_compat.rs
**Agent**: rust-engineer
**Tech context**: archive export CSV, inspection, guard tests

**Description**:
Export one CSV per new table (`definition`, `payload`, `plan` and `mapping` columns as JSON text), report the new counts in `inspection.rs`, add the guard test that lists every table in `sqlite_master` and fails when one is missing from the counted catalogue, the export list or `MUST_BE_EMPTY`, and add `v6_compat.rs` that restores `v6-plain.zip`.

**Test to write first** (TDD):
```
`m6_catalogue_guard`: a seeded extra table `zz_test` makes the guard fail naming `zz_test`; the real schema passes. `fr_arch_06_export_new_tables`: a backup of a database with one proposal row exports `export/csv/act_proposal.csv` with the payload as JSON text, and restoring that archive gives equal counts. `v6_compat`: restoring v6-plain.zip upgrades to 7, the summary equals the v6 pinned counts plus zeros for new fields, and exactly one extra `schema.migrate` audit row exists.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The CSV renderer itself is untouched (task TASK-57 owns it later)

---

### TASK-14 — Conformance: typed exemptions, split samples, registry-wide denial test

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-03, TASK-01, TASK-08
**Spec refs**: FR-05, FR-18
**Files in scope**:
- crates/backend-local/tests/conformance.rs (module split only)
- crates/backend-local/tests/mode_matrix.rs
- crates/backend-local/tests/support/**
**Agent**: test-writer-fixer
**Tech context**: conformance suite, mode matrix, typed exemption enum

**Description**:
Replace the hard-coded `matches!` exemption list in `mode_matrix.rs` by a closed `Exemption { reason: ExemptionReason }` enum (desktop action, GUI-only chooser input, GUI-only maintenance). Split `support/samples.rs` mechanically into `support/samples/{mod,crm,pricing,work,quotes,finance,documents,templates,files,backup,proposals}.rs`, behaviour unchanged, so TASK-20 and TASK-21 own disjoint files. Add the registry-wide denial test. Do not hard-code demo.* MCP expectations: derive them from the registry (task TASK-15 changes that row in this wave).

**Test to write first** (TDD):
```
`fr_cap_01_unknown_denied`: for every OperationId x mode x {cli, mcp} a Hidden operation is refused with ACCESS_DENIED and the audit row count is unchanged; names `job_list ` (trailing space), `JOB.LIST`, `../job.list` and a name containing a NUL byte are refused as unknown. `fr_arch_06_exemption_enum`: an operation with neither samples nor an `Exemption` fails the test naming it; the old `matches!` list no longer exists (grep assertion in the test).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Temporary PENDING(W1) lists remain until TASK-20, TASK-21 and TASK-27 remove them

---

### TASK-15 — MCP: tool list, schemas and routing generated from the registry

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-04, TASK-03, TASK-08
**Spec refs**: FR-01, FR-02, FR-06, FR-17, NFR-M6-04, NFR-M6-14
**Files in scope**:
- apps/mcp/**
- crates/backend-api/src/registry.rs (demo.* MCP exposure row only)
- crates/backend-api/tests/registry.rs (that row only)
**Agent**: rust-engineer
**Tech context**: rmcp 3.12 server, JSON Schema, exhaustive match

**Description**:
Split `main.rs` into `server.rs`, `tools.rs`, `schema.rs`, `errors.rs` (empty stub for TASK-24). `tools/list` = `LocalBackend::offered(Mcp)` mapped to tool names (code with `.` replaced by `_`); routing is one exhaustive wildcard-free match over `OperationId` in `tools.rs`; input schemas are one exhaustive match in `schema.rs` built from shared fragments with `additionalProperties:false`. Remove the hand-written demo list and set demo.* MCP exposure to Hidden. Tool results stay `{result}`.

**Test to write first** (TDD):
```
`fr_mcp_01_list_equals_offered`: for Disabled, ReadOnly, ReadWrite the advertised names equal the offered set mapped by the name rule; the name mapping is injective over `OperationId::ALL`. `fr_mcp_01_schema`: for each tool, schema properties = `mcp_fields` plus envelope (`id`; `expected_revision` integer 0..2^53 for Expected writes; `idempotency_key` 1..=128 for keyed writes; `limit` 1..=100 and `cursor` <= 512 for lists). Unknown tool -> UNKNOWN_TOOL and unknown argument -> UNKNOWN_ARGUMENT with the session continuing; in ReadOnly `proposal_create` is absent and refused by name. demo tools are not listed.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Existing stdio protocol tests are migrated off the demo tools and pass

---

### TASK-16 — CLI: document preview (PAM), issuer, template get and resolve

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-03, TASK-08
**Spec refs**: FR-15, FR-16, FR-17
**Files in scope**:
- apps/cli/**
**Agent**: rust-engineer
**Tech context**: clap CLI, Netpbm PAM stdout stream, terminal refusal

**Description**:
Add `document preview <id> [--page N] [--language it|en]` writing a Netpbm PAM stream (P7, DEPTH 4, MAXVAL 255, TUPLTYPE RGB_ALPHA, one image per page) to stdout only, refused with STDOUT_IS_TERMINAL (exit 2) on a terminal through an injectable terminal flag (test seam OQ-42); `--format json` prints page count, sizes and SHA-256 only; no path option. Add the `issuer get` noun and `template get <id>`, `template resolve --type T [--client C]`. Remove the PENDING(W1) entries for the four flips.

**Test to write first** (TDD):
```
`fr_cli_01_preview_pam`: with a stdout that is not a terminal, output starts with `P7`, contains `TUPLTYPE RGB_ALPHA` and `ENDHDR`, and total length = header + width*height*4 for each page of a synthetic 2-page document. Terminal flag set -> exit code 2 and nothing on stdout. `--output x` -> clap usage error. `--format json` contains no pixel data. `template resolve --type invoice --client C1` prints the same template id as `template.resolve` called through the backend. Declared-equals-offered test passes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] MCP exposure of the four operations stays Hidden (asserted)

---

### TASK-17 — GUI: proposals feature model, worker commands and route registration

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-06, TASK-08
**Spec refs**: FR-14, FR-10
**Files in scope**:
- apps/gui/src/features/proposals/mod.rs
- apps/gui/src/features/proposals/model.rs
- apps/gui/src/features/proposals/intent.rs
- apps/gui/src/worker.rs
- apps/gui/src/app.rs
- apps/gui/src/features/mod.rs
- apps/gui/src/shell/routes.rs
- apps/gui/src/i18n/mod.rs
- locales/it/LC_MESSAGES/fragments/proposals.po (header only)
- locales/en/LC_MESSAGES/fragments/proposals.po (header only)
- locales/fragments/proposals.pot (header only)
**Agent**: rust-engineer
**Tech context**: egui app model, worker command/event, latest-wins replies

**Description**:
Add the proposals feature model (list, selected review, outcome), intents, and worker commands `ListProposals`, `ReviewProposal`, `Approve`, `Reject`, `Execute` calling `ProposalBackend` and `ProposalReview`; register the route and the empty catalog fragment (locate the real fragment paths with `ls locales`); after an executed outcome mark finance, clients and jobs modules stale. The GUI holds no financial formula and takes `executable` from the backend review.

**Test to write first** (TDD):
```
`fr_prop_01_gui_model`: with a fake backend, `Execute` replying `Stale(PolicyChanged)` -> model stores the reason code and offers no retry; a late reply from an older generation is discarded; an `Executed` outcome marks the three modules stale; `Approve` is emitted only when the review says `executable`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No SQL and no amount arithmetic in the feature
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-18 — Application: proposal execution of the nine finance variants

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-11, TASK-12
**Spec refs**: FR-11, FR-13, NFR-M6-05
**Files in scope**:
- crates/application/src/proposals/execute/finance.rs
**Agent**: rust-engineer
**Tech context**: finance use cases, idempotency, plan tokens

**Description**:
Implement execution for InvoiceIssue, CreditNoteIssue, PaymentRecord, RefundRecord, PaymentAllocate, RefundAllocate, AdjustmentRecord, BatchInvoiceCommit and BatchPaymentCommit: recompute in the AD-26 order (state approved, not expired, dataset instance, source mode and policy revision, expected revisions, fresh dry run equals stored plan digest), then call the same application use case as the GUI action with the fresh plan token and idempotency key `proposal:<id>`, inside `mark_executed_in_tx`. A business failure leaves the proposal `approved` with `last_failure`.

**Test to write first** (TDD):
```
`fr_prop_02_execute_fin_*` against fake ports: for each of the 9 variants a payload executed through the proposal path calls the same use-case entry point as the direct GUI path with identical arguments (recorded call log compared); repeating execute with the same key returns the same result and the fake business writer is called once; a changed record revision -> `Stale(RevisionChanged)` and zero writer calls; a use-case error NOT_FOUND -> outcome Failed(NOT_FOUND), state stays approved, last_failure set.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Idempotency key is exactly `proposal:<id>`

---

### TASK-19 — Application: proposal execution of the five price, client and cancel variants

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-11, TASK-12
**Spec refs**: FR-11, FR-13
**Files in scope**:
- crates/application/src/proposals/execute/other.rs
**Agent**: rust-engineer
**Tech context**: pricing, crm and work use cases

**Description**:
Implement execution for PriceUpdate, PriceCopyToClient, ClientArchive, ProjectCancel and JobCancel with the same revalidation order and unit-of-work as TASK-18, calling `pricing.rs`, `crm.rs` and `work.rs` use cases.

**Test to write first** (TDD):
```
`fr_prop_02_execute_other_*` against fake ports: each of the 5 variants calls its use case once with the stored payload and fresh token; a stale expected revision on JobCancel -> `Stale(RevisionChanged)` with zero writes; ClientArchive of a client with open balance returns the use case refusal as Failed(code) and the proposal stays approved.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No wildcard match; compiles only with all 14 variants handled across both execute files

---

### TASK-20 — Conformance samples: CRM, pricing, work, quotes, catalog and settings families

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-14, TASK-01
**Spec refs**: FR-18
**Files in scope**:
- crates/backend-local/tests/support/samples/crm.rs
- crates/backend-local/tests/support/samples/pricing.rs
- crates/backend-local/tests/support/samples/work.rs
- crates/backend-local/tests/support/samples/quotes.rs
**Agent**: test-writer-fixer
**Tech context**: conformance samples, typed exemptions

**Description**:
From the missing-sample list recorded by task TASK-01 in section 6 (the owner recorded 57 operations; the recorded list is authoritative), add a success sample and a refusal sample, or a typed `Exemption`, for every listed operation of the CRM, pricing, work, quotes, catalog and settings families. If the recorded list holds none of these, add only regression assertions that the family has complete coverage.

**Test to write first** (TDD):
```
For each listed operation: the success sample executed through the CLI and MCP gates in the allowed mode returns Ok and writes exactly the audit rows the registry derives from its class; the refusal sample (wrong revision, unknown id or Hidden interface) returns the expected code (REVISION_CONFLICT, NOT_FOUND or ACCESS_DENIED). `fr_arch_06_family_complete_crm`: the family has zero operations without sample or exemption.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The family list in section 6 shrinks to zero for these families

---

### TASK-21 — Conformance samples: finance, documents, templates, files and backup families

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-14, TASK-01
**Spec refs**: FR-18, FR-15
**Files in scope**:
- crates/backend-local/tests/support/samples/finance.rs
- crates/backend-local/tests/support/samples/documents.rs
- crates/backend-local/tests/support/samples/templates.rs
- crates/backend-local/tests/support/samples/files.rs
- crates/backend-local/tests/support/samples/backup.rs
**Agent**: test-writer-fixer
**Tech context**: conformance samples, document preview and template reads

**Description**:
Same as TASK-20 for the finance, documents, templates, files and backup families, and add success and refusal samples for the four flipped reads (document.preview, issuer.get, template.get, template.resolve) with CLI Read and MCP Hidden; remove their PENDING(W1) entries.

**Test to write first** (TDD):
```
`fr_cli_01_flipped_samples`: each of the four reads succeeds for the CLI in ReadOnly mode and is refused for MCP with ACCESS_DENIED; refusal for an unknown template id is NOT_FOUND. `fr_arch_06_family_complete_fin`: zero operations without sample or exemption in these families.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] PENDING(W1) entries for the four flips are removed

---

### TASK-22 — Mock backend: CRM, pricing, work and quotes families through contract helpers

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-08
**Spec refs**: FR-19
**Files in scope**:
- crates/backend-api/src/mock/crm.rs
- crates/backend-api/src/mock/pricing.rs
- crates/backend-api/src/mock/work.rs
- crates/backend-api/src/mock/quotes.rs
- crates/backend-api/tests/mock_families_a.rs
**Agent**: rust-engineer
**Tech context**: in-memory mock, shared contract helpers

**Description**:
Implement the mock for the four families using only `wl_backend_api::contract` helpers and a plain in-memory map; the mock holds no business rule (no totals, numbering or status logic).

**Test to write first** (TDD):
```
`fr_arch_06_mock_a`: for each method an unknown id -> NOT_FOUND; a stale expected revision -> REVISION_CONFLICT; page limit 501 -> page-size refusal; the Hidden-for-interface denial matches the registry; trait-completeness test no longer lists these families as Unsupported.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No arithmetic on money in the mock

---

### TASK-23 — Mock backend: finance, documents, templates, files and proposals families

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-08
**Spec refs**: FR-19
**Files in scope**:
- crates/backend-api/src/mock/finance.rs
- crates/backend-api/src/mock/documents.rs
- crates/backend-api/src/mock/templates.rs
- crates/backend-api/src/mock/files.rs
- crates/backend-api/src/mock/proposals.rs
- crates/backend-api/tests/mock_families_b.rs
**Agent**: rust-engineer
**Tech context**: in-memory mock, shared contract helpers

**Description**:
Same rules as TASK-22 for the remaining existing families plus the proposal family (create, get, list, simulate; the GUI-only review trait stays Unsupported on the mock).

**Test to write first** (TDD):
```
`fr_arch_06_mock_b`: unknown proposal id -> NOT_FOUND; list with limit 501 -> refusal; `create_proposal` twice with the same key and different payload -> IDEMPOTENCY_KEY_REUSED; document.preview on an unknown document -> NOT_FOUND.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No financial formula in the mock

---

### TASK-24 — MCP: structured errors, page bounds, forbidden-class and path-free results

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-15, TASK-11
**Spec refs**: FR-03, FR-04, FR-06, FR-07, NFR-M6-04
**Files in scope**:
- apps/mcp/src/errors.rs
- apps/mcp/tests/m6_mcp_safety.rs
- apps/mcp/tests/stdio_protocol.rs
**Agent**: rust-engineer
**Tech context**: rmcp structured_error, property tests over the registry

**Description**:
Implement `errors.rs`: every failure is `CallToolResult::structured_error({code, reason?})` with no free text; only ACCESS_DENIED ends the session (existing `ends_session`). Enforce `MCP_MAX_PAGE_SIZE = 100` (default 50) and opaque cursors. Add the property test over `OperationId::ALL` and all modes, and the result walker.

**Test to write first** (TDD):
```
`fr_mcp_01_page_bounds`: `limit` 100 ok, 101 -> code INVALID_REQUEST reason PAGE_SIZE, no data. `fr_mcp_01_error_shape`: NOT_FOUND returns structured {code} and the session continues; after policy revocation the next call returns ACCESS_DENIED and the session ends. `fr_mcp_02_property`: for every OperationId and mode, no tool exists or is callable for class Financial, Destructive, Maintenance, Admin or Export, including aliases `job.list`, `JOB_LIST` and a trailing space. `fr_mcp_02_result_walker`: no result key named `bytes`, `path`, `external_path` or `content_base64` and no string value that parses as an absolute host path (`/etc/x`, `C:\x`, `\\srv\x`).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] 0 advertised tools of a forbidden class in any mode

---

### TASK-25 — CLI: proposal simulate, create, list and get

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-16, TASK-08
**Spec refs**: FR-09, FR-10
**Files in scope**:
- apps/cli/**
**Agent**: rust-engineer
**Tech context**: clap CLI, typed input files

**Description**:
Add `proposal simulate|create --input F [--idempotency-key K]` and `proposal list|get`; there is no approve, reject or execute subcommand. Remove the remaining PENDING(W1) CLI entries.

**Test to write first** (TDD):
```
`fr_prop_01_cli_*` with the mock backend: `proposal simulate` writes nothing (mock store count unchanged) and prints the plan; `proposal create` prints a view with state `prepared`; `proposal approve` -> clap usage error, exit 2; in Read-only mode `create` -> exit code mapped to ACCESS_DENIED; declared-equals-offered test passes with an empty pending list.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] CLI pending list is empty

---

### TASK-26 — GUI: proposal inbox, review diff and outcome views

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-17
**Spec refs**: FR-14, FR-10, FR-57
**Files in scope**:
- apps/gui/src/features/proposals/view.rs
- apps/gui/src/features/proposals/review.rs
- apps/gui/src/features/proposals/tests.rs
- locales/it/LC_MESSAGES/fragments/proposals.po
- locales/en/LC_MESSAGES/fragments/proposals.po
- locales/fragments/proposals.pot
**Agent**: rust-engineer
**Tech context**: egui views V100 V101 V102 V135, canon components C75 C76 C90

**Description**:
Draw the proposal list (V100), the review with before/after from the stored `Plan` and the fresh plan (V101/V102) and the outcome/stale panel (V135) per canon C75, C76, C90, C43, C47, C51. Approve, Reject and Execute are keyboard reachable; stale and expired show the reason code text from the catalog. All strings in Italian and English with contexts and named placeholders; the Italian review status is recorded pending.

**Test to write first** (TDD):
```
`fr_prop_01_gui_view`: AccessKit tree of the review has named nodes for Approve, Reject, Execute and each target record; Execute is disabled when `executable` is false; with a stale outcome the panel shows catalog text for PolicyChanged in IT and EN with identical placeholder sets; Tab order reaches Approve then Execute; amounts displayed equal the plan fields (no arithmetic in the view).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity test passes for the proposals fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V100, V101, V102, V135, C75, C76, C90 (components and views as named in the spec GUI scope table).

---

### TASK-27 — Backend-local: proposal composition and lifecycle integration tests

**Wave**: 7
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-18, TASK-19, TASK-12, TASK-11, TASK-20, TASK-21, TASK-23, TASK-24, TASK-25
**Spec refs**: FR-08, FR-09, FR-10, FR-11, FR-12, FR-13, NFR-M6-05, NFR-M6-09
**Files in scope**:
- crates/backend-local/src/business/proposals.rs
- crates/backend-local/tests/m6_proposals.rs
- crates/backend-local/tests/mode_matrix.rs (remove proposal PENDING entries)
- crates/backend-local/tests/support/samples/proposals.rs
**Agent**: rust-engineer
**Tech context**: composition root, transactions, crash injection, backup round trip

**Description**:
Wire the ports to persistence and the authorization crate in `business/proposals.rs` (gate: mode Read & write, operation offered, fields allowed; nested payload checked against the target request, not the caller allowlist), implement `ProposalBackend` and the GUI-only `ProposalReview`, and write the end-to-end tests with a seam that fails the policy store between its commit and the proposal update (EC-12).

**Test to write first** (TDD):
```
`fr_prop_01_lifecycle`: MCP caller in Read & write creates a proposal for InvoiceIssue; counted business tables, numbers and ledger rows are unchanged except act_proposal* and one `proposal.create` audit row; GUI caller approves then executes: the invoice exists once with the next number. CLI create in Read-only -> ACCESS_DENIED, nothing stored. `fr_prop_02_stale_*`: a job revision change -> Stale(RevisionChanged); policy off then on -> Stale(PolicyChanged); policy disabled -> Stale(SourceRevoked); restore of a backup -> proposals inert Stale(DatasetReplaced); now = expires_at -> Expired; execute twice -> one effect. EC-12: policy commit succeeds, update fails -> reading the proposal still shows stale and execute performs nothing. No registry operation lets CLI or MCP approve, reject or execute. A backup then restore carries proposal rows (NFR-M6-09).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] mode_matrix PENDING(W1) entries for proposal operations are removed
- [ ] No M6 test uses the clock outside FixedClock

---

### TASK-28 — Conformance: one generic contract suite on the local and mock backends

**Wave**: 7
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-22, TASK-23, TASK-20, TASK-21, TASK-08
**Spec refs**: FR-19, FR-05
**Files in scope**:
- crates/backend-local/tests/conformance.rs
**Agent**: test-writer-fixer
**Tech context**: generic test over BusinessBackend, divergence detection

**Description**:
Add `TASK-28<B: BusinessBackend>` checking unknown field refused, page bounds, cursor binding (skipped until the cursor v2 task lands, marked in section 6), not-found code, revision-conflict code and Hidden-for-interface denial for each operation family, and run it for `LocalBackend` and `MockBackend`.

**Test to write first** (TDD):
```
`fr_arch_06_contract_suite`: the same cases pass for both backends for clients, quotes, pricing, finance, documents, templates, files and proposals; a deliberately divergent mock wrapper (returns Ok where local refuses) makes the suite fail naming operation and case; the trait-completeness test in tests/mock.rs lists no unexpected Unsupported operation.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Families added in later waves are appended by their own tasks

---

### TASK-29 — Exit run for the capability and proposals phase

**Wave**: 8
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-27, TASK-28, TASK-26, TASK-24, TASK-25, TASK-13
**Spec refs**: FR-01..FR-22 exit evidence, NFR-M6-14
**Files in scope**:
- docs/traceability/m6-run-log.md (append)
- this plan, section 6 (append-only)
- formatting-only changes from `cargo fmt --all` (single-task wave)
**Agent**: test-writer-fixer
**Tech context**: verification run, evidence recording

**Description**:
Run the exit commands and record each with command, git commit, environment and result in `docs/traceability/m6-run-log.md` (create the file if absent): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `python3 tests/check_architecture.py`, `python3 tests/check_traceability.py`, `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py`. If cargo fmt --check fails, run `cargo fmt --all` (allowed because no parallel task exists) and rerun. Any other failure is recorded and escalated, never fixed outside scope; nothing is recorded PASS without the run.

**Test to write first** (TDD):
```
The run-log section for this phase lists six commands each with exit code; a command that was not run is written `not run` with the reason. `python3 tests/check_traceability.py` accepts the file.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] All six commands recorded with result
- [ ] Failures, if any, are listed as blockers in section 6

---

### TASK-30 — backend-api contract: typed list queries, cursor v2 binding, view contract

**Wave**: 9
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-29
**Spec refs**: FR-23, FR-24, FR-25, FR-31, FR-33, FR-60
**Files in scope**:
- crates/backend-api/src/query.rs
- crates/backend-api/src/views.rs
- crates/backend-api/src/registry.rs
- crates/backend-api/src/error.rs
- crates/backend-api/src/contract.rs
- crates/backend-api/src/lib.rs
- crates/backend-api/tests/query_v2.rs
- crates/backend-api/tests/views.rs
- crates/backend-local/tests/mode_matrix.rs (typed exemptions for view.*)
- compiler-reported construction sites of JobQuery, InvoiceQuery and Page in apps/** and crates/** (listed in section 6 first; mechanical `..Default::default()` or `total: None` only)
**Agent**: rust-engineer
**Tech context**: typed query contract, keyset cursor, additive serde

**Description**:
Implement spec 5.1.4 lists and views: `SortSpec<K>`, `DateRange<F>`, `JobSortKey`, `JobDateField`, `InvoiceSortKey`, `InvoiceDateField`; additive `sort`, `search`, `date` fields (all `#[serde(default)]`) on `JobQuery` and `InvoiceQuery`; `Page<T>.total: Option<u64>`; cursor v2 `{v,op,qh,key,id}` (<= 512 ASCII bytes) with `qh` = first 16 bytes of SHA-256 of the canonical query without paging, plus `contract::verify_cursor`; `ViewKind`, `ViewDefinition v1`, `SavedView`, `ViewAdmin` (GUI-only trait); registry rows `view.list`, `view.save`, `view.rename`, `view.delete` (CLI and MCP Hidden, typed exemptions in mode_matrix); error codes CURSOR_MISMATCH, VIEW_NAME_TAKEN, VIEW_DEFINITION_INVALID, SEARCH_QUERY_INVALID.

**Test to write first** (TDD):
```
`fr_ux_02_cursor_binding`: a cursor issued for query Q1 presented with Q2 (different sort key or filter) -> CURSOR_MISMATCH; presented to `invoice.list` when issued by `job.list` -> CURSOR_MISMATCH; the same query round-trips; cursor of 513 bytes refused. `fr_ux_02_query_defaults`: JSON `{}` deserializes to default sort DeadlineAt asc (jobs) and IssueOn desc (invoices); unknown sort key refused. `fr_ux_02_view_definition`: ViewDefinition with unknown version 2 -> VIEW_DEFINITION_INVALID; name of 81 chars refused.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No existing field removed or renamed; CONTRACT_VERSION stays 4 (additive)

---

### TASK-31 — GUI executor core: lanes, job registry, cancel, progress and invalidation table

**Wave**: 9
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-29
**Spec refs**: FR-35, FR-36, FR-37, FR-38, NFR-M6-02
**Files in scope**:
- apps/gui/src/executor/**
**Agent**: rust-engineer
**Tech context**: thread lanes, CancelToken, ProgressSink, egui request_repaint

**Description**:
New module `executor/`: Read lane (2 threads), Write lane (1 thread, serialised), `JobId`, `CancelToken`, a `ProgressSink` forwarding `OperationStage`, completion event followed by `request_repaint` (no polling), latest-wins per target, and one exhaustive wildcard-free `OperationId -> &[Module]` invalidation table replacing the hand lists. Not yet connected to `worker.rs` (task TASK-34).

**Test to write first** (TDD):
```
`fr_ux_05_executor_*` with a fake backend: a Write job blocked on a latch does not block two Read jobs, which complete in under 500 ms; `cancel()` on a queued write job is acknowledged in under 1 s and the job never starts; progress events arrive in stage order per job and stale events of a finished job are dropped; completion calls the injected repaint hook exactly once; the invalidation table maps `invoice.issue` to {invoices, accounts, payments, documents} (hand-listed expected) and the match has no wildcard arm.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No GUI thread blocking call in the executor API

---

### TASK-32 — Persistence: reads while a write is open, and the NFR-01 batch preview FAIL

**Wave**: 9
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-29
**Spec refs**: FR-37, NFR-M6-01, NFR-M6-02, OQ-15
**Files in scope**:
- crates/persistence/src/store.rs
- crates/persistence/src/repo/finance/batch.rs
- crates/application/src/finance/batch.rs
- crates/persistence/tests/m6_read_during_write.rs
- crates/backend-local/tests/nfr01_m6_batch.rs
**Agent**: rust-engineer
**Tech context**: SQLite WAL read connections, batch preview performance

**Description**:
(a) Ensure a list read is served on its own read connection under WAL while a long write transaction is open; add a small read pool only if `store.rs` serialises connections (test seam: hook that holds a write transaction open, OQ-42). (b) Reproduce the recorded FAIL (500-job batch preview over 2 s) with a synthetic dataset, profile it, and fix it inside batch preview code if the cause is local; if it cannot be fixed within these files the row stays a visible FAIL with the measured numbers recorded in section 6 (never relabelled, OQ-15).

**Test to write first** (TDD):
```
`fr_ux_05_read_during_write`: while a held write transaction is open on connection A, `job.list` on another connection returns page 1 in under 500 ms (assert on 100 reads, p95). `nfr_01_batch_preview_500`: a 500-job synthetic batch preview completes in under 2000 ms in a release-profile run (or the test is `#[ignore]`d in debug with the measured value logged); results equal the pre-change oracle amounts byte for byte.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Preview totals identical to the pre-change oracle
- [ ] If the 2 s target is still missed, section 6 holds the measured value and the matrix row stays FAIL

---

### TASK-33 — Wire the view contract: local and mock stubs, application ports

**Wave**: 10
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-30
**Spec refs**: FR-25, FR-33
**Files in scope**:
- crates/backend-api/src/mock/views.rs
- crates/application/src/views/**
- crates/application/src/lib.rs
- crates/backend-local/src/lib.rs
- crates/backend-local/src/business/mod.rs
- crates/backend-local/src/business/views.rs
**Agent**: rust-engineer
**Tech context**: trait wiring, application ports

**Description**:
Create `application/views/{mod,ports}.rs` (port `ViewStore`, `ColumnCatalog` per module), stubs for the mock and `LocalBackend` implementing `ViewAdmin` as Unsupported, with per-file functions so later tasks edit only `business/views.rs`.

**Test to write first** (TDD):
```
`fr_ux_02_view_stub`: `LocalBackend::list_views` returns Unsupported until TASK-37; `ViewStore` fake satisfies the port and is object-safe; compile-only otherwise.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No behaviour change

---

### TASK-34 — GUI: move all business commands onto the executor, remove demo-era shell items

**Wave**: 10
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-31
**Spec refs**: FR-35, FR-36, FR-37, FR-38, FR-48
**Files in scope**:
- apps/gui/src/worker.rs
- apps/gui/src/app.rs
- apps/gui/src/messages.rs
- apps/gui/src/main_view.rs
- apps/gui/src/preview_thread.rs
- apps/gui/src/startup.rs
- apps/gui/src/acceptance_tests.rs
**Agent**: rust-engineer
**Tech context**: egui worker integration, request tags, repaint

**Description**:
Route every business `Command` through the executor lanes with a `JobId`, `CancelToken` and progress; replies carry `RequestTag { target }` (`View(&static str)` for now; `Record(DraftId)` is added by TASK-38); replace the hand lists in `app.rs` with the invalidation table; keep the preview thread; remove the demo controls and the prototype notice and show the WordLedger identity (FR-48).

**Test to write first** (TDD):
```
`fr_ux_05_gui_progress_cancel`: a fake-backend long write shows stage events in order in the view model, Cancel before the commit boundary ends with `Cancelled` and the fake store unchanged; completion triggers a repaint without a polling timer (repaint hook count 1). `fr_ux_01_no_demo`: the AccessKit tree of the shell contains no node named demo or prototype and contains the product name. Existing 12 acceptance flows still pass.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No polling loop in app.rs
- [ ] worker.rs does not grow (new code lives in executor/)
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-35 — GUI grid model: sort, filter, column layout, grouping, selection (no drawing)

**Wave**: 10
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-30
**Spec refs**: FR-26, FR-27, FR-28, FR-29, FR-30, FR-34
**Files in scope**:
- apps/gui/src/widgets/grid/model.rs
- apps/gui/src/widgets/grid/layout.rs
- apps/gui/src/widgets/grid/selection.rs
- apps/gui/src/widgets/grid/mod.rs
- apps/gui/src/widgets/grid/model_tests.rs
**Agent**: rust-engineer
**Tech context**: pure state model, keyboard intents, typed backend query

**Description**:
Pure model behind canon C38-C42, C71, C73: current sort (`SortSpec` plus optional group key), filters, column order, width, visibility (including keyboard intents), grouping (forces the group column as primary backend sort), multi-selection by stable id (<= 500; "all matches" offered only for export and carrying the query hash), and the footer count rule (loaded count is never presented as total; uses `Page.total`). The model emits typed queries; it never sorts loaded rows. The old `widgets/grid.rs` is moved to `widgets/grid/legacy.rs` unchanged and re-exported until TASK-40 replaces it.

**Test to write first** (TDD):
```
`fr_ux_02_model_sort`: toggling a column header emits `JobQuery{sort: Name asc}` then `desc` then back to default; loaded rows keep their original order (no client-side sort). `fr_ux_02_model_group`: group by Status makes the emitted sort `group: Status, key: DeadlineAt`. `fr_ux_02_model_layout`: Alt+Left on column 3 moves it to position 2; hiding every column is refused (at least one visible); width below the catalog minimum is clamped. `fr_ux_02_selection`: selecting 501 ids is refused with the cap notice; footer text for total None is "loaded N" never "of N".
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No egui type in model.rs, layout.rs or selection.rs
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-36 — Persistence and application: query-bound keyset core and the job list

**Wave**: 11
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-33, TASK-32
**Spec refs**: FR-23, FR-24, FR-26, FR-27, FR-31, FR-34, NFR-M6-03
**Files in scope**:
- crates/persistence/src/repo/list_query.rs
- crates/persistence/src/repo/mod.rs
- crates/persistence/src/repo/work.rs
- crates/application/src/query.rs
- crates/backend-local/tests/m6_list_query_jobs.rs
**Agent**: rust-engineer
**Tech context**: SQL keyset pagination, LIKE escaping, cursor v2

**Description**:
Build the typed `SortSpec` to ORDER BY keyset builder (stable id tie-break, optional group key first), LIKE with escaped wildcards for `search` (NFC, <= 256 chars), date-range predicate on the declared field, cursor v2 encode/verify, and `total` with the same predicate; wire them into `job.list`. All values are bound parameters.

**Test to write first** (TDD):
```
`fr_ux_02_job_sort_pages`: 250 synthetic jobs sorted by Amount desc paged 100/100/50 return every job once in hand-listed order, ties broken by id; the cursor from page 1 with a changed `search` -> CURSOR_MISMATCH. `fr_ux_02_job_search_escape`: search text `100%_[a]` matches only a job named `Job 100%_[a]` and never acts as wildcard; text `x' OR 1=1 --` returns 0 rows and no error. `fr_ux_02_job_date`: DeadlineAt range 2026-03-01..2026-03-31 includes both bounds. `total` equals the count under the same predicate.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No client-side sorting anywhere
- [ ] 100k-row first page under 500 ms in the release-profile benchmark is recorded for the native-perf job (PARTIAL)

---

### TASK-37 — Saved views: repository, service and local composition

**Wave**: 11
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-33, TASK-13
**Spec refs**: FR-25, FR-33, FR-60, NFR-M6-09
**Files in scope**:
- crates/persistence/src/repo/views.rs
- crates/application/src/views/service.rs
- crates/application/src/views/catalog.rs
- crates/backend-local/src/business/views.rs
- crates/backend-local/tests/m6_views.rs
**Agent**: rust-engineer
**Tech context**: versioned JSON definition, column catalogue validation

**Description**:
Implement save, rename, delete and list of views (kinds view, filter, dashboard) with name uniqueness per module and kind on the folded name, definition validated against the per-module `ColumnCatalog` (unknown column refused on save, dropped with a notice on load), expected-revision checks and audit rows; views are in backup and export.

**Test to write first** (TDD):
```
`fr_ux_02_view_roundtrip`: save view `Late` for jobs with 3 columns -> list returns it equal; rename with stale revision -> REVISION_CONFLICT; second view named `late` (folded) -> VIEW_NAME_TAKEN; definition naming column `ghost` -> VIEW_DEFINITION_INVALID listing `ghost`; a stored definition that later loses a column loads with `dropped_columns = ["old"]`. `fr_other_01_filter_view`: kind `filter` stores a compound filter only. Backup then restore keeps the views (NFR-M6-09).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] view.* stay Hidden for CLI and MCP (asserted)

---

### TASK-38 — GUI: open-record model keyed by draft id, strip and per-record guards

**Wave**: 11
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-34
**Spec refs**: FR-39, FR-40, FR-41, FR-42, FR-43
**Files in scope**:
- apps/gui/src/shell/**
- apps/gui/src/forms/**
- apps/gui/src/features/mod.rs
- apps/gui/src/messages.rs
- apps/gui/src/widgets/conflict.rs
- apps/gui/src/acceptance_m6.rs
**Agent**: rust-engineer
**Tech context**: egui shell, drafts, conflict state per record

**Description**:
`OpenRecords` outside egui memory mapping `DraftId` to `{kind, record, draft, base_revision, conflict, title}`; `RequestTag.target = View | Record(DraftId)`; up to 12 open records (oldest clean one closes first); canon C66 strip when more than one is open; Ctrl+W and the V43 guard name the record; C53/V73 conflict state per record; a dataset activation epoch change fails in-flight saves with a local `DatasetChanged` outcome and keeps every draft marked.

**Test to write first** (TDD):
```
`fr_ux_04_three_drafts`: open 3 job editors, edit all, save #2 with a stale base revision -> the conflict resolver opens for #2 only while #1 and #3 stay dirty. `fr_ux_04_routing`: a reply tagged `Record(d2)` never reaches #1 or #3. `fr_ux_04_guard`: closing #3 shows the guard text naming that record, not the module. `fr_ux_04_epoch`: activation epoch +1 during a save -> outcome `DatasetChanged`, 3 drafts intact. Opening a 13th record closes the oldest clean one; with all 12 dirty it refuses with a notice.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Dirty routes are reported per record, not one per module
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-39 — Persistence: invoice list sort, search, date range and total

**Wave**: 12
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-36
**Spec refs**: FR-23, FR-24, FR-26, FR-27, FR-31
**Files in scope**:
- crates/persistence/src/repo/finance/invoices.rs
- crates/backend-local/tests/m6_list_query_invoices.rs
**Agent**: rust-engineer
**Tech context**: SQL keyset pagination on invoices

**Description**:
Apply the keyset core to `invoice.list`: sort keys Number, IssueOn, DueOn, Client, Total, Status; search; date range on IssueOn or DueOn; `total`. No change to money arithmetic.

**Test to write first** (TDD):
```
`fr_ux_02_invoice_sort`: 150 synthetic invoices sorted by Total desc (decimal-exact comparison on canonical decimals, hand-listed oracle) page correctly with equal totals ordered by id; DueOn range filter includes both bounds; a cursor from `job.list` presented to `invoice.list` -> CURSOR_MISMATCH; `total` equals filtered count.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Sort on Total uses numeric order of exact decimals, not text order

---

### TASK-40 — GUI grid widget: header, keyboard, grouping, selection and saved-view bar

**Wave**: 12
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-35, TASK-38, TASK-37
**Spec refs**: FR-26, FR-27, FR-28, FR-29, FR-30, FR-33, FR-60, NFR-M6-07
**Files in scope**:
- apps/gui/src/widgets/grid/view.rs
- apps/gui/src/widgets/grid/header.rs
- apps/gui/src/widgets/grid/view_bar.rs
- apps/gui/src/widgets/grid/legacy.rs
- apps/gui/src/widgets/paged.rs
- apps/gui/src/widgets/mod.rs
- apps/gui/src/widgets/widgets_tests.rs
- locales/it/LC_MESSAGES/fragments/grid.po
- locales/en/LC_MESSAGES/fragments/grid.po
- locales/fragments/grid.pot
- apps/gui/src/i18n/mod.rs (register the grid fragment only)
**Agent**: rust-engineer
**Tech context**: egui table widget, canon C38 to C42 C71 C73, AccessKit

**Description**:
Draw the grid over the model: sortable headers with indicator and accessible sort state, resize/reorder/hide by pointer and keyboard, group headers, row checkboxes with the selection bar, footer, global date range chip, and the saved-view bar (save, apply, rename, delete views and compound filters through `ViewAdmin`). Paged loading uses the query-bound cursor and restarts from page 1 on CURSOR_MISMATCH. Replace `legacy.rs`. IT and EN strings with contexts.

**Test to write first** (TDD):
```
`fr_ux_02_view_*`: AccessKit walk finds every header with name, role and `sorted ascending/descending` state; Enter on a focused header toggles sort and emits one query; Alt+Right widens the focused column by one step; CURSOR_MISMATCH reply restarts at page 1 with no mixed rows; applying saved view `Late` restores sort and columns; selection bar shows the count and "all matches" only in the export menu; with a 100k-row fake backend the first page draws 100 rows only.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No client-side sort or filter in the widget
- [ ] Catalog parity passes for the grid fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: C38, C42, C71, C73 (components and views as named in the spec GUI scope table).

---

### TASK-41 — GUI: jobs grid on the shared grid and the job editor

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-40, TASK-36, TASK-38
**Spec refs**: FR-26, FR-27, FR-31, FR-34, FR-44, FR-45, FR-39
**Files in scope**:
- apps/gui/src/features/jobs/**
- locales/it/LC_MESSAGES/fragments/jobs.po
- locales/en/LC_MESSAGES/fragments/jobs.po
- locales/fragments/jobs.pot
**Agent**: rust-engineer
**Tech context**: egui jobs feature, canon V01 V03 V04 C23 C24 C25

**Description**:
Move the jobs list onto the shared grid with backend sort, search and date range; open editors through `OpenRecords`; the job editor exposes the fast path plus work notes, instructions, statuses and folder access; a failed save shows field-level messages and preserves the draft.

**Test to write first** (TDD):
```
`fr_ux_03_editor_fields`: the editor model lists fast-path fields, work notes, instructions, status and folder access, each with an AccessKit name. `fr_ux_03_failed_save`: save returning VALIDATION_FAILED with fields {deadline, client} focuses the first field, shows both messages from the catalog in IT and EN, and keeps the draft byte-identical. `fr_ux_02_jobs_grid`: sorting by Deadline emits `job.list` with that sort and the displayed order equals the fake backend order.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the jobs fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V01, V03, V04, C23, C24, C25 (components and views as named in the spec GUI scope table).

---

### TASK-42 — GUI: invoices grid on the shared grid with bulk actions

**Wave**: 13
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-40, TASK-39, TASK-38
**Spec refs**: FR-26, FR-27, FR-30, FR-31, FR-34, FR-39
**Files in scope**:
- apps/gui/src/features/invoices/**
- locales/it/LC_MESSAGES/fragments/invoices.po
- locales/en/LC_MESSAGES/fragments/invoices.po
- locales/fragments/invoices.pot
**Agent**: rust-engineer
**Tech context**: egui invoices feature, canon V40 V42 V54 V71 V72 C71

**Description**:
Move the invoices list onto the shared grid (backend sort, search, issue/due date range, saved views), multi-selection with bulk actions routed through the existing batch operations, open records through `OpenRecords`, footer total from `Page.total`.

**Test to write first** (TDD):
```
`fr_ux_02_invoices_bulk`: selecting 3 invoices and choosing Export emits an export request with those 3 stable ids; choosing "all matches" emits the query hash instead of ids; footer shows "3 of 150" when total is 150 and never the loaded count as total; sorting by Total desc emits the typed sort.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the invoices fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V40, V42, V54, V71, V72, C71 (components and views as named in the spec GUI scope table).

---

### TASK-43 — Exit run for the executor and grid phase

**Wave**: 14
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-41, TASK-42, TASK-37, TASK-39, TASK-32
**Spec refs**: FR-23..FR-48 exit evidence, NFR-M6-01, NFR-M6-02
**Files in scope**:
- docs/traceability/m6-run-log.md (append)
- this plan, section 6 (append-only)
- formatting-only changes from `cargo fmt --all` (single-task wave)
**Agent**: test-writer-fixer
**Tech context**: verification run, evidence recording

**Description**:
Run the six exit commands of TASK-29 and append the results to the run log; also run the 100k-row grid benchmark of the model tests if present and record "native perf PARTIAL (native-perf job)". Record the final status of the 500-job batch preview row.

**Test to write first** (TDD):
```
The run-log section lists the six commands with exit codes; the batch-preview row reads PASS only with a recorded command, commit and environment, otherwise FAIL with the measured value.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] All six commands recorded
- [ ] Batch preview status recorded honestly

---

### TASK-44 — Backend: regional format setting and language persistence contract

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-43
**Spec refs**: FR-49, FR-54, NFR-M6-09
**Files in scope**:
- crates/persistence/migrations/profile/0002_format_region.sql
- crates/persistence/src/profile.rs
- crates/persistence/src/profile/settings.rs
- crates/persistence/src/profile_tests.rs
- crates/backend-api/src/admin.rs
- crates/backend-local/src/business/settings.rs
- crates/backend-api/src/mock/mod.rs (PreferenceAdmin methods only)
- trait implementors reported by rustc (listed in section 6 first)
**Agent**: rust-engineer
**Tech context**: profile registry migration, preference store

**Description**:
Add profile migration `0002_format_region.sql` (`profile_setting.format_region` TEXT NOT NULL DEFAULT `it` CHECK in it, en_gb, en_us), `FormatRegion`, `PreferenceAdmin::{format_region,set_format_region}`, and keep `language`/`set_language` as the only language path. The setting lives in the profile registry, not the business archive, so a restore never changes it; changing one setting never writes another (language, region, client locale, currency, time zone are independent).

**Test to write first** (TDD):
```
`fr_i18n_03_independent_settings`: set language en, region it, then set region en_us: language is still en; client.locale of an existing client and base currency are unchanged; a restored business archive leaves language and region as set; unknown region `fr` -> refused by CHECK and by the typed enum. Migration applied to an existing profile registry adds the column with default `it`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The time zone is not stored: the OS zone is displayed read-only (asserted by absence of a setter)

---

### TASK-45 — Catalog completeness gate and CI step

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-43
**Spec refs**: FR-53, FR-56, FR-57, NFR-M6-08, OQ-07
**Files in scope**:
- tests/check_catalogs.py
- tests/test_check_catalogs.py
- locales/**
- .github/workflows/ci.yml (catalogs job only)
**Agent**: infra-ops
**Tech context**: python stdlib gettext parser, GitHub Actions step

**Description**:
`tests/check_catalogs.py` (stdlib only) parses the shared catalog and every fragment in it, en and `.pot` and fails on: msgid missing in a language, fuzzy flag, obsolete or orphaned entry, empty Italian msgstr, placeholder-set mismatch between msgid and each msgstr (plural forms included), and any context used by `tr*` calls in `apps/gui/src` that is absent from the `.pot`. Seeded-defect tests prove each rule. Add the `catalogs` CI job (ubuntu container image: check_catalogs.py plus `msgfmt --check`, artefact `catalog-report.txt`). Mechanical catalogue faults found on the real catalogs (fuzzy flags, orphans, placeholder mismatches) are fixed here; Italian wording is left to TASK-51.

**Test to write first** (TDD):
```
`test_fr_i18n_05_*`: a catalog with msgid `a.b` only in en -> failure naming it; a msgstr with `{count}` missing -> placeholder-mismatch failure; `#, fuzzy` -> failure; `msgstr ""` in it -> failure; a plural form with 2 forms where 2 are required passes and with 1 fails; a source file calling `tr("jobs.view.title", ...)` whose context is absent from `.pot` -> failure. Running the script on the real tree exits 0 and prints the counts.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `python3 tests/check_catalogs.py` exits 0 on the real tree and its output is recorded in the run log
- [ ] Native Italian review is recorded as pending, never passed

---

### TASK-46 — GUI i18n: one fragments! registration list

**Wave**: 15
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-43
**Spec refs**: FR-51, FR-53, NFR-M6-14
**Files in scope**:
- apps/gui/src/i18n/**
**Agent**: rust-engineer
**Tech context**: macro-generated registry, gettext fragments

**Description**:
Replace the fixed-length fragment arrays in `i18n/mod.rs` by one `fragments!` macro list with plain-literal `include_str!` paths (Flatpak staging rule), so adding a fragment is one line. Keep the existing completeness test and add a test that every file in `locales/fragments/` is registered.

**Test to write first** (TDD):
```
`fr_i18n_02_fragments_registered`: the set of fragments listed by the macro equals the set of `*.pot` files in `locales/fragments` (a temp extra .pot makes the test fail naming it). Existing parity and placeholder tests pass unchanged. `python3 -m unittest tests/test_package_sources.py` still passes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No computed include path

---

### TASK-47 — GUI: language and format settings, persisted language, Italian default

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-44, TASK-46
**Spec refs**: FR-49, FR-50, FR-54, FR-57
**Files in scope**:
- apps/gui/src/features/settings/**
- apps/gui/src/worker.rs
- apps/gui/src/app.rs
- apps/gui/src/startup.rs
- locales/it/LC_MESSAGES/fragments/settings.po
- locales/en/LC_MESSAGES/fragments/settings.po
- locales/fragments/settings.pot
**Agent**: rust-engineer
**Tech context**: egui settings view V31, canon C55 C16 C18, worker command

**Description**:
`Command::SetLanguage` and `Command::SetFormatRegion` call `PreferenceAdmin`; the language radio no longer mutates only memory; startup reads the stored language at generation 0 and never reads the OS locale; add the independent format-region selector, a read-only time-zone line, and a note that the client document locale and currency are set on the client. IT and EN strings.

**Test to write first** (TDD):
```
`fr_i18n_01_language_persisted`: choose English -> `PreferenceAdmin::set_language(En)` called once; a new app instance with the same profile starts in English. `fr_i18n_01_fresh_default`: with env `LANG=en_GB.UTF-8` and no stored value the app starts in Italian. `fr_i18n_03_region_independent`: changing region emits only `SetFormatRegion`. The time-zone line has no editable control in the AccessKit tree.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The language choice is applied after restart (stated in the UI)
- [ ] Catalog parity passes for the settings fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V31, C55, C16, C18 (components and views as named in the spec GUI scope table).

---

### TASK-48 — Architecture rule: no user-facing sentences in domain and persistence

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-44
**Spec refs**: FR-52, NFR-M6-14
**Files in scope**:
- tests/check_architecture.py
- tests/test_check_architecture.py
- offending literal sites reported by the new rule in crates/domain/src/** and crates/persistence/src/** (recorded in section 6 first; each fixed or allowlisted with a reason)
**Agent**: test-writer-fixer
**Tech context**: python architecture check, string literal audit

**Description**:
Add the rule of AD-35: sentence-like string literals (regex `^[A-Z][a-z]+ [a-z]`) in non-test code of `wl-domain` and `wl-persistence` fail the check unless allowlisted with a reason in the script (SQL keywords are upper-case and do not match). Run it on the tree, record the offenders, and move real user-facing text out (the GUI owns text) or allowlist technical text with a stated reason.

**Test to write first** (TDD):
```
`test_fr_i18n_02_*`: a temp crate source containing `"Invoice not found"` -> violation with file and line; `"SELECT id FROM job"` -> none; an allowlisted literal with reason -> none; a literal inside `#[cfg(test)]` -> none. The real tree exits 0.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `python3 tests/check_architecture.py` exits 0

---

### TASK-49 — Italian and English equivalence of authoritative amounts

**Wave**: 16
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-43
**Spec refs**: FR-55, NFR-M6-08
**Files in scope**:
- crates/backend-local/tests/m6_i18n_equivalence.rs
**Agent**: test-writer-fixer
**Tech context**: document rendering oracle, locale independence

**Description**:
Test-only: the same invoice and the same client account statement rendered in Italian and English carry identical authoritative amounts, taxes, discounts and FX values; only labels and number formatting differ.

**Test to write first** (TDD):
```
`fr_i18n_04_invoice_equivalence`: a synthetic invoice with net 1000.00 EUR, VAT 220.00, discount 50.00, FX 1.0850 USD is generated twice (client locale it, then en); the extracted structured totals (not text) are equal field by field and the displayed strings are `1.000,00` (it) vs `1,000.00` (en) for the same value. `fr_i18n_04_statement`: the `account_statement` template output for the same client has equal balance minor units in both languages.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Expected values are hand-written, not computed by the code under test

---

### TASK-50 — GUI: remove module-wide dead_code allowances

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-47, TASK-48
**Spec refs**: NFR-M6-14
**Files in scope**:
- apps/gui/src/features/files/mod.rs
- apps/gui/src/forms/pricing_editor.rs
- apps/gui/src/main.rs
- apps/gui/src/widgets/mod.rs
- apps/gui/src/worker.rs
- files reported by `rg "allow\(dead_code\)" apps/gui/src` (recorded in section 6 first)
**Agent**: rust-engineer
**Tech context**: Rust lint hygiene

**Description**:
Remove every module-wide `#![allow(dead_code)]` / `#[allow(dead_code)]` on modules in `apps/gui`; delete unused code or give each remaining item-level allowance a stated reason. Behaviour unchanged.

**Test to write first** (TDD):
```
`rg -c "allow\(dead_code\)" apps/gui/src` module-level count is 0 (a Python assertion in tests/test_check_architecture.py is not required; the task records the command output). `cargo clippy -p wordledger --all-targets --locked -- -D warnings` passes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] 0 module-wide dead_code allowances remain in apps/gui
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-51 — Italian catalogue pass for all new fragments (review status pending)

**Wave**: 17
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-45, TASK-47
**Spec refs**: FR-57, NFR-M6-08, OQ-02
**Files in scope**:
- locales/it/LC_MESSAGES/fragments/proposals.po
- locales/it/LC_MESSAGES/fragments/grid.po
- locales/it/LC_MESSAGES/fragments/jobs.po
- locales/it/LC_MESSAGES/fragments/invoices.po
- locales/it/LC_MESSAGES/fragments/settings.po
- locales/README.md (status line)
**Agent**: en-it-software-translator
**Tech context**: EN to IT UI strings, gettext, formal register

**Description**:
Review and, where needed, rewrite the Italian strings written by the feature tasks of proposals, grid, jobs, invoices and settings against the project glossary: consistent accounting terms, formal register, keep placeholders and plural forms identical, no truncation. Record in `locales/README.md` that native Italian review is pending (not passed). Do not change msgids or contexts.

**Test to write first** (TDD):
```
`python3 tests/check_catalogs.py` still exits 0; a diff of msgids and placeholder sets before and after is empty; the README line `native Italian review: pending` exists.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Native review recorded as pending, never passed

---

### TASK-52 — GUI: keyboard-complete primary workflows and AccessKit names

**Wave**: 18
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-50, TASK-51, TASK-41, TASK-42
**Spec refs**: FR-46, FR-47, NFR-M6-07
**Files in scope**:
- apps/gui/src/acceptance_m6.rs
- apps/gui/src/**
**Agent**: rust-engineer
**Tech context**: egui accessibility, keyboard walks, AccessKit tree assertions

**Description**:
Walk the primary workflows by keyboard only in Italian and English: create and edit a job, create and issue an invoice, record a payment, change the language. Fix every control that lacks a name, role or value in the AccessKit tree, a visible focus indicator, or conveys state by colour only. Native screen-reader and 200 % scaling runs are built as CI inputs and stay PARTIAL.

**Test to write first** (TDD):
```
`fr_ux_01_keyboard_workflows`: for each workflow in it and en a scripted key sequence (Tab, Enter, Space, arrows, Ctrl+S, Ctrl+W) completes it with the fake backend and the expected backend calls are recorded in order; `fr_ux_01_accesskit_names`: 100 % of interactive nodes in each primary view have a non-empty name and a role; every status chip also exposes a text label; contrast of token pairs used by chips is >= 4.5:1 text, 3:1 controls (computed from canon tokens by the test).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Any case the canon does not cover is flagged with a `CANON GAP` comment and recorded for TASK-111
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-53 — Exit run for the UX and i18n phase

**Wave**: 19
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-52, TASK-49, TASK-45
**Spec refs**: FR-46..FR-57 exit evidence, NFR-M6-07, NFR-M6-08
**Files in scope**:
- docs/traceability/m6-run-log.md (append)
- this plan, section 6 (append-only)
- formatting-only changes from `cargo fmt --all` (single-task wave)
**Agent**: test-writer-fixer
**Tech context**: verification run, evidence recording

**Description**:
Run the six exit commands plus `python3 tests/check_catalogs.py` and `msgfmt --check` over every catalog; append the results to the run log. Native screen-reader, 200 % scaling and native Windows accessibility runs are recorded `not run: native-a11y job`.

**Test to write first** (TDD):
```
The run-log section lists the seven commands with exit codes and the PARTIAL gates name the CI job.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No gate marked PASS without a recorded run

---

### TASK-54 — Dependencies and architecture rules for the ancillary and import crates

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-53
**Spec refs**: FR-20, NFR-M6-15, NFR-M6-16, NFR-M6-14
**Files in scope**:
- Cargo.toml
- Cargo.lock
- crates/tabular/Cargo.toml
- crates/tabular/src/lib.rs (stub)
- crates/migration/Cargo.toml
- crates/application/Cargo.toml
- crates/persistence/Cargo.toml
- crates/backend-local/Cargo.toml
- crates/domain/src/lib.rs
- crates/domain/src/locale_parse.rs (stub)
- crates/domain/src/search_text.rs (stub)
- crates/domain/src/timer.rs (stub)
- tests/check_architecture.py
- tests/test_check_architecture.py
- docs/traceability/licence-inventory.md
**Agent**: rust-engineer
**Tech context**: Cargo workspace, dependency allowlists, check_architecture.py

**Description**:
Create the new pure crate `wl-tabular` (stub), declare workspace dependencies pinned with `=` (`pulldown-cmark` MIT with default features off; `quick-xml` at the version already in `Cargo.lock`), add the edges of AD-46 (`wl-tabular` -> nothing internal; `wl-migration` -> domain, backend-api, application, tabular; `wl-persistence` -> tabular; `wl-backend-local` -> migration, tabular) and the new `ALLOWED_EXTERNAL` sets, a `NETWORK_CRATES` ban in every product closure (tokio only in the MCP closure), inventory every new crate in the licence inventory (no licence accepted for the owner), and create the three empty domain module stubs with their `mod` lines so later tasks never edit `domain/lib.rs`. Any `Cargo.lock` addition other than `pulldown-cmark` and its transitive crates is a plan change recorded in section 6. Add the offline guard: a scripted local-backend session run under `unshare -n` when the container permits, otherwise recorded `not run` (OQ-42).

**Test to write first** (TDD):
```
`test_fr_arch_05_*`: a temp manifest depending on `reqwest` -> check fails naming the crate; `tokio` in a non-MCP closure -> fails; an adapter depending on a third internal crate -> fails; `wl-tabular` depending on `serde_json` -> fails; the real tree passes. `fr_arch_05_offline_session`: the scripted session exits 0 under `unshare -n`, or the test prints `not run: unshare unavailable` and the run log records it.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo metadata --locked` succeeds
- [ ] Lock diff reviewed and listed in section 6

---

### TASK-55 — backend-api contract: search, dashboard, calendar, reminders and time

**Wave**: 20
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-53
**Spec refs**: FR-59, FR-61, FR-65, FR-66, FR-67, FR-68, FR-80, FR-81, FR-82, FR-83, NFR-M6-14
**Files in scope**:
- crates/backend-api/src/{search,time,calendar,dashboard}.rs
- crates/backend-api/src/{knowledge,transfer}.rs (empty stubs)
- crates/backend-api/src/registry.rs
- crates/backend-api/src/error.rs
- crates/backend-api/src/lib.rs
- crates/backend-api/tests/m6_ancillary_contract.rs
- apps/mcp/src/tools.rs
- apps/mcp/src/schema.rs
- apps/gui/src/executor/invalidate.rs
- crates/backend-local/tests/mode_matrix.rs (typed exemptions and PENDING(W4) entries)
- exhaustive-match sites reported by rustc (listed in section 6 first)
- apps/cli/src/commands/mod.rs (one `pending_w4` module line, TASK-55 only)
- apps/cli/src/commands/pending_w4/{search_cal,time_kb}.rs (PENDING(W4) entries)
**Agent**: rust-engineer
**Tech context**: typed contract, registry rows, additive errors, exhaustive matches

**Description**:
Spec 5.1.4 types and traits for search, time, calendar, reminders and dashboard: `SearchQuery`, `SearchHit`, `SearchResults`, `SearchBackend`, `TimerView`, `TimeEntryView`, `TimeBackend`, GUI-only `TimeAdmin` and `SearchAdmin`, `CalendarQuery`, `CalendarEntry`, `CalendarBackend`, `DashboardView`, `DashboardBackend`; registry rows (search.records, search.rebuild, dashboard.get, calendar.range, reminder.list/save/dismiss, timer.get/start/pause/resume/stop/recover, time_entry.list/correct/apply) with exposure, revision and keyed flags exactly as spec 5.1.1; FieldIds; `RecordKind` and `ConsequenceCode` additions; error codes SEARCH_INDEX_REBUILDING, TIMER_ACTIVE, TIMER_NOT_ACTIVE, TIMER_RECOVERY_REQUIRED, UNIT_NOT_TIME (SEARCH_QUERY_INVALID already exists from TASK-30). Add the MCP routing and schema arms and the GUI invalidation arms for these operations; `lib.rs` re-exports every module by glob so later tasks never edit it. New traits are NOT yet in `BusinessBackend` (task TASK-61).

**Test to write first** (TDD):
```
`fr_other_02_registry_rows`: `timer.start` is Write for CLI and MCP with no expected revision; `time_entry.correct` is CLI Confirm, MCP Hidden; `time_entry.apply` and `timer.recover` are Hidden/Hidden; `search.rebuild` is Maintenance, Hidden/Hidden. `fr_other_01_search_query_contract`: SearchQuery limit 101 refused, 100 ok; unknown field refused. `fr_mcp_02_class_invariant` still holds for all new rows. `fr_other_05_calendar_query`: a range of 367 days -> INVALID_REQUEST; 366 ok.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Every temporary pending entry is tagged `PENDING(W4)` and named with its removing task in section 6
- [ ] Workspace compiles and existing tests pass

---

### TASK-56 — backend-api contract: knowledge and transfer

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-55
**Spec refs**: FR-69, FR-70, FR-71, FR-72, FR-73, FR-75, FR-76, FR-77, NFR-M6-06
**Files in scope**:
- crates/backend-api/src/knowledge.rs
- crates/backend-api/src/transfer.rs
- crates/backend-api/src/registry.rs
- crates/backend-api/src/error.rs
- crates/backend-api/tests/m6_transfer_contract.rs
- apps/mcp/src/tools.rs
- apps/mcp/src/schema.rs
- apps/gui/src/executor/invalidate.rs
- crates/backend-local/tests/mode_matrix.rs (typed exemptions and PENDING(W4) entries)
- apps/cli/src/commands/mod.rs (one `pending_w4` module line, TASK-55 only)
- apps/cli/src/commands/pending_w4/transfer.rs (PENDING(W4) entries)
**Agent**: rust-engineer
**Tech context**: typed contract, import/export request types, additive errors

**Description**:
Spec 5.1.4: `ArticleBlock`, `Inline`, `ArticleView`, `KnowledgeBackend`, GUI-only `KnowledgeAdmin`; `TabularFormat`, `ExportRecords`, `ImportScenario`, `NumberLocale`, `DateOrder`, `ImportRequest`, `ImportReport`, `RowProblem`, `TransferBackend`. Registry rows kb.list/get/save/delete/resolve_conflict/attach, export.records (Export, CLI Read, MCP Hidden), import.dry_run/get (CLI Read), import.run (Maintenance, CLI Confirm, keyed); FieldIds; error codes KB_EXTERNAL_EDIT, KB_TITLE_TAKEN, IMPORT_ENCODING_UNSUPPORTED, IMPORT_AMBIGUOUS_VALUE (row code), IMPORT_MAPPING_INVALID and `IMPORT_UNSAFE_ENTRY` (added to resolve OQ-39: external links, macros, DTDs in XLSX). `ImportSource::Chosen(UserChosenPath)` has no Deserialize. MCP and GUI arms as in TASK-55.

**Test to write first** (TDD):
```
`fr_other_04_contract`: an `ImportRequest` JSON containing a `path` field is rejected; `ImportSource::Chosen` cannot be deserialized (serde test returns an error); `export.records` MCP exposure is Hidden for every mode (class Export); `import.run` requires an idempotency key (registry keyed) and is Hidden for MCP; `IMPORT_UNSAFE_ENTRY` serializes as the string `IMPORT_UNSAFE_ENTRY`. `fr_other_03_kb_contract`: `kb.delete` is Destructive with CLI Confirm and MCP Hidden.
```

**Acceptance criteria**:
- [x] Test written and failing before implementation starts
- [x] Implementation makes the test pass
- [x] No regressions in existing tests
- [x] OQ-39 resolution recorded in section 6

---

### TASK-57 — wl-tabular: bounded CSV and JSON, encodings, neutralisation, renderer delegation

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-54
**Spec refs**: FR-76, FR-78, FR-87, NFR-M6-06, NFR-M6-11
**Files in scope**:
- crates/tabular/src/lib.rs
- crates/tabular/src/csv.rs
- crates/tabular/src/json.rs
- crates/tabular/src/encoding.rs
- crates/tabular/src/neutralise.rs
- crates/tabular/src/limits.rs
- crates/tabular/src/xlsx.rs (empty stub)
- crates/tabular/tests/**
- crates/persistence/src/export.rs (the Rfc4180Renderer only)
**Agent**: rust-engineer
**Tech context**: RFC 4180, CP1252 and UTF-16LE tables, formula-injection neutralisation

**Description**:
Fix the CSV injection gap first: the existing `Rfc4180Renderer` delegates to `wl-tabular`. Implement bounded CSV read and write (UTF-8 with BOM, CRLF, canonical decimals with `.`, ISO dates, currency in its own column), JSON typed-object export (money `{amount: "<canonical>", currency}`), encodings UTF-8, UTF-16LE with BOM detection and CP1252 with in-house tables (undefined bytes 0x81, 0x8D, 0x8F, 0x90, 0x9D become flagged C1 controls), and neutralisation: text cells starting with `=`, `+`, `-`, `@`, tab or CR get a leading apostrophe; numeric columns are emitted unprefixed only when they match the canonical decimal grammar.

**Test to write first** (TDD):
```
`fr_other_04_neutralise`: cells `=1+1`, `+SUM(A1)`, `-2+3`, `@cmd`, a cell starting with TAB, and `=HYPERLINK("x")` are written with a leading apostrophe; the text `-12.50` in a numeric money column is written as is and the same text in a text column is prefixed; `abc=1` is unchanged. `fr_mig_01_decode`: CP1252 bytes `0x80 0x93 0x94` decode to the euro sign and two curly quotes; UTF-16LE with BOM `FF FE` decodes `Cafe` correctly; a file of 256 MiB + 1 byte -> IMPORT_TOO_LARGE; undefined byte 0x81 is flagged, not dropped. JSON export of 12.50 EUR contains the string `"12.50"`, never a JSON number.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The existing tests of Rfc4180Renderer still pass
- [ ] No SQL or business logic in the crate

---

### TASK-58 — Domain: locale-aware decimal and date parsing

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-54
**Spec refs**: FR-73, FR-87, FR-88, NFR-M6-11
**Files in scope**:
- crates/domain/src/locale_parse.rs
**Agent**: rust-engineer
**Tech context**: exact decimal parsing, property tests

**Description**:
`parse_decimal(text, NumberLocale)` and `parse_date(text, DateOrder)` accept only values matching the chosen locale exactly (4-digit years only), return `Ambiguous` for anything else, never use floating point, and keep Null, Empty and Unknown distinct (`SourceValue`).

**Test to write first** (TDD):
```
`fr_other_04_decimal_locale`: `1.234,56` with {decimal ",", group "."} -> 1234.56; the same text with {decimal ".", group ","} -> Ambiguous; `1 234,5` with an NBSP group parses, with group None -> Ambiguous. `fr_other_04_date_order`: `03/04/2026` Dmy -> 2026-04-03, Mdy -> 2026-03-04, `03/04/26` -> Ambiguous. `fr_mig_01_source_value`: Null, Empty and `?` never map to 0 or today. proptest: parse(format(d, locale), locale) == d for random decimals up to 28 digits.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] 0 floating-point types in the module

---

### TASK-59 — Domain: SearchText newtype

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-54
**Spec refs**: FR-63, NFR-M6-03
**Files in scope**:
- crates/domain/src/search_text.rs
**Agent**: rust-engineer
**Tech context**: input normalisation newtype

**Description**:
`SearchText`: NFC-normalised, trimmed, 1..=256 chars, at most 16 terms; construction fails with SEARCH_QUERY_INVALID otherwise. The tokeniser returns plain terms only and knows nothing about SQL or FTS syntax.

**Test to write first** (TDD):
```
`fr_other_01_search_text`: the text `Cafe` followed by a combining acute accent (U+0301) normalises to the single-code-point NFC form; empty after trim -> invalid; 257 chars -> invalid; 17 terms -> invalid; the text `"a" OR b*` yields plain terms `"a"`, `OR`, `b*` (no operator meaning in the type).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No dependency beyond unicode-normalization already allowed

---

### TASK-60 — Domain: timer interval arithmetic in integer seconds

**Wave**: 21
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-54
**Spec refs**: FR-65, FR-66, FR-68, NFR-M6-11, NFR-M6-12
**Files in scope**:
- crates/domain/src/timer.rs
**Agent**: rust-engineer
**Tech context**: time arithmetic, exact conversion to hours, injected clock

**Description**:
Pure functions: elapsed = closed intervals + max(0, now - open start) in integer seconds; clock-went-back flag (contributes zero); stop-at-time recovery bounded by now; exact conversion of seconds to hours or minutes rounded half-up to the line quantity scale; `UNIT_NOT_TIME` for other unit kinds.

**Test to write first** (TDD):
```
`fr_other_02_elapsed`: closed interval 09:00-09:30 plus open start 10:00 at now 10:20 -> 3000 s; now before the open start -> contributes 0 and `clock_went_back`. `fr_other_02_convert`: 5400 s to hours at scale 2 -> 1.50; 1 s -> 0.00; 36 s -> 0.01 (half-up); to minutes 90.00; unit kind Piece -> UNIT_NOT_TIME. proptest: converting then summing stays within one half unit of scale of converting the sum.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No f32 or f64 anywhere

---

### TASK-61 — Wire ancillary traits: BusinessBackend, mock and local stubs, application ports

**Wave**: 22
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-55, TASK-56
**Spec refs**: FR-19, FR-20, NFR-M6-14
**Files in scope**:
- crates/backend-api/src/lib.rs
- crates/backend-api/src/mock/{search,time,knowledge,calendar,transfer}.rs
- crates/backend-api/tests/mock.rs
- crates/application/src/{search,time_tracking,knowledge,transfer,dashboard,calendar}/**
- crates/application/src/lib.rs
- crates/backend-local/src/lib.rs
- crates/backend-local/src/business/mod.rs
- crates/backend-local/src/business/{search,time,knowledge,calendar,dashboard,transfer}.rs
**Agent**: rust-engineer
**Tech context**: trait composition, port design, per-file stubs

**Description**:
Add `SearchBackend + TimeBackend + KnowledgeBackend + CalendarBackend + DashboardBackend + TransferBackend` to `BusinessBackend`; the mock and `LocalBackend` implement them as Unsupported through per-file functions; create the application modules with complete port traits in `ports.rs` (search index and source reader; timer store and clock; article store, managed-file port and Markdown parser port; reminder store and notifier; dashboard reads; import run store and tabular codec port) and empty stub files for each service so later tasks own disjoint files. The GUI-only admin traits are implemented as Unsupported on `LocalBackend`.

**Test to write first** (TDD):
```
`tests/mock.rs::other_operations_are_unsupported` lists each new family as Unsupported on the mock; `fr_other_01_local_stub`: `LocalBackend::search` returns Unsupported; every port trait is object-safe (fake implementations compile as `&dyn`).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No behaviour change outside stubs

---

### TASK-62 — wl-tabular: bounded XLSX reader and writer

**Wave**: 22
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-57
**Spec refs**: FR-75, FR-76, NFR-M6-06
**Files in scope**:
- crates/tabular/src/xlsx.rs
- crates/tabular/tests/xlsx_*.rs
**Agent**: rust-engineer
**Tech context**: OOXML with zip and quick-xml, zip-bomb limits

**Description**:
Read and write one-sheet XLSX with `zip` and `quick-xml` only. Limits: file <= 256 MiB, <= 1 000 ZIP entries, <= 512 MiB total expanded, per-entry ratio <= 100, shared strings <= 64 MiB, <= 1 048 576 rows and 256 columns; external links, macros and DTDs are refused with IMPORT_UNSAFE_ENTRY; the writer emits text as inline strings with `quotePrefix` (never formulas), numbers with <= 15 significant digits as numeric cells and longer ones as text listed in the export report.

**Test to write first** (TDD):
```
`fr_other_04_xlsx_roundtrip`: write 3 rows (text `=1+1`, money 12.50, date 2026-03-31) and read back: the text is the string `=1+1` with quotePrefix, the number equals 12.50 exactly, the date equals the ISO date. `fr_other_04_xlsx_hostile`: a ZIP with 1 001 entries -> IMPORT_TOO_LARGE; ratio 101 -> refused; an entry named `../x` -> IMPORT_UNSAFE_ENTRY; an `externalLinks/` part -> IMPORT_UNSAFE_ENTRY; a DOCTYPE in the sheet XML -> IMPORT_UNSAFE_ENTRY; `vbaProject.bin` -> IMPORT_UNSAFE_ENTRY; a 16-digit decimal is written as text and reported.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Reading never expands beyond the limits (checked by counting bytes, not by trusting headers)

---

### TASK-63 — Adapters: GUI and CLI stubs and catalog fragments for the ancillary features

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61
**Spec refs**: FR-85, FR-20
**Files in scope**:
- apps/gui/src/features/{dashboard,search,calendar,time,knowledge,transfer}/{mod,worker}.rs (stubs)
- apps/gui/src/help/mod.rs (stub)
- apps/gui/src/features/mod.rs
- apps/gui/src/worker.rs
- apps/gui/src/shell/routes.rs
- apps/gui/src/i18n/mod.rs
- locales/it/LC_MESSAGES/fragments/{dashboard,search,calendar,time,knowledge,transfer,help}.po (headers)
- locales/en/LC_MESSAGES/fragments/{dashboard,search,calendar,time,knowledge,transfer,help}.po (headers)
- locales/fragments/{dashboard,search,calendar,time,knowledge,transfer,help}.pot (headers)
- apps/cli/src/args.rs
- apps/cli/src/commands/mod.rs
- apps/cli/src/commands/{search,dashboard,calendar,reminder,timer,time,kb,export,import}.rs (stubs)
**Agent**: rust-engineer
**Tech context**: egui feature registration, clap subcommand stubs

**Description**:
Create the GUI feature stubs, route entries, worker `Command` variants for the new operations, one empty catalog fragment per feature (registered once in `fragments!`), the CLI nouns `search`, `dashboard`, `calendar`, `reminder`, `timer`, `time`, `kb`, `export`, `import` with stub command files, so the feature tasks never edit shared files.

**Test to write first** (TDD):
```
`fr_other_06_registered`: every new fragment `.pot` is registered (TASK-46 test); the CLI declared-equals-offered test passes with the PENDING(W4) list unchanged; every new route has a title string in IT and EN.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No feature logic here
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-64 — Search: application service and derived FTS5 index

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61, TASK-59, TASK-13
**Spec refs**: FR-61, FR-62, FR-63, FR-64, NFR-M6-03
**Files in scope**:
- crates/application/src/search/**
- crates/persistence/src/search/**
**Agent**: rust-engineer
**Tech context**: SQLite FTS5 derived index, audit catch-up, safe query building

**Description**:
Implement the derived index file `<dataset>/derived/search.sqlite` (meta: format version, dataset instance, audit watermark; `search_doc` FTS5 with unicode61 remove_diacritics 2), catch-up from the audit trail, rebuild from stored data as an executor job, and query building: each term is emitted as an FTS5 string literal with doubled quotes plus a prefix star and bound as a parameter. Indexed: code and name of clients, projects, jobs, quotes, invoices; client notes, history text, job work notes and instructions; knowledgebase text. Attachment contents are never indexed. Hits are filtered by archived status and by whether the caller is offered the kind list operation.

**Test to write first** (TDD):
```
`fr_other_01_fts_injection`: queries `"`, `a" OR "b`, `NEAR(a b)`, `*`, `col:x`, `a AND` return a valid (possibly empty) result and never an FTS or SQL error; no dataset row changes. `fr_other_01_rebuild`: delete the index file, search -> SEARCH_INDEX_REBUILDING and a rebuild job; after rebuild the same query returns the same hits; an index whose meta instance differs is rebuilt. `fr_other_01_archived`: an archived client appears only with `include_archived`. `fr_other_01_no_attachments`: text inside an attachment file is not found. After 3 writes the caught-up index finds the new record.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The index file is outside backup and export (asserted)
- [ ] No user text reaches SQL or FTS syntax unescaped

---

### TASK-65 — Time tracking: application service and repository

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61, TASK-60, TASK-10
**Spec refs**: FR-65, FR-66, FR-67, FR-68, NFR-M6-11, NFR-M6-12
**Files in scope**:
- crates/application/src/time_tracking/**
- crates/persistence/src/repo/time.rs
- crates/persistence/tests/m6_time_repo.rs
**Agent**: rust-engineer
**Tech context**: persisted timer sessions and intervals, audited corrections

**Description**:
Start, pause, resume, stop and list entries over `time_session`, `time_interval`, `time_entry`; one active session enforced by the partial unique index; a running session found at startup enters `recovery` (keep running or stop at a time <= now); corrections insert an immutable `time_entry_correction` row plus an audit row; applying time is a GUI-only dry run then confirm through the existing job-line quantity path with the expected job revision.

**Test to write first** (TDD):
```
`fr_other_02_survives_kill`: start at 09:00, drop the store without stop, reopen at 09:45: the session is in recovery with elapsed 2700 s and 0 completed intervals lost. `fr_other_02_one_active`: start while running -> TIMER_ACTIVE; pause with no session -> TIMER_NOT_ACTIVE; any action on a session in recovery -> TIMER_RECOVERY_REQUIRED. `fr_other_02_correct_audited`: correcting 3600 to 3000 with a reason inserts a correction row (old 3600, new 3000) and one audit row; an empty reason is refused. `fr_other_02_apply`: applying 5400 s to an hours line of scale 2 with a stale job revision -> REVISION_CONFLICT; confirm with the plan token sets quantity 1.50.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No floating-point in persistence or application time code

---

### TASK-66 — Knowledgebase: application service, Markdown blocks and external-edit detection

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61, TASK-54
**Spec refs**: FR-69, FR-70, FR-71
**Files in scope**:
- crates/application/src/knowledge/**
**Agent**: rust-engineer
**Tech context**: pulldown-cmark typed blocks, managed files, hash comparison

**Description**:
Hierarchy of Markdown articles stored as managed files under `Knowledgebase/` of the Business root through the existing managed-file port; parse with `pulldown-cmark` into typed `ArticleBlock`s (raw HTML shown as text, links never opened automatically); save compares the disk hash with the stored `content_sha256` and reports `KB_EXTERNAL_EDIT` with both versions without overwriting; title uniqueness among siblings on the folded title; cycle refusal; attachments as registered file entries; delete is a dry run plus confirm.

**Test to write first** (TDD):
```
`fr_other_03_external_edit`: an article saved with hash H1, its file edited on disk to H2, then save -> KB_EXTERNAL_EDIT carrying both texts, the disk file still has the H2 bytes and no new blob exists. `fr_other_03_markdown`: `# T`, a blank line, then `<script>x</script> [l](javascript:alert(1))` yields a Heading and a Paragraph whose inline Text contains the raw `<script>` text and a Link with target `javascript:alert(1)` marked never-open; moving article A under its own child -> refused; siblings `Guide` and `guide` -> KB_TITLE_TAKEN.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No filesystem path crosses the port boundary other than RelPath

---

### TASK-67 — Knowledgebase: repository

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61, TASK-13
**Spec refs**: FR-69, FR-70
**Files in scope**:
- crates/persistence/src/repo/knowledge.rs
- crates/persistence/tests/m6_kb_repo.rs
**Agent**: rust-engineer
**Tech context**: rusqlite repository, file registry identity

**Description**:
Implement the article store port over `kb_article` and `kb_attachment` (hierarchy, sort order, folded title uniqueness, `fs_entry` and `blob` references, expected-revision updates).

**Test to write first** (TDD):
```
`fr_other_03_repo`: insert a root, a child and an attachment; a sibling title clash -> typed unique error; update with a stale revision -> REVISION_CONFLICT; deleting an article that has children is refused by an FK; listing children is keyset-paged at 100.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No SQL outside crates/persistence

---

### TASK-68 — Transfer: export and structured import application services

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61, TASK-57, TASK-62, TASK-58
**Spec refs**: FR-72, FR-73, FR-74, FR-75, FR-76, FR-77, FR-78, NFR-M6-03, NFR-M6-06
**Files in scope**:
- crates/application/src/transfer/**
**Agent**: rust-engineer
**Tech context**: tabular export, scenario mapping, dry run, chunked keyed import

**Description**:
Export: module query -> rows -> `wl-tabular` writer (csv, json, xlsx) with value types and currency preserved. Import scenarios clients, contacts, jobs: dry run parses with the scenario `NumberLocale` and `DateOrder`, returns a per-row report (no cell values), nothing written; run is keyed by SHA-256 of bytes and mapping, rows commit in chunks of 500 and each row is recorded so a retry skips done rows; creation goes through the existing use cases. Export refused when the caller lacks the Export capability. Prices and financial records are not importable.

**Test to write first** (TDD):
```
`fr_other_04_dry_run`: a 6-row clients CSV with one value that does not match the scenario locale produces 5 valid rows and one RowProblem {row 4, column `credit_limit`, code IMPORT_AMBIGUOUS_VALUE} and writes nothing (fake store counters 0). `fr_other_04_retry`: kill after the 2nd chunk of a 1 200-row import, rerun with the same key: 1 200 created in total, no duplicate, `skipped_done` = 1 000. `fr_other_04_hostile`: a cell `=cmd` is imported as text and exported back with the apostrophe; a mapping naming an unknown column -> IMPORT_MAPPING_INVALID listing it. `fr_other_04_export_denied`: a caller without Export -> ACCESS_DENIED.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Logs carry codes and row numbers, never cell values (asserted with a capturing logger)

---

### TASK-69 — Transfer: import run repository

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61, TASK-13
**Spec refs**: FR-74, NFR-M6-12
**Files in scope**:
- crates/persistence/src/repo/transfer.rs
- crates/persistence/tests/m6_transfer_repo.rs
**Agent**: rust-engineer
**Tech context**: rusqlite repository, idempotent run records

**Description**:
Implement the import-run store over `imp_run` and `imp_row`: create a run keyed by source and mapping hash, record row outcomes in chunk transactions, state transitions running/done/failed/cancelled, lookup of done rows.

**Test to write first** (TDD):
```
`fr_other_04_run_store`: creating a run with an existing idempotency key returns the existing run; recording rows 1..500 in one transaction and failing at 250 leaves 0 rows recorded; `imp_row` has no column that can store a cell value (schema assertion).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No SQL outside crates/persistence

---

### TASK-70 — Calendar and reminders: application service, reminder store, notifier port

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61, TASK-13
**Spec refs**: FR-80, FR-81, FR-82, FR-83, FR-84
**Files in scope**:
- crates/application/src/calendar/**
- crates/persistence/src/repo/reminders.rs
- crates/persistence/tests/m6_reminders_repo.rs
- crates/platform/src/desktop.rs
- crates/platform/src/desktop/**
- crates/platform/src/desktop_tests.rs
**Agent**: rust-engineer
**Tech context**: dated read model, injected clock, XDG notification portal

**Description**:
`calendar.range` over dated jobs (deadline, assigned), quotes (requested), invoices (due) and follow-ups (`client_history.due_on`) for <= 366 days and <= 5 000 entries with status filters; reminders as `cal_reminder` rows; a reminder is due by the injected clock; `DesktopPort::notify` uses the XDG notification portal on Linux and returns `Unavailable(NotSupported)` on Windows (OQ-30); `notified_at` is written once.

**Test to write first** (TDD):
```
`fr_other_05_range`: with 4 dated records (job deadline 2026-03-10, invoice due 2026-03-10, follow-up 2026-03-12, quote 2026-04-01) the range 03-01..03-31 returns 3 entries in date order, the kind filter Invoice returns 1, the status filter returns only matching entries. `fr_other_05_due`: reminder due_at 10:00, FixedClock 09:59:59 -> not due, 10:00:00 -> due; dismissed -> never due; `notified_at` is set once (a second tick sends no second notification). `fr_other_05_notify_unavailable`: a fake DesktopPort returning Unavailable makes the service report `NotifyUnavailable` and keeps the in-app flag.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The desktop notification fake is injected (no real portal call in tests)

---

### TASK-71 — Dashboard: application service over authoritative finance views

**Wave**: 23
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61
**Spec refs**: FR-59, NFR-M6-14
**Files in scope**:
- crates/application/src/dashboard/**
**Agent**: rust-engineer
**Tech context**: composition of existing finance summaries

**Description**:
`dashboard.get` composes OpenJobs, DueThisWeek, OverdueInvoices, Outstanding per currency, RevenueThisYear per currency and UpcomingReminders from the account, finance-summary and list services already used by the account views; it contains no second calculation.

**Test to write first** (TDD):
```
`fr_other_01_dashboard_authoritative`: with fake services returning outstanding {EUR 1200.00, USD 300.00} the widget equals those values exactly and never a sum across currencies; a grep assertion shows the module performs no arithmetic on Money; the overdue count uses the injected `as_of` date.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No arithmetic on money in the module

---

### TASK-72 — Backend-local: search composition, index catch-up hook and integration tests

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-64, TASK-61
**Spec refs**: FR-61, FR-62, FR-63, FR-64, NFR-M6-03
**Files in scope**:
- crates/backend-local/src/business/search.rs
- crates/backend-local/src/search_index.rs
- crates/backend-local/tests/m6_search.rs
**Agent**: rust-engineer
**Tech context**: composition root, audit watermark hook, access filtering

**Description**:
Wire `SearchBackend` and the GUI-only `SearchAdmin::rebuild_search_index` to the application service and persistence index; after any committed write (or before a search) apply the audit catch-up; filter hits by archived status and by whether the caller is offered the kind list operation (access mode); results are a top-K list (default 50, max 100, `truncated` flag), no cursor.

**Test to write first** (TDD):
```
`fr_other_01_access_filter`: with the MCP caller in ReadOnly and the quote list not offered to MCP, a quote matching the text is absent from MCP hits and present for the GUI. `fr_other_01_catch_up`: create a client, search by its code -> found without manual rebuild; index file deleted -> first search returns SEARCH_INDEX_REBUILDING and after the rebuild job the hit appears. `fr_other_01_limits`: limit 100 ok, 101 refused; `truncated` true when more than K hits exist. `nfr_m6_03_search_p95`: 100k synthetic records, p95 of 200 queries <= 300 ms in a release-profile run (recorded; debug runs `#[ignore]`). Index lives outside backup and export (archive listing assertion).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Native timing recorded for the native-perf job, PARTIAL until CI

---

### TASK-73 — Backend-local: time tracking composition and integration tests

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-65, TASK-61
**Spec refs**: FR-65, FR-66, FR-67, FR-68
**Files in scope**:
- crates/backend-local/src/business/time.rs
- crates/backend-local/tests/m6_time.rs
**Agent**: rust-engineer
**Tech context**: composition root, real store kill and reopen

**Description**:
Wire `TimeBackend` and the GUI-only `TimeAdmin` (recover, apply) to the services and repository with the injected clock; timer operations are Write for CLI and MCP in Read & write only; correction is CLI Confirm; recover and apply are GUI-only.

**Test to write first** (TDD):
```
`fr_other_02_kill_reopen`: with a real store, start timer on job J at FixedClock 09:00, kill without stop, reopen at 09:45 -> `active_timer` reports RecoveryRequired with elapsed 2700; recover with StopAt(09:30) creates an entry of 1800 s; StopAt later than now is refused. `fr_other_02_mcp_modes`: MCP in ReadOnly cannot call timer_start (ACCESS_DENIED); in Read & write it can; `time_entry.apply` is refused for MCP and CLI. `fr_other_02_audit`: each correction writes one audit row with the reason code.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No timer operation changes a job quantity except `time_entry.apply` by the GUI caller

---

### TASK-74 — Backend-local: knowledgebase composition and integration tests

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-66, TASK-67, TASK-61
**Spec refs**: FR-69, FR-70, FR-71, NFR-M6-09
**Files in scope**:
- crates/backend-local/src/business/knowledge.rs
- crates/backend-local/tests/m6_knowledge.rs
**Agent**: rust-engineer
**Tech context**: managed files on a temp Business root, backup round trip

**Description**:
Wire `KnowledgeBackend` and `KnowledgeAdmin` (resolve conflict, attach) to the application service, repository and managed-file port on a real temporary Business root; articles are Markdown files under `Knowledgebase/`.

**Test to write first** (TDD):
```
`fr_other_03_files_on_disk`: saving `Guide/Setup` creates `Knowledgebase/Guide/Setup.md` with the exact bytes and an `fs_entry`; editing the file externally then saving -> KB_EXTERNAL_EDIT and the external bytes survive; `resolve_conflict(Keep::Disk)` adopts the disk text, `Keep::App` writes the app text only after confirmation. `fr_other_03_attachment`: attaching a user-chosen synthetic file registers metadata only; `get_article` returns no host path. Backup then restore keeps `kb_article` rows and files (NFR-M6-09). MCP `kb_save` allowed in Read & write, `kb_delete` Hidden.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No host path appears in any ArticleView

---

### TASK-75 — Backend-local: export, import and account statement composition

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-68, TASK-69, TASK-61
**Spec refs**: FR-72, FR-74, FR-75, FR-76, FR-77, FR-79, NFR-M6-06, NFR-M6-12
**Files in scope**:
- crates/backend-local/src/business/transfer.rs
- crates/backend-local/tests/m6_transfer.rs
**Agent**: rust-engineer
**Tech context**: composition root, export capability gate, chunked import on a real store, document.generate statement

**Description**:
Wire `TransferBackend`: `export.records` (Export class: refused unless the caller mode and policy allow it, Disabled refused, MCP always refused), `import.dry_run`, keyed chunked `import.run` through the existing create use cases, `import.get`; add the client account statement test through `document.generate` with the built-in `account_statement` template.

**Test to write first** (TDD):
```
`fr_other_04_import_kill`: import 1 200 clients with a fault injected after the 2nd chunk; rerun with the same key -> 1 200 clients, no duplicates, counted tables equal a clean single run (NFR-M6-12). `fr_other_04_export_gate`: CLI in ReadOnly may export (Export capability), MCP -> ACCESS_DENIED, CLI Disabled -> ACCESS_DENIED. `fr_other_04_hostile_set`: a CSV with `=cmd` cells imports as text; an XLSX zip bomb -> IMPORT_TOO_LARGE; an XLSX with external link -> IMPORT_UNSAFE_ENTRY; a 300 MiB inline payload -> IMPORT_TOO_LARGE; no raw cell value in any captured log line. `fr_other_04_statement`: the statement for a client with invoice 1000.00 EUR and payment 400.00 EUR shows balance 600.00 in Italian and English (structured amounts equal).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Statement amounts come from authoritative finance summaries only

---

### TASK-76 — Backend-local: calendar, reminders and dashboard composition

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-70, TASK-71, TASK-61
**Spec refs**: FR-59, FR-80, FR-81, FR-82, FR-83, FR-84
**Files in scope**:
- crates/backend-local/src/business/calendar.rs
- crates/backend-local/src/business/dashboard.rs
- crates/backend-local/tests/m6_calendar.rs
- crates/backend-local/tests/m6_dashboard.rs
**Agent**: rust-engineer
**Tech context**: composition root, read models over real store, injected clock

**Description**:
Wire `CalendarBackend` (range, reminders list/save/dismiss) and `DashboardBackend` to the services on a real store; reminders attach to existing records; the notifier port is injected.

**Test to write first** (TDD):
```
`fr_other_05_real_store`: a job with deadline, an invoice due the same day and a follow-up produce 3 entries for the month; selecting an entry yields its `RecordRef`; reminder saved for the job at 10:00 is due at FixedClock 10:00 and not before; dismissing removes it from due. `fr_other_01_dashboard_equals_summaries`: dashboard Outstanding per currency equals `finance.summary` for the same dataset (EUR and USD seeded) and OverdueInvoices equals the list count with due date before `as_of`. MCP dashboard_get allowed in ReadOnly.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Dashboard shows no figure that differs from the finance summaries

---

### TASK-77 — Mock backend: search, time, knowledge, calendar, dashboard and transfer families

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-61
**Spec refs**: FR-19
**Files in scope**:
- crates/backend-api/src/mock/search.rs
- crates/backend-api/src/mock/time.rs
- crates/backend-api/src/mock/knowledge.rs
- crates/backend-api/src/mock/calendar.rs (also holds the dashboard)
- crates/backend-api/src/mock/transfer.rs
- crates/backend-api/tests/mock_families_d.rs
**Agent**: rust-engineer
**Tech context**: in-memory mock, shared contract helpers

**Description**:
Implement the new families in the mock through the contract helpers with no business rule (timer state is a plain enum, search returns stored titles by substring, import is a count).

**Test to write first** (TDD):
```
`fr_arch_06_mock_d`: unknown article id -> NOT_FOUND; stale revision on `kb.save` -> REVISION_CONFLICT; search limit 101 -> page-size refusal; starting a second timer -> TIMER_ACTIVE (code only, matches local); export for an unknown module -> INVALID_REQUEST; the trait-completeness test lists no Unsupported family.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No money arithmetic or rule logic in the mock

---

### TASK-78 — GUI: dashboard and customisable widget order

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-63, TASK-56
**Spec refs**: FR-59, FR-60
**Files in scope**:
- apps/gui/src/features/dashboard/**
- locales/it/LC_MESSAGES/fragments/dashboard.po
- locales/en/LC_MESSAGES/fragments/dashboard.po
- locales/fragments/dashboard.pot
**Agent**: rust-engineer
**Tech context**: egui dashboard V44 V131, canon C44 C91 C23 C47, saved dashboard view

**Description**:
Dashboard widgets (open jobs, due this week, overdue invoices, outstanding and revenue per currency, upcoming reminders) from `dashboard.get`; widget order saved as a `dashboard` saved view; empty and error states; amounts displayed exactly as returned, never summed across currencies.

**Test to write first** (TDD):
```
`fr_other_01_gui_dashboard`: fake backend returns outstanding EUR 1200.00 and USD 300.00 -> two separate tiles with those strings and a named AccessKit node each; moving a widget with keyboard saves a `dashboard` view with the new order; the empty dataset shows the empty state text in IT and EN.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the dashboard fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V44, V131, C44, C91, C23, C47 (components and views as named in the spec GUI scope table).

---

### TASK-79 — GUI: global search box and results

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-63, TASK-56
**Spec refs**: FR-32, FR-61, FR-63
**Files in scope**:
- apps/gui/src/features/search/**
- apps/gui/src/shell/search_box.rs
- apps/gui/src/shell/mod.rs (one line)
- locales/it/LC_MESSAGES/fragments/search.po
- locales/en/LC_MESSAGES/fragments/search.po
- locales/fragments/search.pot
**Agent**: rust-engineer
**Tech context**: egui search V39, canon C23 C47, shell search box

**Description**:
Global search box (Ctrl+K), debounced query, results grouped by kind with plain snippets, selecting a hit opens the record through `OpenRecords`, a "more results" action opens the module grid with the same text, and the rebuilding notice for SEARCH_INDEX_REBUILDING. Text goes to the backend unmodified; the GUI never builds queries.

**Test to write first** (TDD):
```
`fr_ux_02_global_search`: typing `ros` emits one `search.records` call after the debounce (fake clock) with text `ros` and kinds empty; selecting the Client hit opens that client record; SEARCH_INDEX_REBUILDING shows the catalog notice and retries once on completion; a `truncated` result offers the grid action carrying the same text; results have named AccessKit nodes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the search fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V39, C23, C47 (components and views as named in the spec GUI scope table).

---

### TASK-80 — GUI: calendar views, reminders and in-app notifications

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-63, TASK-56
**Spec refs**: FR-80, FR-81, FR-82, FR-83, FR-84
**Files in scope**:
- apps/gui/src/features/calendar/**
- locales/it/LC_MESSAGES/fragments/calendar.po
- locales/en/LC_MESSAGES/fragments/calendar.po
- locales/fragments/calendar.pot
**Agent**: rust-engineer
**Tech context**: egui calendar V45, canon C46 C68 C25 C49 C50, request_repaint_after

**Description**:
Day, week, month and timeline views over `calendar.range`, status filters, selecting an entry opens its record, reminder create/dismiss, a 60 s `request_repaint_after` tick that asks for due reminders and shows the C49 toast and C50 banner; when the platform notification is `Unavailable` the app says so once.

**Test to write first** (TDD):
```
`fr_other_05_gui_views`: the same 5 entries render in day, week, month and timeline modes with the date placement of the model; status filter Open hides Paid; Enter on an entry emits the open-record intent with its `RecordRef`; a due reminder with notifier Unavailable shows the toast and the one-time notice text; the tick is requested with 60 s and never busy-loops (repaint request count 1 per tick).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the calendar fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V45, C46, C68, C25, C49, C50 (components and views as named in the spec GUI scope table).

---

### TASK-81 — GUI: timer, time entries, recovery prompt and apply to job line

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-63, TASK-56
**Spec refs**: FR-65, FR-66, FR-67, FR-68
**Files in scope**:
- apps/gui/src/features/time/**
- locales/it/LC_MESSAGES/fragments/time.po
- locales/en/LC_MESSAGES/fragments/time.po
- locales/fragments/time.pot
**Agent**: rust-engineer
**Tech context**: egui time views V83 V130, canon C64 C21 C51

**Description**:
Timer control on a job (start, pause, resume, stop), elapsed display from the backend `elapsed_seconds`, the C64 recovery prompt after a restart (keep running or stop at an entered time), time-entry list with correction (reason required) and the apply-to-job-line dialog that shows the dry-run quantity and requires explicit confirmation.

**Test to write first** (TDD):
```
`fr_other_02_gui_recovery`: a backend reply `RecoveryRequired` opens C64 with the elapsed value and two actions; entering a stop time after now shows the field error and sends nothing; `fr_other_02_gui_apply`: Apply shows the dry-run quantity 1.50 h, Confirm sends the confirm call with the expected job revision once; TIMER_ACTIVE reply shows the catalog message naming the active job.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the time fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V83, V130, C64, C21, C51 (components and views as named in the spec GUI scope table).

---

### TASK-82 — GUI: knowledgebase tree, Markdown view, conflict compare and attachments

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-63, TASK-56
**Spec refs**: FR-69, FR-70, FR-71
**Files in scope**:
- apps/gui/src/features/knowledge/**
- locales/it/LC_MESSAGES/fragments/knowledge.po
- locales/en/LC_MESSAGES/fragments/knowledge.po
- locales/fragments/knowledge.pot
**Agent**: rust-engineer
**Tech context**: egui knowledge V82 V136, canon C69 C35 C53

**Description**:
Article tree with create, rename, move and delete (confirm), Markdown editor and rendered view from typed `ArticleBlock`s (raw HTML shown as text, links displayed with their target and never opened automatically), attachment list (metadata only), and the V136 compare view when `KB_EXTERNAL_EDIT` is returned with Keep disk / Keep app choices.

**Test to write first** (TDD):
```
`fr_other_03_gui_conflict`: a save replying KB_EXTERNAL_EDIT opens V136 with both texts; choosing Keep disk sends `resolve_conflict(Disk)`; the draft stays until resolved. `fr_other_03_gui_render`: blocks Heading, Paragraph with a Link `javascript:alert(1)` render the link as text with a visible target and no click handler that opens a URL; the tree is operable by keyboard (arrows expand, Enter opens).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the knowledge fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V82, V136, C69, C35, C53 (components and views as named in the spec GUI scope table).

---

### TASK-83 — GUI: export, import wizard, field mapping, error report and account statement

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-63, TASK-56
**Spec refs**: FR-72, FR-73, FR-74, FR-75, FR-76, FR-77, FR-79
**Files in scope**:
- apps/gui/src/features/transfer/**
- locales/it/LC_MESSAGES/fragments/transfer.po
- locales/en/LC_MESSAGES/fragments/transfer.po
- locales/fragments/transfer.pot
**Agent**: rust-engineer
**Tech context**: egui transfer V84 V133 V56 V134 V132, canon C67 C54 C38 C36, file choosers through portals

**Description**:
Export dialog (module, format csv/json/xlsx, columns, "all matches" via the saved query hash), import wizard (scenario, file chosen through the chooser, locale and date order, field mapping, dry-run report with rejected rows and codes only, run with progress and cancel), and the client account statement action that opens the generated document in Italian or English.

**Test to write first** (TDD):
```
`fr_other_04_gui_wizard`: choosing file, scenario Clients and mapping, then Dry run shows 5 valid and 1 rejected row (row 4, code text from the catalog) and the Run button is disabled until a dry run exists; cancel during run emits the cancel token once; the export dialog is not offered when the backend says Export is not allowed; `fr_other_04_gui_statement`: choosing language English calls `document.generate` with template `account_statement` and language en.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The GUI shows row numbers and codes, never cell values
- [ ] Catalog parity passes for the transfer fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V84, V133, V56, V134, V132, C67, C54, C38, C36 (components and views as named in the spec GUI scope table).

---

### TASK-84 — GUI: context help, F1 and guided creation flows

**Wave**: 24
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-63, TASK-56
**Spec refs**: FR-85, FR-86
**Files in scope**:
- apps/gui/src/help/**
- apps/gui/src/app.rs (F1 binding only)
- apps/gui/src/features/{clients,catalog,quotes,jobs,invoices}/mod.rs (public entry-point accessors only)
- locales/it/LC_MESSAGES/fragments/help.po
- locales/en/LC_MESSAGES/fragments/help.po
- locales/fragments/help.pot
**Agent**: rust-engineer
**Tech context**: egui help V93, canon C56 C54, composition of existing forms

**Description**:
A route-to-topic table opens V93 on F1 from each primary screen with topic text from the catalog in both languages; guided creation (C54) chains the existing create forms and operations for client, contact, service, quote, job and invoice; no backend operation is added.

**Test to write first** (TDD):
```
`fr_other_06_help_topics`: for every primary route in `Route::ALL` the table has a topic and both languages have its text (a missing topic fails naming the route); F1 on the Jobs route opens the Jobs topic; `fr_other_06_guided`: each of the 6 guided flows opens the matching create form and ends at the same backend call as the direct form (recorded call log equal).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the help fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V93, C56, C54 (components and views as named in the spec GUI scope table).

---

### TASK-85 — CLI: search, dashboard, calendar and reminder commands

**Wave**: 25
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-72, TASK-76, TASK-63
**Spec refs**: FR-59, FR-61, FR-80, FR-81, FR-83
**Files in scope**:
- apps/cli/src/commands/{search,dashboard,calendar,reminder}.rs
- apps/cli/src/commands/pending_w4/search_cal.rs
- apps/cli/tests/m6_cli_search_cal.rs
**Agent**: rust-engineer
**Tech context**: clap CLI commands over typed requests

**Description**:
Implement `search <text> [--kind K]`, `dashboard`, `calendar --from --to [--kind] [--status]`, `reminder list|save|dismiss` with JSON and table output and the standard exit codes; remove this task entries from its PENDING(W4) file.

**Test to write first** (TDD):
```
`fr_other_01_cli_search`: `search "Rossi" --kind client` prints the hit titles of the backend and exit 0; text of 257 chars -> exit 5 (SEARCH_QUERY_INVALID); `calendar --from 2026-01-01 --to 2027-01-02` -> INVALID_REQUEST (367 days); `reminder dismiss` with a stale `--expected-revision` -> exit 5; declared-equals-offered test passes for these operations.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Own PENDING(W4) entries removed

---

### TASK-86 — CLI: timer, time and knowledgebase commands

**Wave**: 25
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-73, TASK-74, TASK-63
**Spec refs**: FR-65, FR-67, FR-69, FR-71
**Files in scope**:
- apps/cli/src/commands/{timer,time,kb}.rs
- apps/cli/src/commands/pending_w4/time_kb.rs
- apps/cli/tests/m6_cli_time_kb.rs
**Agent**: rust-engineer
**Tech context**: clap CLI commands, dry-run and confirm

**Description**:
Implement `timer get|start|pause|resume|stop`, `time list|correct --dry-run|--confirm`, `kb list|get|save|delete --dry-run|--confirm`; no recover, apply, resolve-conflict or attach subcommand exists.

**Test to write first** (TDD):
```
`fr_other_02_cli_timer`: `timer start --job J` twice -> second exit 5 with code TIMER_ACTIVE; `time correct --dry-run` prints the plan and writes nothing; `--confirm` without a token -> exit 9; `kb delete` without confirm refuses; `timer recover` -> clap usage error; declared-equals-offered passes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Own PENDING(W4) entries removed

---

### TASK-87 — CLI: export and import commands

**Wave**: 25
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-75, TASK-63
**Spec refs**: FR-72, FR-75, FR-76, FR-77
**Files in scope**:
- apps/cli/src/commands/{export,import}.rs
- apps/cli/src/commands/pending_w4/transfer.rs
- apps/cli/tests/m6_cli_transfer.rs
**Agent**: rust-engineer
**Tech context**: clap CLI, stdout-only binary output, file read by the CLI

**Description**:
Implement `export <module> --format csv|json|xlsx [--input query.json]` writing bytes to stdout only (refused on a terminal with STDOUT_IS_TERMINAL, exit 2) and `import dry-run|run|get --scenario S --input F --mapping M [--confirm]` where the CLI reads the user-named file and sends bytes, so no path reaches the backend.

**Test to write first** (TDD):
```
`fr_other_04_cli_export`: `export clients --format csv` to a pipe starts with the UTF-8 BOM and CRLF rows and a cell `=x` is prefixed; on a terminal -> exit 2; `--output` -> usage error. `fr_other_04_cli_import`: `import run` without `--confirm` and key -> exit 9; with them and a 3-row file -> report created 3; rerun -> created 0, skipped_done 3; a file over 256 MiB -> IMPORT_TOO_LARGE before any send.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Own PENDING(W4) entries removed

---

### TASK-88 — MCP: ancillary tools tests (list, modes, bounds, results)

**Wave**: 25
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-72, TASK-73, TASK-74, TASK-76, TASK-75
**Spec refs**: FR-01, FR-03, FR-06, FR-07, NFR-M6-04
**Files in scope**:
- apps/mcp/tests/m6_ancillary.rs
**Agent**: test-writer-fixer
**Tech context**: rmcp stdio tests over the generated catalogue

**Description**:
Test-only: the generated MCP catalogue after the ancillary wave: advertised set per mode, limits, forbidden classes and result shape for the new tools.

**Test to write first** (TDD):
```
`fr_mcp_01_ancillary_list`: in Read & write the list contains `search_records`, `dashboard_get`, `calendar_range`, `reminder_save`, `timer_start`, `kb_save` and does not contain `export_records`, `import_run`, `kb_delete`, `time_entry_correct`, `time_entry_apply`, `timer_recover`, `search_rebuild`; in ReadOnly it also lacks `reminder_save`, `timer_start`, `kb_save`; `kb_list` limit 101 -> PAGE_SIZE refusal; `fr_mcp_02_ancillary_results`: a `kb_get` result with attachments has no key `path` or `bytes`; calling `export_records` by name -> ACCESS_DENIED and the session ends.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Tests derive expectations from the registry, not from a hand list

---

### TASK-89 — Conformance: samples, exemptions and contract suite for the ancillary families

**Wave**: 25
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-72, TASK-73, TASK-74, TASK-76, TASK-75, TASK-77
**Spec refs**: FR-18, FR-19, FR-05
**Files in scope**:
- crates/backend-local/tests/support/samples/{search,time,knowledge,calendar,transfer}.rs
- crates/backend-local/tests/mode_matrix.rs
- crates/backend-local/tests/conformance.rs
**Agent**: rust-engineer
**Tech context**: conformance samples, mode matrix, generic contract suite

**Description**:
Add a success and a refusal sample (or a typed Exemption: GUI-only chooser input for `kb.attach`, GUI-only maintenance for `search.rebuild`, `timer.recover`, `time_entry.apply`, `kb.resolve_conflict`) for every ancillary operation, remove all PENDING(W4) entries from the mode matrix, and append the new families to `TASK-28` on the local and mock backends.

**Test to write first** (TDD):
```
`fr_arch_06_ancillary_complete`: zero operations of these families without sample or exemption; for each sample the allowed mode succeeds and the refused mode returns ACCESS_DENIED with no audit row; `TASK-28` passes for search, time, knowledge, calendar, transfer on both backends; the cursor-binding case of `TASK-28` is now enabled for list operations with cursors (jobs, invoices, proposals, kb, time entries).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] mode_matrix holds no PENDING(W4) entry

---

### TASK-90 — Exit run for the ancillary services phase

**Wave**: 26
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-85, TASK-86, TASK-87, TASK-88, TASK-89, TASK-78, TASK-79, TASK-80, TASK-81, TASK-82, TASK-83, TASK-84
**Spec refs**: FR-59..FR-86 exit evidence, NFR-M6-03, NFR-M6-06, NFR-M6-09, NFR-M6-12, NFR-M6-16
**Files in scope**:
- docs/traceability/m6-run-log.md (append)
- this plan, section 6 (append-only)
- formatting-only changes from `cargo fmt --all` (single-task wave)
**Agent**: test-writer-fixer
**Tech context**: verification run, evidence recording

**Description**:
Run the exit commands of TASK-53, then `python3 tests/check_catalogs.py`, the offline session test (`unshare -n` or `not run`), and the release-profile search and dry-run timing tests; append results to the run log. Windows and Flatpak desktop notification and native timing are recorded `not run: <CI job>`.

**Test to write first** (TDD):
```
The run-log section lists every command with exit code; no PASS without a command, commit and environment.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Evidence recorded honestly

---

### TASK-91 — backend-api and application contract: migration operations and dataset origin

**Wave**: 27
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-90
**Spec refs**: FR-90, FR-91, FR-92, FR-93, FR-95, FR-96, NFR-M6-14
**Files in scope**:
- crates/backend-api/src/migration.rs
- crates/backend-api/src/registry.rs
- crates/backend-api/src/error.rs
- crates/backend-api/src/lib.rs
- crates/backend-api/tests/m6_migration_contract.rs
- crates/application/src/migration_ports.rs
- crates/application/src/dataset_ports.rs
- crates/application/src/lib.rs
- apps/mcp/src/tools.rs
- apps/mcp/src/schema.rs
- apps/gui/src/executor/invalidate.rs
- crates/backend-local/tests/mode_matrix.rs (typed exemptions)
- apps/cli/src/commands/mod.rs (PENDING(W5) entries)
**Agent**: rust-engineer
**Tech context**: typed contract, registry rows, application ports, exhaustive matches

**Description**:
Spec 5.1.4 migration contract: `SourceFile`, `MigrationSource` (`Chosen(Vec<UserChosenPath>)` has no Deserialize), `Inventory`, `MappingReport`, `ReconciliationReport`, `MigrationBackend`, GUI-only `MigrationAdmin`; registry rows migration.inventory/dry_run/report (Read, CLI R, MCP Hidden), migration.stage (Maintenance, CLI Confirm, keyed, MCP Hidden), migration.signoff and migration.abandon (Maintenance, Hidden/Hidden); error codes MIGRATION_SOURCE_CHANGED, MIGRATION_REPORT_STALE, MIGRATION_SIGNOFF_REQUIRED; `RecordKind::MigrationRun`, `ConsequenceCode::DatasetStaged`; application ports for staging, id mapping, payload store, skip log and signoff; `DatasetOrigin::Imported`. MCP and GUI arms as in earlier contract tasks; the trait is not yet in `BusinessBackend` (task TASK-94).

**Test to write first** (TDD):
```
`fr_mig_02_registry_rows`: migration.* are MCP Hidden in every mode; migration.stage is keyed with CLI Confirm; signoff and abandon are Hidden for CLI and MCP (no CLI path to activation, OQ-28b). `fr_mig_02_no_path_input`: JSON containing a `path` for `MigrationSource` is rejected and `Chosen` cannot be deserialized. Exit-code mapping: MIGRATION_SOURCE_CHANGED -> 6, MIGRATION_SIGNOFF_REQUIRED -> 9 (existing table extended and tested).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Every temporary pending entry is tagged `PENDING(W5)` and named with its removing task

---

### TASK-92 — Synthetic 5D-shaped TO3000 fixtures, oracles and the FIN-FX-T06 entry

**Wave**: 27
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-90
**Spec refs**: FR-97, FR-98, NFR-M6-10
**Files in scope**:
- crates/fixtures/src/to3000/**
- crates/fixtures/src/lib.rs (one module line; generate() is not changed)
- tests/fixtures/to3000/**
- tests/fixtures/financial/fin_fx_t.json
- tests/fixtures/README.md
**Agent**: rust-engineer
**Tech context**: deterministic fixture generator, hand-written oracles, encodings

**Description**:
A generator module separate from the pinned one (not called by `generate()`; `GENERATOR_VERSION` and the three existing SHA-256 manifests stay unchanged) that produces synthetic 5D-shaped CSV tables (clients, contacts, jobs, quotes, invoices with posted totals, payments and links, price lists, plus credential and access-policy tables that must be skipped) in CP1252, UTF-16LE with BOM and UTF-8, with NULL, empty and unknown source values, locale dates and decimals, conflicting and missing FX evidence, and deterministic ids. Commit the generated files under `tests/fixtures/to3000/` with their own SHA-256 manifest and a hand-written expected-results JSON (inventory counts, per-table staged counts, per-currency posted totals in minor units, skipped counts). Add the hand-written `FIN-FX-T06` entry to `fin_fx_t.json` (historical invoice, payment and links with independent rates; traceable legacy FX difference where evidence exists; missing and conflicting evidence flagged; imported posted amounts unchanged; no fabricated zero).

**Test to write first** (TDD):
```
`nfr_m6_10_regenerate`: regenerating in memory equals the committed bytes for every file and the manifest hash; the three existing manifests and `GENERATOR_VERSION` are byte-identical to the pre-change values (hard-coded expected hashes in the test); the oracle JSON counts equal a hand count of the generated rows (e.g. 40 clients, 120 jobs, 60 invoices, EUR posted total 123456 minor units as written in the oracle); generated files contain no real names (a deny-pattern check against the synthetic name list).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Synthetic data only; no value derived from private references

---

### TASK-93 — wl-migration: decoding, source values and the mapping sheet

**Wave**: 27
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-90, TASK-54
**Spec refs**: FR-87, FR-88, FR-89
**Files in scope**:
- crates/migration/src/lib.rs
- crates/migration/src/decode.rs
- crates/migration/src/mapping.rs
- crates/migration/src/{inventory,dry_run,report,stage,reconcile}.rs (empty stubs)
- crates/migration/mapping/to3000.v1.json
- crates/migration/tests/decode_*.rs
**Agent**: rust-engineer
**Tech context**: CSV decoding, column mapping sheet JSON, SourceValue

**Description**:
Decode UTF-16LE (BOM), UTF-8 (BOM) and declared CP1252 through `wl-tabular`; parse into `SourceValue::{Null, Empty, Text}` keeping the three distinct; load and validate the owner-replaceable mapping sheet `to3000.v1.json` (`{version, tables:[{source, target|"opaque"|{excluded: reason}, key, columns:[{source, target, type, unit?, null_marker?}]}]}`, credential and policy tables excluded by name); preserve source identifiers and original payloads. Create empty stubs for the other modules so TASK-95 and TASK-96 own disjoint files.

**Test to write first** (TDD):
```
`fr_mig_01_decode_*`: the TASK-92 CP1252 file decodes the euro sign and quotes correctly; UTF-16LE equals the UTF-8 version row by row; an empty field is `Empty`, an `NULL` marker is `Null`, a `?` is `Text("?")` mapped later to Unknown, never 0 or today. `fr_mig_01_mapping`: a mapping that maps one target twice -> IMPORT_MAPPING_INVALID listing it; an unknown source column -> invalid; a table with `excluded` reason is reported. Source identifiers survive unchanged (`C-0042` stays `C-0042`).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No SQL and no floating-point in the crate

---

### TASK-94 — Wire migration traits: BusinessBackend, mock, local stubs and adapter stubs

**Wave**: 28
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-91
**Spec refs**: FR-19, FR-90
**Files in scope**:
- crates/backend-api/src/lib.rs
- crates/backend-api/src/mock/migration.rs
- crates/backend-api/tests/mock.rs
- crates/backend-local/src/lib.rs
- crates/backend-local/src/business/mod.rs
- crates/backend-local/src/imports.rs (stub)
- crates/backend-local/src/import_activation.rs (stub)
- apps/gui/src/features/migration/{mod,worker}.rs (stubs)
- apps/gui/src/features/mod.rs
- apps/gui/src/worker.rs
- apps/gui/src/shell/routes.rs
- apps/gui/src/i18n/mod.rs
- locales/{it,en}/LC_MESSAGES/fragments/migration.po (headers)
- locales/fragments/migration.pot (header)
- apps/cli/src/args.rs
- apps/cli/src/commands/mod.rs
- apps/cli/src/commands/migration.rs (stub)
**Agent**: rust-engineer
**Tech context**: trait composition, per-file stubs, adapter registration

**Description**:
Add `MigrationBackend` to `BusinessBackend`; implement it and the GUI-only `MigrationAdmin` as Unsupported on the mock and `LocalBackend`; create `imports.rs` and `import_activation.rs` stubs beside `restores.rs`; create the GUI feature stub, route, empty catalog fragment, and the CLI `migration` noun stub.

**Test to write first** (TDD):
```
`tests/mock.rs::other_operations_are_unsupported` lists migration.* as Unsupported on the mock; `fr_mig_02_local_stub`: `LocalBackend::migration_inventory` returns Unsupported; the new fragment is registered (TASK-46 test passes).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No behaviour change outside stubs
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-95 — wl-migration: inventory, dry run and mapping report

**Wave**: 28
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-93, TASK-92
**Spec refs**: FR-90, FR-88, NFR-M6-03
**Files in scope**:
- crates/migration/src/inventory.rs
- crates/migration/src/dry_run.rs
- crates/migration/src/report.rs
- crates/migration/tests/dry_run_*.rs
**Agent**: rust-engineer
**Tech context**: read-only source analysis, hashing before and after

**Description**:
Inventory (file name, SHA-256, length, encoding, row count, unknown files), dry run (mapping report: mapped, preserved-opaque, excluded with reason, problems as codes and row numbers only, needs-review count) over bytes; the source hash is recorded before and after and a difference is `MIGRATION_SOURCE_CHANGED`; the dry run writes nothing and never opens a source for write.

**Test to write first** (TDD):
```
`fr_mig_02_dry_run`: over the TASK-92 set the inventory lists 14 files with the hand-listed hashes and encodings; the mapping report equals the hand-written expected report (mapped 9 tables, opaque 3, excluded 2 with reasons); source bytes unchanged after the run; mutating a source byte between inventory and dry run -> MIGRATION_SOURCE_CHANGED; a 100k-row synthetic CSV dry run finishes in <= 60 s with bounded memory (release profile, recorded). No log line contains a cell value.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Numbers in the oracle are hand-written, not computed by the code under test

---

### TASK-96 — wl-migration: staging rows, deterministic ids, skip denylist and reconciliation

**Wave**: 28
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-93, TASK-91, TASK-92
**Spec refs**: FR-91, FR-93, FR-94, FR-95, FR-96, FR-89
**Files in scope**:
- crates/migration/src/stage.rs
- crates/migration/src/reconcile.rs
- crates/migration/tests/stage_*.rs
**Agent**: rust-engineer
**Tech context**: typed staged rows, deterministic ids, reconciliation report, credential denylist

**Description**:
Produce typed rows for the persistence port with imported ids derived deterministically from (source table, source key); unmapped columns become opaque payload blobs keyed by (table, key, column); posted legacy totals are stored, never recomputed; credential, mail/FTP and access-policy tables are skipped by a denylist and reported as counts and reason codes only; the reconciliation report compares counts per table and posted totals per currency to the minor unit and lists discrepancies and skipped items; the report hash is SHA-256 of its canonical form.

**Test to write first** (TDD):
```
`fr_mig_02_stage_deterministic`: staging the TASK-92 set twice yields identical row sets and ids (hash equal) so a retry gives the same dataset as one clean run; `fr_mig_05_skipped`: the credential table with 3 rows is reported as {table, reason code SKIPPED_CREDENTIAL, count 3} and none of its values appear in rows, payloads or logs; `fr_mig_03_opaque`: a deferred-functionality column is kept as an opaque payload with its source key; `fr_mig_02_reconcile`: totals EUR 123456 minor units staged equal the oracle and a seeded one-cent difference is reported as a discrepancy with table and currency.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No posted amount is recomputed (asserted by comparing stored and staged minor units)

---

### TASK-97 — Persistence: imported-origin staging, provenance tables and import load

**Wave**: 29
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-96, TASK-91, TASK-10
**Spec refs**: FR-91, FR-93, FR-94, FR-95, NFR-M6-09
**Files in scope**:
- crates/persistence/src/staged.rs
- crates/persistence/src/import_load.rs
- crates/persistence/src/repo/migration.rs
- crates/persistence/src/lib.rs (one mod line)
- crates/persistence/tests/m6_import_load.rs
**Agent**: rust-engineer
**Tech context**: staged dataset machinery, bulk load beside bulk_load.rs, provenance repositories

**Description**:
Load the typed rows into a separate staged dataset with `DatasetOrigin::Imported` through `import_load.rs` (beside `bulk_load.rs`, which is not edited), write `mig_run`, `mig_source_file`, `mig_id_map`, `mig_payload` (content store blobs, so backup carries them byte-exact) and `mig_skipped`, enforce that internal code allocation never collides with preserved source numbers (`fin_document_number.origin = legacy`), and keep the run idempotent on the source-set hash.

**Test to write first** (TDD):
```
`fr_mig_03_payload_roundtrip`: an opaque payload of 3 bytes `00 FF 10` stored, backed up and restored returns the same 3 bytes and the same `blob_sha256`; `fr_mig_05_id_map`: each staged row has one `mig_id_map` row (source table, key, target kind, id); a second load of the same source-set hash returns the existing run and writes nothing; a legacy invoice number `A-17` is preserved and a new internal number never equals it; `mig_run` unique on source_set_sha256.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] bulk_load.rs is untouched

---

### TASK-98 — GUI: migration views (inventory, mapping, staging, reconciliation, signoff)

**Wave**: 29
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-94
**Spec refs**: FR-90, FR-91, FR-92, FR-99
**Files in scope**:
- apps/gui/src/features/migration/**
- locales/it/LC_MESSAGES/fragments/migration.po
- locales/en/LC_MESSAGES/fragments/migration.po
- locales/fragments/migration.pot
**Agent**: rust-engineer
**Tech context**: egui migration V36 V67 V68 V69 V77 V99 V107, canon C60 C67 C54 C40

**Description**:
Source selection through the file chooser (read-only), inventory and mapping views with needs-review cells (V99), stage with progress and cancel, reconciliation report view (V77/V107) with per-currency totals, discrepancies and skipped items, and the signoff step that sends the exact report hash and requires an explicit confirmation naming the retained prior dataset. Report and recovery lines are catalog strings equivalent in Italian and English (no cell values shown).

**Test to write first** (TDD):
```
`fr_mig_02_gui_signoff`: Accept is disabled until a reconciliation exists; Accept sends `migration_signoff` with the displayed report hash and `UserConfirmed` once; a MIGRATION_REPORT_STALE reply shows the catalog message and reloads the report; `fr_mig_02_gui_labels`: every report label exists in IT and EN with the same placeholder set; the needs-review cell has a text label as well as colour (AccessKit name present).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Catalog parity passes for the migration fragment
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `${docs-root}/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)
- [ ] Canon anchors for this task: V36, V67, V68, V69, V77, V99, V107, C60, C67, C54, C40 (components and views as named in the spec GUI scope table).

---

### TASK-99 — Backend-local: inventory, dry run, staging and report composition

**Wave**: 30
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-97, TASK-95, TASK-94
**Spec refs**: FR-90, FR-91, FR-93, FR-95, FR-96, NFR-M6-12
**Files in scope**:
- crates/backend-local/src/imports.rs
- crates/backend-local/tests/m6_import.rs
**Agent**: rust-engineer
**Tech context**: composition root, staged dataset, kill and retry

**Description**:
Wire `MigrationBackend` (inventory, dry run, stage, report) with the engine, the staging port and the report store; `migration.stage` is keyed and requires confirmation; the live dataset is never written.

**Test to write first** (TDD):
```
`fr_mig_02_stage_end_to_end`: staging the TASK-92 set creates a separate dataset whose counted tables match the oracle and the live dataset is byte-identical before and after; `fr_mig_02_retry`: kill after half the tables, rerun with the same key -> the final dataset equals one clean run (table-by-table hashes equal); `fr_mig_01_nulls`: rows with NULL, empty and unknown source values keep three distinct states in the staged dataset and none becomes 0 or today; a skipped credential table yields only counts.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The sources are never opened for write (asserted by read-only handles)

---

### TASK-100 — Backend-local: signoff, activation and the FIN-FX-T06 oracle

**Wave**: 30
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-97, TASK-94, TASK-92
**Spec refs**: FR-92, FR-97, FR-94, FR-99
**Files in scope**:
- crates/backend-local/src/import_activation.rs
- crates/backend-local/tests/m6_activation.rs
- crates/backend-local/tests/m6_fin_fx_t06.rs
**Agent**: rust-engineer
**Tech context**: exclusive activation, retained prior dataset, backup and restore round trip

**Description**:
Implement the GUI-only `MigrationAdmin`: signoff bound to the latest report hash (MIGRATION_REPORT_STALE otherwise), activation through the existing exclusive activation with the prior dataset retained, `abandon`; activation without an accepted signoff -> MIGRATION_SIGNOFF_REQUIRED. Run FIN-FX-T06 through the real backend: import, backup, restore, reporting totals and authorized export.

**Test to write first** (TDD):
```
`fr_mig_02_signoff_required`: activation without signoff -> MIGRATION_SIGNOFF_REQUIRED and the live dataset unchanged; signoff with an old report hash -> MIGRATION_REPORT_STALE; accepted signoff activates and the prior dataset still opens. `fin_fx_t06_import_backup_restore`: the hand-written T06 entry: imported invoice and payment keep their posted minor units; legacy FX difference is present where evidence exists and flagged `evidence missing` or `evidence conflicting` otherwise (never 0); after backup and restore the reporting totals per currency and the authorized CSV export equal the oracle; MCP and CLI have no path to signoff (registry assertion).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Imported posted amounts are unchanged after restore

---

### TASK-101 — CLI: migration inventory, dry-run, stage and report

**Wave**: 31
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-99
**Spec refs**: FR-90, FR-91, FR-93
**Files in scope**:
- apps/cli/src/commands/migration.rs
- apps/cli/tests/m6_migration.rs
- apps/cli/src/commands/mod.rs (remove PENDING(W5) entries)
**Agent**: rust-engineer
**Tech context**: clap CLI, bytes sent by the CLI, no activation command

**Description**:
Implement `migration inventory|dry-run|stage|report --input F...`; the CLI reads the named files and sends bytes (total <= 256 MiB); `stage` needs `--confirm` and a key; no signoff, activation or abandon subcommand exists.

**Test to write first** (TDD):
```
`fr_mig_02_cli_stage`: `migration stage` without `--confirm` -> exit 9; with them and the synthetic set -> report printed with counts; rerun with the same key -> same run id; `migration signoff` -> usage error exit 2; MIGRATION_SOURCE_CHANGED -> exit 6; declared-equals-offered passes with an empty pending list.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] CLI pending list is empty

---

### TASK-102 — Conformance: migration family samples, mock and contract suite

**Wave**: 31
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-99, TASK-100, TASK-94
**Spec refs**: FR-18, FR-19
**Files in scope**:
- crates/backend-api/src/mock/migration.rs
- crates/backend-api/tests/mock_families_e.rs
- crates/backend-local/tests/support/samples/migration.rs
- crates/backend-local/tests/mode_matrix.rs
- crates/backend-local/tests/conformance.rs
**Agent**: rust-engineer
**Tech context**: conformance samples, mock family, generic suite

**Description**:
Implement the migration family in the mock through the contract helpers, add success and refusal samples (typed exemptions for GUI-only signoff and abandon), remove the PENDING(W5) entries from the mode matrix and append the family to `TASK-28`.

**Test to write first** (TDD):
```
`fr_arch_06_migration_complete`: no migration operation without sample or exemption; `TASK-28` passes for migration on local and mock; unknown run id -> NOT_FOUND on both; the mock holds no reconciliation logic (returns stored report only).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] mode_matrix holds no PENDING(W5) entry

---

### TASK-103 — Exit run for the TO3000 import phase

**Wave**: 32
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-101, TASK-102, TASK-98, TASK-100
**Spec refs**: FR-87..FR-99 exit evidence, MC-04
**Files in scope**:
- docs/traceability/m6-run-log.md (append)
- this plan, section 6 (append-only)
- formatting-only changes from `cargo fmt --all` (single-task wave)
**Agent**: test-writer-fixer
**Tech context**: verification run, evidence recording

**Description**:
Run the exit commands of TASK-90, the release-profile 100k-row dry-run timing, and record MC-04 evidence (dry run, staging, reconciliation, FIN-FX-T06) with command, commit and environment; reconciliation against the sanitized real 5D dataset is out of scope (M7) and recorded as such.

**Test to write first** (TDD):
```
The run-log section lists every command with exit code; MC-04 is recorded PASS only for the synthetic fixtures and the real-dataset part is `not evidenced (M7)`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No claim about real 5D data

---

### TASK-104 — Windows installer script: per-user, static C runtime, Italian and English

**Wave**: 33
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-103
**Spec refs**: FR-100, FR-101, FR-103
**Files in scope**:
- packaging/windows/**
- .cargo/config.toml
- tests/test_packaging_windows.py
**Agent**: infra-ops
**Tech context**: Inno Setup, MSVC crt-static, Windows per-user install

**Description**:
Update `wordledger.iss`: per-user install without administrator rights, Italian and English languages, application name and output file name carrying the release marker placeholder (no shipped name says only "(development)"), uninstall never removes the business data directory, no redistributable installed. Release builds link the C runtime statically for `x86_64-pc-windows-msvc` (`rustflags = ["-C", "target-feature=+crt-static"]` under that target in `.cargo/config.toml`, keeping the existing alias and runner comment), so no Visual C++ redistributable licence is accepted for the owner. The installer is built and run by the CI job of task TASK-108; nothing is built here.

**Test to write first** (TDD):
```
`test_fr_build_02_iss`: parsing the .iss finds `PrivilegesRequired=lowest`, `[Languages]` entries for italian and english, no `[UninstallDelete]` or `[InstallDelete]` entry touching the data directory (`{userappdata}\WordLedger*` or the configured business path), no `vcredist`/`VC_redist` reference, and an `OutputBaseFilename` or `AppName` that contains the marker placeholder `{#ReleaseStatus}`; `.cargo/config.toml` contains `crt-static` under `[target.x86_64-pc-windows-msvc]`; seeded .iss lacking `lowest` makes the test fail.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Evidence status: PARTIAL, CI job `windows-installer` (not run here)

---

### TASK-105 — Flatpak manifest: metainfo, icon, narrow permissions, offline build inputs

**Wave**: 33
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-103
**Spec refs**: FR-102, FR-103
**Files in scope**:
- packaging/flatpak/**
- tests/test_packaging_flatpak.py
**Agent**: infra-ops
**Tech context**: Flatpak manifest, AppStream metainfo, portals, vendored cargo sources

**Description**:
Add AppStream metainfo (id, name without "(development)", summary, a `release-status` marker placeholder, and no licence element but an explicit TODO comment, because the licence decision is open and no licence is accepted for the owner), an SVG icon, finish-args limited to `--socket=wayland`, `--socket=fallback-x11`, `--device=dri`, `--share=ipc` (files and notifications through portals, no network, no `--filesystem`), the desktop file with the icon, and an offline build definition from vendored crates (no network source at build time). The Flatpak build runs in the CI job of task TASK-108.

**Test to write first** (TDD):
```
`test_fr_build_03_manifest`: manifest finish-args equal exactly the four allowed entries (adding `--share=network` or `--filesystem=home` fails the test); the metainfo XML parses and contains the app id, a name that does not equal "WordLedger (development)" and a `release-status` marker placeholder; the icon file exists and is valid SVG; every `sources` entry of the manifest is a local path or a vendored archive with a sha256 (no git or URL without checksum). `appstreamcli validate` is run only if the tool exists, otherwise recorded `not run`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Evidence status: PARTIAL, CI job `flatpak` (not run here)

---

### TASK-106 — Not-releasable marker: RELEASE-STATUS, package.sh injection and the guard check

**Wave**: 33
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-103
**Spec refs**: FR-103, NFR-M6-13
**Files in scope**:
- packaging/RELEASE-STATUS
- scripts/package.sh
- tests/check_release_marker.py
- tests/test_check_release_marker.py
- the file that renders the About text (locate with `rg -n "About" apps/gui/src`, record in section 6; one line reading `option_env!("WORDLEDGER_RELEASE_STATUS")`; must not be main.rs)
**Agent**: infra-ops
**Tech context**: packaging script, release marker guard, shell and python

**Description**:
`packaging/RELEASE-STATUS` holds `not-releasable: licence decision open` and an optional recorded licence decision line; `package.sh` injects the marker into the installer file name, the metainfo release status and exports `WORDLEDGER_RELEASE_STATUS` for the About text; `tests/check_release_marker.py` fails when the marker is missing from the packaging inputs while no recorded licence decision exists. Passing it without a decision is the point: the artefacts stay marked.

**Test to write first** (TDD):
```
`test_fr_build_02_marker`: with RELEASE-STATUS `not-releasable` and an `.iss`/metainfo that contain the placeholder -> check passes; a packaging input with the literal name `WordLedger (development)` and no marker -> fails naming the file; removing the marker while no licence decision line exists -> fails; with a decision line `licence: <id> recorded 2026-xx-xx` the marker may be absent. `package.sh sources` still lists every include (test_package_sources passes).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Licence decision stays an open blocker in section 6

---

### TASK-107 — Native performance and accessibility harnesses (ignored tests writing JSON)

**Wave**: 33
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-103
**Spec refs**: NFR-M6-01, NFR-M6-07, FR-104
**Files in scope**:
- apps/gui/src/perf_m6.rs
- apps/gui/src/a11y_dump_m6.rs
- apps/gui/src/main.rs (two `mod` lines under cfg(test))
**Agent**: rust-engineer
**Tech context**: egui headless frame timing, AccessKit tree dump, JSON artefacts

**Description**:
`perf_m6.rs`: an `#[ignore]` test generating a 100k-row synthetic job dataset and measuring first page, sort, filter, selection-to-detail, scroll frame times and idle CPU through the shared grid and the local backend, writing JSON (values, git SHA, build profile, hardware string) to the path in `WL_PERF_JSON`. `a11y_dump_m6.rs`: an `#[ignore]` test writing the AccessKit tree of each primary workflow view in it and en to `WL_A11Y_DIR` plus the keyboard-walk log. A small non-ignored smoke profile (1 000 rows) runs in normal CI to keep the harness compiling and the JSON shape stable.

**Test to write first** (TDD):
```
`mc_02_perf_json_shape`: the smoke profile writes JSON with keys first_page_ms, sort_ms, filter_ms, selection_ms, frame_p50_fps, max_ui_block_ms, idle_cpu_pct, git_sha, profile, rows and all numbers finite; `mc_02_a11y_dump_names`: the dump of the jobs view in en contains the grid header nodes with names and no unnamed interactive node; thresholds (500/300/500/150 ms, 50 FPS, 150 ms, 2 %) are constants in the harness and asserted only when `WL_PERF_ENFORCE=1`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Native threshold results stay PARTIAL until the `native-perf` and `native-a11y` jobs run

---

### TASK-108 — CI jobs: flatpak, windows-installer, packaged-gates, native-perf, native-a11y, offline

**Wave**: 34
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-104, TASK-105, TASK-106, TASK-107
**Spec refs**: FR-104, NFR-M6-16, NFR-M6-13
**Files in scope**:
- .github/workflows/ci.yml (jobs below)
- scripts/ci/**
- tests/test_ci_jobs.py
**Agent**: infra-ops
**Tech context**: GitHub Actions workflows, flatpak-builder, Windows runners, strace

**Description**:
Define the jobs of spec 5.5: `flatpak` (ubuntu-24.04, flatpak-builder offline from vendored crates, `appstreamcli validate`, artefact `wordledger.flatpak` and log), `windows-installer` (windows-2022, build the installer, install per user silently, run `wordledger-cli session check` with Italian and English, uninstall, assert the data directory remains), `packaged-gates` (ACCESS/AUTH, CAP/PROP and TPL suites against the installed binaries, both languages), `native-perf` and `native-a11y` (ubuntu-24.04 and windows-2022, run the TASK-107 ignored tests with `WL_PERF_ENFORCE=1`, upload JSON and tree dumps), `offline` (ubuntu-24.04, `strace -f -e trace=network` of a scripted session, fail on any `connect` to a non-local socket). The `catalogs` job already exists. Nothing is run here.

**Test to write first** (TDD):
```
`test_fr_build_02_ci_jobs`: the workflow parses and contains all six job names with the stated runners; the windows-installer job contains steps named install, session-check-it, session-check-en, uninstall and data-dir-assert in that order; the offline job runs strace with `-e trace=network`; every job uploads an artefact; no job installs veraPDF; seeded workflow without the `offline` job makes the test fail.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Every job is recorded PARTIAL naming itself until a CI run exists
- [ ] Container image workflow untouched

---

### TASK-109 — Traceability tooling: evidence rules for PASS, PARTIAL and CI-only gates

**Wave**: 35
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-108
**Spec refs**: FR-105, FR-22, NFR-M6-13
**Files in scope**:
- tests/check_traceability.py
- tests/traceability_contract.py
- tests/test_check_traceability.py
**Agent**: test-writer-fixer
**Tech context**: python traceability checker, matrix schema

**Description**:
Extend the checker: PASS requires command, commit and environment; a packaged or native gate row (MC-01, MC-02 gates, offline, desktop notification, Windows, Flatpak) marked PASS without a CI run id fails; a PARTIAL gate row must name the CI job; the contract exemption list names Unix-only and Windows-only tests (symlink escape, read-only directory, installer) as M5 did (OQ-41); every M6 Rust test name stem from the spec 7.1 stem table is resolvable by the contract.

**Test to write first** (TDD):
```
`test_fr_test_03_*` with seeded rows: PASS with empty commit -> fail; PASS for `MC-01 packaged install` without CI run id -> fail; PARTIAL for the same row without a job name -> fail, with `windows-installer` -> pass; a row citing `rust:fr_prop_01_lifecycle` resolves to the test in m6_proposals.rs; an exemption missing its reason -> fail. The real matrix passes `python3 tests/check_traceability.py`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `python3 -m unittest tests/test_check_traceability.py` passes

---

### TASK-110 — Architecture document: new crates, edges, executor, derived search index

**Wave**: 35
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-108
**Spec refs**: FR-20, NFR-M6-14
**Files in scope**:
- docs/ARCHITECTURE.md
**Agent**: rust-engineer
**Tech context**: architecture documentation matching enforced rules

**Description**:
Document the M6 architecture as built: crate edges of AD-46 (wl-tabular, wl-migration), the GUI executor lanes, open records, the proposal flow (GUI-only review and execution), the derived search index (outside backup), cursor v2, exit-code additions, schema 7 and the "later waves add no DDL" rule, and the network-crate ban. Every statement must match what `tests/check_architecture.py` enforces.

**Test to write first** (TDD):
```
`python3 tests/check_architecture.py` passes; a doc check in the same script (existing mechanism, if any) finds each new crate name in ARCHITECTURE.md; a manual diff review confirms the edges listed equal the Cargo manifests (command output recorded).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] No claim without a corresponding rule or test

---

### TASK-111 — UI canon amendment for the OQ-16 and OQ-28 gaps (awaiting ratification)

**Wave**: 35
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-108
**Spec refs**: FR-58, OQ-03
**Files in scope**:
- docs/canon/ui-design-bible.md (appended amendment section only)
- docs/traceability/canon-coverage-matrix.md
- the source files that carry `CANON GAP` comments for OQ-16 and OQ-28, found by `rg -n "CANON GAP" apps/gui/src` (expected: features/settings/issuer.rs, features/templates/transfer.rs, widgets, shell/routes.rs; list recorded in section 6 first; comments only)
**Agent**: ui-designer
**Tech context**: ui-design-bible amendment, canon coverage matrix, CANON GAP comments

**Description**:
Append an amendment section `UI-CANON-0.7 amendment (awaiting ratification)` that resolves the OQ-16 (template transfer) and OQ-28 (issuer settings) gaps and records the components and states the M6 views added (grid, open-record strip, proposals, migration reconciliation), without editing the ratified body (UI-CANON-0.6). Update the coverage matrix and replace each resolved `CANON GAP` comment with a reference to the amendment section anchor (comment text only, no code change). Ratification is an owner decision and stays an open blocker.

**Test to write first** (TDD):
```
A diff check: every line of `docs/canon/ui-design-bible.md` above the amendment heading is byte-identical to the pre-task file (git diff shows additions only after the heading); the amendment heading contains the words `awaiting ratification`; each gap listed in section 6 has an anchor in the amendment; `cargo check -p wordledger --locked` passes after the comment edits.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Ratified body untouched
- [ ] Canon ratification recorded as an open blocker

---

### TASK-112 — Italian catalogue pass for the ancillary and migration fragments (review pending)

**Wave**: 35
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-103
**Spec refs**: FR-57, FR-99, NFR-M6-08, OQ-02
**Files in scope**:
- locales/it/LC_MESSAGES/fragments/dashboard.po
- locales/it/LC_MESSAGES/fragments/search.po
- locales/it/LC_MESSAGES/fragments/calendar.po
- locales/it/LC_MESSAGES/fragments/time.po
- locales/it/LC_MESSAGES/fragments/knowledge.po
- locales/it/LC_MESSAGES/fragments/transfer.po
- locales/it/LC_MESSAGES/fragments/help.po
- locales/it/LC_MESSAGES/fragments/migration.po
- locales/README.md (status line)
**Agent**: en-it-software-translator
**Tech context**: EN to IT UI strings, gettext, formal register

**Description**:
Review and, where needed, rewrite the Italian strings of the ancillary and migration features against the project glossary (accounting and import/reconciliation terms, formal register, identical placeholders and plural forms); import report and recovery lines must carry the same content as the English ones. Record that native Italian review is pending.

**Test to write first** (TDD):
```
`python3 tests/check_catalogs.py` exits 0; a msgid and placeholder-set diff before and after is empty; the README states `native Italian review: pending`.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Native review recorded as pending, never passed

---

### TASK-113 — Full verification run of the milestone

**Wave**: 36
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-109, TASK-110, TASK-111, TASK-112
**Spec refs**: NFR-M6-13, NFR-M6-14, FR-105
**Files in scope**:
- docs/traceability/m6-run-log.md (append)
- this plan, section 6 (append-only)
- formatting-only changes from `cargo fmt --all` (single-task wave)
**Agent**: test-writer-fixer
**Tech context**: verification run, evidence recording

**Description**:
Run, in this order, and record each with command, git commit, environment and result in the run log: `cargo fmt --all --check`; `cargo clippy --workspace --all-targets --locked -- -D warnings`; `cargo test --workspace --locked`; `python3 tests/check_architecture.py`; `python3 tests/check_traceability.py`; `python3 -m unittest tests/test_check_architecture.py tests/test_check_traceability.py tests/test_package_sources.py`; plus `python3 tests/check_catalogs.py`, `python3 tests/check_release_marker.py` and the new Python unit tests. Anything not runnable here (Flatpak build, installer run, native perf and accessibility, offline strace, veraPDF, physical Windows) is written `not run: <CI job>`.

**Test to write first** (TDD):
```
The final run-log section holds every command above with an exit code; a failing command stops the plan and is listed in section 6 as a blocker; no PASS without command, commit and environment.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] All six mandatory commands exit 0, or the failure is recorded as a blocker and the plan is not marked complete

---

### TASK-114 — Traceability matrix rows, open blockers and plan close-out data

**Wave**: 37
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: no
**Depends on**: TASK-113
**Spec refs**: FR-105, NFR-M6-13, OQ-01, OQ-02, OQ-03, OQ-04
**Files in scope**:
- docs/traceability/requirement-test-matrix.md
- docs/traceability/README.md
- this plan, section 6 (append-only)
**Agent**: test-writer-fixer
**Tech context**: requirement-test matrix, evidence honesty

**Description**:
Update the matrix rows of every M6 requirement from the run log: PASS only with the recorded command, commit and environment; MC-01 and MC-02 packaged and native gates PARTIAL naming `flatpak`, `windows-installer`, `packaged-gates`, `native-perf`, `native-a11y` or `offline`; the PDF/A-2u independent validation stays `not evidenced`; the NFR-01 batch preview row keeps its true status. Record the open blockers in section 6: licence decision (packaging not-releasable), native Italian review pending, canon ratification pending. Note the deliberate departure from the spec: the canon amendment ran in the final waves and recovery guides are in the help wave.

**Test to write first** (TDD):
```
`python3 tests/check_traceability.py` passes; a count of rows by status is recorded before and after; no row for a gate that was not run says PASS (grep assertion over the MC-01, MC-02, offline and notification rows).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] Matrix and README contain no fixed M5 item described as open

---

### TASK-115 — Help update (advisory): English recovery guide, schema 7 and TO3000 payloads

**Wave**: 38
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-114
**Spec refs**: spec 6.3 Help Impact
**Files in scope**:
- docs/recovery/recovery.en.md
- apps/gui/recovery/recovery.en.md
**Agent**: dba
**Tech context**: recovery guide with SQLite count commands; technical-writer is not deployed

**Description**:
Update `docs/recovery/recovery.en.md` section `4-check-the-database` (both the Windows and the Linux sections): a fifth command set, for schema-7 archives only, counts the 18 new `act_*`, `ui_*`, `time_*`, `kb_*`, `cal_*`, `imp_*` and `mig_*` tables (no new money columns) and the schema list adds 7. Update section `recovering-wordledger-data-without-wordledger`: the `files/` row of the archive-content table says preserved TO3000 source values are also blobs, found through `export/csv/mig_payload.csv` (`blob_sha256`), and that the search index is not in the archive because it is rebuilt. Apply the same edits to `apps/gui/recovery/recovery.en.md`. [fallback] AGENTS.md declares no `help-root`; the spec 6.3 paths are used as written. Both pages exist (glob confirmed).

**Test to write first** (TDD):
```
Acceptance: the files reflect the change per the summary; verify by reading both files; `cargo test -p wordledger --locked recovery_guide` (identical copies check) passes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The two English files stay identical
- [ ] Advisory wave: failure does not block plan completion

---

### TASK-116 — Help update (advisory): Italian recovery guide, schema 7 and TO3000 payloads

**Wave**: 38
**Status**: archived
**Archived-date**: 2026-12-17
**Parallel**: yes
**Depends on**: TASK-114
**Spec refs**: spec 6.3 Help Impact
**Files in scope**:
- docs/recovery/recovery.it.md
- apps/gui/recovery/recovery.it.md
**Agent**: en-it-software-translator
**Tech context**: Italian recovery guide matching the English edit

**Description**:
Update `docs/recovery/recovery.it.md` section `4-controllare-il-database`: un quinto gruppo di comandi, solo per gli archivi di schema 7, conta le 18 nuove tabelle act_*, ui_*, time_*, kb_*, cal_*, imp_* e mig_*; l'elenco degli schemi include il 7. Update section `recuperare-i-dati-di-wordledger-senza-wordledger`: la riga files/ della tabella dei contenuti spiega che anche i valori di origine TO3000 conservati sono blob, rintracciabili da export/csv/mig_payload.csv (blob_sha256), e che l'indice di ricerca non è nell'archivio perché viene ricostruito. Same edits in `apps/gui/recovery/recovery.it.md`. [fallback] no `help-root` in AGENTS.md; spec 6.3 paths used as written; both pages exist. The English counterpart is task TASK-115; the pair must stay equivalent.

**Test to write first** (TDD):
```
Acceptance: the files reflect the change per the summary; verify by reading both files; `cargo test -p wordledger --locked recovery_guide` passes.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] The two Italian files stay identical
- [ ] Advisory wave: failure does not block plan completion

---

## 5. Conformance Rules

1. No task in wave N+1 may start before all tasks in wave N are `[x]`. A phase starts only after its exit task (TASK-29, TASK-43, TASK-53, TASK-90, TASK-103) has recorded its commands in `docs/traceability/m6-run-log.md`.
2. Any work not in this plan must be added to section 6 before it starts.
3. A task is complete only when all its acceptance criteria are checked.
4. Deviations are logged in section 6 before the deviating work begins.
5. Implementers must not act on assessment findings, tech debt, or code quality issues that are not listed in their task's spec refs and acceptance criteria.
6. Implementers must not modify files outside their task's "Files in scope" list. The only exception is the exhaustive-match sites that rustc reports for a new `OperationId` variant in a contract task; each such file is written into section 6 before it is edited.
7. **Shared working tree.** Parallel tasks share one tree: no workspace-wide `cargo fmt` (only exit and verification tasks, which run alone in their wave, may run `cargo fmt --all`), no `git stash`, `checkout`, `reset` or any commit or push (owner decision 5), and no editing of an out-of-scope file to fix a build error: report it in section 6 and stop. Each task runs the narrowest targets (`cargo test -p <crate> --locked`, `cargo clippy -p <crate> --all-targets --locked -- -D warnings`) for the crates it touches.
8. **Hot files.** Registry, error codes, `BusinessBackend` supertrait list, mock directory, CLI dispatch, GUI worker command enum, i18n fragment list and `Cargo.lock` are edited only by the contract, wiring or dependency task of their phase. DDL is written once in TASK-07; a DDL change after it is a section 6 plan change that refreshes the archive fingerprint before the milestone exits.
9. **Pending lists.** A temporary `PENDING(W1)`, `PENDING(W4)` or `PENDING(W5)` entry may exist only while the named removing task has not run; each exit task runs `rg "PENDING\(W"` and records that no entry of its own phase remains.
10. **Evidence honesty.** A matrix row or run-log line is PASS only with a recorded command, commit and environment from a run in this container. MC-01 and MC-02 packaged and native gates, offline strace, desktop notifications on Windows and Flatpak, Windows and Flatpak builds, the second-machine fixture hash, 200 % scaling and screen-reader runs stay PARTIAL naming their CI job (`flatpak`, `windows-installer`, `packaged-gates`, `native-perf`, `native-a11y`, `offline`). PDF/A-2u independent validation stays "not evidenced"; veraPDF is not installed. The NFR-01 batch-preview row is never relabelled.
11. **Data and licences.** Synthetic fixtures only; no private reference, credential or real data in the repository; no network access in any workflow; no licence is accepted on the owner's behalf (a new dependency is pinned, inventoried and listed in section 6); the Italian strings are complete but native review is recorded pending, never passed.
12. **Strings.** Every GUI string is added in Italian and English in the same task, with a context, named placeholders and plural forms where needed; domain and persistence crates hold no user-facing literal.
13. **Test names.** Rust tests start with the lower-case parent row ID (`fr_mcp_01_`, `fr_prop_02_`, `fr_ux_02_`, `fr_other_04_`, `fr_mig_02_`, `fin_fx_t06_`, `mc_01_`), never the spec numbers FR-01..FR-105 (OQ-38). Expected values are hand-written, never computed by the code under test.
14. **Task size.** If a task cannot go red to green in one pass, the agent stops, records a proposed split in section 6 and does not widen its scope.
15. Wave 38 (Help docs update) tasks are **advisory**. The plan may be marked complete even if these tasks remain unchecked. They exist to record what user-facing documentation needs updating; if the operator decides to defer the help-update, they mark the wave as `[deferred]` rather than `[x]`. Help-update task failure does NOT block plan completion.

---

## 6. Plan Changes

<!-- Append-only log. Format: YYYY-MM-DD | TASK-XX | added/removed/changed | reason | [LP-IMPACT] if applicable -->

- 2026-12-16 | plan | added | Plan written from the M6 spec; spec waves W1..W6 kept as phases A..F with finer execution waves; contract and wiring tasks split so the workspace compiles after every wave (trait added in one task, added to `BusinessBackend` in the next).
- 2026-12-16 | TASK-111 | changed | [ASSUMED] The canon amendment (spec W3-K, FR-58) is placed in the final waves by orchestrator instruction; gaps found while building (`CANON GAP` comments) are collected for it by TASK-52 and the feature tasks.
- 2026-12-17 | TASK-111 | added | [VERIFIED] Gap list found by `rg -n "CANON GAP" apps/gui/src` and resolved by the amendment (docs/canon/ui-design-bible.md section 22, "UI-CANON-0.7 amendment (awaiting ratification)"): AM-01 settings/issuer.rs and AM-02 settings/documents.rs (OQ-28); AM-03 templates/transfer.rs (export part only) and AM-04 settings/folders.rs, two comments (OQ-16); AM-05 widgets/grid/view.rs (three) and legacy.rs, AM-06 widgets/grid/view_bar.rs, AM-07 shell/routes.rs, AM-08 shell/strip.rs, AM-09 executor/strip.rs, AM-10 features/proposals/view.rs (two) and review.rs (two), AM-11 features/migration/view_report.rs (three). Departure from the plan's expected list: grid.rs is widgets/grid/view.rs; documents.rs and folders.rs also carry OQ-28/OQ-16 gaps. Other CANON GAP comments (C34 chooser, C20 Now, V67 mapping and the rest) are not resolved and keep their comment. Matrix rows FILE-01, TPL-03, TPL-12/13 are PROPOSED (close in M6); TPL-06 and TPL-18 stay PARTIAL. [OPEN BLOCKER] Ratification of the amendment (OQ-03) is an owner decision; the amendment is not normative until then.
- 2026-12-16 | TASK-115, TASK-116 | changed | [ASSUMED] The recovery-guide edits that the spec lists under W1-S are placed in the advisory help wave, per spec 6.3 and the help-wave rule; the spec paths are used as written because AGENTS.md declares no `help-root` ([fallback]); both pages exist.
- 2026-12-16 | TASK-115 | added | Roster gap: `technical-writer` is not deployed in `.claude/agents`. The English guide task is assigned to `dba` (the edit is SQLite count commands) and the Italian one to `en-it-software-translator`; `general-purpose` is not used by any task.
- 2026-12-16 | TASK-51, TASK-112 | added | [ASSUMED] Feature tasks write their Italian strings so the catalog parity tests stay green; `en-it-software-translator` tasks then review them; native Italian review stays pending (OQ-02).
- 2026-12-16 | TASK-56 | added | OQ-39 resolution: `IMPORT_UNSAFE_ENTRY` is added to the error catalogue for XLSX external links, macros and DTDs.
- 2026-12-16 | TASK-79 | changed | [ASSUMED] FR-32 (global search box) is delivered in phase D because it needs the search backend.
- 2026-12-16 | TASK-54 | added | [ASSUMED] `quick-xml` is already in `Cargo.lock` and `pulldown-cmark` is the only new crate (OQ-33); any other lock addition is a plan change; no licence is accepted for the owner.
- 2026-12-16 | TASK-03, TASK-15 | added | [ASSUMED] The demo.* MCP exposure is removed in TASK-15 together with the MCP rewrite (not in the registry task) because existing MCP tests use the demo tools.
- 2026-12-16 | plan | added | Test seams assigned (OQ-42): injectable terminal flag in TASK-16; policy-store failure injection in TASK-11; DesktopPort fake in TASK-70; held write transaction hook in TASK-32; `unshare -n` with a recorded "not run" fallback in TASK-54.
- 2026-12-16 | plan | added | UI tasks (egui views, widgets, shell, forms and help) carry the UI compliance criterion: TASK-17, TASK-26, TASK-34, TASK-35, TASK-38, TASK-40, TASK-41, TASK-42, TASK-47, TASK-50, TASK-52, TASK-63, TASK-78, TASK-79, TASK-80, TASK-81, TASK-82, TASK-83, TASK-84, TASK-94, TASK-98.
- 2026-12-16 | plan | added | [VERIFIED] placeholders: TASK-01 appends the results of the `concat!` include check and of the missing-sample count here before any dependent task starts.
- 2026-12-16 | TASK-01 | added | [VERIFIED] Claim "`tests/test_package_sources.py` fails on the `concat!` include" is STALE: `python3 -m unittest tests/test_package_sources.py -v` run on 2026-12-16 before any change passed (1 test, OK); `crates/backend-local/src/document_ports.rs` already uses plain literals. Added regression tests and `concat!`/`env!("CARGO_MANIFEST_DIR")` resolution with `file:line` failure on computed paths (AD-29); after the change the command passes (7 tests, OK).
- 2026-12-16 | TASK-01 | added | [VERIFIED] Claim "57 M5 operations lack a conformance sample" is STALE: `cargo test -p wl-backend-local --locked --test conformance --test mode_matrix` run on 2026-12-16: conformance 6 passed, mode_matrix 9 passed (including `every_operation_has_a_success_and_a_refusal`), 0 failed. A static cross-check of the 188 `OperationId` variants in `crates/backend-api/src/registry.rs` against `crates/backend-local/tests/support/samples.rs` lists 0 missing; exempt: DocumentOpen, DocumentPrint, FileOpen, DocumentCaptureFacts. TASK-20 and TASK-21 have no recorded list to add; they are to be resized by the orchestrator.


- 2026-12-16 | TASK-18, TASK-19 | changed | Proposal execute seam decided: object-safe per-family ports (`FinanceActions`, `OtherActions`) called with `(&mut dyn BusinessTx, &ExecutionOrder, &request)` from free functions `execute_finance` / `execute_other` inside `ProposalStore::mark_executed_in_tx`; the composition (TASK-27) must implement them with a runner bound to that transaction. Open: `IdempotencyKey::validate` rejects the `:` of `proposal:<id>`; the generic use cases open their own transaction.

- 2026-12-16 | TASK-27 | changed | [BLOCKER, RECORDED] The proposal `executed` transition and the business write are NOT one SQLite transaction in the real backend. Cause: the finance and pricing/CRM/work use cases are generic over `BusinessStore`; `SqliteBusinessStore` opens its own connection per `BEGIN IMMEDIATE` and `SqliteBusinessTx` has no public constructor, so the `&mut dyn BusinessTx` handed to `FinanceActions`/`OtherActions` cannot be turned back into the transaction type the use cases need; invoice and credit-note issue also render and archive documents in M5's staged journal, outside any single transaction. Seam built instead (crates/backend-local/src/business/proposals/execution.rs): `OwnerActions` runs the existing GUI use case once under the owner's authority with the fresh plan token and the key `proposal-<id>` (':' is not a key character), writes the `proposal.execute` audit row, and `ExecutingStore::mark_executed_in_tx` then marks the proposal executed with that result. If the final write fails the effect stands once and the proposal stays approved but reads as stale (RevisionChanged), so it cannot run again (test `a_failed_mark_does_not_run_twice`). A fully atomic execution needs a store-level change (a persistence method that exposes the concrete transaction to a transaction-bound runner) and is a larger change than TASK-27.
- 2026-12-16 | TASK-27 | changed | [VERIFIED] `ProposalView.preview` is read back from the stored canonical plan JSON field by field; `Plan`, `FinancialPreview` and its nested preview types derive `Serialize` only, so the restored preview has `financial: None`. The owner's `ProposalReview.current` is a fresh dry run and has the figures. Adding `Deserialize` to the preview types (backend-api) would lift this.
- 2026-12-16 | TASK-27 | changed | [VERIFIED] `proposal.create` from the graphical backend is `ACCESS_DENIED` (after shape checks): a proposal is prepared for an external interface whose policy it is later compared with, and the owner has none. mode_matrix expects that one result for the owner; every other external-class sample succeeds as the owner. `proposal.simulate` is Read in the registry, so a Read-only CLI is judged on the request, not denied; the TASK-25 process test was corrected to say so and un-ignored.

- 2026-12-16 | TASK-29 | added | [VERIFIED, NOT PASS] Exit run recorded in docs/traceability/m6-run-log.md (commit f8f29d5 plus uncommitted tree, native Linux only). PASS: cargo fmt --all --check, cargo clippy --workspace --all-targets --locked -- -D warnings, tests/check_traceability.py. FAIL: cargo test --workspace --locked (exit 101; 13 failures with --no-fail-fast), tests/check_architecture.py (exit 1), the three unittest modules (exit 1, 3 failures). Blockers, none fixed (out of scope): B1/B2 stale demo.*-through-MCP tests in wl-backend-local after TASK-15 (6 tests); B3 serde_json in wl-application and `is_f64()` at proposals/codec.rs:80 rejected by the architecture check; B4 untracked 0007_m6.sql and proposals.po/.pot make test_build_inputs_are_staged fail until staged; B5 typst CLI and age/rage missing in this container (2 tests, environment); B6 field.proposal.kind has equal Italian and English names (apps/gui messages test); B7 two apps/cli mock-queue tests expect 10 queued calls and find 4. The phase exit is therefore NOT met.

<!-- orchestrator log -->
- 2026-12-16 — orchestrator — Added unplanned fix FIX-01 (test-writer-fixer): crates/backend-api/tests/finance.rs `every_finance_operation_has_a_method` assumed finance ops are the tail of OperationId::ALL; TASK-03's proposal rows broke it. Test-only change. Deviation log (carried into later task prompts): TASK-06: spec name ProposalReview is a data struct; the backend trait for it carries an Admin suffix (grep crates/backend-api/src for the real name before use). Use the real names, not the plan's. || TASK-07: audit_event is keyed by integer seq, so proposal audit FK columns are INTEGER REFERENCES audit_event(seq); kb_article has a partial unique index for root siblings; schema 0007 DDL exists in crates/persistence/migrations but is not registered until TASK-10. || TASK-09 observation: an object-safe port running work inside a store transaction cannot reach the generic GAT BusinessStore::Tx finance traits (InvoiceTx, CashTx...) through `dyn BusinessTx`. The proposal execute seam (TASK-11/12/18/19) must be decided explicitly (e.g. an object-safe combined tx trait or a generic execute port); do not paper over it, and record the chosen seam in plan section 6. || TASK-08: Admin traits (ProposalAdmin etc.) are implemented on GuiBackend, not LocalBackend; CLI and MCP compose LocalBackend and must not expose GUI-only traits. mock.rs is now a mock/ directory with per-family stub files (macros defined in mod.rs, children use `use super::*;`). || TASK-10: schema 7 is registered (SUPPORTED_SCHEMA bumped; fingerprint, counts, dictionary, MUST_BE_EMPTY updated). Do not edit 0007_m6.sql after registration (ledger checksum + fingerprint). Pinned schema numbers elsewhere were updated minimally.
- 2026-12-16 — orchestrator — Phase A exit run (TASK-29) found B1-B7 (docs/traceability/m6-run-log.md). Unplanned fix tasks FIX-02 (B1/B2 stale demo-operation tests, rust-engineer), FIX-03 (B3: allow serde_json for wl-application in tests/check_architecture.py [ASSUMED: it is a workspace dependency already used by persistence; canonical proposal JSON needs it] and rewrite the textual f64 hit in codec.rs), FIX-04 (B6 untranslated field.proposal.kind, en-it-software-translator), FIX-05 (B7 CLI mock accounting). B4 (untracked files must be staged: index-only `git add`, no commit) is handled at the final verification wave; B5 (typst/age/rage absent in the container) stays PARTIAL, run in CI.
- 2026-12-16 | TASK-30 | added | [VERIFIED] Exhaustive-match and construction sites edited outside the task list (rustc-reported; mechanical): apps/cli/src/exit.rs (new BackendError arms, CURSOR_MISMATCH 5), apps/diagnostics/src/main.rs, apps/gui/src/messages.rs plus locales/{wordledger.pot,en,it}/LC_MESSAGES (four failure.* keys), apps/gui/src/executor/invalidation.rs (view.* -> NONE), apps/mcp/src/schema.rs and tools.rs (view.* unadvertised, UNKNOWN_TOOL), crates/backend-local/tests/support/samples/mod.rs (ExemptionReason::GuiOnlyView, closed set 3 -> 4, mode_matrix asserts 4), crates/backend-api/tests/registry.rs (declared table), and `total: None` / `..Default::default()` at the Page, JobQuery and InvoiceQuery literals in crates/application, crates/backend-api/src/mock/mod.rs, crates/backend-api/tests/mock.rs and apps/gui. Design: wl-backend-api gained no dependency (allowlist unchanged), so CursorV2 holds plain text fields, `QueryHash` takes the first 16 bytes of a digest the issuer computes (TASK-36/39 hash `ListQuery::canonical()` with sha2 and encode base64url JSON), ViewDefinition.filter/sort are JSON text not serde_json::Value, and SearchText here is shape-only (trim, 1..=256 chars, <= 16 terms, no NFC) until TASK-59 supplies the domain type; ModuleId/ColumnId/WidgetId are validated lowercase identifiers, ViewId wraps RecordId.
- 2026-12-16 — orchestrator — TASK-40 shipped the saved-view bar behind a ViewCodec trait because apps/gui may not depend on serde_json (architecture allowlist). No planned task supplies the real codec. Unplanned FIX-06 (rust-engineer) is scheduled after Wave 13: supply the concrete JSON codec for job/invoice list queries in a crate the allowlist already permits and wire it in composition, without widening the GUI allowlist. [ASSUMED]
- 2026-12-16 | TASK-43 | added | [VERIFIED, NOT PASS] Exit run for the executor and grid phase recorded in docs/traceability/m6-run-log.md (commit f8f29d5 plus uncommitted tree, native Linux only). PASS: cargo fmt --all --check (after `cargo fmt --all`, formatting only in crates/application/tests/support/unused_ports.rs and crates/backend-local/src/lib.rs), clippy -D warnings, tests/check_architecture.py (TASK-29 B3 cleared), tests/check_traceability.py. FAIL: cargo test --workspace --locked (exit 101, first stop wl-backend-local conformance), the three unittest modules (exit 1, only B4 staging). 500-job batch preview: PASS at the backend, release, p95 73.28 ms vs 2 s (nfr01_m6_batch, 20 runs, digest matched); the earlier 3.70 s GUI figure is not re-proven (GUI frame path stays PARTIAL, native-perf job). 100k-row grid model test passed (0.05 s); native perf PARTIAL (native-perf job). New blockers, none fixed (out of scope): B8 conformance paging_and_cursor_errors_conform is intermittent (job page order varies; failed 4 of 6 observed runs); B9 apps/cli/tests/finance.rs an_empty_list_is_an_object_with_no_rows expects no `total` but list output now carries `"total":0`. B4 (staging) and B5 (typst, age/rage absent) remain. The phase exit is NOT met until B8 and B9 are resolved.
- 2026-12-16 — orchestrator — Phase B exit run (TASK-43) found B8 (intermittent job-list default order) and B9 (stale CLI empty-list envelope). Unplanned FIX-07 (rust-engineer): creation-order tie-break for keyset lists (rowid, or created_at plus rowid for union views; cursor format unchanged). FIX-08 (rust-engineer): CLI list tests expect total only for lists the backend counts (jobs, invoices). FIX-06 supplied the saved-view codec in wl-backend-local.
- 2026-12-16 | TASK-48 | added | [VERIFIED] Rule of AD-35 added to tests/check_architecture.py (SENTENCE_LITERAL `^[A-Z][a-z]+ [a-z]` over non-test, comment-free literals under crates/domain/src and crates/persistence/src; `SENTENCE_ALLOWLIST` maps a path prefix to a reason, an empty reason fails). First run on the tree reported 1612 literals in 11 files, none of them interface text: crates/domain/src/files/defaults.rs (5: default sub-folder names, stored once in the chosen language and never renamed by a language change) and crates/persistence/src/dictionary/{core,crm,documents,finance,m6,pricing,quotes,snapshot,work}.rs (1607: the bilingual data dictionary stored in the dataset for source-independent recovery). Both are allowlisted by path with those reasons; nothing was moved to the GUI. Tests: `python3 -m unittest tests.test_check_architecture` (9 new test_fr_i18n_02_* tests).
- 2026-12-16 | TASK-53 | added | [VERIFIED, NOT PASS] Exit run for the UX and i18n phase recorded in docs/traceability/m6-run-log.md (commit f8f29d5 plus uncommitted tree, native Linux only). PASS: cargo fmt --all --check (after `cargo fmt --all`, formatting only in apps/gui/src/worker.rs and crates/backend-api/src/lib.rs), clippy -D warnings, tests/check_architecture.py, tests/check_traceability.py, tests/check_catalogs.py (0 findings, 63 files), msgfmt --check over all 63 catalogs. FAIL: cargo test --workspace --locked --no-fail-fast (exit 101: 2617 passed, 2 distinct tests failed, both B5 environment: no typst, age or rage), the three unittest modules (exit 1, only B4 staging). B8 and B9 did not recur. Native screen reader, 200 % scaling and native Windows accessibility: not run: native-a11y job; native perf PARTIAL (native-perf job); native Italian review pending (open owner item: incarico/commessa/lavoro for 'job'). The phase exit is NOT met until B4 is staged and B5 is run in CI.

- 2026-12-16 | TASK-55 | added | [VERIFIED] Rustc-reported exhaustive-match sites edited outside the task list (mechanical): apps/diagnostics/src/main.rs, apps/cli/src/exit.rs (TIMER_ACTIVE, TIMER_NOT_ACTIVE, TIMER_RECOVERY_REQUIRED, UNIT_NOT_TIME exit 5; SEARCH_INDEX_REBUILDING exit 7 [ASSUMED: retry-later, like MAINTENANCE_BUSY]), apps/gui/src/messages.rs (five failure.* arms, request.date_range, test array 68 -> 73), apps/gui/src/executor/stale.rs (Module::{Search,Time,Calendar,Dashboard} keep no cache), apps/gui/src/features/proposals/review.rs (ConsequenceCode::TimeApplied), locales/{wordledger.pot,en,it}/LC_MESSAGES/wordledger.po (five failure.*, request.date_range, six field.* keys) and locales/{fragments/proposals.pot,en,it fragments/proposals.po} (proposals.consequence.time_applied), crates/backend-api/tests/registry.rs (declared table, CREATES += timer.start search.rebuild, FIELDS), crates/backend-local/tests/support/samples/mod.rs (EXEMPT += search.rebuild, timer.recover, time_entry.apply as GuiOnlyMaintenance; new PENDING_W4 list; Coverage::Pending now covers both lists), crates/backend-local/tests/mode_matrix.rs (exempt-and-pending check reads PENDING_W4). The plan names apps/gui/src/executor/invalidate.rs; the file is invalidation.rs.
- 2026-12-16 | TASK-55 | added | PENDING(W4) entries, each removed by the named task: (1) crates/backend-local/tests/support/samples/mod.rs PENDING_W4 (13 operations: search.records, dashboard.get, calendar.range, reminder.list/save/dismiss, timer.get/start/pause/resume/stop, time_entry.list, time_entry.correct) -> TASK-89; (2) apps/cli/src/commands/pending_w4/search_cal.rs (search.records, dashboard.get, calendar.range, reminder.list/save/dismiss) -> TASK-85; (3) apps/cli/src/commands/pending_w4/time_kb.rs (timer.*, time_entry.list, time_entry.correct) -> TASK-86 (TASK-56 adds the kb rows here); (4) apps/mcp/src/tools.rs dispatch: the 12 MCP-offered new operations answer Unsupported until LocalBackend composes the traits.
- 2026-12-16 | TASK-55 | changed | [OPEN, ROUTING OWNER] No task between TASK-61 and TASK-88 lists apps/mcp/src/tools.rs, yet the PENDING(W4) arms there (item 4 above) must become real calls once TASK-72, TASK-73 and TASK-76 compose the traits on LocalBackend. Until then `tools/list` advertises 12 tools (search_records, dashboard_get, calendar_range, reminder_list/save/dismiss, timer_get/start/pause/resume/stop, time_entry_list) that answer UNSUPPORTED. Suggest TASK-61 or the first composition task takes the arms; the schema side is complete (apps/mcp/src/schema.rs, upsert shape for reminder_save).
- 2026-12-16 | TASK-55 | changed | Contract names and shapes decided here: id newtypes TimeSessionId, TimeEntryId (time.rs) and ReminderId (calendar.rs); `correct_time_entry` and `apply_time` return `Outcome<...>` (plan or applied) because both take an `Execution`, where spec 5.1.4 shows the bare view; `recover_timer` returns `RecoveryOutcome::{Running, Stopped}`; `ApplyTime.job_line` is a JobId (a job prices one line); ReminderQuery and TimeEntryQuery carry only their filters and the page travels as `&PageRequest`; `RequestProblem::DateRange` (reason DATE_RANGE, top-level INVALID_REQUEST) reports a calendar range that runs backwards or spans more than 366 days (both ends counted); `CalendarStatus` = Open | Overdue | Done [ASSUMED, the spec names the type without values]; reminder note <= 2 000 chars [ASSUMED]; `CorrectTimeEntry.seconds` must fit an i64. knowledge.rs and transfer.rs are empty stubs; their glob re-exports in lib.rs carry an item-level `#[allow(unused_imports, reason)]` that TASK-56 may drop without touching lib.rs otherwise. `reminder.save` is RevisionRule::Expected as in spec 5.1.1; its MCP schema is an upsert (id and expected_revision optional together), so apps/mcp/src/schema.rs gained a Shape::upsert modifier and the envelope test accepts it.
- 2026-12-16 | TASK-55 | added | GUI invalidation: Module gained Search, Time, Calendar and Dashboard; reminder.save/dismiss invalidate Calendar and Dashboard, timer.* and time_entry.correct Time, time_entry.apply Time, Jobs, Projects and Batch, search.rebuild Search; reads invalidate nothing. Job and invoice writes do not yet invalidate Calendar or Dashboard (observation for the calendar and dashboard feature tasks).
- 2026-12-16 | TASK-56 | changed | OQ-39 RESOLVED: `IMPORT_UNSAFE_ENTRY` already existed as BackendError::ImportUnsafeEntry (M5 template import, exit 5); it is reused for an XLSX external link, macro part or DTD, so no variant was added. Size, ratio, entry-count and row limits stay IMPORT_TOO_LARGE (BackendError::ImportTooLarge). Spec 5.1.3 should list both as existing codes. New codes: KB_EXTERNAL_EDIT (exit 6, a conflict), KB_TITLE_TAKEN, IMPORT_ENCODING_UNSUPPORTED, IMPORT_MAPPING_INVALID (nested MappingProblem {UnknownColumn, UnknownTarget, DuplicateTarget}, exit 5, reason_code carries it). IMPORT_AMBIGUOUS_VALUE is a row-report code only: ErrorCode::import_ambiguous_value() and the constant IMPORT_AMBIGUOUS_VALUE, no BackendError variant.
- 2026-12-16 | TASK-56 | changed | Contract names and shapes decided here (the spec 5.1.4 text differs): (1) the structured-import report is `ImportRunReport`, not `ImportReport`, because `ImportReport` is already the template-import report re-exported by the same glob; (2) `ExportRecords` has no `module` and no `serde_json::Value`: wl-backend-api may not depend on serde_json (architecture allowlist), so `query` is the closed enum `ExportQuery` tagged by `module` (clients, projects, jobs, quotes, invoices, credit_notes) wrapping the existing typed list queries, and `module_code()` names the module [ASSUMED module set; TASK-68 and TASK-87 may extend it]; (3) `ImportRequest` is Deserialize only with deny_unknown_fields and carries bytes in `ImportSource::Inline(Vec<u8>)` (JSON `{"inline": [bytes]}`); `Chosen(UserChosenPath)` has no JSON form and Debug prints sizes only; (4) `FieldMapping { column, target }` was unspecified: both are text, the target is checked against the scenario by the application; (5) `delete_article` returns `Outcome<DeleteOutcome>` (it takes an Execution, as TASK-55 did for time_entry.correct) with DeleteOutcome { id, removed }; (6) KnowledgeBackend list takes `&PageRequest` as in TASK-55; `ArticleSummary` added; (7) `SaveArticle` id and expected_revision go together (InvalidValue otherwise), title is trimmed non-empty and at most 200 characters, body at most 1 MiB (KB_TITLE/KB_BODY TooLong); (8) `ImportRequest::validate` checks size (256 MiB), mapping shape and duplicate targets, and separators ('.' or ',' decimal, group none, '.', ',', space or no-break space, never equal to the decimal mark); `validate_run` also requires a well-formed key. Constants MAX_IMPORT_BYTES, MAX_IMPORT_ROWS (100 000, enforced by the importer), MAX_IMPORT_MAPPINGS (256), MAX_EXPORT_COLUMNS (64).
- 2026-12-16 | TASK-56 | added | New RecordKind::{Article, ImportRun} (codes article, import_run). ConsequenceCode::RecordsImported was NOT added: no TASK-56 operation returns a plan that needs it (import.run takes no Execution; the CLI --confirm is adapter-side), so the first task that builds an import plan adds it with its proposals-fragment key. FieldIds kb.parent, kb.title, kb.body (KB_ARTICLE, kb.save only) and import.scenario, import.mapping, import.locale (IMPORT_RUN, import.run only; import.dry_run is a Read so its allowlist is empty by the registry rule); six field.* catalog keys and four failure.* keys (.pot, en, it).
- 2026-12-16 | TASK-56 | added | Registry rows: kb.list/get Read R/R; kb.save Write W/W Expected; kb.delete Destructive C/Hidden Expected; kb.resolve_conflict and kb.attach Write Hidden/Hidden Expected (GUI only); export.records Export R/Hidden; import.dry_run and import.get Read R/Hidden; import.run Maintenance C/Hidden keyed, revision None. KnowledgeAdmin (resolve_conflict(id, Keep::{Disk,App}, rev), attach(id, &UserChosenPath, rev)) is a trait on GuiBackend, not in BusinessBackend; KnowledgeBackend and TransferBackend join BusinessBackend in TASK-61.
- 2026-12-16 | TASK-56 | added | PENDING(W4) entries, each removed by the named task: (1) crates/backend-local/tests/support/samples/mod.rs PENDING_W4 gained kb.list/get/save/delete, export.records, import.dry_run/get/run -> TASK-89; its EXEMPT gained kb.resolve_conflict (GuiOnlyMaintenance) and kb.attach (GuiOnlyChooserInput), final; (2) apps/cli/src/commands/pending_w4/transfer.rs (export.records, import.dry_run/run/get) -> TASK-87; kb.list/get/save/delete joined pending_w4/time_kb.rs -> TASK-86 (its header said the kb rows would); (3) apps/mcp/src/tools.rs: kb.list/get/save answer Unsupported until TASK-74 composes them [OPEN, ROUTING OWNER as for TASK-55: no task lists tools.rs]. The other new rows are not MCP tools (UNKNOWN_TOOL).
- 2026-12-16 | TASK-56 | added | Rustc-reported sites edited outside the task list (mechanical): crates/backend-api/src/{plan,lib}.rs (RecordKind; lib.rs drops the two item-level allows and rustfmt reordered its pub use lines, calendar and knowledge included), crates/backend-api/tests/registry.rs (declared table, KEYED, CREATES, FIELDS), crates/backend-local/tests/support/samples/mod.rs (the file TASK-55 used instead of mode_matrix.rs), apps/gui/src/executor/stale.rs (Module::Knowledge keeps no cache), apps/gui/src/messages.rs (four failure.* arms, test array 73 -> 77), apps/cli/src/exit.rs (KB_EXTERNAL_EDIT exit 6; KB_TITLE_TAKEN, IMPORT_ENCODING_UNSUPPORTED, IMPORT_MAPPING_INVALID exit 5), apps/diagnostics/src/main.rs, locales/{wordledger.pot,en,it}. The plan names apps/gui/src/executor/invalidate.rs; the file is invalidation.rs. GUI invalidation: Module gained Knowledge; kb.save/delete/resolve_conflict/attach invalidate Knowledge, Files and Search; import.run invalidates Clients, Jobs, Projects, Batch, Search, Calendar and Dashboard; reads and export invalidate nothing.
- 2026-12-16 | TASK-56 | changed | [OPEN, CONTRACT GAP] KB_EXTERNAL_EDIT "with both versions" (spec AD-38, V136): BackendError is Copy and payload-free, ArticleView carries only the app's text, and no operation reads the disk version, so the compare view has no contract path. Not widened here (a new read needs an OperationId row and a spec decision); suggest a KnowledgeAdmin read for the disk text before TASK-82. The missing-file state (EC: a deleted article file shows missing with relink) also has no field on ArticleView or ArticleSummary.
- 2026-12-16 — orchestrator — [LP-IMPACT] TASK-80 deviation: the GUI calendar tick has day granularity (backend finance_today) because apps/gui may not read SystemTime; native desktop reminders (OTHER) are PARTIAL until a platform clock seam exists. TASK-81 deviation: apply-to-job-line dry-run quantity is a duplicated formula in the GUI worker layer (the Plan contract carries no quantity); the backend value is shown after confirm.
- 2026-12-16 — orchestrator — FIX-09 (unplanned): TASK-81 left SystemTime::now in apps/gui/src/features/time/model.rs, failing the architecture gate. Fixed by a thin utc_now() wrapper in wl-backend-local over wl_platform::SystemClock; the GUI calls that wrapper. Verified: check_architecture OK, fmt OK, clippy OK, 18 time tests pass, catalog gate PASS.
- 2026-12-16 — orchestrator — FIX-10 (unplanned, closes the OPEN routing entries of TASK-55/TASK-56): no plan task listed apps/mcp/src/tools.rs after the traits were composed, so 15 MCP arms still answered UNSUPPORTED_FEATURE and m6_ancillary fr_mcp_01/02 failed (found by TASK-88 and confirmed by my run of cargo test -p wordledger-mcp). Dispatched to rust-engineer.
- 2026-12-16 — orchestrator — FIX-10 verified: cargo test -p wordledger-mcp all pass (15/7/5/18), CLI tests pass, architecture and traceability checks OK, 0 PENDING(W4) left in apps/mcp/src/tools.rs.
- 2026-12-16 | TASK-90 | added | [VERIFIED, NOT PASS] Exit run for the ancillary services phase recorded in docs/traceability/m6-run-log.md (commit f8f29d5 plus uncommitted tree, native Linux only). PASS: cargo fmt --all --check, clippy -D warnings, tests/check_architecture.py (18 packages), tests/check_traceability.py, tests/check_catalogs.py (84 files, 0 findings), msgfmt --check over 84 catalogs, offline session under `unshare -rn` (plain `unshare -n` refused; m6_proposals and m6_views pass with only loopback visible), release search p95 178.28 ms vs 300 ms (100k records), release job first page p95 up to 198.78 ms (100k jobs, backend path). FAIL: cargo test --workspace --locked --no-fail-fast (exit 101: 2994 passed; 5 distinct failing tests), the three unittest modules (exit 1, only B4 staging). Environment (B5): typst and age/rage absent. New blockers, none fixed: B10 wl-backend-local business::ancillary_tests (2 tests) expect Unsupported, get BusinessRootUnavailable; B11 wl-persistence no_source_file_sums_in_sql fails on untracked crates/persistence/src/repo/reminders.rs:319 (SQL SUM). 100k-row CSV dry-run timing: not run, no such test exists yet (belongs to the migration task, plan line 3757). Windows and Flatpak notification, native timing, offline strace: not run: windows-installer, flatpak, native-perf and offline jobs. apps/cli pending_w4 module is header-only and unread by the declared-equals-offered test, so it can be deleted with its mod line. Phase exit NOT met until B10, B11 are resolved, B4 staged and B5 run in CI.
- 2026-12-16 — orchestrator — FIX-11 (B10: stale Unsupported expectations in backend-local business::ancillary_tests rewritten to the composed behaviour; empty apps/cli pending_w4 module removed) and FIX-12 (B11: reminder repository no longer sums money in SQL; checked Rust totalling, guard unchanged) done and verified; see docs/traceability/m6-run-log.md follow-up section.
- 2026-12-17 — orchestrator — [LP-IMPACT] TASK-100 deviation (OPEN LIMITATION): the profile registry CHECK (crates/persistence/migrations/profile/0001_profile.sql) has no 'imported' dataset origin, so an activated TO3000 import is registered with origin 'restored' (REGISTRY_ORIGIN in crates/backend-local/src/import_activation.rs); provenance is kept in the dataset's mig_run row and audit trail. Fix needs a profile-registry migration (profile 0002) widening the CHECK; not done here (the business-dataset schema 7 and its ledger checksum are frozen, and a registry migration is outside the approved M6 task set). Owner decision needed.
- 2026-12-17 | TASK-103 | added | [VERIFIED, NOT PASS] Exit run for the TO3000 import phase recorded in docs/traceability/m6-run-log.md (commit f8f29d5 plus uncommitted tree, native Linux, synthetic fixtures only). PASS: fmt, clippy -D warnings, check_architecture (18 packages), check_traceability, check_catalogs (87 files, 0 findings), msgfmt (87 files), offline session under `unshare -rn`, release search p95 169.89 ms vs 300 ms, release job first page p95 up to 76.42 ms, release 100k-row dry run 86 ms vs 60 s budget (peak RSS 51 MB), wl-migration 45 passed, m6_fin_fx_t06 + m6_import + m6_activation 23 passed 1 ignored. FAIL: cargo test --workspace (exit 101: 3117 passed, 14 ignored, 3 distinct failures: typst and age/rage absent (B5, CI) and new B12 apps/gui `fr_mig_02_gui_signoff` (accept press sends no migration_signoff call; reproduced twice solo; not fixed, outside scope)); unittest package sources (B4, 23 untracked inputs). MC-04 recorded PASS only for dry run and staging on synthetic fixtures; reconciliation/signoff PARTIAL (B12 plus an ignored accept-through-GUI-backend test); FIN-FX-T06 PASS for staged synthetic data only (activated, backed-up, exported path not evidenced); reconciliation against the sanitized real 5D dataset: not evidenced (M7). Phase exit NOT met until B12 is fixed, B4 staged and B5 run in CI.
- 2026-12-17 — orchestrator — FIX-13 (unplanned): B12 (stale mock fixture in fr_mig_02_gui_signoff) and the ignored m6_activation accept test (fixture staged a made-up digest) fixed in test fixtures only; verified by the orchestrator, see run log follow-up section.
- 2026-12-17 — orchestrator — TASK-108 evidence limit: .github/workflows/ci.yml could not be parsed as YAML in the container (no PyYAML, ruby, yq, node, perl YAML); only a tab/indent heuristic ran (0 tabs, 0 odd-indent lines). The GitHub Actions run is the proof; recorded NOT RUN here. Open owner item (from TASK-105): appstreamcli validate fails with metadata-license-missing until the owner decides the licence; the flatpak job may tolerate only licence findings.
- 2026-12-17 | TASK-113 | added | [VERIFIED, NOT PASS, BLOCKED] Final verification run recorded in docs/traceability/m6-run-log.md (commit f8f29d5 plus uncommitted tree, native Linux only). PASS: cargo fmt --all --check, clippy -D warnings, tests/check_architecture.py (18 packages), tests/check_traceability.py, tests/check_catalogs.py (87 files, 0 findings), tests/check_release_marker.py, the other six Python test files (90 run, 1 skipped for PyYAML). FAIL: cargo test --workspace --locked --no-fail-fast (exit 101: 3126 passed, 15 ignored, 2 failing tests, both B5 environment: typst, and age/rage, absent; re-run in CI) and the unittest command (exit 1: 213 run, 1 failure, B4 23 untracked build inputs). Plan NOT marked complete; blockers B4 (owner stages inputs) and B5 (CI). Observation: tests/test_ci_jobs.py reads every entry of scripts/ci with glob("*"), so a gitignored scripts/ci/__pycache__ makes it error; the directory was deleted and the row re-run (exit 0). Not run here: Flatpak build, installer, native perf and accessibility, offline strace, veraPDF, physical Windows, ci.yml YAML parse (see run log).

- 2026-12-17 | TASK-114 | added | [VERIFIED] Matrix rows of every M6 requirement updated from docs/traceability/m6-run-log.md and a targeted re-run (`cargo test --workspace --locked --no-fail-fast -- --exact <175 distinct names cited by the M6 rows>`: exit 0, 196 passed across binaries, 0 failed; commit f8f29d5 plus uncommitted tree; native Linux container). Rows by status before and after (250 rows): PASS 37 -> 37, PARTIAL 145 -> 191, PLANNED 67 -> 21, FAIL 1 -> 1; of the 75 rows that list M6: PASS 2 -> 2, PARTIAL 25 -> 71, PLANNED 48 -> 2 (ACCESS-T08 and PROP-T06 have no test). No M6 row is PASS: the tree is uncommitted (commit `unrecorded`, the M4 precedent) and no CI run exists. Gate rows are PARTIAL naming their job: offline (FR-ARCH-05, NFR-04), flatpak (DIST-T02, NFR-09), windows-installer and packaged-gates (ACCESS-T09, NFR-09, FR-OTHER-05), native-perf (NFR-01, FR-UX-02, FR-UX-05), native-a11y (NFR-05, FR-UX-01, FR-OTHER-05). FR-TPL-11 and TPL-T08 stay "not evidenced" (no veraPDF run). NFR-01 stays PARTIAL: backend 500-job preview p95 73.28 ms against 2 s, the GUI 3.70 s figure not reproduced and the GUI path not re-measured. Stale M5 claims removed from the matrix (NFR-03) and the README (57 operations without a sample, CLI commands for document.preview and the three reads, canon gaps overdue).
- 2026-12-17 | TASK-114 | added | [OPEN BLOCKERS, OWNER] (1) Licence decision (OQ-01): packaging stays not-releasable; appstreamcli validate reports metadata-license-missing; no licence chosen. (2) Native Italian review pending (OQ-02); the Italian term for job is incarico, commessa or lavoro depending on the catalog and is not chosen. (3) Canon ratification pending (OQ-03): the UI-CANON-0.7 amendment is awaiting ratification. Also open: B4 (23 untracked build inputs, index-only git add by the owner), B5 (typst, age, rage absent here; CI), and every packaged or native gate not run here (flatpak, windows-installer, packaged-gates, native-perf, native-a11y, offline, veraPDF). [LP-IMPACT] none.
- 2026-12-17 | TASK-114 | changed | [DEVIATION FROM THE SPEC, DELIBERATE] The canon amendment (spec W3-K, FR-58) ran in the final waves and the recovery guides (spec W1-S) are written in the help wave (TASK-115, TASK-116), not in the waves the spec names; recorded, not an error. [ASSUMED] Acceptance rows of M6 cite no stem tests as rust: references because tests/traceability_contract.py has no PROOF_NAME_IDS entry for them and the contract is outside this task's files; their Result names the passing parent-row tests and the owner may add the mapping.
- 2026-12-17 — orchestrator — CORRECTION: finishWave(36) ticked TASK-113 as done, but its acceptance criterion "all six mandatory commands exit 0" is NOT met (row 3: only the two typst/age/rage tests fail, B5 environment; row 6: B4 untracked inputs, owner must stage). The milestone build is NOT marked complete; short-plan-close was not run. See docs/traceability/m6-run-log.md TASK-113 section.
- 2026-12-17 — orchestrator — TASK-113 acceptance criterion now met: all six mandatory commands exit 0 (run log, "Re-run after B4 and B5 were cleared"). Supersedes the CORRECTION above. B4 closed by an owner-approved index-only git add of 23 files; B5 closed by the rebuilt container.
