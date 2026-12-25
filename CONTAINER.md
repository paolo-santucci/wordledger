# Development container

One image has every tool that may be redistributed to develop WordLedger on
Linux and cross-build it for Windows: the pinned Rust toolchain with the MSVC
target and cargo-xwin, LLVM/Clang, the GUI build dependencies, Wine with
Lavapipe (CPU Vulkan) to run the Windows binaries, flatpak-builder with the
Freedesktop 25.08 runtimes, `age` for backup recovery, the Typst CLI the
tests use, and the command-line tools. The Microsoft SDK/CRT
that cargo-xwin needs cannot ship in an image: its terms must be accepted by
each developer, so the bootstrap downloads it into your home, and only after
your explicit acceptance.

The image is published as **`ghcr.io/paolo-santucci/wordledger`** (private,
like the repository), built from
[`container/Containerfile`](container/Containerfile) following the
[common container rules](container/common/RULES.md). It contains development
tools only: no WordLedger executables, no application sources, no SDK/CRT, no
tokens or personal documents. Use only synthetic data; Wine is not a security
sandbox.

- [What is in the image](#what-is-in-the-image)
- [Get the image](#get-the-image)
- [Use it with airtight-box](#use-it-with-airtight-box) (recommended for agents)
- [Use it with Podman](#use-it-with-podman)
- [Use it with Docker](#use-it-with-docker)
- [Cloud](#cloud)
- [Bootstrap](#bootstrap)
- [Smoke tests](#smoke-tests)
- [Linux development](#linux-development)
- [Windows cross-compilation and tests](#windows-cross-compilation-and-tests)
- [Independent environment probes](#independent-environment-probes)
- [GUI and packaging](#gui-and-packaging)
- [Build the image locally](#build-the-image-locally)
- [How CI builds and publishes the image](#how-ci-builds-and-publishes-the-image)
- [What the image does not contain](#what-the-image-does-not-contain)
- [Troubleshooting](#troubleshooting)
- [Changes: common container parts](#changes-common-container-parts)
- [Changes from the old dev container](#changes-from-the-old-dev-container)

## What is in the image

| Component | Details |
| --- | --- |
| Base | Ubuntu 24.04, `linux/amd64` (ARM is not validated) |
| Rust | The channel in `rust-toolchain.toml`, with rustfmt, Clippy, rust-analyzer and the `x86_64-pc-windows-msvc` target, through rustup in `/opt/rustup`; cargo-xwin 0.23.1 in `/opt/cargo/bin`. `CARGO_HOME` stays `~/.cargo`, so the crate cache belongs to you |
| Native build | `build-essential`, LLVM/Clang with a `clang-cl` shim, LLD, CMake, Ninja, pkg-config, Python, and the X11/Wayland/xkbcommon/Vulkan/fontconfig/udev/D-Bus/OpenSSL development packages of the egui/eframe/wgpu GUI |
| Windows runtime | Wine64 with `fonts-wine`, Lavapipe (`mesa-vulkan-drivers`) and `vulkan-tools` |
| Packaging | `flatpak`, `flatpak-builder` and, system-wide, `org.freedesktop.Platform//25.08`, `org.freedesktop.Sdk//25.08`, `org.freedesktop.Sdk.Extension.rust-stable//25.08`; `elfutils`, `gettext` |
| Diagnostics | Xvfb, D-Bus, `x11-utils`, `wayland-info`, Poppler, qpdf, SQLite tools, GDB |
| Recovery | `age` and `age-keygen`, with `sqlite3` (the official build in `/opt/sqlite`, checksum-verified, which has the `sqlite_dbpage` table `.recover` needs) and `unzip`: the standard tools that recover a backup without WordLedger |
| Test tools | Typst CLI 0.14.2 in `/opt/typst` (official release, checksum-verified; recompiles an exported document bundle, never shipped) and PyYAML (`python3-yaml`) |
| Tools | `git`, `git-filter-repo`, `gh` (from GitHub's apt repository), `vim`, `ripgrep` (`rg`), `just`, `shellcheck`, `jq`, `curl`, `openssh-client`, `bash-completion` |
| Seed | A crate cache for `Cargo.lock`, Linux and Windows targets (`/opt/cargo-seed`); the bootstrap copies it into `~/.cargo`, so builds and tests work offline |
| User | `dev`, uid/gid 1000, **no sudo** |
| Helpers | `wordledger-bootstrap`, `wordledger-smoke-test` |

`WL_PREBUILT_DEV=1` is set in the image: `scripts/setup-dev.sh` then verifies
the preinstalled packages and toolchain instead of installing anything, and
never calls sudo. `/etc/profile.d/10-wordledger.sh`, read by login shells and
by interactive bash, restores `RUSTUP_HOME`, `WL_PREBUILT_DEV` and `PATH` for
shells that do not inherit the image environment. It does **not** source the
per-user `~/.local/share/wordledger-dev/env.sh`, which forces software Vulkan
for Wine: the repository scripts load it themselves, and you can `source` it
when you need it in a shell.

## Get the image

The package is private. Create a GitHub personal access token (classic) with
`read:packages` and log in on the host, never in the image or in a committed
file:

```bash
read -rsp 'GHCR read token: ' GHCR_TOKEN; echo
printf '%s' "$GHCR_TOKEN" | podman login ghcr.io -u YOUR_GITHUB_LOGIN --password-stdin
unset GHCR_TOKEN
podman pull ghcr.io/paolo-santucci/wordledger:latest
```

Tags: `latest` (the last build of `main` or `bootstrap/walking-skeleton`),
`sha-<commit>` (every published build), `YYYYMMDD` (weekly rebuild).
Ubuntu and Flatpak packages are resolved at build time, not digest-pinned:
for an exact image use the digest. To build the image yourself, see
[Build the image locally](#build-the-image-locally).

## Use it with airtight-box

[airtight-box](https://github.com/paolo-santucci/airtight-box) runs the image
as a persistent rootless Podman container with its own home, no access to
your real home, and SELinux enforcing. It is the recommended way to let coding
agents work on WordLedger.

```bash
airtight-box wordledger --image ghcr.io/paolo-santucci/wordledger:latest \
    --home-mode shared --gpu auto --gui wayland \
    --pids 4096 --memory 12g

airtight-box --enter wordledger
gh auth login && gh auth setup-git      # the repository is private
wordledger-bootstrap --clone            # clones bootstrap/walking-skeleton into ~/wordledger
cd ~/wordledger
./scripts/test.sh linux
```

- **Home:** `/home/wordlegger` inside the container,
  `~/airtight-home/wordledger` on the host. With `--home-mode shared` you can
  open the checkout from the host as your own files. The crate cache, the
  Wine prefix and, once accepted, the SDK/CRT cache live there and survive a
  new container. The image's `dev` account is renamed after the box
  (`wordledger`), like its home.
- **GUI:** `--gui wayland` lets the desktop app open on your desktop. It needs
  the airtight-box SELinux domain, installed once (see the airtight-box
  README). Without it, use `--gui none`: tests and Wine run headless.
- **Root:** there is no sudo. Run administrative commands from the host with
  `airtight-box --root-run wordledger COMMAND` (create the box with
  `--packages` if you need `apt-get`).
- **Updating the image:** pull the new image, remove the container and create
  it again with the same command. The home is kept; run `wordledger-bootstrap`
  again, it only changes what is missing.

## Use it with Podman

Rootless Podman, with your checkout on the host mounted into the container:

```bash
git clone --branch bootstrap/walking-skeleton https://github.com/paolo-santucci/wordledger.git
cd wordledger
podman run -d --name wordledger --init \
    --userns=keep-id:uid=1000,gid=1000 \
    -v "$PWD":/workspace:Z \
    -v wordledger-home:/home/dev \
    --memory 12g --pids-limit 4096 \
    ghcr.io/paolo-santucci/wordledger:latest sleep infinity

podman exec -it wordledger bash -l
wordledger-bootstrap
```

What each option does:

| Option | Why |
| --- | --- |
| `--userns=keep-id:uid=1000,gid=1000` | Maps your host user onto `dev`, whatever your host uid, so the checkout is writable and new files belong to you |
| `-v "$PWD":/workspace:Z` | The checkout. `:Z` gives it a private SELinux label for this container, so SELinux stays on. Use `:z` instead only if you deliberately share the checkout between containers; never relabel your whole home and do not disable SELinux |
| `-v wordledger-home:/home/dev` | A named volume for the home: crate cache, Wine prefix, SDK/CRT cache and licence record, git configuration and GitHub login survive a new container |
| `--init` | Reaps the Wine and wineserver processes |
| `--memory`, `--pids-limit` | The GUI crates and Wine need room; the pids limit counts threads |

The container runs unprivileged and does not need the Podman API socket.
For GPU rendering of the native GUI add `--device /dev/dri`. For a one-off
shell instead of a long-running container:

```bash
podman run -it --rm --init --userns=keep-id:uid=1000,gid=1000 \
    -v "$PWD":/workspace:Z -v wordledger-home:/home/dev \
    ghcr.io/paolo-santucci/wordledger:latest
```

Root commands: `podman exec --user root wordledger apt-get install -y
PACKAGE`. Changes made this way stay in that container only, and
`scripts/setup-dev.sh` in prebuilt mode reports missing packages instead of
installing them: add lasting packages to the Containerfile.

## Use it with Docker

The image works with Docker Engine or Docker Desktop (Linux containers):

```bash
docker run -it --rm --init -v "$PWD":/workspace -v wordledger-home:/home/dev \
    ghcr.io/paolo-santucci/wordledger:latest
```

The development user is uid 1000: the checkout must be writable by uid 1000
(or pass `--user "$(id -u):$(id -g)"`). Building the image needs BuildKit
(`docker buildx`).

## Cloud

In a Claude Code cloud session the machine is itself a disposable container:
you are root, the checkout belongs to root, and HTTPS leaves only through the
session's proxy on `127.0.0.1`, which re-signs TLS with its own certificate.
Run from the checkout:

```bash
# 1. Docker and the image, only if missing
if ! docker info >/dev/null 2>&1; then
    nohup dockerd >/tmp/dockerd.log 2>&1 &
    for _ in $(seq 30); do docker info >/dev/null 2>&1 && break; sleep 1; done
fi
image=ghcr.io/paolo-santucci/wordledger:latest
docker image inspect "$image" >/dev/null 2>&1 || docker pull "$image"

# 2. dev (uid 1000) must be able to write the checkout; root's git must still trust it
chown -R 1000:1000 .
git config --global --add safe.directory "$PWD"

# 3. The container, with the session's proxy and certificate
docker rm -f wordledger 2>/dev/null     # a container left from before a restart
ca=/run/agent-ca/ca-bundle.crt
docker run -d --name wordledger --init --network host --user dev \
    -v "$PWD":/workspace -v wordledger-home:/home/dev \
    -v /root/.ccr:/run/agent-ca:ro \
    --memory 12g --pids-limit 4096 \
    -e HTTPS_PROXY -e https_proxy -e NO_PROXY -e no_proxy \
    -e SSL_CERT_FILE="$ca" -e CURL_CA_BUNDLE="$ca" -e GIT_SSL_CAINFO="$ca" \
    -e CARGO_HTTP_CAINFO="$ca" -e REQUESTS_CA_BUNDLE="$ca" \
    "$image" sleep infinity

# 4. Set-up and checks
docker exec wordledger bash -lc 'wordledger-bootstrap --non-interactive --skip-smoke-test'
docker exec -d wordledger bash -lc 'wordledger-smoke-test --full >~/smoke-full.log 2>&1; echo "exit $?" >>~/smoke-full.log'
docker exec wordledger tail -n 20 /home/dev/smoke-full.log      # repeat until the last line is "exit ..."
```

| Choice | Why |
| --- | --- |
| `--network host` | The proxy listens on the session's loopback, which a bridged container cannot reach. The container therefore shares the session's network: use it only on a disposable machine |
| `-v /root/.ccr:/run/agent-ca:ro` | The directory with the session's CA certificates (public certificates, no keys). Mounting the directory keeps the bundle current if the session replaces the file |
| `-e NAME` without a value | Passes the session's value without writing it in a file. Do not pass `GH_TOKEN` or other credentials |
| `chown` | The image's user is `dev`, uid 1000, and has no sudo. Files that root creates later in the checkout belong to root: run the `chown` again if `dev` gets `Permission denied` |

- Edit, commit and push from the session, which has the git identity and the
  GitHub access; build and test in the container with `docker exec`. The
  bootstrap's reminders about the git identity and `gh auth login` can be
  ignored.
- `--full` can take longer than the 30 minutes a session allows a background
  command by default, hence `docker exec -d` and the log. To be quicker, run
  `wordledger-smoke-test --project`, then at the same time the three shares of
  the tests that CI uses (`python3 scripts/ci/test_shards.py core`, `heavy-a`
  and `heavy-b`) and `cargo build --workspace --release --locked`.
- If the session's machine restarts, Docker is off, running tests are lost and
  the proxy has a new port, which the old container does not know. Run the
  block again: it replaces the container and keeps the home volume and `target/`.
- `--non-interactive` never accepts the Microsoft SDK/CRT licence, so the
  Windows cross-build stays off. An agent must not pass
  `--accept-sdk-license` unless you have told it that you accept the terms. The
  download also needs `aka.ms` and `download.visualstudio.microsoft.com` among
  the environment's allowed domains; without them it stops with a 403.
- The container, the home volume and the checkout disappear with the session:
  push your work.

## Bootstrap

`wordledger-bootstrap` sets up what an image cannot carry, because it is
personal, needs your consent or belongs to one checkout. It never needs root
and every step checks before it changes anything, so you can run it again at
any time, for example after the checkout changes.

| Step | What it does |
| --- | --- |
| git identity | Asks for `user.name` and `user.email` if they are missing; sets `init.defaultBranch=main` and `core.editor=vim` only when unset |
| GitHub CLI | Uses `GH_TOKEN`/`GITHUB_TOKEN` if set, otherwise runs `gh auth login` and `gh auth setup-git` (needed to clone the private repository) |
| Checkout | Finds the checkout (current directory, `/workspace`, `~/wordledger`) or clones `bootstrap/walking-skeleton` with `--clone[=DIR]` |
| safe.directory | Marks the checkout safe only if git refuses it (owned by another uid) |
| Microsoft licence | Chooses the set-up mode: **linux** (`--linux-only`), **wine** (default: Wine prefix and Lavapipe, no Microsoft download) or **full** (Windows cross toolchain). Full needs your acceptance: recorded earlier, given with `--accept-sdk-license`, or answered `y` at the prompt in a terminal. It is never implied |
| Crate cache | Copies the image's seed into `~/.cargo`, then `cargo fetch --locked` for both targets if the checkout added crates |
| Environment | Runs `scripts/setup-dev.sh` in the chosen mode (under `xvfb-run` when Wine needs a display and there is none): writes `~/.local/share/wordledger-dev/env.sh`, initialises the Wine prefix and checks the Wine runner contract; then `scripts/doctor.sh linux` (and `windows` unless `--linux-only`) |
| Windows toolchain | Full mode only: `cargo xwin cache xwin` downloads the SDK/CRT into your development directory, then `scripts/dev-smoke.sh build` and `smoke` cross-build the probes and run the SQLite one under Wine |
| Reports | `scripts/dev-smoke.sh report` |
| Smoke test | Runs `wordledger-smoke-test` at the level you choose |

```text
wordledger-bootstrap [options]
  --non-interactive    never prompt; steps that need input are reported instead
  --interactive        prompt even when stdin does not look like a terminal
  --repo DIR           the checkout
  --clone[=DIR]        clone the repository into DIR (default ~/wordledger),
                       branch bootstrap/walking-skeleton
  --linux-only         native Linux only: no Wine prefix, no Windows toolchain
  --accept-sdk-license accept the Microsoft SDK/CRT terms and set up the
                       Windows (MSVC) cross toolchain
  --skip-project-setup skip WordLedger's steps (licence, crates, the
                       repository set-up scripts, reports)
  --skip-smoke-test    do not run the smoke test at the end
  --smoke-level LEVEL  image | project | full  (default: image)
```

`scripts/setup-dev.sh` overrides still apply (`WL_DEV_DIR`, `WL_WINEPREFIX`,
`XWIN_SDK_VERSION`, `XWIN_CRT_VERSION`, `WL_LAVAPIPE_ICD`, `WINEDEBUG`).
`WORDLEDGER_REPO_URL` and `WORDLEDGER_REPO_BRANCH` override the clone source.
The script ends with a summary of what is still to do by hand and exits with
status 1 if anything failed.

## Smoke tests

`wordledger-smoke-test` checks that the environment is healthy. It runs every
check and reports all problems at once; warnings do not fail the run.

| Level | Checks |
| --- | --- |
| *(default)* image | Non-root user, writable home, image environment, UTF-8 locale. `git`, `gh`, `git-filter-repo`, `vim`, `rg`, `just`, `curl`, `jq`, `shellcheck`, `python3`, `sqlite3`, `unzip`, `age`, `age-keygen`, `typst`, `cargo`, `rustc`, `cargo-xwin`, `clang`, `clang-cl`, `lld`, `cmake`, `ninja`, `pkg-config`, `gdb`, `wine`, `vulkaninfo`, `qpdf`, `pdfinfo`, `flatpak`, `flatpak-builder`, `xvfb-run`, `dbus-run-session`, each one found and the main ones exercised (commit, history rewrite, search, headless edit, a recipe, lint, an `age` encryption round trip). Typst is 0.14.2 and compiles a document; Python imports `yaml`; `sqlite3` reads `sqlite_dbpage`. `rustc` is the pinned toolchain with rustfmt, Clippy, rust-analyzer and the MSVC target; cargo-xwin is 0.23.1; `cargo` builds and runs a crate offline. `pkg-config` finds the GUI dependencies; Lavapipe exposes a CPU Vulkan device; `wine --version` runs; the three Flatpak refs are installed; Xvfb and a private D-Bus start. The crate seed and its copy in your home. The per-user environment (`env.sh`, Wine prefix, licence record), warnings if missing. Host: display, GPU render node, session bus |
| `--project` | Also: the per-user environment is required; the checkout is readable by git and writable; its pinned toolchain is installed; `Cargo.lock` is committed and resolves offline for both targets; `scripts/doctor.sh linux`, `cargo fmt --check`, `tests/check_architecture.py`, `scripts/dev-smoke.sh check-native` and `cargo check --workspace --all-targets --locked` pass |
| `--full` | Also what the native Linux CI job runs: `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, the release build and its four executables. With the Microsoft licence accepted, also `scripts/doctor.sh windows` and `scripts/build.sh windows` |

```bash
wordledger-smoke-test              # the image, offline
wordledger-smoke-test --project    # plus doctor, fmt, architecture, cargo check
wordledger-smoke-test --full       # plus Clippy, tests, release (and Windows)
```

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

The bootstrap checks the Rust pin and fetches only the locked crates the
image does not have yet. No package is installed at start-up.

## Windows cross-compilation and tests

The image includes Wine and cargo-xwin, but not the Microsoft SDK/CRT. Read
the [Microsoft SDK/CRT terms](https://go.microsoft.com/fwlink/?LinkId=2086102).
Only after **your own explicit acceptance**, run inside the container:

```bash
wordledger-bootstrap --accept-sdk-license
./scripts/doctor.sh windows
./scripts/build.sh windows
./scripts/test.sh windows
./scripts/build.sh windows --release
```

The bootstrap passes the acceptance to `scripts/setup-dev.sh`, which records
it in `~/.local/share/wordledger-dev/ms-sdk-license-accepted`; the SDK/CRT
cache goes to `~/.local/share/wordledger-dev/xwin-cache`. Both are in your
home, so a new container with the same home does not ask again. This needs
network access and disk space. The SDK/CRT is never uploaded to GHCR: do not
copy the cache into an image or a CI artifact. Native Windows 11 validation
stays in the Windows job of `ci.yml` and the Inno Setup installer is built by
`windows-build.yml`; Wine is not a substitute for them.

## Independent environment probes

The probes in `scripts/msvc-smoke/` live outside the production workspace and
share its dependency pins; `scripts/dev-smoke.sh` stages them under the
development directory, never in the checkout:

```bash
./scripts/dev-smoke.sh check-native            # SDK-free type check (also in the smoke test)
./scripts/dev-smoke.sh build                   # needs the accepted licence
xvfb-run -a ./scripts/dev-smoke.sh smoke       # SQLite probe under Wine
./scripts/dev-smoke.sh gui-smoke               # manual, in a graphical session
./scripts/dev-smoke.sh report                  # versions and hashes, no licence needed
```

The SQLite probe must print `WORDLEDGER_MSVC_SQLITE_OK` with exit code zero;
the GUI probe needs a click on **Confirm rendering and close** and must print
`WORDLEDGER_WGPU_CPU_OK`. Reports go to `~/.local/share/wordledger-dev/`
(`build-versions.txt`, `wine-versions.txt`, `vulkaninfo.txt`).

## GUI and packaging

Headless GUI run (stop with Ctrl+C):

```bash
export WORDLEDGER_DEV_PROFILE=container-demo
xvfb-run -a ./scripts/run.sh linux gui
```

Xvfb is a virtual display, not a visible desktop. With airtight-box `--gui
wayland` the app opens on your desktop with SELinux still enforcing. With
plain Podman, do not use `xhost +`, mount your home or make the container
privileged to get a window. Use only synthetic data.

For Flatpak packaging:

```bash
cargo vendor --locked vendor
./scripts/package.sh flatpak
```

Flatpak sandboxing inside a container needs nested unprivileged user
namespaces and bubblewrap; if the runtime blocks them, use a dedicated
packaging environment rather than a privileged container.

## Build the image locally

The build context is the repository root, and the common parts come from the
`container/common` submodule; the recipe uses `RUN` bind mounts, so it needs
BuildKit (`docker buildx`) or Buildah/Podman:

```bash
git submodule update --init
podman build -f container/Containerfile -t wordledger .
```

Then use `localhost/wordledger` instead of
`ghcr.io/paolo-santucci/wordledger:latest` in the commands above. Build
arguments:

| Argument | Default |
| --- | --- |
| `XWIN_VERSION` | `0.23.1` (what `scripts/setup-dev.sh` expects) |
| `TYPST_VERSION` | `0.14.2` (what the tests expect; `ci.yml` pins the same) |
| `TYPST_SHA256` | The SHA-256 of the official `x86_64-unknown-linux-musl` archive of that version |
| `SQLITE_TOOLS_VERSION`, `SQLITE_YEAR` | `3550000`, `2026` (the official `sqlite-tools-linux-x64` archive; `ci.yml` pins the same) |
| `SQLITE_TOOLS_SHA3` | The SHA3-256 of that archive, as published on sqlite.org |

The Rust channel comes from `rust-toolchain.toml`. Only the Cargo manifests,
`Cargo.lock`, `rust-toolchain.toml`, the files in `container/` and the common
parts are sent to the build (`.dockerignore`, which Podman reads too). If dependencies
or the toolchain change, rebuild the image.

## How CI builds and publishes the image

`.github/workflows/container.yml`:

| Trigger | Builds and tests | Publishes |
| --- | --- | --- |
| Push to `main` or `bootstrap/walking-skeleton` touching `container/**`, `.dockerignore`, `.gitmodules`, `rust-toolchain.toml` or the workflow | yes | `latest`, `sha-<commit>` |
| Pull request touching the same paths | yes | no |
| Weekly schedule (Monday 06:17 UTC, on `main`): Ubuntu security fixes, a fresh crate seed | yes | `latest`, `sha-<commit>`, `YYYYMMDD` |
| Manual run on `main` or `bootstrap/walking-skeleton` | yes | yes |

The image is the environment, not the application: a change to the sources,
to `Cargo.toml`, `Cargo.lock` or `scripts/` does not start the workflow. The
crate seed and the system packages catch up at the weekly rebuild; until then
the bootstrap and Cargo fetch what is missing.

Every run lints the container scripts (following the common frameworks),
`scripts/setup-dev.sh` and
`scripts/dev-smoke.sh` with shellcheck, executes the image smoke test without
network, runs the bootstrap twice (with network, **without** accepting the
Microsoft licence) into a home volume and checks that no acceptance was
recorded and the reports exist, then runs the `--full` smoke test **with the
network disabled**. Nothing is published unless every step passes. Registry
login uses the workflow's scoped `GITHUB_TOKEN`; keep the package private and
give the repository Actions access in the package settings.

Dependabot (`.github/dependabot.yml`) opens a pull request against
`bootstrap/walking-skeleton` when `container/common` changes; the same
workflow tests it. Dependabot reads its configuration from `main`, so it
starts once the file reaches `main`.

## What the image does not contain

- **The Microsoft SDK/CRT:** downloaded per user after acceptance.
- **Application sources and executables:** only manifests enter the build;
  the bind mounts keep the private workspace out of the layers.
- **Anything personal:** git identity, GitHub login, tokens, the Wine prefix
  and caches are created in your home by the bootstrap.
- **sudo:** the development user cannot become root. Root work goes through
  the host (`podman exec --user root`, `airtight-box --root-run`), so an agent
  working as the development user cannot either.

## Troubleshooting

| Symptom | Fix |
| --- | --- |
| `denied` / `unauthorized` pulling the image | Log in to `ghcr.io` with a `read:packages` token (see [Get the image](#get-the-image)) |
| `Permission denied` on `/workspace` | Rootless Podman: use `--userns=keep-id:uid=1000,gid=1000` and mount with `:Z` |
| `git` refuses the checkout (`dubious ownership`) | Run `wordledger-bootstrap` (marks it safe) |
| `could not clone` | The repository is private: `gh auth login && gh auth setup-git`, then `wordledger-bootstrap --clone` |
| `Prebuilt image lacks ...` from `setup-dev.sh` | The image is older than the checkout's requirements: pull or rebuild it |
| `the checkout pins Rust X, which the image does not have` | Pull a newer image (prebuilt mode does not install toolchains) |
| `Microsoft SDK/CRT licence not accepted` | Read the terms, then `wordledger-bootstrap --accept-sdk-license` |
| Wine prefix initialisation fails headless | Run the bootstrap (it uses `xvfb-run`), or `xvfb-run -a ./scripts/setup-dev.sh --wine-only` |
| `Wayland display reachable` fails | airtight-box: `airtight-box --gui-status wordledger`; after a new login, `airtight-box --restart wordledger` |
| `this shell lacked RUSTUP_HOME ...` | You entered without the image environment; open a login shell (`bash -l`) |
| `podman build` fails on `container/common/...` | The submodule is not checked out: `git submodule update --init` |

## Changes: common container parts

The scripts are now built on
[common-container](https://github.com/paolo-santucci/common-container),
included as the `container/common` submodule: the common packages (now with
`just`), the user, the profile installation, the bootstrap and smoke-test
frameworks and the Rust stack are shared by every project.

- `--skip-project-setup` now skips all of WordLedger's steps, the licence
  step included (it used to skip only the crates and the set-up scripts).
- The image records its Rust toolchain in `/opt/rustup/cc-toolchain` (it was
  `/opt/rustup/wordledger-toolchain`).
- The bootstrap no longer reports the display, the GPU and the session bus:
  the smoke test does, as warnings.
- The `USERNAME`, `USER_UID` and `USER_GID` build arguments are gone: the
  user is always `dev`, uid/gid 1000.

## Changes from the old dev container

The VS Code dev container configuration (`.devcontainer/`,
`docs/DEV-CONTAINER.md`, `.github/workflows/devcontainer.yml`) was replaced by
this setup:

- The image is now `ghcr.io/paolo-santucci/wordledger`;
  `wordledger-devcontainer` is no longer updated.
- The user is `dev` instead of `ubuntu` and has **no** passwordless sudo
  (`scripts/setup-dev.sh` never needed it in prebuilt mode). The checkout is
  mounted at `/workspace`.
- Rust and cargo-xwin live in `/opt` instead of `/home/ubuntu`, so they
  survive a home volume; the crate cache moved from the image's `CARGO_HOME`
  to a seed the bootstrap copies into `~/.cargo`.
- `bash .devcontainer/bootstrap.sh` became `wordledger-bootstrap`, installed
  in the image, with the same three modes (`--linux-only`, default Wine,
  `--accept-sdk-license`); in a terminal it now also offers the licence
  instead of silently staying in Wine mode.
- `wordledger-smoke-test` replaces the inline checks of the old workflow and
  adds the Linux CI gates, run offline in CI.
- `gh` comes from GitHub's apt repository.
- The default command is a login shell instead of `sleep infinity`.
