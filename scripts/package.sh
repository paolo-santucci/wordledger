#!/usr/bin/env bash
# Package the four WordLegger executables.
#
# Flatpak builds stage only git-tracked build inputs (the workspace members,
# templates, locales and desktop entry) and the vendored crates, so private data
# and unrelated session artifacts never enter the sandbox. The Windows installer is generated from the four MSVC binaries
# with Inno Setup; it is normally produced by the native Windows CI job.
set -Eeuo pipefail
# shellcheck disable=SC1091
. "$(dirname -- "${BASH_SOURCE[0]}")/common.sh"
cd "$(repo_root)"
require_locked

MANIFEST=packaging/flatpak/io.github.paolosantucci.WordLegger.json
FLATPAK_STAGE="$PWD/dist/flatpak-source"
FLATPAK_BUILD="$PWD/flatpak-build"
FLATPAK_REPO="$PWD/.flatpak-repo"

usage() {
  cat <<'HELP'
Usage: scripts/package.sh {flatpak|sources|windows}

  flatpak  Build the Flatpak from a minimal staging directory and install the
           four executables and desktop entry.
  sources  List the tracked files that the flatpak command stages (vendor/ is
           staged in addition).
  windows  Build the Inno Setup installer from the four MSVC executables.
           Requires Inno Setup (native Windows).
HELP
}

app_version() {
  sed -n 's/^version[[:space:]]*=[[:space:]]*"\([^"]*\)".*/\1/p' Cargo.toml | head -n 1
}

# rust-toolchain.toml is deliberately not listed: the Flatpak SDK extension
# supplies its own Rust, and rustup must not try to download the pinned
# toolchain inside the offline sandbox.
list_flatpak_sources() {
  git ls-files -- Cargo.toml Cargo.lock 'apps/*' 'crates/*' 'locales/*.po' \
    'templates/*' 'packaging/flatpak/*.desktop' \
    'tests/fixtures/schema/v3-rows.sql'
}

stage_flatpak_sources() {
  local item
  [[ $FLATPAK_STAGE == "$PWD/dist/flatpak-source" ]] || die "Unexpected Flatpak staging path."
  [[ -d vendor ]] || die "vendor/ missing. Run: cargo vendor --locked vendor"
  rm -rf -- "$FLATPAK_STAGE"
  mkdir -p -- "$FLATPAK_STAGE"
  local -a sources
  mapfile -t sources < <(list_flatpak_sources)
  [[ ${#sources[@]} -gt 0 ]] || die "No tracked build sources to package."
  for item in "${sources[@]}" vendor; do
    [[ -e $item && ! -L $item ]] || die "Invalid Flatpak input: $item"
    cp -a --parents -- "$item" "$FLATPAK_STAGE/"
  done
  [[ -f "$FLATPAK_STAGE/packaging/flatpak/io.github.paolosantucci.WordLegger.desktop" ]] ||
    die "Flatpak desktop entry missing from the staging area."
}

package_flatpak() {
  require_cmd flatpak-builder
  command -v eu-strip >/dev/null 2>&1 || die "Flatpak needs eu-strip. Install elfutils in the Ubuntu container."
  if command -v python3 >/dev/null 2>&1; then
    python3 -m json.tool "$MANIFEST" >/dev/null || die "Invalid Flatpak manifest JSON: $MANIFEST"
  fi
  stage_flatpak_sources
  say "Building Flatpak from staged sources..."
  flatpak-builder --force-clean --repo="$FLATPAK_REPO" "$FLATPAK_BUILD" "$MANIFEST"
  local bin
  for bin in wordlegger wordlegger-cli wordlegger-mcp wordlegger-render-worker; do
    [[ -x "$FLATPAK_BUILD/files/bin/$bin" ]] || die "Flatpak build did not install $bin"
  done
  [[ -f "$FLATPAK_BUILD/files/share/applications/io.github.paolosantucci.WordLegger.desktop" ]] ||
    die "Flatpak build did not install the desktop entry"
  say "PASS: Flatpak built with all four executables."
}

package_windows() {
  local dir exe iscc
  case $(uname -s) in
    MINGW* | MSYS* | CYGWIN*) dir=target/release ;;
    *)
      for exe in wordlegger wordlegger-cli wordlegger-mcp wordlegger-render-worker; do
        [[ -f "target/x86_64-pc-windows-msvc/release/$exe.exe" ]] ||
          die "Missing target/x86_64-pc-windows-msvc/release/$exe.exe. Run scripts/build.sh windows --release first."
      done
      say "All four cross-compiled executables are present."
      say "The installer sources target\\release and must be built on native Windows (CI does this)."
      exit 3
      ;;
  esac
  for exe in wordlegger wordlegger-cli wordlegger-mcp wordlegger-render-worker; do
    [[ -f "$dir/$exe.exe" ]] || die "Missing $dir/$exe.exe. Run cargo build --workspace --release --locked on Windows first."
  done
  iscc=${ISCC:-}
  if [[ -z $iscc ]] && command -v iscc >/dev/null 2>&1; then
    iscc=$(command -v iscc)
  fi
  if [[ -z $iscc && -f "/c/Program Files (x86)/Inno Setup 6/ISCC.exe" ]]; then
    iscc="/c/Program Files (x86)/Inno Setup 6/ISCC.exe"
  fi
  if [[ -z $iscc ]]; then
    say "Inno Setup is not available. Install it on native Windows or set ISCC."
    exit 3
  fi
  [[ -x $iscc || -f $iscc ]] || die "ISCC not found: $iscc"
  "$iscc" "/DAppVersion=$(app_version)" packaging/windows/wordlegger.iss
  compgen -G "dist/*.exe" >/dev/null || die "Inno Setup did not produce an installer in dist/"
  say "PASS: Windows installer built in dist/."
}

case ${1:-} in
  flatpak) package_flatpak ;;
  sources) list_flatpak_sources ;;
  windows) package_windows ;;
  -h | --help) usage ;;
  *) usage >&2; exit 2 ;;
esac
