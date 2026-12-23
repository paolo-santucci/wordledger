#!/usr/bin/env bash
# Idempotent, container-only development setup for WordLedger.
#
# Installs the native Linux toolchain and, unless --linux-only is given, the
# cargo-xwin / Wine / Lavapipe toolchain for the x86_64-pc-windows-msvc target.
# Only package installation uses sudo, and sudo must already be non-interactive.
set -Eeuo pipefail
# shellcheck disable=SC1091
. "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"

XWIN_VERSION=${WL_XWIN_VERSION:-0.23.1}
usage() {
  cat <<'HELP'
WordLedger development setup (run inside the existing Ubuntu x86-64 container).

Usage:
  scripts/setup-dev.sh --linux-only
  scripts/setup-dev.sh --wine-only
  scripts/setup-dev.sh --accept-sdk-license
  scripts/setup-dev.sh --help

  --linux-only          Install only the native Linux toolchain. No Microsoft
                        SDK/CRT download, no Wine prefix, no licence prompt.
  --wine-only           Configure Win64 Wine, Lavapipe and the test runner.
                        No Microsoft SDK/CRT download or licence prompt.
  --accept-sdk-license  Accept the Microsoft SDK/CRT terms and install the
                        cargo-xwin, Wine and Lavapipe toolchain as well.

Without --linux-only the Microsoft SDK/CRT terms must be accepted explicitly:
https://go.microsoft.com/fwlink/?LinkId=2086102
The acceptance is recorded under the development directory; later runs reuse
it. The command never prompts for sudo and never deletes an existing Wine
prefix or development directory.

Environment overrides:
  WL_RUST_TOOLCHAIN  Rust channel (default: rust-toolchain.toml pin)
  WL_XWIN_VERSION    cargo-xwin version (default 0.23.1)
  WL_DEV_DIR         absolute path (default ~/.local/share/wordledger-dev)
  WL_WINEPREFIX      absolute path (default ~/.wine-wordledger)
  XWIN_SDK_VERSION, XWIN_CRT_VERSION  optional cargo-xwin SDK/CRT pins
  WL_LAVAPIPE_ICD    optional absolute 64-bit Lavapipe manifest path
  WINEDEBUG          Wine diagnostics (default -all)

After setup: source ~/.local/share/wordledger-dev/env.sh
Wine is not a security sandbox; use synthetic data only.
HELP
}

mode=full
accept=
for arg in "$@"; do
  case $arg in
    --linux-only|--wine-only)
      [[ $mode == full ]] || die "Choose only one setup mode."
      mode=${arg#--}
      mode=${mode%-only}
      ;;
    --accept-sdk-license) accept=1 ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; die "Unknown argument: $arg" ;;
  esac
done
if [[ $mode != full && -n $accept ]]; then
  die "--accept-sdk-license requires the full setup mode."
fi

DEV_DIR=$(dev_dir)
PREFIX=${WL_WINEPREFIX:-$HOME/.wine-wordledger}
ENV_FILE=$(dev_env_file)
TOOLCHAIN=${WL_RUST_TOOLCHAIN:-$(pinned_toolchain)}

[[ -n ${TOOLCHAIN// /} ]] || die "Could not read the toolchain pin from rust-toolchain.toml."
[[ $DEV_DIR == /* && $PREFIX == /* ]] || die "Use absolute paths for WL_DEV_DIR and WL_WINEPREFIX."
[[ $PREFIX != / && $PREFIX != "$HOME" ]] || die "Choose a dedicated Wine prefix."
[[ $DEV_DIR != / && $DEV_DIR != "$HOME" ]] || die "Choose a dedicated development directory."
mkdir -p -- "$DEV_DIR/bin"

sudo_apt() {
  if [[ ${WL_PREBUILT_DEV:-} == 1 ]]; then
    local package
    for package in "$@"; do
      [[ $(dpkg-query -W -f='${Status}' "$package" 2>/dev/null) == 'install ok installed' ]] ||
        die "Prebuilt image lacks $package; rebuild the Dev Container."
    done
    return
  fi
  require_cmd sudo
  sudo -n true 2>/dev/null || die "Passwordless sudo is required. Ask the container administrator to grant it; setup never prompts."
  sudo -n apt-get update
  sudo -n apt-get install -y --no-install-recommends "$@"
}

install_base_packages() {
  sudo_apt \
    ca-certificates curl git build-essential pkg-config file age sqlite3 unzip \
    clang lld llvm cmake ninja-build python3 \
    libssl-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
    libxi-dev libxrandr-dev libvulkan-dev libfontconfig1-dev \
    libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libudev-dev libdbus-1-dev \
    flatpak flatpak-builder elfutils gettext xvfb xauth
}

install_wine_packages() {
  sudo_apt wine wine64 fonts-wine libvulkan1 vulkan-tools mesa-vulkan-drivers
}

install_rust() {
  export PATH="${CARGO_HOME:-$HOME/.cargo}/bin:$PATH"
  if ! command -v rustup >/dev/null 2>&1; then
    local installer
    installer=$(mktemp)
    if ! curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o "$installer"; then
      rm -f -- "$installer"
      die "Rustup download failed."
    fi
    if ! sh "$installer" -y --no-modify-path --default-toolchain none; then
      rm -f -- "$installer"
      die "Rustup installation failed."
    fi
    rm -f -- "$installer"
  fi
  if [[ ${WL_PREBUILT_DEV:-} == 1 ]]; then
    rustup run "$TOOLCHAIN" rustc --version >/dev/null ||
      die "Prebuilt image lacks pinned Rust $TOOLCHAIN; pull or rebuild the image."
    local component
    for component in rustfmt clippy; do
      rustup component list --installed --toolchain "$TOOLCHAIN" | grep -q "^$component-" ||
        die "Prebuilt image lacks $component."
    done
    if [[ $mode != linux ]]; then
      rustup target list --installed --toolchain "$TOOLCHAIN" | grep -Fxq x86_64-pc-windows-msvc ||
        die "Prebuilt image lacks the MSVC Rust target."
    fi
    return
  fi
  rustup toolchain install "$TOOLCHAIN" --profile minimal \
    --component rustfmt --component clippy --no-self-update
  [[ $mode == linux ]] || rustup target add --toolchain "$TOOLCHAIN" x86_64-pc-windows-msvc
}

install_cargo_xwin() {
  local installed
  installed=$(cargo_xwin_version)
  if [[ $installed != "cargo-xwin $XWIN_VERSION" ]]; then
    [[ ${WL_PREBUILT_DEV:-} != 1 ]] || die "Prebuilt image has the wrong cargo-xwin version; rebuild it."
    cargo "+$TOOLCHAIN" install cargo-xwin --version "=$XWIN_VERSION" --locked
  fi
}

ensure_clang_cl() {
  local shim="$DEV_DIR/bin/clang-cl"
  command -v clang-cl >/dev/null 2>&1 && return 0
  require_cmd clang
  mkdir -p -- "$DEV_DIR/bin"
  cat >"$shim" <<'SHIM'
#!/usr/bin/env bash
exec clang --driver-mode=cl "$@"
SHIM
  chmod 755 -- "$shim"
  PATH="$DEV_DIR/bin:$PATH" command -v clang-cl >/dev/null 2>&1 ||
    die "clang-cl shim is not executable: $shim"
}

wine_loader() {
  local candidate
  for candidate in /usr/lib/wine/wine64 /usr/bin/wine64; do
    if [[ -x $candidate ]]; then
      printf '%s\n' "$candidate"
      return 0
    fi
  done
  candidate=$(command -v wine64 2>/dev/null || true)
  [[ -n $candidate ]] && { printf '%s\n' "$candidate"; return 0; }
  candidate=$(command -v wine 2>/dev/null || true)
  [[ -n $candidate ]] && { printf '%s\n' "$candidate"; return 0; }
  return 1
}

find_lavapipe() {
  local manifest
  if [[ -n ${WL_LAVAPIPE_ICD:-} ]]; then
    [[ $WL_LAVAPIPE_ICD == /* && -r $WL_LAVAPIPE_ICD ]] || die "Invalid WL_LAVAPIPE_ICD."
    printf '%s\n' "$WL_LAVAPIPE_ICD"
    return
  fi
  manifest=$(find /usr/share/vulkan/icd.d -maxdepth 1 -name 'lvp_icd*.json' \
    ! -name '*i686*' ! -name '*i386*' | sort | head -n 1)
  [[ -n $manifest && -r $manifest ]] || die "No 64-bit Lavapipe manifest. Install mesa-vulkan-drivers."
  printf '%s\n' "$manifest"
}

setup_wine_prefix() {
  local manifest=$1 wine_bin=$2
  mkdir -p -- "$(dirname -- "$PREFIX")"
  if [[ -f $PREFIX/system.reg ]] && ! grep -q '^#arch=win64' "$PREFIX/system.reg"; then
    die "Existing prefix is not a win64 prefix. Select another WL_WINEPREFIX."
  fi
  if [[ ! -f $PREFIX/system.reg ]]; then
    if ! WINEARCH=win64 WINEPREFIX="$PREFIX" WINEDLLOVERRIDES='mscoree,mshtml=' WINEDEBUG="${WINEDEBUG:--all}" \
      "$wine_bin" wineboot --init; then
      command -v wineboot >/dev/null 2>&1 ||
        die "Wine prefix initialisation failed and no wineboot fallback is available."
      WINEARCH=win64 WINEPREFIX="$PREFIX" WINEDLLOVERRIDES='mscoree,mshtml=' WINEDEBUG="${WINEDEBUG:--all}" \
        wineboot --init
    fi
    # wineboot returns before the registry is flushed; wait for wineserver with
    # a hard bound instead of sleeping blindly.
    local wineserver="${wine_bin%/*}/wineserver64"
    if [[ -x $wineserver ]]; then
      WINEPREFIX="$PREFIX" timeout 30 "$wineserver" -w || true
    elif command -v wineserver >/dev/null 2>&1; then
      WINEPREFIX="$PREFIX" timeout 30 wineserver -w || true
    fi
    local attempt
    for ((attempt = 1; attempt <= 40; attempt++)); do
      [[ -f $PREFIX/system.reg ]] && break
      sleep 0.25
    done
    [[ -f $PREFIX/system.reg ]] || die "Wine prefix initialization failed: $PREFIX"
  fi
  require_cmd vulkaninfo
  if ! VK_DRIVER_FILES="$manifest" VK_ICD_FILENAMES="$manifest" env -u DISPLAY -u WAYLAND_DISPLAY vulkaninfo --summary >"$DEV_DIR/vulkaninfo.txt" 2>&1 ||
    ! grep -q 'PHYSICAL_DEVICE_TYPE_CPU' "$DEV_DIR/vulkaninfo.txt"; then
    die "Lavapipe CPU Vulkan probe failed. See $DEV_DIR/vulkaninfo.txt"
  fi
}

write_environment() {
  local manifest=${1:-} wine_bin=${2:-} cargo_bin
  cargo_bin="${CARGO_HOME:-$HOME/.cargo}/bin"
  mkdir -p -- "$DEV_DIR/bin"
  {
    printf '#!/usr/bin/env bash\n'
    printf 'set -Eeuo pipefail\n'
    printf '. %q\n' "$ENV_FILE"
    # shellcheck disable=SC2016 # Expanded by the generated runner at run time.
    printf 'exec "${WL_WINE_BIN:?Wine is not configured; run scripts/setup-dev.sh --accept-sdk-license}" "$@"\n'
  } >"$DEV_DIR/bin/wordledger-wine"
  chmod 755 -- "$DEV_DIR/bin/wordledger-wine"

  {
    printf '# Generated by scripts/setup-dev.sh. Source from a Bash shell in the container.\n'
    printf 'export WL_DEV_DIR=%q\n' "$DEV_DIR"
    printf 'export WL_RUST_TOOLCHAIN=%q\n' "$TOOLCHAIN"
    printf 'export WL_XWIN_VERSION=%q\n' "$XWIN_VERSION"
    printf 'export RUSTUP_TOOLCHAIN=%q\n' "$TOOLCHAIN"
    printf 'export XWIN_ARCH=x86_64\nexport XWIN_CROSS_COMPILER=clang-cl\n'
    printf 'export XWIN_CACHE_DIR=%q\n' "${XWIN_CACHE_DIR:-$DEV_DIR/xwin-cache}"
    [[ -z ${XWIN_SDK_VERSION:-} ]] || printf 'export XWIN_SDK_VERSION=%q\n' "$XWIN_SDK_VERSION"
    [[ -z ${XWIN_CRT_VERSION:-} ]] || printf 'export XWIN_CRT_VERSION=%q\n' "$XWIN_CRT_VERSION"
    # shellcheck disable=SC2016 # $PATH must stay literal in the generated file.
    printf 'case ":$PATH:" in *":%s:"*) ;; *) PATH=%q:"$PATH" ;; esac\n' "$DEV_DIR/bin" "$DEV_DIR/bin"
    # shellcheck disable=SC2016
    printf 'case ":$PATH:" in *":%s:"*) ;; *) PATH=%q:"$PATH" ;; esac\n' "$cargo_bin" "$cargo_bin"
    printf 'export PATH\n'
    if [[ -n $manifest ]]; then
      printf 'export WL_WINEPREFIX=%q\n' "$PREFIX"
      printf 'export WINEPREFIX=%q WINEARCH=win64\n' "$PREFIX"
      printf 'export WL_WINE_BIN=%q\n' "$wine_bin"
      # shellcheck disable=SC2016 # Runtime default, not a setup-time value.
      printf 'export WINEDEBUG="${WINEDEBUG:--all}"\n'
      printf 'export WINEDLLOVERRIDES="mscoree,mshtml="\n'
      printf 'export WL_LAVAPIPE_ICD=%q\n' "$manifest"
      printf 'export VK_DRIVER_FILES=%q VK_ICD_FILENAMES=%q\n' "$manifest" "$manifest"
      printf 'unset VK_ADD_DRIVER_FILES\nexport WGPU_BACKEND=vulkan LIBGL_ALWAYS_SOFTWARE=1\n'
      printf 'export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER=wordledger-wine\n'
    fi
  } >"$ENV_FILE"
}

# SDK-free contract check: the Wine path must return the child exit code and
# must not write to stdout or stderr (CLI and MCP stdio must stay clean).
wine_contract_smoke() {
  local runner=$1 out err status=0
  out=$(mktemp)
  err=$(mktemp)
  "$runner" cmd /c exit 7 >"$out" 2>"$err" || status=$?
  if [[ $status -ne 7 ]]; then
    say "stdout: $(cat "$out")"
    say "stderr: $(cat "$err")"
    rm -f -- "$out" "$err"
    die "Wine exit-code contract failed: expected 7, got $status."
  fi
  if [[ -s $out ]]; then
    rm -f -- "$out" "$err"
    die "Wine wrote to stdout; CLI/MCP stdio would be contaminated."
  fi
  if [[ -s $err ]]; then
    say "stderr: $(cat "$err")"
    rm -f -- "$out" "$err"
    die "Wine wrote to stderr; the runner contract requires a clean stream."
  fi
  rm -f -- "$out" "$err"
  say "PASS: Wine runner preserves exit status and keeps stdout/stderr clean."
}

require_container

if [[ $mode == full ]]; then
  if [[ -z $accept && ! -r $(ms_license_marker) ]]; then
    say "cargo-xwin downloads Microsoft SDK/CRT components."
    say "Review the licence terms: $MS_SDK_LICENSE_URL"
    if [[ -t 0 ]]; then
      read -r -p "Accept the Microsoft SDK/CRT terms? [y/N] " reply
      [[ $reply == y || $reply == Y || $reply == yes ]] || die "Licence not accepted."
      accept=1
    else
      die "Non-interactive run: rerun with --accept-sdk-license after reviewing the terms."
    fi
  fi
  if [[ -n $accept ]]; then
    require_ms_license --accept-sdk-license
  else
    require_ms_license
  fi
fi

if [[ $mode != wine ]]; then
  say "Installing base packages..."
  install_base_packages
  say "Installing Rust $TOOLCHAIN..."
  install_rust
fi

manifest=
wine_bin=
if [[ $mode != linux ]]; then
  say "Installing Wine and Lavapipe..."
  install_wine_packages
  wine_bin=$(wine_loader) || die "No 64-bit Wine loader found. Install wine64."
  if [[ $mode == full ]]; then
    say "Installing cargo-xwin $XWIN_VERSION..."
    ensure_clang_cl
    install_cargo_xwin
  fi
  manifest=$(find_lavapipe)
  say "Initialising Wine prefix $PREFIX with $wine_bin..."
  setup_wine_prefix "$manifest" "$wine_bin"
fi

if [[ $mode == linux && -r $ENV_FILE ]] && grep -q '^export WL_WINE_BIN=' "$ENV_FILE"; then
  say "Preserving the existing Wine environment: $ENV_FILE"
else
  write_environment "$manifest" "$wine_bin"
fi

if [[ $mode != linux ]]; then
  wine_contract_smoke "$DEV_DIR/bin/wordledger-wine"
fi

say ""
say "PASS: setup complete ($mode mode)."
say "Toolchain: $TOOLCHAIN"
[[ -z $manifest ]] || say "Wine prefix: $PREFIX"
[[ -z $manifest ]] || say "Wine loader: $wine_bin"
[[ -z $manifest ]] || say "Lavapipe ICD: $manifest"
say "Load the environment: source \"$ENV_FILE\""
[[ $mode == full ]] || say "MSVC cross-build was skipped; rerun with --accept-sdk-license to add it."
