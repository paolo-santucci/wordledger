#!/usr/bin/env bash

# The *_works helpers below are called indirectly through check(); shellcheck
# cannot see that and reports them as unreachable (SC2317) or never invoked
# (SC2329, newer releases).
# shellcheck disable=SC2317,SC2329
#
# container/smoke-test.sh — health checks for the WordLegger development
# container. Installed in the image as `wordlegger-smoke-test`.
#
# Levels, each one including the previous:
#
#   (default)   image: user, locale, required tools (exercised, not just found
#               on PATH), the pinned Rust toolchain with rustfmt, Clippy,
#               rust-analyzer, the MSVC target and cargo-xwin (a crate is
#               built and run), the native GUI build dependencies, Lavapipe
#               (a CPU Vulkan device), Wine, the Flatpak runtimes, Xvfb, D-Bus,
#               the crate cache seed, the per-user environment if
#               wordlegger-bootstrap has written it (a warning if not), and
#               what the host passed in (display, GPU render node, session
#               bus). No repository, no network.
#   --project   also the checkout in the current directory (or --repo DIR):
#               git can read it, its toolchain is installed, Cargo.lock
#               resolves offline for both targets, scripts/doctor.sh, rustfmt,
#               the architecture boundaries, the SDK-free probe check and
#               cargo check of the whole workspace.
#   --full      also what the native CI job runs on Linux: strict Clippy, the
#               workspace tests and the release build of the four
#               executables; with the Microsoft SDK/CRT licence accepted, also
#               scripts/doctor.sh windows and the Windows workspace build.
#
# Exit status: 0 when every check passed (warnings allowed), 1 otherwise.
# Every failing check prints what is wrong; the run does not stop at the first
# failure, so one invocation reports everything that needs fixing.

set -uo pipefail

LEVEL="image"
REPO_DIR=""

usage() {
    cat <<'USAGE'
Usage: wordlegger-smoke-test [--project | --full] [--repo DIR]

  (no flag)    check the image and what the host passed in (display, GPU, bus)
  --project    also check the repository: doctor, fmt, architecture, cargo check
  --full       also Clippy, the tests and the release build (and Windows, if
               the Microsoft SDK/CRT licence was accepted)
  --repo DIR   repository to check (default: the git top level of the current
               directory)
  -h, --help   show this help
USAGE
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --project)  LEVEL="project" ;;
        --full)     LEVEL="full" ;;
        --repo)     [[ $# -ge 2 ]] || { echo "--repo needs a directory" >&2; exit 2; }
                    REPO_DIR="$2"; shift ;;
        --repo=*)   REPO_DIR="${1#*=}" ;;
        -h|--help)  usage; exit 0 ;;
        *)          echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

# ---------------------------------------------------------------------------
# Environment defaults. The image sets most of these with ENV, but `su -`, SSH
# and some terminal integrations can drop them. Record which ones the calling
# shell lacked (reported below), then load the image's defaults so the rest
# of the checks test the installation rather than the entry point.
# ---------------------------------------------------------------------------
MISSING_ENV=()
for v in RUSTUP_HOME WL_PREBUILT_DEV; do
    [[ -n "${!v:-}" ]] || MISSING_ENV+=("$v")
done
PROFILE=/etc/profile.d/10-wordlegger.sh
[[ -r "$PROFILE" ]] || PROFILE="$(dirname "$(readlink -f "$0")")/profile.sh"
# shellcheck source-path=SCRIPTDIR source=profile.sh
[[ -r "$PROFILE" ]] && . "$PROFILE"

# ---------------------------------------------------------------------------
# Reporting
# ---------------------------------------------------------------------------
PASS=0
FAIL=0
WARN=0
FAILED_CHECKS=()

if [[ -t 1 ]]; then
    C_OK=$'\e[32m'; C_FAIL=$'\e[31m'; C_WARN=$'\e[33m'; C_HEAD=$'\e[1m'; C_OFF=$'\e[0m'
else
    C_OK=""; C_FAIL=""; C_WARN=""; C_HEAD=""; C_OFF=""
fi

section() { printf '\n%s== %s ==%s\n' "$C_HEAD" "$*" "$C_OFF"; }
ok()      { PASS=$((PASS + 1)); printf '  %sPASS%s  %s\n' "$C_OK" "$C_OFF" "$*"; }
warn()    { WARN=$((WARN + 1)); printf '  %sWARN%s  %s\n' "$C_WARN" "$C_OFF" "$*"; }
# bad <check name> [explanation]: the explanation, when given, is what is printed.
bad()     { FAIL=$((FAIL + 1)); FAILED_CHECKS+=("[$1]"); printf '  %sFAIL%s  %s\n' "$C_FAIL" "$C_OFF" "${2:-$1}"; }

# check <description> <command...>: PASS when the command exits 0. On failure
# the last lines of its output are shown so the cause is visible.
check() {
    local desc="$1"; shift
    local out
    if out=$("$@" 2>&1); then
        ok "$desc"
    else
        bad "$desc"
        printf '%s\n' "$out" | tail -n 15 | sed 's/^/        | /'
    fi
}

# tool_version <tool>: the first output line that carries a version number.
tool_version() {
    local flag="--version"
    case "$1" in pdfinfo) flag="-v" ;; dbus-run-session|xvfb-run|clang-cl|vulkaninfo) echo "(present)"; return ;; esac
    local out line
    out=$("$1" "$flag" 2>&1)
    # Capture first: grep -m 1 on a pipe could SIGPIPE the tool under pipefail.
    line=$(grep -m 1 -E '[0-9]+\.[0-9]+|[0-9a-f]{12}' <<<"$out")
    echo "${line:-(no version output)}"
}

WORK=$(mktemp -d "${TMPDIR:-/tmp}/wordlegger-smoke.XXXXXX")
trap 'rm -rf "$WORK"' EXIT

# ---------------------------------------------------------------------------
# 1. User and shell environment
# ---------------------------------------------------------------------------
section "User and environment"

if [[ "$(id -u)" -ne 0 ]]; then
    ok "running as non-root user '$(id -un)' (uid $(id -u))"
else
    bad "non-root user" "running as root: start the container as the development user (uid 1000)"
fi

if [[ -n "${HOME:-}" && -d "$HOME" && -w "$HOME" ]]; then
    ok "HOME ($HOME) exists and is writable"
else
    bad "writable HOME" "HOME '${HOME:-<unset>}' is missing or not writable"
fi

if [[ ${#MISSING_ENV[@]} -eq 0 ]]; then
    ok "image environment variables present in this shell"
elif [[ -r /etc/profile.d/10-wordlegger.sh ]]; then
    warn "this shell lacked ${MISSING_ENV[*]} (entered without the image's ENV: su -, SSH, a terminal integration?). Defaults loaded for this run; open a login shell (bash -l) to get them in your shell"
else
    bad "image environment" "this shell lacks ${MISSING_ENV[*]} and the image has no /etc/profile.d/10-wordlegger.sh: pull a newer image"
fi

charmap=$(locale charmap 2>/dev/null || true)
if [[ "$charmap" == "UTF-8" ]]; then
    ok "locale charmap is UTF-8 (LANG=${LANG:-unset})"
else
    bad "UTF-8 locale" "locale charmap is '$charmap', expected UTF-8"
fi

# ---------------------------------------------------------------------------
# 2. Command-line tools: each one is exercised, not only located.
# ---------------------------------------------------------------------------
section "Command-line tools"

for tool in git gh git-filter-repo vim rg curl jq shellcheck python3 sqlite3 cargo rustc cargo-xwin clang clang-cl lld cmake ninja pkg-config gdb wine vulkaninfo qpdf pdfinfo flatpak flatpak-builder xvfb-run dbus-run-session bash; do
    if command -v "$tool" >/dev/null 2>&1; then
        ok "$tool on PATH: $(tool_version "$tool")"
    elif [[ "$tool" == git-filter-repo ]] && git filter-repo --version >/dev/null 2>&1; then
        # Fedora installs it in git's exec path, not on PATH.
        ok "git-filter-repo in git's exec path: $(git filter-repo --version 2>&1)"
    else
        bad "$tool installed" "$tool not found on PATH"
    fi
done

# git: create a repository and a commit.
git_works() {
    local r="$WORK/git-basic"
    git init -q -b main "$r" \
        && printf 'hello\n' > "$r/a.txt" \
        && git -C "$r" add a.txt \
        && git -C "$r" -c user.name=smoke -c user.email=smoke@example.invalid commit -q -m init \
        && [[ "$(git -C "$r" rev-list --count HEAD)" == 1 ]]
}
check "git can init, add and commit" git_works

# git-filter-repo: rewrite history to drop a path and confirm it is gone.
filter_repo_works() {
    local r="$WORK/git-filter"
    git init -q -b main "$r" || return 1
    printf 'keep\n' > "$r/keep.txt"
    printf 'secret\n' > "$r/secret.txt"
    git -C "$r" add . || return 1
    git -C "$r" -c user.name=smoke -c user.email=smoke@example.invalid commit -q -m init || return 1
    git -C "$r" filter-repo --force --quiet --invert-paths --path secret.txt || return 1
    [[ -z "$(git -C "$r" log --all --format= --name-only -- secret.txt)" ]] \
        && [[ -n "$(git -C "$r" ls-files keep.txt)" ]]
}
check "git filter-repo rewrites history (drops a path)" filter_repo_works

# ripgrep: find a known line, and only that line.
rg_works() {
    local d="$WORK/rg"
    mkdir -p "$d" \
        && printf 'alpha\nneedle 42\nomega\n' > "$d/f.txt" \
        && [[ "$(rg --no-filename --no-line-number 'needle \d+' "$d")" == "needle 42" ]]
}
check "ripgrep finds a pattern" rg_works

# vim: edit a file headlessly (Ex mode, no user vimrc) and check the result.
vim_works() {
    local f="$WORK/vim.txt"
    printf 'one\n' > "$f" \
        && vim -N -u NONE -i NONE -es -c 'normal! Gotwo' -c 'wq' "$f" </dev/null \
        && [[ "$(cat "$f")" == $'one\ntwo' ]]
}
check "vim edits a file in Ex mode" vim_works

# gh: the binary works offline; authentication is the bootstrap script's job.
check "gh runs (help, no network)" gh help
if gh auth status >/dev/null 2>&1 || [[ -n "${GH_TOKEN:-}${GITHUB_TOKEN:-}" ]]; then
    ok "gh is authenticated (or a GH_TOKEN/GITHUB_TOKEN is set)"
else
    warn "gh is not authenticated: run 'wordlegger-bootstrap' (or 'gh auth login') when you need GitHub"
fi

shellcheck_works() {
    printf '#!/usr/bin/env bash\necho "ok"\n' > "$WORK/s.sh" && shellcheck "$WORK/s.sh"
}
check "shellcheck lints a script" shellcheck_works

# ---------------------------------------------------------------------------
# 3. Rust, the MSVC target and cargo-xwin
# ---------------------------------------------------------------------------
section "Rust"

IMAGE_TOOLCHAIN=$(cat "${RUSTUP_HOME:-/opt/rustup}/wordlegger-toolchain" 2>/dev/null || true)
rv=$(rustc --version 2>/dev/null | awk '{print $2}')
if [[ -z "$rv" ]]; then
    bad "rustc" "rustc does not run (RUSTUP_HOME=${RUSTUP_HOME:-<unset>})"
elif [[ -z "$IMAGE_TOOLCHAIN" ]]; then
    warn "rustc $rv (the image does not record its toolchain pin)"
elif [[ "$rv" == "$IMAGE_TOOLCHAIN" ]]; then
    ok "rustc $rv, the toolchain the image was built for"
else
    warn "rustc is $rv, the image was built for $IMAGE_TOOLCHAIN (a rust-toolchain.toml override?)"
fi
if [[ -n "$IMAGE_TOOLCHAIN" ]]; then
    components=$(rustup component list --installed --toolchain "$IMAGE_TOOLCHAIN" 2>/dev/null)
    for component in rustfmt clippy rust-analyzer; do
        if grep -q "^$component" <<<"$components"; then
            ok "component installed: $component"
        else
            bad "component $component" "the $IMAGE_TOOLCHAIN toolchain lacks $component"
        fi
    done
    if rustup target list --installed --toolchain "$IMAGE_TOOLCHAIN" 2>/dev/null | grep -qx x86_64-pc-windows-msvc; then
        ok "Rust target installed: x86_64-pc-windows-msvc"
    else
        bad "MSVC target" "the x86_64-pc-windows-msvc target is not installed"
    fi
fi
xv=$(cargo-xwin --version 2>/dev/null)
if [[ "$xv" == "cargo-xwin 0.23.1" ]]; then
    ok "$xv (the version scripts/setup-dev.sh expects)"
else
    bad "cargo-xwin" "cargo-xwin is '${xv:-missing}', scripts/setup-dev.sh expects 0.23.1"
fi

# Build and run a crate offline: compiler, linker and std work for this user.
cargo_works() {
    local d="$WORK/hello"
    mkdir -p "$d/src" \
        && printf '[package]\nname = "hello"\nversion = "0.1.0"\nedition = "2021"\n' > "$d/Cargo.toml" \
        && printf 'fn main() { println!("{}", (1..=3).sum::<u32>()); }\n' > "$d/src/main.rs" \
        && [[ "$(cd "$d" && cargo run --quiet --offline 2>&1)" == "6" ]]
}
check "cargo builds and runs a crate (offline)" cargo_works

CARGO_DIR="${CARGO_HOME:-$HOME/.cargo}"
if compgen -G "/opt/cargo-seed/registry/cache/*/*.crate" >/dev/null; then
    ok "crate cache seeded in the image ($(compgen -G '/opt/cargo-seed/registry/cache/*/*.crate' | wc -l) crates, Linux and Windows)"
    if compgen -G "$CARGO_DIR/registry/cache/*/*.crate" >/dev/null; then
        ok "crate cache present in $CARGO_DIR"
    else
        warn "$CARGO_DIR has no crates yet: run 'wordlegger-bootstrap' (copies the seed) or the first build downloads them"
    fi
else
    bad "crate seed" "no crate cache under /opt/cargo-seed: rebuild or pull the image"
fi

# ---------------------------------------------------------------------------
# 4. GUI build dependencies, Vulkan, Wine, Flatpak
# ---------------------------------------------------------------------------
section "GUI dependencies, Vulkan, Wine and Flatpak"

for pc in xkbcommon wayland-client x11 xcursor xi xrandr vulkan fontconfig xcb libudev dbus-1 openssl; do
    if pkg-config --exists "$pc"; then
        ok "pkg-config finds $pc $(pkg-config --modversion "$pc")"
    else
        bad "pkg-config $pc" "pkg-config cannot find $pc"
    fi
done

LAVAPIPE=$(find /usr/share/vulkan/icd.d -maxdepth 1 -name 'lvp_icd*.json' ! -name '*i686*' ! -name '*i386*' 2>/dev/null | sort | head -n 1)
lavapipe_works() {
    local out
    out=$(VK_DRIVER_FILES="$LAVAPIPE" VK_ICD_FILENAMES="$LAVAPIPE" vulkaninfo --summary 2>&1) \
        && grep -q 'PHYSICAL_DEVICE_TYPE_CPU' <<<"$out"
}
if [[ -n "$LAVAPIPE" ]]; then
    check "Lavapipe exposes a CPU Vulkan device ($LAVAPIPE)" lavapipe_works
else
    bad "Lavapipe" "no 64-bit Lavapipe ICD in /usr/share/vulkan/icd.d (mesa-vulkan-drivers)"
fi
check "wine runs (--version, no prefix needed)" wine --version

for ref in org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 org.freedesktop.Sdk.Extension.rust-stable//25.08; do
    check "Flatpak runtime installed: $ref" flatpak info --system "$ref"
done

# shellcheck disable=SC2016 # expanded by the inner shell, on purpose
check "Xvfb starts a display (xvfb-run)" xvfb-run -a sh -c 'test -n "$DISPLAY"'
# shellcheck disable=SC2016 # expanded by the inner shell, on purpose
check "a private session D-Bus starts (dbus-run-session)" dbus-run-session -- sh -c 'test -n "$DBUS_SESSION_BUS_ADDRESS"'

# ---------------------------------------------------------------------------
# 4b. Per-user environment written by wordlegger-bootstrap
#     (scripts/setup-dev.sh): a warning for the image alone, required from
#     --project on
# ---------------------------------------------------------------------------
section "Per-user environment"

DEV_DIR="${WL_DEV_DIR:-$HOME/.local/share/wordlegger-dev}"
missing_user() {
    if [[ "$LEVEL" == "image" ]]; then warn "$2"; else bad "$1" "$2"; fi
}
if [[ -r "$DEV_DIR/env.sh" ]]; then
    ok "development environment written ($DEV_DIR/env.sh)"
    if grep -q '^export WL_WINE_BIN=' "$DEV_DIR/env.sh"; then
        prefix=$(sed -n 's/^export WL_WINEPREFIX=//p' "$DEV_DIR/env.sh")
        prefix=${prefix//\'/}
        if [[ -n "$prefix" && -f "$prefix/system.reg" ]]; then
            ok "Wine prefix initialised ($prefix)"
        else
            bad "Wine prefix" "env.sh names a Wine prefix that does not exist (${prefix:-?}): run 'wordlegger-bootstrap'"
        fi
    else
        ok "Linux-only environment (no Wine prefix configured)"
    fi
else
    missing_user "environment" "no $DEV_DIR/env.sh yet: run 'wordlegger-bootstrap'"
fi
if [[ -r "$DEV_DIR/ms-sdk-license-accepted" ]]; then
    ok "Microsoft SDK/CRT licence accepted (Windows cross-builds enabled)"
else
    warn "Microsoft SDK/CRT licence not accepted: Windows cross-builds are off ('wordlegger-bootstrap --accept-sdk-license')"
fi

# ---------------------------------------------------------------------------
# 5. What the host passed in: display, GPU, session bus. All optional:
#    builds, tests and the smoke run work headless.
# ---------------------------------------------------------------------------
section "Host integration"

if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
    check "Wayland display reachable (wayland-info)" wayland-info
elif [[ -n "${DISPLAY:-}" ]]; then
    ok "X11 display set (DISPLAY=$DISPLAY)"
else
    warn "no display: the GUI runs headless only (xvfb-run); tests do not need one"
fi

if compgen -G '/dev/dri/renderD*' >/dev/null; then
    ok "GPU render node present ($(compgen -G '/dev/dri/renderD*' | head -n 1))"
else
    warn "no GPU render node: wgpu uses Lavapipe (CPU Vulkan)"
fi

if [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
    ok "session D-Bus available"
else
    warn "no session D-Bus: run the GUI under dbus-run-session if it needs one"
fi

# ---------------------------------------------------------------------------
# 6. Repository (--project / --full)
# ---------------------------------------------------------------------------
if [[ "$LEVEL" != "image" ]]; then
    section "Repository"

    if [[ -z "$REPO_DIR" ]]; then
        REPO_DIR=$(git rev-parse --show-toplevel 2>/dev/null || pwd)
    fi

    if [[ ! -f "$REPO_DIR/scripts/setup-dev.sh" ]] || ! grep -q 'development setup for WordLegger' "$REPO_DIR/scripts/setup-dev.sh"; then
        bad "repository" "'$REPO_DIR' is not a WordLegger checkout: run 'wordlegger-bootstrap --clone' or pass --repo DIR"
        REPO_DIR=""
    fi
fi

if [[ -n "$REPO_DIR" && "$LEVEL" != "image" ]]; then
    ok "WordLegger checkout found at $REPO_DIR"
    cd "$REPO_DIR" || exit 1

    if git status --porcelain >/dev/null 2>&1; then
        ok "git can read the checkout"
    else
        bad "git safe.directory" "git refuses the checkout: run 'wordlegger-bootstrap' (adds it to safe.directory)"
    fi

    if [[ -w "$REPO_DIR" ]]; then
        ok "checkout is writable by $(id -un)"
    else
        bad "writable checkout" "$REPO_DIR is not writable by $(id -un): with rootless Podman use --userns=keep-id:uid=1000,gid=1000 (see CONTAINER.md)"
    fi

    want=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
    if rustup toolchain list 2>/dev/null | grep -q "^$want-"; then
        ok "Rust $want (rust-toolchain.toml) is installed"
    else
        bad "Rust toolchain" "the checkout pins Rust $want, which the image does not have: pull a newer image (scripts/setup-dev.sh does not install toolchains in prebuilt mode)"
    fi

    if git ls-files --error-unmatch Cargo.lock >/dev/null 2>&1; then
        ok "Cargo.lock is committed"
    else
        bad "Cargo.lock" "Cargo.lock is not tracked by git"
    fi

    if cargo fetch --offline --locked --target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc >/dev/null 2>&1; then
        ok "every crate in Cargo.lock is cached for Linux and Windows (offline builds work)"
    else
        check "cargo fetch --locked (network)" cargo fetch --locked --quiet \
            --target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc
    fi

    section "Repository checks"
    check "scripts/doctor.sh linux" bash scripts/doctor.sh linux
    check "cargo fmt --check" cargo fmt --all -- --check
    check "python3 tests/check_architecture.py" python3 tests/check_architecture.py
    check "scripts/dev-smoke.sh check-native (SDK-free probe check)" bash scripts/dev-smoke.sh check-native
    check "cargo check --workspace --all-targets --locked" cargo check --workspace --all-targets --locked

    if [[ "$LEVEL" == "full" ]]; then
        section "Full verification (the native Linux CI job)"
        check "cargo clippy -D warnings" cargo clippy --workspace --all-targets --locked -- -D warnings
        check "cargo test --workspace --locked" cargo test --workspace --locked
        check "cargo build --workspace --release --locked" cargo build --workspace --release --locked
        for bin in wordlegger wordlegger-cli wordlegger-mcp wordlegger-render-worker; do
            check "release executable built: $bin" test -x "target/release/$bin"
        done
        if [[ -r "$DEV_DIR/ms-sdk-license-accepted" ]]; then
            section "Windows (Microsoft SDK/CRT licence accepted)"
            check "scripts/doctor.sh windows" bash scripts/doctor.sh windows
            check "scripts/build.sh windows" bash scripts/build.sh windows
        else
            warn "Windows cross-build not checked: the Microsoft SDK/CRT licence is not accepted"
        fi
    fi
fi

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
printf '\n%sSummary (%s level):%s %d passed, %d warnings, %d failed\n' \
    "$C_HEAD" "$LEVEL" "$C_OFF" "$PASS" "$WARN" "$FAIL"
if [[ "$FAIL" -gt 0 ]]; then
    printf '%sFailed:%s %s\n' "$C_FAIL" "$C_OFF" "${FAILED_CHECKS[*]}"
    exit 1
fi
echo "The development environment is healthy."
exit 0
