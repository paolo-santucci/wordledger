# WordLegger

Local-first translation business management application for Windows 11 and Linux.

## Bootstrap status

This branch is a technical walking skeleton, not a usable MVP. It contains four executables, a shared typed backend, isolated synthetic SQLite data, independent external-interface policies, a stdio MCP read tool and an in-memory Typst PDF smoke worker. GUI labels start in Italian with an English switch. The source license is not yet selected.

## Development

Enter the existing x86-64 Ubuntu container with its own home directory. No host package installation or container creation is required.

    ./scripts/setup-dev.sh
    source ~/.local/share/wordlegger-dev/env.sh
    ./scripts/doctor.sh
    ./scripts/build.sh all
    ./scripts/test.sh all
    ./scripts/run.sh windows gui

The setup script requires explicit acceptance of Microsoft SDK/CRT terms, installs the toolchain and configures a dedicated Wine prefix with software Vulkan. It does not modify shell startup files.

On first GUI launch, both external interfaces are disabled. Enable only the desired interface in the GUI to try the synthetic counter. For example:

    ./scripts/run.sh linux cli demo show
    ./scripts/run.sh linux cli demo increment --expected-revision 0

The MCP command is the path to the native wordlegger-mcp binary; use stdio and enable MCP via the matching GUI first. For Windows testing, use the same Wine wrapper and prefix for all executables. The smoke worker reads one JSON request from stdin and writes a regular PDF to stdout.

## Validation and release gates

The first successful dependency resolution must produce and commit Cargo.lock and replace provisional toolchain versions with tested pins. CI initially permits resolution because no lockfile was available at authoring time. Subsequent builds should be locked. No production installer or Flatpak release until dependency, runtime, license and acceptance checks pass. Final desktop acceptance is on physical Windows 11; no Windows VM.

See docs/BOOTSTRAP.md for current limitations and next validation steps.
