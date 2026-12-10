# Prebuilt development container

The WordLegger image is built by GitHub Actions for Linux x86-64 (Ubuntu 24.04).
It contains the development tools, not WordLegger executables or a copy of the
private source tree. The working checkout is mounted at runtime.

## Contents

- Rust pinned by `rust-toolchain.toml`, Cargo, rustfmt, Clippy, rust-analyzer,
  Windows MSVC Rust target and cargo-xwin 0.23.1.
- C/C++ toolchain, LLVM/Clang, LLD, CMake, Ninja, pkg-config, Python, Git,
  SQLite tools, X11/Wayland and Vulkan build dependencies.
- Wine64, Lavapipe software Vulkan, Xvfb, D-Bus, Poppler, qpdf, ShellCheck,
  GDB and Flatpak/flatpak-builder, Freedesktop 25.08 platform, SDK and Rust extension.
- The locked crates for Linux and Windows are fetched in advance. No application
  sources, SDK/CRT download, licence acceptance, tokens, databases, or personal
  documents are baked in.

## First use

Install Docker Engine (or Docker Desktop using Linux containers) and Git on the
host. Use an x86-64 host; ARM emulation and native ARM are not validated. Allow
substantial storage for the image, SDK, Cargo cache and build outputs. The
container runs as the non-root user `ubuntu`.

The repository is private. Keep the GHCR package private. If necessary, create a
GitHub classic personal access token with `read:packages` and package access,
then authenticate **on the host**:

```bash
read -rsp 'GHCR token: ' GHCR_TOKEN; echo
printf '%s' "$GHCR_TOKEN" | docker login ghcr.io -u YOUR_GITHUB_LOGIN --password-stdin
unset GHCR_TOKEN
docker pull ghcr.io/paolo-santucci/wordlegger-dev:latest
git clone --branch bootstrap/walking-skeleton https://github.com/paolo-santucci/wordlegger.git
cd wordlegger
```

If GitHub organisation SSO applies, authorize the token. Never commit it, put it
in the image, or pass it into the container. After the branch is merged, clone
or switch to the default branch.

### VS Code or Dev Container CLI

Install the VS Code Dev Containers extension, open the repository, and select
**Dev Containers: Reopen in Container**. The configuration uses the image
directly; it does not rebuild it locally. The first creation runs the bootstrap.
Editor extensions are installed by VS Code rather than baked into the image.

Alternatively, on a host with Node.js:

```bash
npx --yes @devcontainers/cli up --workspace-folder .
npx --yes @devcontainers/cli exec --workspace-folder . bash
```

For a plain terminal on Linux, when the host UID/GID is 1000:

```bash
docker run --rm -it --init --platform linux/amd64 \
  -v "$PWD:/workspace" -w /workspace \
  ghcr.io/paolo-santucci/wordlegger-dev:latest bash
bash .devcontainer/bootstrap.sh
```

For other UIDs use the Dev Container CLI/VS Code UID synchronization instead of
running as root. On SELinux-enforcing Linux, an explicitly shared checkout may
require a bind mount with `:Z` (only relabel that checkout, never the entire home).
The plain terminal container is disposable; use a named container without
`--rm` and `docker start -ai NAME` if you want to retain its user state.

## Linux development

```bash
./scripts/doctor.sh linux
./scripts/build.sh linux
./scripts/test.sh linux
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --locked -- -D warnings
python3 tests/check_architecture.py
./scripts/build.sh linux --release
```

The bootstrap is idempotent and can be repeated after checkout changes. Use
`bash .devcontainer/bootstrap.sh --linux-only` to skip Wine initialization
when using a plain shell. It checks the Rust pin and fetches only missing locked
crates if the checkout is newer than the image. No apt install runs on startup.

## Windows cross-compilation and tests

The image includes Wine and cargo-xwin, but not the Microsoft SDK/CRT.
Read the [Microsoft SDK/CRT terms](https://go.microsoft.com/fwlink/?LinkId=2086102).
Only after **your own explicit acceptance**, run inside the container:

```bash
bash .devcontainer/bootstrap.sh --accept-sdk-license
./scripts/doctor.sh windows
./scripts/build.sh windows
./scripts/test.sh windows
./scripts/build.sh windows --release
```

The bootstrap uses the existing setup script to record acceptance in
`~/.local/share/wordlegger-dev/`, create/reuse the Wine prefix, select Lavapipe
and download/cache the SDK/CRT locally. This requires network access and disk
space. Optional SDK/CRT version overrides from setup-dev.sh still apply.
No SDK is uploaded to GHCR. A replacement container may require repeating
acceptance and download. Do not copy the cache into an image or CI artifact.
Windows-native acceptance and Inno Setup packaging remain in the native Windows
CI job; Wine is not a substitute for native Windows 11 validation.

## GUI and packaging

Headless GUI smoke (terminate with Ctrl+C):

```bash
export WORDLEGGER_DEV_PROFILE=container-demo
xvfb-run -a ./scripts/run.sh linux gui
```

Xvfb is a virtual display, not a visible desktop. For interactive GUI tests,
configure display access explicitly for the host (Wayland or X11 socket and
authorized credentials) or run the built Linux binary on a compatible desktop.
Do not use unrestricted `xhost +` or mount your entire home directory. The default
configuration intentionally does not grant host display, DRI, Docker socket,
or privileged access. Use only synthetic data.

For Flatpak packaging:

```bash
cargo vendor --locked vendor
./scripts/package.sh flatpak
```

Flatpak sandboxing inside a container requires host support for nested
unprivileged user namespaces and bubblewrap. If blocked by the container
runtime, use a dedicated compatible packaging environment; do not make the
default Dev Container privileged. The Flatpak SDK is installed system-wide.

## Updates and local image builds

The [Dev Container workflow](../.github/workflows/devcontainer.yml) rebuilds on
relevant pushes to the development/default branches, checks pull requests
without publishing, and supports manual dispatch. The first successful
trusted-branch run publishes `latest` and `sha-<full commit SHA>`; main also
publishes `stable`. SHA tags identify the build input commit, but a rebuild can
replace a tag; use an OCI digest for strict reproducibility. GitHub Actions
uses its own `GITHUB_TOKEN` and package write permission; no PAT in CI.

For updates, pull the image and use **Dev Containers: Rebuild Container**.
User-specific state lives inside the container; checkout and target outputs
survive through the workspace mount, but a rebuild may discard user caches.

For local recipe changes or if GHCR is unavailable:

```bash
docker build --platform linux/amd64 -f .devcontainer/Dockerfile \
  -t ghcr.io/paolo-santucci/wordlegger-dev:latest .
```

The workflow checks offline dependency resolution and bootstrap twice before
pushing, with no SDK acceptance. Native CI remains the full application test
and release build gate. If dependencies or toolchain change, rebuild the image.
Ubuntu and Flatpak packages are resolved at build time (not digest-pinned).
If GHCR rejects a push, verify the package's Actions access and repository
association under package settings. Check the workflow run before assuming a
new image is available.

References: [Dev Containers](https://containers.dev/),
[GHCR publishing](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry),
[cargo-xwin](https://github.com/rust-cross/cargo-xwin).
