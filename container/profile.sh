# shellcheck shell=sh
#
# container/profile.sh — installed as /etc/profile.d/10-wordledger.sh and
# sourced from /etc/bash.bashrc.
#
# The image sets these variables with ENV, but not every way of entering a
# container keeps that environment: `su -`, SSH, some terminal integrations
# and `exec` wrappers start from a clean or host environment. This file gives
# every shell the same defaults. A value that is already set is never
# overridden.
#
# POSIX sh: /etc/profile is read by sh and dash as well as bash.

export LANG="${LANG:-C.UTF-8}"

# rustup, the pinned toolchain, cargo-xwin and Typst and sqlite3 live in /opt; CARGO_HOME stays
# at its default, ~/.cargo, so the crate cache belongs to the user.
export RUSTUP_HOME="${RUSTUP_HOME:-/opt/rustup}"
# scripts/setup-dev.sh verifies the preinstalled toolchain instead of
# installing one.
export WL_PREBUILT_DEV="${WL_PREBUILT_DEV:-1}"

case ":${PATH}:" in
    *":/opt/sqlite:"*) ;;
    *) PATH="/opt/sqlite:${PATH}" ;;
esac
case ":${PATH}:" in
    *":/opt/typst:"*) ;;
    *) PATH="/opt/typst:${PATH}" ;;
esac
case ":${PATH}:" in
    *":/opt/cargo/bin:"*) ;;
    *) PATH="/opt/cargo/bin:${PATH}" ;;
esac
case ":${PATH}:" in
    *":${HOME}/.cargo/bin:"*) ;;
    *) PATH="${HOME}/.cargo/bin:${PATH}" ;;
esac
export PATH

# The per-user environment that scripts/setup-dev.sh writes
# (~/.local/share/wordledger-dev/env.sh: Wine prefix, Lavapipe, cargo-xwin)
# is NOT sourced here: it forces software Vulkan, which suits Wine but not a
# native GUI with a real GPU. The repository scripts load it themselves;
# source it by hand when you need it in a shell.

# Marker so the helper scripts can tell that these defaults are loaded.
export WL_CONTAINER_PROFILE=1
