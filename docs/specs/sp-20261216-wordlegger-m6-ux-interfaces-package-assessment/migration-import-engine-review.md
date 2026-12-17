# Migration import engine: pre-implementation review

Scope: crates/migration, crates/fixtures, tests/fixtures, persistence staging support. Target: FR-MIG-01/02/03/05 and FIN-FX-T06 (M6, MC-04) on synthetic 5D-shaped fixtures. Branch claude/m6-ux-interfaces-package. Static review only; nothing was built or run.

## Summary

The import engine does not exist yet. `crates/migration/src/lib.rs` is 2 lines of doc comment, `Cargo.toml` has no dependencies, and nothing in the workspace depends on `wl-migration`. The surrounding platform is strong and reusable (staging-then-activate restore, exact decimals, fail-closed ports, a pinned deterministic fixture generator, hand-written FX oracle). The main gaps are structural: no provenance, source-ID or opaque-payload storage in schema 6, no 5D-shaped fixtures (the generator emits modern `fin_*` rows only), no text-encoding dependency, and a hard dependency direction that decides where SQL may live.

## Findings

### Critical (blockers for the design, not defects in present code)

**C1. No storage for source IDs, mappings, payloads or checksums.** Files: `crates/persistence/migrations/0001..0006`. A search for source_id, provenance, opaque, mapping and checksum finds no table. FR-MIG-01/03/05 require preserved source IDs, original-to-new mapping, source checksums, version manifest and opaque source-identified payloads. Only two hooks exist: `fin_document_number.origin` ("'legacy' reserved for the M6 import", 0005_finance.sql:51) and `price_source = legacy`. Fix: a new migration 0007 (additive, STRICT, CHECK on lengths like the existing tables) with, at minimum, `mig_run`, `mig_source_file` (sha256, size, name), `mig_id_map` (source_table, source_id, target_kind, target_id, unique on source key), `mig_payload` (source key, declared type, encoding, bytes or file ref, sha256) and `mig_skipped` (reason code). Expect a schema bump to 7 with all the fan-out listed in D1.

**C2. FIN-FX-T06 has no oracle.** `tests/fixtures/financial/fin_fx_t.json` header says "FIN-FX-T06 (import) belongs to M6"; no T06 entry exists. The README states the generator is not an oracle; the hand-written files are. Fix: add a hand-written T06 entry (independent invoice and payment rates, a conflicting-evidence row, a missing-rate row) using the same `{"unavailable": reason}` convention, before any engine code. Expected values must not be computed by the engine.

**C3. Layering decides where SQL goes (AGENTS.md: adapters free of SQL and formulas).** `wl-domain` has no deps; `wl-application` depends on backend-api and domain; `wl-persistence` on domain, application, backend-api; `wl-backend-local` composes everything including `wl-fixtures`. `wl-migration` is in ARCH-02 as a library crate. Fix: keep `wl-migration` pure (CSV decode, mapping, dry-run inventory, reconciliation arithmetic; depends on domain and, for ports, application) and define a staging-write port in `wl-application` implemented in `wl-persistence`. Do not let migration open SQLite itself. Expose through a typed `MigrationAdmin` trait in backend-api modelled on `RestoreAdmin`; CLI/MCP must reach it only through the capability registry (spec 10.x lists "execute TO3000 migration" as C, simulation as R).

### Important

**I1. No text-encoding dependency.** Cargo.lock has `csv 1.4.0` and `zip` but no `encoding_rs`; `csv` is declared only in persistence. FR-MIG-01 requires explicit encoding (Windows-1252, UTF-16LE with BOM are the realistic TO3000 exports, and DB-04 evidence already needed UTF-16LE). Fix: decide between adding a pinned `encoding_rs` (workspace dependencies are all pinned with `=`; add to docs/traceability/licence-inventory.md and the Flatpak/cargo vendoring) or restricting v1 to UTF-8, UTF-16 and cp1252 with a small hand decoder. Record as an [ASSUMED] in the spec.

**I2. The fixture generator cannot produce 5D-shaped data.** `crates/fixtures/src/lib.rs` returns a `FixtureBatch` of typed domain rows (no I/O, no SQL, no floats), and `DatasetOrigin` has Created/Adopted/Restored/Fixture only. 5D shape means: SQL-Server-style source table/column names, integer or GUID source keys, locale decimals ("1.234,56"), `dd/mm/yyyy` dates, empty-string vs NULL, CP1252 bytes, CAT/AnyCount/custom-field/saved-filter/knowledgebase rows, and a `.PX15` file. Fix: add a separate `fixtures::to3000` module (new file, not edits to billing.rs) that emits CSV bytes plus a hand-written expected mapping/reconciliation JSON. Any change to existing generator output must bump `GENERATOR_VERSION` and `expected-manifests.json` together (three pinned hashes); a new module that is not wired into `generate()` avoids that churn. Do not copy the real 5D DDL or any real value; the spec's evidence files are not in the repo (verified with `git ls-files`) and must stay out.

**I3. Staging has a model to copy but is restore-specific.** `crates/application/src/restore.rs` (stage, verify, review lock, activate in one registry transaction, prior dataset retained) and `crates/persistence/src/staged.rs` (opens staged DBs with `query_only`, `cell_size_check`, `trusted_schema=OFF`; digest requires no WAL/journal) are the right pattern; BAK-12 requires a verified pre-operation backup before activation over existing data. Fix: reuse `HeldLock`, `ProfileLock`, `Activation` and the `StagedRestoreRecord` state machine instead of a second one; extend `DatasetOrigin` with `Imported` (touches every exhaustive match) and make activation require a recorded signoff. Imported data must never carry access policy (spec ACCESS-T08; restore already enforces this, assert it again for import).

**I4. Idempotent retry has two existing patterns, neither fits unchanged.** `idempotency_record` (0004) is request-level; `doc_issue_journal` (0006) is journal-level with a partial unique index on live keys. Import needs run-level idempotency: key = (source checksum set, mapping version), unique id-map rows, a re-run that finds an existing staged result returns it, and a changed payload under the same key is rejected (CLI-03). Fix: derive the key from the manifest, never from time or randomness, and test re-run, interrupted run and clean re-run.

**I5. Sizeable amounts of schema fan-out follow any new table.** Adding tables requires: `MUST_BE_EMPTY` in `bulk_load.rs` (62 literal SQL strings, hand-maintained), `DatasetSummary` and its pinned JSON in `domain/src/value_tests.rs:156`, export (`persistence/src/export.rs` writes every table to JSON and CSV), data dictionary, `tests/fixtures/schema/v5-recovery-queries.sql`, recovery guides (docs/recovery/recovery.en.md and .it.md), and v3/v4/v5 compat tests that upgrade archives. Plan this as a task of its own and keep Italian and English recovery text equivalent (AGENTS.md).

**I6. FX evidence model.** `fin_rate_snapshot.source` is documented "entered | catalogue" and `fin_payment` requires `gross_minor XOR observed_net_minor`; imported historical rows with a missing or conflicting rate need an explicit flag, not zero (domain `Unavailable` exists for valuation). Confirm whether the T06 requirement "flag missing/conflicting evidence" needs a new snapshot source value ('legacy_import') and a conflict marker; both are schema-level. Imported posted amounts must be stored as source values, not recalculated (spec line 173).

**I7. CLI/MCP exposure not yet defined.** The matrix shows migration rows as GUI-first (V36, V67-69, V77, V99). The M6 catalogue must classify migration simulate (Read-only allowed) and execute (Read & write only, CLI only; MCP excluded by "maintenance" rule). Add to the capability registry with the operation, not afterwards (AR-05).

### Suggestion

- S1. `crates/fixtures/src/tests.rs` is 645 lines and `billing.rs` 655: do not extend these; put new generator and tests in new files.
- S2. Clean-code: keep decoders, mapper and reconciler as separate modules under 20-line functions; parsing should return typed errors with source file, row, column, never the raw cell (credential columns: mail/FTP must be excluded before any logging).
- S3. Newtype source keys (`SourceTable`, `SourceId`) to prevent mixing with `RecordId`.
- S4. Reconciliation (FR-MIG-06) is M7, but its report type should be shaped now (per-currency totals, counts, hashes) so M7 only supplies data.

## What was done well

- Fixture discipline: `GENERATOR_VERSION` plus three pinned manifest SHA-256 values, hand-written oracles kept apart from generator arithmetic, and a README that records how each compat archive was produced.
- `staged.rs` treats staged databases as untrusted (query_only, trusted_schema off, cell-size check, WAL/journal digest rule); this is the correct stance for imported data.
- Exact decimal and `Unavailable` types already exist in domain, so "no fabricated zero" can be enforced by types.

**Verdict (pre-implementation readiness): PROCEED WITH PREREQUISITES.** C1-C3 must be settled in the SP-spec before waves start.

## Spec Inputs

### Components and files affected
- New code: `crates/migration/src/**` (decode, mapping, dry-run, stage, reconcile, signoff), `Cargo.toml` (csv, encoding decision, wl-domain, wl-application).
- Ports: `crates/application` (migration staging port, `DatasetOrigin::Imported`, signoff record), `crates/backend-api` (typed `MigrationAdmin`, request/response DTOs, error variants).
- Storage: `crates/persistence/migrations/0007_*.sql`, `migrations.rs` (supported schema, ledger, fingerprint), `staged.rs`, `bulk_load.rs` `MUST_BE_EMPTY`, `export.rs`, `inspection.rs`, `domain/src/summary.rs` and `value_tests.rs`.
- Composition: `crates/backend-local` (new `imports.rs` beside `restores.rs`; tests in `tests/m6_*.rs`), capability registry, CLI/diagnostics adapters.
- Fixtures: new `crates/fixtures/src/to3000/`, new `tests/fixtures/to3000/` (CSV in CP1252 and UTF-16LE, expected JSON), T06 entry in `tests/fixtures/financial/fin_fx_t.json`, `tests/fixtures/README.md`.
- Docs: ARCHITECTURE.md, recovery.en.md/it.md, requirement-test-matrix rows FR-MIG-01/02/03/05 and FIN-FX-T06 (all PLANNED), licence-inventory.md.

### Patterns to follow
- Stage, verify, review lock, signoff, activate in one transaction; prior dataset retained (restore.rs).
- Typed requests, `UserConfirmed`, `ProgressSink`, `CancelToken` on every long operation.
- Exact decimals (rust_decimal pinned), canonical decimal text in storage, integer minor units for posted money; unknown = `Unavailable` with reason.
- Additive STRICT migrations with CHECK constraints; unknown source codes kept verbatim and shown as needing review (canon 0.6 amendment, V99).
- Hand-written oracles; generator in a separate module; deterministic, no I/O, no floats.
- Italian and English strings equivalent for every report and recovery line.

### Anti-patterns to avoid
- SQL or financial formulas in adapters or in `wl-migration`; opening a source file for write; parsing MDF/BAK as SQLite.
- Recalculating imported posted totals; coercing NULL to zero or "today"; silent dedup or truncation.
- Importing access policy, mail/FTP credentials or secrets; logging raw cells.
- Hand-maintained table lists copied a third time; computing expected values with the code under test; widening the existing generator and re-pinning hashes without need.

### Integration constraints
- Dependency direction: domain <- application/backend-api <- persistence <- backend-local; `wl-fixtures` depends on domain only and is consumed by backend-local; `wl-migration` is not yet referenced anywhere.
- `RestoreAdmin`/`StagedRestoreId`, `DatasetOrigin`, `ProfileLock`, `HeldLock`, `PreOperationBackup` (BAK-12), `fin_document_number.origin='legacy'`, `fin_*` schema (invoice, payment, rate snapshot, allocation, `legacy_phantom`), `code_allocation` (internal codes must not collide with preserved source numbers; non-reuse of numbers FIN-T09B).
- Export and archive formats must carry the new tables so independent recovery works without WordLegger (DATA-02, BAK-10).
- Exit codes are fixed (ARCHITECTURE.md): reuse 5 (validation), 6 (stale plan), 8 (staging failure), 9 (confirmation).
- Schema upgrade of older archives (v3, v4, v5 fixtures) must still pass.
- Windows: CP1252/UTF-16 paths and CRLF; Flatpak: any `include_str!` fixture must pass `tests/test_package_sources.py` (M5 carry-over; its INCLUDE regex flags computed `concat!` paths).

### Tech debt that blocks or complicates
- No provenance schema (C1); no T06 oracle (C2); no encoding crate (I1); `DatasetOrigin` closed enum; `MUST_BE_EMPTY` literal list of 62 statements; `test_package_sources.py` `concat!` failure (carry-over); veraPDF out of scope (not related). Large files (`bulk_load.rs` 2042, `records.rs` 773, `profile.rs` 539 lines): add new code beside them, not in them.
- Owner inputs pending: sanitized 5D dataset (OQ-02, M7) and licence decision; 5D evidence files are outside the repository, so mappings must be derived from the spec text and the DB-0x inventories the owner holds [ASSUMED: owner supplies a column-level synthetic mapping sheet].

### Test coverage baseline
- `wl-migration`: 0 tests, 0 lines of code. Matrix rows FR-MIG-01/02/03/05 and FIN-FX-T06: PLANNED, no run recorded; MC-04 unchecked.
- Related existing evidence: generator tests (`crates/fixtures/src/tests.rs`), FIN-FX-T01..05, T07..T20 over the real backend (`m4_fin_fx_t.rs`), restore and kill tests (`restore_tests.rs`, `restore_kill_tests.rs`, `m5_backup.rs`), compat tests v3/v4/v5, export round trip (`persistence/tests/export.rs`). These cover staging, activation and FX arithmetic, not decoding, mapping, reconciliation or payload preservation.
- Needed: decode (encoding, locale dates and decimals, NULL vs empty); dry-run is read-only (source bytes hash unchanged); signoff gate blocks activation; idempotent and interrupted retry; opaque payload byte-exact round trip through backup and restore; credentials excluded and skipped items reported; T06 through backup and restore; property tests on decimal parsing; both-language report text check.
- Not verifiable here: Windows native, Flatpak, packaged-install runs; record PARTIAL until CI runs.
