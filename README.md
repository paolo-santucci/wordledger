# WordLedger

A local-first business management application for freelance translators, written in Rust. It runs as a desktop app, a command line tool and an MCP server, and keeps your data on your own computer.

> **WordLedger is in early development and not ready for real business data.** There is no release to download, important features are missing, and the data format can still change. Use synthetic data only.

## What works today

| Area | Available now |
|---|---|
| Clients | Clients and prospects, contacts, marketing history, converting a prospect into a client |
| Prices | Service catalogue, units and conversion ratios, general and client prices, exact decimal arithmetic |
| Work | Projects and jobs, with project, independent and mixed workflows, and special statuses |
| Quotations | Multi-item quotes: accept, reject, clone and convert into jobs |
| Finance | Invoices, credit notes, payments, refunds, exchange rates, numbering and financial reports, with exact decimal arithmetic |
| Files | One Business root with client, project and job folders; managed and linked files; rescan and relink; relocation with a dry run and recovery |
| Documents | Nine document types from versioned Italian and English templates; preview; issued invoices and credit notes stored as an immutable PDF with their snapshot; regeneration as a separate rendition; source bundle export; template library and editor |
| Safety | Explicit dataset creation and upgrade, verified backups (optionally encrypted with [age](https://age-encryption.org)) and reviewed restore |
| Interfaces | Desktop app in Italian (default) and English; command line; MCP server with demonstration tools only |
| Platforms | Linux and Windows x86-64, both built and tested in CI |

## Not yet available

- Expenses and currency settlements
- Evidence that issued PDFs conform to PDF/A-2u: the validator integration runs a veraPDF that you install and configure yourself (nothing is bundled), and it has not been run against WordLedger's own output yet. Without it only an explicitly chosen ordinary PDF can be issued
- Evidence for the file and document features on Windows, in a Flatpak and on a real display
- Import from Translation Office 3000
- MCP tools for business records
- Signed, released installers or a Flatpak download

The [milestone plan](docs/plans/lp-20261207-wordledger-mvp-plan.md) sets out the order of the remaining work, and the [product specification](docs/wordledger-product-spec-v0.18.md) describes the intended first release.

WordLedger is not an accounting or tax compliance product. Italian electronic invoicing (FatturaPA, SDI) and statutory accounting are outside its scope. It is an independent project, not affiliated with or endorsed by the makers of Translation Office 3000.

## Known issues

- Chinese, Japanese and Korean (CJK) text is missing from generated PDF documents and from the document preview. The fonts given to the document compiler have no CJK glyphs.

## Build and run

You need an x86-64 Linux machine. The development container has everything installed.

```bash
git clone --recurse-submodules https://github.com/paolo-santucci/wordledger.git
cd wordledger
podman run -it --rm --init --userns=keep-id:uid=1000,gid=1000 \
    -v "$PWD":/workspace:Z -v wordledger-home:/home/dev \
    ghcr.io/paolo-santucci/wordledger:latest
```

Inside the container:

```bash
wordledger-bootstrap          # one-time setup
./scripts/build.sh linux
./scripts/test.sh linux
```

The [container guide](CONTAINER.md) covers Docker, [airtight-box](https://github.com/paolo-santucci/airtight-box), running the desktop app from a container, and Windows cross-builds.

Without the container, on Ubuntu, run `./scripts/setup-dev.sh --linux-only` and then `./scripts/doctor.sh linux`. `rust-toolchain.toml` pins the Rust version and `Cargo.lock` pins the dependencies. The tests also need `age` (or `rage`), `sqlite3`, `unzip`, poppler (`pdftotext`, `pdffonts`) and the Typst CLI 0.14.2 (a test tool only: it recompiles an exported document bundle and is never shipped). A test whose tool is missing fails; setting `WL_ALLOW_MISSING_AGE=1`, `WL_ALLOW_MISSING_TYPST=1` or `WL_ALLOW_MISSING_POPPLER=1` lets a local run go on, reports the check as not verified and is refused in CI.

Windows cross-builds need the Microsoft SDK and CRT. Read the [Microsoft terms](https://go.microsoft.com/fwlink/?LinkId=2086102) first; only if you accept them, run `wordledger-bootstrap --accept-sdk-license`.

### Try it

Use a development profile, so that test data stays separate:

```bash
export WORDLEDGER_DEV_PROFILE=demo
./scripts/run.sh linux gui
```

Confirm the creation of the dataset in the app. No interface creates one by itself.

## Command line

Command line access is off until you enable it in the desktop app, as read-only or read-write. Use the same profile in the second terminal.

```bash
export WORDLEDGER_DEV_PROFILE=demo
./scripts/run.sh linux cli --help
./scripts/run.sh linux cli --format table clients list
```

Commands follow an `entity action` form, such as `quotes list` or `jobs show`. Results are JSON (default), CSV or a table. Errors are a structured line on stderr with a nonzero exit code, listed in [Architecture](docs/ARCHITECTURE.md#backend-and-authorization). Sensitive changes are shown first and then confirmed.

## MCP server

MCP access is off by default and enabled separately from the command line. Enable it in the desktop app, then configure your MCP client to start `./scripts/run.sh linux mcp` with the same profile. It currently offers `read_demo` and `increment_demo`, which act on a demonstration record.

## Your data

- Data created under the former name, WordLegger, moves to the WordLedger folder the first time WordLedger starts: entry by entry, never replacing anything that already exists there, and removing the old folder only when it is empty. A Flatpak installation under the former application id keeps its data in its own sandbox, which the new application cannot read: bring it over with a backup and a restore.
- Data stays in a local SQLite database. WordLedger is designed to work offline, without an account or subscription.
- **The live database is not encrypted.** Encryption applies to backup archives.
- The access settings for the command line and MCP are not a security boundary against other programs running as your user, which can read and change the files directly.
- You can recover a backup without WordLedger, using standard tools: see the recovery guide in [English](docs/recovery/recovery.en.md) or [Italian](docs/recovery/recovery.it.md).
- Keep your age identity file safe. Without it an encrypted backup cannot be opened by anyone.

## Continuous integration

A pull request that changes only prose runs nothing (see the `changes` job). Any other pull request builds, lints and runs the quick tests on Linux and Windows, the heavy Linux tests, the Windows installer smoke run and the performance and accessibility gates. The heavy Windows tests (`scripts/ci/test_shards.py`, about 30 minutes) and the packaged-install gates (about 45 minutes per language) run on `main`, nightly, by hand, and on a pull request that has the `full-ci` label. The nightly run is skipped when the same commit already passed a full run, except on Mondays. Add the label before merging anything that touches the Windows paths, the installer, access control or the finance backend; the label also starts the run when it is added.

## Project layout

| Path | Contents |
|---|---|
| `apps/` | Desktop app, command line, MCP server, rendering worker and development diagnostics |
| `crates/` | Domain rules, application logic, storage, backup and the typed backend contract |
| `locales/` | Italian and English translations |
| `scripts/`, `container/`, `packaging/` | Build, development environment and packaging |
| `tests/` | Architecture and requirement traceability checks, shared fixtures |
| `docs/` | Specifications, plans, [architecture](docs/ARCHITECTURE.md) and recovery guides |

## Contributing

The project is at an early stage and its scope is set by the specification. Please open an [issue](https://github.com/paolo-santucci/wordledger/issues) to discuss a change before writing a pull request. [AGENTS.md](AGENTS.md) holds the development rules, including: use synthetic data only, keep Italian and English interface text equivalent, and record only test results you actually ran.

Do not put personal data, client data, keys or tokens in issues or pull requests. To report a security problem, open an issue asking for a private contact, without describing the problem.

## License

Copyright (C) 2026 Paolo Santucci

WordLedger is free software, licensed under the GNU Affero General Public License, version 3 or (at your option) any later version ([AGPL-3.0-or-later](LICENSE)). It comes with no warranty. Third-party dependencies and bundled fonts keep their own licenses.
