# shellcheck shell=bash
# Shared helpers for WordLedger development scripts. Source, do not execute.
#
# The development environment is owned by scripts/setup-dev.sh. Everything
# except setup-dev.sh expects the generated environment file to exist, so the
# toolchain pin, Wine prefix and Lavapipe selection have exactly one source.

say() { printf '%s\n' "$*" >&2; }
die() { say "ERROR: $*"; exit 1; }

# shellcheck disable=SC2317
require_cmd() {
  command -v -- "$1" >/dev/null 2>&1 || die "Missing required command: $1"
}

repo_root() {
  cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd
}

dev_dir() {
  printf '%s\n' "${WL_DEV_DIR:-$HOME/.local/share/wordledger-dev}"
}

dev_env_file() {
  printf '%s/env.sh\n' "$(dev_dir)"
}

load_dev_env() {
  local env_file
  env_file=$(dev_env_file)
  [[ -r $env_file ]] || die "Development environment missing: $env_file. Run scripts/setup-dev.sh first."
  # shellcheck source=/dev/null
  . "$env_file"
}

pinned_toolchain() {
  local manifest
  manifest="$(repo_root)/rust-toolchain.toml"
  [[ -r $manifest ]] || die "Missing rust-toolchain.toml"
  sed -n 's/^[[:space:]]*channel[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' "$manifest" | head -n 1
}

require_locked() {
  [[ -f Cargo.lock ]] || die "Cargo.lock is missing. Commit the generated lockfile before building."
}

# `cargo xwin --version` reports "cargo-xwin-xwin ..." because Cargo rewrites
# argv[0] for subcommands; prefer the direct binary and normalise the fallback.
cargo_xwin_version() {
  local raw=
  if command -v cargo-xwin >/dev/null 2>&1; then
    raw=$(cargo-xwin --version 2>/dev/null || true)
  fi
  if [[ -z $raw ]]; then
    raw=$(cargo xwin --version 2>/dev/null || true)
    raw=${raw/cargo-xwin-xwin /cargo-xwin }
  fi
  printf '%s\n' "$raw"
}

require_container() {
  [[ $EUID -ne 0 ]] || die "Run as your normal container user, not as root."
  [[ $(uname -m) == x86_64 ]] || die "This setup requires an x86-64 container."
  [[ -r /etc/os-release ]] || die "Cannot identify the operating system."
  # shellcheck disable=SC1091
  . /etc/os-release
  [[ ${ID:-} == ubuntu ]] || die "Run inside Ubuntu, not ${ID:-unknown}."
  if [[ ! -e /run/.containerenv && ! -e /.dockerenv && -z ${CONTAINER_ID:-} && -z ${container:-} && -z ${DISTROBOX_ENTER_PATH:-} ]] &&
    ! systemd-detect-virt --container --quiet 2>/dev/null; then
    die "No container marker detected. Enter the existing Ubuntu container first."
  fi
}

MS_SDK_LICENSE_URL='https://go.microsoft.com/fwlink/?LinkId=2086102'

ms_license_marker() {
  printf '%s/ms-sdk-license-accepted\n' "$(dev_dir)"
}

# Explicit acceptance only: either the caller passes --accept-sdk-license now,
# or an earlier explicit acceptance is recorded in the development directory.
require_ms_license() {
  local accepted=${1:-} marker
  marker=$(ms_license_marker)
  if [[ $accepted == --accept-sdk-license ]]; then
    mkdir -p -- "$(dirname -- "$marker")"
    {
      printf 'Accepted: %s\n' "$(date -u +%FT%TZ)"
      printf 'Licence: %s\n' "$MS_SDK_LICENSE_URL"
      printf 'Scope: cargo-xwin Microsoft SDK/CRT download for x86_64-pc-windows-msvc\n'
    } >"$marker"
    say "Recorded Microsoft SDK/CRT acceptance: $marker"
    return 0
  fi
  if [[ -r $marker ]]; then
    return 0
  fi
  say "cargo-xwin downloads Microsoft SDK/CRT components."
  say "Review the licence terms: $MS_SDK_LICENSE_URL"
  die "Microsoft SDK/CRT licence not accepted. Rerun with --accept-sdk-license."
}
