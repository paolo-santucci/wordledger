> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [QP] M1 — Baseline traceability

**Date**: 2026-12-12
**Author**: sp-architect
**Status**: archived
**Archived-date**: 2026-12-12
**Estimated effort**: ≤2h total (content-heavy: ~250 requirement rows, ≥116 coverage rows)
**Origin**: LP milestone 1, `docs/plans/lp-20261207-wordledger-mvp-plan.md` §6 (MC-01, MC-02, MC-03); assessment `docs/specs/sp-20261212-m1-baseline-traceability-assessment/` (`consolidated-inputs.md`, `canon-review.md`, `evidence-review.md`)

---

## 1. Goal

Every LP FR/NFR and every v0.18 acceptance ID has exactly one row in a mechanically checked requirement-to-test matrix (with the Phase 0 build and architecture requirements carrying observed commands, results and commits), and every LP FR plus every canon view is placed in a canon coverage matrix that lists the v0.18 surfaces the UI canon lacks or gets wrong.

---

## 2. Constraints

| ID | Constraint |
|----|-----------|
| C-01 | Records only. No change to product code (`apps/`, `crates/`), `tests/check_architecture.py`, `packaging/`, `.github/`, `docs/canon/`, `docs/PHASE-0-VALIDATION.md`, `STATUS.yaml`, the LP spec/plan or the v0.18 spec. Failures found (EV-C1..C3, CR-C1..C7, ...) are written into the matrices with a closing milestone, not fixed. |
| C-02 | Do not touch `container/`, `scripts/doctor.sh`, `scripts/setup-dev.sh` (the user's uncommitted work). Never commit, push or stage. No CI step is added (`docs/` is untracked). |
| C-03 | Deliverables: matrices and README under `docs/traceability/`; checker and its tests under `tests/`. Python standard library only (Python 3.12 in the container); no third-party package, no `pip install`. |
| C-04 | No invented evidence. `PASS` needs a command actually run (or a hosted run actually read with `gh run view`), its observed result, the commit it ran at and the environment. Phase 0 local rows without a recorded revision get `commit: unrecorded` and cannot be `PASS` (EV-I1). A partial proof is `PARTIAL`, never `PASS`. |
| C-05 | Never cite as evidence: `docs/canon/mockup/static-verification.md` (CR-I2), the harness tests `child_operation` and `locates_cli_when_cargo_embeds_an_unusable_host_path` (EV-I4), GUI unit tests for UX/accessibility claims, the archived prototypes, or mockup PNGs as coverage (CR-I1). |
| C-06 | All shared names, columns, status values and ID sources come from `tests/traceability_contract.py`. No task redefines them; a needed change goes to §8 first. |
| C-07 | Synthetic data only in checker tests; no private references or credentials in any deliverable. |

---

## 3. Contract

### 3.1 Shared types / signatures

**Contract file**: `tests/traceability_contract.py` (written; compiles; its regexes yield 116 FR, 11 NFR, 122 acceptance IDs, 7 LP briefs and 99 views against today's sources).

Summary of what it fixes (the file is authoritative; quote it, do not paraphrase it):

```python
# Inputs (read only)
LP_SPEC      = "docs/specs/lp-20261207-wordledger-mvp-spec.md"
LP_PLAN      = "docs/plans/lp-20261207-wordledger-mvp-plan.md"
PRODUCT_SPEC = "docs/wordledger-product-spec-v0.18.md"
CANON_VIEWS  = "docs/canon/mockup/views.json"          # 99 views, list of {"id": "V01", "title": ...}

# Outputs
REQUIREMENT_MATRIX = "docs/traceability/requirement-test-matrix.md"   # table under "## Matrix"
CANON_MATRIX       = "docs/traceability/canon-coverage-matrix.md"     # tables under "## Coverage", "## Unmapped views"
CELL_LIST_SEPARATOR = "; "     EMPTY_CELL = "-"      # no literal "|" inside cells; blank cells invalid

# ID sources and exact expected counts
LP_REQUIREMENT_ROW = r"^\| ((?:FR-[A-Z0-9]+|NFR)-\d+) \|"                    # FR 116, NFR 11
ACCEPTANCE_ROW     = r"^\|\s*([A-Z0-9]+(?:-[A-Z]+)?-T\d+[A-Z]?)\s*\|"         # 122
EXTRA_ACCEPTANCE_IDS = ("I18N-05",)                                          # found as "^I18N-05:" in v0.18
LP_BRIEF = r"^milestone: (\d+)\nfrs: \[(.*?)\]\nnfrs: \[(.*?)\]"             # 7 briefs

# Requirement-to-test matrix (MC-01, MC-03): 250 rows, one per ID, no ranges
REQUIREMENT_COLUMNS = ("ID", "Source", "Scope", "Milestone", "Test type", "Test reference",
                       "Status", "Command", "Result", "Commit", "Environment")
SOURCES   = ("LP", "v0.18")                        # LP for FR-*/NFR-*, v0.18 otherwise
SCOPES    = ("MVP", "post-MVP", "legacy-evidence")
POST_MVP_IDS = r"^(?:SVC-T\d+|SEC-T0[1-6])$"       # 15 rows; LEGACY_EVIDENCE_IDS = {"FIN-T09B"}
MILESTONES = M1..M7 (list with "; "), or "post-MVP" (post-MVP scope), or "n/a" (legacy-evidence scope)
  # FR/NFR listed in LP briefs: milestone set == set of briefs listing it (e.g. NFR-07 -> "M1; M3; M4")
  # unlisted (NFR-04 today): any milestone; Result contains "not in any LP brief"
TEST_TYPES = ("automated", "manual", "mixed")
STATUSES   = ("PASS", "PARTIAL", "FAIL", "PLANNED")
TEST_REF_PREFIXES = ("rust:", "script:", "ci:", "manual:", "planned:")
  # rust:<name> must appear as "<name>: test" in `cargo test --workspace --locked -- --list`
  # script:<path> and ci:<path>#<job> must exist; FORBIDDEN_RUST_REFS, FORBIDDEN_EVIDENCE_SUBSTRINGS rejected
COMMIT = r"^[0-9a-f]{7,40}$" | "unrecorded" | "-"
  # PASS:    Command, Result, hex Commit, Environment non-empty; >=1 ref not planned:
  # PARTIAL/FAIL: Result non-empty
  # PLANNED: Command, Result, Commit, Environment all "-" (Result may carry the unlisted-brief note)
  # any non-empty Command needs a Commit (hex or unrecorded)
PHASE0_EVIDENCE_IDS = ("FR-BUILD-01", "FR-BUILD-02", "FR-BUILD-03", "FR-TEST-03", "FR-ARCH-03")
  # not PLANNED; Command and Result non-empty

# Canon coverage matrix (MC-02): one row per (requirement, surface) pair
COVERAGE_COLUMNS = ("Req (v0.18)", "LP FR", "Surface needed", "Canon view / component", "Status",
                    "Canon evidence", "Mockup", "Gap / action", "Close in", "Owner decision")
COVERAGE_STATUSES = ("COVERED", "PARTIAL", "OUTDATED", "CONTRADICTS", "MISSING", "NO-UI", "DEFERRED/EXCLUDED")
GAP_STATUSES = {"PARTIAL", "OUTDATED", "CONTRADICTS", "MISSING"}   # Gap/action non-empty, Close in M1..M7
  # NO-UI, DEFERRED/EXCLUDED: Gap/action = reason; Close in "-" or "post-MVP". COVERED: Canon evidence non-empty
MOCKUP_STATES = ("present", "partial", "absent")   # never upgrades Status
OWNER_DECISIONS = ("yes", "no")
Canon view / component cell: V\d{2} and C\d{2} IDs joined by "; ", or "-"
  # every LP FR (not NFR) in "LP FR" of >=1 row
  # every CANON_FINDING_IDS (CR-C1..CR-C7, CR-I1..CR-I15) in "Gap / action" of >=1 row
  # evidence-review findings cited as EV-C1.., EV-I1..
UNMAPPED_VIEW_COLUMNS = ("View", "Title", "Reason")
  # views cited in Coverage ∩ views in Unmapped = ∅; union = all 99 ids in views.json

# Parsed rows: @dataclass(frozen=True) RequirementRow, CoverageRow, UnmappedView (fields in the file)

# Checker public API (tests/check_traceability.py)
expected_requirement_ids() -> dict[str, frozenset[str]]   # raises ValueError on a count mismatch
lp_brief_milestones() -> dict[str, frozenset[str]]
parse_table(text, heading, columns) -> list[tuple[int, tuple[str, ...]]]
check_requirement_matrix(text, cargo_tests: frozenset[str] | None) -> list[str]
check_canon_matrix(text) -> list[str]
main(argv=None) -> int          # 0 clean, 1 errors; --only {requirements,canon}; --test-list PATH
# every error string starts with "<file>:<line>: " or "<file>: "
```

Finding-ID convention (avoids the C1/C1 collision between the two reviews): canon review findings are `CR-C1..CR-C7`, `CR-I1..CR-I15`, `CR-S1..CR-S6`; evidence review findings are `EV-C1..EV-C3`, `EV-I1..EV-I5`.

### 3.2 File boundaries

| Task | Owns (create/modify) | Reads (no modify) |
|------|---------------------|-------------------|
| T-01 | `tests/check_traceability.py`, `tests/test_check_traceability.py` | `tests/traceability_contract.py`, LP spec, LP plan, v0.18 spec, `docs/canon/mockup/views.json` |
| T-02 | `docs/traceability/requirement-test-matrix.md` | contract, checker, LP spec/plan, v0.18 spec, `evidence-review.md`, `consolidated-inputs.md`, `docs/PHASE-0-VALIDATION.md`, `packaging/windows/wordledger.iss`, `.github/workflows/ci.yml`, all `*.rs` test sources |
| T-03 | `docs/traceability/canon-coverage-matrix.md` | contract, checker, LP spec, v0.18 spec, `canon-review.md`, `docs/canon/ui-design-bible.md`, `docs/canon/mockup/*.json`, `docs/canon/mockup/mockup-gallery.md` |
| T-04 | `docs/traceability/README.md`; the `FR-TEST-03` row of `docs/traceability/requirement-test-matrix.md` (after T-02 has finished) | everything above |

T-02 and T-03 are the only parallel pair; they share no owned file. `tests/traceability_contract.py` is owned by nobody in this plan: changes go through §8.

---

## 4. Tasks

### T-01 — Completeness checker `[first]`

**Agent**: test-writer-fixer
**Owns**: `tests/check_traceability.py`, `tests/test_check_traceability.py`
**Reads**: `tests/traceability_contract.py`, `docs/specs/lp-20261207-wordledger-mvp-spec.md`, `docs/plans/lp-20261207-wordledger-mvp-plan.md`, `docs/wordledger-product-spec-v0.18.md`, `docs/canon/mockup/views.json`, `tests/check_architecture.py` (style only)
**Contract refs**: every constant in §3.1; `RequirementRow`, `CoverageRow`, `UnmappedView`; the checker public API
**Tech context**: Python 3.12 stdlib CLI + `unittest` (no pytest available); markdown pipe-table parsing; mirrors `tests/check_architecture.py` (runs `cargo` via `subprocess` with an argument list, prints errors, exits non-zero)

**Failing test first**:
```
// File: tests/test_check_traceability.py (unittest.TestCase classes; inline synthetic markdown strings, no fixture files)
// Setup: build minimal matrices in memory from tiny synthetic ID sets by patching the
//        expected-ID and view sources (unittest.mock.patch on the checker's loaders), plus one
//        real-source test.
// Cases (one assertion each, name states scenario and outcome):
//  test_real_sources_yield_contract_counts            expected_requirement_ids() sizes == EXPECTED_COUNTS
//  test_count_mismatch_raises                         patched spec text with one FR row fewer -> ValueError
//  test_missing_and_extra_and_duplicate_ids_reported  each produces an error naming the ID
//  test_range_id_rejected                             a row "FIN-FX-T01-20" -> error (not an expected ID)
//  test_header_mismatch_reported                      a renamed/reordered column -> error
//  test_blank_cell_rejected                           empty cell instead of "-" -> error
//  test_pass_without_hex_commit_rejected              PASS with "unrecorded" or "-" commit -> error
//  test_pass_with_only_planned_ref_rejected           PASS + "planned:..." only -> error
//  test_planned_with_command_rejected                 PLANNED with a Command -> error
//  test_command_without_commit_rejected               PARTIAL with Command and Commit "-" -> error
//  test_unknown_rust_ref_rejected                     rust:no_such_test with cargo_tests={"a::b"} -> error
//  test_forbidden_harness_ref_rejected                rust:...child_operation -> error
//  test_static_verification_cited_rejected            Result mentioning static-verification.md -> error
//  test_brief_milestone_mismatch_rejected             NFR-07 with "M1" only -> error; "M1; M3; M4" -> none
//  test_post_mvp_and_legacy_scope_enforced            SVC-T01 scope MVP -> error; FIN-T09B milestone M4 -> error
//  test_phase0_row_planned_rejected                   FR-ARCH-03 PLANNED -> error
//  test_canon_missing_fr_reported                     an LP FR absent from "LP FR" -> error
//  test_canon_gap_without_close_in_rejected           MISSING with Close in "-" -> error
//  test_canon_finding_not_cited_reported              CR-I7 absent from Gap / action -> error
//  test_view_both_cited_and_unmapped_rejected         and test_view_neither_cited_nor_unmapped_rejected
//  test_valid_minimal_matrices_pass                   check_*() return [] for well-formed inputs
//  test_main_missing_matrix_file_exits_1              main(["--only","requirements"]) with absent file -> 1
// Act: python3 -m unittest tests/test_check_traceability.py
// Assert: fails first (ImportError: no module check_traceability), then all pass.
```

**Then implement**:
`tests/check_traceability.py` loads the expected ID sets, LP brief milestones and view IDs from the sources named in the contract, parses the matrix tables by heading, and returns one error string per violated rule in §3.1. `main` prints errors, exits 1 on any error or missing matrix, and obtains cargo test names either from `--test-list PATH` or by running `cargo test --workspace --locked -- --list` (stdout lines ending in `: test`). Imports the contract by path the same way `check_architecture.py` resolves `ROOT` (works as `python3 tests/check_traceability.py` from the repo root on Linux and Windows).

**Done when**:
- [x] Failing test exists
- [x] Test passes (`python3 -m unittest tests/test_check_traceability.py`)
- [x] No files outside "Owns" modified (`__pycache__` removed or left ignored)
- [x] Types match §3.1 exactly (no local re-declaration of columns, statuses or regexes)
- [x] `python3 tests/check_traceability.py` exits 1 today with "missing" errors for both matrices (expected until T-02/T-03)

---

### T-02 — Requirement-to-test matrix with Phase 0 evidence (MC-01, MC-03) `[after: T-01] [parallel: T-03]`

**Agent**: test-writer-fixer
**Owns**: `docs/traceability/requirement-test-matrix.md`
**Reads**: see §3.2
**Contract refs**: `REQUIREMENT_MATRIX`, `REQUIREMENT_TABLE_HEADING`, `REQUIREMENT_COLUMNS`, `SOURCES`, `SCOPES`, `POST_MVP_IDS`, `LEGACY_EVIDENCE_IDS`, `MILESTONES`, `TEST_TYPES`, `STATUSES`, `TEST_REF_PREFIXES`, `FORBIDDEN_*`, `COMMIT`, `PHASE0_EVIDENCE_IDS`, `EV-` finding IDs
**Tech context**: test traceability / acceptance matrix; Rust `cargo test` inventory; reading GitHub Actions runs with `gh run view` (read-only)

**Failing test first**:
```
// Test: python3 tests/check_traceability.py --only requirements
// Setup: T-01 done; requirement-test-matrix.md absent.
// Act: run the command.
// Assert before: exit 1, "<REQUIREMENT_MATRIX>: missing".
// Assert after:  exit 0 (cargo test names obtained by the checker itself, not --test-list).
```

**Then implement**:
Write the file with: a short preamble (date, HEAD, dirty-file note, legend pointing at the contract), a `## Phase 0 evidence (MC-03)` section restating the five rows with the full commands and outputs, and the `## Matrix` table of 250 rows ordered LP FR, NFR, then v0.18 acceptance IDs in spec order. Milestones for FR/NFR come from the LP briefs (NFR-04 is in none: pick one, note it, and list it for the owner); milestones for acceptance IDs come from the LP spec §6 phase-gate table. Existing tests are cited as `rust:<name>` from the real `--list` output and give at most `PARTIAL` unless they fully prove the requirement at a recorded commit; everything else is `PLANNED` with a `planned:` ref naming what must be proven.
MC-03 rows must be re-observed, not copied: rerun `cargo test --workspace --locked`, `python3 tests/check_architecture.py`, and read hosted run `48725709156` (`dd84d51`) with `gh run view`. Target statuses from the assessment: FR-BUILD-01 `PASS` (downgrade to `PARTIAL` if the hosted run cannot be read now), FR-BUILD-02 `FAIL` (EV-C3, no VC++ runtime in `wordledger.iss`), FR-BUILD-03 `PARTIAL` (local only, `commit: unrecorded`), FR-TEST-03 `FAIL` (matrix not merged), FR-ARCH-03 `FAIL` (EV-C1 allowlisted `wl-application -> wl-persistence`; EV-C2 no third-party check), each with its closing milestone. NFR-05, NFR-07, NFR-11 are `PARTIAL` or `PLANNED`. FIN-T09B is `legacy-evidence`; SVC-T01..09 and SEC-T01..06 are `post-MVP`.

**Done when**:
- [x] Failing test exists (checker run before the file existed exited 1)
- [x] Test passes (`python3 tests/check_traceability.py --only requirements` exit 0)
- [x] No files outside "Owns" modified; no product, packaging, CI or Phase 0 document edited
- [x] Types match §3.1 exactly
- [x] Every PASS row's command, result and commit were observed in this run (C-04); the commands actually run are listed with exit codes in the task report

---

### T-03 — Canon coverage matrix (MC-02) `[after: T-01] [parallel: T-02]`

**Agent**: ui-designer
**Owns**: `docs/traceability/canon-coverage-matrix.md`
**Reads**: see §3.2
**Contract refs**: `CANON_MATRIX`, `COVERAGE_TABLE_HEADING`, `UNMAPPED_VIEWS_HEADING`, `COVERAGE_COLUMNS`, `COVERAGE_STATUSES`, `GAP_STATUSES`, `MOCKUP_STATES`, `OWNER_DECISIONS`, `VIEW_ID`, `COMPONENT_ID`, `CANON_FINDING_IDS`, `UNMAPPED_VIEW_COLUMNS`, `MILESTONES`
**Tech context**: UI design-system canon audit against product spec v0.18 (documentation only; the canon is read, never edited)

**Failing test first**:
```
// Test: python3 tests/check_traceability.py --only canon
// Setup: T-01 done; canon-coverage-matrix.md absent.
// Act: run the command.
// Assert before: exit 1, "<CANON_MATRIX>: missing".
// Assert after:  exit 0.
```

**Then implement**:
Write the file with a preamble (canon version `UI-CANON-0.3-draft` targets v0.9, unratified; mockup PNG links broken and 7 of 204 present, so Mockup never upgrades Status), a `## Coverage` table with every LP FR in at least one row (backend-only FRs as `NO-UI` with a reason) seeded with CR-C1..C7 and CR-I1..I15, and an `## Unmapped views` table for every V01-V99 not cited. Gap milestones follow the canon review: CR-C2, C3, I8, I9 → M3; CR-C1, C5, I4 → M4; CR-C6, I5-I7 → M5; CR-C4, I10, I13, I14 → M6; CR-C7, I11 → M2 with Owner decision `yes`; CR-I1-I3 → the milestone the owner picks for canon re-baselining (record `yes`). Cite bible lines or view fields as Canon evidence, never a "Source mapping" line alone.

**Done when**:
- [x] Failing test exists (checker run before the file existed exited 1)
- [x] Test passes (`python3 tests/check_traceability.py --only canon` exit 0)
- [x] No files outside "Owns" modified; nothing under `docs/canon/` edited
- [x] Types match §3.1 exactly
- [x] A closing `## Owner decisions` list names: who revises and ratifies the canon and against which revision; restore or drop the mockup PNGs; CR-C7/CR-I11 before M2 starts

---

### T-04 — Integration `[after: T-02, T-03]`

**Agent**: test-writer-fixer
**Owns**: `docs/traceability/README.md`; the `FR-TEST-03` row (and its Phase 0 evidence entry) in `docs/traceability/requirement-test-matrix.md`
**Reads**: all files in §3.2
**Contract refs**: checker `main`; `PHASE0_EVIDENCE_IDS`
**Tech context**: test harness wiring; acceptance-matrix evidence

**Failing test first**:
```
// Integration test: both matrices against the real sources and the real cargo test list.
// Setup: T-02 and T-03 finished; README.md absent.
// Act: python3 tests/check_traceability.py   (no --only, no --test-list)
//      then: test -f docs/traceability/README.md
// Assert before: the README check fails.
// Assert after:  checker exit 0; README exists; FR-TEST-03 Result quotes this checker run
//                (command, exit 0, HEAD commit) and Status stays FAIL with
//                "matrix and checker not merged; no CI step" as the reason.
```

**Then implement**:
Wiring only: write `README.md` (what each matrix answers, how to run the checker and the unit tests, the contract as the rule source, finding-ID convention, the consolidated owner decisions from both matrices: EV-C1 refactor `application` to a repository port or amend FR-ARCH-03; milestone for EV-C2, EV-C3; LP §1.1 overstates "CI-enforced dependency directions"; NFR-04 has no LP brief; canon ratification; PNGs; EV-I2/EV-I3 corrections to `docs/PHASE-0-VALIDATION.md` left to the owner), and update the FR-TEST-03 row with the observed full-checker result. If the full run fails on content that T-02 or T-03 owns, record it in §8 and send it back to that task rather than patching it here.

**Done when**:
- [x] Integration test exists and fails before wiring
- [x] Test passes after wiring
- [x] All prior task tests still pass (`python3 -m unittest tests/test_check_traceability.py`)
- [x] No regressions in broader test suite (`cargo test --workspace --locked`, `python3 tests/check_architecture.py` unchanged)

---

## 5. Execution Order

```
       ┌─────────┐
       │  T-01   │                  ← checker (sequential)
       └────┬────┘
     ┌──────┴──────┐
┌────┴────┐   ┌────┴────┐
│  T-02   │   │  T-03   │           ← parallel (disjoint files)
└────┬────┘   └────┬────┘
     └──────┬──────┘
       ┌────┴────┐
       │  T-04   │                  ← sequential (integration)
       └─────────┘
```

---

## 6. Verification

Run from `/home/wordlegger-dev/wordlegger` after T-04.

1. Format — no Python formatter is installed in the container (no ruff/black); `cargo fmt --all -- --check` (Rust untouched, must stay clean).
2. Lint — no Python linter installed; `python3 -m py_compile tests/traceability_contract.py tests/check_traceability.py tests/test_check_traceability.py`.
3. Type-check — none for Python in this toolchain (no mypy); note it as not run.
4. Scoped tests — `python3 -m unittest tests/test_check_traceability.py`; `python3 tests/check_traceability.py --only requirements`; `python3 tests/check_traceability.py --only canon`.
5. Full suite — `python3 tests/check_traceability.py`; `cargo test --workspace --locked`; `python3 tests/check_architecture.py`.
6. Boundary check — `git status --porcelain` shows only the pre-existing modified files plus new untracked paths under `docs/` and `tests/` (`tests/traceability_contract.py`, `tests/check_traceability.py`, `tests/test_check_traceability.py`); no `__pycache__` left behind.

---

## 7. Preflight Checklist

- [x] §3.1 contract is complete — no TBDs
- [x] §3.1 contract file path is specified and file exists (`tests/traceability_contract.py`, compiled, counts verified against sources)
- [x] §3.2 file boundaries have zero overlap between parallel tasks (T-02 and T-03 own one distinct file each; T-04 touches T-02's file only after T-02 ends)
- [x] Each task references its contract types explicitly
- [x] Failing tests are specified precisely enough for an agent to write them without guessing
- [x] Integration task exists if ≥2 parallel tasks are defined (T-04)

---

## 8. Plan Changes

<!-- - YYYY-MM-DD | T-XX | added/removed/changed | reason -->
