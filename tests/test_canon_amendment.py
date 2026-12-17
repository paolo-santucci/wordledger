"""Checks for the UI-CANON-0.7 amendment (TASK-111, FR-58; OQ-03).

The ratified body of docs/canon/ui-design-bible.md (UI-CANON-0.6) must stay
byte-identical; only an appended amendment section may follow it. The amendment
is marked awaiting ratification, names OQ-16 and OQ-28, and has an anchor for
every gap; each resolved CANON GAP comment cites its anchor, and the coverage
matrix cites the amendment. Ratification stays an open owner decision.

Run from the repository root: python3 -I tests/test_canon_amendment.py
"""

import hashlib
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parent.parent
BIBLE = ROOT / "docs/canon/ui-design-bible.md"
MATRIX = ROOT / "docs/traceability/canon-coverage-matrix.md"

# SHA-256 of the whole UI-CANON-0.6 file as ratified (the bytes before the
# amendment heading). It does not depend on git history.
BODY_SHA256 = "12d5e68592af0354eb94e7be2d3ba2b0839dd0294bd0533fa7bb303bd1f0e999"

HEADING = re.compile(r"^## 22\. UI-CANON-0\.7 amendment \(awaiting ratification\)$", re.M)

# Gap anchor -> (question it resolves, source files whose CANON GAP comment cites it).
GAPS = {
    "AM-01": ("OQ-28", ["apps/gui/src/features/settings/issuer.rs"]),
    "AM-02": ("OQ-28", ["apps/gui/src/features/settings/documents.rs"]),
    "AM-03": ("OQ-16", ["apps/gui/src/features/templates/transfer.rs"]),
    "AM-04": ("OQ-16", ["apps/gui/src/features/settings/folders.rs"]),
    "AM-05": ("M6", [
        "apps/gui/src/widgets/grid/view.rs",
        "apps/gui/src/widgets/grid/legacy.rs",
    ]),
    "AM-06": ("M6", ["apps/gui/src/widgets/grid/view_bar.rs"]),
    "AM-07": ("M6", ["apps/gui/src/shell/routes.rs"]),
    "AM-08": ("M6", ["apps/gui/src/shell/strip.rs"]),
    "AM-09": ("M6", ["apps/gui/src/executor/strip.rs"]),
    "AM-10": ("M6", [
        "apps/gui/src/features/proposals/view.rs",
        "apps/gui/src/features/proposals/review.rs",
    ]),
    "AM-11": ("M6", ["apps/gui/src/features/migration/view_report.rs"]),
}


def split(data):
    """Return (body, amendment) around the amendment heading, or (data, None)."""
    found = HEADING.search(data.decode("utf-8"))
    if not found:
        return data, None
    cut = len(data.decode("utf-8")[: found.start()].encode("utf-8"))
    return data[:cut], data[cut:].decode("utf-8")


def body_digest(data):
    return hashlib.sha256(split(data)[0]).hexdigest()


class CanonAmendment(unittest.TestCase):
    def setUp(self):
        self.data = BIBLE.read_bytes()
        self.body, self.amendment = split(self.data)

    def test_amendment_heading_says_awaiting_ratification(self):
        self.assertIsNotNone(self.amendment, "no '## 22. UI-CANON-0.7 amendment (awaiting ratification)' heading")
        first = self.amendment.splitlines()[0]
        self.assertIn("awaiting ratification", first)

    def test_ratified_body_is_byte_identical(self):
        self.assertEqual(hashlib.sha256(self.body).hexdigest(), BODY_SHA256)

    def test_seeded_edit_in_the_body_is_detected(self):
        seeded = self.data.replace(b"RATIFIED", b"RATIFIEd", 1)
        self.assertNotEqual(seeded, self.data)
        self.assertNotEqual(body_digest(seeded), BODY_SHA256)

    def test_amendment_names_both_questions_and_the_open_blocker(self):
        self.assertIsNotNone(self.amendment)
        for word in ("OQ-16", "OQ-28", "OQ-03", "UI-CANON-0.6"):
            self.assertIn(word, self.amendment)
        self.assertRegex(self.amendment, r"(?i)ratification is an owner decision")

    def test_every_gap_has_an_anchor(self):
        self.assertIsNotNone(self.amendment)
        for gap, (question, _files) in GAPS.items():
            self.assertRegex(self.amendment, r'<a id="%s"></a>' % gap.lower(), gap)
            if question != "M6":
                self.assertIn(question, self.amendment)

    def test_resolved_comments_cite_their_anchor(self):
        for gap, (_question, files) in GAPS.items():
            for name in files:
                text = (ROOT / name).read_text(encoding="utf-8")
                self.assertRegex(
                    text, r"UI-CANON-0\.7 amendment %s\b" % gap, f"{name} does not cite {gap}"
                )

    def test_matrix_cites_the_amendment(self):
        text = MATRIX.read_text(encoding="utf-8")
        self.assertIn("UI-CANON-0.7", text)
        for gap in ("AM-01", "AM-02", "AM-03", "AM-04"):
            self.assertIn(gap, text)
        self.assertRegex(text, r"(?i)awaiting ratification")


if __name__ == "__main__":
    unittest.main()
