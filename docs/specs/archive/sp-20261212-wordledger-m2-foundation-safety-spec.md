> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-SPEC] WordLedger M2: persistence, exact money, fixtures, backup and migration safety

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 2
```

**Date**: 2026-12-12
**Authors**: sp-pm · sp-architect · sp-qa
**Approved by**: pending
**Status**: archived
**Archived-date**: 2026-12-12
**Plan ref**: `docs/plans/sp-20261212-wordledger-m2-foundation-safety-plan.md`

---

## 1. Context & Problem

<!-- OWNER: sp-pm. No other agent modifies this section.
     Why does this work exist? What user or system problem does it solve?
     Be specific: who is affected, how often, what breaks or is missing.
     If parent_spec is set, ground this section in the parent's §1 and the
     relevant milestone's FRs — do not reinvent context. -->

**Problem.** WordLedger is a validated skeleton: one `demo` counter table, typed adapters and a fail-closed interface policy. A translator cannot yet keep real business data safely, and no later milestone can be built or proven on it. Parent spec §1 and LP-plan Milestone 2 apply; the parent glossary (§9) is inherited.

**Who is affected, how often.** The profile owner, on every start, write, upgrade and backup; CLI and MCP consumers whenever another interface is maintaining the profile; developers of M3-M7, who need exact money, a fixture oracle and a migration chain.

**What breaks or is missing today** (code assessment, 2026-12-12, static review):

- A missing, empty or foreign business database is silently initialized, and any business-store failure leaves the whole GUI unreachable.
- There is no migration runner: older, newer and damaged stores are indistinguishable.
- There is no cross-interface maintenance lock, the dataset layout cannot support safe activation, and the MCP monitor treats any check error as a reason to exit.
- There is no money type, FX primitive, clock port, audit trail, fixture generator or diagnostics tool; `wl-backup` is a placeholder; there is no localization catalog.
- FR-ARCH-03 currently fails: `wl-application` depends directly on the database crate (EV-C1) and CI does not check third-party dependency direction (EV-C2).
- The existing 58 tests cover no M2 behavior.

**Scope boundary.**

*In:* parent FR-DOM-01..04, FR-DATA-01..08, FR-SEC-01, FR-BAK-01..09, FR-TEST-01, FR-TEST-02, FR-ARCH-04 and the FR-ARCH-03 fixes, as primitives, storage, backup/restore and plain bilingual backup screens; milestone criteria MC-01..03.

*Out:* client, job and invoice workflow rules and screens (M3); invoicing, allocation, numbering schemes and every FIN-* workflow (M4; M2 delivers only the primitives and their property tests); documents and templates (M5); CLI/MCP backup or restore operations (M3 or later); Flatpak portal destination selection and acceptance (M6); TO3000 import (M6/M7); passphrase-encrypted archives; database encryption. The demo counter operations stay until M3 and their table is carried into the migration chain.

**Terms added here.** *Profile*: the per-user local directory holding policy, settings, lock and datasets. *Dataset*: the business database plus its managed files; exactly one is active. *Pre-operation snapshot*: a verified local database snapshot with a hash manifest, kept inside the profile; it is not a portable archive. *Synthetic dataset*: one marked as generated test data.

**Delivery.** One SP spec and plan in three tranches, each ending green and committed: **(a)** money/FX, clock, ports, layout, lock and migrations; **(b)** core tables, audit, fixtures and diagnostics; **(c)** backup and restore. Green means format, lint, workspace tests and the architecture and traceability checks pass. M2 is built on a new branch and published as a draft pull request that is not merged; `age` is added to the development container.

---

## 2. Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Each requirement: one sentence, uniquely identified, testable (pass/fail).
     Priority column is the single authority — do not use RFC 2119 verbs
     (SHALL/SHOULD/MAY) in the requirement text. -->

Tranche is the delivery tranche of §1. Parent IDs refer to the LP spec.

| ID | Requirement | Priority | Parent | Tranche |
|----|-------------|----------|--------|---------|
| FR-01 | The system represents money as integer minor units keyed by a currency table that carries each currency scale, rejecting unknown currencies and arithmetic overflow with a typed error. | Must | FR-DOM-01 | a |
| FR-02 | The system represents rates and quantities as canonical exact decimals, serialized as strings, with no binary floating point in any money, rate or quantity path. | Must | FR-DOM-01 | a |
| FR-03 | The system provides FX conversion and cumulative rounding-residual primitives that round half-up with ties away from zero and make partial shares of a stored base total sum exactly to that total without altering earlier shares. | Must | FR-DOM-01 | a |
| FR-04 | All business and audit time in production code comes from an injected clock that tests replace with a fixed clock. | Must | FR-DOM-02 | a |
| FR-05 | An unrecognised enum, currency, fee kind or status value is stored raw, flagged needs-review, reported read-only by the backend and left unchanged by an ordinary save, migration, backup or restore. | Must | FR-DOM-03 | a |
| FR-06 | Records have stable opaque identifiers separate from unique human codes, and a code once allocated is never allocated again. | Must | FR-DOM-04 | b |
| FR-07 | Application services own transaction lifetimes and authorization checkpoints behind a repository port, so that no adapter holds a database connection and no transaction spans user input or a remote call. | Must | FR-ARCH-04 | a |
| FR-08 | CI fails when a domain or application crate gains a database, UI, transport or platform dependency, whether internal or third-party. | Must | FR-ARCH-03 | a |
| FR-09 | Opening a profile classifies the dataset as absent, current, older, newer, foreign, damaged or inaccessible without creating or modifying any business file. | Must | FR-DATA-01 | a |
| FR-10 | A new business dataset is created only after explicit confirmation in the GUI. | Must | FR-DATA-01 | a |
| FR-11 | Schema migrations are versioned, checksummed, forward-only and transactional, upgrade an existing version-1 store with its demo record and revision preserved, and leave the data unchanged on failure. | Must | FR-DATA-01 | a |
| FR-12 | A newer, foreign, damaged or checksum-mismatched dataset is refused for writes with a distinct stable error code in every interface. | Must | FR-DATA-01 | a |
| FR-13 | No migration or restore that may replace active data starts until a verified pre-operation backup exists, using a local pre-operation snapshot when no destination or recipient is configured. [ASSUMED] | Must | FR-DATA-02 | a |
| FR-14 | Dataset creation, migration, snapshotting, backup publication, restore and activation run under an exclusive cross-interface maintenance lock, and a competing interface receives an actionable busy error that is never treated as a permission revocation. | Must | FR-DATA-03 | a |
| FR-15 | Database snapshots are taken with the SQLite Backup API, never by copying the live database file. | Must | FR-DATA-04 | a |
| FR-16 | The schema contains minimal client, job, invoice, invoice line, payment, allocation and file records with only the fields that fixtures and restore reconciliation need, and no workflow rules. | Must | FR-DATA-01 | b |
| FR-17 | Writes, code allocation, migration, backup, restore and dataset creation are recorded in an audit trail by identifier, without business payloads or secrets. | Must | FR-DATA-08 | b |
| FR-18 | The system retains every acknowledged write after a process kill, an uncommitted transaction, a full disk, a denied permission, a corrupted file or an interrupted backup, and keeps at least one verified recoverable copy wherever one existed. | Must | FR-DATA-07 | c |
| FR-19 | When the database is damaged and no usable backup exists, the system refuses writes, leaves the original files untouched, keeps a copy aside, shows documented manual recovery with `sqlite3 .recover`, and creates a new dataset only on explicit confirmation. | Must | FR-DATA-07 | c |
| FR-20 | The database is ordinary unencrypted SQLite in an owner-only per-user local non-synchronized directory, with no database-encryption controls and a documented same-user limitation. | Must | FR-SEC-01 | a |
| FR-21 | A generator produces small (about 200 jobs), medium (10,000 jobs) and large (100,000 jobs, 2,000 clients, 20,000 invoices) datasets from a fixed seed, with real synthetic files and a machine-readable manifest of counts, totals, hashes and known values. | Must | FR-TEST-01 | b |
| FR-22 | A separate diagnostics binary, absent from release packages, provides seed, check, benchmark, backup, restore and info commands with stable JSON and exit codes, with check asserting every manifest oracle. [ASSUMED] | Must | FR-TEST-02 | b |
| FR-23 | The diagnostics binary refuses to write to, restore over or back up any dataset not marked synthetic. [ASSUMED] | Must | FR-TEST-02 | b |
| FR-24 | A portable archive is a versioned ZIP with a SHA-256 manifest, database snapshot, schema and data dictionary, complete JSON and CSV exports, documents, templates and assets, legacy payloads and settings, excluding secrets and interface policy. | Must | FR-DATA-05 | c |
| FR-25 | Archives are encrypted by default to age recipient keys, with plaintext produced only after an explicit warned GUI choice and never as a fallback. | Must | FR-BAK-03 | c |
| FR-26 | The application can generate an age identity, save its private half to a new file the owner chooses outside the profile and every destination, and retain only the public recipient. [ASSUMED] | Must | FR-BAK-03 | c |
| FR-27 | One immutable locally verified archive is published to each configured destination independently, so that a failure at one leaves the other copies valid and reported. | Must | FR-BAK-01 | c |
| FR-28 | Publication stages locally, verifies bytes and renames atomically without overwriting, and interrupted staging is never counted as a backup and is cleaned or recovered. | Must | FR-BAK-04 | c |
| FR-29 | Destinations are local, external or synchronized folders used through the filesystem only, and a path inside the profile or causing recursive inclusion is refused. | Must | FR-BAK-09 | c |
| FR-30 | Backups run on a configurable schedule, 24 hours by default, while the GUI is running, with manual trigger, last success, missed-run indication and an overdue run at next startup. | Must | FR-BAK-02 | c |
| FR-31 | Each destination reports pending, locally verified, failed or remote-unknown, never presents filesystem publication as cloud upload or ciphertext checks as a tested restore, and warns after 48 hours without a verified backup. | Must | FR-BAK-05 | c |
| FR-32 | Retention keeps 14 daily, 8 weekly and 12 monthly copies by default, never deletes the last verified copy and never prunes because a newer backup failed. | Must | FR-BAK-06 | c |
| FR-33 | First-run onboarding guides destination and identity setup, can be deferred, and shows a persistent warning until a backup is verified. | Must | FR-BAK-07 | c |
| FR-34 | Restore verifies manifest, hashes, schema, counts, totals and relationships in a staged dataset, using an owner-supplied identity file for encrypted archives, and rejects hostile or incompatible archives before activation. | Must | FR-DATA-06 | c |
| FR-35 | Activation replaces the active dataset only after verification and confirmation, retains the prior dataset, never changes interface policy or destination settings, keeps the restore audit record and rejects revisions issued before the swap. [ASSUMED] | Must | FR-DATA-06 | c |
| FR-36 | Recovery using only age or rage, ZIP and standard SQLite tools is documented in Italian and English for Windows and Linux and is exercised by an automated test that fails when a tool is missing. | Must | FR-BAK-08 | c |
| FR-37 | The GUI provides plain backup screens for setup, manual backup, per-destination status and restore, plus the upgrade and database-cannot-be-opened states. | Must | FR-BAK-07 | c |
| FR-38 | Every string on the M2 screens comes from gettext catalogs with equivalent Italian and English entries, Italian by default. | Must | FR-BAK-07 | c |

Priority key — **Must**: blocks acceptance. **Should**: included if it does not jeopardise the deadline. **Could**: deferred unless trivial.

---

## 3. Non-Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Omit rows that do not apply — do not fill placeholder rows. -->

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-01 | Durability (parent NFR-02) | No acknowledged write is lost under fault injection. | 0 lost writes over ≥100 kill-after-commit iterations [ASSUMED]; kill, disk-full, permission, corruption and interrupted-backup suites 100 % pass |
| NFR-02 | Recoverability (parent NFR-10) | An archive restores across operating systems without loss. | Windows→Linux and Linux→Windows: 0 differences in counts, totals and file hashes |
| NFR-03 | Reproducibility (parent NFR-08) | Fixture output is identical across machines. | Byte-identical manifest for each size on the Linux and Windows CI runners |
| NFR-04 | Correctness (parent NFR-07) | Money, FX and rounding primitives are property-tested. | ≥10,000 generated cases per property [ASSUMED]; 0 failures; 0 floating-point types in money paths |
| NFR-05 | Performance (parent NFR-01) | Long operations do not freeze the GUI. | No UI-thread block >150 ms during backup or restore of the large fixture; idle CPU ≤2 % on native platforms |
| NFR-06 | Performance (parent NFR-01) | Large-fixture operations are bounded in release builds. | [ASSUMED] generation ≤10 min, backup ≤5 min, restore ≤10 min; each recorded with dataset, seed, hardware, git SHA and toolchain |
| NFR-07 | Availability | Maintenance does not stall other interfaces or policy changes. | Busy error returned within 5 s [ASSUMED]; a restrictive policy change during a large-fixture backup commits within the existing 3 s limit |
| NFR-08 | Security (parent NFR-03) | Archives, logs and arguments carry no secrets and hostile archives never activate. | 0 private identities or policy files in archives, logs or process arguments; 100 % of tampered, truncated, traversal, duplicate-entry, oversize and wrong-identity cases rejected |
| NFR-09 | Privacy (parent NFR-04) | M2 works offline. | 0 outbound connections in any M2 operation |
| NFR-10 | Localization and accessibility (parent NFR-05, NFR-06) | M2 screens are bilingual and keyboard-operable. | 100 % of message IDs present in it and en with matching placeholders; 100 % of screen actions reachable by keyboard; no clipping at 200 % text scale |

---

## 4. Architecture Overview

<!-- OWNER: sp-architect. Do not modify sections 1, 2, 3, 7, 8. -->

Decisions recorded here close parent OQ-05 (A5): schema migrations live in `wl-persistence`; `crates/migration` stays reserved for TO3000 source adapters (M6) and gets no M2 code. Values marked **[ASSUMED-ARCH]** are architect choices without an owner source; they are listed in §8 (OQ-26) for confirmation.

### 4.1 Components involved

Canon names refer to `docs/canon/ui-design-bible.md` (UI-CANON-0.6). Tranche = the §1 delivery tranche in which the change lands.

| Component | New / Existing | Role in this feature | Tranche |
|-----------|---------------|----------------------|---------|
| `wl-domain` | Existing | Money, currency table, exact decimals, rounding, FX and residual primitives; `Clock`, `IdSource`, `UtcTimestamp`, `CivilDate`, `RecordId`; `Coded<T>` for unknown values; `TotalsByCurrency`, `DatasetSummary`. Pure: no I/O, no system time. | a |
| `wl-backend-api` | Existing | Extended closed `BackendError`; GUI-only admin traits `DatasetAdmin`, `BackupAdmin`, `RestoreAdmin`, `PreferenceAdmin`; diagnostics-only `FixtureAdmin`; DTOs, `ProgressSink`, `CancelToken`, `UserConfirmed`. `Backend` signatures unchanged. | a (errors, `DatasetAdmin`) · b (`FixtureAdmin`) · c (backup, restore) |
| `wl-application` | Existing | Use cases (`DemoService`, `DatasetService`, `BackupService`, `RestoreService`, `ReconcileService`) and the ports of §5.1.3. Owns lock order, authorization checkpoint and transaction lifetime. **Loses its `wl-persistence` edge (EV-C1).** | a |
| `wl-persistence` | Existing | Implements `BusinessStore`, `DatasetFiles`, `ProfileCatalog`: inspect/create/migrate (no open-or-create), migration chain v1→v3, core tables, audit, code allocation, Backup-API snapshot, integrity and reconciliation, JSON/CSV/schema export, `profile.sqlite`. | a (inspect, migrations, profile) · b (core tables, audit, bulk load) · c (export, staged verify) |
| `wl-platform` | Existing | Implements `ProfileLock` (std file locks); `ProfileLayout`, owner-only permissions, `SystemClock`, `RandomIdSource`, staging cleanup, copy-aside, destination and identity-location validation. | a (layout, lock, clock) · c (path validation) |
| `wl-backup` | Existing (stub) | Implements `ArchiveCodec` and `Publisher`: deterministic ZIP, manifest, `SHA256SUMS`, age encryption and decryption, hostile-archive validation, staged extraction, no-clobber publication, retention keep-set. | c |
| `wl-fixtures` | **New** crate `crates/fixtures` | Pure deterministic generator (SplitMix64) of rows, synthetic files and the fixture manifest; no I/O, no SQL. | b |
| `wl-backend-local` | Existing | Composition root: wires ports; `LocalBackend` (CLI, MCP: `Backend` only), `GuiBackend` (every GUI-only trait), `DiagnosticsBackend` (synthetic-guarded admin traits + `FixtureAdmin`); startup cleanup. | a · b · c |
| `wl-authorization` | Existing | `set_policy` receives the change time from the clock (OQ-13); policy schema version 1 unchanged; no new capability (maintenance is GUI-only in M2, OQ-03). | a |
| `wl-migration` | Existing (stub) | Unchanged; reserved for source adapters. | — |
| `wordledger` GUI, `apps/gui` | Existing | Split into modules; serial worker plus one long-job thread; startup state screen; backup and restore screens; gettext catalogs. Canon views V37, V70, V85, V86, V124, V126, V139; components C43, C48, C50, C59, C88 (C92 replaced, EC-18). | a (V139 states, error map) · c (screens, catalogs) |
| `wordledger-cli`, `wordledger-mcp` | Existing | Map the new error codes only. The MCP monitor ends the session on `ACCESS_DENIED` only. No new operation. | a |
| `wordledger-diagnostics`, `apps/diagnostics` | **New** binary, never packaged | `seed`, `check`, `benchmark`, `info` (b); `backup`, `restore` (c). Stable JSON on stdout and exit codes (§5.1.6). Depends only on the API and the composition root. | b · c |
| `locales/` | Existing (README only) | `wordledger.pot`, `it/LC_MESSAGES/wordledger.po`, `en/LC_MESSAGES/wordledger.po`. | c |
| `tests/check_architecture.py`, `tests/test_check_architecture.py` | Existing, **New** | Internal edges, third-party allowlists, transitive bans, clock and packaging rules (§5.4); negative self-tests (EV-C2). | a |
| `.github/workflows/ci.yml`, `container/Containerfile`, `CONTAINER.md`, `container/smoke-test.sh`, `scripts/setup-dev.sh`, `scripts/package.sh`, `packaging/*`, `.gitattributes`, `.gitignore` | Existing | `age`, `sqlite3`, `unzip` in container and CI; Python self-test step; `*.sql text eol=lf`; identity-file ignore patterns; diagnostics excluded from every package list. | a (arch check) · c (age, recovery test) |
| `docs/recovery/recovery.it.md`, `docs/recovery/recovery.en.md`, `docs/ARCHITECTURE.md` | **New**, Existing | Independent recovery and damaged-database recovery for Windows and Linux; ports, lock order, layout. | a (architecture) · c (recovery) |

### 4.2 Component interactions

**Crate graph after M2** (production edges only; an arrow points at the dependency):

```mermaid
flowchart LR
    GUI["wordledger GUI"] --> API
    CLI["wordledger-cli"] --> API
    MCP["wordledger-mcp"] --> API
    DIAG["wordledger-diagnostics, dev only"] --> API
    GUI --> LOCAL
    CLI --> LOCAL
    MCP --> LOCAL
    DIAG --> LOCAL
    LOCAL["wl-backend-local, composition root"] --> APP
    LOCAL --> AUTH["wl-authorization"]
    LOCAL --> PERS["wl-persistence"]
    LOCAL --> BKP["wl-backup"]
    LOCAL --> PLAT["wl-platform"]
    LOCAL --> FIX["wl-fixtures"]
    LOCAL --> API
    LOCAL --> DOM
    PERS --> APP
    BKP --> APP
    PLAT --> APP
    APP["wl-application, use cases and ports"] --> API
    APP --> DOM["wl-domain"]
    API["wl-backend-api"] --> DOM
    AUTH --> API
    AUTH --> DOM
    PERS --> API
    PERS --> DOM
    BKP --> API
    BKP --> DOM
    PLAT --> API
    PLAT --> DOM
    FIX --> DOM
```

**Manual or scheduled backup** (GUI long-job thread; no policy guard is held, so a restrictive policy change commits within its 3 s limit):

```mermaid
sequenceDiagram
    participant G as GUI long-job thread
    participant S as BackupService
    participant K as ProfileLock
    participant P as wl-persistence
    participant B as wl-backup
    participant D as Destination folder
    G->>S: run_backup(trigger, progress, cancel)
    S->>K: acquire Maintenance exclusive, wait at most 2 s
    K-->>S: held, or MAINTENANCE_BUSY
    S->>K: acquire Dataset shared
    S->>P: snapshot the active dataset with the Backup API into staging
    S->>K: release Dataset shared
    S->>P: integrity_check, summary, JSON and CSV export, schema, dictionary
    S->>B: build deterministic ZIP, manifest and SHA256SUMS
    S->>B: reopen the ZIP and verify every entry against the manifest
    S->>B: encrypt to the recipient, hashing ciphertext while writing
    loop each configured destination, independently
        S->>B: publish(sealed archive, destination)
        B->>D: write partial file, fsync, read back, compare SHA-256
        B->>D: no-clobber link to the final name, remove partial
        B-->>S: CopyReport locally_verified or failed(reason)
        opt this copy is locally verified
            S->>B: prune this destination with the retention keep-set
        end
    end
    S->>P: record run and copies in profile.sqlite, audit backup.publish
    S->>K: release Maintenance, delete plaintext staging
    S-->>G: BackupRunReport
```

**Restore: stage and verify, owner review holding only the staging review lock (no maintenance or dataset lock), then activate:**

```mermaid
sequenceDiagram
    participant G as GUI V70
    participant R as RestoreService
    participant K as ProfileLock
    participant B as wl-backup
    participant P as wl-persistence
    G->>R: stage_restore(archive file, identity file)
    R->>K: acquire Maintenance exclusive
    R->>B: decrypt into staging, validate entries, extract
    R->>P: verify the staged database against the manifest
    R->>K: take the staging review lock, held by this process until activate, discard or exit
    R->>P: checkpoint and close the staged database, record staged_db_sha256
    Note over R,K: review lock taken before Maintenance is released (OQ-36)
    R->>K: release Maintenance
    R-->>G: StagedRestore for review
    Note over G: Owner reviews, Enter never activates
    G->>R: activate_restore(staged id, UserConfirmed)
    R->>K: acquire Maintenance exclusive, then Dataset exclusive (caller must hold the review lock)
    R->>R: re-hash staged database against staged_db_sha256 and files against the manifest digest
    alt active dataset readable
        R->>R: verified pre-operation backup, else PRE_OPERATION_BACKUP_FAILED and V126
    else active dataset damaged
        R->>P: copy damaged files aside into quarantine
    end
    R->>P: append restore.activate audit into the staged database
    R->>P: rename staged dataset dir, then one profile.sqlite transaction
    Note over R,P: Commit boundary - new active instance, prior retained, epoch plus 1
    R->>K: release Dataset, then Maintenance
    R-->>G: ActivationReport
```

### 4.3 Data flow

**Profile layout** (owned by `wl-platform::ProfileLayout`; root = today's `development_data_dir()` or a named development profile; directories 0700 and files 0600 on Unix, the per-user `%LOCALAPPDATA%` ACL on Windows; same-user limitation documented in `docs/ARCHITECTURE.md`, FR-20):

```
<profile>/
  access.sqlite              interface policy (unchanged; never archived, never touched by restore)
  profile.sqlite             dataset registry and epoch, backup settings, destinations, runs, copies,
                             protection snapshots, staged restores, maintenance log, UI language
                             (never restored; exported read-only into archives)
  maintenance.lock           exclusive among maintenance operations
  dataset.lock               shared: ordinary operations; exclusive: create, migrate, activate
  datasets/<instance-id>/business.sqlite (+ -wal, -shm)
  datasets/<instance-id>/files/<sha256[0..2]>/<sha256>
  protection/<YYYYMMDDTHHMMSSZ>-<operation>/business.sqlite + snapshot.json
  quarantine/<YYYYMMDDTHHMMSSZ>-<instance-id>/  byte copies of damaged files + copy.json
  staging/<run-or-restore-id>/   transient plaintext; deleted at end and at next startup; a restore under review also holds staging/<id>/review.lock (OQ-36)
  business.sqlite            M1 legacy store, only in profiles created before M2; read by the
                             adoption upgrade, never written afterwards
```

`<instance-id>` is a fresh `RecordId` per created, adopted or restored dataset; `profile.sqlite.active_dataset` is the only pointer. **First-run marker (OQ-34):** a row in `profile.sqlite.dataset` (rows are never deleted), not the presence of the file. `profile.sqlite` may be created by the first profile write of any kind, including `set_language` on a fresh profile or a destination added from V126 before legacy adoption; with no dataset row the profile is still `NotInitialized` (or legacy `UpgradeRequired`). Create, adopt and restore open or create `profile.sqlite` **before** creating `datasets/<new>`. Once a dataset row exists, a missing active directory is **damage**, never "absent".

**Lock order (one rule, everywhere):** `maintenance.lock` → `dataset.lock` → `access.sqlite` guard (external callers only) → business SQLite transaction → `profile.sqlite` transaction. Never in reverse, never held across user input; the policy guard never wraps maintenance I/O (maintenance is GUI-only or diagnostics-only in M2 and neither is guarded). Acquisition polls `File::try_lock` / `try_lock_shared` (std, toolchain 1.100.0, no new crate) every 50 ms for at most 2 s, then returns `MAINTENANCE_BUSY` **[ASSUMED-ARCH; inside NFR-07's 5 s]**. OS file locks die with the process, so a kill never leaves the profile locked.

| Operation | maintenance.lock | dataset.lock | Policy guard |
|---|---|---|---|
| `read_demo`, `increment_demo`, later business operations | — | shared | external callers |
| MCP `check_read_access` monitor | — | — | yes (policy only) |
| Dataset status / inspection | — | shared | — |
| Create dataset, migrate, adopt legacy, activate restore, create after damage | exclusive | exclusive | — |
| Backup run: snapshot phase / export and publication phase | exclusive | shared / none | — |
| Stage restore (decrypt, extract, verify) | exclusive | — | — |
| Profile settings writes (destinations, recipient, schedule, language) | exclusive | — | — |
| Startup cleanup of staging and partial copies | one try, skipped if busy | — | — |
| Restore review (after `stage_restore`, until activate or discard) | — | — | — (only `staging/<id>/review.lock`, exclusive, OQ-36) |

**GUI startup.** Resolve the root (create the directory only) → `authorization::initialize` (unchanged) → try `maintenance.lock` once: delete each `staging/<id>` whose `review.lock` it can take (a restore under review in another process holds that lock, so its staging survives; a crashed reviewer's lock died with it, and its `staged_restore` row becomes `discarded`, OQ-36), delete partial copies recorded `pending` and mark them `failed(INTERRUPTED)`, move `datasets/*` directories that no `dataset` row names to `quarantine/orphan-<id>` (only when `profile.sqlite` opens as a healthy registry; otherwise dataset directories are left alone) → `dataset_status()` under shared `dataset.lock` → render `Ready` (main window), `NotInitialized` (create-dataset confirmation) or the matching V139 state. When `Ready` and the schedule is overdue, queue a `startup_overdue` run. `GuiBackend::open()` no longer fails on business-store problems (C2); only an unusable profile root or policy store fails it.

**Inspection (FR-09; never creates or writes a business file).** Registry first (OQ-34, OQ-41): no `profile.sqlite` but a non-empty `datasets/` → `Damaged(RegistryDamaged)` (only external deletion produces this, because create, adopt and restore write the registry first); `profile.sqlite` present but not SQLite, `application_id` ≠ `WLPR`, unsupported `user_version`, or (GUI startup) `quick_check` ≠ `ok` → `Damaged(RegistryDamaged)`, while permission and I/O errors on it → `Inaccessible`. No dataset row (with or without `profile.sqlite`) and no legacy `business.sqlite` → `NotInitialized`. A legacy file with no dataset row is classified like an active instance and, when it is a valid v1 store, reported `UpgradeRequired{found: 1}`. For the active instance, in order: file missing → `Damaged(Missing)`; size 0 → `Damaged(Truncated)`; header not `SQLite format 3\0` → `Damaged(NotSqlite)`; then a read-only open (`SQLITE_OPEN_READ_ONLY`; `-shm`/`-wal` sidecars may appear, the main file bytes stay identical): `application_id` neither `WLGD` nor 0 → `Foreign`; `application_id` 0 with `user_version` ≠ 1 or without the exact v1 `demo` shape → `Foreign`; journal mode not WAL → `Damaged(NotWal)`; `user_version` above supported → `TooNew`; below → `UpgradeRequired`; a ledger checksum that differs from the embedded step → `Damaged(ChecksumMismatch)` (distinct code); GUI startup only: `PRAGMA quick_check` ≠ `ok` or schema fingerprint mismatch → `Damaged(IntegrityFailed)`. Open errors map to `Inaccessible(PermissionDenied | DiskFull | Busy | Io)`. Ordinary operations run the same cheap checks (no `quick_check`) and map `SQLITE_CORRUPT`/`SQLITE_NOTADB` to `DATASET_DAMAGED`.

**Upgrade (FR-11, FR-13; V139 then V126).** One owner confirmation → `maintenance.lock` and `dataset.lock` exclusive → re-inspect inside the locks → **pre-operation backup**: a full backup run when a recipient (or the explicit plaintext choice) and at least one destination are configured, which must produce at least one locally verified copy; otherwise a protection snapshot. A source below schema 3 (in M2 only the legacy v1 store) **always** gets a protection snapshot, even with destinations configured, because the archive format starts at schema 3 (OQ-35); V126 keeps its canon actions, and Choose backup destination does not change that source's pre-operation backup. A protection snapshot is a Backup API copy into `protection/`, reopened read-only, `integrity_check` = `ok`, SHA-256 and `audit_seq` recorded in `snapshot.json` and `profile.sqlite`). Any failure → `PRE_OPERATION_BACKUP_FAILED`, V126, nothing changed. Then one `BEGIN IMMEDIATE` transaction re-reads `user_version`, applies every pending step, inserts ledger rows and the `schema.migrate` audit row, sets `user_version`, requires an empty `foreign_key_check` and commits. Failure rolls back; the GUI shows "Upgrade failed, rollback confirmed" only when a fresh inspection reports the original version and `quick_check` = `ok`, else "state not confirmed". **Legacy adoption** (v1 store in the profile root): open or create `profile.sqlite` (it may already hold settings, OQ-34) and record the protection snapshot in it, copy the legacy store with the Backup API into `datasets/<new>/business.sqlite`, migrate that copy, verify it, then register it active with epoch 0 in one `profile.sqlite` transaction; the root file is registered `retained` and never written again. Demo value and revision are preserved: epoch 0 keeps the exposed revision equal to the stored one.

**Ordinary write (FR-07).** Adapter → `Backend` → `LocalBackend` → `DemoService::increment(expected)` → `ProfileLock` shared → `AccessGate` (external callers) → `BusinessStore::write(|tx| …)`: read active instance and epoch, compare the opaque revision, update, append audit, commit → release in reverse order. The closure scope is the transaction; no connection escapes it.

**Backup.** As in the sequence above. Exports and the summary are produced by `wl-persistence` from the **snapshot file**, never the live database, so export and publication run with only `maintenance.lock` held and ordinary operations continue. Each run and protection snapshot records `audit_seq` (highest `audit_event.seq` at snapshot time); OD-11's "no business write since the backup" holds when no `audit_event` row with `category = 'business'` has a higher `seq`.

**Restore.** As in the sequence above. Staging holds `staging/<id>/plain.zip` (owner-only), `staging/<id>/review.lock` and `staging/<id>/dataset/` laid out exactly like `datasets/<instance-id>/`, so activation is one same-filesystem directory rename to a new name (the old dataset is never renamed, which avoids Windows open-file failures) followed by the `profile.sqlite` commit. A crash before that commit leaves the old dataset active. In M2 a staged database always has schema `SUPPORTED_SCHEMA` (OQ-35), so staging never migrates. At the end of `stage_restore` the staged database is checkpointed (`wal_checkpoint(TRUNCATE)`), closed and hashed into `staged_restore.staged_db_sha256`; activation re-hashes it and recomputes the files digest against the manifest **before** appending the `restore.activate` audit row, which is the only change made to the staged copy (OQ-40). `stage_restore` takes `review.lock` before releasing `maintenance.lock`; the reviewing process holds it until activation, discard or exit, and only that process can activate or discard the staging (another id is `INVALID_VALUE`).

**Damaged database (FR-19, OD-11).** Writes are refused in every interface. The GUI offers: Close WordLedger (safe default); Copy aside (byte copy of `business.sqlite`, `-wal`, `-shm` and `files/` into `quarantine/`, fsync, SHA-256 list in `copy.json`; originals untouched; the one permitted file copy of a database, because the store is locked out); Show manual recovery (bilingual `sqlite3 .recover` steps applied to the quarantined copy, from `docs/recovery/`); Restore a backup (V70, OQ-08 rule; copy-aside runs first); Create new dataset (separate confirmation; needs a completed copy-aside; registers the damaged instance `damaged` and activates a fresh one). **Missing database file (OQ-41):** copy-aside copies whatever exists of the instance directory (`-wal`, `-shm`, `files/`), lists each absent file as `"missing"` in `copy.json` and completes even with zero files, so restore and create stay available. **`RegistryDamaged` (OQ-41):** copy-aside copies `profile.sqlite` and its sidecars into `quarantine/`; create and restore are refused with `DATASET_DAMAGED` because no registry can be trusted to place a new instance; V139 offers Close, Copy aside and Show manual recovery, and `docs/recovery` documents moving the whole profile folder aside and restoring into a fresh profile. Nothing is deleted or rewritten in either case. `set_language` on a damaged registry returns `DATASET_DAMAGED`; the GUI keeps the choice for the session only.

**Fixtures (FR-21, FR-22).** `wordledger-diagnostics seed` → `DiagnosticsBackend` → `wl_fixtures::generate(size, seed)` (pure) → `BusinessStore::bulk_load` into a new synthetic dataset in one transaction → files written content-addressed → manifest stored as `datasets/<id>/fixture-manifest.json`; a backup of a synthetic dataset carries it as `fixtures/fixture-manifest.json` and restore places it beside the restored database, so `check` runs on a restored dataset (OQ-42). `check` recomputes the `DatasetSummary` and known values through `ReconcileService` and compares them with the manifest.

**Fixture oracle after restore (OQ-42).** Restore adds exactly one row to the restored dataset: the `restore.activate` audit row (`category = 'maintenance'`). So a restored dataset's recomputed summary equals the archive manifest summary except `counts.audit_event`, which is the manifest value + 1, and its fixture `check` passes unchanged because fixture oracles never cover `audit_event`. MC-01 compares against these two references.

---

## 5. API / Contracts / Data Model

<!-- OWNER: sp-architect. -->

WordLedger has no HTTP surface. The contract is the Rust API of `wl-backend-api` (adapters), the ports of `wl-application` (implementers), the primitives of `wl-domain`, the archive format and the diagnostics CLI. Names below are binding; private helpers are free.

### 5.1 New or changed API endpoints

#### 5.1.1 Errors (`wl-backend-api`) — **breaking: new variants**

`BackendError` stays a closed, payload-free (`Copy`) enum; `Display` is the stable code only; adapters localize. Nested reason enums are also code-only. Persistence and platform keep the cause internally (`PersistenceError { kind, sqlite_extended_code }`) for the sanitized "Copy diagnostics" text; no path, row data or secret ever enters a variant.

| Variant | Code | CLI exit (CLI-04) | Raised when |
|---|---|---|---|
| `AccessDenied` | `ACCESS_DENIED` | 3 | unchanged |
| `Conflict` | `REVISION_CONFLICT` | 6 | unchanged; also a revision from an earlier epoch |
| `InvalidValue` | `INVALID_VALUE` | 5 | unchanged (existing mapping kept) |
| `Storage` | `STORAGE_UNAVAILABLE` | 8 | unchanged; residual unclassified I/O only |
| `Busy` | `MAINTENANCE_BUSY` | 7 | lock not obtained within 2 s, or SQLite busy after its 3 s timeout |
| `DatasetNotInitialized` | `DATASET_NOT_INITIALIZED` | 4 | `NotInitialized` state |
| `SchemaUpgradeRequired` | `SCHEMA_UPGRADE_REQUIRED` | 8 | older schema or legacy layout |
| `SchemaTooNew` | `SCHEMA_TOO_NEW` | 8 | newer schema |
| `SchemaChecksumMismatch` | `SCHEMA_CHECKSUM_MISMATCH` | 8 | ledger differs from the embedded chain |
| `DatasetForeign` | `DATASET_FOREIGN` | 8 | not a WordLedger store |
| `DatasetDamaged` | `DATASET_DAMAGED` | 8 | missing, truncated, not SQLite, not WAL, corrupt |
| `PermissionDenied` | `PERMISSION_DENIED` | 1 | OS or SQLite permission failure |
| `DiskFull` | `DISK_FULL` | 1 | `ENOSPC`, `SQLITE_FULL` |
| `NeedsReview` | `NEEDS_REVIEW_READ_ONLY` | 5 | a write targets a value held as `Unknown` |
| `ArithmeticOverflow` | `ARITHMETIC_OVERFLOW` | 5 | checked money or decimal overflow |
| `UnknownCurrency` | `UNKNOWN_CURRENCY` | 5 | currency absent from the table |
| `CurrencyMismatch` | `CURRENCY_MISMATCH` | 5 | arithmetic across currencies |
| `ConfirmationRequired` | `CONFIRMATION_REQUIRED` | 9 | GUI-only flows invoked without `UserConfirmed` preconditions |
| `PreOperationBackupFailed` | `PRE_OPERATION_BACKUP_FAILED` | 8 | FR-13 backup not verified |
| `SyntheticRequired` | `SYNTHETIC_DATASET_REQUIRED` | 5 | diagnostics on a non-synthetic dataset or archive |
| `DatasetNotEmpty` | `DATASET_NOT_EMPTY` | 5 | `seed` into a dataset holding business rows |
| `ArchiveRejected(ArchiveRejection)` | `ARCHIVE_REJECTED` | 8 | restore verification failure |
| `DestinationRejected(PathRejection)` | `DESTINATION_REJECTED` | 5 | FR-29 |
| `IdentityLocationRejected(PathRejection)` | `IDENTITY_LOCATION_REJECTED` | 5 | FR-26 |
| `RecipientInvalid` | `RECIPIENT_INVALID` | 5 | unparseable or missing recipient at run time |
| `Cancelled` | `OPERATION_CANCELLED` | 1 | cancel honoured before the commit boundary |

```rust
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ArchiveRejection { NotAnArchive, DecryptionFailed, IdentityUnreadable, Truncated,
    ManifestMissing, ManifestInvalid, UnsupportedFormatVersion, HashMismatch, UnsafePath,
    DuplicateEntry, LinkEntry, Oversize, UnlistedEntry, MissingEntry, SchemaTooNew,
    IntegrityFailed, ReconciliationMismatch, ForeignDataset, ForbiddenContent }
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PathRejection { NotAbsolute, NotADirectory, Missing, NotWritable, InsideProfile,
    ContainsProfile, InsideDestination, AlreadyExists, Duplicate }
impl BackendError { pub fn code(&self) -> &'static str; pub fn reason_code(&self) -> Option<&'static str>; }
```

Adapters: CLI keeps printing the code on stderr with the exit code above; MCP `backend_failure` returns the code (plus `reason` when present); the GUI maps every variant to a catalog message (exhaustive `match`, no wildcard).

#### 5.1.2 Adapter-facing traits (`wl-backend-api`)

```rust
/// Unchanged signatures. Revision semantics change (non-breaking type, documented):
/// a revision is opaque; clients echo it. Exposed value = (epoch << 32) | stored,
/// stored < 2^32, epoch < 2^20 (stays below 2^53 for JSON clients). Epoch 0 for
/// created and adopted datasets, +1 on every restore activation, so a revision
/// read before a restore is REVISION_CONFLICT afterwards (C4, FR-35).
pub trait Backend: Send + Sync {
    fn read_demo(&self) -> Result<DemoRecord>;
    fn increment_demo(&self, expected_revision: i64) -> Result<DemoRecord>;
}

/// Marker built only by a GUI confirmation dialog (or a diagnostics flag); never by CLI/MCP.
#[derive(Debug, Clone, Copy)] pub struct UserConfirmed(());
impl UserConfirmed { pub fn by_owner() -> Self; }

pub trait ProgressSink: Send + Sync { fn stage(&self, stage: OperationStage); }
#[derive(Clone, Default)] pub struct CancelToken(Arc<AtomicBool>);
impl CancelToken { pub fn cancel(&self); pub fn is_cancelled(&self) -> bool; }
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OperationStage { WaitingForLock, PreOperationBackup, Snapshotting, CheckingIntegrity,
    Exporting, Packaging, VerifyingArchive, Encrypting, Publishing(DestinationId),
    VerifyingCopy(DestinationId), Pruning(DestinationId), Decrypting, Extracting,
    VerifyingStaged, CopyingAside, Migrating, Activating }
// Commit boundary: cancellation is honoured until Migrating or Activating starts, and in a
// backup until the final link of each copy; later stages ignore the token and complete.

// ---- GUI-only traits: implemented by GuiBackend and DiagnosticsBackend, never by LocalBackend.
pub trait DatasetAdmin {
    fn dataset_status(&self) -> Result<DatasetStatus>;
    fn create_dataset(&self, confirmed: UserConfirmed) -> Result<DatasetStatus>;   // NotInitialized, or Damaged (never RegistryDamaged) after copy-aside
    fn upgrade_dataset(&self, confirmed: UserConfirmed, progress: &dyn ProgressSink,
        cancel: &CancelToken) -> Result<UpgradeReport>;
    fn copy_aside_damaged(&self, progress: &dyn ProgressSink) -> Result<CopyAsideReport>;
}
pub trait PreferenceAdmin {        // readable even when the business store is damaged (V139)
    fn language(&self) -> Result<Language>;
    fn set_language(&self, language: Language) -> Result<()>;
}
pub trait BackupAdmin {
    fn backup_overview(&self) -> Result<BackupOverview>;
    fn add_destination(&self, request: AddDestination) -> Result<DestinationStatus>;
    fn remove_destination(&self, id: DestinationId, expected_revision: i64) -> Result<()>;
    fn generate_identity(&self, save_to: PathBuf, expected_revision: i64) -> Result<BackupSettingsView>;
    fn set_recipient(&self, recipient: String, expected_revision: i64) -> Result<BackupSettingsView>;
    fn set_plaintext(&self, acknowledged: UserConfirmed, expected_revision: i64) -> Result<BackupSettingsView>;
    fn set_schedule(&self, interval_hours: u16, expected_revision: i64) -> Result<BackupSettingsView>;
    fn defer_onboarding(&self) -> Result<BackupSettingsView>;
    fn run_backup(&self, trigger: BackupTrigger, progress: &dyn ProgressSink,
        cancel: &CancelToken) -> Result<BackupRunReport>;
}
pub trait RestoreAdmin {
    fn stage_restore(&self, request: StageRestore, progress: &dyn ProgressSink,
        cancel: &CancelToken) -> Result<StagedRestore>;
    fn activate_restore(&self, staged: StagedRestoreId, confirmed: UserConfirmed,
        progress: &dyn ProgressSink) -> Result<ActivationReport>;
    fn discard_staged(&self, staged: StagedRestoreId) -> Result<()>;
}
// ---- Diagnostics-only (DiagnosticsBackend). Every method fails SYNTHETIC_DATASET_REQUIRED
// when the target dataset (and, for restore, the archive) is not marked synthetic.
pub trait FixtureAdmin {
    fn seed(&self, size: FixtureSize, seed: u64) -> Result<FixtureReport>;
    fn check(&self) -> Result<OracleReport>;
    fn info(&self) -> Result<DatasetInfo>;
    fn benchmark(&self, operation: BenchmarkOperation, size: FixtureSize, seed: u64) -> Result<BenchmarkReport>;
}
```

DTOs (all `Serialize`; money and decimals as strings; timestamps RFC 3339 UTC):

```rust
pub struct DatasetStatus { pub state: DatasetState, pub supported_schema: u32, pub app_version: String,
    pub synthetic: bool, pub last_verified_backup: Option<UtcTimestamp>, pub pre_upgrade_backup: Option<ProtectionInfo> }
pub enum DatasetState { NotInitialized, Ready { schema: u32 }, UpgradeRequired { found: u32, legacy_layout: bool },
    TooNew { found: u32 }, Foreign, Damaged(DamageReason), Inaccessible(AccessProblem) }
pub enum DamageReason { Missing, Truncated, NotSqlite, NotWal, ChecksumMismatch, IntegrityFailed, RegistryDamaged }
pub enum AccessProblem { PermissionDenied, DiskFull, Busy, Io }
pub enum Language { It, En }                                   // default It
pub struct ProtectionInfo { pub created_at: UtcTimestamp, pub location_display: String, pub verified: bool }
pub struct UpgradeReport { pub from: u32, pub to: u32, pub pre_operation: PreOperationBackup }
pub enum PreOperationBackup { Archive(BackupRunId), ProtectionSnapshot(ProtectionInfo) }
pub struct CopyAsideReport { pub location_display: String, pub files: u32, pub bytes: u64 }

pub struct AddDestination { pub label: String, pub path: PathBuf, pub kind: DestinationKind, pub separate_storage: UserConfirmed }
pub enum DestinationKind { Local, External, Synced }
pub struct BackupSettingsView { pub encryption: EncryptionSetting, pub recipient: Option<String>,
    pub interval_hours: u16, pub retention: RetentionPolicy, pub onboarding: OnboardingState, pub revision: i64 }
pub enum EncryptionSetting { Unset, Recipient, PlaintextAcknowledged }
pub struct RetentionPolicy { pub daily: u16, pub weekly: u16, pub monthly: u16 }   // 14, 8, 12
pub enum OnboardingState { NotStarted, Deferred, Configured }
pub struct BackupOverview { pub settings: BackupSettingsView, pub destinations: Vec<DestinationStatus>,
    pub health: BackupHealth, pub last_run: Option<BackupRunReport>, pub last_verified_at: Option<UtcTimestamp>,
    pub next_due_at: Option<UtcTimestamp>, pub overdue: bool, pub missed_runs: u32 }
pub enum BackupHealth { NotConfigured, Deferred, Failing, NeverVerified, Stale, Healthy }
// Overall value = first match in this order (OQ-33): NotConfigured (encryption Unset or no active
// destination, onboarding not deferred) > Deferred > Failing (latest finished run Failed or Partial)
// > NeverVerified (an active destination has no locally verified copy) > Stale (an active destination's
// newest locally verified copy is >= 48 h old by Clock: evaluated per destination, parent FR-BAK-09)
// > Healthy. Protection snapshots never count; a verified_at later than now counts as age 0 (EC-30).
pub struct DestinationStatus { pub id: DestinationId, pub label: String, pub path_display: String,
    pub kind: DestinationKind, pub copy: CopyStatus, pub remote: RemoteStatus,
    pub last_verified_at: Option<UtcTimestamp>, pub revision: i64 }
pub enum CopyStatus { Pending, LocallyVerified, Failed(CopyFailure) }
pub enum RemoteStatus { NotApplicable, Unknown }                      // Synced is always Unknown
pub enum CopyFailure { DestinationMissing, PermissionDenied, DiskFull, VerificationMismatch,
    NameCollision, Interrupted, Io }
pub enum BackupTrigger { Manual, Scheduled, StartupOverdue, PreOperation }
pub struct BackupRunReport { pub id: BackupRunId, pub trigger: BackupTrigger, pub started_at: UtcTimestamp,
    pub finished_at: UtcTimestamp, pub outcome: RunOutcome, pub copies: Vec<DestinationStatus> }
pub enum RunOutcome { Succeeded, Partial, Failed }
pub struct StageRestore { pub archive: PathBuf, pub identity: Option<PathBuf> }    // identity: file, never key text
pub struct StagedRestore { pub id: StagedRestoreId, pub created_at: UtcTimestamp, pub schema_version: u32,
    pub synthetic: bool, pub summary: DatasetSummary,
    pub encrypted: bool, pub active_dataset_present: bool, pub writes_since_last_backup: bool }
pub struct ActivationReport { pub activated_at: UtcTimestamp, pub retained_previous: Option<String>,
    pub pre_operation: Option<PreOperationBackup> }
pub enum FixtureSize { Small, Medium, Large }
```

#### 5.1.3 Ports (`wl-application`) — EV-C1, FR-07

No `rusqlite`, path-to-database or connection type crosses a port; every port method returns `wl_backend_api::Result`. Use cases are generic over ports (`DemoService<S: BusinessStore, L: ProfileLock, G: AccessGate>`); `wl-backend-local` chooses the concrete types.

```rust
pub trait BusinessStore: Send + Sync {
    type Tx<'a>: BusinessTx where Self: 'a;
    fn read<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T>;
    fn write<T>(&self, work: impl FnOnce(&mut Self::Tx<'_>) -> Result<T>) -> Result<T>;   // BEGIN IMMEDIATE; commit iff Ok
}
pub trait BusinessTx {
    fn epoch(&mut self) -> Result<u32>;
    fn demo(&mut self) -> Result<StoredDemo>;                    // stored (epoch-free) revision
    fn store_demo(&mut self, demo: StoredDemo) -> Result<()>;
    fn allocate_code(&mut self, series: CodeSeries) -> Result<HumanCode>;
    fn append_audit(&mut self, entry: AuditEntry) -> Result<AuditSeq>;
    fn summary(&mut self) -> Result<DatasetSummary>;             // streaming, exact, domain arithmetic
    fn known_value(&mut self, probe: &KnownValueProbe) -> Result<Option<String>>;
    fn bulk_load(&mut self, batch: &FixtureBatch) -> Result<()>; // only on an empty synthetic dataset
}
pub trait AccessGate: Send + Sync {                              // authorization checkpoint
    fn guarded<T>(&self, capability: Capability, action: impl FnOnce() -> Result<T>) -> Result<T>;
}
pub enum LockKind { MaintenanceExclusive, DatasetShared, DatasetExclusive, StagingReview(StagedRestoreId) }   // StagingReview: staging/<id>/review.lock, exclusive (OQ-36)
pub struct HeldLock(Box<dyn Send>);                              // released on drop
pub trait ProfileLock: Send + Sync { fn acquire(&self, kind: LockKind) -> Result<HeldLock>; }
pub trait DatasetFiles: Send + Sync {                            // wl-persistence; paths come from ProfileLayout
    fn inspect(&self, location: &DatasetLocation, depth: InspectDepth) -> Result<DatasetState>;
    fn create(&self, location: &DatasetLocation, info: NewDatasetInfo) -> Result<()>;   // file must not exist
    fn migrate(&self, location: &DatasetLocation, audit: AuditEntry) -> Result<MigrationOutcome>;
    fn snapshot(&self, source: &DatasetLocation, target: &Path) -> Result<SnapshotInfo>; // Backup API only
    fn verify_snapshot(&self, snapshot: &Path) -> Result<SnapshotInfo>;
    fn export(&self, snapshot: &Path, out_dir: &Path) -> Result<ExportReport>;          // JSON, CSV, schema, dictionary
    fn verify_staged(&self, staged: &DatasetLocation, expected: &DatasetSummary) -> Result<SnapshotInfo>;
        // application_id; schema_version == SUPPORTED_SCHEMA; ledger rows == embedded chain; schema fingerprint
        // == embedded value (§5.2); integrity_check; foreign_key_check; summary. Any failure: IntegrityFailed
        // unless a more specific ArchiveRejection applies (OQ-39). Ends with checkpoint, close, staged_db_sha256.
}
pub trait ProfileCatalog: Send + Sync {                          // wl-persistence, profile.sqlite
    fn active(&self) -> Result<Option<ActiveDataset>>;          // instance, location, epoch
    fn register_and_activate(&self, change: Activation) -> Result<ActiveDataset>;   // one transaction
    fn settings(&self) -> Result<BackupSettingsView>;
    fn update_settings(&self, change: SettingsChange, expected_revision: i64) -> Result<BackupSettingsView>;
    fn record_run(&self, run: &RunRecord) -> Result<()>;
    fn copies(&self, destination: DestinationId) -> Result<Vec<CopyRecord>>;
    fn log(&self, entry: MaintenanceEntry) -> Result<()>;
    fn language(&self) -> Result<Language>;
    fn set_language(&self, language: Language) -> Result<()>;
}
pub trait ArchiveCodec: Send + Sync {                            // wl-backup
    fn build(&self, staging: &Path, manifest: &ArchiveManifest) -> Result<PlainArchive>;
    fn verify(&self, plain: &PlainArchive) -> Result<ArchiveManifest>;
    fn seal(&self, plain: &PlainArchive, recipients: &[String]) -> Result<SealedArchive>;  // ciphertext SHA-256 included
    fn open(&self, archive: &Path, identity: Option<&Path>, staging: &Path) -> Result<PlainArchive>;
    fn extract(&self, plain: &PlainArchive, limits: &ExtractLimits, dataset_dir: &Path) -> Result<ArchiveManifest>;
    fn generate_identity(&self, save_to: &Path) -> Result<String>;   // writes the identity file, returns the recipient
}
pub trait Publisher: Send + Sync {                               // wl-backup
    fn publish(&self, archive: &SealedArchive, destination: &Path, run: BackupRunId) -> Result<CopyRecord>;
    fn prune(&self, destination: &Path, current: &CopyRecord, delete: &[CopyRecord]) -> Result<Vec<CopyRecord>>;
        // re-checks `current` (this run's copy) by size and SHA-256 first, else prunes nothing; deletes a
        // candidate only when its name, size and SHA-256 equal the record (OQ-38).
}
pub trait PathPolicy: Send + Sync {                              // wl-platform
    fn check_destination(&self, path: &Path) -> std::result::Result<PathBuf, PathRejection>;
    fn check_identity_location(&self, path: &Path, destinations: &[PathBuf]) -> std::result::Result<PathBuf, PathRejection>;
}
```

`Clock` and `IdSource` are domain traits (§5.1.4). `wl-backend-local` maps `LocalBackend`'s caller to `AccessGate`: GUI and diagnostics = pass-through, CLI/MCP = `wl_authorization::guarded`. Retention selection (`retention::keep_set(copies, now, policy) -> Vec<CopyId>`) and schedule arithmetic are pure functions in `wl-application`. Audit category is a function of the action (`AuditAction::category()`, §5.2), never a caller-supplied field (OQ-31).

Path checks (`PathPolicy`): canonicalize the candidate (or its nearest existing ancestor) and the profile root; reject when either is a prefix of the other, comparing case-insensitively on Windows and on any case-insensitive volume (detected by probing a temporary name); symlinks are resolved by canonicalization; an identity location must also lie outside every destination and must not exist (created with `create_new`, mode 0600).

#### 5.1.4 Domain primitives (`wl-domain`) — FR-01..06

No `f32`/`f64` anywhere in `wl-domain`, `wl-application`, `wl-fixtures`, `wl-persistence` or `wl-backup` production code (enforced by the architecture check, §5.4; test code exempt, OQ-30). Rounding has one mode: **half-up, ties away from zero** (`rust_decimal::RoundingStrategy::MidpointAwayFromZero`; integer paths use the same rule on `i128`).

```rust
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] pub struct CurrencyCode([u8; 3]);   // A-Z only
#[derive(Clone, Copy, PartialEq, Eq, Hash)] pub struct Currency { code: CurrencyCode, scale: u8 }   // scale 0..=4
pub struct CurrencyTable { /* sorted static slice */ }
impl CurrencyTable {
    pub fn builtin() -> &'static CurrencyTable;                 // see list below
    pub fn get(&self, code: &str) -> Result<Currency, DomainError>;   // UnknownCurrency
}
#[derive(Clone, Copy, PartialEq, Eq, Hash)] pub struct Money { currency: Currency, minor: i64 }
impl Money {
    pub fn from_minor(currency: Currency, minor: i64) -> Money;
    pub fn parse(currency: Currency, text: &str) -> Result<Money, DomainError>;  // "-12.30"; more digits than scale = ExcessScale, never rounds
    pub fn minor(self) -> i64;  pub fn currency(self) -> Currency;
    pub fn checked_add(self, other: Money) -> Result<Money, DomainError>;        // CurrencyMismatch | Overflow
    pub fn checked_sub(self, other: Money) -> Result<Money, DomainError>;
    pub fn to_canonical_string(self) -> String;                                // fixed scale, "-0.00" never produced
}
pub struct ExactDecimal(rust_decimal::Decimal);   // private field; canonical text: -?(0|[1-9][0-9]*)(\.[0-9]*[1-9])?
pub struct Rate(ExactDecimal);       // > 0, at most 12 fractional digits [ASSUMED-ARCH]
pub struct Quantity(ExactDecimal);   // any sign, at most 6 fractional digits [ASSUMED-ARCH]
impl ExactDecimal { pub fn parse(text: &str) -> Result<Self, DomainError>; pub fn to_canonical_string(&self) -> String; }
// Rate::parse / Quantity::parse reject exponents, '+', whitespace, locale separators, "-0".

pub fn extend(unit_price: Money, quantity: Quantity) -> Result<Money, DomainError>;   // price x qty, rounded to the price currency scale
pub fn apply_rate(base: Money, rate: Rate) -> Result<Money, DomainError>;            // e.g. tax 0.22; rounded to base scale
pub fn convert(amount: Money, rate: Rate, target: Currency) -> Result<Money, DomainError>;
    // target_major = amount_major x rate, rounded to target.scale; rate = target units per 1 source unit
pub fn cumulative_share(total: Money, part_cumulative: i64, whole: i64, assigned_so_far: Money)
    -> Result<Money, DomainError>;
    // returns round(total.minor x part_cumulative / whole) - assigned_so_far.minor, in i128;
    // requires whole != 0, part_cumulative = 0 or of the same sign as whole, |part_cumulative| <= |whole|,
    // same currency (InvalidShare / CurrencyMismatch). part_cumulative = 0 is valid and returns
    // -assigned_so_far.minor, i.e. 0 when nothing is assigned yet (OQ-28). Shares already issued never change and the
    // share that brings part_cumulative to whole makes the sum exactly total (FR-03).
pub struct TotalsByCurrency(BTreeMap<String, i128>);   // keyed by raw code (unknown codes included); checked add
pub enum DomainError { UnknownCurrency, CurrencyMismatch, Overflow, InvalidDecimal, ExcessScale, InvalidShare, NonPositiveRate, NeedsReview }

// Unknown values (FR-05, OQ-10, OQ-29). RawCode: any stored text, empty and over-long included; no length
// bound, never trimmed or truncated, re-emitted byte-identical; so reading a stored code never fails.
pub trait CodeSet: Sized + Copy { fn parse_code(raw: &str) -> Option<Self>; fn code(self) -> &'static str; }
pub enum Coded<T: CodeSet> { Known(T), Unknown(RawCode) }
impl<T: CodeSet> Coded<T> { pub fn from_stored(raw: &str) -> Self; pub fn needs_review(&self) -> bool;
    pub fn require_known(&self) -> Result<T, DomainError>; }   // Unknown -> NeedsReview -> NEEDS_REVIEW_READ_ONLY
pub enum StoredMoney { Known(Money), UnknownCurrency { raw: RawCode, minor: i64 } }
// Known code sets in M2 (later milestones extend; anything else is Unknown):
//   JobStatus: open, delivered, cancelled · InvoiceStatus: draft, issued, paid, void · FeeKind: bank, card, other  [ASSUMED-ARCH]
// M2 has no record-writing port (OQ-29): NEEDS_REVIEW_READ_ONLY is proven at domain level through
// require_known and FR-06 code changes at schema level; end-to-end write coverage moves to M3.

// Time and identity (FR-04, FR-06)
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)] pub struct UtcTimestamp(i64);   // Unix milliseconds
impl UtcTimestamp { pub fn to_rfc3339(self) -> String /* YYYY-MM-DDTHH:MM:SS.mmmZ */;
    pub fn parse_rfc3339(text: &str) -> Result<Self, DomainError>; pub fn date(self) -> CivilDate;
    pub fn checked_add_millis(self, millis: i64) -> Option<Self>; }
pub struct CivilDate { year: i32, month: u8, day: u8 }   // "YYYY-MM-DD"; iso_week(), month_key() for retention
pub trait Clock: Send + Sync { fn now(&self) -> UtcTimestamp; }
pub struct FixedClock(AtomicI64);                        // set(), advance(); used by tests and fixtures
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)] pub struct RecordId([u8; 16]);   // text: 32 lowercase hex
pub trait IdSource: Send + Sync { fn next_id(&self) -> RecordId; }
pub struct HumanCode(String);                            // "<PREFIX>-<n>", n zero-padded to 6, unbounded above
```

Built-in currency table (scale): AUD 2, BHD 3, CAD 2, CHF 2, CZK 2, DKK 2, EUR 2, GBP 2, HUF 2, JPY 0, KWD 3, NOK 2, PLN 2, SEK 2, USD 2 **[ASSUMED-ARCH; not user-editable in M2]**. JSON forms: money `{"currency":"EUR","amount":"12.30"}`; rates and quantities as canonical strings. Business dates and retention buckets are UTC calendar dates in M2 **[ASSUMED-ARCH]**. Production code takes time only from `Clock` (`SystemClock` in `wl-platform`); `authorization::set_policy` binds `changed_at` from it (the policy table's existing `DEFAULT CURRENT_TIMESTAMP` stays, unused).

#### 5.1.5 Archive format (`wl-backup`) — FR-24..28, FR-34, FR-36

**Files.** Published name `wordledger-<YYYYMMDDTHHMMSSZ>-<run8>.zip.age` (plaintext choice: `.zip`), `run8` = first 8 hex of the run id. Partial name `.wordledger-partial-<run-id>.tmp` in the same destination folder. Encryption: age v1 binary format, X25519 recipients (one in M2), no armor, no passphrase. The identity file is written in `age-keygen` format (`# created:`, `# public key:`, `AGE-SECRET-KEY-1…`) so `age -d -i` / `rage -d -i` read it.

**ZIP layout** (deterministic: entries sorted by path, timestamp 1980-01-01 00:00, Unix mode 0600, Deflate via `zlib-rs`, ZIP64 when needed, UTF-8 names, no directory entries, no links):

```
manifest.json                    format, versions, entry list, summary (below)
SHA256SUMS                       GNU format "<hex>  <path>\n", sorted, covers every entry except itself
README-RECOVERY.txt              short bilingual pointer to docs/recovery (it, en)
database/business.sqlite         Backup-API snapshot (WAL-format header, no -wal needed)
schema/schema.sql                sqlite_schema SQL ordered by (type, name), LF
schema/data-dictionary.json      every table and column: type, nullability, unit, meaning it/en
export/json/<table>.json         {"table":..., "columns":[...], "rows":[{col: "text"|null}]}, rows by primary key
export/csv/<table>.csv           UTF-8, RFC 4180, CRLF, header row; NULL is an empty unquoted field
files/<sha256[0..2]>/<sha256>    managed files
fixtures/fixture-manifest.json   synthetic archives only: the dataset's fixture manifest, byte-identical (OQ-42)
settings/profile-settings.json   language, schedule, retention, recipient (public) - informational, never applied
documents/ templates/ assets/ legacy/   empty in M2; declared "empty" in manifest.sections
```

Every JSON value in exports is a string or `null` (lossless for 64-bit integers and decimals); JSON is authoritative where CSV cannot distinguish NULL from empty text. Never present, and rejected on restore: `access.sqlite`, `profile.sqlite`, any identity, lock or staging file; `fixtures/fixture-manifest.json` when `synthetic` is false (`ForbiddenContent`).

```json
{
  "format": "wordledger-archive",
  "format_version": 1,
  "created_at": "2026-12-12T10:00:00.000Z",
  "app_version": "0.1.0",
  "schema_version": 3,
  "lineage_id": "32 hex",
  "synthetic": false,
  "audit_seq": "1234",
  "entries": [ { "path": "database/business.sqlite", "size": "81920", "sha256": "64 hex" } ],
  "sections": { "documents": "empty", "templates": "empty", "assets": "empty", "legacy": "empty" },
  "summary": {
    "counts": { "client": "20", "job": "200", "invoice": "40", "invoice_line": "160", "payment": "30",
                "allocation": "36", "file": "60", "audit_event": "512" },
    "totals": [ { "column": "invoice.total_minor", "currency": "EUR", "sum_minor": "123456" } ],
    "files": { "count": "60", "bytes": "48211", "digest": "64 hex" },
    "unknown_values": "3"
  },
  "excluded": [ "access.sqlite", "profile.sqlite", "identity" ]
}
```

Keys are emitted in the order shown, `entries` and `totals` sorted, integers as decimal strings, LF line ends, UTF-8 without BOM. `summary.files.digest` = SHA-256 of the sorted lines `"<sha256> <byte_len>\n"`. `totals` covers `job.amount_minor`, `invoice.total_minor`, `invoice.base_total_minor` (by `base_currency`), `invoice_line.amount_minor` (by invoice currency), `payment.amount_minor`, `payment.fee_minor`, `allocation.amount_minor`, `allocation.base_amount_minor` — summed in Rust with `TotalsByCurrency`, never with SQL `SUM`/`TOTAL`.

**Local verification (FR-27, FR-28; C5).** Plaintext ZIP reopened and every entry re-hashed against the manifest → sealed while hashing the ciphertext → per destination: partial written, `fsync`ed, read back and hashed, equal hash required → `std::fs::hard_link(partial, final)` (fails if `final` exists, no overwrite) then remove partial and `fsync` the directory on Unix; where hard links are unsupported (FAT, exFAT, some sync clients) fall back to "final absent → `rename`" under `maintenance.lock` with a run-unique name **[ASSUMED-ARCH accepted race]**. `locally_verified` means exactly this; the UI never calls it a tested restore or a cloud upload.

**Restore validation (FR-34).** Limits **[ASSUMED-ARCH]**: ≤ 2,000,000 entries, ≤ 32 GiB declared plaintext, every entry ≤ its manifest size (reading stops at size + 1 byte), free staging space ≥ declared total + 10 %. No separate compression-ratio limit (OQ-32): every entry's decompressed stream is capped at its declared size (`Oversize`), and declared sizes are bounded by the 32 GiB total and the free-space check, which together bound any decompression bomb. Rejected before any byte of the entry is written: absolute paths, drive letters, `..`, backslashes, empty segments, NUL, names outside the layout above, symlink or device modes, duplicates (also after Unicode NFC and case folding), entries missing from or absent in the manifest, hash mismatch. Then `verify_staged`: `application_id`, `schema_version` equal to `SUPPORTED_SCHEMA` (newer → `SchemaTooNew`; older → `UnsupportedFormatVersion`, because archives start at schema 3, OQ-35), `schema_migration` rows equal to the embedded chain (version, name, sha256) and schema fingerprint equal to the embedded value for that version, so any extra trigger, view, index or table is `IntegrityFailed` (OQ-39), `integrity_check` = `ok`, empty `foreign_key_check`, recomputed `summary` equal to the manifest, files digest equal.

#### 5.1.6 Diagnostics CLI (`wordledger-diagnostics`) — FR-22, FR-23

Never in `scripts/package.sh`, `packaging/windows/wordledger.iss` or the Flatpak manifest (checked by `check_architecture.py`). Profiles are selected only by name through `wl_platform::development_profile_dir` (no arbitrary profile path). The only path arguments are the archive, identity and destination of `backup`/`restore`, which still pass `PathPolicy`.

```
wordledger-diagnostics seed      --profile <name> --size small|medium|large [--seed <u64>=20261212]
wordledger-diagnostics check     --profile <name>
wordledger-diagnostics info      --profile <name>
wordledger-diagnostics benchmark --profile <name> --operation seed|check|backup|restore --size <size> [--seed <u64>]
wordledger-diagnostics backup    --profile <name> --destination <dir> (--recipient <age1...> | --plaintext)
wordledger-diagnostics restore   --profile <name> --archive <file> [--identity <file>] --confirm
```

Output: exactly one JSON object and a newline on stdout, keys in fixed order, integers as strings. Success `{"ok":true,"command":"seed",...}`; failure `{"ok":false,"command":"check","error":"<BackendError code or ORACLE_MISMATCH>","reason":null|"<code>","failures":[{"oracle":"count.job","expected":"200","actual":"199"}]}`. `benchmark` adds `elapsed_ms`, `rows`, `seed`, `size`, `git_sha` (build-time `WORDLEDGER_GIT_SHA`, else `"unknown"`), `toolchain` (channel parsed from `rust-toolchain.toml` at build time), `profile` (debug or release), `os`, `arch`, `cpus` (NFR-06).

| Exit | Meaning |
|---|---|
| 0 | success |
| 1 | internal or unclassified error |
| 2 | invalid arguments (clap) |
| 4 | profile or dataset not found (`DATASET_NOT_INITIALIZED`) |
| 5 | refused: `SYNTHETIC_DATASET_REQUIRED`, `DATASET_NOT_EMPTY`, path rejected |
| 7 | `MAINTENANCE_BUSY` |
| 8 | integrity: archive rejected, damaged, too new, checksum mismatch |
| 20 | `check` found at least one oracle mismatch |

#### 5.1.7 Localization (FR-38, NFR-10)

Catalogs: `locales/wordledger.pot`, `locales/it/LC_MESSAGES/wordledger.po`, `locales/en/LC_MESSAGES/wordledger.po`, embedded with `include_str!` and parsed at startup by `apps/gui/src/i18n/po.rs` (subset: `msgctxt`, `msgid`, `msgid_plural`, `msgstr`, `msgstr[n]`, multi-line strings, C escapes; plural rule `n != 1` for both languages). No new crate and no system `libintl`, so Windows needs nothing extra. Every message has a stable `msgctxt` (e.g. `backup.destination.status.locally_verified`); `msgid` is the English source; named placeholders `{name}`. API: `tr(ctx) -> &str`, `tr_args(ctx, &[("name", value)]) -> String`, `tr_plural(ctx, n, args) -> String`. Missing entry at run time falls back to the English `msgid`; the parity test fails the build on any missing context, empty `msgstr` or differing placeholder set; Linux CI also runs `msgfmt --check` on both files. Existing inline `tr(it, en)` pairs in `apps/gui` move into the catalogs. Language comes from `PreferenceAdmin` (`profile.sqlite`), default Italian, never from the OS locale.

### 5.2 Data model changes

Business store: `application_id = 1464616772` (0x574C4744, "WLGD"), WAL, `synchronous=FULL`, `foreign_keys=ON` on **every** connection including read-only ones, busy timeout 3 s, all tables `STRICT`. No `CHECK` on business code columns (statuses, currencies, fee kinds), so unknown legacy values remain storable (OQ-10). Migration SQL lives in `crates/persistence/migrations/000N_<name>.sql`, embedded with `include_str!`; checksum = SHA-256 of the file bytes with CRLF normalized to LF (also forced by `.gitattributes`).

```
Migration chain: SUPPORTED_SCHEMA = 3. Forward-only; all pending steps in ONE transaction.
  0001_demo            = the M1 schema, byte-for-byte:
                         CREATE TABLE IF NOT EXISTS demo(id INTEGER PRIMARY KEY CHECK(id=1),
                           value INTEGER NOT NULL, revision INTEGER NOT NULL) STRICT;
                         INSERT OR IGNORE INTO demo VALUES (1,0,0);
  0002_ledger_identity + schema_migration, + dataset_info, PRAGMA application_id
  0003_core_audit      + code_series, code_allocation, client, job, invoice, invoice_line,
                         payment, allocation, file, audit_event (+ indexes)
Adoption of an M1 store (user_version = 1, application_id = 0, no ledger): 0002 records v1 with the
checksum of 0001_demo and applied_at NULL; demo row untouched.
Migration: irreversible (forward-only); the verified pre-operation backup is the way back.
Backfill:  no (new tables start empty; dataset_info written by the runner).
Downtime:  the GUI shows V139 "Upgrading"; CLI/MCP receive MAINTENANCE_BUSY meanwhile.
```

**Schema fingerprint (startup check and `verify_staged`, OQ-39):** SHA-256 of the lines `<type>\t<name>\t<tbl_name>\t<sql>\n` for every `sqlite_schema` row ordered by `(type, name)`, NULL `sql` as empty text. The expected value per `SUPPORTED_SCHEMA` is a constant in `wl-persistence`, pinned by a test that builds a fresh schema through the migration chain; a changed migration changes both in the same commit.

```sql
-- 0002_ledger_identity.sql
CREATE TABLE schema_migration(
  version INTEGER PRIMARY KEY CHECK(version >= 1),
  name TEXT NOT NULL,
  sha256 TEXT NOT NULL CHECK(length(sha256) = 64),
  applied_at TEXT                              -- NULL = adopted baseline
) STRICT;
CREATE TABLE dataset_info(
  id INTEGER PRIMARY KEY CHECK(id = 1),
  lineage_id TEXT NOT NULL CHECK(length(lineage_id) = 32),
  synthetic INTEGER NOT NULL CHECK(synthetic IN (0, 1)),
  created_at TEXT NOT NULL,
  created_by_version TEXT NOT NULL
) STRICT;
PRAGMA application_id = 1464616772;

-- 0003_core_audit.sql
CREATE TABLE code_series(series TEXT PRIMARY KEY, prefix TEXT NOT NULL UNIQUE,
  next_value INTEGER NOT NULL CHECK(next_value >= 1)) STRICT;
INSERT INTO code_series VALUES ('client','CL',1),('job','JB',1),('invoice','IV',1),('payment','PM',1);
CREATE TABLE code_allocation(code TEXT PRIMARY KEY,
  series TEXT NOT NULL REFERENCES code_series(series),
  allocated_at TEXT NOT NULL, audit_seq INTEGER NOT NULL) STRICT;   -- never deleted: FR-06
CREATE TABLE client(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  display_name TEXT NOT NULL,
  default_currency TEXT NOT NULL,              -- raw code
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE job(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  client_id TEXT NOT NULL REFERENCES client(id),
  title TEXT NOT NULL,
  status TEXT NOT NULL,                        -- raw code
  currency TEXT NOT NULL,                      -- raw code
  quantity TEXT NOT NULL,                      -- canonical decimal
  unit_price_minor INTEGER NOT NULL,
  amount_minor INTEGER NOT NULL,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE invoice(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),   -- internal code, not a legal number (M4)
  client_id TEXT NOT NULL REFERENCES client(id),
  status TEXT NOT NULL,
  currency TEXT NOT NULL,
  issue_date TEXT NOT NULL,                    -- YYYY-MM-DD
  total_minor INTEGER NOT NULL,
  base_currency TEXT NOT NULL,
  base_total_minor INTEGER NOT NULL,
  fx_rate TEXT,                                -- canonical decimal; NULL when currency = base_currency
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE invoice_line(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  invoice_id TEXT NOT NULL REFERENCES invoice(id),
  line_no INTEGER NOT NULL CHECK(line_no >= 1),
  job_id TEXT REFERENCES job(id),
  description TEXT NOT NULL,
  quantity TEXT NOT NULL,
  unit_price_minor INTEGER NOT NULL,
  amount_minor INTEGER NOT NULL,
  UNIQUE(invoice_id, line_no)) STRICT;
CREATE TABLE payment(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  code TEXT NOT NULL UNIQUE REFERENCES code_allocation(code),
  client_id TEXT NOT NULL REFERENCES client(id),
  currency TEXT NOT NULL,
  amount_minor INTEGER NOT NULL,
  received_on TEXT NOT NULL,                   -- YYYY-MM-DD
  fee_kind TEXT,                               -- raw code
  fee_minor INTEGER,
  created_at TEXT NOT NULL,
  revision INTEGER NOT NULL DEFAULT 0) STRICT;
CREATE TABLE allocation(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  payment_id TEXT NOT NULL REFERENCES payment(id),
  invoice_id TEXT NOT NULL REFERENCES invoice(id),
  currency TEXT NOT NULL,                      -- payment currency
  amount_minor INTEGER NOT NULL,
  base_amount_minor INTEGER NOT NULL,          -- invoice base currency
  created_at TEXT NOT NULL) STRICT;
CREATE TABLE file(
  id TEXT PRIMARY KEY CHECK(length(id) = 32),
  sha256 TEXT NOT NULL CHECK(length(sha256) = 64),   -- content address: files/<sha256[0..2]>/<sha256>
  byte_len INTEGER NOT NULL CHECK(byte_len >= 0),
  media_type TEXT NOT NULL,
  original_name TEXT NOT NULL,
  owner_kind TEXT,                             -- 'invoice' | 'job' (raw)
  owner_id TEXT,
  created_at TEXT NOT NULL) STRICT;
CREATE TABLE audit_event(
  seq INTEGER PRIMARY KEY AUTOINCREMENT,
  occurred_at TEXT NOT NULL,
  actor TEXT NOT NULL,                         -- gui | cli | mcp | diagnostics | system
  category TEXT NOT NULL,                      -- business | maintenance
  action TEXT NOT NULL,                        -- demo.increment, code.allocate, dataset.create, schema.migrate,
                                               -- backup.snapshot, backup.publish, restore.activate, fixture.seed
  subject_kind TEXT, subject_id TEXT,          -- identifiers only, never payloads or secrets
  outcome TEXT NOT NULL,                       -- succeeded | failed | refused
  detail_code TEXT) STRICT;
CREATE INDEX job_client ON job(client_id);
CREATE INDEX invoice_client ON invoice(client_id);
CREATE INDEX payment_client ON payment(client_id);
CREATE INDEX allocation_payment ON allocation(payment_id);
CREATE INDEX allocation_invoice ON allocation(invoice_id);
CREATE INDEX file_owner ON file(owner_kind, owner_id);
```

No workflow invariant (line sums, allocation limits, status transitions) is enforced in M2; fixtures guarantee them and `check` asserts them. Demo: `increment_demo` now also appends a `demo.increment` audit row in the same transaction; value and stored revision semantics are unchanged.

**Audit category (OQ-31)** is derived by `wl-persistence` from the action, never supplied by a caller: `maintenance` = `dataset.create`, `schema.migrate`, `backup.snapshot`, `backup.publish`, `restore.activate`; every other action, including `demo.increment`, `code.allocate` and `fixture.seed`, is `business`. An action missing from the maintenance list therefore counts as a business write, the fail-closed side of OD-11's "no business write since the backup".

**Profile store `profile.sqlite`** (new; owned by `wl-persistence`; `application_id = 1464619090` "WLPR", `user_version = 1`, WAL, STRICT; its own embedded chain, same runner; created by the first profile write: create, adopt, restore activation or a settings write, OQ-34; the `dataset` table is the first-run marker and its rows are never deleted). `CHECK` lists are allowed here because these are internal codes, not legacy business values.

```sql
CREATE TABLE dataset(instance_id TEXT PRIMARY KEY, rel_path TEXT NOT NULL UNIQUE,
  lineage_id TEXT, synthetic INTEGER NOT NULL CHECK(synthetic IN (0,1)),
  origin TEXT NOT NULL CHECK(origin IN ('created','adopted','restored','fixture')),
  state TEXT NOT NULL CHECK(state IN ('active','retained','damaged','legacy')),
  created_at TEXT NOT NULL, activated_at TEXT) STRICT;
CREATE TABLE active_dataset(id INTEGER PRIMARY KEY CHECK(id=1),
  instance_id TEXT NOT NULL REFERENCES dataset(instance_id),
  epoch INTEGER NOT NULL CHECK(epoch BETWEEN 0 AND 1048575)) STRICT;
CREATE TABLE backup_settings(id INTEGER PRIMARY KEY CHECK(id=1),
  encryption TEXT NOT NULL CHECK(encryption IN ('unset','recipient','plaintext')),
  recipient TEXT, plaintext_acknowledged_at TEXT,
  interval_hours INTEGER NOT NULL DEFAULT 24 CHECK(interval_hours BETWEEN 1 AND 168),
  keep_daily INTEGER NOT NULL DEFAULT 14, keep_weekly INTEGER NOT NULL DEFAULT 8,
  keep_monthly INTEGER NOT NULL DEFAULT 12,
  onboarding TEXT NOT NULL CHECK(onboarding IN ('not_started','deferred','configured')),
  language TEXT NOT NULL DEFAULT 'it' CHECK(language IN ('it','en')),
  revision INTEGER NOT NULL) STRICT;
CREATE TABLE backup_destination(id TEXT PRIMARY KEY, label TEXT NOT NULL,
  path TEXT NOT NULL,                          -- canonical, UTF-8 only
  kind TEXT NOT NULL CHECK(kind IN ('local','external','synced')),
  added_at TEXT NOT NULL, removed_at TEXT, revision INTEGER NOT NULL) STRICT;
CREATE UNIQUE INDEX destination_path ON backup_destination(path) WHERE removed_at IS NULL;
CREATE TABLE backup_run(id TEXT PRIMARY KEY,
  trigger TEXT NOT NULL CHECK(trigger IN ('manual','scheduled','startup_overdue','pre_operation')),
  started_at TEXT NOT NULL, finished_at TEXT,
  outcome TEXT NOT NULL CHECK(outcome IN ('running','succeeded','partial','failed')),
  instance_id TEXT NOT NULL, audit_seq INTEGER, plaintext_sha256 TEXT, ciphertext_sha256 TEXT,
  reason_code TEXT) STRICT;
CREATE TABLE backup_copy(run_id TEXT NOT NULL REFERENCES backup_run(id),
  destination_id TEXT NOT NULL REFERENCES backup_destination(id),
  status TEXT NOT NULL CHECK(status IN ('pending','locally_verified','failed','pruned')),
  file_name TEXT NOT NULL, bytes INTEGER, sha256 TEXT, verified_at TEXT, reason_code TEXT,
  PRIMARY KEY(run_id, destination_id)) STRICT;
CREATE TABLE protection_snapshot(id TEXT PRIMARY KEY, rel_path TEXT NOT NULL, operation TEXT NOT NULL,
  instance_id TEXT NOT NULL, schema_version INTEGER NOT NULL, sha256 TEXT NOT NULL,
  audit_seq INTEGER, created_at TEXT NOT NULL) STRICT;   -- newest 3 kept [ASSUMED-ARCH]
CREATE TABLE staged_restore(id TEXT PRIMARY KEY, created_at TEXT NOT NULL, manifest_sha256 TEXT NOT NULL,
  schema_version INTEGER NOT NULL, synthetic INTEGER NOT NULL,
  staged_db_sha256 TEXT,                       -- set at the end of stage_restore, re-checked by activation (OQ-40)
  state TEXT NOT NULL CHECK(state IN ('verified','activated','discarded','failed'))) STRICT;
CREATE TABLE maintenance_log(seq INTEGER PRIMARY KEY AUTOINCREMENT, occurred_at TEXT NOT NULL,
  operation TEXT NOT NULL, outcome TEXT NOT NULL, instance_id TEXT, detail_code TEXT) STRICT;
```

Removing a destination sets `removed_at`; its copy history stays, and no further publication or pruning happens there. Retention never deletes the newest `locally_verified` copy of a destination and never runs for a destination whose copy failed in the current run. Before pruning a destination, `Publisher::prune` re-reads this run's copy there and requires its size and SHA-256 to equal the record, else nothing is pruned there; it deletes a candidate only when the file's name, size and SHA-256 equal its record, and marks a recorded file found absent or changed `failed` with `reason_code = 'MISSING_OR_CHANGED'` (never deleting it). An externally removed or altered file can therefore never lead to deleting the last real copy (OQ-38). Retention values are read-only in M2: defaults 14/8/12, no setter; V85 retention choices are deferred (OQ-37).

### 5.3 Events / Messages (if applicable)

No events or queues. Long operations report through `ProgressSink::stage` (synchronous callback on the long-job thread; the GUI forwards it over a channel and calls `request_repaint`). Each GUI job carries a generation number; a completion with an older generation is discarded (canon C48). Scheduling: the GUI checks `BackupOverview.next_due_at` every 60 s; a run that fails or finds the lock busy is retried after 1 h **[ASSUMED-ARCH]** and counted in `missed_runs` until one succeeds. C59 Retry starts a new full `run_backup(Manual)` to every active destination; M2 has no single-destination retry (OQ-37).

### 5.4 Dependencies and architecture rules (EV-C2)

New third-party dependencies (versions checked on index.crates.io on 2026-12-12; every MSRV ≤ 1.100.0; all pure Rust except the existing bundled SQLite, so the `cargo-xwin` MSVC cross-build needs no new system library):

| Crate | Exact pin | Features | Used by | MSRV | Note |
|---|---|---|---|---|---|
| `rust_decimal` | `=1.43.0` | `default-features = false`, `std` | domain | 1.67.1 | already in `Cargo.lock` transitively; no serde or float features |
| `sha2` | `=0.11.3` | default | persistence, backup, fixtures | 1.88 | already in `Cargo.lock` |
| `age` | `=0.13.0` | `default-features = false` | backup | 1.87 | new; pulls `i18n-embed`, `rust-embed`, `x25519-dalek`, `ml-kem`; licence and advisory review in tranche (c) |
| `zip` | `=9.9.0` | `default-features = false`, `deflate-flate2-zlib-rs` | backup | 1.89 | new; no AES, bzip2, lzma, zstd, time features |
| `csv` | `=1.4.0` | default | persistence | 1.73 | already in `Cargo.lock` |
| `getrandom` | `=0.4.3` | default | platform (`RandomIdSource`) | 1.85 | already in `Cargo.lock` |
| `proptest` | `=1.12.0` | dev only, `default-features = false`, `std` | domain tests | 1.88 | new; NFR-04 |
| `rusqlite` | `=0.43.0` (existing) | **add** `backup` | persistence | 1.89 | FR-15 |

Flatpak builds with the SDK's Rust, not the pinned toolchain: its version must be ≥ 1.89 (`zip`, `rusqlite`); confirm when vendoring. No crate is added for time zones, UUIDs, RNG streams, gettext or file dialogs (in-house SplitMix64, hex ids, `.po` parser; paths are typed into a text field in M2, CANON GAP EC-27).

`EXPECTED_INTERNAL` (production edges; dev-dependencies excluded as today):

| Package | Internal edges |
|---|---|
| `wordledger`, `wordledger-cli`, `wordledger-mcp`, `wordledger-diagnostics` | `wl-backend-api`, `wl-backend-local` |
| `wordledger-render-worker` | `wl-documents` (unchanged) |
| `wl-domain` | — |
| `wl-backend-api` | `wl-domain` |
| `wl-application` | `wl-backend-api`, `wl-domain` |
| `wl-authorization` | `wl-backend-api`, `wl-domain` (unchanged) |
| `wl-persistence`, `wl-backup`, `wl-platform` | `wl-application`, `wl-backend-api`, `wl-domain` |
| `wl-fixtures` | `wl-domain` |
| `wl-backend-local` | `wl-application`, `wl-authorization`, `wl-backend-api`, `wl-backup`, `wl-domain`, `wl-fixtures`, `wl-persistence`, `wl-platform` |
| `wl-migration`, `wl-design-system`, `wl-documents` | — (unchanged) |

Third-party **allowlist** (direct, non-dev): `wl-domain` {serde, rust_decimal}; `wl-backend-api` {serde, thiserror}; `wl-application` {} ; `wl-fixtures` {sha2, serde, serde_json}; `wl-persistence` {rusqlite, sha2, csv, serde, serde_json}; `wl-backup` {age, zip, sha2, serde, serde_json}; `wl-platform` {directories, getrandom}; `wordledger-diagnostics` {clap, serde_json}; other packages keep today's set. **Transitive ban** (resolved graph from `cargo metadata --locked --format-version 1` without `--no-deps`, normal edges, target-independent) for the closures of `wl-domain`, `wl-backend-api`, `wl-application`, `wl-fixtures`: `rusqlite`, `libsqlite3-sys`, `eframe`, `egui`, `winit`, `wgpu`, `rmcp`, `tokio`, `clap`, `directories`, `zip`, `age`, `typst`. SQLite owners stay {`wl-authorization`, `wl-persistence`}. Source rules: no `SystemTime::now` outside `crates/platform`; no `CURRENT_TIMESTAMP` outside the existing `crates/authorization` DDL; no `f32`/`f64` tokens in `crates/domain`, `crates/application`, `crates/fixtures`, `crates/persistence`, `crates/backup`; `wordledger-diagnostics` absent from the three package lists. `tests/test_check_architecture.py` (stdlib `unittest`, run in CI on both OSes) feeds synthetic metadata with one forbidden internal edge, one non-allowlisted direct dependency and one transitive banned crate, and expects each to fail. **Source rules apply to production code only (OQ-30):** files under any `tests/`, `benches/` or `examples/` directory, a file declared `#[cfg(test)] mod name;` (skipped whole), and inline `#[cfg(test)] mod name { … }` blocks (removed by brace matching after blanking comments, string, raw-string and char literals) are exempt, as are dev-dependencies; existing test helpers in `wl-persistence` and `wl-authorization` therefore pass unchanged. The self-test adds a `SystemTime::now` inside an inline test module (passes) and the same call in a function after that module (fails).

### 5.5 Fixture generator determinism (`wl-fixtures`) — FR-21, NFR-03

- **RNG:** SplitMix64 (64-bit, wrapping arithmetic only). One independent stream per entity kind: `stream(seed, tag) = SplitMix64(seed ^ fnv1a64(tag))`, so adding a kind never shifts another. Choices use integer ranges (`next_u64() % n` with rejection sampling) and per-mille weights; no floats.
- **Clock and ids:** `FixedClock` starting 2025-01-01T00:00:00.000Z advanced by stream-derived offsets; ids from the `"id"` stream; codes allocated in generation order. `lineage_id` derives from the seed and size.
- **Sizes** (fixed; OQ-14):

| Size | Clients | Jobs | Invoices | Invoice lines | Payments | Allocations | Files |
|---|---|---|---|---|---|---|---|
| small | 20 | 200 | 40 | 160 | 30 | 36 | 60 |
| medium | 500 | 10,000 | 2,000 | 8,000 | 1,500 | 1,800 | 3,000 |
| large | 2,000 | 100,000 | 20,000 | 80,000 | 15,000 | 18,000 | 30,000 |

- **Content:** client currencies EUR 70 %, USD 15 %, GBP 8 %, CHF 5 %, JPY 2 % (scale 0); one KWD client (scale 3); at least one cross-currency invoice whose partial allocations exercise `cumulative_share`; one unknown value per 1,000 jobs (minimum 3 per size) spread over status, currency and fee kind (raw codes `LEGACY_STATUS_7`, `ZZQ`, `wire_legacy`); Italian accents, German, Greek and CJK in names and file names. Files: one minimal valid PDF 1.4 per invoice (hand-assembled, byte offsets computed) and one UTF-8 text note per 10 jobs; contents depend only on the stream.
- **Manifest** `fixture-manifest.json`: `{"format":"wordledger-fixture-manifest","format_version":1,"generator_version":1,"size","seed","schema_version":3,"lineage_id","counts","totals","files","unknown_values","known_values":[{"entity","code","field","value"}]}` with the same serialization rules as the archive manifest; its `counts` cover generated business rows and files only, never `audit_event` (OQ-42) (fixed key order, sorted arrays, integers as strings, LF, no BOM). It is computable without SQLite, so a `wl-fixtures` unit test compares the SHA-256 of all three manifests with `tests/fixtures/expected-manifests.json` on Linux and Windows (NFR-03). A change to the generator bumps `generator_version` and that file in the same commit.
- **Load:** `seed` creates a synthetic dataset (or uses an active synthetic one with zero business rows, else `DATASET_NOT_EMPTY`), inserts everything in one transaction in generation order, writes files content-addressed, then writes the manifest.

---

## 6. Edge Cases, Spec Impact & Help Impact

<!-- OWNER: sp-architect for all three subsections (§6.1, §6.2, §6.3).
     sp-qa MUST cover §6.1 with tests in §7.1/§7.2 but MUST NOT modify §6.2 or §6.3.
     §6.2 is conditional — see spec-impact-trigger.md for inclusion rules.
     §6.3 is conditional — see help-impact-trigger.md for inclusion rules. -->

### 6.1 Edge Cases

UI states use canon view and state names (e.g. `V139 · Newer schema`, `V70 · verification failed`, `C59 · failed`). "Unchanged" below means the main database file, its `-wal` and `files/` are byte-identical before and after.

**Empty states**

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-01 | Fresh profile: no `profile.sqlite`, no legacy file | `NotInitialized`. GUI shows the create-dataset confirmation; nothing is created until confirmed. CLI/MCP: `DATASET_NOT_INITIALIZED` (exit 4), no file created. <!-- CANON GAP: no canon view for the explicit "create a new dataset" confirmation (FR-10, FR-19). --> |
| EC-02 | `profile.sqlite` exists, active dataset directory or file missing | `Damaged(Missing)`, never `NotInitialized`; nothing is recreated; `V139 · Integrity check failed (damaged)`. |
| EC-03 | Zero-length `business.sqlite`, possibly with a leftover `-wal` | `Damaged(Truncated)`; the file and the `-wal` are never opened read-write, so SQLite cannot discard the WAL. |
| EC-04 | Backup requested with no destination, or encryption `Unset` | Manual backup disabled with the reason; scheduler does not run; `C88` warning persists; `BackupHealth::NotConfigured`. Pre-operation backups use a protection snapshot (FR-13). |
| EC-05 | Archive with empty documents, templates, assets and legacy sections | Declared `"empty"` in `manifest.sections`; restore accepts; an undeclared section with content is `UnlistedEntry`. |
| EC-06 | Restore into a profile with no active dataset | No pre-operation backup needed (V126 first-empty rule); activation creates `profile.sqlite` if absent (it may already hold settings, OQ-34) and registers the instance at epoch 0. |
| EC-07 | `seed` into a profile whose active dataset has business rows, or is not synthetic | `DATASET_NOT_EMPTY` or `SYNTHETIC_DATASET_REQUIRED`, exit 5, unchanged. |
| EC-08 | Retention at a destination with zero or one verified copy | Nothing is pruned. |

**Error states**

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-09 | Foreign SQLite file (other `application_id`, or `user_version` 0 with tables) in the active slot | `DATASET_FOREIGN`; no table added, file unchanged; GUI `V139 · Integrity check failed (damaged)` with reason "not a WordLedger database". |
| EC-10 | Newer schema (`user_version` 4) | `SCHEMA_TOO_NEW` everywhere (CLI exit 8); `V139 · Newer schema` with both versions; no restore offer, no read-only browsing. |
| EC-11 | Ledger checksum differs (edited migration or tampered ledger) | `SCHEMA_CHECKSUM_MISMATCH`; writes refused; never "repaired". |
| EC-12 | A migration step fails (fault hook or SQL error) | Transaction rolled back; `user_version` unchanged; protection snapshot kept; `V139 · Upgrade failed, rollback confirmed` only after re-inspection proves it, else `· state not confirmed`. |
| EC-13 | Process killed during migration | SQLite rolls back on next open; state `UpgradeRequired` again; the earlier protection snapshot is listed. |
| EC-14 | Disk full during snapshot, export, staging or a copy | `DISK_FULL`; staging deleted; active data unchanged; the affected copy is `C59 · failed(DiskFull)`, other destinations continue. |
| EC-15 | Permission denied on one destination | That copy `failed(PermissionDenied)` with Retry, which starts a new full run (OQ-37); others verified; earlier copies untouched (FR-27). |
| EC-16 | External drive unplugged at the scheduled time | `failed(DestinationMissing)`; `missed_runs` +1; retried after 1 h; never silently skipped. |
| EC-17 | Recipient missing or unparseable at run time | Run fails `RECIPIENT_INVALID` before any publication; no plaintext is ever written (`V124 · destination set but identity missing`). |
| EC-18 | Wrong, unreadable or missing identity file for an encrypted archive | `ARCHIVE_REJECTED(DecryptionFailed or IdentityUnreadable)`; staging deleted; `V70 · verification failed`, archive kept, identity chooser focused. <!-- CANON GAP: C92 "Recovery secret input" assumes a passphrase; owner decision (OQ-06) replaces it with an identity-file field. --> |
| EC-19 | Hostile entries: `../`, absolute, drive letter, backslash, symlink, duplicate (incl. NFC/case-fold), unlisted, oversize, a high-ratio entry whose stream exceeds its declared size | Rejected before that entry writes any byte; nothing outside `staging/<id>` changes; staging deleted. The declared-size cap (`Oversize`) replaces a ratio limit (OQ-32). |
| EC-20 | Truncated ciphertext or ZIP (no central directory) | `ARCHIVE_REJECTED(Truncated)` (age authentication or ZIP parse failure). |
| EC-21 | Archive carrying `access.sqlite`, `profile.sqlite`, an identity or settings meant to be applied | `ARCHIVE_REJECTED(ForbiddenContent)`; policy and destination settings stay byte-identical (FR-35). |
| EC-22 | Damaged database, no usable backup (OD-11) | Writes refused in every interface; copy-aside offered (a failed copy-aside is reported and changes nothing); manual `sqlite3 .recover` instructions shown; "Create new dataset" only after a second explicit confirmation; damaged files retained. <!-- CANON GAP: V139 "Integrity check failed" lists only Close / Restore / Copy diagnostics; the owner decision adds Copy aside, Show manual recovery and Create new dataset. --> |
| EC-23 | Damaged database, verified archive exists | Copy-aside runs first, then V70; the confirmation states that writes after the archive are lost (OQ-08). |
| EC-24 | A foreign file already has the final archive name | No overwrite; `failed(NameCollision)`; partial removed. |
| EC-25 | Kill during publication | Partial file never counted; next startup deletes partials recorded `pending` and marks them `failed(Interrupted)`. |
| EC-26 | Kill during activation before the `profile.sqlite` commit | Old dataset still active; unregistered directory moved to `quarantine/orphan-<id>`; staged restore `failed`. After the commit: the new dataset is active and complete. |
| EC-27 | Identity or destination path inside the profile, containing it, via symlink, case variant, inside a destination, or an existing file | `IDENTITY_LOCATION_REJECTED` / `DESTINATION_REJECTED` with the reason as a localized field error (V85); nothing written or overwritten. <!-- CANON GAP: V124/V85 assume a folder or file chooser; M2 uses a plain path text field (no portal, no new dependency) until M6. --> |
| EC-28 | Money overflow, unknown currency in arithmetic, rate ≤ 0, excess scale | Typed `DomainError` → `ARITHMETIC_OVERFLOW`, `UNKNOWN_CURRENCY`, `INVALID_VALUE`; no partial write. |
| EC-29 | Records holding unknown status, currency or fee kind | Round-trip byte-identical through migration, backup, export and restore; counted in `unknown_values`; any write that sets such a field → `NEEDS_REVIEW_READ_ONLY`. |
| EC-30 | System clock set backwards | Scheduler treats `now < last_run` as due at `last_run + interval` (no burst); retention never deletes the newest verified copy whatever the dates. |
| EC-31 | Plaintext chosen explicitly | Warning confirmed first (`V124` encryption-off text); archive published as `.zip`; health and C59 rows show "not encrypted"; the choice never activates as a fallback after an encryption error. |
| EC-32 | Archive declaring `schema_version` below 3 (none can exist: archives start at schema 3) | `ARCHIVE_REJECTED(UnsupportedFormatVersion)`; staging deleted; active data unchanged. Staging migration arrives with the first schema above 3 (OQ-35). |
| EC-43 | `profile.sqlite` deleted while `datasets/` still holds instances, or `profile.sqlite` corrupt or foreign | `Damaged(RegistryDamaged)`; startup cleanup leaves dataset directories alone; V139 offers Close, Copy aside, Show manual recovery; create and restore refused with `DATASET_DAMAGED`; nothing deleted (OQ-41). |
| EC-44 | Registered active instance whose `business.sqlite` is missing | `Damaged(Missing)`; copy-aside copies what exists, lists absent files as `"missing"` in `copy.json` and completes, after which restore or create is allowed (OQ-41). |
| EC-45 | A kept or current copy is removed or altered outside WordLedger before pruning | If this run's copy fails its size/SHA-256 re-check, nothing is pruned there; a recorded file found absent or changed is marked `failed(MISSING_OR_CHANGED)` and never deleted (OQ-38). |
| EC-46 | Language or a destination set on a fresh profile, or from V126 before legacy adoption | `profile.sqlite` is created with no dataset row; state stays `NotInitialized` or `UpgradeRequired{legacy_layout}` (OQ-34). |
| EC-47 | Staged restore archive tampered between staging and activation, including the staged database | Activation re-hash against `staged_db_sha256` and the manifest files digest fails before any write; `ARCHIVE_REJECTED(HashMismatch)`; staged restore `failed`; active data unchanged (OQ-40). |

**Concurrency**

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-33 | CLI or MCP write while the GUI migrates, activates or creates | `MAINTENANCE_BUSY` within 2 s (CLI exit 7); the MCP session stays open because the monitor exits only on `ACCESS_DENIED`. <!-- CANON GAP: no canon message names the lock holder (OQ-09); the busy text is generic. --> |
| EC-34 | Two maintenance operations at once (GUI backup and diagnostics, or two GUI windows) | The second gets `MAINTENANCE_BUSY`; the first is unaffected. |
| EC-35 | Restrictive policy change during a large-fixture backup | Commits within 3 s (backup never holds the policy guard); the next CLI/MCP call is denied. |
| EC-36 | Client writes with a revision read before a restore | `REVISION_CONFLICT` (epoch changed), even when the stored revision numbers coincide. |
| EC-37 | Scheduled backup fires while a staged restore awaits review | No maintenance or dataset lock is held during review (only `review.lock`), so the backup runs on the current active dataset; activation still re-verifies staging and takes its own pre-operation backup. Startup cleanup in a second process skips that staging because the reviewer holds `review.lock` (OQ-36). |
| EC-38 | Two GUI processes confirm "create dataset" on a fresh profile | Exclusive locks serialize them; the second re-inspects inside the lock, finds `Ready` and creates nothing. |
| EC-39 | GUI closed during a backup | Cancellation honoured before the final link of each copy; staging deleted; an in-flight partial follows EC-25. Close during `Migrating` or `Activating` waits, with the `V139 · Upgrading` explanation. |
| EC-40 | Kill immediately after an acknowledged write | The write is present on restart (WAL, `synchronous=FULL`); covered by the ≥100-iteration suite (NFR-01). |
| EC-41 | Windows: another process has the old dataset open during activation | Impossible under exclusive `dataset.lock`; activation never renames or deletes the old dataset, so open handles cannot make it fail. |
| EC-42 | Snapshot while ordinary writes continue | Backup API copies a consistent read snapshot under shared `dataset.lock`; writers proceed; the snapshot's `audit_seq` marks the cut. |

---

## 7. Test Strategy

<!-- Section 7.3 is initially written by sp-pm.
     Sections 7.1 and 7.2 are written by sp-qa.
     sp-qa enriches 7.3 but does not remove existing tests. -->

### 7.1 Unit tests

<!-- OWNER: sp-qa. Which units need new tests? What behaviour must be covered? -->

Conventions for 7.1 and 7.2: letters **(a)/(b)/(c)** are the delivery tranche whose green gate the test joins; bracketed tags name the covered requirement, edge case or regression (REG, listed in 7.2). Clocks are `FixedClock`, ids a sequential test `IdSource`, data synthetic, identities generated at run time. "Unchanged" has the §6.1 meaning. Where a test depends on an unsettled point it names the §8 entry; the expectation written here holds until the owner or architect changes it.

**Tranche (a): domain, ports, lock, inspection, migration**

- [ ] `wl-domain::CurrencyTable` — every built-in code returns the §5.1.4 scale (JPY 0, EUR 2, KWD 3; 16 entries, sorted, unique); `"XXX"`, `"eur"`, `""`, `"EURO"` return `UnknownCurrency`. [FR-01]
- [ ] `wl-domain::Money` — parse/format round trip for scales 0, 2, 3 including negatives and `i64::MIN`/`i64::MAX`; `"12.345"` EUR and `"1.0"` JPY are `ExcessScale`; `"1,00"`, `"1e3"`, `" 1"`, `"+1"`, `""` are `InvalidDecimal`; values beyond `i64` and `MAX + 1`, `MIN - 1` are `Overflow`; EUR + USD is `CurrencyMismatch`; `"-0.00"` is never produced. [FR-01, EC-28]
- [ ] `wl-domain::ExactDecimal/Rate/Quantity` — canonical strings round-trip unchanged; exponent, `+`, whitespace, comma, `NaN`, `inf`, `-0` are rejected; `Rate` rejects `0`, negatives (`NonPositiveRate`) and a 13th fractional digit but accepts 12; `Quantity` accepts negatives and 6 fractional digits, rejects 7; a 29-or-more significant digit input is rejected, never silently rounded (use an exact parser, not `Decimal::from_str` rounding); serde emits and accepts strings only, a JSON number is rejected. [FR-02]
- [ ] `wl-domain::extend/apply_rate/convert` — `+1.005 → +1.01`, `-1.005 → -1.01`; EUR→JPY rounds to scale 0 and EUR→KWD to scale 3; tax `0.22` on `10.02` gives `2.20`; an `i128` intermediate that does not fit `i64` is `Overflow`, not a wrap or panic. [FR-03, EC-28]
- [ ] `wl-domain::convert` against `tests/fixtures/financial/fx.json` — USD 1000.00 gives `920.00` at 0.92 and `950.00` at 0.95, difference `+30.00`; the test fails if the file or a key is missing (first consumer of this fixture). [FR-03]
- [ ] `wl-domain::cumulative_share` — table cases: thirds of `100.00` give `33.33, 33.34, 33.33`; negative totals mirror positive; `whole = 0`, `|part| > |whole|`, opposite signs are `InvalidShare`; a different currency is `CurrencyMismatch`; `total = i64::MAX` does not overflow the `i128` path; `part_cumulative = 0` is valid and returns `-assigned_so_far` (0 when nothing is assigned), and a zero part with a non-zero `whole` of either sign is accepted (OQ-28). [FR-03]
- [ ] `proptest` money properties, ≥10,000 cases each — (1) parse∘format is identity; (2) checked add/sub agree with `i128` or return `Overflow`; (3) shares over any non-decreasing cumulative sequence ending at `whole` sum exactly to `total` and earlier shares are unchanged by later calls; (4) conversion rounding error is ≤ half a minor unit and symmetric under negation; (5) no input panics any parser. The configured case count is asserted in code. [FR-01, FR-02, FR-03, NFR-04]
- [ ] `wl-domain::Coded<T>/RawCode/StoredMoney` — every known code maps to `Known` and back; `legacy-x`, `Open` (case), `" open"` stay `Unknown` byte-identical with `needs_review()`; empty, 1-, 256- and 257-byte raw codes are all held as `Unknown` byte-identical and `require_known` on any `Unknown` returns `NeedsReview` (OQ-29); an unknown currency keeps raw code and minor units. [FR-05, EC-29]
- [ ] `wl-domain::TotalsByCurrency` — sums per raw code including unknown codes, deterministic order; overflow of one currency is an error and leaves the others correct. [FR-01, FR-05]
- [ ] `wl-domain::UtcTimestamp/CivilDate/FixedClock` — RFC 3339 millisecond round trip; rejects offsets other than `Z`, invalid dates and missing fields; ISO week and month keys across year ends (2024-12-30 is 2025-W01) and leap day; `checked_add_millis` returns `None` on overflow; `set` backwards is observable. [FR-04, EC-30]
- [ ] `wl-domain::RecordId/HumanCode` — 32 lowercase hex round trip, other forms rejected; codes pad to 6 digits and grow past `999999` without truncation. [FR-06]
- [ ] `wl-platform::SystemClock/RandomIdSource` — ids are distinct across 10,000 draws; the clock adapter returns a value parseable as `UtcTimestamp`; an entropy failure yields a typed error or abort, never a constant id. [FR-04, FR-06]
- [ ] `wl-authorization::set_policy` — with `FixedClock`, `policy_history.changed_at` equals the fixed RFC 3339 value (not SQLite time); a refused change writes no history row; existing version-1 policy stores still open. [FR-04, REG-10]
- [ ] `wl-backend-api::BackendError` — exhaustive table of every variant: `code()`, `reason_code()`, `Display == code`, codes unique, no payload contains a path or row value; enum stays `Copy`. [FR-12, FR-14]
- [ ] `wl-application::DemoService` over a fake `BusinessStore`/`ProfileLock`/`AccessGate` — records the order lock → gate → begin → update → audit → commit → release; stale revision is `Conflict` without commit; a failure after the first write commits nothing and drops the lock (next acquire succeeds); a denied gate never opens a transaction; `Busy` from the lock is returned unchanged. [FR-07, REG-6]
- [ ] `wl-application` revision encoding — `(epoch << 32) | stored`: epoch 0 equals the stored value; epoch 1048575 with stored `2^32 - 1` is below `2^53`; a stored revision reaching `2^32` is refused; a revision from another epoch with equal low bits is `Conflict`. [FR-35, EC-36]
- [ ] `wl-application::DatasetService` — with fakes: `create_dataset` re-inspects inside the lock and creates only from `NotInitialized` or `Damaged` with a completed copy-aside; `upgrade_dataset` calls the pre-operation backup before `migrate`, and a backup failure yields `PreOperationBackupFailed` with zero `migrate` calls; `TooNew`/`Foreign` are refused with no port write. [FR-10, FR-13, EC-38]
- [ ] `wl-platform::ProfileLock` — shared+shared succeeds, shared+exclusive and exclusive+exclusive return `Busy` after about 2 s (never more than 5 s); drop releases; a second handle in the same process conflicts; an unwritable lock directory is `PermissionDenied`, not `Busy`. [FR-14, NFR-07, EC-34]
- [ ] `wl-platform::ProfileLayout` — paths match §4.3; directories are 0700 and files 0600 on Unix under `umask 000` and on pre-existing broader directories (restricted on open); failure to restrict is a typed error; instance ids cannot escape `datasets/`. [FR-20, REG-8]
- [ ] `wl-persistence` inspection classifier — one case each: absent, legacy v1, missing file, zero length, bad header, foreign `application_id`, `application_id 0` with wrong shape, non-WAL, newer, older, ledger checksum mismatch, `quick_check` failure, schema fingerprint mismatch, permission denied, `profile.sqlite` with no dataset row (`NotInitialized`), `profile.sqlite` absent with a non-empty `datasets/` and `profile.sqlite` corrupt or foreign (`RegistryDamaged`); each returns the §4.3 state and leaves the main file unchanged. [FR-09, FR-12, EC-43, EC-46, EC-01, EC-02, EC-03, EC-09, EC-10, EC-11]
- [ ] `wl-persistence` migration chain — versions are contiguous 1..3; checksums are stable under CRLF→LF and change on any other byte; `0001_demo` equals the M1 SQL text held in `tests/fixtures/schema/m1.sql`; a failing statement injected into step 3 leaves `user_version`, `application_id` and `sqlite_schema` as before. [FR-11, EC-12]
- [ ] `wl-persistence` connection setup — every connection, read-only ones included, reports `foreign_keys=1`, busy timeout 3 s and (writers) `synchronous=FULL`. [FR-11, FR-16, REG-5]
- [ ] `wl-persistence` error mapping — `SQLITE_FULL`/`ENOSPC` → `DiskFull`, permission → `PermissionDenied`, `SQLITE_BUSY` → `Busy`, `CORRUPT`/`NOTADB` → `DatasetDamaged`, anything else → `Storage`; the sanitized diagnostic holds kind and extended code, no path or SQL. [FR-18, EC-14]
- [ ] `tests/test_check_architecture.py` — stdlib `unittest` feeding synthetic metadata: forbidden internal edge (`wl-application → wl-persistence`), non-allowlisted direct dependency (`egui` in `wl-domain`), transitive banned crate two hops away, unreviewed member, `SystemTime::now` outside platform, `f64` in domain, `CURRENT_TIMESTAMP` outside the authorization DDL, diagnostics named in a package list; each fails naming crate and dependency; the clean document passes; `SystemTime::now` in a `tests/` file, an out-of-line `#[cfg(test)] mod` file and an inline `#[cfg(test)] mod` block passes, the same call in a function after the inline test module fails, and `f64` in `crates/persistence` or `crates/backup` production code fails (OQ-30). [FR-08, FR-04, NFR-04, REG-7]

**Tranche (b): records, audit, fixtures, diagnostics**

- [ ] `wl-persistence::allocate_code` — sequential per series with prefixes CL/JB/IV/PM; a rolled-back transaction may reuse its uncommitted code, a committed code is never reissued even after its record row is deleted; unknown series and a duplicate `code_allocation` insert fail; 2 threads × 500 allocations yield 1,000 distinct codes. [FR-06]
- [ ] `wl-persistence` core schema — the seven tables plus `audit_event` exist and are STRICT; a dangling `client_id`, `invoice_id`, `payment_id` or `job_id`, a duplicate `(invoice_id, line_no)` and a wrong-length id are rejected; unknown status, currency and fee kind are accepted; no CHECK or trigger enforces a workflow rule; changing a record code in a test transaction to another allocated code leaves `id` and references unchanged. [FR-05, FR-06, FR-16]
- [ ] `wl-persistence::append_audit` — fields, clock time and actor are stored; `seq` never reused after delete; category is derived from the action: `business` for `demo.increment`, `code.allocate`, `fixture.seed` and any action outside the maintenance list, `maintenance` for `dataset.create`, `schema.migrate`, `backup.snapshot`, `backup.publish`, `restore.activate`; a caller cannot set it (OQ-31); a distinctive business string placed in client, job and file names never appears in any audit column. [FR-17]
- [ ] `wl-persistence::summary/known_value` — exact counts and per-currency totals over rows that include unknown currencies and values near `i64::MAX` (summed in Rust; a source check rejects SQL `SUM(`/`TOTAL(` in the crate); missing probe returns `None`. [FR-16, FR-21]
- [ ] `wl-persistence::bulk_load` — accepts only an empty synthetic dataset, else `DatasetNotEmpty` or `SyntheticRequired`; a failing row at the end rolls back everything. [FR-21, FR-23, EC-07]
- [ ] `wl-fixtures` generator — SplitMix64 matches published reference vectors for seed 0; rejection sampling stays in range; small, medium and large counts equal the §5.5 table; currency mix, one KWD client, a partially allocated cross-currency invoice and unknown values (3, 10, 100) are present; names include Italian, German, Greek and CJK; every PDF has correct xref offsets; line sums and allocation limits hold. [FR-21]
- [ ] `wl-fixtures` determinism — SHA-256 of all three manifests equals `tests/fixtures/expected-manifests.json`; seed 1 differs; a second run is byte-identical; no BOM or CR. Runs on Linux and Windows. [FR-21, NFR-03]
- [ ] `apps/diagnostics` argument parsing and output — each of the 6 commands emits one JSON object plus newline with fixed key order and string integers; exit codes follow §5.1.6 for every `BackendError`; unknown command, missing `--confirm`, both or neither of `--recipient`/`--plaintext`, and `--profile ../x` are refused (exit 2 or 5) without creating anything. [FR-22, FR-23]

**Tranche (c): archive, publication, retention, schedule, GUI**

- [ ] `wl-backup::ArchiveCodec::build/verify` — two builds of the same input are byte-identical (sorted entries, fixed timestamp and mode, no directory entries); manifest key order, string integers and `files.digest` follow §5.1.5; `SHA256SUMS` covers every entry but itself; empty sections are declared; a changed, missing or extra staged file fails verification. [FR-24, EC-05]
- [ ] `wl-backup` exports — JSON values are strings or `null`; CSV is UTF-8, CRLF, RFC 4180; NULL differs from empty string in JSON; commas, quotes, newlines, `=1+1` and `9223372036854775807` survive verbatim; the data dictionary lists every column of the live schema with it and en text (a new undocumented column fails the test). [FR-24, FR-05]
- [ ] `wl-backup::seal/open/generate_identity` — round trip with the matching identity; wrong identity → `DecryptionFailed`; unreadable or malformed identity → `IdentityUnreadable`; a passphrase-encrypted file is rejected without prompting; output is binary age v1; the identity file has the `age-keygen` shape, mode 0600, `create_new`, and an existing file or dangling symlink is not written through; a private key or garbage as recipient is `RecipientInvalid` and is not echoed. [FR-25, FR-26, EC-17, EC-18, EC-27]
- [ ] `wl-backup::extract` hostile entries (archives crafted in the test) — `../`, absolute, drive letter, backslash, empty segment, NUL, symlink and device modes, duplicate exact/NFC/case-fold, unlisted, missing, `access.sqlite`, `profile.sqlite`, identity, lock and staging names, declared size smaller than real stream, high-ratio entry exceeding its declared size (`Oversize`) and one within it (accepted), entry count and total above injected `ExtractLimits`, insufficient free space: each returns the matching `ArchiveRejection`, writes no byte of that entry and nothing outside the staging directory (no separate ratio limit, OQ-32). [FR-34, NFR-08, EC-19, EC-21]
- [ ] `wl-backup::open` damaged input — empty file, random bytes (`NotAnArchive`), ciphertext cut at header, mid-body and last chunk, ZIP without central directory (`Truncated`), one flipped ciphertext byte (rejected), missing or invalid manifest, `format_version` 2. No case panics; proptest over random mutations never yields success with changed content. [FR-34, EC-20]
- [ ] `wl-backup::Publisher::publish` with an injected writer and link seam — final name appears only after read-back hash matches; corrupted read-back → `VerificationMismatch`; disk full and permission failure → matching `CopyFailure` with the partial removed; an existing final name → `NameCollision` and the old bytes intact; the no-hard-link fallback path is exercised and also refuses an existing name. [FR-27, FR-28, EC-14, EC-15, EC-24]
- [ ] `wl-application::retention::keep_set` — 400 daily copies keep exactly the 14/8/12 union (hand-computed expected ids across ISO-year and month ends); 0 and 1 copies prune nothing; the newest verified copy is kept when all dates are in the future or the clock moved back; failed, pending and pruned rows never count as verified. [FR-32, EC-08, EC-30]
- [ ] `wl-application` schedule arithmetic — due at `last + interval` (not 1 ms before); intervals 1 and 168 valid, 0 and 169 `InvalidValue`; overdue at startup queues one run whatever the gap; clock set backwards gives no burst; failed or busy run retries after 1 h and increments `missed_runs`, success resets it. [FR-30, EC-16, EC-30]
- [ ] `wl-application` health derivation — each value of `BackupHealth` and the §5.1.2 precedence when several apply (`Failing` over `NeverVerified` over `Stale`); `Stale` at exactly 48 h (not at 47 h 59 min); per destination, one fresh and one 49 h old copy give `Stale`; a `verified_at` in the future counts as fresh (OQ-33); synced kind is always `RemoteStatus::Unknown`; a protection snapshot never clears the warning. [FR-31, FR-33, EC-04]
- [ ] `wl-platform::PathPolicy` — accepts a normal and an external folder; rejects relative, missing, file, unwritable, equal to profile, inside, containing, symlinked into, case variant (on a case-insensitive probe), `..` traversal, duplicate destination; identity location inside a destination or existing is rejected; each returns its `PathRejection`. [FR-26, FR-29, EC-27]
- [ ] `wl-persistence` snapshot routine — uses the SQLite Backup API and refuses an existing target; a busy or unreadable source and a disk-full target return a typed error and leave no partial snapshot. [FR-15, FR-18]
- [ ] `docs/recovery` guide check — a test reads `recovery.it.md` and `recovery.en.md`: both have Windows and Linux sections and identical command blocks naming `age`/`rage`, unzip and `sqlite3` (including `.recover`); a missing file, section or divergent command fails. [FR-36, FR-19]
- [ ] `apps/gui::i18n::po` — parses `msgctxt`, plurals, multi-line strings and escapes; malformed input is an error, not a panic; missing context falls back to English; `tr_args` leaves no unresolved `{name}`; parity test: it and en have identical contexts, non-empty `msgstr`, equal placeholders, and every context used in code exists (a seeded defective catalog fails). [FR-38, NFR-10]
- [ ] `apps/gui` screen models (pure state → view model) — for each `DatasetState` the V139 state, ordered actions with the safe default first and no business data; every `BackendError`, `CopyFailure`, `ArchiveRejection`, `PathRejection` has a distinct it and en message (exhaustive match); Enter never maps to activation; a completion with an old generation is discarded; no percentage field exists. [FR-37, FR-38, FR-19]

### 7.2 Integration tests

<!-- OWNER: sp-qa. -->

Process-level tests use isolated development profiles and the child-dispatcher pattern of `process_tests.rs`. Fault hooks exist only in test builds. No test needs root; permission tests assert they are not running as root and fail otherwise, with an injected error used where Windows cannot express the permission. "Unchanged" is asserted by hashing every file before and after.

**External tools (FR-36).** The recovery test needs `age` (or `rage`), `sqlite3` and `unzip`. A missing tool **fails** the test. The current development container has no `age` until the image is rebuilt, so there is one local opt-out: `WL_ALLOW_MISSING_AGE=1`. It applies to a missing `age`/`rage` only (never `sqlite3`, `unzip` or a failing tool), writes `RECOVERY NOT VERIFIED: age/rage missing` straight to the stderr handle so libtest capture does not hide it, and is itself a failure when `CI` is set. CI never sets it, and a `ci.yml` step runs `age --version`, `sqlite3 --version` and `unzip -v` on both OSes before the tests. A run with the opt-out is recorded as "not run", never as passing. In-process `age` crate tests always run.

**Regression tests for latent defects found in the current code** (write each failing first):

- [ ] `REG-1 open path` (a) — GUI, CLI and MCP against an absent and a zero-length business file create and modify nothing (today `initialize` creates it). [FR-09, FR-10, EC-03]
- [ ] `REG-2 foreign adoption` (a) — a foreign SQLite file with `user_version=0` and its own tables, once in WAL and once in rollback-journal mode, is `Foreign` and unchanged (today it gains `demo`, `user_version=1` and may be converted to WAL). [FR-09, FR-12, EC-09]
- [ ] `REG-3 GUI reachable` (a) — `GuiBackend::open` succeeds with each bad business store and `dataset_status` and `language` answer; only an unusable root or policy store fails. [FR-19, FR-37]
- [ ] `REG-4 MCP monitor` (a) — with maintenance holding `dataset.lock` for more than one 500 ms poll, and with a damaged business store, the MCP session stays alive and tool calls return `MAINTENANCE_BUSY`/`DATASET_DAMAGED`; a disable still ends it. [FR-14, EC-33]
- [ ] `REG-6 restore ABA` (c) — read revision, restore an archive holding the same stored revision, write with the old value → `REVISION_CONFLICT` in CLI and MCP. [FR-35, EC-36]
- [ ] `REG-9 no overwrite` (c) — publication onto an existing name keeps the old bytes (guards against `std::fs::rename`). [FR-28, EC-24]

REG-5 (read-only connections skip `foreign_keys`), REG-7 (third-party direction unchecked, EV-C2), REG-8 (default umask) and REG-10 (SQLite-sourced time) are in 7.1.

**Tranche (a): datasets, migration, locking, adapters**

- [ ] `DatasetAdmin::dataset_status` — every §5.1.2 state from real files, including a corrupt or unreadable `profile.sqlite` (`RegistryDamaged`, `Inaccessible`), with all files unchanged; a fresh profile stays `NotInitialized` after `set_language` and any settings call, which may create `profile.sqlite` but never a dataset row or business file; a legacy v1 profile stays `UpgradeRequired{legacy_layout}` after a destination is added (OQ-34). [FR-09, EC-01, EC-02]
- [ ] `DatasetAdmin::create_dataset` — from `NotInitialized` creates schema 3, ledger, `dataset_info`, audit row and registry at epoch 0 with CLI and MCP disabled; from `Ready`, `TooNew`, `Foreign` or `Damaged` without copy-aside it fails typed and unchanged; disk full leaves `NotInitialized`, not `Damaged`. [FR-10, FR-12]
- [ ] `create_dataset` two processes (a) — both confirm on a fresh profile; one dataset exists, the loser gets `Ready` or `Busy`. Replaces `concurrent_initialization_keeps_the_first_store`. [FR-14, EC-38]
- [ ] `DatasetAdmin::upgrade_dataset` legacy adoption — M1 store built from `tests/fixtures/schema/m1.sql` (value and revision N, one row committed only in the WAL): snapshot exists with matching SHA-256 before any change, adopted dataset passes startup `quick_check` and schema fingerprint (guards against whitespace differences from the M1 DDL), value and revision preserved, root file byte-identical and registered `retained`, `access.sqlite` unchanged, CLI demo read and write work. [FR-11, FR-13]
- [ ] `upgrade_dataset` failures — injected SQL error, disk full, permission denied, FK check failure: `user_version` unchanged, snapshot kept, "rollback confirmed" only after re-inspection, otherwise "state not confirmed"; snapshot failure → `PRE_OPERATION_BACKUP_FAILED` with no schema statement executed. [FR-11, FR-13, FR-18, EC-12, EC-14]
- [ ] `upgrade_dataset` kill (a) — child killed at hooks after snapshot, after each step, before commit and, for adoption, before the registry commit; reopen reports `UpgradeRequired` with data intact or `Ready` complete, never partial; retry succeeds. [FR-11, FR-18, EC-13]
- [ ] `upgrade_dataset` with a configured destination (c) — the pre-operation full backup runs under the locks already held (no self-`Busy`), one verified copy is required; all destinations failing blocks with data unchanged even though a snapshot could be made; a legacy v1 source always gets a protection snapshot even with destinations configured, and publishes nothing (OQ-35). [FR-13]
- [ ] `GuiBackend` refusal matrix — for newer, foreign, damaged, checksum-mismatched, older, absent datasets: `Backend::read_demo` and `increment_demo` through GUI, CLI process and MCP stdio return the §5.1.1 code and CLI exit code on stderr, MCP returns code and `reason`, every file unchanged. [FR-12, EC-01, EC-10, EC-11]
- [ ] `Backend::increment_demo` happy and conflict — value and one `demo.increment` audit row commit together; stale revision is `REVISION_CONFLICT` with no audit success row; an injected audit failure rolls back the value. [FR-07, FR-17]
- [ ] Cross-process lock (a) — a child holds maintenance+dataset exclusive: CLI returns `MAINTENANCE_BUSY` (exit 7) within 5 s, MCP the same code without ending; a second maintenance call is `Busy` and the first completes; killing the holder frees the lock; a CLI loop of shared holders cannot make migration hang beyond the 2 s busy result. Linux and Windows. [FR-14, NFR-07, EC-33, EC-34]
- [ ] Policy versus maintenance — a restrictive policy change commits within 3 s during a slowed migration and, in (c), during a large-fixture backup; the next external call is `ACCESS_DENIED`; a disabled interface never gains access from a busy state. [FR-14, NFR-07, EC-35]
- [ ] Kill after acknowledged write (a) — ≥100 iterations: child increments, prints the revision, is killed; reopened value equals the last acknowledged one and `integrity_check` is `ok`; a kill with an open transaction leaves no partial row or audit. Iteration count asserted. [FR-18, NFR-01, EC-40]
- [ ] Fail-closed startup cleanup (a, c) — stale staging and pending partials are removed, orphan dataset directories move to `quarantine/`, a busy maintenance lock skips cleanup, and unrelated files in a destination are untouched. A second process starting while a restore awaits review skips that staging because the reviewer holds `review.lock`, and the review still activates; staging left by a killed reviewer is deleted at the next start and its row marked `discarded` (OQ-36). [FR-28, EC-25, EC-26, EC-37]

**Tranche (b): records, fixtures, diagnostics**

- [ ] `BusinessStore` over real SQLite — `read` sees only committed data, `write` commits only on `Ok` and rolls back on `Err` or panic; a second writer waits then gets `Busy`; `epoch`, `demo`, `store_demo`, `summary`, `known_value`, `bulk_load` behave as in 7.1. [FR-07, FR-16]
- [ ] `FixtureAdmin::seed` — small and medium on a new profile: rows, content-addressed files and manifest agree; a second seed is `DatasetNotEmpty`; a non-synthetic dataset is `SyntheticRequired`; disk full mid-load leaves no rows and no manifest. [FR-21, EC-07]
- [ ] `FixtureAdmin::check` — passes after seed (exit 0); after each single mutation (amount, deleted row, file byte, missing file, raw unknown value, known value) it reports `ORACLE_MISMATCH` with the oracle name and exit 20; a missing manifest is a typed failure, not success. [FR-22, FR-21]
- [ ] `FixtureAdmin::info`/`benchmark` — `info` returns schema, synthetic flag and counts; `benchmark` records `elapsed_ms`, rows, seed, size, git SHA, toolchain, profile, os, arch, cpus for each operation; both refuse non-synthetic data and a missing profile (exit 5, 4). [FR-22, FR-23, NFR-06]
- [ ] Guard sweep — every `FixtureAdmin` method and diagnostics `backup`/`restore` against a non-synthetic dataset, and `restore` of a non-synthetic archive into a synthetic profile: `SYNTHETIC_DATASET_REQUIRED`, all files and destinations unchanged. [FR-23, EC-07]
- [ ] Audit end to end (b, c) — create, increment, code allocation, migration, backup, restore each leave one entry with actor, clock time, identifiers and outcome; failures record `failed`/`refused`; grep of audit rows, `maintenance_log`, stdout and stderr finds no business text, identity or full private path. [FR-17, NFR-08]
- [ ] Packaging boundary — `scripts/package.sh` output, the Inno script and the Flatpak manifest contain no diagnostics binary; the Flatpak staging includes `migrations/*.sql` and `locales/*.po` (build from the staged tree succeeds). [FR-22, FR-11]

**Tranche (c): backup**

- [ ] `DatasetFiles::snapshot/verify_snapshot/export` — snapshot under a concurrent writer passes `integrity_check` and `foreign_key_check`, holds only committed rows including WAL-only ones, and `audit_seq` marks the cut; writers proceed; a source test forbids copying `business.sqlite` outside copy-aside; export reads the snapshot, so later writes are absent; a corrupt snapshot fails verification. [FR-15, EC-42]
- [ ] `BackupAdmin::add_destination/remove_destination` — local, external, synced accepted; each path rejection surfaces as `DESTINATION_REJECTED` with reason; stale `expected_revision` is `REVISION_CONFLICT`; removal keeps history and stops publish and prune; busy maintenance is `Busy`. [FR-29, FR-14, EC-27]
- [ ] `BackupAdmin::generate_identity/set_recipient/set_plaintext` — settings store only the public recipient; no file under the profile or any destination contains `AGE-SECRET-KEY`; bad location → `IDENTITY_LOCATION_REJECTED`, bad key → `RECIPIENT_INVALID`; plaintext needs `UserConfirmed` and publishes `.zip` shown as not encrypted; stale revision conflicts. [FR-25, FR-26, EC-27, EC-31]
- [ ] `BackupAdmin::set_schedule/defer_onboarding/backup_overview` — persisted across restart; out-of-range interval `InvalidValue`; deferred state keeps the warning and writes no archive; overview answers with no destinations (`NotConfigured`) and after a stale revision conflict is unchanged. [FR-30, FR-33, EC-04]
- [ ] `BackupAdmin::run_backup` success — two destinations receive identical bytes, status `locally_verified`, run `Succeeded`, stages reported in §4.2 order, staging empty afterwards, archive entries match the dataset summary and include Unicode files and unknown values. [FR-24, FR-27, EC-29]
- [ ] `run_backup` partial and failed — one destination missing, permission denied, disk full or name collision: run `Partial`, the other verified, earlier copies untouched, no pruning at the failed one; all failing → `Failed`; missing recipient → `RECIPIENT_INVALID` before any destination write. [FR-18, FR-27, FR-32, EC-14, EC-15, EC-16, EC-17, EC-24]
- [ ] `run_backup` retry (OQ-37) — after the destination is restored, a new run succeeds and earlier verified copies remain verified. [FR-27, EC-15]
- [ ] `run_backup` kill and cancel (c) — child killed during snapshot, export, seal, partial write, after link before record: no partial counts as a backup, next start marks `failed(Interrupted)` and removes it, previous copy still restores; `CancelToken` before the link gives `OPERATION_CANCELLED` and empty staging, after it is ignored. [FR-18, FR-28, NFR-01, EC-25, EC-39]
- [ ] No plaintext fallback — inject an encryption failure and a staging failure: nothing readable appears in any destination and plaintext staging is removed on every exit path; plaintext staging files are 0600 while present. [FR-25, NFR-08, EC-31]
- [ ] Retention at publication — `Publisher::prune` with clock-spanned history removes only recorded files outside the keep-set; a user's look-alike file is never deleted; if this run's copy has vanished or changed before pruning, nothing is pruned there, and a recorded file found absent or changed is marked `failed(MISSING_OR_CHANGED)` and not deleted (OQ-38); a prune permission error leaves the run successful and the copy listed. [FR-32, EC-08]
- [ ] Scheduler with `FixedClock` — 24 h run fires once, overdue on restart fires `StartupOverdue`, busy or missing destination is recorded and retried after 1 h, a staged restore under review does not block it. [FR-30, FR-31, EC-16, EC-37]

**Tranche (c): restore and recovery**

- [ ] `RestoreAdmin::stage_restore` — valid encrypted and plaintext archives yield `StagedRestore` with correct summary, flags and `writes_since_last_backup`; the maintenance lock is free afterwards; every `ArchiveRejection` variant is produced at least once through this method with staging deleted and everything else unchanged; cancel during extraction leaves no staging. [FR-34, NFR-08, EC-18, EC-19, EC-20, EC-21]
- [ ] `stage_restore` hostile but self-consistent archives — manifest and hashes recomputed around: wrong `application_id`, `user_version` 4, broken FK, corrupt page, altered total, extra trigger or view, altered ledger checksum: rejected (`ForeignDataset`, `SchemaTooNew`, `IntegrityFailed`, `ReconciliationMismatch`); the extra trigger, view and altered ledger cases are `IntegrityFailed` through the ledger and schema fingerprint checks (OQ-39). [FR-34, EC-19]
- [ ] `stage_restore` older schema — a synthetic archive declaring `schema_version` 2 is rejected `UnsupportedFormatVersion` with staging deleted and the active dataset unchanged; no staging migration exists in M2 (OQ-35). [FR-34, EC-32]
- [ ] `RestoreAdmin::activate_restore` — new instance active, epoch +1, prior `retained` and intact, `access.sqlite` and backup settings byte/row-identical, `restore.activate` audit present in the new dataset; the staged database hash is recorded in `staged_db_sha256` and re-checked before the audit append, so the append does not fail the check (OQ-40); a tampered staged database or file (`HashMismatch`, EC-47), an id staged by another process, discarded or unknown id, or second activation fails typed with no change; without an active dataset no pre-operation backup is taken; pre-operation failure → `PRE_OPERATION_BACKUP_FAILED`. [FR-35, FR-13, EC-06, EC-37]
- [ ] `RestoreAdmin::discard_staged` — removes staging and marks the row; unknown or already activated id is a typed error. [FR-34]
- [ ] Activation kill and open handles — kill before and after the rename and the registry commit: exactly one complete dataset is active, orphan quarantined; on Windows an open handle on the old database does not block activation. [FR-35, FR-18, EC-26, EC-41]
- [ ] `DatasetAdmin::copy_aside_damaged` — copies database, `-wal`, `-shm`, `files/` with `copy.json` hashes, originals unchanged; disk full or permission denied is reported and blocks "create new dataset"; with the database file missing it still completes, listing it `"missing"`, so a new dataset can be created; with `RegistryDamaged` it copies `profile.sqlite` and its sidecars while `create_dataset` and `stage_restore` return `DATASET_DAMAGED` and nothing is deleted (OQ-41). [FR-19, FR-18, EC-02, EC-22, EC-43, EC-44]
- [ ] Damaged recovery paths — no backup: writes refused in all three interfaces, create only after copy-aside and a second confirmation, damaged instance kept and registered `damaged`; verified archive: copy-aside then restore succeeds; documented `sqlite3 .recover` commands run verbatim on a corrupted synthetic copy and yield a readable database. [FR-19, FR-36, EC-22, EC-23]
- [ ] `backend-local/tests/recovery.rs` independent recovery — publish an encrypted archive, then with external tools only, following the guide commands: `age -d -i`, `unzip`, `sha256sum -c` equivalent, `sqlite3` integrity and counts; totals and file hashes equal the manifest; wrong identity and a modified byte fail visibly. Commands in both language guides are extracted and compared so they cannot drift. [FR-36, NFR-02]
- [ ] MC-01 end to end — seed medium, back up, restore into a second profile: summary and file digest equal the archive manifest, fixture oracles equal the source manifest, with the restored summary equal to the archive manifest except `counts.audit_event` = manifest + 1 (the `restore.activate` row), and diagnostics `check` passing on the restored dataset from the restored `fixture-manifest.json` (OQ-42). [FR-21, FR-34, FR-35]
- [ ] Cross-OS restore (CI) — each OS job uploads a small synthetic archive with its throwaway identity (1-day retention, never committed); a follow-up job on the other OS restores it with 0 differences in counts, totals and hashes. [FR-34, NFR-02]

**NFR verification not provable by ordinary `cargo test`** (record command, result, dataset, seed, hardware, git SHA, toolchain):

- [ ] Large-fixture release benchmark — `benchmark` for seed, check, backup, restore: generation ≤10 min, backup ≤5 min, restore ≤10 min; run outside the 40 min CI test job. [FR-21, NFR-06]
- [ ] GUI responsiveness — test-build frame timer during large backup and restore: no UI-thread block >150 ms; idle CPU ≤2 % on native Linux and Windows. [NFR-05]
- [ ] Offline — backup, restore, create and upgrade under `strace -f -e trace=network` (Linux) show no outbound connection; the transitive-ban check is the standing CI guard. [NFR-09]
- [ ] Keyboard and scaling — headless `egui::Context` frames (no new dependency) assert Tab order with safe default first, Enter not activating, every action reachable; manual checklist at 200 % text scale in it and en, at widths 900, 1040, 1280, light and dark. [FR-37, NFR-10]
- [ ] Secrets sweep — after the full (c) suite, scan profiles, destinations, logs and captured process arguments: 0 private identities or policy files outside the owner-chosen identity path. [FR-26, NFR-08]

### 7.3 Acceptance tests

<!-- OWNER: sp-pm (initial draft), sp-qa (enrichment).
     Map each FR to at least one acceptance test.
     "Existing tests affected" lists tests that must break or be updated
     because the FR changes existing behaviour. Leave blank for net-new behaviour.

     UI-visible FRs: every FR that produces, modifies, or controls a user-visible
     surface (component, screen, state, motion, layout, copy that appears on
     screen) MUST have at least one acceptance test row whose Then clause asserts
     compliance with ${docs-root}/canon/ui-design-bible.md — e.g. "Then the empty
     state renders the EmptyState component in its `idle` variant per canon
     §components.EmptyState". Use canon vocabulary (component names, state IDs,
     token IDs) rather than generic prose. sp-qa enforces this in its
     UI-compliance coverage step. If the canon file is absent, sp-qa surfaces
     the canon-absent notice instead and tests fall back to feature-intrinsic
     assertions. -->

| FR | Given | When | Then | Existing tests affected |
|----|-------|------|------|------------------------|
| FR-01 | Currencies of scale 0, 2 and 3 (JPY, EUR, KWD) | An amount is parsed, stored and read back | Each keeps its exact minor units at its own scale |  |
| FR-01 | An amount at the integer limit, or a currency with no scale entry | It is added or converted | A typed error is returned and nothing is stored |  |
| FR-02 | A rate 0.92 and a quantity with many decimals | Serialized and reloaded | The canonical decimal string is unchanged |  |
| FR-02 | A malformed, non-finite, exponent-form or out-of-range decimal | It is parsed | It is rejected, never approximated |  |
| FR-03 | USD 1000.00 at base rate 0.92, paid in full at 0.95 | Base values and difference are computed | 920.00, 950.00 and +30.00 exactly; +1.005 rounds to +1.01 and -1.005 to -1.01 |  |
| FR-03 | A stored base total split into arbitrary partial shares | A further share is appended | Earlier shares are unchanged and the full split sums exactly to the total; a share beyond the total or against a zero whole is rejected |  |
| FR-04 | A fixed clock | Records and audit entries are written | Every timestamp equals the fixed time |  |
| FR-04 | Production sources | The clock guard test runs | A direct system-time or database-time read outside the clock adapter fails the test |  |
| FR-05 | A record with status `legacy-x` | It is saved, migrated, backed up and restored | The raw value is byte-identical, flagged needs-review and reported read-only |  |
| FR-05 | The same record | An ordinary save tries to overwrite the unknown value | The change is refused and the raw value remains |  |
| FR-06 | A record with a human code | The code is changed | Its opaque identifier and relationships are unchanged |  |
| FR-06 | An allocated code whose record is gone, or two concurrent allocations | A code is allocated | No code is issued twice; a duplicate insert is rejected |  |
| FR-07 | An application use case with a test repository | It runs | It commits once, through the port, with authorization checked around its transaction |  |
| FR-07 | A use case that fails after its first write | It returns | Nothing is committed and no lock or connection remains held | backend-local guard tests; `process_tests.rs` |
| FR-08 | The M2 workspace | The architecture check runs | It passes, with no edge from `wl-application` to `wl-persistence` or SQLite | `tests/check_architecture.py` expected edges change |
| FR-08 | Injected metadata adding a third-party database or UI crate to domain or application | The check runs on it | It fails and names the crate and dependency |  |
| FR-09 | A current-schema dataset | The profile is opened | It opens normally and reports current |  |
| FR-09 | Absent, zero-length, foreign, newer and corrupt database files | The profile is opened by GUI, CLI or MCP | Each is classified correctly and every file is byte-identical or still absent | persistence and backend-local tests |
| FR-10 | A fresh profile | The owner confirms creating a dataset | A current-version dataset is created with CLI and MCP disabled | CLI/MCP process tests must create the dataset first; `concurrent_initialization_keeps_the_first_store` |
| FR-10 | An absent or empty database | The GUI starts or Retry is pressed, without confirmation | No business file is created; the view shows C29 read-only state and a C10-C11 confirmation action per canon C01, C29, C48 | GUI startup tests |
| FR-11 | A version-1 store with a demo record at revision N | It is upgraded after confirmation | Value and revision are preserved and demo CLI/MCP operations work | `non_wal_store_is_refused` retained; version gate tests |
| FR-11 | A migration that fails, is killed midway or has a wrong checksum | It runs or the profile reopens | Data is intact at the prior version and the failure is reported; no partial schema is accepted |  |
| FR-12 | A healthy current dataset | CLI writes under read-write policy | The write succeeds | CLI and MCP error-mapping tests |
| FR-12 | Newer, foreign, damaged and checksum-mismatched datasets | Each interface attempts a write | Each returns its distinct stable code, exit codes follow v0.18 CLI-04, and no byte changes | `actual_cli_reports_invalid_value_and_storage_errors_on_stderr` |
| FR-13 | An older dataset and no configured destination or recipient | The upgrade is confirmed | A verified pre-operation snapshot with hash manifest is created before the first schema change |  |
| FR-13 | Snapshot or configured backup fails (disk full or permission denied) | Migration or restore is requested | It is blocked, data is unchanged and the state follows canon V126, offering no path without a verified backup |  |
| FR-14 | A GUI maintenance operation holds the lock | CLI or MCP issues an operation, then retries after release | A busy error with a retry instruction, then success; the MCP session stays alive | `runtime_disable_terminates_the_session` must still pass |
| FR-14 | Two processes start migration or restore, or the lock holder is killed | The lock is requested | Only one proceeds; the lock of a killed holder is released |  |
| FR-15 | A dataset with concurrent permitted writes | A snapshot is taken | It opens with SQLite, passes integrity and foreign-key checks and contains only committed transactions |  |
| FR-15 | Committed rows still only in the WAL | A snapshot is taken | All committed rows are present |  |
| FR-16 | Generated records in all seven tables | They are read back and reconciled | Counts, totals, relationships and file hashes match |  |
| FR-16 | A row referencing a missing parent, or an unknown status value | It is inserted | The dangling reference is rejected; the unknown status is accepted and flagged |  |
| FR-17 | A write, migration, backup and restore | The audit trail is read | One entry per event with identifiers, outcome and clock time |  |
| FR-17 | Records with distinctive business text and a generated identity | Operations succeed and fail | Neither appears in audit or logs; a failed business write leaves no success entry |  |
| FR-18 | A child process reports a committed write | It is killed and the profile reopened | The write is present and integrity checks pass |  |
| FR-18 | Disk full, denied permission, corrupted file, killed transaction or interrupted backup | The fault occurs | An actionable error; no acknowledged write lost; the prior verified copy remains |  |
| FR-19 | A damaged database and no usable backup | The GUI starts | Writes are refused, originals are unchanged, a copy is set aside, and canon V139 shows the damaged state with the safe action first and recovery guidance |  |
| FR-19 | The same state | A new dataset is requested, then cancelled or confirmed | Cancel changes nothing; confirm activates a new dataset and retains the damaged files |  |
| FR-20 | A new profile on Linux and Windows | It is inspected with `sqlite3` and its settings are viewed | Standard SQLite, owner-only access, no database-encryption control; the limitation is stated per canon V37 |  |
| FR-20 | A profile directory with broader Unix permissions | It is opened | Permissions are restricted to owner-only, or the location is refused with an actionable message when they cannot be. Network-share detection is deferred (OQ-43) |  |
| FR-21 | The same seed on two machines | Each size is generated | Byte-identical manifests with the stated counts |  |
| FR-21 | A different seed, or one altered record or file | Manifest comparison or check runs | The difference is detected |  |
| FR-22 | A seeded synthetic dataset | `check` and the other commands run | Every oracle passes, JSON matches its contract and the exit code is 0 |  |
| FR-22 | A broken oracle or a bad argument; a release package build | The command or build runs | A distinct non-zero exit code with a JSON error; the binary is not in the package |  |
| FR-23 | A dataset marked synthetic | `seed`, `backup` or `restore` runs | It proceeds |  |
| FR-23 | A dataset without the synthetic mark | The same commands run | Each is refused and no byte changes |  |
| FR-24 | A dataset with Unicode names, files and unknown values | An archive is built and verified | All listed parts are present (empty sections declared) and every hash matches |  |
| FR-24 | A profile with access policy, destination settings and a generated identity | The archive entries are inspected | No policy database, identity or secret is present |  |
| FR-25 | A configured recipient | A backup runs | The published file decrypts with the matching identity and fails with another |  |
| FR-25 | An unusable recipient, or encryption explicitly disabled | A backup runs | Unusable: it fails with no plaintext published; disabled: plaintext only after the warning, per canon V124 |  |
| FR-26 | Onboarding per canon V124 | The owner generates an identity and chooses a location | A new owner-only file is written before confirmation and only the recipient is stored |  |
| FR-26 | A location inside the profile or a destination, or an existing file | It is chosen | It is refused and nothing is overwritten |  |
| FR-27 | Two destinations | A backup runs | Both receive identical bytes, each verified and shown as a canon C59 row |  |
| FR-27 | One destination is unavailable | A backup runs | The other is verified; the failed C59 row shows reason and Retry; earlier copies remain |  |
| FR-28 | A writable destination | Publication completes | The final name appears only with complete, hash-matching content |  |
| FR-28 | A kill during staging or copy, or an existing file with the same name | Publication resumes or runs | No partial file counts as a backup and nothing is overwritten |  |
| FR-29 | A local, external or synced folder | It is added | It is accepted, using filesystem access only |  |
| FR-29 | A path inside the profile (direct, symlink or case variant) or containing it | It is added | It is refused with a localized field error per canon V85 |  |
| FR-30 | A fixed clock and a verified backup | The clock passes 24 hours, or the app restarts overdue | One backup runs; last success and missed run appear in the canon V37 C43 readouts |  |
| FR-30 | Maintenance busy or destination missing at the due time | The schedule fires | The run is reported missed or failed and retried later, never silently skipped |  |
| FR-31 | A verified publication to a synced folder | Status is viewed | Locally verified with remote status unknown, in C59 and C43 readouts per canon V37 |  |
| FR-31 | 48 hours without a verified backup, or a failed run | Status is viewed | A persistent stale or failure banner with text and icon, not a toast, per canon |  |
| FR-32 | An injected clock and backups spanning more than 12 months | Retention runs | The 14 daily, 8 weekly and 12 monthly set is kept |  |
| FR-32 | Only one verified copy, or the newest backup failed | Retention runs | The last verified copy is kept and nothing is pruned because of the failure |  |
| FR-33 | A fresh profile | Onboarding is completed and the first backup verified | The warning clears; steps follow canon V124 and C88 |  |
| FR-33 | Onboarding deferred | The app restarts | The persistent C88 warning remains and no archive is written |  |
| FR-34 | A valid encrypted archive from the other OS | It is restored with the identity file | All checks pass and the review follows canon V70 stages; cancelling leaves active data unchanged |  |
| FR-34 | Tampered, truncated, traversal, oversize, newer-schema or wrong-identity archives | Verification runs | Each is rejected with a localized reason in canon V70; nothing is written outside staging |  |
| FR-35 | A verified staged restore over an active dataset | Activation is confirmed | Counts, totals and hashes match; prior dataset retained; policy and settings byte-identical; restore audited |  |
| FR-35 | A kill during activation, or a request carrying a pre-restore revision | The profile reopens or the request runs | One complete dataset is active; the stale revision is rejected; Enter never triggers activation per canon V70 |  |
| FR-36 | A published encrypted archive | Recovery follows the guide with standard tools only | Data and documents are recovered and reconcile with the manifest |  |
| FR-36 | A wrong identity, a modified file, or a missing tool in CI | The recovery test runs | Verification fails visibly; the test fails and is not skipped |  |
| FR-37 | A profile with destinations | Setup, manual backup, status and restore are used by keyboard | Screens use canon C43, C48, C59, C88 and views V37, V70, V85, V86, V124, V126; progress shows named stages with no invented percentage |  |
| FR-37 | Upgrade-required, newer, upgrade-failed, damaged and inaccessible datasets | The GUI starts | Each shows its canon V139 state with no business data, safe action first and no write path; newer offers no restore | GUI `backend_errors_map_to_specific_failures` |
| FR-38 | A fresh install, then English selected | M2 screens are shown | Italian by default, then English, using the canon V70/V124/V126/V139 strings where they exist |  |
| FR-38 | A catalog with a missing entry or mismatched placeholder | The catalog test runs | It fails | GUI `every_failure_has_a_distinct_bilingual_message` |
| MC-01 (FR-24, 25, 34, 35, 36) | A medium synthetic dataset backed up to an age recipient | It is restored into a second dataset, and separately recovered with `age`/`rage` and standard SQLite tools only | Counts, totals and hashes reconcile with 0 differences in both routes, on Linux and Windows, apart from the one `restore.activate` audit row the restore route adds; diagnostics `check` passes on the restored dataset (OQ-42) |  |
| MC-02 (FR-14, 18, 28) | The fault and lock suites | Kill-after-commit, disk-full, permission-denied, interrupted-backup and concurrent-operation cases run | All pass; the concurrent operation is refused with an actionable error |  |
| MC-03 (FR-21, 22) | Two machines and the same seed | Each size is generated and diagnostics `check` runs | Manifests are identical and every oracle passes |  |
| FR-01 | Arithmetic across EUR and USD, or `12.345` parsed as EUR | The operation runs | `CURRENCY_MISMATCH` or `INVALID_VALUE`; nothing is rounded silently or stored |  |
| FR-07 | A repository that fails on audit append during a demo increment | The increment runs | Value, revision and audit are all unchanged and the next write succeeds |  |
| FR-09 | An absent or zero-length database (today silently initialized) | GUI, CLI and MCP open the profile | No file is created or modified | `cli_process.rs` setup; `incompatible_or_corrupt_store_fails_closed` (its `wl_persistence::initialize` call) |
| FR-09 | Each non-current state | The GUI starts | The matching canon V139 state renders (C29 read-only rows, C10-C11 actions, safe default first) with no sidebar or business data, per canon §10.1 |  |
| FR-11 | An older dataset | The owner reviews and confirms the upgrade | V139 `Upgrade required` then `Backing up` and `Upgrading` with the canon strings, C48/C70 stage text and no percentage; Close is the safe default |  |
| FR-12 | A newer or damaged dataset | The GUI starts | V139 `Newer schema` shows both versions and app version with no restore offer; damaged shows `Integrity check failed (damaged)`; both use canon strings | `actual_cli_reports_invalid_value_and_storage_errors_on_stderr` (code becomes `DATASET_DAMAGED`); GUI `backend_errors_map_to_specific_failures` |
| FR-14 | Maintenance holds the lock at GUI start or during a GUI action | The action is attempted | The canon V139 `Cannot access` state at startup, or a C50 banner with Retry afterwards, shows the localized busy text, never an access-denied text <!-- CANON GAP: no canon busy message or lock-holder wording (OQ-27). --> |  |
| FR-16 | A STRICT core table and a text value in an integer column, or a duplicate invoice line number | The row is inserted | It is rejected and the transaction rolls back |  |
| FR-28 | A destination where the final name exists or read-back bytes differ | Publication runs | The old file is byte-identical and the run shows C59 `failed` with a reason |  |
| FR-32 | Default retention settings | The Data protection view is opened | V37 shows Retention as 14 daily / 8 weekly / 12 monthly from the backend per canon V37 <!-- CANON GAP: V85 offers retention choices; M2 has no setter (OQ-37). --> |  |
| FR-05 | A dataset holding unknown values | It is restored and the review is shown | `unknown_values` is preserved and V70 data reconciliation (C43) reports it without altering the values <!-- CANON GAP: record-level needs-review display (C29 variant) is M3 (OQ-19). --> |  |
| FR-10 | A fresh profile with the confirmation open | The owner cancels, or presses Enter on the default | Nothing is created; no `profile.sqlite` appears <!-- CANON GAP: create-new-dataset confirmation view (OQ-27). --> |  |
| FR-13 | A failed pre-upgrade backup | V126 is shown | Actions are Close WordLedger (default) / Choose backup destination / Retry backup with C43 failure reason, per canon V126 |  |
| FR-19 | A damaged database | Copy aside fails | The failure is reported, nothing changes and Create new dataset stays unavailable <!-- CANON GAP: V139 lacks Copy aside, Show manual recovery and Create new dataset (OQ-27). --> |  |
| FR-25 | A passphrase-encrypted or foreign-recipient archive | Restore is attempted | It is rejected in V70 `verification failed` with no prompt for a passphrase |  |
| FR-26 | Onboarding per canon V124 | A private key is pasted as the public key | V124 `invalid key` with the canon string; the value is not stored or logged |  |
| FR-34 | An encrypted archive and a wrong identity file | Verify archive is pressed | V70 `verification failed`, archive kept, identity field focused with C30 error, active data unchanged <!-- CANON GAP: identity-file field replaces C92 passphrase variant (OQ-06). --> |  |
| FR-37 | Restore review | Enter is pressed, then Cancel | Nothing activates and staging is discarded; Cancel is the default, per canon V70 and C51 |  |
| FR-38 | Italian then English on the backup screens | Canon V70, V124, V126, V139 strings are compared | Rendered text equals the canon table strings exactly where they exist |  |
| FR-18 | A backup fails for disk full | The GUI reports it | V86 partial outcome with C59 failed row and a persistent C50 banner, not a toast; the earlier copy remains verified |  |
| FR-20 | A new profile | The limitation text is viewed in it and en | Both catalogs state the same-user limitation on V37 with no encryption control |  |

---

## 8. Open Questions

<!-- All agents may append to this section. No agent removes another's entries.
     Mark resolved items with [RESOLVED] and the resolution, do not delete them. -->

- [ ] **OQ-01** — [ASSUMED] (A1, FR-13) With no destination or recipient configured, the pre-migration or pre-restore backup is a local verified snapshot with hash manifest in the profile. It has the same exposure as the live database, is not a portable archive and never clears the backup warning. When destinations are configured and the backup fails on all of them, the operation is blocked. This relaxes the "destination not configured" state of canon V126.
- [ ] **OQ-02** — [ASSUMED] (A2, FR-22, FR-23) Diagnostics is a separate, unshipped binary; seed, backup and restore refuse non-synthetic datasets; the production CLI gains no path or profile selector. Its backup and restore commands land in tranche (c).
- [ ] **OQ-03** — [ASSUMED] (A3) No CLI or MCP backup or restore operation in M2; adapters only map new error codes. Parent FR-BAK-02 is covered by the in-app scheduler and manual GUI trigger only.
- [ ] **OQ-04** — [ASSUMED] (A4) Flatpak staging and build lists stay correct in M2; portal destination selection and acceptance are M6.
- [ ] **OQ-05** — [ASSUMED] (A5) Schema migrations belong to persistence; the migration crate stays reserved for source adapters (to confirm in §4).
- [ ] **OQ-06** — [ASSUMED] Canon deviation (owner decision 2026-12-12): age recipient keys only. It supersedes the passphrase option in canon V70 / OD-7 and v0.18 BAK-06; BAK-T03 is covered for recipient mode only.
- [ ] **OQ-07** — [ASSUMED] (FR-26) Besides generating an identity, the owner may enter an existing public recipient, as canon V124 describes.
- [ ] **OQ-08** — [ASSUMED] (FR-19, FR-35) When the database is damaged but a verified archive exists, restore is allowed after the damaged files are copied aside, although no verified backup of the damaged data is possible; the confirmation states that writes after the archive are lost. Canon V139 / OD-11 is stricter (verified pre-upgrade backup with no later business write); the owner should confirm the wider rule.
- [ ] **OQ-09** — [ASSUMED] (FR-37) "Plain working screens" means canon components, states and strings without mockup-level visual fidelity. V139 has no mockup, V70, V124 and V126 mockups are stale, and no canon message names the lock holder, so the busy message does not identify it.
- [ ] **OQ-10** — [ASSUMED] (FR-37) The manual recovery drill of v0.18 BAK-11 is covered by verifying an archive with the identity and cancelling before activation; the dedicated V125 view is deferred.
- [ ] **OQ-11** — [ASSUMED] (FR-06) M2 code allocation is a never-reuse primitive only; numbering schemes, prefixes and resets are parent FR-FIN-03 (M4).
- [ ] **OQ-12** — [ASSUMED] (FR-03) The "tax primitives" of the milestone description mean exact rate application and rounding; component ordering and tax rules are parent FR-FIN-06 and FR-FIN-15 (M4).
- [ ] **OQ-13** — [ASSUMED] (FR-04) Parent FR-DOM-02 also covers the policy-change audit timestamp, without changing the version-1 policy schema.
- [ ] **OQ-14** — [ASSUMED] (FR-21) Client, invoice and file counts for the small and medium sizes are fixed by the generator and recorded in the manifest.
- [ ] **OQ-15** — [ASSUMED] (NFR-01, NFR-04, NFR-06, NFR-07) Iteration and property-case counts, large-fixture time limits and the busy-error limit have no source; calibrate on first measurement.
- [ ] **OQ-16** — [ASSUMED] (NFR-10) The accepted Phase 0 limitation that dynamic labels are not announced by screen readers is not resolved in M2; full accessibility gates stay in M6.
- [ ] **OQ-17** — [ASSUMED] (FR-36) CI may use age or rage on each OS; runners also need sqlite3 and an unzip tool.
- [ ] **OQ-18** — Vision-alignment gap: `docs/canon/product-vision.md` does not exist. Alignment was checked only against v0.18 and parent goals 3, 4 and 6 and non-goals 1, 2 and 7; no conflict found. Not blocking.
- [ ] **OQ-19** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Display of unknown legacy values on business screens (rest of parent FR-DOM-03): M3.
- [ ] **OQ-20** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] CLI external backup and BAK-T07 (external scheduler part of parent FR-BAK-02): M3 or later.
- [ ] **OQ-21** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Linked external files by explicit selection in archives (parent FR-FILE-02), templates, issued documents and the document part of BAK-T04: M5.
- [ ] **OQ-22** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Audit of financial corrections (rest of parent FR-DATA-08), FX workflows and FIN-T / FIN-FX-T acceptance: M4.
- [ ] **OQ-23** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Flatpak destination portals and Flatpak restore acceptance: M6.
- [ ] **OQ-24** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Application-wide catalog completeness, the language selector beyond M2 screens and native Italian review (parent FR-I18N): M3 to M7.
- [ ] **OQ-25** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Physical Windows 11 restore rehearsal: M7.
- [ ] **OQ-26** — [ASSUMED-ARCH] (sp-architect, §4-§5) Architect values without an owner source, to confirm or calibrate: lock wait 2 s; rate ≤ 12 and quantity ≤ 6 fractional digits; built-in currency list; M2 known code sets (job, invoice, fee kind); UTC dates for business dates and retention buckets; 3 protection snapshots kept; scheduled-run retry after 1 h; restore limits (2,000,000 entries, 32 GiB); hard-link-less destinations use an existence check plus rename under the maintenance lock.
- [ ] **OQ-27** — CANON GAP (sp-architect, §6.1 EC-01, EC-18, EC-22, EC-27, EC-33) The canon lacks: a create-new-dataset confirmation view; Copy aside, Show manual recovery and Create new dataset actions in V139's damaged state (OD-11 decision); an identity-file field replacing C92's passphrase input (OQ-06); a file or folder chooser for V124/V85 in M2 (plain path field used until M6); a busy message naming the lock holder (OQ-09). Canon owner to amend UI-CANON.
- [x] **OQ-28** — [RESOLVED] `part_cumulative = 0` is valid and returns `-assigned_so_far` (§5.1.4); §7.3 FR-03 now reads "zero whole". Original: (sp-qa, FR-03) `cumulative_share` requires `part_cumulative` and `whole` of equal sign; whether `part_cumulative = 0` is valid is undefined. The §7.3 wording "against a zero total" should read "zero whole". Not blocking.
- [x] **OQ-29** — [RESOLVED] `RawCode` has no length bound, so empty or over-long stored codes stay `Unknown`, preserved, and never fail summary, backup or restore; `NeedsReview` is proven through `Coded::require_known` at domain level and FR-06 at schema level, end-to-end write coverage moves to M3 (§5.1.4). Original: (sp-qa, FR-05) A stored code that is empty or longer than 256 bytes cannot be a `RawCode`, yet must stay preserved and must not make summary, backup or restore fail. Define the behaviour. Also: M2 has no port that writes core records, so `NEEDS_REVIEW_READ_ONLY`, "reported read-only by the backend" (FR-05) and "the code is changed" (FR-06) are testable only at domain and schema level; end-to-end coverage moves to M3.
- [x] **OQ-30** — [RESOLVED] Source rules cover production code only: `tests/`, `benches/`, `examples/`, `#[cfg(test)]` modules and dev-dependencies are exempt; the float ban now also covers `crates/persistence` and `crates/backup` (§5.4, §5.1.4). Original: (sp-qa, §5.4) **Blocks tranche (a) gate.** The rule "no `SystemTime::now` outside `crates/platform`" fails on existing test modules in `wl-persistence` and `wl-authorization`; state that test code is exempt or change those helpers. Also §5.1.4 says the float ban covers the money paths of persistence and backup, while §5.4 lists only domain, application and fixtures.
- [x] **OQ-31** — [RESOLVED] Category is derived from the action: `maintenance` = `dataset.create`, `schema.migrate`, `backup.snapshot`, `backup.publish`, `restore.activate`; everything else, including `demo.increment`, `code.allocate` and `fixture.seed`, is `business` (fail-closed, §5.2). Original: (sp-qa, §5.2) Which audit actions have `category = 'business'` is not stated (`demo.increment` assumed; `code.allocate`, `fixture.seed` unclear). The OD-11 "no business write since the backup" rule depends on it.
- [x] **OQ-32** — [RESOLVED] No separate ratio limit: the per-entry declared-size cap plus the 32 GiB total and the free-space check bound decompression (§5.1.5, EC-19). Original: (sp-qa, EC-19) "Extreme ratio" rejection has no limit in §5.1.5. Give the ratio or state that the manifest-size bound replaces it.
- [x] **OQ-33** — [RESOLVED] First match wins: `NotConfigured` > `Deferred` > `Failing` > `NeverVerified` > `Stale` > `Healthy`; 48 h staleness is evaluated per destination (§5.1.2). Original: (sp-qa, FR-31) Precedence of `BackupHealth` values is undefined, and whether 48 h staleness is per destination (parent FR-BAK-09) or global.
- [x] **OQ-34** — [RESOLVED] The first-run marker is a `profile.sqlite.dataset` row, not the file; settings writes may create `profile.sqlite` without changing `NotInitialized`/`UpgradeRequired`, and adoption opens or creates it before recording the snapshot (§4.3, EC-46). Original: (sp-qa, §4.3) **Blocks tranche (a).** `profile.sqlite` presence is the first-run marker and holds language and settings. Any settings write before dataset creation (language on a fresh profile, destination chosen from V126 before legacy adoption) would create it and turn `NotInitialized` into `Damaged(Missing)`. Also the upgrade records the protection snapshot in `profile.sqlite` before adoption creates that file.
- [x] **OQ-35** — [RESOLVED] Archives start at schema 3: a source below 3 (legacy v1) always gets a protection snapshot even with destinations configured, an archive declaring schema below 3 is `UnsupportedFormatVersion`, and staging migration is removed from M2 (§4.3, §5.1.5, EC-32). Original: (sp-qa, FR-13, EC-32) No released schema older than 3 has an archive format: summary and export assume core tables and `dataset_info`. Define whether a configured pre-upgrade backup of a v1 or v2 store produces an archive or a protection snapshot, and what an older-schema archive contains.
- [x] **OQ-36** — [RESOLVED] Each staged restore has `staging/<id>/review.lock`, taken before `maintenance.lock` is released and held by the reviewer; startup cleanup deletes only stagings whose lock it can take (§4.3, EC-37). Original: (sp-qa, EC-37) Startup cleanup deletes `staging/*` once it gets `maintenance.lock`, which is free during restore review; a second process start would delete the reviewed staged restore. Proposed: spare rows in state `verified` that are recent, or hold a per-staging lock.
- [x] **OQ-37** — [RESOLVED] C59 Retry starts a new full run; retention is read-only in M2 (defaults 14/8/12); protection detection before an identity is supplied is waived: V70 Protection comes from `StagedRestore.encrypted`, and an encrypted archive staged without an identity is rejected `IdentityUnreadable` (§5.2, §5.3). Original: (sp-qa, §5.1.2) No method retries one destination (canon C59, EC-15), sets retention (canon V85) or reports archive protection before an identity is supplied (canon V70 "Protection" row). Confirm that a full new run is the retry, retention is read-only in M2, and add or waive protection detection.
- [x] **OQ-38** — [RESOLVED] `Publisher::prune` re-checks this run's copy by size and SHA-256 before pruning, deletes only files that match their record, and marks absent or changed ones `failed(MISSING_OR_CHANGED)` (§5.2, EC-45). Original: (sp-qa, FR-32) Retention works from records. State that pruning verifies a kept copy still exists with the recorded hash, so that externally removed files cannot lead to deleting the last real copy.
- [x] **OQ-39** — [RESOLVED] Adopted: `verify_staged` requires ledger rows equal to the embedded chain and the schema fingerprint (defined in §5.2) equal to the embedded value, otherwise `IntegrityFailed` (§5.1.3, §5.1.5). Original: (sp-qa, FR-34, security) `verify_staged` checks no schema fingerprint or ledger checksum, so a self-consistent hostile archive can carry triggers or views that run on later writes. Proposed: require both and reject with `IntegrityFailed`. Recommended before tranche (c).
- [x] **OQ-40** — [RESOLVED] `stage_restore` checkpoints and hashes the staged database into `staged_restore.staged_db_sha256`; activation re-checks it and the files digest before the audit append (§4.3, §5.2, EC-47). Original: (sp-qa, §4.3) Activation re-hashes staged files "against the recorded manifest hash", but staging migration and the audit append change the database. Record the post-verification hash and re-hash before appending.
- [x] **OQ-41** — [RESOLVED] Missing database file: copy-aside copies what exists, records the absent files and completes, so restore and create are allowed; `RegistryDamaged`: copy-aside of `profile.sqlite` only, create and restore refused with `DATASET_DAMAGED`, manual recovery documented, nothing deleted (§4.3, EC-43, EC-44). Original: (sp-qa, FR-19) Behaviour of copy-aside, restore and create when the database file is missing, or `profile.sqlite` itself is damaged (`RegistryDamaged`), is not specified.
- [x] **OQ-42** — [RESOLVED] Synthetic archives carry `fixtures/fixture-manifest.json`, which restore places beside the database; the audit delta is exactly one `restore.activate` row, and fixture oracles never cover `audit_event` (§4.3, §5.1.5, §5.5). Original: (sp-qa, FR-22, MC-01) **Blocks the tranche (c) acceptance oracle.** `fixture-manifest.json` is not in the archive layout, so `check` cannot run on a restored dataset, and restore adds audit rows that change `audit_event` counts. Include the manifest in the archive or define MC-01 as comparison with the source manifest and state the audit delta.
- [x] **OQ-43** — [RESOLVED] Clause dropped: network-share detection is deferred (parent NFR-09 / FR-SEC-01 network part), and the §7.3 FR-20 row now covers the Unix-permission half only. Original: (sp-qa, FR-20) §7.3 expects a "detected network share" to be restricted or refused, but §4-§5 define no detection. No test is defined for that half of the row; only the Unix permission half is covered. Add detection to the design or drop the clause (parent NFR-09).
- [ ] **OQ-44** — [OQ-CANON-GAP] (sp-qa) §7.3 rows marked CANON GAP cannot be judged for canon compliance until the OQ-27 amendments land; until then they assert only canon components and behaviour. V139 has no mockup and V70, V124, V126 mockups are stale.
- [ ] **OQ-45** — (sp-qa, FR-36) [ASSUMED] Local opt-out `WL_ALLOW_MISSING_AGE=1` (7.2) exists only until the rebuilt container ships `age`; remove it then.

Ratified by the owner and therefore not open: parent OQ-07 (integer minor units, exact decimal rates and quantities), OQ-08 (lock file plus SQLite locking), OQ-10 (unknown legacy values raw, needs-review, read-only).

---

## 9. Glossary

**Conditional** — omit this section if `parent_spec` is set and its §9 covers every domain term used in this spec.

<!-- If a parent_spec exists, inherit its glossary (spec §9).
     Only add terms here that are new to THIS spec or that refine
     a parent definition for this specific context.
     Do not redefine terms from the parent — reference them. -->


| Term | Definition |
|------|------------|
| | |
