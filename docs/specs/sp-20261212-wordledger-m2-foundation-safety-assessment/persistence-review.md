**Report file not saved.** My agent rules make me read-only and require report artifacts to be returned to the caller, so nothing was written. Please save the text below to `/home/wordlegger-dev/wordlegger/docs/specs/sp-20261212-wordledger-m2-foundation-safety-assessment/persistence-review.md`.

---

# M2 persistence, backup and safety: pre-implementation assessment (2026-12-12)

All paths are relative to `/home/wordlegger-dev/wordlegger/`.

## Summary
The bootstrap is small and disciplined: typed adapters, fail-closed authorization and real process-level tests. M2 is mostly new work. `crates/backup` and `crates/migration` are two-line stubs, and there is no migration runner, maintenance lock, money type, clock or audit trail. Several existing behaviors conflict with M2 requirements and the spec must settle them first.

This was a static review. I did not run build, lint, tests or the architecture script.

## Critical (the spec must resolve these before build)

**C1. A missing or foreign database is silently initialized.** `crates/persistence/src/lib.rs:85-117`, `crates/backend-local/src/lib.rs:84-92`.
- `Connection::open` creates a missing `business.sqlite`.
- Any file with `user_version=0` in delete or WAL mode gets the `demo` table added, even if it holds other tables.
- This breaks the OD-11 decision (new dataset only on explicit confirmation).
- Fix: split the API into `inspect(path) -> Absent | Current | Older(n) | Newer(n) | Foreign | Damaged`, `create_new(path)` and `migrate(path, verified_backup)`. Only `create_new` may create, and only for a fresh profile or after confirmation.

**C2. An unopenable or old database makes the whole GUI unreachable.** `crates/backend-local/src/lib.rs:84-92`, `apps/gui/src/main.rs:643-650`.
- `GuiBackend::open` fails if the business store fails, leaving only Retry. Restore, upgrade, diagnostics and even policy revocation cannot be reached.
- `persistence` returns the same `Storage` error for older, newer and corrupt stores (`lib.rs:68`).
- Fix: `open` should return a dataset state. Recovery and policy operations must work without a healthy business store.

**C3. Profile layout cannot support safe activation.** `crates/backend-local/src/lib.rs:42-60,84-92`.
- `access.sqlite` and `business.sqlite` share one root with fixed names.
- Swapping the profile root on restore would swap interface policy too, which DATA-05 and BAK-T05 forbid. Activation would also have no atomic "retain prior dataset" step.
- Fix: keep policy, settings, lock file and destination status at the profile level. Put data in `datasets/<id>/` with an atomically replaced pointer file. Restore and "new dataset" then never touch the damaged or prior files.

**C4. There is no cross-interface maintenance lock.** All operations in `crates/backend-local/src/lib.rs:42-60`.
- SQLite's busy timeout alone cannot stop a CLI or MCP write during migration, restore or activation.
- Fix: lock file in `wl-platform` using std `File::try_lock` / `try_lock_shared` (toolchain 1.100, no new crate). Ordinary operations take it shared, maintenance takes it exclusive.
- Fix one order and document it: maintenance lock, then authorization guard, then business transaction. Never hold one across user input.
- Do not run a long backup inside `wl_authorization::guarded` (`crates/authorization/src/lib.rs:146`). It blocks policy revocation, and `set_policy` fails after 3 s.

**C5. Backup verification is under-specified for recipient-only encryption.**
- The app keeps only the public key, so it cannot decrypt what it publishes.
- "Locally verified" must mean: verify the plaintext staged ZIP against its manifest, encrypt, hash the ciphertext, then compare that hash after copying (v0.18 BAK-09). The UI must never call this a tested restore.
- **Owner or spec decision needed:** where the mandatory pre-migration backup goes when no identity or destination is configured yet. BAK-T09 forbids plaintext fallback.
- **Spec must also state:** restore takes a user-supplied identity file.

## Important

**I1. EV-C1: application depends on the database crate.** `crates/application/src/lib.rs:1-18`.
- `DemoService` holds a `PathBuf` and calls `wl_persistence` directly.
- Fix: define repository and unit-of-work traits in `wl-application`, implement them in `wl-persistence` (the edge reverses), and wire them in `backend-local`. The transaction lifetime belongs to the application use case (FR-ARCH-04), with no `rusqlite` type in the trait.

**I2. EV-C2: the architecture check ignores third-party direction.** `tests/check_architecture.py:29-52`.
- It uses `--no-deps` and only bans SQLite names outside the owners.
- Fix: a per-crate allowlist of external dependencies for `domain` (serde, decimal) and `application` (and `backend-api`). Also resolve transitively, without `--no-deps`, against banned UI, transport, database and platform crates. Add a negative self-test.

**I3. The error model is too coarse.** `crates/backend-api/src/lib.rs:5-17`, `apps/cli/src/main.rs:44-50`.
- `map_err(|_| ...)` drops every cause.
- `Storage` exits 8, although v0.18 CLI-04 defines 7 as busy and 8 as integrity error. Busy, disk full, permission denied and newer schema are indistinguishable (NFR-02 asks for actionable diagnostics).
- Fix: add variants such as `Busy`, `SchemaTooNew`, `Integrity`, `DiskFull`, `PermissionDenied`, `BackupRequired`, `ConfirmationRequired`, with stable codes and no paths or payloads. The exhaustive matches in CLI, MCP and GUI will force updates.

**I4. `crates/migration` is the wrong home for schema migrations.** Its stated purpose is source adapters and reconciliation (the TO3000 import, M6).
- Fix: put the runner (ordered, embedded SQL, SHA-256 per step, history table) in `wl-persistence`. Start with v1 equal to the current demo schema.
- Existing v1 stores have no checksum history, so the spec must define how they are adopted.

**I5. No snapshot capability.** `Cargo.toml:15` omits rusqlite's `backup` feature, and only `persistence` and `authorization` may use SQLite.
- Fix: enable the feature. Put the snapshot, `integrity_check`, `foreign_key_check` and counts in `persistence` behind a port. `wl-backup` handles ZIP, manifest, age and publication.
- Update `EXPECTED_INTERNAL` deliberately.

**I6. The diagnostics CLI can become a policy bypass.** FR-TEST-02 asks for seed, backup and restore, while BAK-02 forbids bypassing interface policy and `Capability` has only Read and Write (`crates/domain/src/lib.rs`).
- Fix: the spec must classify each command. Either restrict diagnostics to synthetic profiles and keep it out of packages, or route it through the guard with a new Maintenance capability.
- `seed` must refuse any non-empty dataset. A new app also needs an architecture-check entry.

**I7. Time is read by SQLite.** `crates/authorization/src/lib.rs:132` uses `DEFAULT CURRENT_TIMESTAMP`.
- Fix: inject `Clock` (and an ID source, for deterministic fixtures) and bind timestamps in all new tables. Leave the policy table's existing default unless the authorization schema is migrated on purpose.

**I8. The atomic no-overwrite publish needs care.** `std::fs::rename` overwrites on Unix.
- `tempfile::persist_noclobber` is a candidate (today only a dev-dependency). Verify its fallback on exFAT and synced folders, which may lack hard links, and on Windows.
- Canonicalize destinations and refuse those inside the data root or recursively including it (BAK-09).

**I9. Local file protection is unset.** `create_dir_all` (`backend-local/src/lib.rs:85`) uses the default umask.
- Fix: owner-only permissions (0700/0600 on Unix) for the data root, staging and identity file. Always remove plaintext staging, including on the next startup after a crash.
- Never log the identity or pass it as an argument. Archive extraction must reject traversal, absolute paths, links and oversized entries.

**I10. The GUI will not absorb backup screens as it is.** `apps/gui/src/main.rs` is one 796-line file with inline `tr(it, en)` pairs (`:200`), a hardcoded `Failure::message` (`:88`) and an unpersisted language choice.
- Fix: split into modules (shell, worker, policy, backup, restore, i18n). Introduce the gettext-compatible catalog with contexts, plurals and named placeholders, a parity test, and migrate the existing strings.
- Long operations need progress. Cancel is allowed only before the commit boundary.

**I11. Canon and v0.18 differ from the owner decisions.**
- Canon OD-7 has restore accept passphrases (C92, V70), and BAK-T03 mentions passphrase modes. The owner chose recipient keys only, so record the deviation.
- OD-11 is now decided, so update V139 and V70.
- V139 also sets: confirm once before upgrade; block a newer schema entirely; keep the old files.

**I12. Tooling gaps.**
- `age` is missing from `container/Containerfile`. Also update `CONTAINER.md`, `CC_EXTRA_TOOLS` in `container/smoke-test.sh`, and, for interop tests, the Ubuntu and Windows CI jobs.
- New crates change `Cargo.lock` and therefore the image seed.
- Do not edit `container/common/`.

## Suggestions
- S1. `crates/persistence/src/lib.rs:56-77`: the read-only path does not set `foreign_keys=ON`, while DATA-01 says every connection. Set it in one connection factory.
- S2. The temp-database helpers are duplicated in `persistence` and `authorization` tests. Use `tempfile::tempdir()` in new tests.
- S3. When committing pending M1 work, stage explicit paths. `.agents-experiences/`, `.agents-telemetry/`, `.agents-toolkit/`, `.claude/` and `.opencode/` are untracked and not ignored.
- S4. `tests/check_traceability.py` is not run in CI (the matrix keeps FR-TEST-03 as FAIL). Consider adding the step with that commit.

## Test coverage
There are 58 `#[test]` functions by static count, including a child-process dispatcher.

| Area | Count | Covered |
|---|---|---|
| authorization | 8 | Tamper, no repair, fail-closed |
| backend-local | 12 | Policy matrix, revocation, lock release on kill |
| persistence | 2 | Concurrent init, non-WAL refusal |
| domain, platform | 1 each | Permission matrix, profile names |
| application, backup, migration | 0 | None |
| apps (CLI, MCP, GUI, worker) | 34 | Process and protocol boundaries |

Missing for M2:
- corrupt, newer and older business stores, and a foreign `user_version=0` file;
- kill **after** commit (only the uncommitted case exists, via `backend-local`);
- disk full and permission denied;
- lock contention across processes;
- checksum mismatch and interrupted migration;
- snapshot under concurrent writes;
- tampered or truncated archives and wrong identity;
- retention with an injected clock;
- money property tests and unknown-value round-trip;
- manifest determinism.

`tests/fixtures/financial/fx.json` is not used by any test according to its README.

Fault tests must run without root or sudo. Use SQLite `max_page_count` or an injected failing writer for disk full. Permission tests need separate Windows handling.

## Done well
- `authorization` validates the whole store and never repairs it, with a test proving that.
- `process_tests.rs` re-executes the test binary for real multi-process and kill scenarios, with timeouts and cleanup.
- Adapters stay thin, and optimistic revisions are used consistently for both data and policy.

## Verdict
**REQUEST CHANGES** for M2 readiness. C1 to C5 are design gaps to settle in the spec. They are not regressions in the committed bootstrap. The uncommitted display-probe diff looked consistent on reading; `shellcheck` was not run.

## Spec Inputs

**Affected components and files**
- `crates/domain`: money, currency scale, decimals, FX and tax primitives, `Clock`, opaque IDs, `Known | Unknown(raw)` values.
- `crates/application`: repository ports and use cases.
- `crates/backend-api`: operations, DTOs, errors, dataset state.
- `crates/persistence`: migration runner, core tables, audit, snapshot and integrity checks.
- `crates/backup`: archive, age, publication, retention, staged restore.
- `crates/platform`: dataset layout, lock, permissions, atomic publish.
- `crates/backend-local`: composition and lock/authorization ordering.
- `crates/authorization`: only if a Maintenance capability is added.
- `crates/migration`: no M2 schema work.
- `apps/gui` and `locales/`; a new diagnostics app; `apps/cli` and `apps/mcp` error mapping.
- `tests/check_architecture.py`, `.github/workflows/ci.yml`, `container/`, `CONTAINER.md`, `Cargo.toml`.

**Patterns to follow**
- Fail closed; never repair or convert an existing store.
- `BEGIN IMMEDIATE` with a version re-read for first-run and migration races.
- WAL with `synchronous=FULL` for business data, rollback journal for policy.
- Typed requests, `expected_revision`, `checked_*` arithmetic, STRICT tables.
- Decimal strings in JSON, as in `fx.json`.
- One policy decision point, in the backend; GUI work on the worker thread.

**Anti-patterns**
- `SUM` or arithmetic in SQL over TEXT decimals (becomes floating point); any float.
- `CHECK` enums on business columns, which would block preserving unknown legacy values (OQ-10).
- Copying a live database file.
- `SCHEMA_VERSION` equality as the only compatibility test.
- Implicit database creation.
- Errors that discard their cause.
- SQL or filesystem logic in adapters.
- Exporting policy, secrets or identity into archives.

**Integration constraints**
- CLI and MCP exit and error codes follow v0.18 CLI-04; MCP gets no maintenance operations.
- A restore never grants permissions or activates before hash, schema, count and relationship checks.
- A verified pre-operation backup precedes migration or restore over active data.
- For OD-11, a pre-upgrade backup counts only if no business write followed it; otherwise refuse writes, preserve files and require confirmation for a new dataset.
- The `demo` table and its three test suites stay green until M3.
- Linux and Windows both, and both languages.
- `rust_decimal`, `jiff` and `sha2` are in `Cargo.lock` only transitively. Adding them directly needs review and version pinning; ZIP and age crates are new.

**Blocking tech debt, by tranche**
- (a) money, clock, migrations: C1, C2, I1, I2, I3, I4, I7.
- (b) fixtures and diagnostics: I6; minimal schema including `file` with real synthetic document files; audit table (FR-DATA-08).
- (c) backup and restore: C3, C4, C5, I5, I8, I9, I10, I11, I12. Design the C3 layout and C4 lock in tranche (a), because migration needs them.

**Test coverage baseline**
58 tests as tabled above, with no M2 behavior covered. The traceability matrix marks the M2 requirements `PLANNED`, and FR-ARCH-03 `FAIL` (EV-C1, EV-C2). I did not re-run any test. Each tranche should end with `cargo fmt --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked` and `python3 tests/check_architecture.py`.

---
