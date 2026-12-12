# WordLegger

Local-first translation business management application for Windows 11 and Linux.

## Walking skeleton

The workspace provides a desktop app, CLI, stdio MCP server, and Typst rendering worker. The desktop app starts in Italian and can switch to English. It now has explicit dataset creation and upgrade, a versioned schema, verified age-encrypted backups and restore. For development, use only synthetic data. The source-code license has not been selected.

## Development setup

The recommended environment is the prebuilt development container `ghcr.io/paolo-santucci/wordlegger` (private; its common parts come from the `container/common` submodule, [common-container](https://github.com/paolo-santucci/common-container)), usable with rootless Podman (SELinux on), [airtight-box](https://github.com/paolo-santucci/airtight-box) or Docker:

```bash
podman run -it --rm --init --userns=keep-id:uid=1000,gid=1000 \
    -v "$PWD":/workspace:Z -v wordlegger-home:/home/dev \
    ghcr.io/paolo-santucci/wordlegger:latest
wordlegger-bootstrap            # add --accept-sdk-license only after reading the Microsoft terms
```

`wordlegger-bootstrap` sets up git, GitHub CLI, the crate cache, the Wine prefix and, with your acceptance, the Windows cross toolchain; `wordlegger-smoke-test` checks the environment. The image also has `age`, `sqlite3` and `unzip`, the standard tools for recovering a backup without WordLegger. See the **[container guide](CONTAINER.md)** for registry login, Podman and airtight-box options, Linux/Windows builds, probes, GUI and packaging. For a manually provisioned x86-64 Ubuntu container, use the commands below. `rust-toolchain.toml` pins Rust, and `Cargo.lock` pins the dependency graph.

```bash
./scripts/setup-dev.sh --linux-only
./scripts/doctor.sh linux
./scripts/build.sh linux
./scripts/test.sh linux
./scripts/build.sh linux --release
```

For Windows MSVC cross-builds, review the [Microsoft SDK/CRT terms](https://go.microsoft.com/fwlink/?LinkId=2086102). If you accept those terms, run the following in the same container. Setup uses a dedicated Wine prefix and selects Lavapipe for software Vulkan. It does not edit shell startup files.

```bash
./scripts/setup-dev.sh --accept-sdk-license
source ~/.local/share/wordlegger-dev/env.sh
./scripts/doctor.sh windows
./scripts/build.sh windows
./scripts/build.sh windows --release
./scripts/test.sh windows
```

`./scripts/setup-dev.sh --wine-only` configures and smoke-tests the Wine runner without downloading the Microsoft SDK or CRT. Run full setup after accepting those terms to enable cross-builds.

## Run the synthetic demonstration

```bash
export WORDLEGGER_DEV_PROFILE=phase0-demo
./scripts/run.sh linux gui
```

No interface creates a dataset implicitly: confirm its creation in the GUI first (until then the CLI exits 4 with `DATASET_NOT_INITIALIZED`). Both external interfaces start disabled in a fresh profile. Enable CLI read-only or read-write in the GUI, then use a second terminal with the same profile. For Windows under Wine, substitute `windows` consistently in all commands.

```bash
export WORDLEGGER_DEV_PROFILE=phase0-demo
./scripts/run.sh linux cli demo show
./scripts/run.sh linux cli demo increment --expected-revision 0
```

Use the revision returned by `demo show` for subsequent increments; writes require read-write access. For MCP, enable its independent policy before starting the server. Configure your client to launch `./scripts/run.sh linux mcp` with the same profile. It offers `read_demo` and `increment_demo`; write calls require read-write permission and the expected revision. Disabling MCP ends its session.

To render a synthetic PDF:

```bash
printf '%s\n' '{"schema_version":1,"label":"Synthetic document"}' |
  ./scripts/run.sh linux render-worker > smoke.pdf
```

## Backup, recovery and diagnostics

Set up destinations and the encryption choice in the GUI. To read a backup or a damaged database without WordLegger, follow the recovery guide in [English](docs/recovery/recovery.en.md) or [Italian](docs/recovery/recovery.it.md). The GUI embeds the copies in `apps/gui/recovery`: change both together (a test compares them).

The development-only `wordlegger-diagnostics` executable seeds, checks, backs up and restores synthetic datasets; `cargo run --locked -p wordlegger-diagnostics -- --help` lists its commands.

`cargo test --workspace --locked` needs `age` (or `rage`), `sqlite3` and `unzip`. Only on a machine without `age`, outside CI, `WL_ALLOW_MISSING_AGE=1` lets the run finish; encrypted recovery is then not verified.

See [Phase 0 validation](docs/PHASE-0-VALIDATION.md) for command results, blockers, and the GUI test procedure. [Architecture](docs/ARCHITECTURE.md) documents the process and crate boundaries.

For a Flatpak development build, install the Freedesktop 25.08 platform, SDK and `org.freedesktop.Sdk.Extension.rust-stable` in the container. Run `cargo vendor --locked vendor`, followed by `./scripts/package.sh flatpak`. The Windows installer candidate is built by Inno Setup from the native Windows release outputs in GitHub Actions. Check the validation report before treating either package as ready to distribute.
