# M3 pre-implementation review: persistence, fixtures, backup

All paths are under `/home/wordlegger-dev/wordlegger/`. This is a static reading only; no build or test was run.

**Summary.** The M2 foundation is careful and mostly fails closed, and it already holds `client`, `job`, `invoice`, `invoice_line`, `payment`, `allocation` and `file` tables. These are thin placeholders. The first schema bump to 4 will expose two latent defects in upgrade and restore, so fix or decide both before any M3 table is added.

## Critical (blocking, triggered by the first M3 migration)

**C1. Upgrading a configured profile from schema 3 will fail.**
- **Where:** `crates/application/src/dataset.rs:196-215` and `crates/application/src/backup_run.rs:206-220`.
- **Issue:** `back_up` takes a full archive when `found >= FIRST_ARCHIVE_SCHEMA` (3) and encryption and a destination are set. The archive run requires `DatasetState::Ready`. With `SUPPORTED_SCHEMA = 4`, a schema-3 store inspects as `UpgradeRequired`, so the run fails and `upgrade` returns `PreOperationBackupFailed`.
- **Further failures:** even past that check, `export::require_documented` (`export.rs:43`) compares the schema-3 snapshot with the new `TABLES`. `records::summary` would also query tables that do not exist yet.
- **Why the tests miss it:** `an_upgrade_from_an_archivable_schema_takes_a_full_backup_when_configured` (`backend-local/src/backup_tests.rs:527-582`) fakes the state only for `DatasetService`. The backup service still sees a current store.
- **Also affected:** restoring over a not-yet-upgraded store goes through the same `back_up` call.
- **Minimal fix (owner to confirm that a protection snapshot is enough):** archive only what this build can export (accessor name illustrative).
  ```rust
  if found == self.files_supported_schema()
      && let Some(archive) = &self.archive
  ```
- **Full fix:** make inspect, export and summary aware of the schema version.
- **Test:** upgrade a real schema-3 store with a destination configured.

**C2. Every M2 archive becomes unrestorable.**
- **Where:** `crates/persistence/src/staged.rs:125-135`.
- **Issue:** `Ordering::Less` returns `UnsupportedFormatVersion`. This includes the pre-upgrade archive, which is the rollback artefact.
- **Second barrier:** `RecordCounts` (`domain/src/summary.rs:96`) uses `deny_unknown_fields` with no defaults. Adding one counter makes old `manifest.json` files fail to decode as `ManifestInvalid`.
- **Fix:**
  1. Accept versions 3 to the current one.
  2. Verify the staged store against that version's ledger prefix, pinned fingerprint and summary queries.
  3. Migrate the staged copy before activation, then recompute its digest.
  4. Mark new counters `#[serde(default)]`.
- **Test:** commit a synthetic schema-3 archive as a restore fixture before changing the schema.

## Important

**I1. The runner cannot rebuild a referenced table.**
- **Where:** `migrations.rs:144-235`, `connection.rs:33`.
- **Issue:** all steps run in one transaction with `foreign_keys=ON`, and that pragma cannot be changed inside a transaction. `DROP TABLE job` or `client` with child rows will fail. `ADD COLUMN` cannot add table constraints or `NOT NULL` without a default, and a new `REFERENCES` column must default to NULL.
- **Fix:** either keep migration 4 additive and enforce the rules in the application layer, or extend the runner to set `foreign_keys=OFF` before `BEGIN`. The existing `require_intact_references` check then guards the commit. Decide this first.

**I2. The M2 business tables do not fit M3.**
- **Where:** `migrations/0003_core_audit.sql`.
- `client` has no prospect or archived state, contacts, address, tax identifiers or notes (FR-CRM-01/02).
- `job` requires `client_id`, `quantity`, `unit_price_minor` and `amount_minor`. It has no project, contact, service, unit, conversion ratio, pricing mode, dates or notes.
- There are no tables for services, units, price lists, projects, quotes or quote items, and no code series for projects or quotes.
- `unit_price_minor INTEGER` cannot hold a sub-minor per-word rate such as EUR 0.085.
- **Fix:** store the agreed rate as canonical decimal text with its own currency. Store the line amount as minor units, rounded by domain code. Snapshot unit and conversion ratio on the job and quote item (FR-PRICE-03). Keep the old columns, backfilled, because migrations are forward-only.

**I3. Registering a new table is manual, and omissions are mostly silent.** Only the dictionary fails closed. Missing a table elsewhere passes export while dropping it from reconciliation.

| Place | What to update |
|---|---|
| `persistence/migrations/000N_*.sql`, `migrations.rs` | `CHAIN`, `SUPPORTED_SCHEMA`, `SCHEMA_FINGERPRINT` |
| `dictionary.rs:57` | `TABLES`: name order, columns in `cid` order, IT and EN text |
| `records.rs:15,52,110,187` | money `TOTALS`, `CODED`, `counts`, `probe_query` |
| `bulk_load.rs:11` | `MUST_BE_EMPTY`, loaders, insert column lists |
| `domain/src/{summary,fixtures,unknown}.rs` | `RecordCounts`, rows, `ProbeField`, code sets |
| `application` | `reconcile.rs:202` `tables()`, `CodeSeries`, `AuditAction` |
| `fixtures/src` | generator, `manifest.rs` (`SCHEMA_VERSION = 3` at line 18, counts, totals, unknowns, probes), `GENERATOR_VERSION` |
| `tests/fixtures/expected-manifests.json` | new pinned hashes |

- **Fix:** add a test that lists `sqlite_schema` tables and requires each to be counted or explicitly exempt. Require each `*_minor`, `currency` and `status` column to appear in `TOTALS` or `CODED`.
- **Export constraints:** every table needs a primary key, since `export.rs` orders by it. `REAL` and `BLOB` values are rejected as damage.

**I4. Nothing in the database protects posted history.**
- **Where:** `tests/records.rs:488-495` asserts there are zero triggers.
- **Issue:** FR-PRICE-03 and MC-03 therefore depend entirely on application code.
- **Fix:** jobs and quote items copy agreed values and never join to current prices for amounts. Add a test that changes price, unit ratio and rate, then compares the job rows byte for byte.

**I5. `BusinessTx` will become a catch-all interface.**
- **Where:** `application/src/ports.rs:51-90`.
- **Issue:** it already mixes demo, audit, codes, summary, probes and bulk load, with default methods that return `Storage`.
- **Fix:** add per-aggregate traits (CRM, pricing, workflow) implemented on `SqliteBusinessTx` in separate modules. Do not add methods with failing defaults.

**I6. No schema-3 upgrade baseline exists.**
- **Where:** `tests/fixtures/schema/` holds only `m1.sql`.
- **Fix:** commit a schema-3 SQL snapshot with rows, including unknown status and currency values, before editing anything. Assert that the upgrade preserves counts, totals, codes and raw values.

## Suggestions

- `dictionary.rs` is already 597 lines. Split the table definitions by domain while keeping one name-ordered registry.
- Add `archived_at` rather than any delete path (FR-CRM-02). Existing foreign keys already restrict deletion.
- `JobStatus` is only `open`, `delivered`, `cancelled`. Keep user-defined special statuses in their own table so they never redefine it (FR-WF-05).
- For FR-WF-02, a composite key `(project_id, client_id)` on `job` needs the rebuild in I1. Otherwise check it inside the write transaction and test it.

## What was done well

- Ledger checksums, a schema fingerprint and kill, disk-full and dangling-reference tests protect migrations.
- Export refuses any undocumented table or column, and the `atomically` savepoint in `store.rs` keeps multi-statement writes all-or-nothing.
- The backup crate is table-agnostic: `layout.rs` accepts new export names without change.

**Verdict:** REQUEST CHANGES, meaning C1 and C2 must be in the M3 plan before any schema work.

## Spec Inputs

**Affected components**
- `crates/persistence/src/{migrations,dictionary,records,bulk_load,store,staged,inspection,export}.rs` and `migrations/`
- `crates/application/src/{ports,audit,dataset,backup_run,restore,reconcile}.rs`
- `crates/domain/src/{summary,fixtures,unknown}.rs`
- `crates/fixtures/src/{manifest,parties,sizes,lib}.rs`
- `crates/backup/src/manifest.rs` (compatibility tests only)
- `apps/diagnostics/src/main.rs` (literal schema and count outputs)

**Patterns to follow**
- STRICT tables, 32-hex text ids, raw code columns without CHECK lists, canonical decimal text.
- A `revision` column on each mutable aggregate, combined with the dataset epoch.
- Writes through `BusinessStore::write` (immediate transaction), with the audit row in the same transaction.
- Codes through `allocate_code`; add series rows in the migration.
- Totals summed in Rust. A test forbids SQL `SUM` and `TOTAL`.

**Integration constraints**
- Migrations are forward-only and checksummed; never edit 0001 to 0003.
- New audit actions must be categorised `Business`, or restore's unbacked-writes warning misses them. Audit rows carry identifiers only.
- The store never creates a database, and a version-1 legacy source accepts no record operations.
- Fixture output changes require a `GENERATOR_VERSION` bump with new hashes, and existing seeded datasets will then be refused by `check`.
- Diagnostics `check` requires the manifest's `schema_version` to equal the supported schema.

**Blocking tech debt:** C1, C2, I1 (decision), I6.

**Test coverage baseline** (counted `#[test]` attributes, not run)

| Area | Tests |
|---|---|
| persistence: inspection, migration, records, export | 26, 18, 12, 11 |
| persistence: profile, backup catalogue, other | 12, 12, 5 |
| backup: codec, publish, unpack | 21, 12, 1 |
| fixtures | 18 |

- **Pins that will need updating:** `export.rs` `TABLES: [&str; 13]`, `records.rs` strict-table list, `migration_tests.rs` `[Migration; 3]` and version assertions, schema `3` literals in `restore_tests.rs`, `codec.rs`, `inspection.rs`, `diagnostics_tests.rs`.
- **Gaps:** real schema-3 upgrade with a configured backup, older-archive restore, table-registration completeness, posted-value immutability.
