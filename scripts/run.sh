#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source "$HOME/.local/share/wordlegger-dev/env.sh"
platform=${1:?linux or windows}
app=${2:?gui, cli, mcp or render-worker}
shift 2
case "$app" in gui) bin=wordlegger;; cli|mcp|render-worker) bin=wordlegger-$app;; *) exit 2;; esac
case "$platform" in
 linux) exec "target/debug/$bin" "$@";;
 windows) exec wordlegger-wine "target/x86_64-pc-windows-msvc/debug/$bin.exe" "$@";;
 *) exit 2;;
esac
