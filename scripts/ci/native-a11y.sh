#!/usr/bin/env bash
# Job native-a11y: AccessKit tree dumps (it and en) and keyboard-walk logs.
# Screen-reader runs stay manual.
# Usage: scripts/ci/native-a11y.sh OUTPUT_DIR LABEL
# Evidence: PARTIAL (native-a11y) until a CI run exists.
set -Eeuo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/../.."

out=${1:?usage: native-a11y.sh OUTPUT_DIR LABEL}
label=${2:?usage: native-a11y.sh OUTPUT_DIR LABEL}
mkdir -p -- "$out/$label"

WL_A11Y_DIR="$out/$label" \
  cargo test -p wordlegger --locked --bins a11y_dump_m6::mc_02_a11y_dump_all_views -- --ignored --exact --nocapture \
  2>&1 | tee "$out/a11y-$label.log"
# Git Bash on Windows hands over a path with backslashes, which a glob misreads.
check=$(cygpath -u "$out" 2>/dev/null || printf '%s' "$out")
compgen -G "$check/$label/*.json" >/dev/null
compgen -G "$check/$label/keyboard_walk_*.log" >/dev/null
