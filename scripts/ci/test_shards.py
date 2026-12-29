#!/usr/bin/env python3
"""Runs one share of the workspace tests, so that CI can run the shares side by side.

  test_shards.py unit      the unit tests of every crate but wl-backend-local,
                           the doc tests, and the targets named for it below
  test_shards.py backend   the unit tests of wl-backend-local, and the targets
                           named for it below
  test_shards.py core      every integration target that no share names
  test_shards.py heavy-a   the heavy targets of group a
  test_shards.py heavy-b   the heavy targets of group b
  test_shards.py list      what each share runs (nothing is built)

The shares together are the whole suite. `unit`, `backend` and `core` are cut to
take about the same time (measured on windows-2022: about 10 minutes of tests
each); the heavy targets take minutes each (mode_matrix 27, m4_invariants 12,
concurrency_m4 4, access_m3 3). Targets are found from `cargo metadata`, so a new
one runs in `core` without anyone adding it here. A name that no longer exists
fails the run: a renamed test must not drop out of CI unnoticed.
"""

import json
import subprocess
import sys

NAMED = {
    "unit": ["boundary", "finance_cash", "m5_mc02", "package", "records"],
    "backend": ["m4_atomicity", "m5_files", "m6_list_query_invoices"],
    "heavy-a": ["mode_matrix"],
    "heavy-b": ["m4_invariants", "concurrency_m4", "access_m3"],
}
SHARES = ("unit", "backend", "core", "heavy-a", "heavy-b")
CARGO = ["cargo", "test", "--locked", "--no-fail-fast"]


def test_targets(metadata):
    """Every integration-test target of the workspace, as (package, target name)."""
    members = set(metadata["workspace_members"])
    found = []
    for package in metadata["packages"]:
        if package["id"] not in members:
            continue
        for target in package["targets"]:
            if "test" in target["kind"]:
                found.append((package["name"], target["name"]))
    return sorted(found)


def split(targets):
    """{share: targets}; raises when a named target is not found."""
    names = {}
    for package, name in targets:
        names.setdefault(name, []).append(package)
    shares = {}
    for share, wanted in NAMED.items():
        shares[share] = []
        for name in wanted:
            if name not in names:
                raise SystemExit(f"{share}: the named test target {name!r} does not exist")
            shares[share] += [(package, name) for package in names[name]]
    taken = {pair for pairs in shares.values() for pair in pairs}
    shares["core"] = [pair for pair in targets if pair not in taken]
    return shares


def selection(pairs):
    """Targets by name across the workspace: with `-p` cargo would choose other
    features for the dependencies and compile them again. `split` puts every
    target of one name in the same share, so a name selects nothing else."""
    args = ["--workspace"]
    for name in sorted({name for _, name in pairs}):
        args += ["--test", name]
    return args


BUILD = ["cargo", "build", "--locked", "--workspace", "--bins"]


def commands(share, targets):
    """The cargo commands of a share. Every share first builds the executables of
    the workspace: tests start them (the render worker, the command line), and
    `cargo test --workspace` used to have built them all before any test ran."""
    result = [BUILD]
    if share == "unit":
        result += [
            CARGO + ["--workspace", "--exclude", "wl-backend-local", "--lib", "--bins"],
            CARGO + ["--workspace", "--doc"],
        ]
    if share == "backend":
        result.append(CARGO + ["-p", "wl-backend-local", "--lib", "--bins"])
    pairs = split(targets)[share]
    if pairs:
        result.append(CARGO + selection(pairs))
    return result


def main(argv):
    share = argv[1] if len(argv) > 1 else ""
    if share not in ("list", *SHARES):
        raise SystemExit(__doc__)
    metadata = json.loads(
        subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1", "--locked"],
            check=True,
            stdout=subprocess.PIPE,
            encoding="utf-8",
        ).stdout
    )
    targets = test_targets(metadata)
    if share == "list":
        for name in SHARES:
            for command in commands(name, targets):
                print(f"{name}: {' '.join(command)}")
        return 0
    status = 0
    for command in commands(share, targets):
        print("+", " ".join(command), flush=True)
        status |= 1 if subprocess.run(command).returncode else 0
    return status


if __name__ == "__main__":
    sys.exit(main(sys.argv))
