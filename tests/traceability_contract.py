"""Shared contract for the M1 traceability matrices and their checker.

Single source of truth for:
  * where the matrices live and which heading holds each table;
  * the exact column headers, in order;
  * the allowed cell values (status, scope, milestone, ...);
  * where the expected requirement IDs come from and how many there are.

`tests/check_traceability.py` imports this module; the matrix authors read it.
Nothing here runs a check: the rules are data, the checker enforces them.
Stdlib only.
"""

from dataclasses import dataclass
from pathlib import Path
import re

ROOT = Path(__file__).resolve().parents[1]

# --------------------------------------------------------------------------
# Inputs (read, never modified by the checker)
# --------------------------------------------------------------------------

LP_SPEC = ROOT / "docs/specs/lp-20261207-wordlegger-mvp-spec.md"
LP_PLAN = ROOT / "docs/plans/lp-20261207-wordlegger-mvp-plan.md"
PRODUCT_SPEC = ROOT / "docs/wordlegger-product-spec-v0.18.md"
CANON_BIBLE = ROOT / "docs/canon/ui-design-bible.md"
# The view inventory is the first ```json block under this heading of CANON_BIBLE:
# a list of {"id": "V01", "title": ...}.
CANON_VIEWS_HEADING = "### 20.3 View inventory JSON"

# --------------------------------------------------------------------------
# Outputs (the two matrices)
# --------------------------------------------------------------------------

TRACEABILITY_DIR = ROOT / "docs/traceability"
REQUIREMENT_MATRIX = TRACEABILITY_DIR / "requirement-test-matrix.md"
CANON_MATRIX = TRACEABILITY_DIR / "canon-coverage-matrix.md"

# Each table is the first GitHub-style pipe table after its exact heading line.
REQUIREMENT_TABLE_HEADING = "## Matrix"
COVERAGE_TABLE_HEADING = "## Coverage"
UNMAPPED_VIEWS_HEADING = "## Unmapped views"

# A cell never contains a literal "|" (no escaping is supported).
# Inside a cell, several values are separated by CELL_LIST_SEPARATOR.
CELL_LIST_SEPARATOR = "; "
EMPTY_CELL = "-"  # the only spelling of "nothing here"; blank cells are invalid

# --------------------------------------------------------------------------
# ID sources and expected counts
# --------------------------------------------------------------------------

# LP spec FR and NFR table rows, e.g. "| FR-ARCH-03 | ..." and "| NFR-07 | ...".
LP_REQUIREMENT_ROW = re.compile(r"^\| ((?:FR-[A-Z0-9]+|NFR)-\d+) \|", re.MULTILINE)
# v0.18 acceptance-test table rows, e.g. "| FIN-FX-T07 |", "| FIN-T09B |".
ACCEPTANCE_ROW = re.compile(r"^\|\s*([A-Z0-9]+(?:-[A-Z]+)?-T\d+[A-Z]?)\s*\|", re.MULTILINE)
# Acceptance tests with no -T ID; each must still be found in PRODUCT_SPEC
# as a line starting with "<ID>:".
EXTRA_ACCEPTANCE_IDS = ("I18N-05",)
# SP generation briefs in LP_PLAN: "milestone: N\nfrs: [...]\nnfrs: [...]".
LP_BRIEF = re.compile(
    r"^milestone: (\d+)\nfrs: \[(.*?)\]\nnfrs: \[(.*?)\]", re.MULTILINE
)

# Exact counts observed 2026-12-12. A regex that silently matches fewer rows
# fails here; a spec revision must update these numbers and the matrix together.
EXPECTED_COUNTS = {
    "FR": 116,
    "NFR": 11,
    "ACCEPTANCE_T": 122,
    "EXTRA_ACCEPTANCE": len(EXTRA_ACCEPTANCE_IDS),
}
EXPECTED_VIEW_COUNT = 142  # V01-V142 in the view inventory

# --------------------------------------------------------------------------
# Requirement-to-test matrix (MC-01, MC-03)
# --------------------------------------------------------------------------

REQUIREMENT_COLUMNS = (
    "ID",
    "Source",
    "Scope",
    "Milestone",
    "Test type",
    "Test reference",
    "Status",
    "Command",
    "Result",
    "Commit",
    "Environment",
)

SOURCES = ("LP", "v0.18")  # LP for FR-*/NFR-*, v0.18 for acceptance IDs

SCOPES = ("MVP", "post-MVP", "legacy-evidence")
POST_MVP_IDS = re.compile(r"^(?:SVC-T\d+|SEC-T0[1-6])$")
# FIN-T09B (delete and reuse a number) records TO3000 behaviour that
# contradicts FR-FIN-02; it is evidence about the legacy system, not a target.
LEGACY_EVIDENCE_IDS = frozenset({"FIN-T09B"})

# Milestone cell: one or more of M1..M7 joined by CELL_LIST_SEPARATOR, or
# "post-MVP" (scope post-MVP only) or "n/a" (scope legacy-evidence only).
MILESTONES = tuple(f"M{n}" for n in range(1, 8))
POST_MVP_MILESTONE = "post-MVP"
LEGACY_MILESTONE = "n/a"
# For FR-*/NFR-* listed in at least one LP_PLAN brief, the milestone set must
# equal the set of briefs that list the ID. Unlisted IDs (NFR-04 today) take
# any milestone and must say "not in any LP brief" in Result.
UNLISTED_BRIEF_NOTE = "not in any LP brief"

# Finished milestones: no row that lists one of them may still be PLANNED.
CLOSED_MILESTONES = frozenset({"M1", "M2", "M3", "M4"})

# On rows of this milestone, the test name of every rust: reference (its last
# "::" segment) carries the row ID, e.g. fr_fin_01_..., nfr01_..., fin_fx_t07_...
NAMED_REF_MILESTONE = "M4"
# Exempt: references these rows cited before the rule. They are not renamed,
# and the exemption does not extend to other rows. Do not add new tests here.
PRE_M4_RUST_REFS = {
    "FR-DOM-04": frozenset({
        "identity_tests::record_id_round_trips_as_32_lowercase_hex_digits",
        "a_committed_code_is_never_reissued_but_a_rolled_back_one_may_be",
        "concurrent_allocations_yield_distinct_codes",
    }),
    "FR-DATA-08": frozenset({
        "profile_tests::increment_commits_the_value_and_one_audit_row",
        "business_text_never_appears_in_audit_columns",
        "recovery_audit_tests::a_refused_backup_leaves_a_refused_audit_row",
    }),
    "NFR-01": frozenset({"nfr01_m3_business_queries_stay_bounded_on_100k_jobs"}),
    "NFR-02": frozenset({
        "process_tests::a_killed_upgrade_leaves_the_old_dataset_and_can_be_retried",
        "restore_kill_tests::a_kill_after_the_registry_commit_keeps_the_restored_dataset",
        "restore_tests::a_damaged_database_is_copied_aside_before_a_restore_replaces_it",
    }),
    "NFR-07": frozenset({
        "price_tests::total_is_one_rounding_of_the_exact_product_and_monotonic",
        "business::projects::tests::codes_are_unique_and_increasing_across_rolled_back_creates",
    }),
}

TEST_TYPES = ("automated", "manual", "mixed")

STATUSES = ("PASS", "PARTIAL", "FAIL", "PLANNED")

# Test reference cell: one or more refs joined by CELL_LIST_SEPARATOR.
#   rust:<name>     existing cargo test; <name> must appear in the stdout of
#                   `cargo test --workspace --locked -- --list` ("<name>: test")
#   script:<path>   existing repo-relative script, e.g. script:tests/check_architecture.py
#   ci:<path>#<job> existing workflow file and job id, e.g. ci:.github/workflows/ci.yml#native
#   manual:<text>   manual procedure, free text
#   planned:<text>  test not written yet, free text naming what it must prove
TEST_REF_PREFIXES = ("rust:", "script:", "ci:", "manual:", "planned:")
# Tests that are compiled on Unix or on Linux only, so `--list` cannot name them
# elsewhere. The Linux run still requires every one of them.
UNIX_ONLY_RUST_REFS = frozenset({
    "composition_tests::database_files_are_owner_only",
    "process_tests::a_denied_snapshot_stops_the_upgrade_before_any_migration",
    "profile_tests::unix::a_permissive_umask_still_yields_owner_only_modes",
})
LINUX_ONLY_RUST_REFS = frozenset({
    "a_small_fixture_survives_backup_and_restore",
    "an_oracle_mismatch_exits_20_and_names_the_oracle",
    "backup_and_restore_report_names_and_counts_but_no_paths",
    "benchmark_output_describes_the_run_and_the_build",
    "seed_check_and_info_succeed_with_fixed_key_order",
})
# Never cite these as requirement evidence (assessment I4): they test the
# harness, not product code.
FORBIDDEN_RUST_REFS = frozenset({
    "child_operation",
    "locates_cli_when_cargo_embeds_an_unusable_host_path",
})
# Never cite as evidence (canon review I2): its claims are not reproducible.
FORBIDDEN_EVIDENCE_SUBSTRINGS = ("static-verification.md",)

# Commit cell: 7-40 lowercase hex, or "unrecorded", or EMPTY_CELL.
COMMIT = re.compile(r"^[0-9a-f]{7,40}$")
UNRECORDED_COMMIT = "unrecorded"

# Status rules (enforced per row):
#   PASS    Command, Result, Commit (hex only) and Environment non-empty;
#           at least one ref that is not planned:.
#   PARTIAL Result non-empty (what is proven and what is not).
#   FAIL    Result non-empty (what fails).
#   PLANNED Command, Result, Commit, Environment all EMPTY_CELL, except that
#           Result may carry UNLISTED_BRIEF_NOTE; not allowed on a row that
#           lists one of CLOSED_MILESTONES.
#   Any row with a non-empty Command needs a non-empty Commit (hex or unrecorded).

# Phase 0 evidence rows (MC-03): Status must not be PLANNED; Command and
# Result must be non-empty.
PHASE0_EVIDENCE_IDS = (
    "FR-BUILD-01",
    "FR-BUILD-02",
    "FR-BUILD-03",
    "FR-TEST-03",
    "FR-ARCH-03",
)

# --------------------------------------------------------------------------
# Canon coverage matrix (MC-02)
# --------------------------------------------------------------------------

COVERAGE_COLUMNS = (
    "Req (v0.18)",
    "LP FR",
    "Surface needed",
    "Canon view / component",
    "Status",
    "Canon evidence",
    "Mockup",
    "Gap / action",
    "Close in",
    "Owner decision",
)

COVERAGE_STATUSES = (
    "COVERED",
    "PARTIAL",
    "OUTDATED",
    "CONTRADICTS",
    "MISSING",
    "PROPOSED",  # specified only in a canon revision the owner has not approved
    "NO-UI",
    "DEFERRED/EXCLUDED",
)
# Statuses that are gaps: Gap / action non-empty and Close in one of MILESTONES.
GAP_STATUSES = frozenset({"PARTIAL", "OUTDATED", "CONTRADICTS", "MISSING", "PROPOSED"})
# NO-UI and DEFERRED/EXCLUDED: Gap / action states the reason; Close in may be
# EMPTY_CELL or POST_MVP_MILESTONE. COVERED: Canon evidence non-empty.

MOCKUP_STATES = ("present", "partial", "absent")  # never upgrades Status
OWNER_DECISIONS = ("yes", "no")

# Canon view / component cell: V01-V142 and C01-C92 IDs joined by
# CELL_LIST_SEPARATOR, or EMPTY_CELL (NO-UI, MISSING).
VIEW_ID = re.compile(r"^V\d{2,3}$")
COMPONENT_ID = re.compile(r"^C\d{2}$")

# Every LP FR ID appears in "LP FR" of at least one row (NFRs excluded).
# Every canon-review finding ID appears in "Gap / action" of at least one row.
CANON_FINDING_IDS = tuple(
    [f"CR-C{n}" for n in range(1, 8)] + [f"CR-I{n}" for n in range(1, 16)]
)
# Evidence-review findings, cited as EV-C1..EV-C3, EV-I1..EV-I5 where used.
EVIDENCE_FINDING_PREFIX = "EV-"

# Unmapped views table: one row per view ID cited by no coverage row.
UNMAPPED_VIEW_COLUMNS = ("View", "Title", "Reason")
# Views cited in Coverage and views listed as unmapped are disjoint, and
# together equal every ID in the view inventory.


# --------------------------------------------------------------------------
# Parsed row types (the checker produces these; no other code redefines them)
# --------------------------------------------------------------------------

@dataclass(frozen=True)
class RequirementRow:
    line: int
    id: str
    source: str
    scope: str
    milestones: tuple[str, ...]
    test_type: str
    test_refs: tuple[str, ...]
    status: str
    command: str
    result: str
    commit: str
    environment: str


@dataclass(frozen=True)
class CoverageRow:
    line: int
    requirement: str
    lp_frs: tuple[str, ...]
    surface: str
    canon_ids: tuple[str, ...]
    status: str
    canon_evidence: str
    mockup: str
    gap_action: str
    close_in: str
    owner_decision: str


@dataclass(frozen=True)
class UnmappedView:
    line: int
    view: str
    title: str
    reason: str


# Checker public API (implemented in tests/check_traceability.py):
#   expected_requirement_ids() -> dict[str, frozenset[str]]
#       keys "FR", "NFR", "ACCEPTANCE_T", "EXTRA_ACCEPTANCE"; raises
#       ValueError when a count differs from EXPECTED_COUNTS.
#   lp_brief_milestones() -> dict[str, frozenset[str]]   e.g. {"NFR-07": {"M1","M3","M4"}}
#   parse_table(text: str, heading: str, columns: tuple[str, ...])
#       -> list[tuple[int, tuple[str, ...]]]              (line number, cells)
#   check_requirement_matrix(text: str, cargo_tests: frozenset[str] | None) -> list[str]
#   check_canon_matrix(text: str) -> list[str]
#   main(argv: list[str] | None = None) -> int            0 = clean, 1 = errors
#       --only {requirements,canon}   check one matrix (default: both)
#       --test-list PATH              read `cargo test -- --list` output from PATH
#                                     instead of running cargo
# Every error string starts with "<file>:<line>: " or "<file>: ".
