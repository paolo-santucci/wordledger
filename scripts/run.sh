#!/usr/bin/env bash
# Launch a WordLegger executable from the development build tree.
set -Eeuo pipefail
# shellcheck disable=SC1091
. "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"
cd "$(repo_root)"

usage() {
  cat <<'HELP'
Usage: scripts/run.sh {linux|windows} {gui|cli|mcp|render-worker} [args...]

  linux     Run the native Linux binary.
  windows   Run the MSVC binary in the dedicated Wine prefix.

Set WL_BUILD_PROFILE=release to run release builds (default: debug).
stdout and stderr are passed through unchanged; MCP and CLI stdio stay clean.
HELP
}

platform=${1:-}
app=${2:-}
case $platform in
  linux | windows) ;;
  -h | --help) usage; exit 0 ;;
  *) usage >&2; exit 2 ;;
esac
case $app in
  gui | cli | mcp | render-worker) ;;
  *) usage >&2; exit 2 ;;
esac
shift 2

load_dev_env
build_profile=${WL_BUILD_PROFILE:-debug}
case $build_profile in
  debug | release) ;;
  *) die "WL_BUILD_PROFILE must be debug or release, not '$build_profile'." ;;
esac

case $app in
  gui) bin=wordlegger ;;
  cli | mcp | render-worker) bin="wordlegger-$app" ;;
esac

case $platform in
  linux) exec "target/$build_profile/$bin" "$@" ;;
  windows) exec wordlegger-wine "target/x86_64-pc-windows-msvc/$build_profile/$bin.exe" "$@" ;;
esac
