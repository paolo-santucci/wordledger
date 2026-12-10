#!/usr/bin/env bash
# Locked workspace tests. Windows tests run the PE test binaries under Wine via
# the runner configured by scripts/setup-dev.sh.
set -Eeuo pipefail
# shellcheck disable=SC1091
. "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"
cd "$(repo_root)"
load_dev_env
require_locked

usage() {
  cat <<'HELP'
Usage: scripts/test.sh {linux|windows|all}

  linux     Native debug tests.
  windows   Full workspace tests for the x86_64-pc-windows-msvc target,
            executed by Wine (including PE child processes).
  all       Both platforms (default).
HELP
}

target=all
for arg in "$@"; do
  case $arg in
    linux | windows | all) target=$arg ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; die "Unknown argument: $arg" ;;
  esac
done

if [[ $target != linux ]]; then
  require_ms_license
fi

case $target in
  linux)
    say "Testing Linux..."
    cargo test --workspace --locked
    ;;
  windows)
    say "Testing Windows MSVC via Wine..."
    cargo xwin test --workspace --locked --target x86_64-pc-windows-msvc
    ;;
  all)
    say "Testing Linux..."
    cargo test --workspace --locked
    say "Testing Windows MSVC via Wine..."
    cargo xwin test --workspace --locked --target x86_64-pc-windows-msvc
    ;;
esac

say ""
say "PASS: tests complete ($target)."
