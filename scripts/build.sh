#!/usr/bin/env bash
# Locked workspace builds. Windows builds run through cargo-xwin and require a
# previously recorded Microsoft SDK/CRT acceptance (scripts/setup-dev.sh).
set -Eeuo pipefail
# shellcheck disable=SC1091
. "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"
cd "$(repo_root)"
load_dev_env
require_locked

usage() {
  cat <<'HELP'
Usage: scripts/build.sh {linux|windows|all} [--release]

  linux     Native debug build by default.
  windows   x86_64-pc-windows-msvc via cargo-xwin.
  all       Both platforms (default).

  --release Build release instead of debug.
HELP
}

target=all
profile=debug
for arg in "$@"; do
  case $arg in
    linux | windows | all) target=$arg ;;
    --release) profile=release ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; die "Unknown argument: $arg" ;;
  esac
done

flags=(--workspace --locked)
if [[ $profile == release ]]; then
  flags+=(--release)
fi

if [[ $target != linux ]]; then
  require_ms_license
fi

build_linux() {
  say "Building Linux ($profile)..."
  cargo build "${flags[@]}"
  say "Linux binaries: target/$profile/{wordlegger,wordlegger-cli,wordlegger-mcp,wordlegger-render-worker}"
}

build_windows() {
  say "Building Windows MSVC via cargo-xwin ($profile)..."
  cargo xwin build "${flags[@]}" --target x86_64-pc-windows-msvc
  say "Windows binaries: target/x86_64-pc-windows-msvc/$profile/*.exe"
}

case $target in
  linux) build_linux ;;
  windows) build_windows ;;
  all) build_linux; build_windows ;;
esac

say ""
say "PASS: build complete ($target, $profile)."
