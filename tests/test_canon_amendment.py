"""Checks for the UI-CANON-0.7 amendment (TASK-111, FR-58; OQ-03).

The ratified body of docs/canon/ui-design-bible.md (UI-CANON-0.6) must stay
byte-identical; only an appended amendment section may follow it. The amendment
is marked awaiting ratification, names OQ-16 and OQ-28, and has an anchor for
every gap; each resolved CANON GAP comment cites its anchor, and the coverage
matrix cites the amendment. Ratification stays an open owner decision.

Section 24 (UI-CANON-0.9, plan B TASK-06, FR-30) adds AM-17 (Job = Lavoro),
AM-18 (shortcut registry) and AM-19 (grid core). The frozen v0.5 file and
sections 1 to 21 keep their recorded digests.

Run from the repository root: python3 -I tests/test_canon_amendment.py
"""

import hashlib
from pathlib import Path
import re
import unittest

ROOT = Path(__file__).resolve().parent.parent
BIBLE = ROOT / "docs/canon/ui-design-bible.md"
MATRIX = ROOT / "docs/traceability/canon-coverage-matrix.md"
RATIFIED_05 = ROOT / "docs/canon/ui-design-bible-v0.5-ratified.md"

# SHA-256 of the whole UI-CANON-0.6 file as ratified (the bytes before the
# amendment heading). It does not depend on git history. The owner approved
# renaming the product from WordLegger to WordLedger inside it on 23 December
# 2026 (a text substitution only), which is why the digests are not the ones
# of the 22 December ratification.
BODY_SHA256 = "b76cb5b2c846a1f93fd4afdd5903b44efe91a3f4100bcab977a0acdc445a6c72"
# SHA-256 of the frozen ratified 0.5 file.
RATIFIED_05_SHA256 = "e4470bd73fb041e9eb33f9de04fd0636620ad86c374838b0572e0294de3e3a39"

HEADING_09 = re.compile(
    r"^## 24\. UI-CANON-0\.9 amendment \(owner decisions of 21 December 2026\)$", re.M
)

HEADING = re.compile(r"^## 22\. UI-CANON-0\.7 amendment \(awaiting ratification\)$", re.M)

# Gap anchor -> (question it resolves, source files whose CANON GAP comment cites it).
GAPS = {
    "AM-01": ("OQ-28", ["apps/gui/src/features/settings/issuer.rs"]),
    "AM-02": ("OQ-28", ["apps/gui/src/features/settings/documents.rs"]),
    "AM-03": ("OQ-16", ["apps/gui/src/features/templates/transfer.rs"]),
    "AM-04": ("OQ-16", ["apps/gui/src/features/settings/folders.rs"]),
    "AM-05": ("M6", ["apps/gui/src/widgets/grid/view.rs"]),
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


def section_09(data):
    """Return section 24 (from its heading to the end of the file), or None."""
    text = data.decode("utf-8")
    found = HEADING_09.search(text)
    return text[found.start() :] if found else None


def entry(text, anchor):
    """Return the text of one amendment entry, from its anchor to the next anchor."""
    found = re.search(r'<a id="%s"></a>(.*?)(?=<a id="am-|^##+ \d|\Z)' % anchor, text, re.S | re.M)
    return found.group(1) if found else ""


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

    def test_frozen_05_file_is_byte_identical(self):
        self.assertEqual(hashlib.sha256(RATIFIED_05.read_bytes()).hexdigest(), RATIFIED_05_SHA256)

    def test_one_changed_character_in_any_of_sections_1_to_21_is_detected(self):
        for number in range(1, 22):
            found = re.search(rb"^## %d\. " % number, self.body, re.M)
            self.assertIsNotNone(found, f"section {number} not found")
            # The first character after "## N. " is the first letter of the title.
            at = found.end()
            seeded = self.data[:at] + bytes([self.data[at] ^ 0x20]) + self.data[at + 1 :]
            self.assertNotEqual(body_digest(seeded), BODY_SHA256, f"section {number}")

    def test_am_05_no_longer_names_legacy_rs(self):
        row = next(line for line in self.amendment.splitlines() if line.startswith("| [AM-05]"))
        section = entry(self.amendment, "am-05")
        self.assertIn("Shared grid", section)
        self.assertNotIn("legacy.rs", row + section)


class CanonAmendment09(unittest.TestCase):
    def setUp(self):
        self.data = BIBLE.read_bytes()
        self.section = section_09(self.data)
        self.assertIsNotNone(self.section, "no '## 24. UI-CANON-0.9 amendment' heading")

    def test_section_24_follows_section_23(self):
        text = self.data.decode("utf-8")
        self.assertLess(text.index("\n## 23. "), text.index("\n## 24. "))

    def test_entries_have_anchors_and_ids(self):
        for number in (17, 18, 19):
            self.assertIn(f"#### AM-{number} ", entry(self.section, f"am-{number}"))

    def test_am_17_records_the_glossary(self):
        text = entry(self.section, "am-17")
        for word in (
            "| Job | Lavoro |",
            "Lavori",
            "Note di lavoro",
            "Modalità di lavoro",
            "Stato del lavoro",
            "Area di lavoro",
            "section 13",
            "CLI and MCP",
            "V04-edit-job-it-light.png",
            "V04-edit-job-it-dark.png",
        ):
            self.assertIn(word, text)

    def test_am_18_records_the_registry(self):
        text = entry(self.section, "am-18")
        for word in ("4.4", "V93", "modal", "Ctrl+K", "Ctrl+Shift+F", "local search", "global search"):
            self.assertIn(word, text)
        self.assertRegex(text, r"Ctrl\+K is withdrawn")

    def test_am_19_records_the_grid_core(self):
        text = entry(self.section, "am-19")
        for word in ("C38 to C42", "no sort arrow", "no click-to-sort", "no group menu", "AM-05"):
            self.assertIn(word, text)


if __name__ == "__main__":
    unittest.main()
