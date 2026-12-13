# M2 pre-implementation assessment (code-reviewer)

Date: 2026-12-12. Branch: bootstrap/walking-skeleton at 7162af9, plus uncommitted work. Paths are relative to /home/wordlegger-dev/wordlegger.

## Summary

The skeleton has sound patterns to extend: typed backend contract, fail-closed stores, revision-checked transactions and real process tests. It holds almost nothing of M2: `wl-backup` and `wl-migration` are stubs, the schema is one demo table, and there is no money type, clock, migration runner, maintenance lock or catalog.
Run for this review: `python3 -B tests/check_architecture.py` (pass, 15 packages). Not run: fmt, clippy, cargo test, Windows/Wine, Flatpak, container, CI.
Verdict: REQUEST CHANGES to the M2 spec inputs. C1-C5 must be designed in, not found during build.

## Critical

**C1. A missing database is silently replaced by an empty one.** `crates/persistence/src/lib.rs:85-119`
`Connection::open` creates the file; `user_version=0` then receives the schema. A deleted, renamed or zero-length `business.sqlite`, or a foreign SQLite file with version 0, becomes a "new dataset" at GUI start. This contradicts the OD-11 decision (new dataset only on explicit confirmation).
Fix: split into `inspect(path) -> DbState { Absent, Current, Older, Newer, Damaged, Inaccessible, Foreign }` (read-only, never creates) and `create_new(path, confirmation)`. Set `PRAGMA application_id`. Keep a profile marker so "first run" differs from "database disappeared".

**C2. Any business-store failure prevents the whole GUI from starting.** `crates/backend-local/src/lib.rs:84-92`, `apps/gui/src/main.rs:643-650`
`GuiBackend::open` returns one opaque `Storage` error, so there is no backend on which to offer restore, upgrade or diagnostics (canon V139).
Fix: make open return a startup state with a restricted recovery handle (inspect, restore, copy aside, create new). Writes are refused in every non-Current state.

**C3. The schema gate is exact-equality with no upgrade path.** `crates/persistence/src/lib.rs:11,68,94-97`
Existing v1 demo databases would become `Storage` errors as soon as the version moves. Every error cause is also discarded (`map_err(|_| ..)`), so "newer", "locked" and "damaged" are indistinguishable.
Fix: migration runner with ordered, embedded, checksummed steps; step 1 adopts the existing v1 `demo` table (no v1 checksum exists, so define the adoption rule). Add `BackendError` variants (NewerSchema, UpgradeRequired, Damaged, Busy) and update GUI, CLI exit codes and MCP mapping. Canon OD-1/OD-2: newer is blocked entirely; upgrade needs one confirmation after a verified backup.

**C4. No point where a maintenance lock or profile switch can be enforced for all interfaces.** `crates/backend-local/src/lib.rs:42-62`
`invoke` is the only chokepoint; GUI calls run unguarded and `root` is fixed at construction, so a long-running MCP process would keep writing across a restore activation.
Fix: take a shared profile lock in `invoke` for every caller and an exclusive one for migrate/restore/publish/activate. `std::fs::File::lock`/`try_lock_shared` exist in the pinned 1.100 toolchain (no new crate). Put the lock file outside anything that activation renames, resolve the database path after the lock is held, and fix the order: maintenance lock, then policy guard. A Windows rename also fails while any connection is open.

**C5. Canon and owner decisions conflict in places the spec must settle.** `docs/canon/ui-design-bible.md:3971-4040, 5922-6080, 6511-6560, 6920-6965`
- OD-7 says restore accepts passphrase archives (BAK-T03 also lists passphrase mode); the owner decided recipient keys only.
- OD-11 is recorded as open; the owner's answer (copy aside, manual `.recover`, confirmed new dataset) has no V139 state or action. CANON GAP.
- OD-11 restore rule needs "no business write since the pre-upgrade backup": the schema needs a monotonic write sequence, stored in the database and in the manifest.
- "Plain working screens" must still use V37, V70, V124, V125, V126, V139 fields, states and exact IT/EN strings.
- "CLI/MCP may not run maintenance actions" (canon section 7) versus FR-TEST-02 `restore`. Proposed: diagnostics restore targets only a new, non-active synthetic directory.

## Important

**I1. Flatpak staging drops everything outside `src/`.** `scripts/package.sh:44-47` stages only `apps|crates/*/Cargo.toml`, `*/src/*`, one template and the desktop file, from tracked files. A `migrations/`, `locales/*.po`, `build.rs` or `crates/*/tests` include breaks the offline build, and no CI job builds Flatpak to catch it.
Fix: embed SQL and catalogs from `src/`, or add the globs; run `cargo vendor --locked vendor && scripts/package.sh flatpak` once per tranche that changes dependencies or assets.

**I2. Flatpak has no filesystem permission for destinations.** `packaging/flatpak/io.github.paolosantucci.WordLegger.json:9-14`
External and cloud folders are unreachable. No file-dialog crate exists either (canon requires browse and native save).
Fix: decide portal (`rfd` with xdg-portal) versus narrow `--filesystem` grants. Portal document paths affect recursion checks and atomic rename; test them. BAK-04 names "explicit permissions/portals".

**I3. Atomic no-overwrite publication is not what `std::fs::rename` does** (it overwrites on Linux and Windows). Use `tempfile` `persist_noclobber` (tempfile is today only a test dependency), and define behavior on FAT/exFAT/network folders where hard links or no-replace rename are unsupported. Fsync file and, on Unix, the directory.

**I4. Recipient-only verification cannot decrypt.** By BAK-09 the app verifies the plaintext staging ZIP before encryption, then hashes the ciphertext and every destination copy. Status must never call this a restore test (V125). Pre-migration backup when onboarding was deferred (no recipient) needs a rule: encrypted-only would block upgrades; a local plaintext recovery copy must be an explicit decision, given "never plaintext fallback".

**I5. Restore input is hostile input.** Require: entry-name allowlist from the manifest (no traversal, absolute paths, symlinks or duplicates), size and ratio limits, hash before use, `PRAGMA integrity_check` and `foreign_key_check` (neither exists in the code), no import of `access.sqlite`, and staged and prior profiles on the same volume. CSV exports must stay lossless; document spreadsheet formula risk rather than altering values.

**I6. Snapshot journal mode.** `open()` refuses non-WAL databases (`lib.rs:24-30`). Test that a restored Backup API snapshot opens; convert during staging if it does not. `rusqlite` lacks the `backup` feature (`Cargo.toml:17` of the workspace).

**I7. The policy guard must not span long work.** `crates/authorization/src/lib.rs` `guarded` holds a SHARED lock for the whole action with a 3 s writer timeout; a CLI backup of 100k jobs under it makes GUI revocation fail. Snapshot under the guard, then compress, encrypt and publish outside it. CLI backup is allowed at Read (canon section 7); MCP must not reach it.

**I8. EV-C1.** `crates/application/src/lib.rs:1-17` calls `wl_persistence` directly. Define a unit-of-work port in `wl-application` (services own the transaction, FR-ARCH-04), implement it in `wl-persistence`, compose in `wl-backend-local`. The edge reverses in `EXPECTED_INTERNAL`. Do not create one port method per SQL statement, or a port that returns a `rusqlite` type.

**I9. EV-C2.** `tests/check_architecture.py:39-52` compares internal edges and a SQLite denylist on direct dependencies only. Add an exact third-party allowlist for `wl-domain`, `wl-backend-api`, `wl-application` (fails closed on a new UI/transport/platform crate), with unit tests that inject a violating metadata document (the matrix asks CI to reject injected dependencies). Add `wl-backup` to the allowlist; prefer a snapshot port over giving it `rusqlite`.

**I10. No money, ID or clock primitives.** `crates/domain/src/lib.rs` has `checked_increment` only. Needed: currency-scale table, checked minor-unit amounts, decimal rates serialized as strings, half-up symmetric rounding (FIN-07), stable opaque IDs, `Clock`. `rust_decimal` 1.43.0 is already in Cargo.lock through typst; declare it directly, never its float constructors. The only wall-clock in production SQL is `CURRENT_TIMESTAMP` (`crates/authorization/src/lib.rs:132`): decide whether FR-DOM-02 covers the policy audit; changing it must not alter the v1 policy schema. `tests/fixtures/financial/fx.json` has no test yet.

**I11. New data directories use default permissions.** `backend-local/src/lib.rs:85` `create_dir_all`. SEC-00 requires per-user permissions: 0700/0600 on Unix for profile, staging, retained and recovery copies.

**I12. Single serialized GUI worker and a 796-line `main.rs`.** A backup would freeze every action, with only `Busy::Demo|Policy`. Put backup/restore screens in new modules, long work on its own thread with stage events and cancel before the commit boundary. Keep backup administration in a GUI-only trait like `PolicyAdmin`, not on the external `Backend` trait.

**I13. Localization.** Strings are inline `tr(it,en)` pairs and `Failure::message`. Add catalogs with a test that IT and EN key sets and placeholders match. Prefer a pure-Rust PO/MO reader: `gettext-rs` brings a C library into the MSVC build, and `msgfmt` at build time would be missing on Windows CI. Migrate all existing strings or state what stays.

**I14. Fixture determinism (MC-03).** Use an explicitly versioned PRNG (not `StdRng`), fixed clock, deterministic IDs, ordered iteration, LF endings. Compare a logical manifest, never SQLite or ZIP bytes. Generate "large" outside `cargo test` (ci.yml has a 40 min limit). MC-03 and MC-01 need a CI step on both OSes; independent recovery needs `age`/`rage` on each runner (pinned download on Windows).

**I15. Git hygiene for the pre-M2 commit.** `.claude/`, `.opencode/`, `.agents-toolkit/`, `.agents-experiences/`, `.agents-telemetry/` are untracked and NOT ignored: stage explicit paths, never `git add -A`. `.gitignore` ignores `*.sqlite`, `*.age`, `*.bak`: binary golden fixtures would be silently left out; commit v1 as SQL text.

## Suggestions

- S1. `scripts/msvc-smoke`, render worker and MCP are unaffected; keep them out of scope.
- S2. Add `tests/check_traceability.py` to CI after committing it (FR-TEST-03 is FAIL until then). The matrix cites test names (`rust:...`); renaming tests breaks it.
- S3. Add FR-DATA-08 audit table and BAK status storage in the first migrations, not later.
- S4. Record OQ-07/08/10 ratification; the LP spec (lines 417-420) still says ASSUMED.

## What is done well

- Fail-closed store validation that never repairs or converts (`authorization/src/lib.rs` `validate`, `initialize`).
- Immediate-transaction re-check against first-run races and optimistic revisions (`persistence/src/lib.rs:85-160`).
- Real subprocess tests with bounded waits and Wine-safe executable lookup (`backend-local/src/process_tests.rs`, `tests/support/executable.rs`).
- The uncommitted display-probe fix (3 scripts) is small and commented; no issue found by reading it.

## Spec Inputs

### Affected components and files

| Area | Files | Change |
|---|---|---|
| Domain | `crates/domain/src/` | Money, currency table, FX, tax, rounding, Clock, IDs, raw-unknown/needs-review |
| Application | `crates/application/` | Ports, unit of work, backup/restore/migration use cases |
| Persistence | `crates/persistence/` | Inspect/create, migration chain, minimal core tables, demo carried over, audit, write sequence, snapshot, integrity checks |
| Migration | `crates/migration/` | Reserved for source adapters (stub text); decide whether the schema runner lives in persistence (recommended) |
| Backup | `crates/backup/` | ZIP, manifest, JSON/CSV, data dictionary, age, publication, retention, status |
| Backend | `crates/backend-api/`, `crates/backend-local/`, `crates/platform/` | Errors, startup state, lock, GUI-only admin trait, profile and permissions, path overlap |
| Adapters | `apps/gui/src/`, `apps/cli/src/`, `apps/mcp/src/` | Screens and catalogs; diagnostics seed/check/benchmark/backup/restore/info with stable JSON; error mapping |
| Build | `Cargo.toml`, `Cargo.lock`, `tests/check_architecture.py`, `.github/workflows/ci.yml`, `scripts/package.sh`, `scripts/setup-dev.sh:93-102`, `container/Containerfile`, `container/smoke-test.sh:30`, `CONTAINER.md`, `README.md`, flatpak manifest | Dependencies, `age`, recovery tests |
| Docs | recovery guide (IT and EN, Windows and Linux), `docs/ARCHITECTURE.md`, `docs/traceability/`, canon gap | |

### Patterns to follow

- Typed errors with stable codes; adapters map them; no SQL or formulas in adapters.
- Fail closed; never repair, convert or recreate silently; re-check state inside the write transaction.
- Expected-revision writes; `STRICT` tables; `foreign_keys=ON` on every connection (DATA-01; read-only opens skip it today, `persistence/src/lib.rs:71`); WAL, `synchronous=FULL`, bounded busy timeout.
- Test-only fault and child-process hooks compiled into test executables only.
- Exact dependency pins for format-sensitive crates, `default-features = false`.

### Anti-patterns

- `Connection::open` (create) on an existing-profile path; copying a live database file; lock held across user confirmation or destination I/O.
- Floats for money; system time or unordered iteration in domain or fixtures.
- Reporting filesystem publication as cloud upload, or ciphertext checks as restore verification.
- Private key in the profile, a destination, logs, arguments or archives; plaintext fallback.
- Workflow rules in the minimal tables; arbitrary-path or SQL surfaces in the diagnostics CLI; diagnostics `seed` against a non-synthetic profile.

### Integration constraints

- CI: `ci.yml` runs on pull_request and workflow_dispatch only, on ubuntu-24.04 and windows-2022 with `--locked`; the draft PR is what triggers it.
- Container: the image seeds crates from stubbed manifests of `apps/*` and `crates/*` only (`Containerfile` seed step, `.dockerignore`). New members elsewhere, or manifest targets with custom paths, break it. `Cargo.toml`/`Cargo.lock` changes trigger the Container image workflow.
- `age`: add the apt package `age` (Ubuntu universe; availability not verified here) with `age`/`age-keygen` smoke checks and the `setup-dev.sh` package list; update CONTAINER.md in the same commit; never edit `container/common/` (submodule is not initialized in this checkout). `gettext` is already in the image and setup list. `sqlite3` is in the image; confirm `unzip` for the recovery test.
- Dependencies: `age` and `zip` are in neither Cargo.lock nor the local registry (fetch needs network). Disable `zip` default features (deflate only). Check licences and advisories for the `age` tree; two quick-xml advisories already remain.
- Offline: `vendor/` is ignored and regenerated by `cargo vendor --locked`; Flatpak uses SDK Rust, not the pinned toolchain, so check its version against new crates' MSRV.
- Workspace membership and internal edges must match `EXPECTED_INTERNAL` exactly.
- AGENTS.md: synthetic fixtures only; IT/EN parity; report only commands actually run.

### Blocking tech debt (tranche)

- (a) C1, C3, I8, I10, and the lock design of C4; EV-C2 (I9) before new dependencies land.
- (b) Diagnostics surface does not exist (CLI has only `demo`); determinism rules (I14).
- (c) C2, C4, C5, I1-I7, I11, I12.

### Test coverage baseline

Counted by test attribute, not executed in this review: 58 Rust tests (backend-local 8 plus 4 process, authorization 8, mcp 8, render boundary 7 and worker 5, cli 5, documents 5, gui 4, persistence 2, domain 1, platform 1); 0 in application, backup, migration, design-system, backend-api. Plus the Python traceability tests (not wired into CI).
Persistence has only concurrent-init and non-WAL refusal. Gaps: newer/older/corrupt/absent/foreign database; upgrade from v1; failed-migration rollback; kill after acknowledged commit and with open transaction; disk full (`max_page_count` for SQLite, injected writer for publication); permission denied; interrupted and resumed staging; lock contention across processes on Linux and Wine; tampered, truncated, traversal and wrong-identity archives; restore reconciliation and policy non-import; retention with injected clock (last-copy, failed-newer); 48 h staleness; destination inside profile via symlink or case difference; money rounding properties (`proptest` is named in ARCH-03, absent today); catalog parity; independent `age` + `unzip` + `sqlite3` recovery on both OSes.
