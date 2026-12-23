#!/usr/bin/env bash
# Job packaged-gates: the ACCESS/AUTH, CAP/PROP and TPL suites after a per-user
# install, once per interface language. The suites start the executables that
# cargo built; they do not take the installed paths, so the installed set is only
# checked for presence by the job.
# Usage: scripts/ci/packaged-gates.sh OUTPUT_DIR [LANGUAGE...]   (default: it en)
# Evidence: PARTIAL (packaged-gates) until a CI run exists.
set -Eeuo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

out=${1:?usage: packaged-gates.sh OUTPUT_DIR [LANGUAGE...]}
shift
languages=("$@")
((${#languages[@]})) || languages=(it en)
mkdir -p -- "$out"

access_auth=(-p wl-backend-local --test access_m3 --test access_m4 --test access_offered --test mode_matrix)
cap_prop=(-p wordledger-cli --test proposals -p wl-backend-local --test m6_proposals)
templates=(-p wl-backend-local --test m5_templates -p wordledger-render-worker --test builtins)

status=0
run_suite() {
  local name=$1 language=$2
  shift 2
  LANGUAGE=$language cargo test --locked --no-fail-fast "$@" 2>&1 | tee "$out/$name-$language.log"
}

for language in "${languages[@]}"; do
  run_suite access_auth "$language" "${access_auth[@]}" || status=1
  run_suite cap_prop "$language" "${cap_prop[@]}" || status=1
  run_suite templates "$language" "${templates[@]}" || status=1
done
exit "$status"
