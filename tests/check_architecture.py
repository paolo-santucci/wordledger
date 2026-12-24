"""Verify production dependency and source boundaries on either native CI host."""

import json
from pathlib import Path
import hashlib
import re
import subprocess


ROOT = Path(__file__).resolve().parents[1]
EXPECTED_INTERNAL = {
    "wordledger": {"wl-backend-api", "wl-backend-local", "wl-design-system"},
    "wordledger-cli": {"wl-backend-api", "wl-backend-local"},
    "wordledger-mcp": {"wl-backend-api", "wl-backend-local"},
    "wordledger-diagnostics": {"wl-backend-api", "wl-backend-local"},
    "wordledger-render-worker": {"wl-documents"},
    "wl-application": {"wl-backend-api", "wl-domain"},
    "wl-authorization": {"wl-backend-api", "wl-domain"},
    "wl-backend-api": {"wl-domain"},
    "wl-backend-local": {
        "wl-application", "wl-authorization", "wl-backend-api",
        "wl-backup", "wl-documents", "wl-domain", "wl-fixtures", "wl-migration", "wl-persistence",
        "wl-platform", "wl-tabular",
    },
    "wl-backup": {"wl-application", "wl-backend-api", "wl-domain"},
    "wl-design-system": set(),
    "wl-documents": set(),
    "wl-domain": set(),
    "wl-fixtures": {"wl-domain"},
    "wl-migration": {"wl-application", "wl-backend-api", "wl-domain", "wl-tabular"},
    "wl-persistence": {"wl-application", "wl-backend-api", "wl-domain", "wl-tabular"},
    "wl-platform": {"wl-application", "wl-backend-api", "wl-domain"},
    "wl-tabular": set(),
}
# The platforms the product ships on, and the only ones whose crates an offline
# build environment holds.
SUPPORTED_TARGETS = ("x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc")
SQLITE_OWNERS = {"wl-authorization", "wl-persistence"}
SQLITE_DEPENDENCIES = {"rusqlite", "libsqlite3-sys", "sqlx", "sqlite"}


ALLOWED_EXTERNAL = {
    "wordledger": {"eframe", "wgpu", "zbus"},
    "wordledger-cli": {"clap", "serde_json"},
    "wordledger-diagnostics": {"clap", "serde_json"},
    "wordledger-mcp": {"anyhow", "rmcp", "serde_json", "tokio"},
    "wordledger-render-worker": {
        "libc", "serde_json", "typst", "typst-assets", "typst-pdf", "typst-render", "windows-sys",
    },
    "wl-application": {"pulldown-cmark", "serde_json"},
    "wl-authorization": {"rusqlite"},
    "wl-backend-local": {"serde_json"},
    "wl-backend-api": {"serde", "thiserror"},
    "wl-backup": {"age", "serde", "serde_json", "sha2", "zip"},
    "wl-documents": {"serde", "serde_json", "sha2", "typst-syntax", "zip"},
    "wl-domain": {"rust_decimal", "serde", "unicode-normalization"},
    "wl-migration": {"serde", "serde_json", "sha2"},
    "wl-fixtures": {"serde", "serde_json", "sha2"},
    "wl-persistence": {"csv", "rusqlite", "serde", "serde_json", "sha2"},
    "wl-platform": {"directories", "getrandom", "libc", "sha2", "windows-sys", "zbus"},
    "wl-tabular": {"csv", "quick-xml", "zip"},
}
PURE_CRATES = ("wl-domain", "wl-backend-api", "wl-application", "wl-fixtures")
BANNED_IN_PURE_CLOSURES = {
    "age", "clap", "directories", "eframe", "egui", "libsqlite3-sys", "rmcp",
    "rusqlite", "tokio", "typst", "wgpu", "winit", "zip",
}
# FR-12: the GUI, the CLI and MCP render nothing themselves. Their closures hold
# no Typst compiler crate and no WebAssembly engine; only the render worker does.
COMPILER_FREE_CRATES = ("wordledger", "wordledger-cli", "wordledger-mcp")
# The parser (template highlighting, manifests) and its two helpers are not a
# compiler: they cannot evaluate, lay out or export a document.
TYPST_PARSER_CRATES = {"typst-syntax", "typst-timing", "typst-utils"}
COMPILER_CRATE = re.compile(r"^(?:typst(?:-[a-z0-9-]+)?|wasmi(?:[-_][a-z0-9_-]+)?)$")
# AD-09, NFR-M5-05: the render worker has no persistence and no network edge.
WORKER_CRATE = "wordledger-render-worker"
BANNED_IN_WORKER_CLOSURE = {
    "h2", "hyper", "libsqlite3-sys", "mio", "native-tls", "openssl", "reqwest",
    "rusqlite", "rustls", "socket2", "tokio", "ureq",
}
# AD-46, NFR-M6-16: nothing the product links opens a network connection. The render
# worker has its own, stricter ban above; tokio is allowed only for the MCP stdio transport.
NETWORK_CRATES = {
    "h2", "hyper", "native-tls", "openssl", "reqwest", "rustls", "socket2", "ureq",
}
MCP_CRATE = "wordledger-mcp"
# tokio lists socket2 as a dependency of its own (its `net` support). The MCP server uses
# the stdio transport only, so tokio's own dependencies are not walked from the MCP closure;
# the offline session test (unshare -n) is the behavioural guard for that edge.
MCP_OPAQUE = ("tokio",)
INVENTORY = "docs/traceability/licence-inventory.md"
INVENTORY_CRATES_HEADING = "## Crates linked into the render worker"
INVENTORY_ADDED_HEADING = "## Crates added by M6 outside the render worker"
# The M6 crates whose third-party closure the added-crates table must cover (AD-46).
INVENTORY_ADDED_ROOTS = ("wl-application", "wl-tabular", "wl-migration")
INVENTORY_FONTS_HEADING = "## Fonts"
INVENTORY_ASSETS_HEADING = "## Assets"
INVENTORY_DESKTOP_FONTS_HEADING = "## Fonts bundled in the desktop app"
CJK_FONT = "apps/gui/assets/fonts/NotoSansCJKsc-Regular.otf"
CJK_LICENCE_FILE = "apps/gui/assets/fonts/NotoSansCJK-OFL.txt"
CJK_RELEASE_URL = "https://github.com/notofonts/noto-cjk/releases/download/"
SAMPLE_SOURCE = "crates/backend-local/tests/support/samples/mod.rs"
# A placeholder that leaves an operation out of the mode matrix without a reason.
SAMPLE_PLACEHOLDER = re.compile(r"m5_pending|has no sample yet")
SAMPLE_EXEMPTIONS = re.compile(
    r"pub const EXEMPT:\s*&\[\(OperationId,\s*Exemption\)\]\s*=\s*&\[(?P<body>.*?)\n\];",
    re.DOTALL)
SAMPLE_EXEMPTION_ENTRY = re.compile(
    r"\(\s*OperationId::\w+,\s*exempt\(ExemptionReason::\w+\),?\s*\)")
TEST_DIRECTORIES = {"tests", "benches", "examples", "target"}
FLOAT_FREE_CRATES = (
    "domain", "application", "backend-api", "fixtures", "persistence", "backup",
)
EXTERNAL_ADAPTERS = ("apps/cli/", "apps/mcp/")
CLOCK_OWNER = "crates/platform/"
DATABASE_CLOCK_DDL_OWNER = "crates/authorization/"
PACKAGE_LISTS = (
    "scripts/package.sh",
    "packaging/flatpak/com.paolosantucci.WordLedger.json",
    "packaging/windows/wordledger.iss",
)
UNPACKAGED = "wordledger-diagnostics"

# AD-35: the graphical interface owns user-facing text, so these crates carry none.
SENTENCE_FREE_CRATES = ("crates/domain/src/", "crates/persistence/src/")
SENTENCE_LITERAL = re.compile(r"^[A-Z][a-z]+ [a-z]")
# Path prefix -> why the text there is data, not interface text. An entry without a reason fails.
SENTENCE_ALLOWLIST = {
    "crates/persistence/src/dictionary/": (
        "bilingual data dictionary stored in the dataset so it can be read without the "
        "application (source-independent recovery); it describes schema columns, not screens"
    ),
    "crates/domain/src/files/defaults.rs": (
        "seed names of the default sub-folders, created once in the chosen language and "
        "stored as folder names that a later language change never renames"
    ),
}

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
        name = by_id[key]["name"]
        for roots, banned, reason in CLOSURE_RULES:
            if name in roots:
                errors += check_closure(key, graph, by_id, banned, reason)
        if name != WORKER_CRATE:
            errors += check_closure(
                key, graph, by_id, NETWORK_CRATES.__contains__, NETWORK_REASON,
                opaque=MCP_OPAQUE if name == MCP_CRATE else ())
            if name != MCP_CRATE:
                errors += check_closure(key, graph, by_id, "tokio".__eq__, TOKIO_REASON)
    return errors


def is_compiler_crate(name):
    return COMPILER_CRATE.match(name) is not None and name not in TYPST_PARSER_CRATES


NETWORK_REASON = " (no network crate in a product closure)"
TOKIO_REASON = " (tokio only in the MCP closure)"
CLOSURE_RULES = (
    (PURE_CRATES, BANNED_IN_PURE_CLOSURES.__contains__, ""),
    (COMPILER_FREE_CRATES, is_compiler_crate, " (no compiler outside the render worker)"),
    ((WORKER_CRATE,), BANNED_IN_WORKER_CLOSURE.__contains__, " (no persistence or network in the render worker)"),
)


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


def check_closure(root_id, graph, by_id, is_banned, reason="", opaque=()):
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
            if name not in opaque:
                pending.append(child)
            if is_banned(name):
                chain = " -> ".join(paths[child])
                errors.append(f"{root_name}: banned transitive dependency {name} ({chain}){reason}")
    return errors


def check_licence_inventory(metadata, text):
    """Return the differences between the render worker's third-party crates and the inventory."""
    by_id = {package["id"]: package for package in metadata["packages"]}
    members = {by_id[key]["name"] for key in metadata["workspace_members"]}
    graph = normal_graph(metadata["resolve"]["nodes"])
    start = next(key for key in metadata["workspace_members"] if by_id[key]["name"] == WORKER_CRATE)
    linked = {}
    for key in reachable(start, graph):
        package = by_id[key]
        if package["name"] not in members:
            linked[(package["name"], package.get("version", "?"))] = package.get("license")
    errors = compare_crates(linked, text, INVENTORY_CRATES_HEADING, "the render worker")
    added = added_crates(metadata, by_id, members, graph, linked)
    errors += compare_crates(added, text, INVENTORY_ADDED_HEADING, "the M6 crates")
    for heading, kind in ((INVENTORY_FONTS_HEADING, "font"), (INVENTORY_ASSETS_HEADING, "asset")):
        for cells in inventory_rows(text, heading, errors):
            if cells[2] in ("", "-"):
                errors.append(f"{INVENTORY}: {kind} {cells[0]} has no licence")
    return errors


def check_desktop_fonts(root, text):
    """The CJK face of the desktop app is inventoried, licensed and unchanged (FR-15)."""
    errors = [
        f"{relative}: bundled font asset is missing"
        for relative in (CJK_FONT, CJK_LICENCE_FILE)
        if not (root / relative).is_file()
    ]
    rows = inventory_rows(text, INVENTORY_DESKTOP_FONTS_HEADING, errors)
    row = next((cells for cells in rows if CJK_FONT in cells[1]), None)
    if row is None:
        return errors + [f"{INVENTORY}: {CJK_FONT} is not inventoried"]
    _, _, licence, source = row[:4]
    if not licence.startswith("OFL-1.1"):
        errors.append(f"{INVENTORY}: {CJK_FONT} must be listed as OFL-1.1")
    if CJK_RELEASE_URL not in source:
        errors.append(f"{INVENTORY}: {CJK_FONT} names no release asset URL")
    font = root / CJK_FONT
    if font.is_file() and hashlib.sha256(font.read_bytes()).hexdigest() not in source:
        errors.append(f"{INVENTORY}: the SHA-256 of {CJK_FONT} differs from the committed file")
    return errors


def compare_crates(linked, text, heading, owner):
    """Return the differences between `linked` and the crate table under `heading`."""
    errors = []
    listed = {}
    for cells in inventory_rows(text, heading, errors):
        listed[(cells[0], cells[1])] = cells[2]
    for (name, version), licence in sorted(linked.items()):
        if licence is None:
            errors.append(f"{INVENTORY}: {name} {version} declares no licence in Cargo metadata")
        elif (name, version) not in listed:
            errors.append(f"{INVENTORY}: {name} {version} ({licence}) is not inventoried")
        elif listed[(name, version)] != licence:
            errors.append(f"{INVENTORY}: {name} {version} is {licence} in Cargo metadata, {listed[(name, version)]} here")
    errors += [
        f"{INVENTORY}: {name} {version} is listed but {owner} no longer links it"
        for name, version in sorted(set(listed) - set(linked))
    ]
    return errors


def added_crates(metadata, by_id, members, graph, worker_linked):
    """Third-party crates of the M6 crates' closures that the render worker does not link."""
    added = {}
    for key in metadata["workspace_members"]:
        if by_id[key]["name"] not in INVENTORY_ADDED_ROOTS:
            continue
        for reached in reachable(key, graph):
            package = by_id[reached]
            identity = (package["name"], package.get("version", "?"))
            if package["name"] not in members and identity not in worker_linked:
                added[identity] = package.get("license")
    return added


def reachable(start, graph):
    seen, pending = {start}, [start]
    while pending:
        for child in graph.get(pending.pop(), []):
            if child not in seen:
                seen.add(child)
                pending.append(child)
    return seen


def inventory_rows(text, heading, errors):
    """Return the body rows of the first pipe table under `heading` as cell lists."""
    lines = [line.strip() for line in text.splitlines()]
    if heading not in lines:
        errors.append(f"{INVENTORY}: section '{heading}' not found")
        return []
    table = []
    for line in lines[lines.index(heading) + 1:]:
        if line.startswith("|"):
            table.append([cell.strip() for cell in line.strip("|").split("|")])
        elif table or line.startswith("#"):
            break
    return [cells for cells in table[2:] if len(cells) >= 3]


def check_conformance_samples(root):
    """Every registry operation has a sample or a typed, explicit exemption.

    The Rust match over the operations has no wildcard, so a new operation does
    not compile without an arm. This check keeps that arm from being a silent
    placeholder: no pending list, and each exemption names its reason.
    """
    path = root / SAMPLE_SOURCE
    if not path.is_file():
        return [f"{SAMPLE_SOURCE}: missing"]
    # The samples are split by family over the files of the module directory.
    text = "\n".join(
        source.read_text(encoding="utf-8") for source in sorted(path.parent.glob("*.rs")))
    errors = []
    if SAMPLE_PLACEHOLDER.search(text):
        errors.append(
            f"{SAMPLE_SOURCE}: an operation is left with a placeholder; add a sample or a "
            "typed exemption with its reason")
    found = SAMPLE_EXEMPTIONS.search(text)
    if found is None:
        return errors + [f"{SAMPLE_SOURCE}: cannot find the typed exemption table"]
    # rustfmt may wrap an entry over several lines.
    rest = SAMPLE_EXEMPTION_ENTRY.sub("", found["body"]).replace(",", "").strip()
    if rest:
        errors.append(f"{SAMPLE_SOURCE}: an exemption must be (OperationId::X, "
                      f"Exemption::Y), not: {' '.join(rest.split())}")
    return errors


def check_sources(root):
    """Return source and packaging rule violations under a workspace root."""
    return check_production_code(root) + check_package_lists(root) + check_sentence_allowlist()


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
    if relative.startswith(SENTENCE_FREE_CRATES) and not allowlisted_sentences(relative):
        errors += check_sentences(relative, readable)
    database_clock = DATABASE_CLOCK.finditer(readable)
    if relative.startswith(DATABASE_CLOCK_DDL_OWNER):
        database_clock = (
            match for match in database_clock
            if not readable[: match.start()].upper().rstrip().endswith("DEFAULT")
        )
    return errors + report(relative, readable, database_clock, "reads time from the database")


def allowlisted_sentences(relative):
    return any(relative.startswith(prefix) and reason.strip() for prefix, reason in SENTENCE_ALLOWLIST.items())


def check_sentence_allowlist():
    return [
        f"{prefix}: sentence allowlist entry has no reason"
        for prefix, reason in SENTENCE_ALLOWLIST.items()
        if not reason.strip()
    ]


def check_sentences(relative, readable):
    """Report sentence-like string literals that no allowlist entry explains."""
    errors = []
    for match in RUST_LEXEME.finditer(readable):
        if not match["literal"]:
            continue
        text = match.group()
        content = text[text.find('"') + 1 : text.rfind('"')] if '"' in text else ""
        if not SENTENCE_LITERAL.match(content):
            continue
        line = readable.count("\n", 0, match.start()) + 1
        errors.append(f"{relative}:{line}: \"{content}\" is a user-facing sentence outside the graphical interface")
    return errors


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
    inventory = (ROOT / INVENTORY).read_text(encoding="utf-8")
    errors = (
        check_metadata(metadata) + check_sources(ROOT)
        + check_licence_inventory(metadata, inventory) + check_conformance_samples(ROOT)
        + check_desktop_fonts(ROOT, inventory)
    )
    if errors:
        raise SystemExit("\n".join(errors))
    count = len(metadata["workspace_members"])
    print(f"Production dependency and source boundaries verified for {count} workspace packages")


if __name__ == "__main__":
    main()
