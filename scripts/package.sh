#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-}" in
 flatpak)
   test -f Cargo.lock || { echo "Generate and commit Cargo.lock first" >&2; exit 1; }
   test -d vendor || { echo "Prepare offline Cargo vendor directory first" >&2; exit 1; }
   flatpak-builder --force-clean --repo=.flatpak-repo flatpak-build packaging/flatpak/io.github.paolosantucci.WordLegger.json
   ;;
 windows) echo "Windows installer is built on native CI with Inno Setup; runtime validation required." >&2; exit 2;;
 *) echo "Usage: $0 flatpak|windows" >&2; exit 2;;
esac
