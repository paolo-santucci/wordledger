#!/usr/bin/env bash
set -euo pipefail
source "$HOME/.local/share/wordlegger-dev/env.sh"
for c in rustc cargo clang-cl lld-link llvm-lib wine vulkaninfo python3; do command -v "$c"; done
rustc --version
cargo xwin --version
rustup target list --installed | grep -Fx x86_64-pc-windows-msvc
wine --version
test -r "$VK_DRIVER_FILES"
vulkaninfo --summary
printf 'Display: %s / %s\n' "${DISPLAY:-unset}" "${WAYLAND_DISPLAY:-unset}"
