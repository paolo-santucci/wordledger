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
    ("wl-backend-local", "m4_atomicity"),
    ("wl-backend-local", "m5_files"),
    ("wl-backend-local", "m5_mc02"),
    ("wl-backend-local", "m6_list_query_invoices"),
    ("wl-documents", "package"),
    ("wl-persistence", "finance_cash"),
    ("wl-persistence", "records"),
    ("wordledger-render-worker", "boundary"),
    ("wordledger-cli", "proposals"),
]


class Shares(unittest.TestCase):
    def test_every_target_is_in_exactly_one_share(self):
        shares = shards.split(TARGETS)
        everything = [pair for pairs in shares.values() for pair in pairs]
        self.assertEqual(sorted(everything), sorted(TARGETS))
        self.assertEqual(len(everything), len(set(everything)))

    def test_targets_of_one_name_stay_in_one_share(self):
        shares = shards.split(TARGETS + [("wl-documents", "records")])
        self.assertIn(("wl-documents", "records"), shares["unit"])
        self.assertNotIn("records", [name for _, name in shares["core"]])

    def test_a_named_target_that_vanished_fails_the_run(self):
        with self.assertRaises(SystemExit):
            shards.split([("wl-backend-local", "recovery")])

    def test_the_unit_and_doc_tests_of_every_crate_run_once(self):
        flat = {
            share: [" ".join(command) for command in shards.commands(share, TARGETS)]
            for share in shards.SHARES
        }
        for lines in flat.values():
            self.assertEqual(lines[0], "cargo build --locked --workspace --bins")
        self.assertIn(
            "cargo test --locked --no-fail-fast --workspace --exclude wl-backend-local --lib --bins",
            flat["unit"],
        )
        self.assertIn("cargo test --locked --no-fail-fast --workspace --doc", flat["unit"])
        self.assertIn(
            "cargo test --locked --no-fail-fast -p wl-backend-local --lib --bins", flat["backend"]
        )
        everything = [line for lines in flat.values() for line in lines]
        self.assertEqual(2, sum("--lib" in line for line in everything))
        self.assertEqual(1, sum("--doc" in line for line in everything))

    def test_core_runs_the_targets_that_no_share_names(self):
        light = " ".join(shards.commands("core", TARGETS)[-1])
        self.assertIn("--workspace", light)
        self.assertIn("--test recovery", light)
        self.assertIn("--test proposals", light)
        self.assertNotIn("mode_matrix", light)
        self.assertNotIn("m5_mc02", light)

    def test_each_heavy_share_runs_only_its_targets(self):
        build, command = shards.commands("heavy-a", TARGETS)
        self.assertEqual(build[:2], ["cargo", "build"])
        self.assertEqual(command[-3:], ["--workspace", "--test", "mode_matrix"])


if __name__ == "__main__":
    unittest.main()
