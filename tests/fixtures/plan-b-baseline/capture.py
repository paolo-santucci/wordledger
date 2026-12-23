#!/usr/bin/env python3
"""Write the Plan B snapshots of a source tree: catalog-identity.json,
cli-help.txt and mcp-schema.json.

    python3 capture.py --source TREE --out DIRECTORY [--target-dir CARGO_TARGET]

TREE is only read: it is copied to a temporary directory, where the MCP dump
helper is added and cargo runs. Profiles live in a temporary XDG_DATA_HOME.
Stdlib only; needs cargo and git.
"""

import argparse
import json
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile

HERE = Path(__file__).resolve().parent
sys.dont_write_bytecode = True  # leave no __pycache__ in the checkout
sys.path.insert(0, str(HERE.parents[1]))

import check_catalogs  # noqa: E402

HELPER = HERE / "dump_mcp_tools.rs"
# Top-level entries of a checkout that no build reads.
SKIPPED = {
    "target", ".git", ".claude", ".opencode", ".obsidian",
    ".agents-toolkit", ".agents-experiences", ".agents-telemetry",
}
SUBCOMMAND = re.compile(r"  ([a-z0-9][a-z0-9-]*)(\s|$)")


def copy_sources(source, destination):
    def skipped(directory, names):
        return SKIPPED.intersection(names) if Path(directory) == source else set()

    shutil.copytree(source, destination, symlinks=True, ignore=skipped)


def subcommands(help_text):
    """The names listed under "Commands:", without clap's own `help`."""
    names, listing = [], False
    for line in help_text.splitlines():
        if line == "Commands:":
            listing = True
        elif not line:
            listing = False
        elif listing:
            found = SUBCOMMAND.match(line)
            if found and found.group(1) != "help":
                names.append(found.group(1))
    return names


def help_tree(binary, environment, path=()):
    """The `--help` of a command and, depth first, of each of its subcommands."""
    text = subprocess.run(
        [str(binary), *path, "--help"],
        env=environment, check=True, capture_output=True, text=True,
    ).stdout
    command = " ".join(["wordledger-cli", *path, "--help"])
    tree = "$ %s\n%s\n" % (command, text)
    return tree + "".join(
        help_tree(binary, environment, (*path, name)) for name in subcommands(text)
    )


def catalog_identity(source):
    commit = subprocess.run(
        ["git", "-C", str(source), "rev-parse", "HEAD"],
        check=True, capture_output=True, text=True,
    ).stdout.strip()
    snapshot = {"base_commit": commit, "contexts": check_catalogs.identity_snapshot(source)}
    return json.dumps(snapshot, indent=1, ensure_ascii=False) + "\n"


def capture(source, out, target_dir):
    with tempfile.TemporaryDirectory(prefix="wl-capture-") as scratch:
        scratch = Path(scratch)
        tree, dump = scratch / "tree", scratch / "tools.json"
        copy_sources(source, tree)
        shutil.copy(HELPER, tree / "apps/mcp/tests" / HELPER.name)
        environment = dict(
            os.environ,
            CARGO_TARGET_DIR=str(target_dir or scratch / "target"),
            XDG_DATA_HOME=str(scratch / "data"),
            WL_MCP_DUMP=str(dump),
            NO_COLOR="1",
        )
        for command in (
            ["build", "--locked", "-p", "wordledger-cli"],
            ["test", "--locked", "-p", "wordledger-mcp", "--test", HELPER.stem],
        ):
            subprocess.run(["cargo", *command], cwd=tree, env=environment, check=True)
        binary = Path(environment["CARGO_TARGET_DIR"]) / "debug" / "wordledger-cli"
        out.mkdir(parents=True, exist_ok=True)
        (out / "catalog-identity.json").write_text(catalog_identity(source), encoding="utf-8")
        (out / "cli-help.txt").write_text(help_tree(binary, environment), encoding="utf-8")
        tools = json.loads(dump.read_text(encoding="utf-8"))
        (out / "mcp-schema.json").write_text(
            json.dumps(tools, indent=2, sort_keys=True, ensure_ascii=False) + "\n",
            encoding="utf-8",
        )


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--source", type=Path, required=True)
    parser.add_argument("--out", type=Path, required=True)
    parser.add_argument("--target-dir", type=Path, help="reuse a cargo target directory")
    arguments = parser.parse_args(argv)
    target = arguments.target_dir.resolve() if arguments.target_dir else None
    capture(arguments.source.resolve(), arguments.out.resolve(), target)
    return 0


if __name__ == "__main__":
    sys.exit(main())
