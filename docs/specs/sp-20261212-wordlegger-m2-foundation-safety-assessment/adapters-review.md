# M2 foundation safety: adapters, localization and UI canon review (pre-implementation)

Date: 2026-12-12. Branch: bootstrap/walking-skeleton. Static review only: no build, lint or test was run.
Paths are relative to /home/wordlegger-dev/wordlegger/.

## Summary
The adapter boundary is small, typed and clean: no SQL or formulas in apps/, closed error codes, per-call policy guard,
process-level CLI/MCP tests. It is a counter demo. There is no i18n pipeline, no file chooser, no maintenance lock, no
startup state for an unusable database, and design-system/backup/migration are empty. Two current behaviours would
destroy the "never create or overwrite data silently" guarantee as soon as real data exists.

## Critical (resolve in spec before implementation)
C1. Missing or empty database is silently (re)created.
- crates/backend-local/src/lib.rs:84-87 runs on every GUI start and every Retry; crates/persistence/src/lib.rs:85-126.
- A deleted or zero-length business.sqlite becomes a fresh empty dataset. Any non-WAL/DELETE-journal SQLite file with
  user_version 0 (a foreign or half-restored file) gets switched to WAL and gets tables added.
- Contradicts the owner decision "new dataset only on explicit confirmation" (OD-11).
- Fix: split into `inspect(dir) -> DatasetState {Absent, Current, UpgradeRequired, Newer, Damaged, Inaccessible}`
  (read-only, never creates) and `create_new(dir)` (create_new open flag, called only after confirmation). Distinguish
  first run from loss with a marker outside the database (e.g. access.sqlite present and dataset absent = not first run).

C2. Restore over a damaged database is unspecified and, read literally, impossible.
- FR-DATA-02 and canon V139/V126 require a verified pre-operation backup before restore; a damaged database cannot
  produce one, even when a good earlier archive exists. The owner decision only covers "no usable backup".
- Fix: owner decision. Recommended: for Damaged state, a byte-for-byte copy-aside of database, -wal and -shm, verified
  by hash, satisfies the pre-operation requirement; originals are retained, activation swaps directories. Record it as an
  explicit exception to FR-DATA-02/BAK-12 and amend V139.

## Important
I13. Policy guard and maintenance/backup will block each other.
- crates/authorization/src/lib.rs:146-166 holds a SHARED lock on access.sqlite for the whole `action`; set_policy
  needs EXCLUSIVE with a 3 s busy timeout (:8, :182-197).
- A CLI-triggered backup or benchmark run inside `guarded` makes a GUI permission *restriction* fail with
  STORAGE_UNAVAILABLE for the length of the operation.
- Fix: spec the lock order (maintenance lock, then policy guard, then business db) and either forbid long operations on
  external interfaces in M2 or define how revocation interrupts them. Add a test: restrict policy during a long backup.

I14. Flatpak packaging will not see new files or reach destinations.
- scripts/package.sh:44-46 stages only apps/*/{Cargo.toml,src}, crates/*/{Cargo.toml,src}, templates/smoke, desktop
  file. `include_str!` of locales/*.po or a top-level migrations/*.sql breaks the Flatpak build, and CI would not tell
  (ci.yml has no Flatpak job). Fix: put SQL under the owning crate's src/; add `'locales/*.po'` to the list.
- packaging/flatpak/io.github.paolosantucci.WordLegger.json:10-15 grants no filesystem access. External or cloud-folder
  destinations and identity-file save need a portal chooser or new finish-args. Portal (FUSE document) paths may not
  support atomic no-overwrite rename or fsync, and may not persist across runs.
- Fix: spec the chooser (e.g. rfd with xdg-portal, directory picker plus persisted grant), a no-overwrite publish
  strategy with a tested fallback, and state whether Flatpak verification is M2 or deferred to M6.

I1. EV-C1: crates/application/src/lib.rs:11-17 calls wl_persistence directly and takes a PathBuf.
- Fix: define the repository trait(s) in wl-application, implement in wl-persistence, inject in backend-local. New edges:
  persistence -> application; application loses persistence, gains domain if needed. Update EXPECTED_INTERNAL
  (tests/check_architecture.py:9-27) in the same commit. Do this first: every new M2 use case would otherwise copy the shape.

I2. EV-C2: tests/check_architecture.py:30-52 checks internal edges and a 4-name SQLite denylist on direct deps only.
- Fix: per-crate allowlist of third-party direct non-dev deps for wl-domain, wl-application, wl-backend-api (allowlist,
  not denylist), and a negative test that injects eframe/tokio/directories and expects failure.

I3. apps/gui/src/main.rs is 796 lines in one file; four screens cannot be added to it.
- App::ui, show_policy, show_confirmation far exceed 20 lines; state is one struct.
- Fix: before new screens, split into `worker.rs`, `i18n.rs`, `screens/{counter,policy,backup,restore,onboarding,startup}.rs`,
  each screen owning its state and returning commands. Do not populate crates/design-system in M2 (no third consumer).

I4. The single GUI worker is not fit for long operations.
- apps/gui/src/main.rs:628-665: one thread, one `Busy`, only terminal events, no progress, no cancel, no close guard.
  Closing mid-publication kills the thread. retry() (:236-246) spawns a new worker while an old one may still be running,
  which will collide with a maintenance lock.
- Fix: typed `Progress{operation_id, stage}` events, cancel flag checked before the commit boundary, intercept
  `close_requested` during commit (V139 text exists), never replace a worker with an operation in flight.

I5. No startup database state in the GUI. Phase::Failed (:324) offers only "Retry", and BackendError collapses damaged,
newer-schema, locked and permission into Storage (crates/backend-api/src/lib.rs:4-15; persistence :56-80).
- Fix: add stable codes (e.g. PROFILE_BUSY, SCHEMA_NEWER, DATABASE_DAMAGED, BACKUP_REQUIRED, VERIFICATION_FAILED).
  Matches in gui, cli and mcp are exhaustive, so the compiler finds them. CLI exit codes must stay within FR-CLI-01 0-10
  and keep existing 3/5/6/8 (apps/cli/src/main.rs:42-50; clap uses 2).

I6. Where the new operations live is undecided, and `Backend` is demo-only.
- Fix: follow the PolicyAdmin pattern: a separate GUI-only trait (BackupAdmin/RecoveryAdmin) implemented by GuiBackend,
  so CLI/MCP cannot name restore or destination configuration. Request DTOs typed, paths only from the GUI composition
  root. No MCP tool in M2.

I7. FR-TEST-02 diagnostics CLI (seed/backup/restore) conflicts with the policy boundary.
- A restore/seed verb in wordlegger-cli is destructive and externally callable; canon 7.1 does not allow that class.
- Fix: decide between a fifth dev-only binary (then: check_architecture membership, package.sh, iss, flatpak json and
  ci.yml all hard-code four executables; keep it out of release artifacts) or a CLI subcommand restricted to
  `--profile dev-*` that refuses the default profile. Recommend the separate binary, synthetic profiles only.

I8. Dataset layout does not support swap-on-restore.
- business.sqlite sits beside access.sqlite in the profile root (backend-local :59, :86-87).
- Fix: root/{access.sqlite, lock, datasets/active, datasets/previous-*, staging}. Activation must never touch
  access.sqlite. Moving the M1 file is itself a migration needing a test.

I9. Permissions and identity-file safety (FR-SEC-01, V124).
- backend-local :85 uses create_dir_all with the process umask; databases are typically world-readable on Linux.
- Fix: 0700 directories and 0600 database/archive/identity on Unix; identity via create_new; canonicalize and reject
  identity inside a destination or the data root, and destinations inside the data root (symlinks included). Add
  identity file name pattern (and *.zip) to .gitignore; tests generate identities at run time, never commit one.

I10. `age` availability for independent-recovery tests (FR-BAK-08).
- .github/workflows/ci.yml runs on bare ubuntu-24.04 and windows-2022, not in the container, so adding age to
  container/Containerfile alone does not cover CI. A test that skips when age is missing is a false green.
- Fix: install a pinned age in both CI legs, fail if absent in CI; add it to container/smoke-test.sh (CC_EXTRA_TOOLS)
  and CONTAINER.md. In the product use the `age` library crate in-process, not a subprocess.

I11. Localization pipeline is absent (locales/README.md only).
- apps/gui: ~50 inline `tr(it, en)` pairs plus Failure::message tuple match (:88-101, :200); locale not persisted.
- Fix: gettext-compatible .po for it and en with msgctxt and named placeholders, read by pure Rust (no libintl: the
  Windows leg and iss bundle no DLL). Completeness test: identical msgid sets, no empty msgstr, matching placeholders.
  Migrate existing strings in the same change so two mechanisms do not coexist. Replace the bilingual-message test with
  the catalog test. Screens "plain" still use canon copy verbatim (V70, V124, V125, V126, V139 IT/EN tables).

I12. UI canon versus owner scope (docs/canon/ui-design-bible.md).
- V70/V124/V125 include passphrase detection and entry; owner excludes passphrase mode. Unencrypted archives remain
  allowed with explicit warning (FR-BAK-03, V124/V85).
- V37/V85/V86/V124/V125/V126/V139 and V55 are larger than the four M2 screens. Behaviour rules still bind: Cancel is
  default, Enter never activates restore, no "unchanged" claim unless backend-confirmed, integrity and decryption are
  separate results, remote status unknown, persistent warning until first verified backup, "Set up later" allowed.
- Fix: spec a table per view rule: in M2 / deferred to M6 / deviation. V139 minimal state is needed for C1/C2.

## Suggestion
S1. crates/authorization/src/lib.rs:132 uses SQL CURRENT_TIMESTAMP; route audit timestamps through the injected Clock
as a bound parameter (FR-DOM-02). Apply to new audit tables (FR-DATA-08) from the start.
S2. crates/persistence/src/lib.rs tests hand-roll temp paths from SystemTime (:151-200); use `tempfile`, already a
workspace dependency.
S3. Put schema migrations in wl-persistence. wl-migration is reserved for source adapters; wl-backup has no SQLite
access (SQLITE_OWNERS), so the snapshot function lives in persistence. rusqlite needs feature "backup" added
(Cargo.toml has bundled only).
S4. Reuse the RenderWorker discipline (crates/documents: versioned, size-bounded, deadline) for bounds on archive
reading: cap entry count and sizes, reject absolute/.. ZIP entry names. A new subprocess is not needed.

## What is done well
- Fail-closed, non-creating policy reads with revisioned optimistic writes and explicit confirmation on increase
  (authorization; GUI request_policy with focus on Cancel). Model restore activation on it.
- persistence::initialize re-checks user_version inside BEGIN IMMEDIATE and has a concurrent-init test; keep that shape
  in the migration runner.
- Real-executable tests for CLI, MCP and worker, isolated by synthetic dev profile; corrupt-store test asserts bytes are
  unchanged (backend-local guard_tests). That byte-identity assertion is the template for OD-11.

## Verdict
REQUEST CHANGES (to the spec inputs): decide C1, C2, I6, I7, I13 and I14 in the SP spec before implementation.

## Spec Inputs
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
