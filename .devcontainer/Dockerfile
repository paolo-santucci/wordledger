# syntax=docker/dockerfile:1
FROM ubuntu:24.04

LABEL org.opencontainers.image.source="https://github.com/paolo-santucci/wordlegger" \
      org.opencontainers.image.description="WordLegger x86-64 development environment (no application sources or Microsoft SDK)"
SHELL ["/bin/bash", "-o", "pipefail", "-c"]
ARG DEBIAN_FRONTEND=noninteractive
ENV LANG=C.UTF-8 LC_ALL=C.UTF-8
RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates curl git gh git-filter-repo vim build-essential pkg-config file sudo \
    clang lld llvm cmake ninja-build python3 \
    libssl-dev libxkbcommon-dev libwayland-dev libx11-dev libxcursor-dev \
    libxi-dev libxrandr-dev libvulkan-dev libfontconfig1-dev \
    libxcb-render0-dev libxcb-shape0-dev libxcb-xfixes0-dev \
    libudev-dev libdbus-1-dev flatpak flatpak-builder elfutils gettext xvfb xauth \
    wine wine64 fonts-wine libvulkan1 vulkan-tools mesa-vulkan-drivers \
    dbus-x11 qpdf poppler-utils shellcheck gdb ripgrep jq sqlite3 unzip x11-utils \
    && rm -rf /var/lib/apt/lists/* \
    && if ! command -v clang-cl >/dev/null; then \
         printf '#!/bin/sh\nexec clang --driver-mode=cl "$@"\n' >/usr/local/bin/clang-cl; \
         chmod 755 /usr/local/bin/clang-cl; fi \
    && (id ubuntu >/dev/null 2>&1 || useradd -m -s /bin/bash ubuntu) \
    && usermod -s /bin/bash ubuntu \
    && printf 'ubuntu ALL=(root) NOPASSWD:ALL\n' >/etc/sudoers.d/ubuntu \
    && chmod 0440 /etc/sudoers.d/ubuntu

# System-wide redistributable Flatpak SDK/runtime. The application is not packaged here.
RUN flatpak --system remote-add --if-not-exists flathub https://flathub.org/repo/flathub.flatpakrepo \
    && flatpak --system install -y --noninteractive flathub \
       org.freedesktop.Platform//25.08 org.freedesktop.Sdk//25.08 \
       org.freedesktop.Sdk.Extension.rust-stable//25.08

USER ubuntu
ENV HOME=/home/ubuntu \
    CARGO_HOME=/home/ubuntu/.cargo \
    RUSTUP_HOME=/home/ubuntu/.rustup \
    PATH=/home/ubuntu/.cargo/bin:$PATH \
    WL_PREBUILT_DEV=1 \
    CARGO_TERM_COLOR=always
WORKDIR /home/ubuntu
ARG XWIN_VERSION=0.23.1
RUN --mount=type=bind,source=rust-toolchain.toml,target=/tmp/rust-toolchain.toml,ro \
    toolchain=$(sed -n 's/^channel = "\([^"]*\)"/\1/p' /tmp/rust-toolchain.toml) \
    && test -n "$toolchain" \
    && curl --proto '=https' --tlsv1.2 -fsSL https://sh.rustup.rs -o /tmp/rustup-init.sh \
    && sh /tmp/rustup-init.sh -y --no-modify-path --default-toolchain none \
    && rm /tmp/rustup-init.sh \
    && rustup toolchain install "$toolchain" --profile minimal --component rustfmt --component clippy --component rust-analyzer --no-self-update \
    && rustup default "$toolchain" \
    && rustup target add x86_64-pc-windows-msvc --toolchain "$toolchain" \
    && cargo install cargo-xwin --version "=$XWIN_VERSION" --locked \
    && cargo-xwin --version

# Fetch crates for both supported targets using manifests and empty stub targets.
# BuildKit bind mounts keep private workspace files out of image layers.
RUN --mount=type=bind,source=.,target=/inputs,ro \
    stage=$(mktemp -d) \
    && cp /inputs/Cargo.toml /inputs/Cargo.lock "$stage/" \
    && for manifest in /inputs/apps/*/Cargo.toml /inputs/crates/*/Cargo.toml; do \
         relative=${manifest#/inputs/}; directory="$stage/${relative%/Cargo.toml}"; \
         mkdir -p "$directory/src"; cp "$manifest" "$directory/Cargo.toml"; \
         case "$relative" in apps/*) printf 'fn main() {}\n' >"$directory/src/main.rs";; \
           crates/*) touch "$directory/src/lib.rs";; esac; \
       done \
    && cd "$stage" \
    && cargo fetch --locked --target x86_64-unknown-linux-gnu --target x86_64-pc-windows-msvc \
    && cd "$HOME" && rm -rf "$stage"

CMD ["sleep", "infinity"]
