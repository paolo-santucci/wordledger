# Consolidated assessment inputs — M2 foundation and safety

Triage: canonical path (XL, 25 FRs). Detail per module: persistence-review.md, domain-review.md, adapters-review.md, harness-review.md (same folder).

## Cross-module concerns (fix design in tranche (a))
1. Initialize-on-open silently creates or adopts a business store (GUI start and Retry). Split inspect / create / migrate; creating a dataset needs explicit confirmation.
2. No cross-interface maintenance lock. Dataset layout, lock and error variant are needed by migration, so they belong in tranche (a). MCP monitor exits on any check error and invoke holds the policy guard: a held lock must read as busy, never as revocation, and long I/O must not run under the policy guard.
3. EV-C1 / EV-C2: repository ports and third-party dependency rules before new dependencies land.
4. Restore must never touch access.sqlite; the restore audit record must survive the dataset swap.
5. CI (ubuntu-24.04, windows-2022) runs only on pull_request; recovery tests must fail, not skip, when age/rage or sqlite3 are absent.

## Decisions taken for gaps the assessment raised (--auto; record as [ASSUMED])
- A1: Pre-migration/pre-restore backup when no age recipient or destination is configured: a verified local SQLite snapshot (Backup API) plus hash manifest in the profile's own protection folder, same exposure as the unencrypted live database. It is not a portable archive and never satisfies the backup warning (BAK-11).
- A2: Diagnostics (FR-TEST-02) is a separate binary that is not shipped in release packages; `seed` refuses any dataset not marked synthetic. Production CLI gains no path or profile selector.
- A3: No CLI or MCP backup/restore operations in M2 (capability registry is M3); adapters only map new error codes.
- A4: Flatpak: keep staging/build lists correct in M2; portal-based destination selection and Flatpak acceptance stay in M6.
- A5: Schema migrations live in wl-persistence; crates/migration stays reserved for source adapters.
- Owner decision (supersedes canon OD-7 passphrase restore): age recipient keys only; no passphrase mode in M2. Flag as canon deviation and as partial coverage of BAK-T03.

## Spec Inputs

<details><summary>persistence</summary>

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

</details>

<details><summary>domain</summary>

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
   separate dev-only diagnostics binary, or `wordledger-cli` subcommands restricted to synthetic profiles. A new binary also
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

</details>

<details><summary>adapters</summary>

### Affected components and files
| Area | Files | M2 change |
|---|---|---|
| Ports | crates/application/src/lib.rs, crates/backend-local/src/lib.rs | repository ports, lock, restore orchestration |
| Persistence | crates/persistence/src/lib.rs | inspect/create split, migration runner, snapshot, audit |
| Contract | crates/backend-api/src/lib.rs, crates/domain/src/lib.rs | error codes, GUI-only admin trait, Money, Clock, unknown values |
| Backup | crates/backup/src/lib.rs | archive, manifest, age, destinations, retention |
| Platform | crates/platform/src/lib.rs | layout, permissions, lock file, path containment |
| GUI | apps/gui/src/main.rs, apps/gui/Cargo.toml | split, i18n, startup state, backup/restore/onboarding screens, chooser |
| CLI/MCP | apps/cli/src/main.rs, apps/mcp/src/main.rs, their tests | new codes only (plus diagnostics decision I7); no new MCP tool |
| i18n | locales/ | it/en .po and completeness test |
| Build | Cargo.toml, tests/check_architecture.py, scripts/package.sh, packaging/*, .github/workflows/ci.yml, container/Containerfile, container/smoke-test.sh, CONTAINER.md, README.md, .gitignore | deps, edges, staging, age |

Unchanged: apps/render-worker, crates/design-system, crates/documents.

### Patterns to follow
- Adapter -> typed trait -> backend-local composition -> application use case -> port -> persistence.
- GUI-only capability as a separate trait (PolicyAdmin), never a flag on a request.
- Read paths never create; writes use BEGIN IMMEDIATE and expected revision; re-check version inside the transaction.
- Closed error enum with stable unlocalized codes; exhaustive matches; adapters localize.
- Worker thread plus channels plus request_repaint; snapshot re-read after every command.
- Process tests with isolated dev profiles (tests/support/executable.rs); fail-closed tests assert bytes unchanged.

### Anti-patterns to avoid
- Initialize-on-open; converting or reinitializing an existing file; copying a live db file instead of the Backup API
  (copy-aside of a damaged, locked-out dataset is the one exception).
- Services that take paths and call persistence functions directly (current DemoService).
- Collapsing every failure into STORAGE_UNAVAILABLE; adding inline tr(it,en) pairs; growing main.rs.
- Long work inside the policy guard; skipping tests when external tools are missing; claiming remote or "verified"
  status without evidence; committed key material.

### Integration constraints
- CI checks exact internal edges and workspace membership; any new crate/binary needs the script updated.
- SQLite only in authorization and persistence. Toolchain 1.100.0; CI runs fmt, check, clippy -D warnings, test,
  architecture script on Ubuntu and Windows, on pull_request (a draft PR triggers it).
- Windows: no overwrite-by-rename assumptions, open-file locks block dataset swap, no libintl/age DLL or exe assumed.
- Flatpak: staging allowlist, no filesystem permission, XDG paths under ~/.var/app (CLI/GUI must resolve the same
  profile, or cross-interface locking is meaningless).
- access.sqlite is excluded from archives and untouched by restore; MCP supervisor polls every 500 ms and must treat a
  maintenance lock as busy, not revocation: apps/mcp/src/main.rs:182-216 exits on any check_access error.
- The demo table and its revision semantics must survive migration from user_version=1 (CLI/MCP tests depend on it).

### Blocking tech debt
1. Initialize-on-open (C1). 2. EV-C1/EV-C2 (I1, I2). 3. Single error code for storage (I5). 4. Monolithic GUI and
single non-cancellable worker (I3, I4). 5. No i18n mechanism (I11). Order: 1-3 in tranche (a), 4-5 before tranche (c).

Owner decisions still open: C2, I7, Flatpak scope (I14), external-interface backup in M2 (I13).

### Test coverage baseline (static count of #[test]/#[tokio::test]; not executed)
gui 4; cli process 5; mcp stdio 8; render-worker 12; authorization 8; backend-local 12; documents 5; persistence 2;
domain 1; platform 1. Total 58. backend-api and application: none; backup, migration, design-system: empty.

Gaps to close in M2: GUI state transitions and worker (no UI/worker tests today); persistence has no test for missing,
zero-length, foreign user_version=0, newer schema or corrupt business db on the GUI path; no upgrade-from-v1 fixture;
no kill/disk-full/permission/interrupted-backup suite (FR-DATA-07); no cross-process lock test; no catalog
completeness test; no negative architecture test; no independent age/unzip/sqlite3 recovery test; no byte-identical
manifest test across OSes (NFR-08; tests/fixtures/financial/fx.json is the only data fixture besides README).

</details>

<details><summary>harness</summary>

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

</details>
