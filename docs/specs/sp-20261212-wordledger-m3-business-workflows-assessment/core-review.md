# M3 pre-implementation assessment: domain, application, backend-api

**Summary.** The M2 primitives are sound: exact money, typed ids, injected clock, preservation of unknown values and closed error codes. The application and contract layers still cover only the demo counter and maintenance. Three problems should be settled in the M3 spec before any schema work. This is a static review: no tests, lint or type-check were run, and persistence, authorization, composition and adapters were read only where M3 touches them.

## Findings

### Critical

**C1. The first M3 migration breaks upgrade, backup and restore**
- Files: `crates/application/src/dataset.rs:32,196-216`, `crates/application/src/backup_run.rs:206-226,442-465`, `crates/persistence/src/export.rs:43`, `crates/persistence/src/staged.rs:112-135`, `crates/backup/src/manifest.rs:37`, `crates/domain/src/summary.rs:95-115`
- **Upgrade is blocked:** with `SUPPORTED_SCHEMA = 4` and backup configured, upgrading a v3 store asks `BackupService` for a full archive. Its snapshot step refuses anything that is not `Ready`, so the upgrade returns `PreOperationBackupFailed`.
- **Restore is blocked too:** `protect_store` takes the same route when the active store needs an upgrade.
- **Export would also fail:** it checks the database against the single current table dictionary.
- **Old archives are rejected:** any v3 archive is refused as `UnsupportedFormatVersion`.
- **Old manifests stop parsing:** adding a field to `RecordCounts` (required fields, `deny_unknown_fields`) breaks them.
- **The existing test hides it:** `an_upgrade_from_an_archivable_schema_...` (`crates/backend-local/src/backup_tests.rs:560`) fakes `OutdatedFiles` only for `DatasetService`. The backup service still sees real, `Ready` files.
- Fix:
  - Make the dictionary, summary queries and manifest counts selectable by schema version.
  - Let the pre-operation run accept `UpgradeRequired { found >= 3 }`.
  - Have restore verify a staged archive at its own version, then migrate the staged copy.
  - Add a real v3 store and v3 archive fixture before writing `0004`, and test upgrade with backup configured and v3 restore.
- Needs an owner decision: M2 assumed "a staged database always has schema `SUPPORTED_SCHEMA`" (OQ-35), and that no longer holds.

**C2. Unit prices cannot hold per-word rates**
- Files: `crates/domain/src/money.rs:11-45`, `crates/domain/src/rounding.rs:8-10`, `crates/persistence/migrations/0003_core_audit.sql:22,46`
- `extend` takes the unit price as `Money`, which is limited to the currency's minor unit, and the column is `unit_price_minor`. `0.085 EUR` per word returns `ExcessScale`.
- This blocks FR-PRICE-01 to 03 and would make agreed rates wrong if rounded.
- Fix: add a domain type and round once, on the line total.
```rust
pub struct UnitPrice { currency: Currency, value: ExactDecimal } // non-negative, scale <= 6
pub fn extend_price(price: UnitPrice, quantity: Quantity) -> Result<Money, DomainError>;
```
- Store it as canonical text plus currency. The migration converts `job.unit_price_minor`. Confirm the maximum scale with the owner.
- Add property tests for the product of the two mantissas, including overflow.

**C3. There is no operation registry and only two capabilities**
- Files: `crates/domain/src/lib.rs:73-89`, `crates/application/src/ports.rs:93-97`, `crates/application/src/demo.rs:33-55`, `crates/backend-local/src/lib.rs` (`CallerGate`)
- `Capability` is `Read | Write`, and each use case picks one by hand. The gate receives no operation id, interface allowlist or field allowlist.
- The CLI and MCP allowlists in product spec §10.10 differ (for example, CLI may accept a quote and MCP may not), so FR-ARCH-02 and AUTH-T01 cannot be met.
- Fix:
  - Add one exhaustive `OperationId` enum in `backend-api`, with a `spec()` giving capability, exposure per interface (R/W/C/none), writable fields, confirmation, revision rule and audit action.
  - Change the gate to `guarded(op, fields, action)`, so an unlisted operation or field is denied.
  - Derive the MCP tool list and a completeness test from the same table (CAP-04).
  - Keep the eight capability classes separate from the three user access modes.

### Important

**I1. The error set cannot express M3 outcomes** (`crates/backend-api/src/error.rs:66-118`, `apps/cli/src/main.rs` `exit_code`)
- There is no record-not-found, business-rule violation (mode, same-client, already converted, referenced record), stale plan, reused idempotency key or unsupported variant.
- Exit code 4 currently means `DatasetNotInitialized`; CLI-04 defines it as record not found.
- Fix: add `NotFound`, `RuleViolation(RuleReason)` with `reason_code()`, `PlanStale`, `IdempotencyMismatch` and `Unsupported`. Map them to 4, 5, 6, 5 and 10, and extend both exit-code and error tests.

**I2. CLI confirmation, dry-run and idempotency have no contract** (`crates/backend-api/src/admin.rs:10-23`)
- `UserConfirmed` must never be built by CLI or MCP, yet §10.10 "C" operations (archive, cancel, price list changes) are confirmed from the CLI.
- Fix: add a separate `PlanToken` bound to operation, payload hash, record revisions and policy revision, returned by a read-only `plan_*` call and required by `execute`.
- Add an idempotency table written in the same transaction as the mutation.
- Do not reuse or widen `UserConfirmed`.

**I3. The store port and the `Backend` trait will become god interfaces** (`crates/application/src/ports.rs:37-90`, `crates/backend-api/src/lib.rs:38-41`)
- Adding every entity method to `BusinessTx`, with its `Err(Storage)` defaults, lets a missing implementation compile.
- Fix: use per-aggregate traits (`CrmTx`, `PricingTx`, `QuoteTx`, `WorkTx`) without defaults, and matching `CrmBackend`, `PricingBackend` and so on, one application service each.
- Keep the order from `DemoService`: lock, gate, transaction. Also inject `IdSource`, which it lacks.

**I4. Audit cannot reconstruct history or a timeline** (`crates/application/src/audit.rs:42-80,117-146`)
- `AuditEntry` holds identifiers only and `AuditAction` is closed. It cannot say which project a job was moved from (WF-03).
- Fix: add actions per mutation and a typed history table (`job_membership_history`, status history) written in the same transaction. Put no payloads in `audit_event`.
- `CodeSeries` (`ports.rs:17-35`) also needs project and quote series, in both the enum and a migration.

**I5. Unknown values and statuses do not reach adapters** (`crates/domain/src/unknown.rs:5-80,122`)
- `RawCode`, `Coded` and `StoredMoney` have no serialization.
- `JobStatus` is only open, delivered or cancelled.
- Fix: give DTOs a `{code, needs_review}` form and call `require_known()` on every mutation path.
- Keep completion (a timestamp), structural status, quote status and user-defined special status (name and colour) as separate fields (WF-05).

**I6. The schema is repeated in many hand-kept lists**
- Each new table or column touches `migrations.rs` (chain and `SCHEMA_FINGERPRINT`), `dictionary.rs` (`TABLES`), `records.rs` (`TOTALS`, `CODED`, counts, probes), `bulk_load.rs`, `domain/src/fixtures.rs`, `summary.rs` and `crates/fixtures`.
- A missed `TOTALS` or `CODED` entry silently weakens reconciliation.
- Fix: give each M3 wave one owner for these files, and add a test that every `*_minor` and coded column is listed.

**I7. Revisions, paging and boundaries** (`crates/application/src/revision.rs:8-17`)
- Every entity DTO must expose revisions through `expose(epoch, stored)`. Returning the raw column would let a pre-restore edit succeed.
- There are no paging, filter or sort types (NFR-01). Define them in `backend-api` now, with bounded page sizes, because the authorization shared lock is held for the whole call and delays policy changes.

### Suggestion
- `crates/domain/src/time.rs`: only UTC instants and civil dates exist. Decide whether deadlines are stored as UTC with a presentation zone, and test the day boundary.
- `crates/backend-local/src/lib.rs` is about 650 lines. Put new trait delegations in per-area modules.
- Apply prices as an explicit sum type (`PerUnit`, `Flat`, `Free`) so that free is never confused with missing.

## What was done well
- `money.rs`, `decimal.rs` and `rounding.rs` reject excess precision and overflow instead of rounding silently, with one half-up rule.
- `BackendError` carries only codes, so no path or row value can reach an adapter. `DomainError` converts to it exhaustively.
- Authorization is checked on every call, the lock, gate and transaction order is clear and tested, and revisions change on restore.

**Verdict: REQUEST CHANGES.** C1 to C3 must be resolved in the M3 spec before implementation.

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
