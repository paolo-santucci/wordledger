"""Verify the completeness and consistency of the M1 traceability matrices.

Rules are data in traceability_contract.py; this module enforces them.
"""

import argparse
import json
from pathlib import Path
import re
import subprocess
import sys

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.dont_write_bytecode = True  # leave no __pycache__ in the checkout

import traceability_contract as contract


CARGO_LIST_COMMAND = ("cargo", "test", "--workspace", "--locked", "--", "--list")
NOTHING = contract.EMPTY_CELL


class TableError(ValueError):
    """A table that cannot be parsed; `line` is None when it was not found."""

    def __init__(self, message, line=None):
        super().__init__(message)
        self.line = line


# --- sources ---------------------------------------------------------------

def read_source(path):
    return path.read_text(encoding="utf-8")


def expected_requirement_ids():
    lp_ids = contract.LP_REQUIREMENT_ROW.findall(read_source(contract.LP_SPEC))
    product = read_source(contract.PRODUCT_SPEC)
    found = {
        "FR": frozenset(i for i in lp_ids if i.startswith("FR-")),
        "NFR": frozenset(i for i in lp_ids if i.startswith("NFR-")),
        "ACCEPTANCE_T": frozenset(contract.ACCEPTANCE_ROW.findall(product)),
        "EXTRA_ACCEPTANCE": frozenset(
            i for i in contract.EXTRA_ACCEPTANCE_IDS
            if re.search(rf"^{re.escape(i)}:", product, re.MULTILINE)
        ),
    }
    for kind, ids in found.items():
        _require_count(f"{kind} IDs", len(ids), contract.EXPECTED_COUNTS[kind])
    return found


def lp_brief_milestones():
    briefs = contract.LP_BRIEF.findall(read_source(contract.LP_PLAN))
    _require_count("LP briefs", len(briefs), len(contract.MILESTONES))
    milestones = {}
    for number, frs, nfrs in briefs:
        for ident in filter(None, map(str.strip, f"{frs},{nfrs}".split(","))):
            milestones.setdefault(ident, set()).add(f"M{number}")
    return {ident: frozenset(found) for ident, found in milestones.items()}


def canon_view_ids():
    bible = read_source(contract.CANON_BIBLE)
    block = re.search(
        rf"^{re.escape(contract.CANON_VIEWS_HEADING)}$.*?^```json\n(.*?)^```$",
        bible, re.MULTILINE | re.DOTALL)
    if not block:
        raise ValueError(f"no JSON block under '{contract.CANON_VIEWS_HEADING}'")
    views = json.loads(block[1])
    ids = frozenset(view["id"] for view in views)
    _require_count("canon views", len(ids), contract.EXPECTED_VIEW_COUNT)
    return ids


def _require_count(what, found, expected):
    if found != expected:
        raise ValueError(f"expected {expected} {what}, found {found}")


# --- tables ----------------------------------------------------------------

def parse_table(text, heading, columns):
    """Return (line number, cells) for the first pipe table under `heading`."""
    table = _table_lines(text.splitlines(), heading)
    header_line, header = table[0]
    if _cells(header) != columns:
        raise TableError(f"header mismatch, expected {columns}", header_line)
    if len(table) < 2 or not all(re.fullmatch(r":?-+:?", c) for c in _cells(table[1][1])):
        raise TableError("separator row missing under header", header_line)
    return [(number, _cells(line)) for number, line in table[2:]]


def _table_lines(lines, heading):
    stripped = [line.strip() for line in lines]
    if heading not in stripped:
        raise TableError(f"heading '{heading}' not found")
    table = []
    for number in range(stripped.index(heading) + 1, len(stripped)):
        line = stripped[number]
        if line.startswith("|"):
            table.append((number + 1, line))
        elif table or re.match(r"#{1,2} ", line):
            break
    if not table:
        raise TableError(f"no table under '{heading}'")
    return table


def _cells(line):
    inner = line.removeprefix("|").removesuffix("|")
    return tuple(cell.strip() for cell in inner.split("|"))


def _rows(text, heading, columns, label, errors):
    """Yield (location, column -> cell) for every well-formed row."""
    try:
        rows = parse_table(text, heading, columns)
    except TableError as error:
        where = label if error.line is None else f"{label}:{error.line}"
        errors.append(f"{where}: {error}")
        return
    for number, cells in rows:
        where = f"{label}:{number}"
        if len(cells) != len(columns):
            errors.append(f"{where}: {len(cells)} cells, expected {len(columns)}")
            continue
        row = dict(zip(columns, cells))
        errors.extend(
            f"{where}: blank cell in '{name}'" for name, cell in row.items() if not cell)
        yield where, row


def _split(cell):
    if cell == NOTHING:
        return ()
    return tuple(cell.split(contract.CELL_LIST_SEPARATOR))


def _label(path):
    return path.relative_to(contract.ROOT).as_posix()


def _one_of(row, column, allowed):
    if row[column] in allowed:
        return []
    return [f"{column} '{row[column]}' is not one of {', '.join(allowed)}"]


def _forbidden_evidence(cells):
    return [
        f"forbidden evidence cited: {banned}"
        for banned in contract.FORBIDDEN_EVIDENCE_SUBSTRINGS
        if any(banned in cell for cell in cells)
    ]


# --- requirement matrix ----------------------------------------------------

def check_requirement_matrix(text, cargo_tests):
    label = _label(contract.REQUIREMENT_MATRIX)
    groups = expected_requirement_ids()
    expected = frozenset().union(*groups.values())
    lp_ids = groups["FR"] | groups["NFR"]
    briefs = lp_brief_milestones()
    errors, seen = [], set()
    for where, row in _rows(text, contract.REQUIREMENT_TABLE_HEADING,
                            contract.REQUIREMENT_COLUMNS, label, errors):
        ident = row["ID"]
        if ident not in expected:
            errors.append(f"{where}: unexpected ID '{ident}'")
            continue
        if ident in seen:
            errors.append(f"{where}: duplicate ID {ident}")
        seen.add(ident)
        found = (
            _classification_errors(row, ident in lp_ids, briefs)
            + _reference_errors(row, cargo_tests)
            + _naming_errors(row)
            + _stem_reference_errors(row)
            + _status_errors(row)
            + _forbidden_evidence(row.values())
        )
        errors.extend(f"{where}: {ident}: {message}" for message in found)
    errors.extend(f"{label}: missing ID {ident}" for ident in sorted(expected - seen))
    return errors


def _expected_scope(ident):
    if contract.POST_MVP_IDS.match(ident):
        return "post-MVP"
    return "legacy-evidence" if ident in contract.LEGACY_EVIDENCE_IDS else "MVP"


def _classification_errors(row, is_lp, briefs):
    source = contract.SOURCES[0] if is_lp else contract.SOURCES[1]
    scope = _expected_scope(row["ID"])
    errors = []
    if row["Source"] != source:
        errors.append(f"Source must be {source}")
    if row["Scope"] != scope:
        errors.append(f"Scope must be {scope}")
    return (
        errors
        + _milestone_errors(row, scope, is_lp, briefs)
        + _one_of(row, "Test type", contract.TEST_TYPES)
    )


def _milestone_errors(row, scope, is_lp, briefs):
    cell = row["Milestone"]
    fixed = {
        "post-MVP": contract.POST_MVP_MILESTONE,
        "legacy-evidence": contract.LEGACY_MILESTONE,
    }.get(scope)
    if fixed:
        return [] if cell == fixed else [f"Milestone must be {fixed}"]
    listed = _split(cell)
    if not listed or len(set(listed)) != len(listed) or set(listed) - set(contract.MILESTONES):
        return [f"Milestone '{cell}' is not a list of distinct M1..M7"]
    wanted = briefs.get(row["ID"])
    if wanted and set(listed) != wanted:
        joined = contract.CELL_LIST_SEPARATOR.join(sorted(wanted))
        return [f"Milestone must match the LP briefs: {joined}"]
    if is_lp and not wanted and contract.UNLISTED_BRIEF_NOTE not in row["Result"]:
        return [f"Result must say '{contract.UNLISTED_BRIEF_NOTE}'"]
    return []


def _reference_errors(row, cargo_tests):
    errors = []
    for reference in row["Test reference"].split(contract.CELL_LIST_SEPARATOR):
        prefix = next(
            (p for p in contract.TEST_REF_PREFIXES if reference.startswith(p)), None)
        target = reference.removeprefix(prefix or "").strip()
        if prefix is None or not target:
            errors.append(f"reference '{reference}' needs a known prefix and a target")
        elif prefix == "rust:":
            errors.extend(_rust_errors(target, cargo_tests))
        elif prefix == "script:" and not _is_repository_file(target):
            errors.append(f"script not found in repository: {target}")
        elif prefix == "ci:" and not _is_ci_job(target):
            errors.append(f"CI workflow job not found: {target}")
    return errors


def _rust_errors(name, cargo_tests):
    if name.rsplit("::", 1)[-1] in contract.FORBIDDEN_RUST_REFS:
        return [f"forbidden harness reference rust:{name}"]
    if cargo_tests is None or name in cargo_tests or _not_built_here(name):
        return []
    return [f"rust:{name} is not in the cargo test list"]


def _naming_errors(row):
    ident = row["ID"]
    if not contract.NAMED_REF_MILESTONES.intersection(_split(row["Milestone"])):
        return []
    exempt = contract.PRE_M4_RUST_REFS.get(ident, frozenset()) | \
        contract.PRE_M5_RUST_REFS.get(ident, frozenset())
    accepted = (ident, *contract.PROOF_NAME_IDS.get(ident, ()))
    carries_id = re.compile("|".join(_id_pattern(candidate) for candidate in accepted))
    names = (
        reference.removeprefix("rust:").strip()
        for reference in _split(row["Test reference"]) if reference.startswith("rust:")
    )
    return [
        f"rust:{name} needs {ident} in the test name"
        for name in names
        if name not in exempt and not carries_id.search(name.rsplit("::", 1)[-1].lower())
    ]


def _id_pattern(ident):
    words = "_?".join(map(re.escape, ident.lower().split("-")))
    return rf"(?<![a-z0-9]){words}(?![a-z0-9])"


def _not_built_here(name):
    if sys.platform.startswith("linux"):
        return name in contract.WINDOWS_ONLY_RUST_REFS
    if name in contract.LINUX_ONLY_RUST_REFS:
        return True
    if sys.platform == "win32":
        return name in contract.UNIX_ONLY_RUST_REFS
    return name in contract.WINDOWS_ONLY_RUST_REFS


def exemption_errors():
    """Errors in the platform exemption tables of the contract (OQ-41)."""
    tables = {
        "UNIX_ONLY_RUST_REFS": contract.UNIX_ONLY_RUST_REFS,
        "WINDOWS_ONLY_RUST_REFS": contract.WINDOWS_ONLY_RUST_REFS,
        "LINUX_ONLY_RUST_REFS": contract.LINUX_ONLY_RUST_REFS,
    }
    errors, owner = [], {}
    for table, entries in tables.items():
        for name, reason in entries.items():
            if not reason.strip():
                errors.append(f"{table}: exemption {name} needs a reason")
            if name in owner:
                errors.append(
                    f"{table}: {name} is exempt in more than one table ({owner[name]})")
            owner.setdefault(name, table)
    return errors


def _is_repository_file(target):
    path = (contract.ROOT / target).resolve()
    return path.is_relative_to(contract.ROOT) and path.is_file()


def _is_ci_job(target):
    workflow, _, job = target.partition("#")
    if not job or not _is_repository_file(workflow):
        return False
    text = read_source(contract.ROOT / workflow)
    jobs = re.split(r"^jobs:\s*$", text, maxsplit=1, flags=re.MULTILINE)[1:]
    if not jobs:
        return False
    section = re.split(r"^\S", jobs[0], maxsplit=1, flags=re.MULTILINE)[0]
    return re.search(rf"^  {re.escape(job)}:\s*$", section, re.MULTILINE) is not None


def stem_row(name):
    """The parent row a test name proves by its M6 stem, or None."""
    leaf = name.rsplit("::", 1)[-1]
    stem = next((s for s in contract.M6_TEST_STEMS if leaf.startswith(f"{s}_")), None)
    return None if stem is None else _stem_ident(stem)


def _stem_ident(stem):
    return stem.upper().replace("_", "-")


def spec_stems():
    """The stems listed in the parent-row table of the M6 spec, section 7.1."""
    text = read_source(contract.M6_SPEC)
    table = re.search(r"Parent-row stems:(.*?)\n", text)
    if not table:
        raise ValueError("no 'Parent-row stems:' table in the M6 spec")
    return frozenset(re.findall(r"`([a-z0-9_]+)`", table[1]))


def stem_errors():
    """Errors in the M6 stem table: each stem must name a known row or gate."""
    known = frozenset().union(*expected_requirement_ids().values())
    known |= contract.GATE_STEM_ROWS
    errors = [
        f"stem {stem} names no known row ({_stem_ident(stem)})"
        for stem in contract.M6_TEST_STEMS if _stem_ident(stem) not in known
    ]
    listed = spec_stems()
    errors += [f"stem {s} is in the M6 spec but not in the contract"
               for s in sorted(listed - set(contract.M6_TEST_STEMS))]
    errors += [f"stem {s} is in the contract but not in the M6 spec"
               for s in sorted(set(contract.M6_TEST_STEMS) - listed)]
    return errors


def _stem_reference_errors(row):
    ident = row["ID"]
    accepted = {ident, *contract.PROOF_NAME_IDS.get(ident, ())}
    errors = []
    for reference in _split(row["Test reference"]):
        if not reference.startswith("rust:"):
            continue
        name = reference.removeprefix("rust:").strip()
        owner = stem_row(name)
        if owner is not None and owner not in accepted:
            errors.append(f"rust:{name} belongs to row {owner}")
    return errors


def gate_job_errors():
    """Every CI job a gate row may name must exist in the workflow."""
    return [
        f"gate row {ident}: CI job {job} not found in {contract.CI_WORKFLOW}"
        for ident, jobs in contract.GATE_ROW_JOBS.items() for job in jobs
        if not _is_ci_job(f"{contract.CI_WORKFLOW}#{job}")
    ]


def _gate_errors(row):
    jobs = contract.GATE_ROW_JOBS.get(row["ID"])
    if not jobs:
        return []
    evidence = " ".join(row[name] for name in ("Command", "Result", "Environment"))
    named_in = f"{row['Result']} {row['Environment']}"
    if row["Status"] == "PASS" and not contract.CI_RUN_ID.search(evidence):
        return ["a packaged or native gate PASS needs a CI run id "
                "(CI run <n>, gh run view <n> or an actions/runs/<n> URL)"]
    named = any(
        re.search(rf"(?<![\w-]){re.escape(job)}(?![\w-])", named_in) for job in jobs)
    if row["Status"] == "PARTIAL" and not named:
        return [f"a packaged or native gate PARTIAL must name its CI job, one of {', '.join(jobs)}"]
    return []


def _status_errors(row):
    status, commit = row["Status"], row["Commit"]
    hex_commit = contract.COMMIT.match(commit) is not None
    errors = _one_of(row, "Status", contract.STATUSES)
    if not hex_commit and commit not in (contract.UNRECORDED_COMMIT, NOTHING):
        errors.append(f"Commit '{commit}' is not hex, unrecorded or {NOTHING}")
    if row["Command"] != NOTHING and commit == NOTHING:
        errors.append("a row with a Command needs a Commit")
    if status == "PASS":
        errors += _pass_errors(row, hex_commit)
    elif status in ("PARTIAL", "FAIL") and row["Result"] == NOTHING:
        errors.append(f"{status} needs a Result")
    elif status == "PLANNED":
        errors += _planned_errors(row)
    if row["ID"] in contract.PHASE0_EVIDENCE_IDS:
        errors += _phase0_errors(row)
    return errors + _independent_errors(row) + _gate_errors(row)


def _independent_errors(row):
    marker = contract.INDEPENDENT_EVIDENCE.get(row["ID"])
    if marker is None or marker in row["Command"]:
        return []
    if row["Status"] == "PASS":
        return [f"PASS needs {marker} in the Command: the independent tool was not run"]
    if row["Status"] == "PARTIAL" and contract.NOT_EVIDENCED not in row["Result"].lower():
        return [f"PARTIAL Result must say '{contract.NOT_EVIDENCED}' (the independent tool was not run)"]
    return []


def _pass_errors(row, hex_commit):
    errors = [
        f"PASS needs {name}"
        for name in ("Command", "Result", "Environment") if row[name] == NOTHING
    ]
    if not hex_commit:
        errors.append("PASS needs a hex Commit")
    references = row["Test reference"].split(contract.CELL_LIST_SEPARATOR)
    if all(reference.startswith("planned:") for reference in references):
        errors.append("PASS needs a reference that is not planned:")
    return errors


def _planned_errors(row):
    errors = [
        f"PLANNED must leave {name} as {NOTHING}"
        for name in ("Command", "Commit", "Environment") if row[name] != NOTHING
    ]
    result = row["Result"]
    if result != NOTHING and contract.UNLISTED_BRIEF_NOTE not in result:
        errors.append(f"PLANNED must leave Result as {NOTHING}")
    closed = contract.CLOSED_MILESTONES.intersection(_split(row["Milestone"]))
    errors.extend(
        f"PLANNED row of closed milestone {milestone}" for milestone in sorted(closed))
    return errors


def _phase0_errors(row):
    errors = [
        f"Phase 0 evidence row needs {name}"
        for name in ("Command", "Result") if row[name] == NOTHING
    ]
    if row["Status"] == "PLANNED":
        errors.append("Phase 0 evidence row cannot be PLANNED")
    return errors


# --- canon matrix ----------------------------------------------------------

def check_canon_matrix(text):
    label = _label(contract.CANON_MATRIX)
    groups = expected_requirement_ids()
    views = canon_view_ids()
    errors = []
    rows = []
    for where, row in _rows(text, contract.COVERAGE_TABLE_HEADING,
                            contract.COVERAGE_COLUMNS, label, errors):
        rows.append(row)
        found = _coverage_errors(row, groups["FR"] | groups["NFR"], views)
        errors.extend(f"{where}: {message}" for message in found)
    cited = {i for row in rows for i in _split(row["Canon view / component"])}
    errors.extend(_unmapped_errors(text, label, cited, views))
    errors.extend(_completeness_errors(label, rows, groups["FR"]))
    return errors


def _coverage_errors(row, lp_ids, views):
    errors = (
        _one_of(row, "Status", contract.COVERAGE_STATUSES)
        + _one_of(row, "Mockup", contract.MOCKUP_STATES)
        + _one_of(row, "Owner decision", contract.OWNER_DECISIONS)
        + _forbidden_evidence([row["Canon evidence"]])
    )
    errors += [f"unknown LP FR '{i}'" for i in _split(row["LP FR"]) if i not in lp_ids]
    errors += [
        f"unknown canon view / component '{i}'"
        for i in _split(row["Canon view / component"])
        if not (contract.COMPONENT_ID.match(i) or i in views)
    ]
    return errors + _closing_errors(row)


def _closing_errors(row):
    status, close_in = row["Status"], row["Close in"]
    no_milestone = (NOTHING, contract.POST_MVP_MILESTONE)
    errors = []
    if status == "COVERED":
        if row["Canon evidence"] == NOTHING:
            errors.append("COVERED needs Canon evidence")
    elif row["Gap / action"] == NOTHING:
        errors.append(f"{status} needs a Gap / action")
    if status in contract.GAP_STATUSES:
        allowed = contract.MILESTONES
    elif status == "COVERED":
        allowed = contract.MILESTONES + no_milestone
    else:
        allowed = no_milestone
    if close_in not in allowed:
        errors.append(f"{status}: Close in '{close_in}' is not one of {', '.join(allowed)}")
    return errors


def _unmapped_errors(text, label, cited, views):
    errors, unmapped = [], set()
    for where, row in _rows(text, contract.UNMAPPED_VIEWS_HEADING,
                            contract.UNMAPPED_VIEW_COLUMNS, label, errors):
        view = row["View"]
        if view not in views:
            errors.append(f"{where}: unknown view '{view}'")
        if view in unmapped:
            errors.append(f"{where}: duplicate unmapped view {view}")
        if view in cited:
            errors.append(f"{where}: view {view} is both cited and unmapped")
        if row["Reason"] == NOTHING:
            errors.append(f"{where}: unmapped view {view} needs a Reason")
        unmapped.add(view)
    errors.extend(
        f"{label}: view {view} is neither cited nor unmapped"
        for view in sorted(views - cited - unmapped)
    )
    return errors


def _completeness_errors(label, rows, fr_ids):
    covered = {ident for row in rows for ident in _split(row["LP FR"])}
    gaps = "\n".join(row["Gap / action"] for row in rows)
    return [
        f"{label}: LP FR {ident} is in no coverage row" for ident in sorted(fr_ids - covered)
    ] + [
        f"{label}: finding {finding} not cited"
        for finding in contract.CANON_FINDING_IDS + contract.CANON_GAP_QUESTION_IDS
        if not re.search(rf"\b{finding}(?!\d)", gaps)
    ]


# --- command line ----------------------------------------------------------

def parse_test_list(output):
    suffix = ": test"
    return frozenset(
        line.removesuffix(suffix) for line in output.splitlines() if line.endswith(suffix))


def _cargo_tests(test_list):
    if test_list:
        return parse_test_list(read_source(Path(test_list)))
    listing = subprocess.run(
        CARGO_LIST_COMMAND, cwd=contract.ROOT, check=True,
        stdout=subprocess.PIPE, encoding="utf-8",
    )
    return parse_test_list(listing.stdout)


def _check_requirements_file(text, test_list):
    try:
        tests = _cargo_tests(test_list)
    except (OSError, subprocess.CalledProcessError) as error:
        label = _label(contract.REQUIREMENT_MATRIX)
        return [f"{label}: cargo test list unavailable ({type(error).__name__})"]
    return (
        check_requirement_matrix(text, tests)
        + [f"{_label(contract.TRACEABILITY_DIR / 'traceability_contract.py')}: {message}"
           for message in _contract_errors()]
    )


def _contract_errors():
    return exemption_errors() + stem_errors() + gate_job_errors()


def _check_file(path, check):
    label = _label(path)
    if not path.is_file():
        return [f"{label}: missing"]
    try:
        return check(read_source(path))
    except (OSError, ValueError, KeyError) as error:
        return [f"{label}: cannot be checked: {error}"]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--only", choices=("requirements", "canon"))
    parser.add_argument("--test-list", help="saved `cargo test -- --list` output")
    args = parser.parse_args(argv)
    checks = {
        "requirements": (
            contract.REQUIREMENT_MATRIX,
            lambda text: _check_requirements_file(text, args.test_list),
        ),
        "canon": (contract.CANON_MATRIX, check_canon_matrix),
    }
    selected = [args.only] if args.only else list(checks)
    errors = [error for name in selected for error in _check_file(*checks[name])]
    if errors:
        print("\n".join(errors), file=sys.stderr)
        return 1
    print(f"Traceability verified: {', '.join(selected)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
