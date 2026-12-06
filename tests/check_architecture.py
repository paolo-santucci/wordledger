"""Verify production Cargo dependency boundaries on either native CI host."""

import json
from pathlib import Path
import subprocess


ROOT = Path(__file__).resolve().parents[1]
EXPECTED_INTERNAL = {
    "wordlegger": {"wl-backend-api", "wl-backend-local"},
    "wordlegger-cli": {"wl-backend-api", "wl-backend-local"},
    "wordlegger-mcp": {"wl-backend-api", "wl-backend-local"},
    "wordlegger-render-worker": {"wl-documents"},
    "wl-application": {"wl-backend-api", "wl-persistence"},
    "wl-authorization": {"wl-backend-api", "wl-domain"},
    "wl-backend-api": {"wl-domain"},
    "wl-backend-local": {
        "wl-application", "wl-authorization", "wl-backend-api",
        "wl-domain", "wl-persistence", "wl-platform",
    },
    "wl-backup": set(),
    "wl-design-system": set(),
    "wl-documents": set(),
    "wl-domain": set(),
    "wl-migration": set(),
    "wl-persistence": {"wl-backend-api", "wl-domain"},
    "wl-platform": {"wl-backend-api"},
}
SQLITE_OWNERS = {"wl-authorization", "wl-persistence"}
SQLITE_DEPENDENCIES = {"rusqlite", "libsqlite3-sys", "sqlx", "sqlite"}


def main():
    metadata = subprocess.check_output(
        ["cargo", "metadata", "--locked", "--no-deps", "--format-version", "1"],
        cwd=ROOT, text=True,
    )
    packages = json.loads(metadata)["packages"]
    names = {package["name"] for package in packages}
    errors = []
    if names != EXPECTED_INTERNAL.keys():
        errors.append(f"Unreviewed workspace membership change: {sorted(names ^ EXPECTED_INTERNAL.keys())}")
    for package in packages:
        name = package["name"]
        dependencies = {
            entry["name"] for entry in package["dependencies"] if entry["kind"] != "dev"
        }
        edges = names & dependencies
        if edges != EXPECTED_INTERNAL.get(name, set()):
            errors.append(f"{name}: unexpected internal edges: {sorted(edges)}")
        if name not in SQLITE_OWNERS and dependencies & SQLITE_DEPENDENCIES:
            errors.append(f"{name}: SQLite must be accessed through the owning crates")
    if errors:
        raise SystemExit("\n".join(errors))
    print(f"Production dependency boundaries verified for {len(packages)} workspace packages")


if __name__ == "__main__":
    main()
