#!/usr/bin/env bash

# container/bootstrap.sh — per-user, per-checkout set-up for the WordLegger
# development container. Installed in the image as `wordlegger-bootstrap`.
#
# The image carries every tool that may be redistributed. This script covers
# what an image must not or cannot carry, because it is personal, needs your
# consent, or belongs to one checkout:
#
#   1. git identity (user.name / user.email)       personal data
#   2. GitHub CLI login                             a personal secret
#   3. the checkout: found, or cloned with --clone (private repository,
#      branch bootstrap/walking-skeleton)
#   4. git safe.directory, only when git refuses a checkout owned by another uid
#   5. the Microsoft SDK/CRT licence: the Windows (MSVC) cross toolchain is set
#      up only after your explicit acceptance; never implicitly
#   6. the crate cache, copied from the image's seed into ~/.cargo, then
#      completed for the checkout's Cargo.lock (both targets)
#   7. the repository's own environment set-up, scripts/setup-dev.sh: the
#      per-user env.sh, the Wine prefix and Lavapipe (unless --linux-only),
#      then scripts/doctor.sh
#   8. with the licence accepted: the SDK/CRT download (cargo xwin cache) and
#      the Windows probes of scripts/dev-smoke.sh
#   9. the diagnostic report of scripts/dev-smoke.sh and a report on what the
#      host passed in: a display, a GPU render node, a session D-Bus
#  10. a final smoke test (wordlegger-smoke-test)
#
# Use synthetic data only; Wine is not a security sandbox.
#
# Idempotent: every step checks before it changes anything, so it is safe to
# run again at any time. It never needs root.

set -uo pipefail

INTERACTIVE="auto"
SKIP_PROJECT=0
LINUX_ONLY=0
ACCEPT_SDK=0
SKIP_SMOKE=0
SMOKE_LEVEL=""
REPO_DIR=""
CLONE_DIR=""
REPO_URL="${WORDLEGGER_REPO_URL:-https://github.com/paolo-santucci/wordlegger.git}"
# The branch the walking skeleton lives on; a clone checks it out.
REPO_BRANCH="${WORDLEGGER_REPO_BRANCH:-bootstrap/walking-skeleton}"
CARGO_SEED=/opt/cargo-seed
TARGETS=(--target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc)
MS_SDK_LICENSE_URL='https://go.microsoft.com/fwlink/?LinkId=2086102'
DEV_DIR="${WL_DEV_DIR:-$HOME/.local/share/wordlegger-dev}"

usage() {
    cat <<USAGE
Usage: wordlegger-bootstrap [options]

  --non-interactive    never prompt; steps that need input are reported instead
  --interactive        prompt even when stdin does not look like a terminal
  --repo DIR           the checkout (default: git top level of the current
                       directory, then /workspace, then ~/wordlegger)
  --clone[=DIR]        clone the repository into DIR (default ~/wordlegger)
                       when no checkout is found, on branch
                       bootstrap/walking-skeleton (private: authenticate gh)
  --linux-only         native Linux only: no Wine prefix, no Windows toolchain
  --accept-sdk-license accept the Microsoft SDK/CRT terms and set up the
                       Windows (MSVC) cross toolchain. Use it only if you have
                       read and agree to them:
                       https://go.microsoft.com/fwlink/?LinkId=2086102
  --skip-project-setup do not fetch crates or run the repository set-up scripts
  --skip-smoke-test    do not run wordlegger-smoke-test at the end
  --smoke-level LEVEL  image | project | full  (default: image)
  -h, --help           show this help
USAGE
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --non-interactive) INTERACTIVE=0 ;;
        --interactive)     INTERACTIVE=1 ;;
        --skip-project-setup) SKIP_PROJECT=1 ;;
        --linux-only)      LINUX_ONLY=1 ;;
        --accept-sdk-license) ACCEPT_SDK=1 ;;
        --skip-smoke-test) SKIP_SMOKE=1 ;;
        --smoke-level)     [[ $# -ge 2 ]] || { echo "--smoke-level needs a value" >&2; exit 2; }
                           SMOKE_LEVEL="$2"; shift ;;
        --smoke-level=*)   SMOKE_LEVEL="${1#*=}" ;;
        --repo)            [[ $# -ge 2 ]] || { echo "--repo needs a directory" >&2; exit 2; }
                           REPO_DIR="$2"; shift ;;
        --repo=*)          REPO_DIR="${1#*=}" ;;
        --clone)           CLONE_DIR="$HOME/wordlegger" ;;
        --clone=*)         CLONE_DIR="${1#*=}" ;;
        -h|--help)         usage; exit 0 ;;
        *)                 echo "Unknown option: $1" >&2; usage >&2; exit 2 ;;
    esac
    shift
done

case "$SMOKE_LEVEL" in
    ""|image)  SMOKE_FLAG="" ;;
    project)   SMOKE_FLAG="--project" ;;
    full)      SMOKE_FLAG="--full" ;;
    *)         echo "--smoke-level must be image, project or full" >&2; exit 2 ;;
esac

if [[ "$LINUX_ONLY" == 1 && "$ACCEPT_SDK" == 1 ]]; then
    echo "--linux-only and --accept-sdk-license exclude each other" >&2; exit 2
fi

if [[ "$INTERACTIVE" == "auto" ]]; then
    if [[ -t 0 && -t 1 ]]; then INTERACTIVE=1; else INTERACTIVE=0; fi
fi

# Same environment defaults as login shells get (see profile.sh): the
# container may have been entered without the image's ENV.
PROFILE=/etc/profile.d/10-wordlegger.sh
[[ -r "$PROFILE" ]] || PROFILE="$(dirname "$(readlink -f "$0")")/profile.sh"
# shellcheck source-path=SCRIPTDIR source=profile.sh
[[ -r "$PROFILE" ]] && . "$PROFILE"

step()  { printf '\n\033[1m==> %s\033[0m\n' "$*"; }
info()  { printf '    %s\n' "$*"; }
todo()  { TODOS+=("$*"); printf '    \033[33mTODO\033[0m %s\n' "$*"; }
error() { ERRORS+=("$*"); printf '    \033[31mERROR\033[0m %s\n' "$*" >&2; }
TODOS=()
ERRORS=()

ask() { # ask <prompt> <var>: read a line from the terminal
    local _reply
    read -r -p "    $1" _reply </dev/tty || return 1
    printf -v "$2" '%s' "$_reply"
}

is_checkout() { [[ -n "$1" && -f "$1/Cargo.toml" && -f "$1/scripts/setup-dev.sh" ]] && grep -q 'development setup for WordLegger' "$1/scripts/setup-dev.sh"; }

# seed_copy <seed dir> <target dir>: copy what the target lacks, never
# overwrite. Returns 0 when something was copied.
seed_copy() {
    local before after
    mkdir -p "$2" || return 2
    before=$(find "$2" -mindepth 1 -maxdepth 3 2>/dev/null | wc -l)
    cp -a --update=none "$1/." "$2/" || return 2
    after=$(find "$2" -mindepth 1 -maxdepth 3 2>/dev/null | wc -l)
    [[ "$after" -gt "$before" ]]
}

# ---------------------------------------------------------------------------
# 0. Where are we?
# ---------------------------------------------------------------------------
step "Environment"
if [[ -f /run/.containerenv || -f /.dockerenv ]]; then
    info "running inside a container ($(id -un), uid $(id -u), HOME=$HOME)"
else
    info "not inside a container: the script still works, but it is meant for the WordLegger image"
fi
if [[ "$(id -u)" -eq 0 ]]; then
    error "running as root: run the bootstrap as the development user"
fi
command -v cargo >/dev/null 2>&1 || error "cargo is not on PATH: this script expects the WordLegger image"

# ---------------------------------------------------------------------------
# 1. git identity
# ---------------------------------------------------------------------------
step "git: identity"
name=$(git config --global user.name 2>/dev/null || true)
email=$(git config --global user.email 2>/dev/null || true)
if [[ -n "$name" && -n "$email" ]]; then
    info "user.name / user.email already set ($name)"
elif [[ "$INTERACTIVE" == 1 ]]; then
    [[ -n "$name" ]]  || { ask "git user.name: " name  && [[ -n "$name" ]]  && git config --global user.name "$name"; }
    [[ -n "$email" ]] || { ask "git user.email: " email && [[ -n "$email" ]] && git config --global user.email "$email"; }
    if [[ -n "$(git config --global user.name)" && -n "$(git config --global user.email)" ]]; then
        info "git identity saved"
    else
        todo "git identity incomplete: git config --global user.name '...' ; git config --global user.email '...'"
    fi
else
    todo "set your git identity: git config --global user.name '...' ; git config --global user.email '...'"
fi

# Sensible defaults that do not override anything the user configured.
git config --global --get init.defaultBranch >/dev/null 2>&1 || git config --global init.defaultBranch main
git config --global --get core.editor       >/dev/null 2>&1 || git config --global core.editor vim

# ---------------------------------------------------------------------------
# 2. GitHub CLI
# ---------------------------------------------------------------------------
step "GitHub CLI"
gh_ready=0
if [[ -n "${GH_TOKEN:-}${GITHUB_TOKEN:-}" ]]; then
    info "using the token from GH_TOKEN/GITHUB_TOKEN"
    gh_ready=1
elif gh auth status >/dev/null 2>&1; then
    info "already authenticated: $(gh auth status 2>&1 | grep -m1 -oE 'account [^ ]+' || echo ok)"
    gh_ready=1
elif [[ "$INTERACTIVE" == 1 ]]; then
    info "starting 'gh auth login' (choose GitHub.com, HTTPS, login with a web browser)"
    if gh auth login --hostname github.com --git-protocol https </dev/tty; then
        gh auth setup-git && info "gh is now git's credential helper for github.com"
        gh_ready=1
    else
        todo "GitHub CLI not authenticated: run 'gh auth login && gh auth setup-git'"
    fi
else
    todo "authenticate the GitHub CLI: gh auth login && gh auth setup-git"
fi

# ---------------------------------------------------------------------------
# 3. Checkout
# ---------------------------------------------------------------------------
step "Checkout"
if [[ -z "$REPO_DIR" ]]; then
    for candidate in \
        "$(git rev-parse --show-toplevel 2>/dev/null || true)" \
        "$(pwd)" \
        /workspace \
        "$HOME/wordlegger"; do
        if is_checkout "$candidate"; then REPO_DIR="$candidate"; break; fi
    done
fi
if [[ -z "$REPO_DIR" && -n "$CLONE_DIR" ]]; then
    if [[ -e "$CLONE_DIR" ]] && ! is_checkout "$CLONE_DIR"; then
        error "$CLONE_DIR exists and is not a WordLegger checkout: choose another directory with --clone=DIR"
    elif is_checkout "$CLONE_DIR"; then
        REPO_DIR="$CLONE_DIR"
    else
        info "cloning $REPO_URL into $CLONE_DIR"
        if ((gh_ready)) && gh repo clone "$REPO_URL" "$CLONE_DIR" -- --branch "$REPO_BRANCH" >/dev/null 2>&1; then
            REPO_DIR="$CLONE_DIR"
        elif git clone --quiet --branch "$REPO_BRANCH" "$REPO_URL" "$CLONE_DIR"; then
            REPO_DIR="$CLONE_DIR"
        else
            error "could not clone $REPO_URL (the repository is private: authenticate gh first)"
        fi
    fi
fi
if is_checkout "$REPO_DIR"; then
    REPO_DIR=$(cd "$REPO_DIR" && pwd -P)
    info "checkout: $REPO_DIR"
else
    REPO_DIR=""
    todo "no WordLegger checkout found: run 'wordlegger-bootstrap --clone' (clones into ~/wordlegger) or pass --repo DIR"
fi

# ---------------------------------------------------------------------------
# 4. git safe.directory (only for a checkout owned by another uid)
# ---------------------------------------------------------------------------
step "git: safe.directory"
if [[ -n "$REPO_DIR" ]]; then
    if git -C "$REPO_DIR" rev-parse --is-inside-work-tree >/dev/null 2>&1; then
        info "git can read the checkout"
    else
        git config --global --add safe.directory "$REPO_DIR"
        info "marked safe: $REPO_DIR (it belongs to $(stat -c '%U' "$REPO_DIR"))"
    fi
else
    info "skipped (no checkout)"
fi

# ---------------------------------------------------------------------------
# 5. Microsoft SDK/CRT licence: decides the set-up mode
#      linux  native Linux only
#      wine   plus Wine prefix and Lavapipe (no Microsoft download)
#      full   plus the MSVC cross toolchain (licence accepted)
# ---------------------------------------------------------------------------
step "Windows cross toolchain: Microsoft SDK/CRT licence"
MARKER="$DEV_DIR/ms-sdk-license-accepted"
SETUP_MODE=wine
NEW_ACCEPT=0
if [[ "$LINUX_ONLY" == 1 ]]; then
    SETUP_MODE=linux
    info "--linux-only: no Wine prefix, no Windows cross toolchain"
elif [[ -r "$MARKER" ]]; then
    SETUP_MODE=full
    info "accepted earlier (recorded in $MARKER)"
elif [[ "$ACCEPT_SDK" == 1 ]]; then
    SETUP_MODE=full
    NEW_ACCEPT=1
    info "accepted now (--accept-sdk-license)"
elif [[ "$INTERACTIVE" == 1 ]]; then
    info "cargo-xwin downloads Microsoft SDK/CRT components to cross-build for Windows."
    info "Their terms: $MS_SDK_LICENSE_URL"
    reply=""
    ask "Accept them and set up the Windows toolchain? [y/N] " reply || true
    if [[ "$reply" == [yY] || "$reply" == [yY][eE][sS] ]]; then
        SETUP_MODE=full
        NEW_ACCEPT=1
    else
        info "not accepted: Linux and Wine only"
    fi
else
    todo "to cross-build for Windows, read $MS_SDK_LICENSE_URL and run 'wordlegger-bootstrap --accept-sdk-license'"
fi
info "set-up mode: $SETUP_MODE"

# Runs a repository script for the selected mode; Wine needs an X display,
# so a headless session gets a temporary one from xvfb-run.
with_display() {
    if [[ "$SETUP_MODE" != linux && -z "${DISPLAY:-}" ]]; then
        xvfb-run -a "$@"
    else
        "$@"
    fi
}

# ---------------------------------------------------------------------------
# 6. Crate cache: the image's seed, then whatever the checkout's Cargo.lock
#    still needs, for both targets
# ---------------------------------------------------------------------------
step "Crate cache"
CARGO_DIR="${CARGO_HOME:-$HOME/.cargo}"
if [[ -d "$CARGO_SEED/registry" ]]; then
    seed_copy "$CARGO_SEED" "$CARGO_DIR"
    case $? in
        0) info "crate cache copied from the image into $CARGO_DIR" ;;
        1) info "crate cache already in $CARGO_DIR" ;;
        *) error "could not copy the crate cache into $CARGO_DIR" ;;
    esac
else
    info "no crate cache seed in this image: the first build downloads the crates"
fi
if [[ -z "$REPO_DIR" || "$SKIP_PROJECT" == 1 ]]; then
    info "cargo fetch skipped"
elif (cd "$REPO_DIR" && cargo fetch --offline --locked "${TARGETS[@]}" >/dev/null 2>&1); then
    info "every crate in Cargo.lock is cached for Linux and Windows (offline)"
elif (cd "$REPO_DIR" && cargo fetch --locked --quiet "${TARGETS[@]}"); then
    info "fetched the crates the checkout added since the image was built"
else
    error "cargo fetch --locked failed (network? a Cargo.lock out of date?)"
fi

# ---------------------------------------------------------------------------
# 7. The repository's environment set-up and health check
# ---------------------------------------------------------------------------
step "Development environment (scripts/setup-dev.sh, scripts/doctor.sh)"
SETUP_OK=0
if [[ -z "$REPO_DIR" ]]; then
    info "skipped (no checkout)"
elif [[ "$SKIP_PROJECT" == 1 ]]; then
    info "skipped (--skip-project-setup)"
else
    case "$SETUP_MODE" in
        linux) setup_args=(--linux-only) ;;
        wine)  setup_args=(--wine-only) ;;
        full)  setup_args=(); [[ "$NEW_ACCEPT" == 1 ]] && setup_args=(--accept-sdk-license) ;;
    esac
    if out=$(cd "$REPO_DIR" && with_display bash scripts/setup-dev.sh "${setup_args[@]}" </dev/null 2>&1); then
        SETUP_OK=1
        info "scripts/setup-dev.sh ${setup_args[*]}: $DEV_DIR/env.sh written"
    else
        error "scripts/setup-dev.sh ${setup_args[*]} failed:"
        printf '%s\n' "$out" | tail -n 15 | sed 's/^/        | /'
    fi
    doctor_platforms=(linux)
    [[ "$SETUP_MODE" != linux ]] && doctor_platforms+=(windows)
    for platform in "${doctor_platforms[@]}"; do
        if ((SETUP_OK)) && out=$(cd "$REPO_DIR" && bash scripts/doctor.sh "$platform" 2>&1); then
            info "scripts/doctor.sh $platform: healthy"
        elif ((SETUP_OK)); then
            error "scripts/doctor.sh $platform reports problems:"
            grep -E '^(FAIL|WARN)' <<<"$out" | sed 's/^/        | /'
        fi
    done
fi

# ---------------------------------------------------------------------------
# 8. With the licence accepted: the SDK/CRT download and the Windows probes
# ---------------------------------------------------------------------------
step "Windows cross toolchain"
if [[ "$SETUP_MODE" != full ]]; then
    info "skipped (licence not accepted)"
elif ((SETUP_OK == 0)); then
    info "skipped (the environment set-up did not complete)"
else
    # The cache lives under $DEV_DIR (XWIN_CACHE_DIR in env.sh), in your home,
    # and is never copied into an image or a CI artifact.
    # shellcheck disable=SC2016 # $1 is expanded by the inner bash
    if out=$(cd "$REPO_DIR" && bash -c '. "$1" && cargo xwin cache xwin' _ "$DEV_DIR/env.sh" 2>&1); then
        info "Microsoft SDK/CRT cached for cargo-xwin"
    else
        error "cargo xwin cache xwin failed:"
        printf '%s\n' "$out" | tail -n 10 | sed 's/^/        | /'
    fi
    if out=$(cd "$REPO_DIR" && bash scripts/dev-smoke.sh build 2>&1 && with_display bash scripts/dev-smoke.sh smoke 2>&1); then
        info "Windows probes cross-built and the SQLite probe ran under Wine"
    else
        error "scripts/dev-smoke.sh build/smoke failed:"
        printf '%s\n' "$out" | tail -n 15 | sed 's/^/        | /'
    fi
fi

# ---------------------------------------------------------------------------
# 9. Reports
# ---------------------------------------------------------------------------
step "Reports"
if ((SETUP_OK)); then
    if (cd "$REPO_DIR" && bash scripts/dev-smoke.sh report >/dev/null 2>&1); then
        info "diagnostic reports in $DEV_DIR (build-versions.txt, wine-versions.txt, vulkaninfo.txt)"
    else
        error "scripts/dev-smoke.sh report failed"
    fi
fi
if [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
    info "Wayland display set: 'scripts/run.sh linux gui' opens WordLegger on your desktop"
elif [[ -n "${DISPLAY:-}" ]]; then
    info "X11 display set: 'scripts/run.sh linux gui' opens WordLegger on it"
else
    info "no display: tests run headless; 'xvfb-run -a scripts/run.sh linux gui' starts the GUI on a virtual one"
fi
if compgen -G '/dev/dri/renderD*' >/dev/null; then
    info "GPU render node present: the native GUI can use it (env.sh forces Lavapipe for Wine only when sourced)"
else
    info "no GPU render node: wgpu uses Lavapipe (CPU Vulkan)"
fi
if [[ -n "${DBUS_SESSION_BUS_ADDRESS:-}" ]]; then
    info "session D-Bus available"
else
    info "no session D-Bus: start the GUI under 'dbus-run-session' if it needs one"
fi

# ---------------------------------------------------------------------------
# 10. Smoke test
# ---------------------------------------------------------------------------
smoke_rc=0
if [[ "$SKIP_SMOKE" == 0 ]]; then
    step "Smoke test"
    smoke=$(command -v wordlegger-smoke-test || echo "$(dirname "$(readlink -f "$0")")/smoke-test.sh")
    args=()
    [[ -n "$SMOKE_FLAG" ]] && args+=("$SMOKE_FLAG")
    [[ -n "$REPO_DIR" ]] && args+=(--repo "$REPO_DIR")
    bash "$smoke" "${args[@]}" || smoke_rc=$?
fi

# ---------------------------------------------------------------------------
# Summary
# ---------------------------------------------------------------------------
step "Bootstrap summary"
if [[ ${#TODOS[@]} -gt 0 ]]; then
    info "Still to do by hand:"
    for t in "${TODOS[@]}"; do info "  - $t"; done
fi
if [[ ${#ERRORS[@]} -gt 0 || "$smoke_rc" -ne 0 ]]; then
    for e in "${ERRORS[@]}"; do info "  ! $e"; done
    [[ "$smoke_rc" -ne 0 ]] && info "  ! the smoke test failed (see above)"
    exit 1
fi
info "Done. Run 'wordlegger-bootstrap' again any time; it only changes what is missing."
exit 0
