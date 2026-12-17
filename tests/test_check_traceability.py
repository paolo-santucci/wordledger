"""Unit tests for tests/check_traceability.py (synthetic data only)."""

import contextlib
import io
from pathlib import Path
import sys
import unittest
from unittest import mock

sys.path.insert(0, str(Path(__file__).resolve().parent))

import check_traceability as checker
import traceability_contract as contract


EXPECTED = {
    "FR": frozenset({"FR-ARCH-03", "FR-DEMO-01"}),
    "NFR": frozenset({"NFR-04", "NFR-07"}),
    "ACCEPTANCE_T": frozenset({"SVC-T01", "FIN-T09B"}),
    "EXTRA_ACCEPTANCE": frozenset({"I18N-05"}),
}
BRIEFS = {
    "FR-ARCH-03": frozenset({"M1"}),
    "FR-DEMO-01": frozenset({"M2"}),
    "NFR-07": frozenset({"M1", "M3", "M4"}),
}
VIEWS = frozenset({"V01", "V02"})
CARGO_TESTS = frozenset({"a::b", "harness::child_operation"})
NONE = contract.EMPTY_CELL


def requirement(source, scope, milestone, **overrides):
    """A valid PLANNED row as a column -> cell mapping."""
    cells = dict.fromkeys(contract.REQUIREMENT_COLUMNS, NONE)
    cells.update({
        "Source": source, "Scope": scope, "Milestone": milestone,
        "Test type": "automated", "Test reference": "planned:prove it",
        "Status": "PLANNED",
    })
    cells.update(overrides)
    return cells


def requirement_rows():
    observed = {"Command": "cargo test", "Result": "1 passed", "Commit": "abcdef1"}
    return {
        "FR-ARCH-03": requirement(
            "LP", "MVP", "M1", Status="FAIL", Environment="linux", **observed),
        "FR-DEMO-01": requirement(
            "LP", "MVP", "M2", Status="PASS", Environment="linux",
            **{"Test reference": "rust:a::b"}, **observed),
        "NFR-04": requirement("LP", "MVP", "M3", Result="not in any LP brief"),
        "NFR-07": requirement("LP", "MVP", "M1; M3; M4"),
        "SVC-T01": requirement("v0.18", "post-MVP", "post-MVP"),
        "FIN-T09B": requirement("v0.18", "legacy-evidence", "n/a"),
        "I18N-05": requirement("v0.18", "MVP", "M7"),
    }


def table(heading, columns, rows):
    lines = [heading, "", _line(columns), _line(["---"] * len(columns))]
    lines += [_line(row) for row in rows]
    return "\n".join(lines) + "\n\n"


def _line(cells):
    return "| " + " | ".join(cells) + " |"


def requirement_matrix(rows, extra=(), columns=contract.REQUIREMENT_COLUMNS):
    listed = [(ident, cells) for ident, cells in rows.items()] + list(extra)
    body = [
        [{**cells, "ID": ident}[name] for name in contract.REQUIREMENT_COLUMNS]
        for ident, cells in listed
    ]
    return table(contract.REQUIREMENT_TABLE_HEADING, columns, body)


def coverage(**overrides):
    cells = {
        "Req (v0.18)": "1.1", "LP FR": "FR-ARCH-03; FR-DEMO-01",
        "Surface needed": "Job list", "Canon view / component": "V01; C01",
        "Status": "MISSING", "Canon evidence": NONE, "Mockup": "absent",
        "Gap / action": "; ".join(
            contract.CANON_FINDING_IDS + contract.CANON_GAP_QUESTION_IDS),
        "Close in": "M3", "Owner decision": "no",
    }
    cells.update(overrides)
    return [cells[name] for name in contract.COVERAGE_COLUMNS]


def canon_matrix(rows=None, unmapped=(("V02", "Clients", "not needed"),)):
    return table(
        contract.COVERAGE_TABLE_HEADING, contract.COVERAGE_COLUMNS,
        [coverage()] if rows is None else rows,
    ) + table(
        contract.UNMAPPED_VIEWS_HEADING, contract.UNMAPPED_VIEW_COLUMNS, unmapped,
    )


class SyntheticSources(unittest.TestCase):
    def setUp(self):
        for name, value in (
            ("expected_requirement_ids", EXPECTED),
            ("lp_brief_milestones", BRIEFS),
            ("canon_view_ids", VIEWS),
        ):
            patcher = mock.patch.object(checker, name, return_value=value)
            patcher.start()
            self.addCleanup(patcher.stop)
        # Synthetic rows do not depend on which milestones the repository has closed.
        self.close_milestones()

    def close_milestones(self, *milestones):
        patcher = mock.patch.object(contract, "CLOSED_MILESTONES", frozenset(milestones))
        patcher.start()
        self.addCleanup(patcher.stop)

    def requirement_errors(self, ident, **overrides):
        rows = requirement_rows()
        rows[ident].update(overrides)
        return checker.check_requirement_matrix(requirement_matrix(rows), CARGO_TESTS)

    def assert_reported(self, errors, *fragments):
        self.assertTrue(
            any(all(part in error for part in fragments) for error in errors),
            f"no error containing {fragments} in {errors}",
        )


class SourceLoaderTests(unittest.TestCase):
    def test_real_sources_yield_contract_counts(self):
        sizes = {key: len(ids) for key, ids in checker.expected_requirement_ids().items()}
        self.assertEqual(sizes, contract.EXPECTED_COUNTS)

    def test_count_mismatch_raises(self):
        read = checker.read_source
        first_fr = contract.LP_REQUIREMENT_ROW.search(read(contract.LP_SPEC)).group(0)

        def one_fr_fewer(path):
            return read(path).replace(first_fr, "|", 1)

        with mock.patch.object(checker, "read_source", one_fr_fewer):
            with self.assertRaises(ValueError):
                checker.expected_requirement_ids()


class ParseTableTests(unittest.TestCase):
    def test_parse_table_returns_line_numbers_and_cells(self):
        text = "intro\n## T\n\n| A | B |\n|---|---|\n| 1 | 2 |\n\n| stray |\n"
        self.assertEqual(
            checker.parse_table(text, "## T", ("A", "B")), [(6, ("1", "2"))])

    def test_table_under_a_later_section_is_not_borrowed(self):
        text = "## T\n\n## Other\n| A |\n|---|\n| 1 |\n"
        with self.assertRaises(ValueError):
            checker.parse_table(text, "## T", ("A",))


class RequirementIdTests(SyntheticSources):
    def test_missing_id_reported(self):
        rows = requirement_rows()
        del rows["I18N-05"]
        errors = checker.check_requirement_matrix(requirement_matrix(rows), CARGO_TESTS)
        self.assert_reported(errors, "missing", "I18N-05")

    def test_extra_id_reported(self):
        extra = [("FR-EXTRA-09", requirement("LP", "MVP", "M1"))]
        text = requirement_matrix(requirement_rows(), extra)
        errors = checker.check_requirement_matrix(text, CARGO_TESTS)
        self.assert_reported(errors, "unexpected", "FR-EXTRA-09")

    def test_duplicate_id_reported(self):
        extra = [("NFR-07", requirement_rows()["NFR-07"])]
        text = requirement_matrix(requirement_rows(), extra)
        errors = checker.check_requirement_matrix(text, CARGO_TESTS)
        self.assert_reported(errors, "duplicate", "NFR-07")

    def test_range_id_rejected(self):
        extra = [("FIN-FX-T01-20", requirement("v0.18", "MVP", "M4"))]
        text = requirement_matrix(requirement_rows(), extra)
        errors = checker.check_requirement_matrix(text, CARGO_TESTS)
        self.assert_reported(errors, "unexpected", "FIN-FX-T01-20")


class RequirementRuleTests(SyntheticSources):
    def test_header_mismatch_reported(self):
        columns = ("Identifier",) + contract.REQUIREMENT_COLUMNS[1:]
        text = requirement_matrix(requirement_rows(), columns=columns)
        errors = checker.check_requirement_matrix(text, CARGO_TESTS)
        self.assert_reported(errors, "requirement-test-matrix.md:3: ", "header")

    def test_short_row_rejected(self):
        text = requirement_matrix(requirement_rows()).rstrip() + "\n| NFR-07 | LP |\n"
        errors = checker.check_requirement_matrix(text, CARGO_TESTS)
        self.assert_reported(errors, "cells")

    def test_blank_cell_rejected(self):
        self.assert_reported(self.requirement_errors("NFR-07", Command=""), "blank", "Command")

    def test_wrong_source_rejected(self):
        self.assert_reported(self.requirement_errors("I18N-05", Source="LP"), "Source")

    def test_unknown_status_rejected(self):
        self.assert_reported(self.requirement_errors("NFR-07", Status="DONE"), "Status")

    def test_pass_without_hex_commit_rejected(self):
        for commit in ("unrecorded", NONE):
            with self.subTest(commit=commit):
                errors = self.requirement_errors("FR-DEMO-01", Commit=commit)
                self.assert_reported(errors, "PASS", "Commit")

    def test_pass_with_only_planned_ref_rejected(self):
        errors = self.requirement_errors("FR-DEMO-01", **{"Test reference": "planned:x"})
        self.assert_reported(errors, "PASS", "planned:")

    def test_partial_without_result_rejected(self):
        errors = self.requirement_errors("NFR-07", Status="PARTIAL")
        self.assert_reported(errors, "PARTIAL", "Result")

    def test_planned_with_command_rejected(self):
        errors = self.requirement_errors("NFR-07", Command="cargo test", Commit="unrecorded")
        self.assert_reported(errors, "PLANNED", "Command")

    def test_command_without_commit_rejected(self):
        errors = self.requirement_errors(
            "NFR-07", Status="PARTIAL", Command="cargo test", Result="some")
        self.assert_reported(errors, "Command needs a Commit")

    def test_malformed_commit_rejected(self):
        errors = self.requirement_errors("FR-ARCH-03", Commit="HEAD")
        self.assert_reported(errors, "Commit", "HEAD")

    def test_static_verification_cited_rejected(self):
        errors = self.requirement_errors("FR-ARCH-03", Result="see static-verification.md")
        self.assert_reported(errors, "static-verification.md")


class TestReferenceTests(SyntheticSources):
    def reference_errors(self, reference):
        # An M2 row: M4 rows additionally restrict rust test names.
        return self.requirement_errors("FR-DEMO-01", **{"Test reference": reference})

    def test_unknown_rust_ref_rejected(self):
        self.assert_reported(self.reference_errors("rust:no_such_test"), "rust:no_such_test")

    def test_platform_gated_ref_is_accepted_only_where_it_is_not_built(self):
        unix_only = f"rust:{sorted(contract.UNIX_ONLY_RUST_REFS)[0]}"
        linux_only = f"rust:{sorted(contract.LINUX_ONLY_RUST_REFS)[0]}"
        for platform, unix_accepted, linux_accepted in (
            ("linux", False, False), ("darwin", False, True), ("win32", True, True),
        ):
            for reference, accepted in ((unix_only, unix_accepted), (linux_only, linux_accepted)):
                with self.subTest(platform=platform, reference=reference), \
                        mock.patch.object(sys, "platform", platform):
                    self.assertEqual(self.reference_errors(reference) == [], accepted)

    def test_forbidden_harness_ref_rejected(self):
        errors = self.reference_errors("rust:harness::child_operation")
        self.assert_reported(errors, "forbidden", "child_operation")

    def test_unprefixed_ref_rejected(self):
        self.assert_reported(self.reference_errors("a::b"), "prefix")

    def test_missing_script_rejected(self):
        self.assert_reported(self.reference_errors("script:tests/nope.py"), "tests/nope.py")

    def test_script_outside_repository_rejected(self):
        self.assert_reported(self.reference_errors("script:../x.py"), "../x.py")

    def test_existing_script_and_ci_job_accepted(self):
        errors = self.reference_errors(
            "script:tests/check_architecture.py; ci:.github/workflows/ci.yml#native")
        self.assertEqual(errors, [])

    def test_unknown_ci_job_rejected(self):
        errors = self.reference_errors("ci:.github/workflows/ci.yml#no-such-job")
        self.assert_reported(errors, "no-such-job")


class ScopeAndMilestoneTests(SyntheticSources):
    def test_brief_milestone_mismatch_rejected(self):
        errors = self.requirement_errors("NFR-07", Milestone="M1")
        self.assert_reported(errors, "NFR-07", "M1; M3; M4")

    def test_unlisted_id_without_note_rejected(self):
        errors = self.requirement_errors("NFR-04", Result=NONE)
        self.assert_reported(errors, "not in any LP brief")

    def test_post_mvp_scope_enforced(self):
        errors = self.requirement_errors("SVC-T01", Scope="MVP", Milestone="M4")
        self.assert_reported(errors, "SVC-T01", "Scope")

    def test_legacy_milestone_enforced(self):
        errors = self.requirement_errors("FIN-T09B", Milestone="M4")
        self.assert_reported(errors, "FIN-T09B", "Milestone")

    def test_phase0_row_planned_rejected(self):
        errors = self.requirement_errors(
            "FR-ARCH-03", Status="PLANNED", Command=NONE, Result=NONE,
            Commit=NONE, Environment=NONE)
        self.assert_reported(errors, "FR-ARCH-03", "Phase 0")


class ClosedMilestoneTests(SyntheticSources):
    def test_planned_row_of_a_closed_milestone_rejected(self):
        self.close_milestones("M3")
        errors = self.requirement_errors("NFR-04")
        self.assert_reported(errors, "NFR-04", "PLANNED", "closed milestone M3")

    def test_planned_row_with_one_closed_milestone_rejected(self):
        self.close_milestones("M1")
        errors = self.requirement_errors("NFR-07")
        self.assert_reported(errors, "NFR-07", "closed milestone M1")

    def test_planned_row_of_an_open_milestone_passes(self):
        self.close_milestones("M2")
        self.assertEqual(self.requirement_errors("NFR-04"), [])

    def test_evidenced_row_of_a_closed_milestone_passes(self):
        self.close_milestones("M2")
        self.assertEqual(self.requirement_errors("FR-DEMO-01"), [])


class NamedReferenceTests(unittest.TestCase):
    def errors_for(self, ident, name, milestone="M4"):
        """Check a one-row matrix whose only reference is an existing test `name`."""
        kind = ident.split("-")[0]
        group = kind if kind in ("FR", "NFR") else "ACCEPTANCE_T"
        expected = {**dict.fromkeys(EXPECTED, frozenset()), group: frozenset({ident})}
        source = "LP" if group in ("FR", "NFR") else "v0.18"
        row = requirement(
            source, "MVP", milestone, Status="PARTIAL", Result="not in any LP brief",
            **{"Test reference": f"rust:{name}"})
        with mock.patch.object(checker, "expected_requirement_ids", return_value=expected), \
                mock.patch.object(checker, "lp_brief_milestones", return_value={}):
            return checker.check_requirement_matrix(
                requirement_matrix({ident: row}), frozenset({name}))

    def test_m4_reference_without_the_id_rejected(self):
        errors = self.errors_for("FR-FIN-01", "foo")
        self.assertEqual(len(errors), 1, errors)
        self.assertIn("rust:foo needs FR-FIN-01 in the test name", errors[0])

    def test_m4_reference_carrying_the_id_passes(self):
        for ident, name in (
            ("FR-FIN-01", "fr_fin_01_foo"),
            ("FR-FIN-01", "business::finance::tests::fr_fin_01_foo"),
            ("FIN-FX-T07", "fr_fin_09_fin_fx_t07_residuals_sum"),
            ("FIN-T04B", "fr_fin_06_fin_t04b"),
            ("NFR-01", "nfr01_m4_reports_stay_bounded"),
        ):
            with self.subTest(ident=ident, name=name):
                self.assertEqual(self.errors_for(ident, name), [])

    def test_a_longer_or_partial_id_does_not_count(self):
        for ident, name in (
            ("FR-FIN-01", "fr_fin_010_foo"),
            ("FIN-T04", "fr_fin_06_fin_t04b"),
            ("FIN-T01", "fr_fin_06_fin_fx_t01"),
            ("FR-FIN-01", "fr_fin_01::foo"),
        ):
            with self.subTest(ident=ident, name=name):
                errors = self.errors_for(ident, name)
                self.assertTrue(any("in the test name" in e for e in errors), errors)

    def test_rows_outside_named_milestones_are_not_restricted(self):
        self.assertEqual(self.errors_for("FR-FIN-01", "foo", milestone="M6"), [])

    def test_m5_reference_without_the_id_rejected(self):
        for ident in ("FR-FILE-03", "TPL-T05", "FR-I18N-04"):
            with self.subTest(ident=ident):
                errors = self.errors_for(ident, "foo", milestone="M5")
                self.assertEqual(len(errors), 1, errors)
                self.assertIn(f"rust:foo needs {ident} in the test name", errors[0])

    def test_m5_reference_carrying_the_id_passes(self):
        for ident, name in (
            ("FR-FILE-03", "fr_file_03_a_traversing_path_is_refused"),
            ("FR-TPL-12", "backend::fr_tpl_12_the_original_is_kept"),
            ("FR-I18N-04", "fr_i18n_04_amounts_are_identical"),
            ("NFR-08", "nfr08_rendering_is_deterministic"),
            ("TPL-T05", "tpl_t05_publish_keeps_the_old_version"),
        ):
            with self.subTest(ident=ident, name=name):
                self.assertEqual(self.errors_for(ident, name, milestone="M5"), [])

    def test_a_row_sharing_an_m5_milestone_is_restricted_too(self):
        errors = self.errors_for("NFR-08", "foo", milestone="M2; M5")
        self.assertTrue(any("in the test name" in e for e in errors), errors)

    def test_acceptance_row_may_cite_a_test_named_for_its_parent_requirement(self):
        self.assertEqual(
            self.errors_for("TPL-T09", "fr_tpl_12_the_archived_pdf_is_unchanged", "M5"), [])

    def test_acceptance_row_rejects_a_test_named_for_an_unrelated_requirement(self):
        errors = self.errors_for("TPL-T09", "fr_file_03_a_traversing_path_is_refused", "M5")
        self.assertTrue(any("in the test name" in e for e in errors), errors)

    def test_nfr_row_may_cite_a_test_named_for_the_m5_nfr_that_refines_it(self):
        self.assertEqual(
            self.errors_for("NFR-01", "nfr_m5_02_a_ten_page_invoice_renders_in_time", "M5"), [])

    def test_proof_names_are_known_ids(self):
        for ident, others in contract.PROOF_NAME_IDS.items():
            with self.subTest(ident=ident):
                self.assertTrue(
                    contract.ACCEPTANCE_ID.match(ident) or contract.LP_ID.match(ident), ident)
                self.assertTrue(others, "an empty list proves nothing")
                self.assertTrue(all(
                    contract.LP_ID.match(other) or contract.M5_NFR_ID.match(other)
                    for other in others), others)

    def test_every_m5_acceptance_row_has_proof_names(self):
        for ident in (*(f"TPL-T{n:02d}" for n in range(1, 17)),
                      *(f"FILE-T0{n}" for n in range(1, 4)), "BAK-T04", "BAK-T05"):
            with self.subTest(ident=ident):
                self.assertIn(ident, contract.PROOF_NAME_IDS)

    def test_reference_cited_before_m5_is_kept_for_its_own_row_only(self):
        name = "two_builds_of_the_same_tree_are_byte_identical"
        self.assertEqual(self.errors_for("NFR-08", name, milestone="M2; M5"), [])
        errors = self.errors_for("NFR-11", name, milestone="M5")
        self.assertTrue(any("in the test name" in e for e in errors), errors)

    def test_reference_cited_before_m4_is_kept_for_its_own_row_only(self):
        name = "concurrent_allocations_yield_distinct_codes"
        self.assertEqual(self.errors_for("FR-DOM-04", name, milestone="M2; M4"), [])
        errors = self.errors_for("FR-FIN-03", name)
        self.assertTrue(any("in the test name" in e for e in errors), errors)


class CanonTests(SyntheticSources):
    def test_canon_missing_fr_reported(self):
        text = canon_matrix([coverage(**{"LP FR": "FR-ARCH-03"})])
        self.assert_reported(checker.check_canon_matrix(text), "FR-DEMO-01")

    def test_canon_gap_without_close_in_rejected(self):
        text = canon_matrix([coverage(**{"Close in": NONE})])
        self.assert_reported(checker.check_canon_matrix(text), "Close in")

    def test_canon_proposed_is_an_open_gap(self):
        text = canon_matrix([coverage(Status="PROPOSED", **{"Close in": NONE})])
        self.assert_reported(checker.check_canon_matrix(text), "PROPOSED", "Close in")

    def test_canon_no_ui_with_milestone_rejected(self):
        text = canon_matrix([coverage(Status="NO-UI")])
        self.assert_reported(checker.check_canon_matrix(text), "NO-UI", "Close in")

    def test_canon_covered_without_evidence_rejected(self):
        text = canon_matrix([coverage(Status="COVERED")])
        self.assert_reported(checker.check_canon_matrix(text), "Canon evidence")

    def test_canon_static_verification_as_evidence_rejected(self):
        text = canon_matrix([coverage(**{"Canon evidence": "static-verification.md"})])
        self.assert_reported(checker.check_canon_matrix(text), "static-verification.md")

    def test_canon_finding_not_cited_reported(self):
        cited = [ident for ident in contract.CANON_FINDING_IDS if ident != "CR-I1"]
        cited += contract.CANON_GAP_QUESTION_IDS
        text = canon_matrix([coverage(**{"Gap / action": "; ".join(cited)})])
        errors = checker.check_canon_matrix(text)
        self.assertEqual(
            errors, ["docs/traceability/canon-coverage-matrix.md: finding CR-I1 not cited"])

    def test_view_both_cited_and_unmapped_rejected(self):
        unmapped = [("V01", "Jobs", "x"), ("V02", "Clients", "x")]
        errors = checker.check_canon_matrix(canon_matrix(unmapped=unmapped))
        self.assert_reported(errors, "V01", "both")

    def test_view_neither_cited_nor_unmapped_rejected(self):
        errors = checker.check_canon_matrix(canon_matrix(unmapped=[]))
        self.assert_reported(errors, "V02", "neither")

    def test_unknown_view_rejected(self):
        text = canon_matrix([coverage(**{"Canon view / component": "V01; V77"})])
        self.assert_reported(checker.check_canon_matrix(text), "V77")


class OpenQuestionGapTests(SyntheticSources):
    """OQ-16 and OQ-28 are canon gaps the matrix must keep visible."""

    def test_default_gap_text_cites_every_open_question(self):
        self.assertEqual(contract.CANON_GAP_QUESTION_IDS, ("OQ-16", "OQ-28"))

    def test_open_question_not_cited_reported(self):
        for missing in contract.CANON_GAP_QUESTION_IDS:
            with self.subTest(missing=missing):
                cited = [i for i in contract.CANON_GAP_QUESTION_IDS if i != missing]
                gaps = "; ".join(list(contract.CANON_FINDING_IDS) + cited)
                errors = checker.check_canon_matrix(canon_matrix([coverage(**{"Gap / action": gaps})]))
                self.assertEqual(errors, [
                    f"docs/traceability/canon-coverage-matrix.md: finding {missing} not cited"])

    def test_a_longer_number_does_not_cite_the_question(self):
        gaps = "; ".join(list(contract.CANON_FINDING_IDS) + ["OQ-160", "OQ-28"])
        errors = checker.check_canon_matrix(canon_matrix([coverage(**{"Gap / action": gaps})]))
        self.assert_reported(errors, "OQ-16")


class ValidMatrixTests(SyntheticSources):
    def test_valid_minimal_requirement_matrix_passes(self):
        text = requirement_matrix(requirement_rows())
        self.assertEqual(checker.check_requirement_matrix(text, CARGO_TESTS), [])

    def test_valid_minimal_canon_matrix_passes(self):
        self.assertEqual(checker.check_canon_matrix(canon_matrix()), [])


class ClosedM5Tests(SyntheticSources):
    """The repository's own closed milestones, not a patched set."""

    def setUp(self):
        super().setUp()
        patcher = mock.patch.object(contract, "CLOSED_MILESTONES", frozenset(
            {"M1", "M2", "M3", "M4", "M5"}))
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_planned_m5_row_rejected(self):
        errors = self.requirement_errors("FR-DEMO-01", Milestone="M5", Status="PLANNED",
                                         Command=NONE, Result=NONE, Commit=NONE,
                                         Environment=NONE, **{"Test reference": "planned:x"})
        self.assert_reported(errors, "FR-DEMO-01", "PLANNED", "closed milestone M5")


class IndependentEvidenceTests(SyntheticSources):
    """MC-01: a validator that was not run is never a PASS."""

    def setUp(self):
        super().setUp()
        patcher = mock.patch.object(
            contract, "INDEPENDENT_EVIDENCE", {"FR-DEMO-01": "WL_VERAPDF="})
        patcher.start()
        self.addCleanup(patcher.stop)

    def test_pass_without_the_independent_tool_in_the_command_rejected(self):
        errors = self.requirement_errors("FR-DEMO-01", Command="cargo test")
        self.assert_reported(errors, "FR-DEMO-01", "PASS", "WL_VERAPDF=")

    def test_pass_naming_the_independent_tool_in_the_command_passes(self):
        errors = self.requirement_errors(
            "FR-DEMO-01", Command="WL_VERAPDF=/opt/verapdf cargo test -- --ignored")
        self.assertEqual(errors, [])

    def test_partial_must_say_the_evidence_is_missing(self):
        errors = self.requirement_errors("FR-DEMO-01", Status="PARTIAL", Result="1 passed")
        self.assert_reported(errors, "FR-DEMO-01", "not evidenced")

    def test_partial_saying_not_evidenced_passes(self):
        errors = self.requirement_errors(
            "FR-DEMO-01", Status="PARTIAL", Result="Independent validation not evidenced")
        self.assertEqual(errors, [])


class EvidenceRuleTests(SyntheticSources):
    """FR-TEST-03 / FR-105 / NFR-M6-13: evidence words in the matrix are fail-closed."""

    GATE = "FR-DEMO-01"
    CI_RUN = "CI run 48725709156"

    def setUp(self):
        super().setUp()
        patcher = mock.patch.dict(
            contract.GATE_ROW_JOBS, {self.GATE: ("windows-installer", "packaged-gates")})
        patcher.start()
        self.addCleanup(patcher.stop)

    def gate_errors(self, **overrides):
        return self.requirement_errors(self.GATE, **overrides)

    def test_fr_test_03_pass_with_an_empty_commit_fails(self):
        errors = self.requirement_errors("FR-DEMO-01", Commit=NONE)
        self.assert_reported(errors, "PASS needs a hex Commit")

    def test_fr_test_03_pass_without_a_command_fails(self):
        self.assert_reported(
            self.requirement_errors("FR-DEMO-01", Command=NONE), "PASS needs Command")

    def test_fr_test_03_pass_without_an_environment_fails(self):
        self.assert_reported(
            self.requirement_errors("FR-DEMO-01", Environment=NONE), "PASS needs Environment")

    def test_fr_test_03_gate_pass_without_a_ci_run_id_fails(self):
        self.assert_reported(self.gate_errors(), "CI run id")

    def test_fr_test_03_gate_pass_with_a_ci_run_id_passes(self):
        self.assertEqual(self.gate_errors(Result=f"1 passed, {self.CI_RUN}"), [])

    def test_fr_test_03_gate_pass_with_a_run_url_in_the_command_passes(self):
        command = "gh api repos/o/r/actions/runs/48725709156"
        self.assertEqual(self.gate_errors(Command=command), [])

    def test_fr_test_03_a_short_number_is_not_a_ci_run_id(self):
        self.assert_reported(self.gate_errors(Result="CI run 12"), "CI run id")

    def test_fr_test_03_partial_gate_without_a_job_name_fails(self):
        errors = self.gate_errors(Status="PARTIAL", Result="Installer not run here")
        self.assert_reported(errors, "must name its CI job")

    def test_fr_test_03_partial_gate_naming_the_job_passes(self):
        result = "Installer not run here (CI job windows-installer)"
        self.assertEqual(self.gate_errors(Status="PARTIAL", Result=result), [])

    def test_fr_test_03_partial_gate_naming_a_job_of_another_gate_fails(self):
        result = "Installer not run here (CI job flatpak)"
        self.assert_reported(
            self.gate_errors(Status="PARTIAL", Result=result), "must name its CI job")

    def test_fr_test_03_a_job_name_inside_a_longer_name_does_not_count(self):
        result = "not run (CI job windows-installer-extra)"
        self.assert_reported(
            self.gate_errors(Status="PARTIAL", Result=result), "must name its CI job")

    def test_fr_test_03_other_rows_need_no_ci_run_id(self):
        errors = self.requirement_errors(
            "FR-ARCH-03", Status="PASS", **{"Test reference": "rust:a::b"})
        self.assertEqual([e for e in errors if "FR-ARCH-03" in e], [])

    def test_fr_test_03_planned_gate_row_needs_no_job(self):
        rows = requirement_rows()
        rows[self.GATE] = requirement("LP", "MVP", "M2")
        self.assertEqual(
            checker.check_requirement_matrix(requirement_matrix(rows), CARGO_TESTS), [])


class M6StemTests(SyntheticSources):
    PROPOSAL_TESTS = "crates/backend-local/tests/m6_proposals.rs"

    def with_reference(self, ident, name):
        rows = requirement_rows()
        rows[ident] = requirement(
            "LP", "MVP", "M6", Result="not in any LP brief" if ident == "NFR-04" else NONE,
            **{"Test reference": f"rust:{name}"})
        ids = {**EXPECTED, "FR": EXPECTED["FR"] | {"FR-PROP-01"}}
        rows.setdefault("FR-PROP-01", requirement("LP", "MVP", "M6"))
        briefs = {**BRIEFS, "FR-PROP-01": frozenset({"M6"}), "NFR-04": frozenset()}
        with mock.patch.object(checker, "expected_requirement_ids", return_value=ids), \
                mock.patch.object(checker, "lp_brief_milestones", return_value=briefs):
            return checker.check_requirement_matrix(
                requirement_matrix(rows), CARGO_TESTS | {name})

    def test_fr_test_03_a_stem_resolves_to_its_parent_row(self):
        self.assertEqual(checker.stem_row("fr_prop_01_lifecycle"), "FR-PROP-01")

    def test_fr_test_03_the_row_of_a_nested_test_name_comes_from_its_last_segment(self):
        self.assertEqual(checker.stem_row("a::fr_other_04_exports"), "FR-OTHER-04")

    def test_fr_test_03_a_name_without_a_stem_has_no_row(self):
        self.assertIsNone(checker.stem_row("fr_prop_011_lifecycle"))

    def test_fr_test_03_the_lifecycle_test_exists_in_the_proposals_suite(self):
        source = (contract.ROOT / self.PROPOSAL_TESTS).read_text(encoding="utf-8")
        self.assertIn("fn fr_prop_01_lifecycle()", source)

    def test_fr_test_03_a_row_citing_the_lifecycle_test_resolves_to_it(self):
        self.assertEqual(self.with_reference("FR-PROP-01", "fr_prop_01_lifecycle"), [])

    def test_fr_test_03_a_stem_test_cited_under_another_row_fails(self):
        errors = self.with_reference("NFR-04", "fr_prop_01_lifecycle")
        self.assert_reported(errors, "NFR-04", "belongs to row FR-PROP-01")


class StemTableTests(unittest.TestCase):
    def test_fr_test_03_every_stem_of_the_spec_table_is_in_the_contract(self):
        self.assertEqual(checker.spec_stems(), frozenset(contract.M6_TEST_STEMS))

    def test_fr_test_03_every_contract_stem_names_a_known_row(self):
        self.assertEqual(checker.stem_errors(), [])

    def test_fr_test_03_a_stem_naming_no_row_is_reported(self):
        stems = contract.M6_TEST_STEMS + ("fr_nope_99",)
        with mock.patch.object(contract, "M6_TEST_STEMS", stems):
            errors = checker.stem_errors()
        self.assertTrue(any("fr_nope_99" in e for e in errors), errors)


class ExemptionTests(unittest.TestCase):
    def test_fr_test_03_every_platform_exemption_names_its_reason(self):
        self.assertEqual(checker.exemption_errors(), [])

    def test_fr_test_03_an_exemption_missing_its_reason_fails(self):
        table = {**contract.UNIX_ONLY_RUST_REFS, "some_test": ""}
        with mock.patch.object(contract, "UNIX_ONLY_RUST_REFS", table):
            errors = checker.exemption_errors()
        self.assertTrue(any("some_test" in e and "reason" in e for e in errors), errors)

    def test_fr_test_03_a_windows_only_exemption_missing_its_reason_fails(self):
        with mock.patch.object(contract, "WINDOWS_ONLY_RUST_REFS", {"installer_test": " "}):
            errors = checker.exemption_errors()
        self.assertTrue(any("installer_test" in e for e in errors), errors)

    def test_fr_test_03_a_test_cannot_be_exempt_on_two_platforms(self):
        table = {"shared": "reason"}
        with mock.patch.object(contract, "UNIX_ONLY_RUST_REFS", table), \
                mock.patch.object(contract, "WINDOWS_ONLY_RUST_REFS", table):
            errors = checker.exemption_errors()
        self.assertTrue(any("shared" in e and "more than one" in e for e in errors), errors)

    def test_fr_test_03_windows_only_tests_are_not_required_on_the_linux_list(self):
        with mock.patch.object(contract, "WINDOWS_ONLY_RUST_REFS", {"w_only": "installer"}), \
                mock.patch.object(checker.sys, "platform", "linux"):
            self.assertEqual(checker._rust_errors("w_only", CARGO_TESTS), [])

    def test_fr_test_03_windows_only_tests_are_required_on_windows(self):
        with mock.patch.object(contract, "WINDOWS_ONLY_RUST_REFS", {"w_only": "installer"}), \
                mock.patch.object(checker.sys, "platform", "win32"):
            self.assertEqual(len(checker._rust_errors("w_only", CARGO_TESTS)), 1)


class GateContractTests(unittest.TestCase):
    def test_fr_test_03_every_gate_row_is_a_known_requirement(self):
        known = frozenset().union(*checker.expected_requirement_ids().values())
        self.assertEqual(set(contract.GATE_ROW_JOBS) - known, set())

    def test_fr_test_03_every_gate_job_exists_in_the_workflow(self):
        self.assertEqual(checker.gate_job_errors(), [])

    def test_fr_test_03_a_gate_job_missing_from_the_workflow_is_reported(self):
        with mock.patch.dict(contract.GATE_ROW_JOBS, {"FR-BUILD-03": ("no-such-job",)}):
            self.assertTrue(any("no-such-job" in e for e in checker.gate_job_errors()))


class RepositoryTests(unittest.TestCase):
    def test_delivered_milestones_are_closed(self):
        self.assertEqual(
            contract.CLOSED_MILESTONES, frozenset({"M1", "M2", "M3", "M4", "M5"}))

    def test_the_repository_guards_independent_validation(self):
        self.assertTrue({"FR-TPL-11", "TPL-T08"} <= set(contract.INDEPENDENT_EVIDENCE))

    def test_named_reference_milestones_are_m4_and_m5(self):
        self.assertEqual(contract.NAMED_REF_MILESTONES, frozenset({"M4", "M5"}))

    def test_current_matrices_pass(self):
        # The cargo test list is left to the command-line run of the checker.
        errors = checker.check_requirement_matrix(
            checker.read_source(contract.REQUIREMENT_MATRIX), None)
        errors += checker.check_canon_matrix(checker.read_source(contract.CANON_MATRIX))
        self.assertEqual(errors, [])


class MainTests(unittest.TestCase):
    def run_main(self, argv, attribute, path):
        stderr = io.StringIO()
        with mock.patch.object(contract, attribute, contract.ROOT / path):
            with contextlib.redirect_stderr(stderr):
                code = checker.main(argv)
        return code, stderr.getvalue()

    def test_main_missing_matrix_file_exits_1(self):
        code, _ = self.run_main(
            ["--only", "requirements"], "REQUIREMENT_MATRIX", "docs/absent.md")
        self.assertEqual(code, 1)

    def test_main_missing_matrix_file_is_named(self):
        _, output = self.run_main(["--only", "canon"], "CANON_MATRIX", "docs/absent.md")
        self.assertEqual(output, "docs/absent.md: missing\n")

    def test_main_unreadable_test_list_is_reported(self):
        argv = ["--only", "requirements", "--test-list", str(contract.ROOT / "docs/no-list")]
        _, output = self.run_main(argv, "REQUIREMENT_MATRIX", "tests/check_architecture.py")
        self.assertIn("cargo test list", output)

    def test_listing_keeps_only_test_lines(self):
        output = "a::b: test\nc: benchmark\n\n1 test, 0 benchmarks\n"
        self.assertEqual(checker.parse_test_list(output), frozenset({"a::b"}))


class CanonViewInventoryTest(unittest.TestCase):
    def read_views(self, bible):
        with mock.patch.object(checker, "read_source", return_value=bible), \
                mock.patch.object(contract, "EXPECTED_VIEW_COUNT", 2):
            return checker.canon_view_ids()

    def test_ids_come_from_the_block_under_the_inventory_heading(self):
        bible = (
            "```json\n[{\"id\": \"V99\"}]\n```\n"
            f"{contract.CANON_VIEWS_HEADING}\n\nDigest note.\n\n"
            "```json\n[{\"id\": \"V01\"}, {\"id\": \"V139\"}]\n```\n"
        )
        self.assertEqual(self.read_views(bible), {"V01", "V139"})

    def test_missing_inventory_block_is_an_error(self):
        with self.assertRaises(ValueError):
            self.read_views("# Bible without an inventory\n")


if __name__ == "__main__":
    unittest.main()
