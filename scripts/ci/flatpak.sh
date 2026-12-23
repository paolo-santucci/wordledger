#!/usr/bin/env bash
# Job flatpak: offline Flatpak build from vendored crates, bundle, AppStream check.
# Usage: scripts/ci/flatpak.sh OUTPUT_DIR
# Evidence: PARTIAL (flatpak) until a CI run exists.
set -Eeuo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

out=${1:?usage: flatpak.sh OUTPUT_DIR}
app_id=io.github.paolosantucci.WordLedger
mkdir -p -- "$out"

# Network is used here only to fetch the crates; the build below is offline.
cargo vendor --locked vendor >"$out/vendor.log" 2>&1

scripts/package.sh flatpak 2>&1 | tee "$out/flatpak-build.log"

flatpak build-bundle .flatpak-repo "$out/wordledger.flatpak" "$app_id" 2>&1 | tee -a "$out/flatpak-build.log"
test -s "$out/wordledger.flatpak"

# The manifest takes the metainfo from packaging/flatpak (second source), not from
# the staged tree, so validate the tracked file.
metainfo="packaging/flatpak/$app_id.metainfo.xml"
test -f "$metainfo"
validation="$out/appstreamcli-validate.txt"
appstreamcli validate --no-net "$metainfo" 2>&1 | tee "$validation" || true

# Errors and warnings fail the job; infos and pedantic notes are reported only.
findings=$(grep -E '^[EW]: |^(error|warning)' -- "$validation" || true)
if [[ -n $findings ]]; then
  printf 'appstreamcli validate reported findings:\n%s\n' "$findings" >&2
  exit 1
fi
