# WordLegger

Local-first translation business management application for Windows 11 and Linux.

## Walking skeleton

The workspace provides a desktop app, CLI, stdio MCP server, and Typst rendering worker. The desktop app starts in Italian and can switch to English. For development, use only the synthetic demonstration data.
## License

WordLegger is free software, licensed under the GNU Affero General Public License, version 3 or (at your option) any later version ([AGPL-3.0-or-later](LICENSE)). It comes with no warranty. Third-party dependencies and bundled fonts keep their own licenses.

Copyright (C) 2026 Paolo Santucci

## Development setup

The recommended environment is the prebuilt GHCR Dev Container. See the [complete Dev Container guide](docs/DEV-CONTAINER.md) for setup, bootstrap, Linux/Windows builds, GUI and packaging. For a manually provisioned x86-64 Ubuntu container, use the commands below. `rust-toolchain.toml` pins Rust, and `Cargo.lock` pins the dependency graph.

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

Both external interfaces start disabled in a fresh profile. Enable CLI read-only or read-write in the GUI, then use a second terminal with the same profile. For Windows under Wine, substitute `windows` consistently in all commands.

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

See [Phase 0 validation](docs/PHASE-0-VALIDATION.md) for command results, blockers, and the GUI test procedure. [Architecture](docs/ARCHITECTURE.md) documents the process and crate boundaries.

For a Flatpak development build, install the Freedesktop 25.08 platform, SDK and `org.freedesktop.Sdk.Extension.rust-stable` in the container. Run `cargo vendor --locked vendor`, followed by `./scripts/package.sh flatpak`. The Windows installer candidate is built by Inno Setup from the native Windows release outputs in GitHub Actions. Check the validation report before treating either package as ready to distribute.
