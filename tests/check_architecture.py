"""Verify production dependency and source boundaries on either native CI host."""

import json
from pathlib import Path
import re
import subprocess


ROOT = Path(__file__).resolve().parents[1]
EXPECTED_INTERNAL = {
    "wordlegger": {"wl-backend-api", "wl-backend-local"},
    "wordlegger-cli": {"wl-backend-api", "wl-backend-local"},
    "wordlegger-mcp": {"wl-backend-api", "wl-backend-local"},
    "wordlegger-diagnostics": {"wl-backend-api", "wl-backend-local"},
    "wordlegger-render-worker": {"wl-documents"},
    "wl-application": {"wl-backend-api", "wl-domain"},
    "wl-authorization": {"wl-backend-api", "wl-domain"},
    "wl-backend-api": {"wl-domain"},
    "wl-backend-local": {
        "wl-application", "wl-authorization", "wl-backend-api",
        "wl-backup", "wl-documents", "wl-domain", "wl-fixtures", "wl-persistence", "wl-platform",
    },
    "wl-backup": {"wl-application", "wl-backend-api", "wl-domain"},
    "wl-design-system": set(),
    "wl-documents": set(),
    "wl-domain": set(),
    "wl-fixtures": {"wl-domain"},
    "wl-migration": set(),
    "wl-persistence": {"wl-application", "wl-backend-api", "wl-domain"},
    "wl-platform": {"wl-application", "wl-backend-api", "wl-domain"},
}
# The platforms the product ships on, and the only ones whose crates an offline
# build environment holds.
SUPPORTED_TARGETS = ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc")
SQLITE_OWNERS = {"wl-authorization", "wl-persistence"}
SQLITE_DEPENDENCIES = {"rusqlite", "libsqlite3-sys", "sqlx", "sqlite"}


ALLOWED_EXTERNAL = {
    "wordlegger": {"eframe", "wgpu"},
    "wordlegger-cli": {"clap", "serde_json"},
    "wordlegger-diagnostics": {"clap", "serde_json"},
    "wordlegger-mcp": {"anyhow", "rmcp", "serde_json", "tokio"},
    "wordlegger-render-worker": {
        "libc", "serde_json", "typst", "typst-assets", "typst-pdf", "typst-render", "windows-sys",
    },
    "wl-authorization": {"rusqlite"},
    "wl-backend-local": {"serde_json"},
    "wl-backend-api": {"serde", "thiserror"},
    "wl-backup": {"age", "serde", "serde_json", "sha2", "zip"},
    "wl-documents": {"serde", "serde_json", "sha2", "typst-syntax", "zip"},
    "wl-domain": {"rust_decimal", "serde", "unicode-normalization"},
    "wl-fixtures": {"serde", "serde_json", "sha2"},
    "wl-persistence": {"csv", "rusqlite", "serde", "serde_json", "sha2"},
    "wl-platform": {"directories", "getrandom", "libc", "sha2", "windows-sys", "zbus"},
}
PURE_CRATES = ("wl-domain", "wl-backend-api", "wl-application", "wl-fixtures")
BANNED_IN_PURE_CLOSURES = {
    "age", "clap", "directories", "eframe", "egui", "libsqlite3-sys", "rmcp",
    "rusqlite", "tokio", "typst", "wgpu", "winit", "zip",
}
TEST_DIRECTORIES = {"tests", "benches", "examples", "target"}
FLOAT_FREE_CRATES = (
    "domain", "application", "backend-api", "fixtures", "persistence", "backup",
)
EXTERNAL_ADAPTERS = ("apps/cli/", "apps/mcp/")
CLOCK_OWNER = "crates/platform/"
DATABASE_CLOCK_DDL_OWNER = "crates/authorization/"
PACKAGE_LISTS = (
    "scripts/package.sh",
    "packaging/flatpak/io.github.paolosantucci.WordLegger.json",
    "packaging/windows/wordlegger.iss",
)
UNPACKAGED = "wordlegger-diagnostics"

SYSTEM_CLOCK = re.compile(r"\bSystemTime\s*::\s*now\b")
DATABASE_CLOCK = re.compile(r"\bCURRENT_TIMESTAMP\b", re.IGNORECASE)
FLOAT_TOKEN = re.compile(r"(?<![A-Za-z])f(?:32|64)(?![A-Za-z0-9_])")
OWNER_ONLY_NAME = re.compile(
    r"\b(?:GuiBackend|PolicyAdmin|BusinessSettingsAdmin|FinanceSettingsAdmin"
    r"|set_policy|save_export|UserConfirmed)\b"
)
RUST_LEXEME = re.compile(
    r"""(?P<comment>//[^\n]*)
    |(?P<block>/\*)
    |(?P<literal>
        \b[bc]?r(?P<hashes>\#*)".*?"(?P=hashes)
        |"(?:\\.|[^"\\])*"
        |'(?:\\(?:u\{[0-9a-fA-F_]+\}|x[0-9a-fA-F]{2}|.)|[^\\'\n])'
    )""",
    re.DOTALL | re.VERBOSE,
)
BLOCK_DELIMITER = re.compile(r"/\*|\*/")
SQL_COMMENT = re.compile(r"(?P<literal>'[^']*')|--[^\n]*|/\*.*?\*/", re.DOTALL)
TEST_MODULE = re.compile(
    r"#\[cfg\(test\)\](?:\s*#\[[^\]]*\])*\s*(?:pub(?:\([^)]*\))?\s+)?"
    r"mod\s+(?P<name>\w+)\s*(?P<opener>[;{])"
)


def read_metadata(root):
    """Run `cargo metadata`, resolving the supported targets only.

    Each member still lists every dependency its manifest declares, whatever the
    target, so the direct dependency rules see all of them.
    """
    command = ["cargo", "metadata", "--locked", "--format-version", "1"]
    for target in SUPPORTED_TARGETS:
        command += ["--filter-platform", target]
    return json.loads(subprocess.check_output(command, cwd=root, encoding="utf-8"))


def check_metadata(metadata):
    """Return dependency rule violations in a `cargo metadata` document."""
    by_id = {package["id"]: package for package in metadata["packages"]}
    members = {by_id[key]["name"]: by_id[key] for key in metadata["workspace_members"]}
    errors = []
    if members.keys() != EXPECTED_INTERNAL.keys():
        errors.append(f"Unreviewed workspace membership change: {sorted(members.keys() ^ EXPECTED_INTERNAL.keys())}")
    for name, package in members.items():
        errors += check_direct_dependencies(name, package, members.keys())
    graph = normal_graph(metadata["resolve"]["nodes"])
    for key in metadata["workspace_members"]:
        if by_id[key]["name"] in PURE_CRATES:
            errors += check_closure(key, graph, by_id)
    return errors


def check_direct_dependencies(name, package, members):
    dependencies = {entry["name"] for entry in package["dependencies"] if entry["kind"] != "dev"}
    errors = []
    edges = dependencies & members
    if name in EXPECTED_INTERNAL and edges != EXPECTED_INTERNAL[name]:
        errors.append(f"{name}: unexpected internal edges: {sorted(edges)}")
    unlisted = dependencies - members - ALLOWED_EXTERNAL.get(name, set())
    if unlisted:
        errors.append(f"{name}: third-party dependencies outside the allowlist: {sorted(unlisted)}")
    if name not in SQLITE_OWNERS and dependencies & SQLITE_DEPENDENCIES:
        errors.append(f"{name}: SQLite must be accessed through the owning crates")
    return errors


def normal_graph(nodes):
    return {
        node["id"]: [
            dependency["pkg"]
            for dependency in node["deps"]
            if any(kind["kind"] is None for kind in dependency["dep_kinds"])
        ]
        for node in nodes
    }


def check_closure(root_id, graph, by_id):
    root_name = by_id[root_id]["name"]
    paths = {root_id: [root_name]}
    pending = [root_id]
    errors = []
    while pending:
        parent = pending.pop(0)
        for child in graph.get(parent, []):
            if child in paths:
                continue
            name = by_id[child]["name"]
            paths[child] = paths[parent] + [name]
            pending.append(child)
            if name in BANNED_IN_PURE_CLOSURES:
                errors.append(f"{root_name}: banned transitive dependency {name} ({' -> '.join(paths[child])})")
    return errors


def check_sources(root):
    """Return source and packaging rule violations under a workspace root."""
    return check_production_code(root) + check_package_lists(root)


def check_production_code(root):
    sources = read_sources(root)
    exempt = []
    views = {}
    for relative, text in sources.items():
        if relative.endswith(".sql"):
            views[relative] = ("", strip_sql_comments(text))
            continue
        code, readable = lex_rust(text)
        spans, modules = find_test_modules(code)
        views[relative] = (blank(code, spans), blank(readable, spans))
        for module in modules:
            exempt += module_paths(relative, module)
    return [
        error
        for relative, (code, readable) in views.items()
        if not relative.startswith(tuple(exempt))
        for error in check_file(relative, code, readable)
    ]


def read_sources(root):
    sources = {}
    for top in ("apps", "crates"):
        for path in sorted((root / top).rglob("*")):
            relative = path.relative_to(root)
            if path.suffix not in {".rs", ".sql"} or TEST_DIRECTORIES & set(relative.parts[:-1]):
                continue
            sources[relative.as_posix()] = path.read_text(encoding="utf-8")
    return sources


def check_file(relative, code, readable):
    errors = []
    if not relative.startswith(CLOCK_OWNER):
        errors += report(relative, code, SYSTEM_CLOCK.finditer(code), "outside crates/platform")
    if relative.startswith(tuple(f"crates/{name}/" for name in FLOAT_FREE_CRATES)):
        errors += report(relative, code, FLOAT_TOKEN.finditer(code), "in an exact-arithmetic crate")
    if relative.startswith(EXTERNAL_ADAPTERS):
        errors += report(relative, code, OWNER_ONLY_NAME.finditer(code), "in an external adapter")
    database_clock = DATABASE_CLOCK.finditer(readable)
    if relative.startswith(DATABASE_CLOCK_DDL_OWNER):
        database_clock = (
            match for match in database_clock
            if not readable[: match.start()].upper().rstrip().endswith("DEFAULT")
        )
    return errors + report(relative, readable, database_clock, "reads time from the database")


def report(relative, text, matches, reason):
    return [
        f"{relative}:{text.count(chr(10), 0, match.start()) + 1}: {match.group()} {reason}"
        for match in matches
    ]


def lex_rust(text):
    """Return (code without comments and literals, code without comments)."""
    comments, literals = [], []
    position = 0
    while match := RUST_LEXEME.search(text, position):
        position = match.end()
        if match["block"]:
            position = block_comment_end(text, position)
        (literals if match["literal"] else comments).append((match.start(), position))
    return blank(text, comments + literals), blank(text, comments)


def block_comment_end(text, position):
    depth = 1
    for match in BLOCK_DELIMITER.finditer(text, position):
        depth += 1 if match.group() == "/*" else -1
        if depth == 0:
            return match.end()
    return len(text)


def strip_sql_comments(text):
    comments = [match.span() for match in SQL_COMMENT.finditer(text) if not match["literal"]]
    return blank(text, comments)


def blank(text, spans):
    """Overwrite spans with spaces, keeping offsets and line numbers stable."""
    characters = list(text)
    for start, end in spans:
        characters[start:end] = [char if char == "\n" else " " for char in characters[start:end]]
    return "".join(characters)


def find_test_modules(code):
    """Return inline `#[cfg(test)]` module spans and out-of-line module names."""
    spans, modules = [], []
    for match in TEST_MODULE.finditer(code):
        if match["opener"] == ";":
            modules.append(match["name"])
        elif end := closing_brace_end(code, match.end()):
            spans.append((match.start(), end))
    return spans, modules


def closing_brace_end(code, position):
    depth = 1
    for match in re.compile(r"[{}]").finditer(code, position):
        depth += 1 if match.group() == "{" else -1
        if depth == 0:
            return match.end()
    return None


def module_paths(parent, module):
    directory, _, filename = parent.rpartition("/")
    if filename not in {"lib.rs", "main.rs", "mod.rs"}:
        directory = f"{directory}/{filename.removesuffix('.rs')}"
    return [f"{directory}/{module}.rs", f"{directory}/{module}/"]


def check_package_lists(root):
    errors = []
    for relative in PACKAGE_LISTS:
        path = root / relative
        if not path.is_file():
            errors.append(f"{relative}: package list is missing")
        elif UNPACKAGED in path.read_text(encoding="utf-8"):
            errors.append(f"{relative}: must not package {UNPACKAGED}")
    return errors


def main():
    metadata = read_metadata(ROOT)
    errors = check_metadata(metadata) + check_sources(ROOT)
    if errors:
        raise SystemExit("\n".join(errors))
    count = len(metadata["workspace_members"])
    print(f"Production dependency and source boundaries verified for {count} workspace packages")


if __name__ == "__main__":
    main()
