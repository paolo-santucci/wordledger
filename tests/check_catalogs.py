"""Verify that the translation catalogs are complete, equivalent and in use.

Stdlib only. The shared catalog and every feature fragment are read in Italian,
English and as .pot template; the GUI sources are scanned for message contexts.
Each rule fails naming the file, the context and the rule:

  missing                 a context absent from one of it, en or the .pot
  missing-file            a fragment present for some languages only
  fuzzy                   a "#, fuzzy" flag
  obsolete                a "#~" entry
  orphan                  a context in the catalogs that no GUI source uses (a
                          "prefix.{}" literal counts as using every "prefix." context)
  empty-italian           an empty Italian msgstr (empty-english for English)
  placeholder-mismatch    {name} sets of msgid and msgstr (plural forms too) differ
  plural-forms            wrong number of msgstr for the Plural-Forms header
  untemplated             a context used in GUI sources and absent from the .pot
  duplicate               a context defined twice
  unregistered-fragment   a fragment on disk the GUI does not load
  no-context, parse-error unreadable or unnamed entries
  job-term              an Italian msgstr that uses a retired term for Job
                        (FR-32; the term is Lavoro, UI canon AM-17)

With --identity [BASELINE] (FR-29; default: the snapshot of commit 22e3d4e in
tests/fixtures/plan-b-baseline):

  identity-changed        a baseline context that is gone and not in
                          REMOVED_CONTEXTS, or whose msgid, msgid_plural or
                          English msgstr differs

An Italian msgstr equal to its English msgid is only listed for the native review.
"""

import argparse
from dataclasses import dataclass, field
import json
from pathlib import Path
import re
import sys

sys.dont_write_bytecode = True  # leave no __pycache__ in the checkout

REPOSITORY = Path(__file__).resolve().parent.parent
LOCALES = "locales"
SHARED = "wordledger"
SOURCE_ROOT = Path("apps/gui/src")
REGISTRATION = SOURCE_ROOT / "i18n" / "mod.rs"
DEFAULT_PLURAL_FORMS = 2
LANGUAGES = ("it", "en", "pot")
IDENTITY_BASELINE = REPOSITORY / "tests/fixtures/plan-b-baseline/catalog-identity.json"
# Baseline contexts that a task removed on purpose.
REMOVED_CONTEXTS = frozenset(
    {"shell.grid.loaded", "help.topic.settings", "settings.preferences.language_note"}
)
CFG_TEST = re.compile(r"#\[cfg\(test\)\]")
RUST_TOKEN = re.compile(r"""//[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])'|[;{}]|\bmod\b""")
DYNAMIC_PREFIX = re.compile(r"((?:[a-z][a-z0-9_]*\.)+)\{[^{}]*\}")
PLACEHOLDER = re.compile(r"\{([^{}]*)\}")
# The five forms of FR-32, whole words only: "incaricato" and "commesso" are other words.
JOB_TERM = re.compile(r"\b(?:incaric(?:o|hi)|commess[ae])\b", re.IGNORECASE)
PLURAL_FORMS = re.compile(r"nplurals\s*=\s*(\d+)")
REGISTERED_FRAGMENT = re.compile(r"fragments/([A-Za-z0-9_]+)\.po")
ESCAPES = {"n": "\n", "t": "\t", "r": "\r", '"': '"', "\\": "\\"}


# --- model -----------------------------------------------------------------

@dataclass
class Entry:
    line: int
    context: str = None
    msgid: str = None
    msgid_plural: str = None
    msgstr: list = field(default_factory=list)
    flags: set = field(default_factory=set)


@dataclass
class PoFile:
    path: str
    entries: list = field(default_factory=list)
    plural_forms: int = DEFAULT_PLURAL_FORMS
    obsolete: list = field(default_factory=list)  # (line, context)
    errors: list = field(default_factory=list)  # (line, reason)


@dataclass
class Finding:
    path: str
    line: int
    rule: str
    context: str
    detail: str = ""
    language: str = ""

    def __str__(self):
        place = "%s:%d" % (self.path, self.line) if self.line else self.path
        text = "%s: %s: %s" % (place, self.rule, self.context)
        return text + (": " + self.detail if self.detail else "")


@dataclass
class Review:
    path: str
    context: str


@dataclass
class Result:
    findings: list
    review_notes: list
    counts: dict


# --- parsing ---------------------------------------------------------------

def unquote(text):
    """The value of one quoted PO string; None when it is not one."""
    text = text.strip()
    if len(text) < 2 or text[0] != '"' or text[-1] != '"':
        return None
    body, out, index = text[1:-1], [], 0
    while index < len(body):
        char = body[index]
        if char == "\\" and index + 1 < len(body):
            out.append(ESCAPES.get(body[index + 1], "\\" + body[index + 1]))
            index += 2
        elif char == '"':
            return None
        else:
            out.append(char)
            index += 1
    return "".join(out)


def placeholders(text):
    return frozenset(PLACEHOLDER.findall(text))


class Reader:
    """Reads one .po or .pot file, keeping flags, obsolete lines and errors."""

    def __init__(self, text, path):
        self.file = PoFile(path)
        self.current = None
        self.target = None  # (list, index) or attribute the next string extends
        self.flags = set()
        self.obsolete_context = None
        self.text = text

    def run(self):
        for number, raw in enumerate(self.text.splitlines(), 1):
            self.line(number, raw.strip())
        self.finish()
        return self.file

    def error(self, number, reason):
        self.file.errors.append((number, reason))

    def finish(self):
        entry, self.current, self.target = self.current, None, None
        if entry is None:
            return
        if entry.context is None and entry.msgid == "":
            forms = PLURAL_FORMS.search(entry.msgstr[0] if entry.msgstr else "")
            if forms:
                self.file.plural_forms = int(forms.group(1))
            return
        self.file.entries.append(entry)

    def obsolete_line(self, number, line):
        body = line[2:].strip()
        if body.startswith("msgctxt "):
            self.obsolete_context = unquote(body[8:]) or ""
        elif body.startswith("msgid "):
            self.file.obsolete.append((number, self.obsolete_context or unquote(body[6:]) or ""))
            self.obsolete_context = None

    def line(self, number, line):
        if line.startswith("#~"):
            self.obsolete_line(number, line)
        elif not line:
            self.finish()
        elif line.startswith("#"):
            if self.current is not None and self.current.msgstr:
                self.finish()
            if line.startswith("#,"):
                self.flags |= {flag.strip() for flag in line[2:].split(",")}
        elif line.startswith('"'):
            self.continuation(number, line)
        else:
            self.keyword(number, line)

    def start(self, number):
        if self.current is None:
            self.current = Entry(number, flags=self.flags)
            self.flags = set()

    def keyword(self, number, line):
        word, _, rest = line.partition(" ")
        value = unquote(rest)
        if value is None:
            return self.error(number, "a keyword without a quoted string")
        starts_entry = word in ("msgctxt", "msgid")
        if starts_entry and self.current is not None and (
            self.current.msgstr or (word == "msgctxt" and self.current.msgid is not None)
        ):
            self.finish()
        self.start(number)
        entry = self.current
        if word == "msgctxt":
            entry.context, self.target = value, "context"
        elif word == "msgid":
            entry.msgid, self.target = value, "msgid"
        elif word == "msgid_plural":
            entry.msgid_plural, self.target = value, "plural"
        elif word == "msgstr":
            entry.msgstr, self.target = [value], 0
        elif word.startswith("msgstr[") and word.endswith("]") and word[7:-1].isdigit():
            entry.msgstr.append(value)
            self.target = len(entry.msgstr) - 1
        else:
            self.error(number, "unknown keyword " + word)

    def continuation(self, number, line):
        value = unquote(line)
        entry = self.current
        if value is None or entry is None or self.target is None:
            return self.error(number, "a string without a keyword")
        if isinstance(self.target, int):
            entry.msgstr[self.target] += value
        elif self.target == "context":
            entry.context += value
        elif self.target == "msgid":
            entry.msgid += value
        else:
            entry.msgid_plural += value


def parse_po(text, path):
    return Reader(text, path).run()


# --- loading the tree --------------------------------------------------------

def relative(root, path):
    return path.relative_to(root).as_posix()


def catalog_paths(root):
    """{set name: {language: Path or None}}; the shared catalog and each fragment."""
    locales = root / LOCALES
    shared = {
        "it": locales / "it/LC_MESSAGES/wordledger.po",
        "en": locales / "en/LC_MESSAGES/wordledger.po",
        "pot": locales / "wordledger.pot",
    }
    sets = {SHARED: shared}
    directories = {
        "it": (locales / "it/LC_MESSAGES/fragments", ".po"),
        "en": (locales / "en/LC_MESSAGES/fragments", ".po"),
        "pot": (locales / "fragments", ".pot"),
    }
    names = set()
    for directory, suffix in directories.values():
        if directory.is_dir():
            names |= {p.name[: -len(suffix)] for p in directory.glob("*" + suffix)}
    for name in sorted(names):
        sets[name] = {
            language: directory / (name + suffix)
            for language, (directory, suffix) in directories.items()
        }
    return sets


def production_code(source):
    """The source without its test-only items (`#[cfg(test)]`)."""
    kept, position = [], 0
    for marker in CFG_TEST.finditer(source):
        if marker.start() < position:
            continue
        kept.append(source[position:marker.start()])
        position = test_item_end(source, marker.end())
    kept.append(source[position:])
    return "".join(kept)


def test_item_end(source, start):
    """Where the item after a `#[cfg(test)]` ends; an inline module ends the file."""
    depth, is_module = 0, False
    for token in RUST_TOKEN.finditer(source, start):
        text = token.group()
        if text == "mod" and depth == 0:
            is_module = True
        elif text == ";" and depth == 0:
            return token.end()
        elif text == "{":
            if is_module and depth == 0:
                return len(source)
            depth += 1
        elif text == "}":
            depth -= 1
            if depth == 0:
                return token.end()
    return len(source)


def used_contexts(root):
    """{context or dynamic prefix: (path, line)} of the dotted literals of GUI production code."""
    used = {}
    for path in sorted((root / SOURCE_ROOT).rglob("*.rs")):
        if path.name.endswith("_tests.rs"):
            continue
        source = path.read_text(encoding="utf-8", errors="replace")
        production = production_code(source)
        line = 1
        for piece in production.split('"'):
            if is_context(piece) or DYNAMIC_PREFIX.fullmatch(piece):
                used.setdefault(piece, (relative(root, path), line))
            line += piece.count("\n")
    return used


def is_context(text):
    """Dotted lower-case names, the only shape a context has (not a file name)."""
    return "." in text and not text.endswith(".rs") and all(
        re.fullmatch(r"[a-z][a-z0-9_]*", part) for part in text.split(".")
    )


def registered_fragments(root):
    path = root / REGISTRATION
    if not path.is_file():
        return None
    return set(REGISTERED_FRAGMENT.findall(path.read_text(encoding="utf-8")))


# --- rules -------------------------------------------------------------------

class Gate:
    def __init__(self, root):
        self.root = root
        self.findings = []
        self.review_notes = []
        self.files = {}  # (set, language) -> PoFile
        self.definitions = {}  # context -> {set names}

    def add(self, file, line, rule, context, detail="", language=""):
        path = file if isinstance(file, str) else file.path
        self.findings.append(Finding(path, line, rule, context, detail, language))

    def load(self, sets):
        for name, paths in sets.items():
            for language, path in paths.items():
                if path is None or not path.is_file():
                    shown = relative(self.root, path) if path else name
                    self.add(shown, 0, "missing-file", name, "no %s catalog" % language, language)
                    continue
                po = parse_po(path.read_text(encoding="utf-8"), relative(self.root, path))
                self.files[(name, language)] = po
                for line, reason in po.errors:
                    self.add(po, line, "parse-error", name, reason, language)

    def contexts(self, name, language):
        po = self.files.get((name, language))
        return {e.context: e for e in po.entries if e.context} if po else {}

    def check_file_rules(self, name, language):
        po = self.files.get((name, language))
        if po is None:
            return
        seen = set()
        for line, context in po.obsolete:
            self.add(po, line, "obsolete", context, "", language)
        for entry in po.entries:
            if entry.context is None:
                self.add(po, entry.line, "no-context", entry.msgid or "", "entry without msgctxt", language)
                continue
            if entry.context in seen:
                self.add(po, entry.line, "duplicate", entry.context, "defined twice in the file", language)
            seen.add(entry.context)
            if "fuzzy" in entry.flags:
                self.add(po, entry.line, "fuzzy", entry.context, "", language)
            self.check_forms(po, entry, language)
            if language != "pot":
                self.check_translation(po, entry, language)

    def check_forms(self, po, entry, language):
        wanted = po.plural_forms if entry.msgid_plural is not None else 1
        if len(entry.msgstr) != wanted:
            self.add(
                po, entry.line, "plural-forms", entry.context,
                "%d msgstr, %d required" % (len(entry.msgstr), wanted), language,
            )

    def check_translation(self, po, entry, language):
        expected = placeholders(entry.msgid or "")
        if entry.msgid_plural is not None and placeholders(entry.msgid_plural) != expected:
            self.add(po, entry.line, "placeholder-mismatch", entry.context, "msgid and msgid_plural differ", language)
        if language == "it":
            found = sorted({m.group() for form in entry.msgstr for m in JOB_TERM.finditer(form)})
            if found:
                self.add(po, entry.line, "job-term", entry.context,
                         "%s: the term for Job is Lavoro" % ", ".join(found), language)
        for form in entry.msgstr:
            if form == "":
                rule = "empty-italian" if language == "it" else "empty-english"
                self.add(po, entry.line, rule, entry.context, "", language)
            elif placeholders(form) != expected:
                detail = "msgid has %s, msgstr has %s" % (
                    sorted(expected), sorted(placeholders(form)))
                self.add(po, entry.line, "placeholder-mismatch", entry.context, detail, language)

    def check_set(self, name):
        by_language = {lang: self.contexts(name, lang) for lang in LANGUAGES}
        union = set().union(*by_language.values())
        for context in sorted(union):
            self.definitions.setdefault(context, set()).add(name)
            for language in LANGUAGES:
                if (name, language) in self.files and context not in by_language[language]:
                    po = self.files[(name, language)]
                    present = ",".join(l for l in LANGUAGES if context in by_language[l])
                    self.add(po, 0, "missing", context, "only in " + present, language)
        for context, italian in by_language["it"].items():
            english = by_language["en"].get(context)
            if english and italian.msgstr and italian.msgstr == english.msgstr \
                    and all(italian.msgstr):
                self.review_notes.append(Review(self.files[(name, "it")].path, context))

    def check_unique_definitions(self):
        for context, names in sorted(self.definitions.items()):
            if len(names) > 1:
                self.add(self.pot_path(sorted(names)[0]), 0, "duplicate", context,
                         "in more than one fragment: " + ", ".join(sorted(names)))

    def pot_path(self, name):
        po = self.files.get((name, "pot"))
        return po.path if po else name

    def check_code(self, used, templated):
        prefixes = {m.group(1) for c in used if (m := DYNAMIC_PREFIX.fullmatch(c))}
        for context, (path, line) in sorted(used.items()):
            if context not in templated and not DYNAMIC_PREFIX.fullmatch(context):
                self.add(path, line, "untemplated", context, "used in code, absent from the .pot")
        for name in sorted({n for n, _ in self.files}):
            for context in sorted(self.contexts(name, "pot")):
                if context not in used and not context.startswith(tuple(prefixes)):
                    self.add(self.pot_path(name), 0, "orphan", context, "no GUI source uses it")

    def check_registration(self, names):
        registered = registered_fragments(self.root)
        if registered is None:
            self.add(str(REGISTRATION), 0, "unregistered-fragment", "-", "registration file missing")
            return
        for name in sorted(names - {SHARED} - registered):
            self.add(str(REGISTRATION), 0, "unregistered-fragment", name,
                     "fragment on disk is not loaded by the GUI")


# --- identity against a baseline --------------------------------------------

def identity_fields(entry, language):
    """What must not change; msgstr is compared in English only."""
    fields = {"msgid": entry.msgid, "msgid_plural": entry.msgid_plural}
    if language == "en":
        fields["msgstr"] = entry.msgstr
    return fields


def language_entries(root, language):
    """{context: (path, entry)} over the shared catalog and every fragment."""
    entries = {}
    for paths in catalog_paths(root).values():
        path = paths[language]
        if path is None or not path.is_file():
            continue
        shown = relative(root, path)
        for entry in parse_po(path.read_text(encoding="utf-8"), shown).entries:
            if entry.context:
                entries[entry.context] = (shown, entry)
    return entries


def identity_snapshot(root):
    """{context: set name, msgid, msgid_plural, English msgstr} of a tree."""
    root = Path(root)
    english = language_entries(root, "en")
    sets = {relative(root, paths["en"]): name
            for name, paths in catalog_paths(root).items() if paths["en"]}
    return {
        context: {"set": sets[path], **identity_fields(entry, "en")}
        for context, (path, entry) in sorted(english.items())
    }


def identity_findings(root, baseline, removed=REMOVED_CONTEXTS):
    root = Path(root)
    contexts = json.loads(Path(baseline).read_text(encoding="utf-8"))["contexts"]
    sets = catalog_paths(root)
    findings = []
    for language in LANGUAGES:
        entries = language_entries(root, language)
        for context, expected in contexts.items():
            if context in entries:
                path, entry = entries[context]
                changed = [key for key, value in identity_fields(entry, language).items()
                           if value != expected[key]]
                if changed:
                    findings.append(Finding(
                        path, entry.line, "identity-changed", context,
                        ", ".join(changed) + " differs from the baseline", language))
            elif context not in removed:
                path = sets.get(expected["set"], {}).get(language)
                findings.append(Finding(
                    relative(root, path) if path else expected["set"], 0,
                    "identity-changed", context, "removed and not listed", language))
    return findings


def check(root, identity=None):
    root = Path(root)
    gate = Gate(root)
    sets = catalog_paths(root)
    gate.load(sets)
    for name in sets:
        for language in LANGUAGES:
            gate.check_file_rules(name, language)
        gate.check_set(name)
    gate.check_unique_definitions()
    used = used_contexts(root)
    templated = {c for name in sets for c in gate.contexts(name, "pot")}
    gate.check_code(used, templated)
    gate.check_registration(set(sets))
    if identity:
        gate.findings += identity_findings(root, identity)
    counts = {
        "fragments": len(sets) - 1,
        "files": len(gate.files),
        "contexts": len(gate.definitions),
        "plural": sum(
            1 for (name, lang), po in gate.files.items() if lang == "pot"
            for e in po.entries if e.msgid_plural is not None
        ),
        "used in code": len(used),
        "dynamic prefixes": sum(1 for c in used if DYNAMIC_PREFIX.fullmatch(c)),
        "identical it/en (review)": len(gate.review_notes),
        "findings": len(gate.findings),
    }
    return Result(gate.findings, gate.review_notes, counts)


# --- reporting ---------------------------------------------------------------

def render(result):
    lines = [str(finding) for finding in result.findings]
    lines += ["review: %s: %s: Italian equals English" % (n.path, n.context) for n in result.review_notes]
    lines.append("native Italian review: pending")
    lines += ["%s: %d" % item for item in result.counts.items()]
    lines.append("catalog gate: " + ("FAIL" if result.findings else "PASS"))
    return "\n".join(lines) + "\n"


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--root", type=Path, default=REPOSITORY)
    parser.add_argument("--report", type=Path, help="also write the output to this file")
    parser.add_argument("--identity", type=Path, nargs="?", const=IDENTITY_BASELINE,
                        help="also compare with a catalog identity baseline")
    arguments = parser.parse_args(argv)
    text = render(check(arguments.root, arguments.identity))
    sys.stdout.write(text)
    if arguments.report:
        arguments.report.write_text(text, encoding="utf-8")
    return 1 if "catalog gate: FAIL" in text else 0


if __name__ == "__main__":
    sys.exit(main())
