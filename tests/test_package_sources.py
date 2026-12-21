"""Every file compiled into the workspace must be part of the Flatpak staging."""

from pathlib import Path
import re
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
INCLUDE = re.compile(r"\binclude(?:_str|_bytes)?!\s*\(")
RERUN = re.compile(r'rerun-if-changed=(?P<path>[^"{}\n]+)')
STRING = re.compile(r'\s*"(?P<text>[^"\\]*)"\s*')
MANIFEST_DIR = re.compile(r'\s*env!\s*\(\s*"CARGO_MANIFEST_DIR"\s*\)\s*')
CONCAT = re.compile(r"\s*concat!\s*\((?P<parts>.*)\)\s*", re.DOTALL)


class ComputedIncludeError(Exception):
    """An include path that is not a literal or a concatenation of literals."""


def crate_directory(source):
    for parent in source.parents:
        if (parent / "Cargo.toml").is_file():
            return parent
    return source.parent


def argument_of(text, start):
    """The text between the parentheses opened just before `start`."""
    depth, quoted = 1, False
    for index in range(start, len(text)):
        char = text[index]
        if char == '"':
            quoted = not quoted
        elif not quoted and char == "(":
            depth += 1
        elif not quoted and char == ")":
            depth -= 1
            if depth == 0:
                return text[start:index]
    return text[start:]


def split_parts(parts):
    """Split concat! arguments on commas outside quotes and parentheses."""
    pieces, depth, quoted, current = [], 0, False, ""
    for char in parts:
        if char == '"':
            quoted = not quoted
        elif not quoted and char == "(":
            depth += 1
        elif not quoted and char == ")":
            depth -= 1
        if char == "," and depth == 0 and not quoted:
            pieces.append(current)
            current = ""
        else:
            current += char
    if current.strip():
        pieces.append(current)
    return pieces


def resolve_argument(argument, source):
    """The path named by an include argument, or None when it is computed."""
    literal = STRING.fullmatch(argument)
    if literal:
        return source.parent / literal["text"]
    concat = CONCAT.fullmatch(argument)
    if not concat:
        return None
    base, relative = source.parent, ""
    for index, part in enumerate(split_parts(concat["parts"])):
        if index == 0 and MANIFEST_DIR.fullmatch(part):
            base = crate_directory(source)
            continue
        literal = STRING.fullmatch(part)
        if not literal:
            return None
        relative += literal["text"]
    return base / relative.lstrip("/")


def include_targets(source):
    """The files a Rust source includes; raise ComputedIncludeError on any other path."""
    text = source.read_text(encoding="utf-8")
    targets = []
    for match in INCLUDE.finditer(text):
        line_start = text.rfind("\n", 0, match.start()) + 1
        if text[line_start:match.start()].lstrip().startswith("//"):
            continue
        target = resolve_argument(argument_of(text, match.end()), source)
        if target is None:
            line = text.count("\n", 0, match.start()) + 1
            try:
                shown = source.relative_to(ROOT)
            except ValueError:
                shown = source
            raise ComputedIncludeError(
                f"{shown}:{line}: include path is not a string literal or a concat! of "
                "literals (and env!(\"CARGO_MANIFEST_DIR\")); the Flatpak staging cannot be verified"
            )
        targets.append(target)
    return targets


def build_inputs():
    """Yield (referencing file, input path) for non-test sources under apps/ and crates/."""
    for top in ("apps", "crates"):
        for source in sorted((ROOT / top).rglob("*.rs")):
            parts = source.relative_to(ROOT).parts
            if "tests" in parts or source.name == "tests.rs" or source.name.endswith("_tests.rs"):
                continue
            for target in include_targets(source):
                yield source, target
            if source.name == "build.rs":
                yield source, source
                for match in RERUN.finditer(source.read_text(encoding="utf-8")):
                    yield source, source.parent / match["path"].strip()


@unittest.skipUnless(shutil.which("bash"), "package.sh needs bash")
class PackageSourcesTest(unittest.TestCase):
    def test_fr_15_cjk_font_and_licence_are_staged(self):
        listing = subprocess.check_output(
            ["bash", "scripts/package.sh", "sources"], cwd=ROOT, encoding="utf-8",
        ).splitlines()
        for name in ("NotoSansCJKsc-Regular.otf", "NotoSansCJK-OFL.txt"):
            self.assertIn(f"apps/gui/assets/fonts/{name}", listing)

    def test_build_inputs_are_staged(self):
        listing = subprocess.check_output(
            ["bash", "scripts/package.sh", "sources"], cwd=ROOT, encoding="utf-8",
        )
        staged = {(ROOT / line).resolve() for line in listing.splitlines()}
        missing = []
        for source, target in build_inputs():
            target = target.resolve()
            files = [path for path in target.rglob("*") if path.is_file()] if target.is_dir() else [target]
            missing += [
                f"{source.relative_to(ROOT)} needs {path}" for path in files if path not in staged
            ]
        self.assertEqual(missing, [], "not staged (untracked, or outside the package.sh allowlist)")


class IncludeResolutionTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.crate = Path(self.tmp.name) / "crate"
        (self.crate / "src").mkdir(parents=True)
        (self.crate / "Cargo.toml").write_text("[package]\n", encoding="utf-8")
        self.source = self.crate / "src" / "lib.rs"

    def resolve(self, body):
        self.source.write_text(body, encoding="utf-8")
        return include_targets(self.source)

    def test_manifest_dir_concat_resolves_against_the_crate_directory(self):
        body = 'const X: &str = include_str!(concat!(env!("CARGO_MANIFEST_DIR"), "/x.typ"));\n'
        self.assertEqual(self.resolve(body), [self.crate / "x.typ"])

    def test_concat_of_literals_joins_them_relative_to_the_source(self):
        body = 'const X: &str = include_str!(concat!("a/", "b"));\n'
        self.assertEqual(self.resolve(body), [self.source.parent / "a/b"])

    def test_plain_literal_is_relative_to_the_source(self):
        body = 'const X: &[u8] = include_bytes!("../t/y.json");\n'
        self.assertEqual(self.resolve(body), [self.source.parent / "../t/y.json"])

    def test_computed_path_fails_naming_the_file_and_line(self):
        body = "fn f() {}\n\nconst X: &str = include_str!(path_var);\n"
        with self.assertRaises(ComputedIncludeError) as caught:
            self.resolve(body)
        self.assertIn("lib.rs:3", str(caught.exception))

    def test_concat_with_a_computed_part_fails_naming_the_file_and_line(self):
        body = 'const X: &str = include_str!(concat!(env!("OUT_DIR"), "/x"));\n'
        with self.assertRaises(ComputedIncludeError) as caught:
            self.resolve(body)
        self.assertIn("lib.rs:1", str(caught.exception))

    def test_a_comment_mentioning_an_include_is_not_an_include(self):
        body = '// include_str!(path_var) is explained here\nfn f() {}\n'
        self.assertEqual(self.resolve(body), [])


if __name__ == "__main__":
    unittest.main()
