"""Self-tests for tests/check_release_marker.py (synthetic packaging trees only)."""

from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True

import check_release_marker as checker  # noqa: E402


NOT_RELEASABLE = "not-releasable: licence decision open\n"
DECIDED = "licence: MIT recorded 2026-12-30\n"
ISS = "AppName=WordLedger ({#ReleaseStatus})\nOutputBaseFilename=WordLedger-{#ReleaseStatus}-1\n"
METAINFO = (
    '<component><id>x</id><custom>'
    '<value key="release-status">not-releasable</value></custom></component>\n'
)
DEV_ISS = "AppName=WordLedger (development)\n"


class ReleaseMarkerTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.write("packaging/RELEASE-STATUS", NOT_RELEASABLE)
        self.write("packaging/windows/wordledger.iss", ISS)
        self.write("packaging/flatpak/app.metainfo.xml", METAINFO)

    def write(self, relative, text):
        path = self.root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")

    def problems(self):
        return checker.check(self.root)

    def test_fr_build_02_marker(self):
        self.assertEqual(self.problems(), [])

    def test_literal_development_name_without_marker_names_the_file(self):
        self.write("packaging/windows/wordledger.iss", DEV_ISS)
        found = self.problems()
        self.assertTrue(any("wordledger.iss" in line for line in found), found)

    def test_missing_marker_in_metainfo_names_the_file(self):
        self.write("packaging/flatpak/app.metainfo.xml", "<component/>\n")
        found = self.problems()
        self.assertTrue(any("app.metainfo.xml" in line for line in found), found)

    def test_metainfo_marker_must_say_not_releasable_while_undecided(self):
        self.write(
            "packaging/flatpak/app.metainfo.xml",
            '<component><value key="release-status">stable</value></component>\n',
        )
        self.assertTrue(self.problems())

    def test_removed_status_marker_without_decision_fails(self):
        self.write("packaging/RELEASE-STATUS", "\n")
        found = self.problems()
        self.assertTrue(any("RELEASE-STATUS" in line for line in found), found)

    def test_missing_status_file_fails(self):
        (self.root / "packaging/RELEASE-STATUS").unlink()
        self.assertTrue(self.problems())

    def test_recorded_decision_allows_absent_marker(self):
        self.write("packaging/RELEASE-STATUS", DECIDED)
        self.write("packaging/windows/wordledger.iss", "AppName=WordLedger\n")
        self.write("packaging/flatpak/app.metainfo.xml", "<component/>\n")
        self.assertEqual(self.problems(), [])

    def test_malformed_decision_line_is_not_a_decision(self):
        self.write("packaging/RELEASE-STATUS", "licence: MIT\n")
        self.assertTrue(self.problems())

    def test_marker_text_is_the_first_status_line_and_slug_precedes_colon(self):
        self.assertEqual(checker.status_slug(NOT_RELEASABLE), "not-releasable")
        self.assertEqual(checker.status_slug(DECIDED), "")


if __name__ == "__main__":
    unittest.main()
