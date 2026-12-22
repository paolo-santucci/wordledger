"""Plan B regression (FR-29, FR-31, NFR-09, NFR-12, NFR-14): what no single task
owns, checked against the snapshots of commit 22e3d4e in
tests/fixtures/plan-b-baseline/.

* the help of the CLI and the tool schema of the MCP server are byte-identical;
* the catalogs keep the identity of every context and the term gate passes on
  the real catalogs; one reintroduced "Commessa" fails it;
* the architecture check reports no violation, and the GUI sources hold no SQL
  and no floating point amount;
* the issued job confirmation of 22e3d4e is reprinted byte for byte and the
  theme registry of the backend keeps its contract (cargo).

Slow checks (they build the workspace) are the CLI/MCP capture and the two cargo
runs. CARGO_TARGET_DIR is honoured by all of them.
"""

import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
sys.dont_write_bytecode = True

import check_catalogs as catalogs  # noqa: E402

BASELINE = HERE / "fixtures" / "plan-b-baseline"
SNAPSHOTS = ("cli-help.txt", "mcp-schema.json")
GUI_SOURCES = ROOT / "apps" / "gui" / "src"

SQL = re.compile(
    r"\b(?:SELECT\b.+\bFROM|INSERT\s+INTO|DELETE\s+FROM|UPDATE\s+\w+\s+SET|CREATE\s+TABLE)\b",
    re.IGNORECASE,
)
FLOAT = re.compile(r"\b(?:f32|f64)\b")
MONEY = re.compile(r"\b(?:amount|total|price|balance|money|vat)\w*", re.IGNORECASE)


def identical(first, second):
    """Whether two files hold the same bytes."""
    return Path(first).read_bytes() == Path(second).read_bytes()


def cargo(*arguments):
    return subprocess.run(
        ["cargo", *arguments],
        cwd=ROOT, capture_output=True, text=True, check=False,
    )


def production_files():
    """The Rust files of the GUI that are not test code."""
    for path in sorted(GUI_SOURCES.rglob("*.rs")):
        relative = path.relative_to(GUI_SOURCES)
        parts = relative.parts
        name = parts[-1]
        in_tests = any(p == "tests" or p.endswith("_tests") for p in parts[:-1])
        is_test = (
            name.endswith("tests.rs") or name.startswith("acceptance")
            or name in {"perf_m6.rs", "a11y_dump_m6.rs"} or in_tests
            or parts[0] in {"layout_tests", "sweep"}
        )
        if not is_test:
            yield path


def production_lines(path):
    """The lines of a file before its inline test module, comments removed."""
    lines = []
    for line in path.read_text(encoding="utf-8").splitlines():
        if line.strip() == "#[cfg(test)]":
            break
        lines.append(line.split("//")[0])
    return lines


class CliAndMcp(unittest.TestCase):
    def test_comparison_notices_one_changed_byte(self):
        with tempfile.TemporaryDirectory() as scratch:
            first, second = Path(scratch, "a"), Path(scratch, "b")
            first.write_bytes(b"usage: wordlegger-cli\n")
            second.write_bytes(b"usage: wordlegger-cli\n")
            self.assertTrue(identical(first, second))
            second.write_bytes(b"usage: wordlegger-cli \n")
            self.assertFalse(identical(first, second))

    def test_cli_help_and_mcp_schema_are_byte_identical_to_22e3d4e(self):
        target = os.environ.get("CARGO_TARGET_DIR") or str(ROOT / "target")
        with tempfile.TemporaryDirectory(prefix="wl-plan-b-") as scratch:
            run = subprocess.run(
                [sys.executable, "-B", str(BASELINE / "capture.py"),
                 "--source", str(ROOT), "--out", scratch, "--target-dir", target],
                cwd=ROOT, capture_output=True, text=True, check=False,
            )
            self.assertEqual(run.returncode, 0, run.stderr[-2000:])
            for name in SNAPSHOTS:
                with self.subTest(snapshot=name):
                    self.assertTrue(
                        identical(BASELINE / name, Path(scratch) / name),
                        "%s differs from the snapshot of 22e3d4e" % name,
                    )


class Catalogs(unittest.TestCase):
    IDENTITY = BASELINE / "catalog-identity.json"

    def test_identity_rule_and_term_gate_pass_on_the_real_catalogs(self):
        result = catalogs.check(ROOT, self.IDENTITY)
        self.assertEqual([str(f) for f in result.findings], [])

    def test_one_reintroduced_commessa_fails_the_term_gate(self):
        with tempfile.TemporaryDirectory(prefix="wl-plan-b-") as scratch:
            tree = Path(scratch)
            shutil.copytree(ROOT / "locales", tree / "locales")
            shutil.copytree(
                GUI_SOURCES, tree / "apps" / "gui" / "src",
                ignore=shutil.ignore_patterns("*.png", "*.ttf", "*.otf"),
            )
            self.assertEqual(catalogs.check(tree, self.IDENTITY).findings, [])
            fragment = tree / "locales/it/LC_MESSAGES/fragments/jobs.po"
            lines = fragment.read_text(encoding="utf-8").splitlines()
            at = next(
                n for n, line in enumerate(lines)
                if line.startswith('msgstr "') and line != 'msgstr ""' and "{" not in line
            )
            lines[at] = 'msgstr "Nuova Commessa"'
            fragment.write_text("\n".join(lines) + "\n", encoding="utf-8")
            found = catalogs.check(tree).findings
            self.assertEqual([f.rule for f in found], ["job-term"], [str(f) for f in found])


class Boundaries(unittest.TestCase):
    def test_architecture_check_reports_no_violation(self):
        run = subprocess.run(
            [sys.executable, "-B", str(HERE / "check_architecture.py")],
            cwd=ROOT, capture_output=True, text=True, check=False,
        )
        self.assertEqual(run.returncode, 0, run.stdout + run.stderr)

    def test_the_gui_sources_hold_no_sql(self):
        found = [
            "%s:%d" % (path.relative_to(ROOT), number)
            for path in production_files()
            for number, line in enumerate(production_lines(path), 1)
            if SQL.search(line)
        ]
        self.assertEqual(found, [])

    def test_the_gui_sources_hold_no_floating_point_amount(self):
        found = [
            "%s:%d" % (path.relative_to(ROOT), number)
            for path in production_files()
            for number, line in enumerate(production_lines(path), 1)
            if FLOAT.search(line) and MONEY.search(line)
        ]
        self.assertEqual(found, [])

    def test_the_scan_sees_a_seeded_sql_text_and_a_seeded_float_amount(self):
        self.assertTrue(SQL.search('let q = "SELECT name FROM client";'))
        self.assertTrue(FLOAT.search("let total: f64 = 1.0;") and MONEY.search("let total: f64"))


class Documents(unittest.TestCase):
    def test_the_issued_job_confirmation_is_reprinted_byte_for_byte(self):
        run = cargo(
            "test", "--locked", "-p", "wordlegger-render-worker", "--test", "builtins",
            "--", "nfr_14", "fr_29", "fr_31",
        )
        self.assertEqual(run.returncode, 0, run.stdout[-3000:] + run.stderr[-3000:])
        self.assertRegex(run.stdout, r"test result: ok\. [1-9]\d* passed")

    def test_the_theme_registry_keeps_its_contract(self):
        run = cargo(
            "test", "--locked", "-p", "wl-backend-local", "--test", "preferences_theme",
        )
        self.assertEqual(run.returncode, 0, run.stdout[-3000:] + run.stderr[-3000:])
        self.assertRegex(run.stdout, r"test result: ok\. [1-9]\d* passed")


if __name__ == "__main__":
    unittest.main()
