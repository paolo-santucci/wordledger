#!/usr/bin/env bash
# Job native-perf: the 100k-row grid benchmark of the GUI crate, enforced.
# Usage: scripts/ci/native-perf.sh OUTPUT_DIR LABEL
# Evidence: PARTIAL (native-perf) until a CI run exists.
set -Eeuo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

out=${1:?usage: native-perf.sh OUTPUT_DIR LABEL}
label=${2:?usage: native-perf.sh OUTPUT_DIR LABEL}
mkdir -p -- "$out"

WL_PERF_ENFORCE=1 WL_PERF_JSON="$out/perf-$label.json" \
  cargo test -p wordlegger --release --locked --bins perf_m6::mc_02_perf_100k_native -- --ignored --exact --nocapture \
  2>&1 | tee "$out/perf-$label.log"
test -s "$out/perf-$label.json"
