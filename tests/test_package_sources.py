"""Every file compiled into the workspace must be part of the Flatpak staging."""

from pathlib import Path
import re
import shutil
import subprocess
import unittest


ROOT = Path(__file__).resolve().parents[1]
INCLUDE = re.compile(r'\binclude(?:_str|_bytes)?!\s*\(\s*(?:"(?P<path>[^"]+)")?')
RERUN = re.compile(r'rerun-if-changed=(?P<path>[^"{}\n]+)')


def build_inputs():
    """Yield (referencing file, input path) for non-test sources under apps/ and crates/."""
    for top in ("apps", "crates"):
        for source in sorted((ROOT / top).rglob("*.rs")):
            parts = source.relative_to(ROOT).parts
            if "tests" in parts or source.name == "tests.rs" or source.name.endswith("_tests.rs"):
                continue
            text = source.read_text(encoding="utf-8")
            for match in INCLUDE.finditer(text):
                # A computed path cannot be verified, so it is reported as missing.
                yield source, source.parent / (match["path"] or "<computed include path>")
            if source.name == "build.rs":
                yield source, source
                for match in RERUN.finditer(text):
                    yield source, source.parent / match["path"].strip()


@unittest.skipUnless(shutil.which("bash"), "package.sh needs bash")
class PackageSourcesTest(unittest.TestCase):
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


if __name__ == "__main__":
    unittest.main()
