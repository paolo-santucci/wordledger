#!/usr/bin/env bash
# Read-only health check for the WordLegger development environment.
# Exits non-zero when a required check fails; never modifies the environment.
set -uo pipefail
# shellcheck disable=SC1091
. "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"

usage() {
  cat <<'HELP'
Usage: scripts/doctor.sh [linux|windows|all]

  linux    Native Linux toolchain, workspace lockfile and build inputs.
  windows  cargo-xwin, MSVC target, Wine prefix and Lavapipe.
  all      Both (default).
HELP
}

platform=${1:-all}
case $platform in
  linux | windows | all) ;;
  -h | --help) usage; exit 0 ;;
  *) usage >&2; exit 2 ;;
esac

failures=0
fail() {
  say "FAIL: $*"
  failures=$((failures + 1))
}
warn() { say "WARN: $*"; }
pass() { say "PASS: $*"; }

cd "$(repo_root)" || {
  say "FAIL: cannot enter repository root"
  exit 1
}

check_common() {
  require_container || fail "container preconditions"
  local toolchain manifest
  manifest="rust-toolchain.toml"
  toolchain=$(pinned_toolchain) || fail "read $manifest"
  if [[ -n ${toolchain:-} ]]; then
    local actual
    actual=$(rustc -V 2>/dev/null | cut -d' ' -f2)
    if [[ $actual == "$toolchain" ]]; then
      pass "rustc $toolchain (pinned)"
    else
      fail "rustc is ${actual:-missing}, expected $toolchain"
    fi
  fi
  for command in cargo python3; do
    if command -v -- "$command" >/dev/null 2>&1; then
      pass "$command found"
    else
      fail "$command missing"
    fi
  done
  if [[ -f Cargo.lock ]]; then
    pass "Cargo.lock present"
  else
    fail "Cargo.lock missing; commit the generated lockfile"
  fi
  if cargo metadata --locked --no-deps --format-version 1 >/dev/null 2>&1; then
    pass "cargo metadata --locked resolves"
  else
    fail "cargo metadata --locked failed"
  fi
  if command -v flatpak-builder >/dev/null 2>&1; then
    pass "flatpak-builder found"
  else
    warn "flatpak-builder missing; Flatpak packaging unavailable"
  fi
}

check_linux() {
  for command in cc pkg-config; do
    if command -v -- "$command" >/dev/null 2>&1; then
      pass "$command found"
    else
      fail "$command missing"
    fi
  done
  if command -v xvfb-run >/dev/null 2>&1; then
    pass "xvfb-run found"
  else
    warn "xvfb-run missing; native GUI checks unavailable"
  fi
  if [[ -n ${DISPLAY:-} || -n ${WAYLAND_DISPLAY:-} ]]; then
    pass "display available for GUI runs"
  else
    warn "no DISPLAY or WAYLAND_DISPLAY; use xvfb-run for native GUI checks"
  fi
}

check_windows() {
  local expected="cargo-xwin ${WL_XWIN_VERSION:-0.23.1}" actual
  actual=$(cargo_xwin_version)
  if [[ $actual == "$expected" ]]; then
    pass "cargo-xwin matches $expected"
  else
    fail "cargo xwin is '${actual:-missing}', expected '$expected'"
  fi
  for command in clang-cl lld-link llvm-lib vulkaninfo; do
    if command -v -- "$command" >/dev/null 2>&1; then
      pass "$command found"
    else
      fail "$command missing"
    fi
  done
  if [[ -x ${WL_WINE_BIN:-} ]]; then
    pass "64-bit Wine loader found: $WL_WINE_BIN"
  elif command -v wine64 >/dev/null 2>&1; then
    pass "wine64 found"
  else
    fail "64-bit Wine loader missing (set WL_WINE_BIN or install wine64)"
  fi
  if rustup target list --installed 2>/dev/null | grep -Fxq x86_64-pc-windows-msvc; then
    pass "target x86_64-pc-windows-msvc installed"
  else
    fail "target x86_64-pc-windows-msvc missing"
  fi
  if [[ -n ${WINEPREFIX:-} && -f ${WINEPREFIX:-}/system.reg ]]; then
    pass "Wine prefix initialised: $WINEPREFIX"
  else
    fail "Wine prefix missing; run scripts/setup-dev.sh --accept-sdk-license"
  fi
  if [[ -r ${VK_DRIVER_FILES:-} ]]; then
    pass "Lavapipe manifest readable: $VK_DRIVER_FILES"
  else
    fail "VK_DRIVER_FILES is unset or unreadable"
  fi
  if env -u DISPLAY -u WAYLAND_DISPLAY vulkaninfo --summary 2>/dev/null | grep -q 'PHYSICAL_DEVICE_TYPE_CPU'; then
    pass "Lavapipe CPU Vulkan adapter enumerated"
  else
    fail "Lavapipe CPU Vulkan probe failed"
  fi
  if command -v "${CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER:-wordlegger-wine}" >/dev/null 2>&1; then
    pass "Windows test runner found"
  else
    fail "Windows test runner missing"
  fi
  if [[ -n ${DISPLAY:-} || -n ${WAYLAND_DISPLAY:-} ]]; then
    pass "display available for Wine GUI checks"
  else
    warn "no display; Wine GUI checks need a graphical session"
  fi
}

env_file=$(dev_env_file)
if [[ -r $env_file ]]; then
  # shellcheck source=/dev/null
  . "$env_file"
  pass "environment loaded: $env_file"
else
  fail "development environment missing: $env_file (run scripts/setup-dev.sh)"
fi

check_common
case $platform in
  linux) check_linux ;;
  windows) check_windows ;;
  all) check_linux; check_windows ;;
esac

if ((failures > 0)); then
  say ""
  say "FAILED: $failures check(s) for platform '$platform'."
  exit 1
fi
say ""
say "PASS: all checks for platform '$platform'."
