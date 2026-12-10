# Prebuilt development container

The WordLegger image is built by GitHub Actions for Linux x86-64 (Ubuntu 24.04).
It contains the development tools, not WordLegger executables or a copy of the
private source tree. The working checkout is mounted at runtime.

## Contents

- Rust pinned by `rust-toolchain.toml`, Cargo, rustfmt, Clippy, rust-analyzer,
  Windows MSVC Rust target and cargo-xwin 0.23.1.
- Vim, Git, GitHub CLI (`gh`), git-filter-repo and ripgrep (`rg`).
- C/C++ toolchain, LLVM/Clang, LLD, CMake, Ninja, pkg-config, Python,
  SQLite tools, X11/Wayland and Vulkan build dependencies.
- Wine64, Lavapipe software Vulkan, Xvfb, D-Bus, Poppler, qpdf, ShellCheck,
  GDB and Flatpak/flatpak-builder, Freedesktop 25.08 platform, SDK and Rust extension.
- The locked crates for Linux and Windows are fetched in advance. No application
  sources, SDK/CRT download, licence acceptance, tokens, databases, or personal
  documents are baked in.

## First use

Install Git and either Docker Engine (or Docker Desktop using Linux containers)
or rootless Podman on the host. Use an x86-64 host; ARM emulation and native ARM are not validated. Allow
substantial storage for the image, SDK, Cargo cache and build outputs. The
container runs as the non-root user `ubuntu`.

The repository is private. Keep the GHCR package private. If necessary, create a
GitHub classic personal access token with `read:packages` and package access,
then authenticate **on the host**. For Docker:

```bash
read -rsp 'GHCR token: ' GHCR_TOKEN; echo
printf '%s' "$GHCR_TOKEN" | docker login ghcr.io -u YOUR_GITHUB_LOGIN --password-stdin
unset GHCR_TOKEN
docker pull ghcr.io/paolo-santucci/wordlegger-devcontainer:latest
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
  ghcr.io/paolo-santucci/wordlegger-devcontainer:latest bash
bash .devcontainer/bootstrap.sh
```

For other UIDs use the Dev Container CLI/VS Code UID synchronization instead of
running as root. On SELinux-enforcing Linux, an explicitly shared checkout may
require a bind mount with `:Z` (only relabel that checkout, never the entire home).
The plain terminal container is disposable; use a named container without
`--rm` and `docker start -ai NAME` if you want to retain its user state.

## Podman (rootless Linux, including Fedora)

Podman uses the same OCI image from GHCR. Docker and a Docker daemon are not
required. On Fedora, if needed, install Podman and Git on the host:

```bash
sudo dnf install podman git
podman info
```

Check that rootless mode is enabled (`podman info --format '{{.Host.Security.Rootless}}'`
should print `true`). Run Podman as your normal host user, not with sudo.

### Authenticate and download

```bash
read -rsp 'GHCR token: ' GHCR_TOKEN; echo
printf '%s' "$GHCR_TOKEN" | podman login ghcr.io -u YOUR_GITHUB_LOGIN --password-stdin
unset GHCR_TOKEN
podman pull --platform linux/amd64 ghcr.io/paolo-santucci/wordlegger-devcontainer:latest
git clone --branch bootstrap/walking-skeleton https://github.com/paolo-santucci/wordlegger.git
cd wordlegger
```

Skip cloning if you already have the checkout. Podman normally stores its
login in the runtime directory; repeat login after a reboot if needed.
Authentication for Git itself is separate from authentication for GHCR.

### Create a persistent development container

From the repository root:

```bash
podman run -d --name wordlegger-dev --init \
  --platform linux/amd64 \
  --userns=keep-id:uid=1000,gid=1000 --user ubuntu \
  -v "$PWD:/workspace:Z" -w /workspace \
  ghcr.io/paolo-santucci/wordlegger-devcontainer:latest

podman exec -it wordlegger-devcontainer bash
bash .devcontainer/bootstrap.sh
./scripts/doctor.sh linux
./scripts/build.sh linux
./scripts/test.sh linux
```

The rootless user namespace maps your host UID/GID to the image's Ubuntu
user (1000:1000), even when your host UID differs. The `:Z` suffix labels
only this checkout for access by this container on SELinux systems such
as Fedora; use `:z` instead only if deliberately sharing the checkout
between several containers. Do not mount/relabel your entire home or
disable SELinux. The container runs unprivileged and does not need the
Podman API socket. On systems without SELinux, the suffix is unnecessary.

To leave, stop, and resume the container:

```bash
exit
podman stop wordlegger-devcontainer
podman start wordlegger-devcontainer
podman exec -it wordlegger-devcontainer bash
```

Cargo's additional downloads, Wine prefix and optional SDK/CRT cache
survive stop/start because the named container retains its writable layer.
The source checkout and build outputs live on the host bind mount.
For Windows cross-builds, follow the explicit license-acceptance procedure
below in the same container. For a Linux-only setup, use
`bash .devcontainer/bootstrap.sh --linux-only` instead.

### VS Code with Podman

On the Linux host, install VS Code and its Dev Containers extension, then
set the following in your **user** settings (not the repository settings):

```json
{
  "dev.containers.dockerPath": "podman"
}
```

The simplest SELinux-compatible approach is to create the named rootless
container using the preceding command and run the bootstrap. In VS Code,
choose **Dev Containers: Attach to Running Container...**, select
`wordlegger-dev`, then open `/workspace`. Install the rust-analyzer and
Even Better TOML extensions in the attached container if desired.
Attach mode does not automatically run the repository's postCreateCommand
or apply all its customizations, so run bootstrap explicitly.

For the automatic Reopen in Container workflow with Podman, use the same
engine setting and adapt a local copy of the Dev Container configuration
to add `--userns=keep-id:uid=1000,gid=1000` to `runArgs`, set
`updateRemoteUserUID` to false, and use an SELinux-aware workspace mount,
for example `"workspaceMount": "source=${localWorkspaceFolder},target=/workspace,type=bind,relabel=private"`
with `"workspaceFolder": "/workspace"` if the installed Podman version
supports that mount syntax. Otherwise use the named-container attach
method above, which uses the explicit `:Z` volume syntax.
Do not commit host-specific overrides to the shared configuration.

### Refresh the image

```bash
podman pull ghcr.io/paolo-santucci/wordlegger-devcontainer:latest
podman stop wordlegger-devcontainer
podman rename wordlegger-devcontainer wordlegger-devcontainer-old
```

Recreate the container using the original `podman run` command, then run
bootstrap again. The old container retains its local state until you
explicitly remove it with `podman rm wordlegger-dev-old`. Do not start
both containers on the same privately relabelled checkout at once.
The new container does not inherit the old one's personal SDK cache or
license marker. The source checkout is not deleted by container removal.

Podman references: [rootless user namespaces and volumes](https://docs.podman.io/en/stable/markdown/podman-run.1.html),
[VS Code engine configuration](https://code.visualstudio.com/remote/advancedcontainers/docker-options).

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
`~/.local/share/wordlegger-devcontainer/`, create/reuse the Wine prefix, select Lavapipe
and download/cache the SDK/CRT locally. This requires network access and disk
space. Optional SDK/CRT version overrides from setup-dev.sh still apply.
No SDK is uploaded to GHCR. A replacement container may require repeating
acceptance and download. Do not copy the cache into an image or CI artifact.
Windows-native acceptance and Inno Setup packaging remain in the native Windows
CI job; Wine is not a substitute for native Windows 11 validation.

## Independent environment smoke tests

The probes are adapted from the original `wordlegger-dev-setup-v2.sh` and live
in `scripts/msvc-smoke/`, outside the production Cargo workspace. They share
the current product dependency pins (including rusqlite 0.43.0 instead of
the original 0.32.1); the Rust source is independent of every application crate.
The script seeds the standalone lock from the product lock, resolves it offline
and builds with `--locked`. The source and outputs are staged under the local
development directory, not the checkout. The default bootstrap never accepts
the SDK licence or builds Windows probes; the explicit licensed bootstrap
builds both and executes the SQLite probe automatically.

```bash
# SDK-free native type-check of both probe sources (also checked by GHCR CI).
./scripts/dev-smoke.sh check-native

# With previously recorded Microsoft SDK/CRT acceptance:
./scripts/dev-smoke.sh build
xvfb-run -a ./scripts/dev-smoke.sh smoke

# In a graphical container session with display integration:
./scripts/dev-smoke.sh gui-smoke

# Refresh diagnostics without compiling or accepting any licence:
./scripts/dev-smoke.sh report
```

The SQLite probe creates an in-memory database, inserts and retrieves 42, and
requires Windows, exit code zero and exact stdout `WORDLEGGER_MSVC_SQLITE_OK`.
The GUI probe requires Windows, WGPU with a Vulkan CPU adapter, and explicit
confirmation via **Confirm rendering and close**. It must return
`WORDLEGGER_WGPU_CPU_OK`; closing without confirmation fails. The GUI probe
is intentionally manual, not a headless automatic pass. Neither probe opens
business data or depends on WordLegger's executables.

The bootstrap generates `build-versions.txt` in the development directory,
plus `wine-versions.txt` and `vulkaninfo.txt` when Wine is configured
(default `~/.local/share/wordlegger-devcontainer/`, or `WL_DEV_DIR`). The build report
records Rust, Cargo, LLVM, cargo-xwin, requested SDK/CRT selections, and
SHA-256 hashes of the standalone lock and available probe executables. It
does not claim the actual Microsoft SDK/CRT versions when not verified.
The executables and licensed cache are local only and never published to GHCR.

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
  -t ghcr.io/paolo-santucci/wordlegger-devcontainer:latest .
```

The workflow checks the presence and version output of Vim, GitHub CLI, Git,
git-filter-repo and ripgrep, offline dependency resolution for Linux and Windows,
and bootstrap twice before pushing, with no SDK acceptance. Native CI remains the full application test
and release build gate. If dependencies or toolchain change, rebuild the image.
Ubuntu and Flatpak packages are resolved at build time (not digest-pinned).
If GHCR rejects a push, verify the package's Actions access and repository
association under package settings. Check the workflow run before assuming a
new image is available.

References: [Dev Containers](https://containers.dev/),
[GHCR publishing](https://docs.github.com/en/packages/working-with-a-github-packages-registry/working-with-the-container-registry),
[cargo-xwin](https://github.com/rust-cross/cargo-xwin).
