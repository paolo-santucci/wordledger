# Architecture

The programs in `apps/` share one Rust workspace and one lockfile. The GUI, CLI, MCP and diagnostics adapters implement presentation and transport: they open an embedded backend and submit typed requests. The rendering worker has a separate stdin/stdout protocol.

| Executable | Responsibility |
|---|---|
| `wordlegger` | egui desktop UI: clients and prospects, service catalogue and prices, projects, quotes, jobs, workflow mode and special statuses; invoices, credit notes, payments, refunds, batches, client accounts and financial reports, exchange rates, numbering and base currency; dataset creation and upgrade confirmation, damaged-dataset states, backup setup and status, restore review, external access preferences. |
| `wordlegger-cli` | clap `entity action` commands, JSON, CSV or table result on stdout, structured error line on stderr and nonzero exit on failure. |
| `wordlegger-mcp` | stdio MCP server for `read_demo` and `increment_demo` only; it offers no business tool yet. The policy is checked again on every invocation. |
| `wordlegger-render-worker` | Compiles a fixed Typst smoke template and writes PDF bytes on stdout. Errors go to stderr. |
| `wordlegger-diagnostics` | Development only, never packaged: `seed`, `check`, `info`, `benchmark`, `backup` and `restore` over synthetic datasets in development profiles. |

## Crate boundaries

- `wl-domain`: item pricing, exact money, decimals, rounding and FX, financial arithmetic (`wl_domain::finance`), time, identifiers, unknown stored values, capabilities and access modes.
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
| `InvoiceTx`, `CreditTx`, `CashTx`, `LedgerTx`, `NumberingTx`, `RateTx`, `FinanceReportTx`, `BatchTx`, `LegacyFinanceTx` | `wl-persistence` | one port per financial aggregate, no default bodies, on the same transaction |
| `LocalCalendar` | `wl-persistence` | the calendar date of an instant in the machine's time zone |
| `CsvRenderer`, `ReportCodec`, `BatchCodec` | `wl-persistence` | report CSV and JSON, stored batch item requests |
| `DatasetFiles` | `wl-persistence` | inspect, create, migrate, snapshot, export, verify, copy aside |
| `ProfileCatalog` | `wl-persistence` | dataset registry, epoch, settings, destinations, runs, staged restores |
| `ArchiveCodec`, `Publisher` | `wl-backup` | build, verify, encrypt, extract, publish, prune |
| `ProfileLock`, `DatasetLayout`, `PathPolicy` | `wl-platform` | locks, directories, user-chosen paths |
| `AccessGate`, `FixtureArtifacts`, `BackupWorkspace`, `RestoreWorkspace` | `wl-backend-local` | external policy, fixture files, staging |

## Contract

`wl-backend-api` is the only surface the adapters use. Its version is `CONTRACT_VERSION` (2).

- `BusinessBackend` is `Backend` (demo), `CrmBackend`, `PricingBackend`, `WorkBackend`, `QuoteBackend` and `FinanceBackend`. Administration traits (`PolicyAdmin`, `BusinessSettingsAdmin`, `FinanceSettingsAdmin`, dataset, backup, restore, preference and fixture administration) are outside it.
- Lists are keyset pages: 100 rows by default, 500 at most, with an opaque cursor of at most 512 bytes.
- A revision is opaque to clients: the dataset activation epoch above the stored record counter, below 2^53.
- Creates and quote conversion can take an idempotency key. A repeated key returns the first result without a second write or audit row; the same key with another payload is refused.
- A confirmed operation runs as dry run (returns a plan, writes nothing) then confirm (the plan token binds it to the records and revisions shown). For the confirmed operations of earlier milestones and the price changes, the owner confirms in the GUI instead; the financial operations always take the token (see [Financial lifecycle](#financial-lifecycle)).
- `wl_backend_api::mock` implements the demo, clients and jobs, returns scripted results for the finance traits and answers `Unsupported` for the rest. The conformance suite compares it with the local backend.

## Operation registry

`crates/backend-api/src/registry.rs` is the closed list of operations (`OperationId`). Each entry has one capability class (read, export, write, draft, financial, destructive, maintenance, admin), an exposure for CLI and for MCP (hidden, read, write, confirm), the writable fields of each, a revision rule, whether it takes an idempotency key and whether it is audited (every non-read). Call sites name an operation and never choose a capability. MCP gets narrower client field lists without the financial fields. Workflow mode and special status changes are hidden from both external interfaces. The registry states what an external caller may do; which tools a server publishes is separate.

The use-case runner in `wl-application` applies it: lock, access gate, transaction and audit around one operation. A write and its audit rows, which hold identifiers only, commit together or not at all. An operation writes one row for its primary record and one with detail `affected` for each further record it changes; taking a legal number writes its own `number.allocate` row. Reasons, amounts and names stay in the business tables. A disabled external caller is refused before the profile is touched.

## Data schema

Schema 5 (migration `0005_finance.sql`) is the current schema. Schema 4 (`0004_business_core.sql`) and schema 5 are additive: no table is rebuilt and no existing value changes. Migration 0005 creates the `fin_*` tables, indexes (one of them on the legacy `invoice_line`) and triggers, and three code series; it alters no table and backfills nothing.

| Area | Tables |
|---|---|
| Parties | `client` (extended, clients and prospects), `contact`, `party_channel`, `client_category`, `client_history` |
| Catalogue and prices | `service_group`, `service`, `unit`, `unit_ratio`, `price` |
| Work | `project`, `job` (extended), `job_membership_change`, `special_status`, `job_special_status`, `project_special_status` |
| Quotes | `quote`, `quote_item` |
| Settings and replay | `business_setting`, `idempotency_record` |
| Rates and numbering | `fin_exchange_rate`, `fin_rate_snapshot`, `fin_numbering_sequence`, `fin_numbering_counter`, `fin_document_number` |
| Invoices and credit notes | `fin_invoice`, `fin_invoice_line`, `fin_job_billing`, `fin_credit_note`, `fin_credit_note_line`, `fin_component` |
| Cash | `fin_payment`, `fin_refund`, `fin_bank_fee`, `fin_cash_reversal` |
| Ledgers | `fin_settlement`, `fin_settlement_leg`, `fin_reversal`, `fin_share_adjustment` |
| Batches | `fin_batch_run`, `fin_batch_item` |
| Legacy evidence, read-only | `invoice`, `invoice_line`, `payment`, `allocation` |

Money is stored as minor units (`*_minor`), rates and quantities as canonical decimal text. Job and quote item rows copy the agreed rate, unit, conversion and price source, so later catalogue changes do not alter them. A job without `pricing_mode` is a schema-3 row and keeps its legacy price. Unknown stored codes are kept and shown as needing review. An archive made at schema 3 or 4 is verified at its own schema and its staged copy is upgraded before activation.

## Financial lifecycle

The layers are the ones above: arithmetic only in `wl_domain::finance`, contract in `wl_backend_api::finance` (`FinanceBackend`, and `FinanceSettingsAdmin` for the GUI alone), use cases in `wl_application::finance`, SQL in `crates/persistence/src/repo/finance`, composition in `crates/backend-local/src/business/finance.rs` and `crates/backend-local/src/business/finance_settings.rs`. M4 adds no workspace crate and no external dependency. The CLI formats backend values, the GUI drives its screens from them, and MCP offers no finance tool.

The decisions AD-01 to AD-17 of the M4 specification, as built:

| Decision | As built |
|---|---|
| AD-01 legacy | M4 writes only `fin_*` records. The schema-3 finance tables are never written by an M4 operation; they are shown with flags and unavailable values where the stored row cannot tell, and the list of invoices includes them. The list of payments does not include legacy payments. |
| AD-02 documents | `fin_invoice` and `fin_credit_note` store `draft`, `issued` or `void`. A draft has an internal code and no legal number, totals or rate; issue freezes client facts, lines, components, totals, base value and rate in one transaction. Settled, partly settled and overdue are derived. Triggers refuse changes to posted rows. |
| AD-03 billing | A row of `fin_job_billing`, keyed by job, is the active billing; it is removed with the line, the discarded draft or the voided invoice. A job on a non-void legacy invoice counts as billed by derivation. Changing the price of a billed job, reopening it, cancelling it or reassigning it is refused with `JOB_BILLED`. |
| AD-04 numbering | Legal numbers are separate from internal codes. The client's sequence is used, else the global one, else a built-in yearly default stored by the first issue that needs it. The number is taken inside the issuing transaction, so a dry run or a rollback consumes nothing. An archived global sequence is not replaced, and a number that collides with an existing number or code is refused. |
| AD-05 calculation | One pure calculation serves drafts, previews and issue, with a credit-note variant built on it. Issued documents store every computed amount and are not recalculated. A read-only variant lets a draft that a changed minimum fee made invalid be opened; save and issue still refuse it. |
| AD-06 ledger | Every settlement is one `fin_settlement` with one or two legs in `fin_settlement_leg`. Each invoice, credit note, payment or refund is a ledger that shares its base total cumulatively in leg order. The difference between two legs is realized FX for payment and refund allocations and a rounding residual for a credit-note reduction. A reversal appends a `fin_reversal` row and the conguaglio, `fin_share_adjustment` rows for the reversed legs and every later leg whose share changes. No posted row is updated. |
| AD-07 credit notes | A credit note's base value is its share of the invoice base; it splits into a balance reduction and a refundable remainder. Only the latest issued credit note of an invoice can be voided, and not once it has been refunded. |
| AD-08 rates | A posted record keeps an insert-only `fin_rate_snapshot` (base units per unit). The catalogue only suggests and values; superseding a catalogue rate changes no snapshot. |
| AD-09 plans | A financial plan carries typed figures bound into its token, and provisional numbers that are not. Owner execution is refused for financial operations and for the invoice batch commit; the five `price.*` operations of M3 are the exception. |
| AD-10 simulations | `invoice.calculate`, `settlement.simulate`, the batch previews and `finance.valuation` are read operations that use the posting code and write nothing. |
| AD-11 batches | A confirmed batch stores the run and its items (at most 500) with the idempotency record, then applies each item in its own transaction. A refused item is marked failed with a reason code and the batch goes on; any other failure stops it and leaves the rest pending for a retry with the same key. Invoice batches only create drafts. A payment item settles one invoice and has no fee, method or reference; invoice batches take no components. |
| AD-12 audit | As under [Operation registry](#operation-registry). |
| AD-13 dates | Business dates are explicit in requests. Today, used for overdue and defaults, comes from `LocalCalendar`. |
| AD-14 boundaries | As at the start of this section. `python3 tests/check_architecture.py` keeps `FinanceSettingsAdmin` and `save_export` out of the CLI and MCP. |
| AD-15 synthetic data | Fixture generator version 3 produces M4 financial rows. Legacy behaviour is exercised by `tests/fixtures/schema/v4-rows.sql`. |
| AD-16 base currency | It is the business setting `default_currency`. It is locked once an invoice or credit note has been issued, or any payment, refund, legacy invoice or legacy payment exists. Only the GUI reads the lock and changes the value. |
| AD-17 reports | Totals are computed in Rust with checked arithmetic, not by SQL sums. An unknown value is unavailable, never zero, and aggregates say whether they are complete. The CLI prints exports to stdout; only the GUI saves a file, replacing the chosen destination through a temporary file. |

The billable-jobs query repeats three eligibility conditions in SQL (delivered, not cancelled, not billed) to keep the first page fast. A change to the billing rules must change both.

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

CLI exit codes: 0 success, 1 permission, disk full, cancelled, dataset not initialized or output failure, 2 usage or invalid request, 3 access denied, 4 record not found, 5 invalid value, validation or business rule, or a source bundle written without every file (`BUNDLE_INCOMPLETE`, after its bytes), 6 revision conflict or stale plan, 7 busy, 8 storage, schema, dataset, backup or archive failure, 9 confirmation required, 10 unsupported.

## Same-user limitation

The database is ordinary, unencrypted SQLite, owner-only and intended for a local, non-synchronized directory. The access policy is application-level authorization: another process running as the same OS user can read and change the files, and the policy does not stop it. Encryption applies to backup archives only. A future protected service would need its own OS identity and file permissions, authenticate its peer and dispatch the same typed calls.

## Known limitations

- A batch keeps the external guard until its last item, and a policy change waits about 3 s for that store: revoking access during a long batch can return busy instead of waiting. This follows from the code and has not been observed.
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

PDF/A-2u, advanced editing, rendering of financial documents and durable document archival need dedicated implementation and acceptance tests.
