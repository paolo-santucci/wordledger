#!/usr/bin/env bash
# shellcheck disable=SC2317,SC2329 # hooks and helpers are called by the framework
#
# container/smoke-test.sh — installed as `wordlegger-smoke-test`. The common
# checks (user, environment, git, gh, git-filter-repo, vim, ripgrep and just
# exercised, host integration, the checkout) come from
# container/common/lib/smoke.sh; this file adds WordLegger's. Levels, each
# one including the previous:
#
#   (default)   image: the pinned Rust toolchain with rustfmt, Clippy,
#               rust-analyzer, the MSVC target and cargo-xwin (a crate is
#               built and run), age (an encryption round trip), the pinned Typst
#               CLI (a document is compiled), PyYAML, a sqlite3 that can .recover, the native GUI
#               build dependencies, Lavapipe
#               (a CPU Vulkan device), Wine, the Flatpak runtimes, Xvfb, D-Bus,
#               the crate cache seed, the per-user environment if
#               wordlegger-bootstrap has written it (a warning if not). No
#               repository, no network.
#   --project   also the checkout: its toolchain is installed, Cargo.lock is
#               committed and resolves offline for both targets,
#               scripts/doctor.sh, rustfmt, the architecture boundaries, the
#               SDK-free probe check and cargo check of the whole workspace.
#   --full      also what the native CI job runs on Linux: strict Clippy, the
#               workspace tests and the release build of the four
#               executables; with the Microsoft SDK/CRT licence accepted, also
#               scripts/doctor.sh windows and the Windows workspace build.
#
# Exit status: 0 when every check passed (warnings allowed), 1 otherwise.

CC_PROJECT=wordlegger
CC_ENV_VARS=(RUSTUP_HOME WL_PREBUILT_DEV)
CC_EXTRA_TOOLS=(curl jq shellcheck python3 sqlite3 unzip age age-keygen typst cargo rustc cargo-xwin clang clang-cl lld cmake ninja pkg-config gdb wine vulkaninfo qpdf pdfinfo flatpak flatpak-builder xvfb-run dbus-run-session bash)
CC_ROOT="${CC_ROOT:-/usr/local/lib/common-container}"

cc_is_checkout() {
    [[ -n "$1" && -f "$1/Cargo.toml" && -f "$1/scripts/setup-dev.sh" ]] \
        && grep -q 'development setup for WordLegger' "$1/scripts/setup-dev.sh"
}

# shellcheck source=lib/smoke.sh
. "$CC_ROOT/lib/smoke.sh"
# shellcheck source=stacks/rust/smoke.sh
. "$CC_ROOT/stacks/rust/smoke.sh"

WL_DEV_DIR="${WL_DEV_DIR:-$HOME/.local/share/wordlegger-dev}"
WL_XWIN_VERSION=0.23.1
WL_TYPST_VERSION=0.14.2

shellcheck_works() {
    printf '#!/usr/bin/env bash\necho "ok"\n' > "$CC_WORK/s.sh" && shellcheck "$CC_WORK/s.sh"
}

age_works() {
    local recipient
    age-keygen -o "$CC_WORK/age.key" \
        && recipient=$(age-keygen -y "$CC_WORK/age.key") \
        && printf 'smoke\n' >"$CC_WORK/age.txt" \
        && age -r "$recipient" -o "$CC_WORK/age.enc" "$CC_WORK/age.txt" \
        && [[ "$(age -d -i "$CC_WORK/age.key" "$CC_WORK/age.enc")" == smoke ]]
}

typst_works() {
    printf '= Smoke\n' >"$CC_WORK/smoke.typ" \
        && typst compile "$CC_WORK/smoke.typ" "$CC_WORK/smoke.pdf" \
        && [[ -s "$CC_WORK/smoke.pdf" ]]
}

lavapipe_works() {
    local out
    # No display: this checks the driver, and vulkaninfo exits non-zero when
    # DISPLAY or WAYLAND_DISPLAY names a server it cannot reach.
    out=$(env -u DISPLAY -u WAYLAND_DISPLAY \
            VK_DRIVER_FILES="$1" VK_ICD_FILENAMES="$1" vulkaninfo --summary 2>&1) \
        && grep -q 'PHYSICAL_DEVICE_TYPE_CPU' <<<"$out"
}

cc_smoke_image() {
    local xv tv pc lavapipe ref prefix
    cc_check "shellcheck lints a script" shellcheck_works
    cc_check "age encrypts and decrypts with a generated identity" age_works
    tv=$(typst --version 2>/dev/null)
    if [[ "$tv" == "typst $WL_TYPST_VERSION "* ]]; then
        cc_ok "$tv (the version the CI tests expect)"
    else
        cc_bad "typst" "typst is '${tv:-missing}', the tests expect $WL_TYPST_VERSION"
    fi
    cc_check "typst compiles a document to PDF" typst_works
    cc_check "python3 imports yaml (PyYAML)" python3 -c 'import yaml'
    cc_check "sqlite3 can .recover (sqlite_dbpage)" sqlite3 :memory: 'SELECT count(*) FROM sqlite_dbpage'
    cc_rust_smoke rustfmt clippy rust-analyzer --target x86_64-pc-windows-msvc
    xv=$(cargo-xwin --version 2>/dev/null)
    if [[ "$xv" == "cargo-xwin $WL_XWIN_VERSION" ]]; then
        cc_ok "$xv (the version scripts/setup-dev.sh expects)"
    else
        cc_bad "cargo-xwin" "cargo-xwin is '${xv:-missing}', scripts/setup-dev.sh expects $WL_XWIN_VERSION"
    fi

    cc_section "GUI dependencies, Vulkan, Wine and Flatpak"
    for pc in xkbcommon wayland-client x11 xcursor xi xrandr vulkan fontconfig xcb libudev dbus-1 openssl; do
        if pkg-config --exists "$pc"; then
            cc_ok "pkg-config finds $pc $(pkg-config --modversion "$pc")"
        else
            cc_bad "pkg-config $pc" "pkg-config cannot find $pc"
        fi
    done
    lavapipe=$(find /usr/share/vulkan/icd.d -maxdepth 1 -name 'lvp_icd*.json' ! -name '*i686*' ! -name '*i386*' 2>/dev/null | sort | head -n 1)
    if [[ -n "$lavapipe" ]]; then
        cc_check "Lavapipe exposes a CPU Vulkan device ($lavapipe)" lavapipe_works "$lavapipe"
    else
        cc_bad "Lavapipe" "no 64-bit Lavapipe ICD in /usr/share/vulkan/icd.d (mesa-vulkan-drivers)"
    fi
    cc_check "wine runs (--version, no prefix needed)" wine --version
    for ref in org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 org.freedesktop.Sdk.Extension.rust-stable//25.08; do
        cc_check "Flatpak runtime installed: $ref" flatpak info --system "$ref"
    done
    # shellcheck disable=SC2016 # expanded by the inner shell, on purpose
    cc_check "Xvfb starts a display (xvfb-run)" xvfb-run -a sh -c 'test -n "$DISPLAY"'
    # shellcheck disable=SC2016 # expanded by the inner shell, on purpose
    cc_check "a private session D-Bus starts (dbus-run-session)" dbus-run-session -- sh -c 'test -n "$DBUS_SESSION_BUS_ADDRESS"'

    # Written by wordlegger-bootstrap (scripts/setup-dev.sh): a warning for
    # the image alone, required from --project on.
    cc_section "Per-user environment"
    if [[ -r "$WL_DEV_DIR/env.sh" ]]; then
        cc_ok "development environment written ($WL_DEV_DIR/env.sh)"
        if grep -q '^export WL_WINE_BIN=' "$WL_DEV_DIR/env.sh"; then
            prefix=$(sed -n 's/^export WL_WINEPREFIX=//p' "$WL_DEV_DIR/env.sh")
            prefix=${prefix//\'/}
            if [[ -n "$prefix" && -f "$prefix/system.reg" ]]; then
                cc_ok "Wine prefix initialised ($prefix)"
            else
                cc_bad "Wine prefix" "env.sh names a Wine prefix that does not exist (${prefix:-?}): run 'wordlegger-bootstrap'"
            fi
        else
            cc_ok "Linux-only environment (no Wine prefix configured)"
        fi
    else
        cc_missing "environment" "no $WL_DEV_DIR/env.sh yet: run 'wordlegger-bootstrap'"
    fi
    if [[ -r "$WL_DEV_DIR/ms-sdk-license-accepted" ]]; then
        cc_ok "Microsoft SDK/CRT licence accepted (Windows cross-builds enabled)"
    else
        cc_warn "Microsoft SDK/CRT licence not accepted: Windows cross-builds are off ('wordlegger-bootstrap --accept-sdk-license')"
    fi
}

# --project and --full, run inside the checkout.
cc_smoke_project() {
    local bin
    cc_section "WordLegger checkout"
    cc_rust_project_smoke --locked --target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc
    if git ls-files --error-unmatch Cargo.lock >/dev/null 2>&1; then
        cc_ok "Cargo.lock is committed"
    else
        cc_bad "Cargo.lock" "Cargo.lock is not tracked by git"
    fi

    cc_section "Repository checks"
    cc_check "scripts/doctor.sh linux" bash scripts/doctor.sh linux
    cc_check "cargo fmt --check" cargo fmt --all -- --check
    cc_check "python3 tests/check_architecture.py" python3 tests/check_architecture.py
    cc_check "scripts/dev-smoke.sh check-native (SDK-free probe check)" bash scripts/dev-smoke.sh check-native
    cc_check "cargo check --workspace --all-targets --locked" cargo check --workspace --all-targets --locked

    if cc_level_at_least full; then
        cc_section "Full verification (the native Linux CI job)"
        cc_check "cargo clippy -D warnings" cargo clippy --workspace --all-targets --locked -- -D warnings
        cc_check "cargo test --workspace --locked" cargo test --workspace --locked
        cc_check "cargo build --workspace --release --locked" cargo build --workspace --release --locked
        for bin in wordlegger wordlegger-cli wordlegger-mcp wordlegger-render-worker; do
            cc_check "release executable built: $bin" test -x "target/release/$bin"
        done
        if [[ -r "$WL_DEV_DIR/ms-sdk-license-accepted" ]]; then
            cc_section "Windows (Microsoft SDK/CRT licence accepted)"
            cc_check "scripts/doctor.sh windows" bash scripts/doctor.sh windows
            cc_check "scripts/build.sh windows" bash scripts/build.sh windows
        else
            cc_warn "Windows cross-build not checked: the Microsoft SDK/CRT licence is not accepted"
        fi
    fi
}

cc_smoke_main "$@"
