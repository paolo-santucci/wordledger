#!/usr/bin/env bash
# Screenshot sweep (FR-52): captures the real window at 900x640 and 1440x900,
# in Italian and English, light and dark, into PNG files with an index.md.
# Development tool; not CI-blocking. Needs xvfb-run and a Vulkan software
# driver (Lavapipe). A missing tool ends with status 2 before any capture.
set -Eeuo pipefail

usage() {
  cat <<'HELP'
Usage: scripts/ui-sweep.sh [--out DIR]

  --out DIR  Where the PNG files and index.md go (default: target/ui-sweep).

Environment: WL_LAVAPIPE_ICD names the Lavapipe manifest; WL_VULKAN_ICD_DIR
is where it is searched (default /usr/share/vulkan/icd.d).
Exit 2: xvfb-run, the Lavapipe driver or the output directory is missing.
HELP
}

missing() { printf 'ui-sweep: %s\n' "$*" >&2; exit 2; }

# Only shell builtins until the checks have passed.
ROOT=${BASH_SOURCE[0]%/*}/..
OUT=
while (($#)); do
  case $1 in
    -h|--help) usage; exit 0 ;;
    --out) (($# >= 2)) || missing "--out needs a directory"; OUT=$2; shift 2 ;;
    *) usage >&2; exit 2 ;;
  esac
done

command -v xvfb-run >/dev/null 2>&1 || missing "xvfb-run is missing (install xorg-x11-server-Xvfb or xvfb); no capture made"

ICD=${WL_LAVAPIPE_ICD:-}
if [[ -z $ICD ]]; then
  for candidate in "${WL_VULKAN_ICD_DIR:-/usr/share/vulkan/icd.d}"/lvp_icd*.json; do
    case $candidate in *i686*|*i386*) continue ;; esac
    [[ -r $candidate ]] && { ICD=$candidate; break; }
  done
fi
[[ -n $ICD && -r $ICD ]] || missing "no Lavapipe Vulkan driver (lvp_icd*.json) found; no capture made"

ROOT=$(cd -- "$ROOT" && pwd)
OUT=${OUT:-$ROOT/target/ui-sweep}
if ! mkdir -p -- "$OUT" 2>/dev/null || [[ ! -d $OUT || ! -w $OUT ]]; then
  missing "the output directory $OUT is not writable; no capture made"
fi
OUT=$(cd -- "$OUT" && pwd)

SCRATCH=$(mktemp -d)
trap 'rm -rf -- "$SCRATCH"' EXIT
export CARGO_TARGET_DIR=${CARGO_TARGET_DIR:-$ROOT/target}

cd -- "$ROOT"
cargo build --locked -p wordledger --features ui-sweep
cargo build --locked -p wordledger-diagnostics
BIN=$CARGO_TARGET_DIR/debug/wordledger
DIAG=$CARGO_TARGET_DIR/debug/wordledger-diagnostics

# A scratch profile with the synthetic fixture; the real data is never touched.
export XDG_DATA_HOME=$SCRATCH/data
export WORDLEDGER_DEV_PROFILE=sweep
"$DIAG" seed --profile "$WORDLEDGER_DEV_PROFILE" --size small >/dev/null

printf '*\n' >"$SCRATCH/plan.txt"
rm -f -- "$OUT"/*.png "$OUT/index.md"
printf '# UI sweep\n\nOne line per capture; FAILED lines are captures that were not made.\n\n' >"$OUT/index.md"

for size in 900x640 1440x900; do
  for lang in it en; do
    for theme in light dark; do
      xvfb-run -a -s "-screen 0 1600x1000x24" env \
        VK_DRIVER_FILES="$ICD" VK_ICD_FILENAMES="$ICD" WGPU_BACKEND=vulkan LIBGL_ALWAYS_SOFTWARE=1 \
        WL_SWEEP_PLAN="$SCRATCH/plan.txt" WL_SWEEP_OUT="$OUT" WL_SWEEP_SIZE=$size \
        WL_SWEEP_LANG=$lang WL_SWEEP_THEME=$theme \
        "$BIN" || printf -- '- FAILED run %s %s %s: exit status %s\n' "$size" "$lang" "$theme" "$?" >>"$OUT/index.md"
    done
  done
done

png_count=$(find "$OUT" -maxdepth 1 -name '*.png' | wc -l)
printf 'ui-sweep: %s PNG files in %s (see index.md; FAILED lines were not captured)\n' "$png_count" "$OUT"
