#!/usr/bin/env bash
# Per-user initialization; no host package installation or implicit EULA.
set -Eeuo pipefail
cd "$(dirname -- "${BASH_SOURCE[0]}")/.."
mode=--wine-only
case ${1:-} in
  '') ;;
  --linux-only|--accept-sdk-license) mode=$1 ;;
  --help|-h)
    printf '%s\n' 'Usage: .devcontainer/bootstrap.sh [--linux-only|--accept-sdk-license]'
    exit 0 ;;
  *) printf 'Unknown option: %s\n' "$1" >&2; exit 2 ;;
esac
[[ $# -le 1 ]] || { echo 'Choose one mode.' >&2; exit 2; }
# shellcheck source=scripts/common.sh
. scripts/common.sh
require_container
[[ ${WL_PREBUILT_DEV:-} == 1 ]] || die "Run inside the WordLegger prebuilt Dev Container."
toolchain=$(pinned_toolchain)
rustup run "$toolchain" rustc --version >/dev/null ||
  die "Rust pin changed; pull a new image or rebuild locally."
# No download when the image and lockfile agree. New locked crates can be fetched.
if ! cargo fetch --offline --locked --target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc; then
  cargo fetch --locked --target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc
fi

if [[ $mode == --linux-only ]]; then
  bash scripts/setup-dev.sh "$mode"
else
  # Wine prefix contains user-specific absolute paths and is created on first use.
  # An existing prefix is preserved; use a temporary X server on headless hosts.
  if [[ -z ${DISPLAY:-} ]]; then
    xvfb-run -a bash scripts/setup-dev.sh "$mode"
  else
    bash scripts/setup-dev.sh "$mode"
  fi
fi
bash scripts/doctor.sh linux
if [[ $mode != --linux-only ]]; then
  bash scripts/doctor.sh windows
fi
if [[ $mode == --accept-sdk-license ]]; then
  load_dev_env
  require_ms_license ""
  # Use the same cache and architecture as the existing build scripts.
  cargo xwin cache xwin
  bash scripts/dev-smoke.sh build
  if [[ -z ${DISPLAY:-} ]]; then
    xvfb-run -a bash scripts/dev-smoke.sh smoke
  else
    bash scripts/dev-smoke.sh smoke
  fi
fi
bash scripts/dev-smoke.sh report
printf '%s\n' 'WordLegger Dev Container ready. Use scripts/build.sh linux or scripts/test.sh linux.'
