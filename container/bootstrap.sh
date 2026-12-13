#!/usr/bin/env bash
# shellcheck disable=SC2317,SC2329 # hooks are called by the framework
#
# container/bootstrap.sh — installed as `wordlegger-bootstrap`. Sets up what
# the image cannot carry (container/common/RULES.md, section 6). The common
# steps (git identity, GitHub CLI, checkout or --clone on branch
# bootstrap/walking-skeleton, safe.directory, smoke test, summary) come from
# container/common/lib/bootstrap.sh; this file adds WordLegger's:
#
#   - the Microsoft SDK/CRT licence: the Windows (MSVC) cross toolchain is set
#     up only after your explicit acceptance; never implicitly
#   - the crate cache, copied from the image's seed into ~/.cargo, then
#     completed for the checkout's Cargo.lock (both targets)
#   - the repository's own environment set-up, scripts/setup-dev.sh: the
#     per-user env.sh, the Wine prefix and Lavapipe (unless --linux-only),
#     then scripts/doctor.sh
#   - with the licence accepted: the SDK/CRT download (cargo xwin cache) and
#     the Windows probes of scripts/dev-smoke.sh
#   - the diagnostic report of scripts/dev-smoke.sh
#
# Use synthetic data only; Wine is not a security sandbox.
#
# Idempotent: every step checks before it changes anything. It never needs
# root.

CC_PROJECT=wordlegger
CC_REPO_URL="${WORDLEGGER_REPO_URL:-https://github.com/paolo-santucci/wordlegger.git}"
# The branch the walking skeleton lives on; a clone checks it out.
CC_REPO_BRANCH="${WORDLEGGER_REPO_BRANCH:-bootstrap/walking-skeleton}"
CC_ROOT="${CC_ROOT:-/usr/local/lib/common-container}"

cc_is_checkout() {
    [[ -n "$1" && -f "$1/Cargo.toml" && -f "$1/scripts/setup-dev.sh" ]] \
        && grep -q 'development setup for WordLegger' "$1/scripts/setup-dev.sh"
}

# shellcheck source=lib/bootstrap.sh
. "$CC_ROOT/lib/bootstrap.sh"

WL_TARGETS=(--target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc)
WL_MS_SDK_LICENSE_URL='https://go.microsoft.com/fwlink/?LinkId=2086102'
WL_DEV_DIR="${WL_DEV_DIR:-$HOME/.local/share/wordlegger-dev}"
WL_LINUX_ONLY=0
WL_ACCEPT_SDK=0
WL_SETUP_MODE=wine
WL_NEW_ACCEPT=0
WL_SETUP_OK=0

wordlegger_options() {
    case "$1" in
        --linux-only)         WL_LINUX_ONLY=1; CC_SHIFT=1 ;;
        --accept-sdk-license) WL_ACCEPT_SDK=1; CC_SHIFT=1 ;;
    esac
    if ((WL_LINUX_ONLY && WL_ACCEPT_SDK)); then
        echo "--linux-only and --accept-sdk-license exclude each other" >&2
        exit 2
    fi
}
wordlegger_usage() {
    cat <<USAGE
  --linux-only         native Linux only: no Wine prefix, no Windows toolchain
  --accept-sdk-license accept the Microsoft SDK/CRT terms and set up the
                       Windows (MSVC) cross toolchain. Use it only if you have
                       read and agree to them:
                       $WL_MS_SDK_LICENSE_URL
USAGE
}
CC_OPTION_HANDLERS+=(wordlegger_options)
CC_USAGE_HANDLERS+=(wordlegger_usage)

# Runs a repository script for the selected mode; Wine needs an X display,
# so a headless session gets a temporary one from xvfb-run.
with_display() {
    if [[ "$WL_SETUP_MODE" != linux && -z "${DISPLAY:-}" ]]; then
        xvfb-run -a "$@"
    else
        "$@"
    fi
}

wordlegger_licence_step() {
    local reply=""
    cc_step "Windows cross toolchain: Microsoft SDK/CRT licence"
    if ((WL_LINUX_ONLY)); then
        WL_SETUP_MODE=linux
        cc_info "--linux-only: no Wine prefix, no Windows cross toolchain"
    elif [[ -r "$WL_DEV_DIR/ms-sdk-license-accepted" ]]; then
        WL_SETUP_MODE=full
        cc_info "accepted earlier (recorded in $WL_DEV_DIR/ms-sdk-license-accepted)"
    elif ((WL_ACCEPT_SDK)); then
        WL_SETUP_MODE=full
        WL_NEW_ACCEPT=1
        cc_info "accepted now (--accept-sdk-license)"
    elif cc_interactive; then
        cc_info "cargo-xwin downloads Microsoft SDK/CRT components to cross-build for Windows."
        cc_info "Their terms: $WL_MS_SDK_LICENSE_URL"
        cc_ask "Accept them and set up the Windows toolchain? [y/N] " reply || true
        if [[ "$reply" == [yY] || "$reply" == [yY][eE][sS] ]]; then
            WL_SETUP_MODE=full
            WL_NEW_ACCEPT=1
        else
            cc_info "not accepted: Linux and Wine only"
        fi
    else
        cc_todo "to cross-build for Windows, read $WL_MS_SDK_LICENSE_URL and run 'wordlegger-bootstrap --accept-sdk-license'"
    fi
    cc_info "set-up mode: $WL_SETUP_MODE"
}

# The image's seed, then whatever the checkout's Cargo.lock still needs, for
# both targets.
wordlegger_crates_step() {
    cc_step "Crate cache"
    cc_seed_step "crate cache" /opt/cargo-seed "${CARGO_HOME:-$HOME/.cargo}"
    if [[ -z "$CC_REPO_DIR" ]]; then
        cc_info "cargo fetch skipped (no checkout)"
    elif (cd "$CC_REPO_DIR" && cargo fetch --offline --locked "${WL_TARGETS[@]}" >/dev/null 2>&1); then
        cc_info "every crate in Cargo.lock is cached for Linux and Windows (offline)"
    elif (cd "$CC_REPO_DIR" && cargo fetch --locked --quiet "${WL_TARGETS[@]}"); then
        cc_info "fetched the crates the checkout added since the image was built"
    else
        cc_error "cargo fetch --locked failed (network? a Cargo.lock out of date?)"
    fi
}

# The repository's environment set-up and health check.
wordlegger_setup_step() {
    local out platform setup_args=() doctor_platforms=(linux)
    cc_step "Development environment (scripts/setup-dev.sh, scripts/doctor.sh)"
    if [[ -z "$CC_REPO_DIR" ]]; then
        cc_info "skipped (no checkout)"
        return 0
    fi
    case "$WL_SETUP_MODE" in
        linux) setup_args=(--linux-only) ;;
        wine)  setup_args=(--wine-only) ;;
        full)  ((WL_NEW_ACCEPT)) && setup_args=(--accept-sdk-license) ;;
    esac
    if out=$(cd "$CC_REPO_DIR" && with_display bash scripts/setup-dev.sh "${setup_args[@]}" </dev/null 2>&1); then
        WL_SETUP_OK=1
        cc_info "scripts/setup-dev.sh ${setup_args[*]}: $WL_DEV_DIR/env.sh written"
    else
        cc_error "scripts/setup-dev.sh ${setup_args[*]} failed:"
        cc_show_tail "$out"
        return 0
    fi
    [[ "$WL_SETUP_MODE" != linux ]] && doctor_platforms+=(windows)
    for platform in "${doctor_platforms[@]}"; do
        if out=$(cd "$CC_REPO_DIR" && bash scripts/doctor.sh "$platform" 2>&1); then
            cc_info "scripts/doctor.sh $platform: healthy"
        else
            cc_error "scripts/doctor.sh $platform reports problems:"
            grep -E '^(FAIL|WARN)' <<<"$out" | sed 's/^/        | /'
        fi
    done
}

# With the licence accepted: the SDK/CRT download and the Windows probes.
wordlegger_windows_step() {
    local out
    cc_step "Windows cross toolchain"
    if [[ "$WL_SETUP_MODE" != full ]]; then
        cc_info "skipped (licence not accepted)"
        return 0
    elif ((WL_SETUP_OK == 0)); then
        cc_info "skipped (the environment set-up did not complete)"
        return 0
    fi
    # The cache lives under $WL_DEV_DIR (XWIN_CACHE_DIR in env.sh), in your
    # home, and is never copied into an image or a CI artifact.
    # shellcheck disable=SC2016 # $1 is expanded by the inner bash
    if out=$(cd "$CC_REPO_DIR" && bash -c '. "$1" && cargo xwin cache xwin' _ "$WL_DEV_DIR/env.sh" 2>&1); then
        cc_info "Microsoft SDK/CRT cached for cargo-xwin"
    else
        cc_error "cargo xwin cache xwin failed:"
        cc_show_tail "$out" 10
    fi
    if out=$(cd "$CC_REPO_DIR" && bash scripts/dev-smoke.sh build 2>&1 && with_display bash scripts/dev-smoke.sh smoke 2>&1); then
        cc_info "Windows probes cross-built and the SQLite probe ran under Wine"
    else
        cc_error "scripts/dev-smoke.sh build/smoke failed:"
        cc_show_tail "$out"
    fi
}

wordlegger_reports_step() {
    cc_step "Reports"
    if ((WL_SETUP_OK == 0)); then
        cc_info "skipped (the environment set-up did not run)"
    elif (cd "$CC_REPO_DIR" && bash scripts/dev-smoke.sh report >/dev/null 2>&1); then
        cc_info "diagnostic reports in $WL_DEV_DIR (build-versions.txt, wine-versions.txt, vulkaninfo.txt)"
    else
        cc_error "scripts/dev-smoke.sh report failed"
    fi
}

cc_project_steps() {
    wordlegger_licence_step
    wordlegger_crates_step
    wordlegger_setup_step
    wordlegger_windows_step
    wordlegger_reports_step
}

cc_bootstrap_main "$@"
