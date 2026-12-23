#!/usr/bin/env python3
"""Runs one share of the workspace tests, so that CI can run the shares side by side.

  test_shards.py core      everything except the heavy integration targets
  test_shards.py heavy-a   the heavy targets of group a
  test_shards.py heavy-b   the heavy targets of group b
  test_shards.py list      what each share runs (nothing is built)

The heavy targets are the integration tests that alone take minutes (measured on
windows-2022: mode_matrix 27 min, m4_invariants 12, concurrency_m4 4, access_m3 3;
the rest of the workspace about 40). Every other target, the unit tests of every
crate and the doc tests make up `core`, found from `cargo metadata`, so a new test
target is run without anyone adding it here. A heavy name that no longer exists
fails the run: a renamed test must not drop out of CI unnoticed.
"""

import json
import subprocess
import sys

HEAVY = {
    "heavy-a": ["mode_matrix"],
    "heavy-b": ["m4_invariants", "concurrency_m4", "access_m3"],
}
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
    """(core targets, {group: targets}); raises when a heavy name is not found."""
    names = {}
    for package, name in targets:
        names.setdefault(name, []).append(package)
    heavy = {}
    for group, wanted in HEAVY.items():
        heavy[group] = []
        for name in wanted:
            if name not in names:
                raise SystemExit(f"{group}: the heavy test target {name!r} does not exist")
            heavy[group] += [(package, name) for package in names[name]]
    taken = {pair for pairs in heavy.values() for pair in pairs}
    return [pair for pair in targets if pair not in taken], heavy


def selection(pairs):
    args = []
    for package, name in pairs:
        args += ["-p", package, "--test", name]
    return args


BUILD = ["cargo", "build", "--locked", "--workspace", "--bins"]


def commands(share, targets):
    """The cargo commands of a share. Every share first builds the executables of
    the workspace: tests start them (the render worker, the command line), and
    `cargo test --workspace` used to have built them all before any test ran."""
    core, heavy = split(targets)
    if share == "core":
        commands = [
            BUILD,
            CARGO + ["--workspace", "--lib", "--bins"],
            CARGO + ["--workspace", "--doc"],
        ]
        if core:
            commands.append(CARGO + selection(core))
        return commands
    return [BUILD, CARGO + selection(heavy[share])]


def main(argv):
    share = argv[1] if len(argv) > 1 else ""
    if share not in ("core", "list", *HEAVY):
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
        for name in ("core", *HEAVY):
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
