#!/usr/bin/env bash
# Job flatpak: offline Flatpak build from vendored crates, bundle, AppStream check.
# Usage: scripts/ci/flatpak.sh OUTPUT_DIR
# Evidence: PARTIAL (flatpak) until a CI run exists.
set -Eeuo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

out=${1:?usage: flatpak.sh OUTPUT_DIR}
app_id=io.github.paolosantucci.WordLegger
mkdir -p -- "$out"

# Network is used here only to fetch the crates; the build below is offline.
cargo vendor --locked vendor >"$out/vendor.log" 2>&1

scripts/package.sh flatpak 2>&1 | tee "$out/flatpak-build.log"

flatpak build-bundle .flatpak-repo "$out/wordlegger.flatpak" "$app_id" 2>&1 | tee -a "$out/flatpak-build.log"
test -s "$out/wordlegger.flatpak"

metainfo="dist/flatpak-source/packaging/flatpak/$app_id.metainfo.xml"
test -f "$metainfo"
validation="$out/appstreamcli-validate.txt"
appstreamcli validate --no-net "$metainfo" 2>&1 | tee "$validation" || true

# The licence decision is an open owner item: only licence findings are tolerated.
findings=$(grep -E '^[EWP]: |^(error|warning)' -- "$validation" | grep -viE 'license' || true)
if [[ -n $findings ]]; then
  printf 'appstreamcli validate reported findings other than the open licence decision:\n%s\n' "$findings" >&2
  exit 1
fi
if grep -qiE 'license' -- "$validation"; then
  echo 'OPEN OWNER BLOCKER: AppStream licence findings are tolerated until the licence decision is made.' |
    tee -a "$validation"
fi
