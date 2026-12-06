#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
source "$HOME/.local/share/wordlegger-dev/env.sh"
lock=()
[[ ! -f Cargo.lock ]] || lock=(--locked)
case "${1:-all}" in
  linux) cargo build --workspace "${lock[@]}";;
  windows) cargo xwin build --workspace --target x86_64-pc-windows-msvc "${lock[@]}";;
  all) "$0" linux; "$0" windows;;
  *) exit 2;;
esac
