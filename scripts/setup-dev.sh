#!/usr/bin/env bash
set -Eeuo pipefail
[[ $EUID -ne 0 ]] || { echo "Run as your normal container user" >&2; exit 1; }
. /etc/os-release
[[ $ID == ubuntu && $(uname -m) == x86_64 ]] || { echo "Existing x86-64 Ubuntu container required" >&2; exit 1; }
if [[ ! -e /run/.containerenv && ! -e /.dockerenv && -z ${CONTAINER_ID:-} && -z ${container:-} && -z ${DISTROBOX_ENTER_PATH:-} ]] && ! systemd-detect-virt --container --quiet 2>/dev/null; then
  echo "Enter the existing Ubuntu container first" >&2; exit 1
fi
if [[ ${1:-} != --accept-sdk-license ]]; then
  echo "Review Microsoft SDK/CRT terms: https://go.microsoft.com/fwlink/?LinkId=2086102"
  read -r -p "Accept these terms? [y/N] " answer
  [[ $answer == y || $answer == Y ]] || exit 1
fi
sudo apt-get update
sudo apt-get install -y --no-install-recommends ca-certificates curl git build-essential pkg-config clang lld llvm cmake ninja-build python3 file libssl-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev libxi-dev libxrandr-dev libvulkan-dev libfontconfig1-dev libudev-dev libdbus-1-dev libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev libasound2-dev wine wine64 fonts-wine mesa-vulkan-drivers libvulkan1 vulkan-tools flatpak flatpak-builder gettext
export PATH="$HOME/.cargo/bin:$PATH"
if ! command -v rustup >/dev/null; then
  installer=$(mktemp)
  trap 'rm -f "$installer"' EXIT
  curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o "$installer"
  sh "$installer" -y --no-modify-path --default-toolchain none
fi
rustup toolchain install stable --profile minimal
rustup component add --toolchain stable rustfmt clippy
rustup target add --toolchain stable x86_64-pc-windows-msvc
cargo +stable install cargo-xwin --version '=0.23.1' --locked
dev="$HOME/.local/share/wordlegger-dev"
mkdir -p "$dev" "$dev/bin"
icd=$(find /usr/share/vulkan/icd.d -maxdepth 1 -name 'lvp_icd*.json' ! -name '*i686*' ! -name '*i386*' | sort | head -n 1)
[[ -n $icd && -f $icd ]] || { echo "Lavapipe manifest missing" >&2; exit 1; }
cat > "$dev/bin/wordlegger-wine" <<'RUNNER'
#!/usr/bin/env bash
set -euo pipefail
source "$HOME/.local/share/wordlegger-dev/env.sh"
exec wine "$@"
RUNNER
chmod +x "$dev/bin/wordlegger-wine"
{
  printf 'export PATH=%q:$PATH\n' "$dev/bin:$HOME/.cargo/bin"
  printf 'export WINEPREFIX=%q\n' "$HOME/.wine-wordlegger"
  printf 'export VK_DRIVER_FILES=%q\n' "$icd"
  printf 'export VK_ICD_FILENAMES=%q\n' "$icd"
  printf 'export CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_RUNNER=%q\n' "$dev/bin/wordlegger-wine"
  printf 'export XWIN_CACHE_DIR=%q\n' "$dev/xwin-cache"
  printf 'export XWIN_ARCH=x86_64\nexport WGPU_BACKEND=vulkan\nexport WINEDEBUG=-all\n'
} > "$dev/env.sh"
source "$dev/env.sh"
if [[ ! -f $WINEPREFIX/system.reg ]]; then
  WINEARCH=win64 wineboot --init
fi
vulkaninfo --summary
printf 'Setup complete. Run: source %q\n' "$dev/env.sh"
