# Architecture

The programs in `apps/` share one Rust workspace and one lockfile. The GUI, CLI, MCP and diagnostics adapters implement presentation and transport: they open an embedded backend and submit typed requests. The rendering worker has a separate stdin/stdout protocol.

| Executable | Responsibility |
|---|---|
| `wordlegger` | egui desktop UI: clients and prospects, service catalogue and prices, projects, quotes, jobs, workflow mode and special statuses; dataset creation and upgrade confirmation, damaged-dataset states, backup setup and status, restore review, external access preferences. |
| `wordlegger-cli` | clap `entity action` commands, JSON, CSV or table result on stdout, structured error line on stderr and nonzero exit on failure. |
| `wordlegger-mcp` | stdio MCP server for `read_demo` and `increment_demo` only; it offers no business tool yet. The policy is checked again on every invocation. |
| `wordlegger-render-worker` | Compiles a fixed Typst smoke template and writes PDF bytes on stdout. Errors go to stderr. |
| `wordlegger-diagnostics` | Development only, never packaged: `seed`, `check`, `info`, `benchmark`, `backup` and `restore` over synthetic datasets in development profiles. |

## Crate boundaries

- `wl-domain`: item pricing, exact money, decimals, rounding and FX, time, identifiers, unknown stored values, capabilities and access modes.
- `wl-backend-api`: the adapter-facing traits, data types and the closed error set. No transport or database dependency.
- `wl-application`: use cases and the ports they need. No database or connection type crosses a port.
- `wl-persistence`: business and profile-registry SQL, migrations, inspection, snapshots, export, staged verification and copy-aside. `wl-authorization` owns policy SQL and the external operation guard. No other crate may depend on SQLite.
- `wl-backup`: the archive format (deterministic ZIP, manifest, age), hostile-input extraction and no-clobber publication.
- `wl-platform`: the profile layout, file locks, owner-only permissions, the path policy, the clock and the ids.
- `wl-fixtures`: the deterministic synthetic dataset generator.
- `wl-backend-local`: the composition root. It binds each adapter to a caller identity and chooses the port implementations.
- `wl-documents`: the rendering protocol and process boundary. The worker links no application, authorization, persistence or backend crate.
- `wl-migration` and `wl-design-system` are reserved for later work.

`python3 tests/check_architecture.py` checks internal and third-party production dependencies and some source rules (no system clock outside `wl-platform`, no floating point in the money crates). It does not replace code review of composition and capability checks.

## Ports

Defined in `wl-application`, implemented outside it, wired in `wl-backend-local`.

| Port | Implemented by | Covers |
|---|---|---|
| `BusinessStore`, `BusinessTx` | `wl-persistence` | one closure per transaction; records, codes, summary, audit |
| `DatasetFiles` | `wl-persistence` | inspect, create, migrate, snapshot, export, verify, copy aside |
| `ProfileCatalog` | `wl-persistence` | dataset registry, epoch, settings, destinations, runs, staged restores |
| `ArchiveCodec`, `Publisher` | `wl-backup` | build, verify, encrypt, extract, publish, prune |
| `ProfileLock`, `DatasetLayout`, `PathPolicy` | `wl-platform` | locks, directories, user-chosen paths |
| `AccessGate`, `FixtureArtifacts`, `BackupWorkspace`, `RestoreWorkspace` | `wl-backend-local` | external policy, fixture files, staging |

## Contract

`wl-backend-api` is the only surface the adapters use. Its version is `CONTRACT_VERSION` (1).

- `BusinessBackend` is `Backend` (demo), `CrmBackend`, `PricingBackend`, `WorkBackend` and `QuoteBackend`. Administration traits (`PolicyAdmin`, `BusinessSettingsAdmin`, dataset, backup, restore, preference and fixture administration) are outside it.
- Lists are keyset pages: 100 rows by default, 500 at most, with an opaque cursor of at most 512 bytes.
- A revision is opaque to clients: the dataset activation epoch above the stored record counter, below 2^53.
- Creates and quote conversion can take an idempotency key. A repeated key returns the first result without a second write or audit row; the same key with another payload is refused.
- A confirmed operation runs as dry run (returns a plan, writes nothing) then confirm (the plan token binds it to the records and revisions shown). The owner confirms in the GUI instead.
- `wl_backend_api::mock` implements the demo, clients and jobs and answers `Unsupported` for the rest. The conformance suite compares it with the local backend.

## Operation registry

`crates/backend-api/src/registry.rs` is the closed list of operations (`OperationId`). Each entry has one capability class (read, export, write, draft, financial, destructive, maintenance, admin), an exposure for CLI and for MCP (hidden, read, write, confirm), the writable fields of each, a revision rule, whether it takes an idempotency key and whether it is audited (every non-read). Call sites name an operation and never choose a capability. MCP gets narrower client field lists without the financial fields. Workflow mode and special status changes are hidden from both external interfaces. The registry states what an external caller may do; which tools a server publishes is separate.

The use-case runner in `wl-application` applies it: lock, access gate, transaction and audit around one operation. A write and its audit row, which holds identifiers only, commit together or not at all. A disabled external caller is refused before the profile is touched.

## Data schema

Schema 4 (`0004_business_core.sql`) is the current schema. It is additive over schema 3: no table is rebuilt and no existing value changes.

| Area | Tables |
|---|---|
| Parties | `client` (extended, clients and prospects), `contact`, `party_channel`, `client_category`, `client_history` |
| Catalogue and prices | `service_group`, `service`, `unit`, `unit_ratio`, `price` |
| Work | `project`, `job` (extended), `job_membership_change`, `special_status`, `job_special_status`, `project_special_status` |
| Quotes | `quote`, `quote_item` |
| Settings and replay | `business_setting`, `idempotency_record` |

Money is stored as minor units (`*_minor`), rates and quantities as canonical decimal text. Job and quote item rows copy the agreed rate, unit, conversion and price source, so later catalogue changes do not alter them. A job without `pricing_mode` is a schema-3 row and keeps its legacy price. Unknown stored codes are kept and shown as needing review. An archive made at schema 3 is verified as schema 3 and its staged copy is upgraded before activation.

## Profile layout

The root is the per-user local data directory, or a named development profile inside it. Directories are 0700 and files 0600 on Unix, restricted again on open; Windows relies on the ACL of `%LOCALAPPDATA%`.

```
<profile>/
  access.sqlite        interface policy; never archived or restored
  profile.sqlite       dataset registry and epoch, backup settings, destinations, runs, staged restores, language
  maintenance.lock
  dataset.lock
  datasets/<instance-id>/business.sqlite (+ -wal, -shm), files/<sha256[0..2]>/<sha256>
  protection/<timestamp>-<id>/    snapshot taken before an upgrade
  quarantine/<timestamp>-<id>/    byte copy of damaged files and copy.json
  quarantine/orphan-<instance-id>/ dataset directory that no registry row names
  staging/<id>/        transient plaintext; removed at the end and at the next start
  business.sqlite      only in profiles created before M2; read by the upgrade, then left alone
```

## Locks

Order, everywhere: `maintenance.lock`, then `dataset.lock`, then the `access.sqlite` guard (external callers only), then the business transaction, then the `profile.sqlite` transaction. Never in reverse, never across user input. A lock that stays held for 2 s yields `MAINTENANCE_BUSY`. The operating system releases file locks when a process dies.

| Operation | `maintenance.lock` | `dataset.lock` |
|---|---|---|
| Ordinary read or write, status | none | shared |
| Create, upgrade, adopt, activate a restore | exclusive | exclusive |
| Backup: snapshot, then export and publication | exclusive | shared, then none |
| Stage a restore, change profile settings | exclusive | none |
| Restore review by the owner | none | none (only `staging/<id>/review.lock`) |
| Startup cleanup | one attempt, skipped if busy | none |

## Datasets, backup and restore

No interface creates or upgrades a dataset implicitly: the owner confirms creation and upgrade in the GUI. Every operation inspects the store first and refuses a missing, foreign, newer, older or damaged one with its own code. An upgrade takes a verified pre-operation backup, or a protection snapshot, and applies all steps and their ledger rows in one transaction.

A backup snapshots the database with the SQLite Backup API, exports and verifies from that snapshot, builds the archive, encrypts it to the configured age recipient (or leaves it plain after an acknowledged choice) and publishes to each destination independently without overwriting. A restore decrypts and verifies into staging, waits for the owner, then re-checks the staged copy, protects the active dataset, and activates a new dataset directory in one registry transaction. The previous dataset is retained and the revision epoch advances, so a revision read before the restore conflicts.

## Backend and authorization

The local constructor chooses the GUI, CLI, MCP or diagnostics caller. Typed calls take no caller identity, arbitrary SQL or database path. CLI and MCP each have disabled, read-only and read-write modes, disabled initially. Invalid or unavailable authorization data denies external access. Each external operation holds an authorization read transaction while the business operation runs; the business change commits before the guard drops. A malformed policy store fails closed and is never repaired, recreated or journal-converted.

The policy store uses rollback journaling in DELETE mode, so a restrictive update in an exclusive transaction waits for guarded operations and is acknowledged only after commit. It is initialized when a backend opens; concurrent first-run initializers re-read its version under an exclusive transaction. The business database is a WAL database and is never initialized on open. SQLite lock waits are limited to three seconds; this is not an overall operation deadline. Policy edits and revision-checked writes compare the last observed revision.

MCP rejects startup on disabled or unreadable policy and closes a session after it observes disablement. A downgrade to read-only denies writes at once.

CLI exit codes: 0 success, 1 permission, disk full, cancelled, dataset not initialized or output failure, 2 usage or invalid request, 3 access denied, 4 record not found, 5 invalid value, validation or business rule, 6 revision conflict or stale plan, 7 busy, 8 storage, schema, dataset, backup or archive failure, 9 confirmation required, 10 unsupported.

## Same-user limitation

The database is ordinary, unencrypted SQLite, owner-only and intended for a local, non-synchronized directory. The access policy is application-level authorization: another process running as the same OS user can read and change the files, and the policy does not stop it. Encryption applies to backup archives only. A future protected service would need its own OS identity and file permissions, authenticate its peer and dispatch the same typed calls.

## Known limitations

- `sqlite3 .recover` needs the `sqlite_dbpage` table. The `sqlite3` of Ubuntu 24.04 lacks it; the recovery guides point to the official tools.
- The running application inspects the live store read-only, and read-only `quick_check` did not report `CHECK` constraint violations. A staged restore is checked through a read-write connection, which does.
- Creating a new dataset after damage restarts the revision epoch at 0, so an old revision could be accepted again. Open for the owner.
- The diagnostics `--archive` and `--identity` arguments do not pass the path policy. Open for the owner.
- There is no free space pre-check before backup or restore. A full disk fails the operation and leaves the active data in place.
- Partial files at a destination that is unplugged at the next start are not cleaned up.
- There is no passphrase mode: encrypted archives use an age key pair.
- Network shares are not detected.

## Rendering

The smoke request is versioned JSON with a synthetic label. The worker reads a bounded message and maps only the compiled template and supplied JSON into Typst's virtual file environment. Template and fonts are bundled; Typst resolves no filesystem path and downloads no package. A normal PDF is returned as binary stdout. Process separation is not an OS sandbox.

PDF/A-2u, advanced editing, financial document issuance and durable document archival need dedicated implementation and acceptance tests.
