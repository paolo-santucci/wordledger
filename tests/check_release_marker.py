#!/usr/bin/env python3
"""Fail when the packaging inputs lose the not-releasable marker.

packaging/RELEASE-STATUS holds "not-releasable: <reason>" until the owner records
a licence decision as "licence: <id> recorded YYYY-MM-DD". While no decision is
recorded, the Inno Setup script must carry the {#ReleaseStatus} placeholder and
the AppStream metainfo a release-status value of not-releasable, and no packaging
input may name the product "WordLedger (development)" without a marker.
Passing without a decision is intended: the artefacts stay marked.
"""

from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
STATUS_FILE = Path("packaging/RELEASE-STATUS")
MARKER = "not-releasable"
INSTALLER_PLACEHOLDER = "{#ReleaseStatus}"
METAINFO_VALUE = re.compile(r'<value\s+key="release-status"\s*>(?P<value>[^<]*)</value>')
DECISION = re.compile(r"^licence:\s+\S+\s+recorded\s+\d{4}-\d{2}-\d{2}\s*$", re.MULTILINE)
UNMARKED_NAME = "WordLedger (development)"


def has_decision(status):
    return DECISION.search(status) is not None


def status_slug(status):
    """The marker word for file names and metainfo; empty once a decision is recorded."""
    for line in status.splitlines():
        if line.startswith(MARKER):
            return MARKER
    return ""


def status_text(status):
    """The full marker line shown in the About text; empty once a decision is recorded."""
    for line in status.splitlines():
        if line.startswith(MARKER):
            return line.strip()
    return ""


def packaging_inputs(root):
    base = root / "packaging"
    return sorted(
        path for path in base.rglob("*")
        if path.is_file() and path.name != STATUS_FILE.name and path.suffix in {".iss", ".xml", ".desktop"}
    )


def marker_problem(path, text):
    if path.suffix == ".iss" and INSTALLER_PLACEHOLDER not in text:
        return f"lacks the {INSTALLER_PLACEHOLDER} placeholder"
    if path.name.endswith(".metainfo.xml"):
        found = METAINFO_VALUE.search(text)
        if not found:
            return 'lacks <value key="release-status">'
        if found["value"].strip() != MARKER:
            return f'release-status is not "{MARKER}"'
    return None


def check(root):
    """The problems found under `root`; an empty list means the check passes."""
    status_path = root / STATUS_FILE
    if not status_path.is_file():
        return [f"{STATUS_FILE}: missing"]
    status = status_path.read_text(encoding="utf-8")
    if has_decision(status):
        return []
    if not status_slug(status):
        return [f"{STATUS_FILE}: no licence decision is recorded, so it must say \"{MARKER}: <reason>\""]
    problems = []
    for path in packaging_inputs(root):
        text = path.read_text(encoding="utf-8")
        shown = path.relative_to(root)
        reason = marker_problem(path, text)
        if reason:
            problems.append(f"{shown}: {reason}")
        elif UNMARKED_NAME in text:
            problems.append(f'{shown}: names the product "{UNMARKED_NAME}" without the marker')
    return problems


def main(argv):
    root = Path(argv[1]).resolve() if len(argv) > 1 else ROOT
    problems = check(root)
    for problem in problems:
        print(f"FAIL: {problem}")
    if problems:
        return 1
    print("PASS: the not-releasable marker is present in every packaging input.")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv))
