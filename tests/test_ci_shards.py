"""The CI test shares cover every integration target once (scripts/ci/test_shards.py)."""

from pathlib import Path
import importlib.util
import unittest

SCRIPT = Path(__file__).resolve().parents[1] / "scripts/ci/test_shards.py"
spec = importlib.util.spec_from_file_location("test_shards", SCRIPT)
shards = importlib.util.module_from_spec(spec)
spec.loader.exec_module(shards)

TARGETS = [
    ("wl-backend-local", "mode_matrix"),
    ("wl-backend-local", "m4_invariants"),
    ("wl-backend-local", "concurrency_m4"),
    ("wl-backend-local", "access_m3"),
    ("wl-backend-local", "recovery"),
    ("wordledger-cli", "proposals"),
]


class Shares(unittest.TestCase):
    def test_every_target_is_in_exactly_one_share(self):
        core, heavy = shards.split(TARGETS)
        everything = list(core) + [pair for pairs in heavy.values() for pair in pairs]
        self.assertEqual(sorted(everything), sorted(TARGETS))
        self.assertEqual(len(everything), len(set(everything)))

    def test_a_heavy_target_that_vanished_fails_the_run(self):
        with self.assertRaises(SystemExit):
            shards.split([("wl-backend-local", "recovery")])

    def test_core_runs_the_unit_and_doc_tests_and_the_light_targets(self):
        commands = shards.commands("core", TARGETS)
        flat = [" ".join(command) for command in commands]
        self.assertEqual(flat[0], "cargo build --locked --workspace --bins")
        self.assertTrue(any("--workspace --lib --bins" in line for line in flat))
        self.assertTrue(any("--workspace --doc" in line for line in flat))
        light = flat[-1]
        self.assertIn("-p wl-backend-local --test recovery", light)
        self.assertIn("-p wordledger-cli --test proposals", light)
        self.assertNotIn("mode_matrix", light)

    def test_each_heavy_share_runs_only_its_targets(self):
        build, command = shards.commands("heavy-a", TARGETS)
        self.assertEqual(build[:2], ["cargo", "build"])
        self.assertEqual(command[-4:], ["-p", "wl-backend-local", "--test", "mode_matrix"])


if __name__ == "__main__":
    unittest.main()
