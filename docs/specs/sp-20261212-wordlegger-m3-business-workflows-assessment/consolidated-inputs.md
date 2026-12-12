# M3 consolidated pre-implementation inputs

Sources: core-, persistence-, access-, interfaces-, gui-review.md in this directory (static reviews, nothing was run). Read the module report for file:line detail.

## Cross-module findings, most severe first

1. **First schema bump breaks data safety (blocking, before migration 0004).** Upgrading a v3 store with a backup destination configured fails (`PreOperationBackupFailed`); export checks against one table dictionary; v3 archives are refused on restore; `RecordCounts` has `deny_unknown_fields`. The existing test fakes only `DatasetService`. FR-DATA-02 still requires a verified pre-migration backup, so do not weaken it: make export/summary/manifest selectable by schema version, verify a staged archive at its own version then migrate the staged copy, and commit real v3 store and archive fixtures first.
2. **Unit prices cannot hold per-word rates** (EUR 0.085): add a decimal `UnitPrice`, round once on the line total.
3. **No operation registry** (FR-ARCH-02): closed `OperationId` enum in `wl-backend-api` with exhaustive `spec()` (8 capability classes, per-interface exposure from product spec §10.10, confirmation, fields, audit action); gate becomes `guarded(op, …)`. CLI and MCP allowlists differ for the same operation.
4. **No business error codes** (NotFound, RuleViolation, PlanStale, IdempotencyMismatch, Unsupported, field validation); CLI exit codes must follow CLI-04; errors on stderr with reason.
5. **No dry-run/confirm/idempotency**; `UserConfirmed` must not be built by CLI/MCP. Add a separate revision- and policy-bound plan token and an idempotency table written in the mutation transaction.
6. **No query/paging contract** although AR-04 assigns it to M2: define bounded `ListQuery`/`Page` in M3 (grid widget and async executor stay M6).
7. **God-interface risk:** per-aggregate ports and backend traits without default bodies; one composition module per domain; mock backend.
8. **External adapters can name `GuiBackend`/`PolicyAdmin`:** add a source rule in `tests/check_architecture.py`. Disabled callers must cause no profile side effects.
9. **M2 placeholder tables** (client, job) do not fit; migrations are forward-only, run in one transaction with foreign_keys=ON (referenced tables cannot be rebuilt). Never edit 0001–0003. New tables must be registered in several hand-kept lists (persistence I3); add completeness tests.
10. **GUI has no business foundation:** no shell, theme, grid, forms, pickers, drafts/dirty guard, locale-aware decimal/date input and formatting; worker protocol needs per-feature commands. UI canon `docs/canon/ui-design-bible.md` is authoritative over mockup images. The i18n scanner treats every lower-case dotted literal as a catalog key.

## Scope readings to record as [ASSUMED] (owner not interviewed: --auto, LP milestone)

- M3 adds no MCP business tools (catalogue is M6); MC-02 is proven by a registry-driven table test with an MCP caller across all nine mode pairs, plus the existing process-level demo tests.
- M3 GUI is functional, keyboard-complete and it/en, limited to what MC-01 and the in-scope FRs need; visual polish, 100k grid performance and FR-UX stay in M6.
- Marketing history and follow-ups are part of FR-CRM-01 and therefore in scope at data and basic-form level.
- No invoicing or posted-financial behaviour (M4). "Posted history" in M3 means the agreed snapshot on jobs and quote items.

## Spec Inputs

<details><summary>core</summary>

## Spec Inputs

**Affected components and files**
- `crates/domain`: `UnitPrice`, entity ids and value types, status code sets, operating mode, operation capability classes.
- `crates/application`: new services and ports, audit actions, backup, dataset and restore compatibility.
- `crates/backend-api`: per-area traits and DTOs, registry, errors, paging, plan tokens.
- `crates/persistence`: migration `0004` onwards and the lists in I6.
- Also: `crates/fixtures`, `crates/authorization` (gate use only), `crates/backend-local`, `apps/{cli,mcp,gui}`, `locales/`.
- `tests/check_architecture.py` (`EXPECTED_INTERNAL`) if dependency edges change.

**Patterns to follow**
- Lock, then gate, then one closure-scoped transaction; audit in that transaction.
- Compare the expected revision before writing; use `checked_*` arithmetic.
- Inject `Clock` and `IdSource`; no SQL or formulas above persistence and domain.
- Canonical decimal strings in DTOs; payload-free error codes; money summed in Rust.
- Multi-statement writes go through `atomically` (`crates/persistence/src/store.rs`).

**Integration constraints (APIs, data models, contracts)**
- Migrations are forward-only and checksummed, and belong in `wl-persistence`, not `crates/migration`.
- Never edit migrations 0001 to 0003.
- `Money` JSON is `{currency, amount}`; revision is `(epoch << 32) | stored`.
- Caller identity is never a request field; the policy store stays in DELETE journal mode.
- Quote and job items snapshot rate, currency, quantity, unit, conversion ratio and price source (MC-03). Never join live prices for posted rows.
- Conversion needs a unique origin constraint; a job's project and contact must share its client.
- To decide: where the operating mode is stored (business database or profile), and that only the GUI changes it.

**Blocking tech debt**
- C1 first, before `0004`.
- Then C2 and C3, then I1 and I2 before the first CLI mutation.

**Test coverage baseline** (`#[test]` attribute counts, not run; proptest macros may add cases)
- Domain: about 51.
- Application: `dataset_service` 14, `demo_service` 13, health 10, schedule 9, retention 8.
- `backend-api`: 6.
- M3 behaviour has no tests. `docs/traceability/requirement-test-matrix.md` marks FR-CRM, FR-PRICE, FR-WF and FR-CLI-02 as PLANNED, and FR-ARCH-01/02, FR-ACCESS and FR-CLI-01 as PARTIAL.
- M3 needs:
  - the registry completeness and nine-mode matrix over all operations;
  - AUTH-T01 to T07;
  - mode-rule and same-client tests;
  - duplicate-conversion and posted-job immutability tests;
  - a GUI-to-CLI scenario for MC-01;
  - a mock `Backend` conformance check.


</details>

<details><summary>persistence</summary>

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


</details>

<details><summary>access</summary>

## Spec Inputs

**Affected components**
- `crates/domain/src/lib.rs` (`Capability`)
- `crates/backend-api` (registry, per-domain traits, DTOs, errors)
- `crates/application` (`AccessGate`, ports, use cases)
- `crates/authorization` (mode decision)
- `crates/backend-local` (composition)
- `crates/persistence` (repositories, migrations)
- `apps/cli`, `apps/mcp`, `apps/gui`
- `tests/check_architecture.py`

**Patterns to follow**
- Lock, then gate, then one transaction holding both the change and its audit row.
- Revisions exposed through `revision::expose` (epoch-aware).
- Caller and audit actor fixed at composition.
- Code-only errors.
- Exhaustive matches with no wildcard arm.

**Integration constraints**
- `wl-application` may depend only on `backend-api` and `domain`.
- SQLite stays in `persistence` and `authorization`.
- The policy store stays in DELETE journal mode and out of backups.
- `DatasetService`, `BackupService` and `RestoreService` have no `AccessGate`. Do not expose them to external callers without adding one.
- New audit actions need an `AuditAction` variant and a category.
- `docs/traceability` cites test names and CI checks it, so do not rename cited tests without updating the matrix.

**Blocking tech debt**
- C1 and I5 first.
- Then I1 and I6 before CLI business commands.
- I7 before any `Confirm` operation.

**Open questions for the owner**
- Does M3 add any MCP business tools, or are the MCP combinations proved at backend level only?
- Which M3 operations are CLI `Confirm` (price lists and units, project or job cancel, client archive)?
- Are the AUTH-01 schema gaps closed in M3 or later?

**Test coverage baseline:** see "Test coverage" above.


</details>

<details><summary>interfaces</summary>

## Spec Inputs

**Affected components and files**
- `apps/cli/src/main.rs` (split into modules) and `apps/cli/tests/cli_process.rs`.
- `apps/mcp/src/main.rs`: minimal changes.
- `crates/backend-api` (registry, request and response types, errors), `crates/application` (ports, services, audit actions), `crates/authorization`, `crates/backend-local`.
- `crates/persistence/migrations/0004+`, `crates/fixtures`, `tests/check_architecture.py`, `docs/ARCHITECTURE.md`, `docs/traceability/`.
- `apps/diagnostics`: new record kinds change `RecordCounts` (`crates/domain/src/summary.rs:96-111`), verbatim key tests (`apps/diagnostics/src/main.rs:374-437`) and fixture manifest hashes.

**Patterns to follow**
- Adapter: parse, make one typed backend call, render. No rules or arithmetic in adapters.
- Service: `ProfileLock`, then gate, then one transaction, with the audit row inside it.
- Closed enums with exhaustive matches; unknown MCP arguments and tools rejected.
- `expected_revision` on every mutation of an existing record.

**Integration constraints**
- MC-01: create via `GuiBackend::open_profile(name)`, verify via the real CLI binary with `WORDLEGGER_DEV_PROFILE=name`. No `--profile` or database-path option (CLI-02).
- Policy changes and workflow-mode changes are not in the CLI catalogue, so they stay GUI-only and unclassified requests are denied.
- Existing `client` and `job` tables are minimal. There are no project, quote, contact, price, unit or note tables. `CodeSeries` has no project or quote series, and `AuditAction` has no business actions. Confirm the data design with the persistence and domain reviews.
- Revisions embed the dataset epoch. The docs record an open issue: a new dataset created after damage restarts the epoch at 0, so plan confirmations should not rely on the revision alone.
- New workspace crates or dependencies require updating the architecture allowlists.

**Blocking tech debt:** C1 (registry and gate), C2 (confirmation and idempotency), C3 (error and exit contract). Do I1 and I2 before adding the first entity command.

**Test coverage baseline** (counted by `#[test]` attributes, not executed)

| Area | Unit | Process |
|---|---|---|
| CLI | 1 | 8 |
| MCP | 2 | 11 |
| Diagnostics | 5 | 11 |

- Covered: demo revision conflict, live policy, busy, bad datasets, stdout and stderr separation. The nine mode pairs are covered for demo operations in `backend-local` only.
- Missing: CSV and table output, exit codes 9 and 10, record not found, dry-run, confirmation, idempotency (FR-CLI-02 is PLANNED in the traceability matrix), registry completeness, operation and field allowlists, AUTH-T05 (PLANNED), a mock-backend conformance suite (AUTH-T07), and dependency rules for administrator types.


</details>

<details><summary>gui</summary>

## Spec Inputs

**Affected components and files**
- `apps/gui/src/`: `app.rs`, `main.rs`, `main_view.rs`, `worker.rs`, `messages.rs`, `i18n/mod.rs`, plus new feature modules.
- `crates/design-system/`.
- `crates/backend-api/src/` and `crates/backend-local/src/lib.rs`.
- `locales/wordlegger.pot` and both `.po` files.
- `tests/check_architecture.py` and `tests/test_check_architecture.py`.

**Patterns to follow**
- Pure state or model, then a view that returns an intent, then `App` sends a `Command`, then an `Event` updates state.
- No backend calls in view code.
- Nested per-feature request and event enums.
- Optimistic `expected_revision` on every write.
- `tr`, `tr_args` and `tr_plural` with `msgctxt` keys.
- `labelled_by` on every field.
- Safe action focused first.
- Mark unspecified UI with `// CANON GAP:`.

**Integration constraints**
- The GUI depends only on `backend-api` and `backend-local`. No SQL, formulas or totals in the GUI.
- `backend-api` stays pure and serde-friendly. Amounts and quantities cross as strings or minor units with currency.
- Revisions embed the restore epoch, so drop cached pages and drafts after restore activation.
- Caller identity is never a request field.
- Unknown stored codes render read-only as needs-review (C29, C40), and saves must not rewrite them.
- MC-01 needs identical DTOs and projections for GUI and CLI, including notes, timeline and price snapshot.

**Blocking tech debt**
- No query or paging contract (C1).
- No field-level or business error codes (C2).
- No dirty guard (C3).
- No localized input parsing (C4).
- Stub schema and price precision (I1).
- Two-value capability model (I2).
- No shell or widgets (I4).

**Test coverage baseline**
- GUI tests cover startup, view model, worker, backup, restore, i18n and messages, plus headless focus tests for startup and backup screens.
- `app.rs`, `main_view.rs` and `backup_worker.rs` have no `#[test]` in their own files. `backup_worker.rs` may be exercised through `worker.rs`.
- No tests exist for grids, pickers, forms, shortcuts, dirty guard, 150-200% scaling or the AccessKit tree. I found no `egui_kittest`.
- M3 should add:
  - Pure draft and grid-state tests.
  - Stale-reply tests.
  - A keyboard-only job-creation path in each of the three modes.
  - Italian and English rendering at 900x640.
  - A GUI-to-CLI parity test for MC-01.


</details>
