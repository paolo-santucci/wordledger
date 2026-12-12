# M2 pre-implementation assessment: domain, application, backend-api, dependency graph

Date: 2026-12-12. Branch `bootstrap/walking-skeleton` (HEAD 7162af9, dirty tree). Read-only static review.
Run here: `python3 tests/check_architecture.py` (passes, 15 packages). Not run: fmt, clippy, cargo test.

**Summary.** The skeleton is small, fail-closed and consistent, but almost none of the M2 surface exists: `wl-backup` and
`wl-migration` are two-line placeholders and `wl-domain` holds only a demo record. Four existing behaviours would break
M2 safety requirements if carried over unchanged (C1-C4). Verdict for proceeding to spec: APPROVE WITH NOTES.

## 1. Existing architecture and patterns

- Flow: adapter -> `Backend` / `PolicyAdmin` (`crates/backend-api/src/lib.rs`) -> `wl-backend-local` (composition, caller
  identity, authorization guard) -> `DemoService` (`wl-application`) -> free functions in `wl-persistence`.
- `LocalBackend::invoke` (`crates/backend-local/src/lib.rs:42-56`) is the single chokepoint for GUI, CLI and MCP operations.
- Two stores: `business.sqlite` (WAL, synchronous=FULL, STRICT, `user_version=1`) and `access.sqlite` (DELETE journal,
  SHARED-lock operation guard, history, never repaired).
- Errors are a closed code-only enum (`BackendError`, 4 variants), matched exhaustively in CLI, MCP and GUI.
- Writes use `BEGIN IMMEDIATE`, expected-revision CAS and checked arithmetic.

## 2. Critical (the spec must resolve these before code)

**C1. A missing or zero-length business database is silently initialized.** `crates/persistence/src/lib.rs:85-127`,
called at every GUI start from `crates/backend-local/src/lib.rs:84-92`. `Connection::open` creates the file; a truncated
0-byte file reads `user_version=0` and receives a fresh schema. SQLite also discards a leftover WAL beside a 0-page
database. Any foreign SQLite file with `user_version=0` gets tables added. This contradicts OD-11 ("refuse writes, leave
files untouched, new dataset only on explicit confirmation") and FR-DATA-07.
Fix: split into `inspect(path) -> Absent | Current | NeedsUpgrade | Newer | Damaged | Foreign`, `create_new(path)` and
`migrate(path, verified_backup)`. Inspect must not create or modify: check size and `-wal`/`-journal` presence first, probe a
copy when in doubt. Persist a first-run marker so "absent after first run" is damage. Set and check `PRAGMA application_id`.

**C2. Running backup or restore through `invoke` would block revocation.** For external callers the action runs inside
`wl_authorization::guarded`, holding a SHARED lock on `access.sqlite`. `set_policy` waits only 3 s for EXCLUSIVE, so a long
snapshot, encryption or publication to a slow drive makes a policy restriction fail (the existing timeout test shows this),
and `docs/ARCHITECTURE.md` forbids slow external I/O under the guard.
Fix: the spec must define phases: authorize, take the maintenance lock, snapshot to local staging, then publish with no
guard held; restore activation re-checks authorization immediately before the swap. Define the lock order
(maintenance lock before policy guard, everywhere) to avoid deadlock. Define how revocation cancels a running job.

**C3. There is no maintenance lock, and the MCP monitor would mistake "busy" for revocation.** `apps/mcp/src/main.rs:209-214`
exits the process with status 0 on any `check_access` error, every 500 ms, via `check_read_access` -> `invoke`.
If M2 adds the profile lock inside `invoke`, every restore or migration kills MCP sessions.
Fix: keep `check_read_access` free of the business lock, add `BackendError::Busy`, and terminate only on `AccessDenied`/
unreadable policy. Operations take the shared lock; migration, restore, publication and activation take it exclusively.
`std::fs::File::try_lock` / `try_lock_shared` (toolchain 1.100.0) covers OQ-08 without a new dependency.

**C4. Restore rewinds revisions, so stale `expected_revision` values become valid again (ABA).** Revisions are plain
integers (`persistence/src/lib.rs:131-150`); a client that read before a restore can write into the replacement dataset.
Fix: give every dataset an opaque id plus activation epoch, renew the epoch on activation, and require it (or make
revisions opaque tokens containing it) in write requests. Open connections and long-lived processes must re-check it.
EXCL-MULTIBUSINESS also requires protection against cross-dataset operations.

## 3. Important

**I1. EV-C1: `wl-application` calls SQLite functions directly** (`crates/application/src/lib.rs:6-17`, holds a `PathBuf`).
Fix: define ports in `wl-application` (business store / unit of work, snapshot source, archive sink, clock, id source);
`wl-persistence` implements them; `wl-backend-local` composes. Target edges: application -> {backend-api, domain};
persistence -> {application, domain, backend-api}. FR-ARCH-04 needs a closure-scoped unit of work
(`store.write(|uow| ...)`), so no adapter or caller ever holds a connection.
FR-ARCH-04 also says application services own authorization checkpoints, which today live in `backend-local`: state in
the spec whether an authorization port moves there in M2.

**I2. EV-C2: the architecture check covers only workspace edges and a SQLite denylist** (`tests/check_architecture.py:9-50`).
Fix: per-crate allowlist of third-party direct dependencies for domain, application and backend-api (allowlist, not
denylist), a transitive check of their resolved graph (drop `--no-deps`) against UI/transport/platform/DB crates, and a
negative test that injects a forbidden edge and expects failure (the matrix row for FR-ARCH-03 asks for this).

**I3. Errors lose their cause and exit codes are wrong for M2.** Every persistence failure is `map_err(|_| Storage)`;
CLI maps Storage to 8 (`apps/cli/src/main.rs:40-50`). CLI-04 fixes 4 not found, 5 rule violation, 7 busy, 8 integrity,
9 confirmation required, 10 unsupported. NFR-02 requires actionable diagnostics.
Fix: typed, payload-free variants (Busy, Integrity, SchemaTooNew, NeedsUpgrade, DiskFull, PermissionDenied,
BackupUnverified, ConfirmationRequired) mapped once from SQLite/io codes; keep paths out of messages.

**I4. `Capability` is only Read/Write** (`crates/domain/src/lib.rs:52-66`). v0.18 ACCESS-05 and CLI-01 allow external backup in
read-only mode but require read-write for restore and repair. Modelling backup as Write (or restore as Read) is wrong.
Fix: add explicit operation classification (backup/export, maintenance) with a full mode matrix test. Destinations,
schedule, retention and recipient are GUI-only: put them on a separate admin trait like `PolicyAdmin`, not on `Backend`.

**I5. Schema v1 has no migration chain.** `SCHEMA_VERSION` equality (`persistence/src/lib.rs:68`) treats older, newer and
damaged alike. Fix: ordered embedded migrations with a checksum ledger table; baseline = exactly today's v1 (`demo` table
carried forward, adopted without rewriting data); test upgrade from a committed v1 fixture built at runtime from SQL.
The canon (bible 10.1, V139) requires confirmation plus a verified pre-upgrade backup for an older database, and CLI/MCP
must refuse rather than migrate. A v1 profile has no destination or recipient configured: the spec must define where the
pre-migration copy goes, how it is verified, and whether it is encrypted (destinations inside the data dir are refused).

**I6. Publication and activation primitives must be chosen.** `std::fs::rename` overwrites on Linux and Windows, violating
FR-BAK-04. Use no-clobber publication (`tempfile::persist_noclobber`; its fallback path is not strictly atomic, and FAT,
exFAT and synced folders need tests), fsync file and parent directory. Windows cannot rename files another process has
open, so activation needs the exclusive lock plus closed connections, and a journalled, restartable two-step swap.

**I7. Flatpak cannot currently reach a backup destination.** `packaging/flatpak/io.github.paolosantucci.WordLegger.json`
has no `--filesystem` permission and there is no file-chooser dependency. BAK-04 asks for permissions or portals.
Decide now; test whether portal paths support no-clobber publication and persist across restarts.

**I8. GUI structure will not absorb the backup screens.** `apps/gui/src/main.rs` is 796 lines; one serial worker
re-snapshots after each command (line 643), so a backup freezes every action. Strings are inline `tr(it, en)` pairs.
Fix: split into modules (worker, i18n, demo, policy, backup, restore, startup); long jobs on their own thread with
progress and cancel; gettext catalogs for all new strings (and migrate existing ones), with a completeness test.
Prefer a pure-Rust catalog loader over a system `libintl`. Startup must render a database-state screen, not only
`StartupFailed`.

## 4. Suggestion

- Money: minor units as `i64` with a currency table (scale per code), rates/quantities as exact decimals
  (`rust_decimal` 1.43 is already in `Cargo.lock`), newtypes, checked ops only, strings in JSON, no serde float features.
  Unknown currency or enum: an explicit `Unknown(raw)` variant that round-trips and blocks edits (OQ-10); never a
  `#[serde(other)]` unit variant, which drops the raw value.
- Clock: port returning UTC instant and business date separately; no `SystemTime::now` or `CURRENT_TIMESTAMP` for business
  time (`policy_history.changed_at` uses the latter; decide whether that is in scope).
- Read-only connections skip `foreign_keys=ON` (`persistence/src/lib.rs:72-75`); DATA-01 says every connection.
- `temp_db` helpers are duplicated in persistence and authorization tests; use `tempfile::tempdir` in new tests.

## 5. Test coverage gaps

No tests exist for: money, FX, rounding, clock, unknown values, opaque ids, number non-reuse, migrations, newer-schema
refusal through every adapter, maintenance lock (multi-process), Backup API under concurrent writes, kill-after-commit on
business data, disk full, permission denied, corruption, interrupted publication, manifest/hash tampering, hostile
archive paths (traversal, symlink, absolute, duplicate, oversize), age round trip and wrong key, retention boundaries,
24 h/48 h scheduling, per-destination partial failure, secret/policy exclusion from archives, independent recovery,
fixture determinism across OS. `tests/fixtures/financial/fx.json` is consumed by no test. `check_architecture.py` has no test.

## 6. What is done well

- Fail-closed policy store that is never repaired, with tamper and cross-process tests; reuse this style for schema checks.
- Race-safe first-run initialization and revision CAS inside an IMMEDIATE transaction.
- Adapters are genuinely thin, and the crate graph is enforced in CI on both operating systems.

## Spec Inputs

### Affected components and files
| Component | M2 change |
|---|---|
| `crates/domain` | money, currency table, decimal rate/quantity, FX, ids, unknown-value type, operation classification |
| `crates/application` | ports, unit of work, clock, backup/restore/migration use cases; remove persistence edge |
| `crates/backend-api` | new typed requests, error variants, maintenance/backup admin traits, dataset epoch; DTOs stay path-free for external callers |
| `crates/backend-local` | composition of ports, lock lifetime, guard phasing, startup state |
| `crates/persistence` | inspect/create/migrate, core tables, snapshot via SQLite Backup API (add rusqlite `backup` feature) |
| `crates/migration` | reserved for source adapters per ARCHITECTURE.md; decide explicitly whether schema migrations live here or in persistence |
| `crates/backup` | archive, manifest, age, publication, verification, retention, staging |
| `crates/platform` | data dir, staging dir, lock path, destination validation (canonicalize, reject data-dir overlap) |
| `apps/gui`, `apps/cli`, `apps/mcp` | backup screens and V139 flow; new error codes; MCP monitor fix (C3) |
| `tests/check_architecture.py`, `Cargo.toml`, `Cargo.lock` | new edges, third-party rules |
| `container/Containerfile`, `CONTAINER.md`, `.github/workflows/ci.yml` | `age`; CI runners (ubuntu-24.04, windows-2022) also need `age`/`rage` and `sqlite3` for the recovery test, which must fail rather than skip if absent |
| `docs/ARCHITECTURE.md`, traceability matrices | ports, lock, recovery procedure (it/en), statuses |

### Patterns to follow
Closed code-only errors; typed requests with no caller identity or SQL; checked arithmetic; IMMEDIATE transaction with
expected revision; fail closed and never auto-repair; re-check state inside the transaction (first-run race pattern);
multi-process tests like `process_tests.rs`; SQL only in persistence and authorization.

### Anti-patterns to avoid
Open-or-create on startup; `map_err(|_| Storage)` for new paths; overwrite-capable rename; copying the live database file;
long I/O under the policy guard; `rusqlite` in domain, application or backup; business arithmetic in adapters; floats;
trusting archive paths or restored policy; serializing destination settings or the age private identity into archives;
secrets on command lines or in logs; speculative workflow rules in the minimal core tables.

### Integration constraints
1. Restore never touches `access.sqlite`; the manifest must prove no policy or secret is included. Destination settings live
   in a local store that restore does not overwrite (decide the store).
2. The FR-DATA-08 audit of a restore must be written to the activated dataset (or a local log), else the swap erases it.
3. Seed/benchmark commands (FR-TEST-02) write data, while CLI-02 forbids `--profile`/path selectors in production. Decide:
   separate dev-only diagnostics binary, or `wordlegger-cli` subcommands restricted to synthetic profiles. A new binary also
   changes `check_architecture.py`, installer, Flatpak manifest and the CI executable checks.
4. Dependency pins: exact versions for `age`, zip, hashing, catalog crates; Flatpak builds offline from vendored sources.
5. Age identity is generated by the app and saved outside the data dir and destinations; restore takes an identity file,
   never a key argument. Extend `.gitignore` for identity files; tests generate keys at runtime.
6. Commit M1 work by explicit paths: `.claude/`, `.opencode/`, `.agents-*` are untracked and not ignored.
7. Existing test names are cited by `rust:` references in the traceability matrix; renames break
   `tests/check_traceability.py`, which CI does not run.
8. Canon: V70, V124, V126 mockups are stale; V139 has none; no canon message names the lock holder (FR-DATA-03 PARTIAL).

### Blocking tech debt
Tranche (a): C1, I1, I3, I5 (and I2 before new dependencies arrive). Tranche (c): C2, C3, C4, I4, I6, I7, I8.
C3's error variant and lock design should be fixed in tranche (a) because migration already needs the lock.

### Test coverage baseline
58 `#[test]`/`#[tokio::test]` markers (from a grep; one in `process_tests.rs` is a child dispatcher): authorization 8,
backend-local 8+4, persistence 2, domain 1, platform 1, documents 5, gui 4, cli 5, mcp 8, render-worker 5+7; application,
backend-api, backup and migration 0. Traceability records `cargo test --workspace --locked` passing at 7162af9 (not re-run
here). The tranche gate should be: fmt check, clippy `-D warnings`, `cargo test --workspace --locked`,
`check_architecture.py`, `check_traceability.py`, on Linux and Windows CI.
