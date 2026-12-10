#!/usr/bin/env bash
# Independent development probes, adapted from wordlegger-dev-setup-v2.sh.
set -Eeuo pipefail
# shellcheck source=scripts/common.sh
. "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"
ROOT=$(repo_root)
TARGET=x86_64-pc-windows-msvc
usage() {
  cat <<'HELP'
Usage: scripts/dev-smoke.sh {check-native|build|smoke|gui-smoke|report}

  check-native  Type-check both probes on Linux without Microsoft SDK/CRT.
  build         Cross-compile both independent release probes (SDK licence required).
  smoke         Run Windows SQLite probe; assert exit code and exact stdout.
  gui-smoke     Run Windows egui/wgpu probe on CPU Vulkan; click confirmation.
  report        Record installed tool versions and hashes of existing probe binaries.
HELP
}
case ${1:-} in
  -h|--help|help|'') usage; exit 0 ;;
  check-native|build|smoke|gui-smoke|report) ;;
  *) usage >&2; exit 2 ;;
esac
[[ $# == 1 ]] || die "Expected exactly one command."
require_container
load_dev_env
DEV_DIR=$(dev_dir)
[[ $DEV_DIR == /* && $DEV_DIR != / && $DEV_DIR != "$HOME" ]] || die "Invalid development directory."
SMOKE_DIR="$DEV_DIR/msvc-smoke-v2"
CONSOLE="$SMOKE_DIR/target/$TARGET/release/wl-console-smoke.exe"
GUI="$SMOKE_DIR/target/$TARGET/release/wl-gui-smoke.exe"
export CARGO_TARGET_DIR="$SMOKE_DIR/target"

prepare() {
  local src="$ROOT/scripts/msvc-smoke" target=$1
  mkdir -p "$SMOKE_DIR/src/bin"
  cp -- "$src/Cargo.toml" "$SMOKE_DIR/Cargo.toml"
  cp -- "$src/src/bin/console.rs" "$src/src/bin/gui.rs" "$SMOKE_DIR/src/bin/"
  # Seed the isolated lock from the product's locked graph, then let Cargo prune
  # the unrelated packages. A standalone fixture needs its own root package.
  # Never write to the checkout; offline resolution avoids arbitrary upgrades.
  cp -- "$ROOT/Cargo.lock" "$SMOKE_DIR/Cargo.lock"
  cd "$SMOKE_DIR"
  cargo metadata --offline --format-version 1 --features gui --filter-platform "$target" >/dev/null
  # The independent fixture must not introduce new registry packages or versions.
  python3 - "$ROOT/Cargo.lock" "$SMOKE_DIR/Cargo.lock" <<'PY'
import sys
import tomllib

def registry_packages(path):
    with open(path, "rb") as stream:
        return {
            (p["name"], p["version"], p["source"], p.get("checksum"))
            for p in tomllib.load(stream)["package"] if "source" in p
        }

unexpected = registry_packages(sys.argv[2]) - registry_packages(sys.argv[1])
if unexpected:
    raise SystemExit(f"Smoke fixture dependency drift: {sorted(unexpected)}")
PY
}

report() {
  mkdir -p "$DEV_DIR"
  {
    printf 'UTC: %s\nUbuntu: %s\n' "$(date -u +%FT%TZ)" "$(grep '^PRETTY_NAME=' /etc/os-release | cut -d= -f2-)"
    rustc -Vv
    cargo --version
    clang --version
    if command -v cargo-xwin >/dev/null; then cargo-xwin --version; fi
    printf 'SDK selection: %s\nCRT selection: %s\n' "${XWIN_SDK_VERSION:-tool default (not verified)}" "${XWIN_CRT_VERSION:-tool default (not verified)}"
    printf 'SDK licence marker present: '
    if [[ -r $(ms_license_marker) ]]; then printf 'yes\n'; else printf 'no\n'; fi
    if [[ -f $SMOKE_DIR/Cargo.lock ]]; then sha256sum "$SMOKE_DIR/Cargo.lock"; fi
    for exe in "$CONSOLE" "$GUI"; do
      if [[ -f $exe ]]; then file "$exe"; sha256sum "$exe"; fi
    done
  } >"$DEV_DIR/build-versions.txt"
  if [[ -n ${WL_WINE_BIN:-} ]]; then
    {
      printf 'UTC: %s\n' "$(date -u +%FT%TZ)"
      "$WL_WINE_BIN" --version
      dpkg-query -W wine wine64 fonts-wine libvulkan1 mesa-vulkan-drivers vulkan-tools
      printf 'Vulkan ICD: %s\n' "$VK_DRIVER_FILES"
    } >"$DEV_DIR/wine-versions.txt"
  fi
  say "Diagnostic reports: $DEV_DIR"
}

run_probe() {
  local exe=$1 expected=$2 output status=0 err
  [[ -f $exe ]] || die "Smoke executable missing: $exe. Run scripts/dev-smoke.sh build."
  [[ -n ${WINEPREFIX:-} && -f $WINEPREFIX/system.reg ]] || die "Wine prefix missing; run bootstrap."
  require_cmd wordlegger-wine
  err=$(mktemp)
  output=$(wordlegger-wine "$exe" 2>"$err") || status=$?
  if [[ $status != 0 || -s $err ]]; then
    cat "$err" >&2
    rm -f -- "$err"
    die "Probe failed (exit $status or unexpected stderr)."
  fi
  rm -f -- "$err"
  output=${output//$'\r'/}
  [[ $output == "$expected" ]] || die "Unexpected stdout: $output"
  say "PASS: $expected"
}

case $1 in
  check-native)
    prepare x86_64-unknown-linux-gnu
    cargo check --offline --locked --features gui --bins
    report
    ;;
  build)
    require_ms_license ""
    prepare "$TARGET"
    cargo xwin build --locked --release --target "$TARGET" --features gui --bins
    [[ -f $CONSOLE && -f $GUI ]] || die "Missing compiled probes."
    report
    ;;
  smoke)
    run_probe "$CONSOLE" WORDLEGGER_MSVC_SQLITE_OK
    ;;
  gui-smoke)
    [[ -n ${DISPLAY:-} || -n ${WAYLAND_DISPLAY:-} ]] || die "Use a graphical container session."
    say "Verify the rendered window and click Confirm rendering and close."
    run_probe "$GUI" WORDLEGGER_WGPU_CPU_OK
    ;;
  report) report ;;
esac
