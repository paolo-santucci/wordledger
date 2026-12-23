"""Self-tests for scripts/ui-sweep.sh: the environment checks (FR-52, EC-47) and
the encoder's dependency promise. Nothing here starts a browser, a display or cargo."""

from pathlib import Path
import os
import shutil
import subprocess
import tempfile
import tomllib
import unittest

ROOT = Path(__file__).resolve().parent.parent
SCRIPT = ROOT / "scripts" / "ui-sweep.sh"
BASH = shutil.which("bash")
PNG_CRATES = {"png", "flate2", "miniz_oxide", "crc32fast", "adler", "adler2", "image"}


class SweepScriptTest(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.root = Path(self.tmp.name)
        self.out = self.root / "out"
        self.fake_bin = self.root / "bin"
        self.fake_bin.mkdir()
        self.icds = self.root / "icd"
        self.icds.mkdir()

    def stub_xvfb(self):
        stub = self.fake_bin / "xvfb-run"
        stub.write_text("#!/bin/sh\nexit 0\n")
        stub.chmod(0o755)

    def run_script(self, *args, path=None, icd_dir=None):
        env = dict(os.environ)
        env.pop("WL_LAVAPIPE_ICD", None)
        env["PATH"] = path if path is not None else f"{self.fake_bin}:{os.environ['PATH']}"
        env["WL_VULKAN_ICD_DIR"] = str(icd_dir or self.icds)
        return subprocess.run(
            [BASH, str(SCRIPT), *args], env=env, capture_output=True, text=True, timeout=60,
        )

    def no_claims(self, out_dir):
        found = list(out_dir.glob("*")) if out_dir.exists() else []
        self.assertEqual([p.name for p in found if p.suffix == ".png" or p.name == "index.md"], [])

    def test_without_xvfb_run_the_script_exits_2_and_names_it(self):
        empty = self.root / "empty"
        empty.mkdir()
        done = self.run_script("--out", str(self.out), path=str(empty))
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertIn("xvfb-run", done.stderr)
        self.no_claims(self.out)

    def test_without_a_lavapipe_driver_the_script_exits_2_and_names_it(self):
        self.stub_xvfb()
        done = self.run_script("--out", str(self.out))
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertIn("Lavapipe", done.stderr)
        self.no_claims(self.out)

    def test_with_an_unwritable_output_directory_the_script_exits_2_and_names_it(self):
        self.stub_xvfb()
        (self.icds / "lvp_icd.x86_64.json").write_text("{}")
        done = self.run_script("--out", "/dev/null/sweep")
        self.assertEqual(done.returncode, 2, done.stderr)
        self.assertIn("output directory", done.stderr)

    def test_an_unknown_option_is_refused(self):
        self.assertEqual(self.run_script("--nope").returncode, 2)

    def test_the_encoder_adds_no_dependency(self):
        lock = tomllib.loads((ROOT / "Cargo.lock").read_text())
        gui = next(p for p in lock["package"] if p["name"] == "wordlegger")
        names = {dep.split(" ")[0] for dep in gui.get("dependencies", [])}
        self.assertEqual(names & PNG_CRATES, set())
        manifest = tomllib.loads((ROOT / "apps/gui/Cargo.toml").read_text())
        self.assertEqual(manifest["features"]["ui-sweep"], [])


if __name__ == "__main__":
    unittest.main()
