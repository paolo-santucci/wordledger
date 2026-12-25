# Specification gap report

Read-only analysis of `docs/traceability/requirement-test-matrix.md` against `docs/wordledger-product-spec-v0.18.md`, produced on 2026-12-23. Nothing in the code or the matrix was changed to produce it.

## What this report is, and is not

- It is a reading of the matrix. A row is **PASS** when the matrix records evidence for it, **PARTIAL** when only part of the evidence is recorded, **PLANNED** when none is, and **FAIL** when the matrix records a failing check.
- Every FR and NFR id found in the specification has a row in the matrix, so no requirement is missing from the matrix itself.
- It does **not** show that a PARTIAL row is a missing feature. Many PARTIAL rows list a `planned:` test that was never written, or point at a run log older than the CI jobs that now pass. Only the spot checks in the section "Verified against the code" were confirmed against the repository.

## Totals

| Status | Rows |
|---|---|
| PASS | 37 |
| PARTIAL | 191 (108 list at least one `planned:` item, 83 do not) |
| PLANNED | 21 (15 post-MVP by design, 3 owner-gated M7, 3 MVP) |
| FAIL | 1 |

## Verified against the code

| Claim | Result |
|---|---|
| TO3000 mapped rows (clients, jobs, invoices, payments) are loaded into the business tables | **Loaded, on synthetic data.** `crates/migration/src/records` converts the staged rows and `crates/persistence/src/import_load.rs` loads them with the provenance; `fr_mig_02_activated_records_are_browsable` reads them back after activation. Projects, quote lines, discounts and taxes are mapped too; credit notes, refunds and payment fees are not. See the migration guide. |
| An activated import is registered as origin `imported` | **No.** It is registered as `restored`: the registry CHECK has no `imported` value (`import_activation.rs`, marked BLOCKER). |
| The real 5D column mapping exists | **Yes, on synthetic data.** `crates/migration/mapping/to3000.v1.json` was written from the owner's list of the 125 tables of `TO30005D`: 10 tables become records, 23 are kept unchanged, 5 are excluded, and the others (suppliers, layouts, settings) are not exported. `fr_mig_01_the_bundled_sheet_loads_the_5d_tables` loads synthetic files with those names. The export queries (`docs/migration/to3000-export.sql`) and the real data have not been tried. |
| Drag and drop of files (FILE-T01, spec §11 Windows integration) | **Not implemented.** No use of `dropped_files` or `hovered_files` in `apps/gui/src`. |
| NFR-07 forbids unwrap/expect in production code | **No automated guard found.** No `unwrap_used` lint, and no check in `tests/check_architecture.py`. CI runs `cargo clippy -D warnings` only. |
| veraPDF validation of PDF/A output (FR-TPL-11, TPL-T08) | **Not wired.** No veraPDF reference in `.github` or `scripts`. |
| SBOM (NFR-11) | **Not produced.** No SBOM or CycloneDX reference in the repository. |
| VC++ runtime bundled with the installer (FR-BUILD-02) | **Not bundled.** Nothing in `packaging`, `scripts` or `.github`. |
| Offline evidence (FR-ARCH-05, NFR-04) | **Probably stale in the matrix.** CI has an `offline` job with strace, and it passes. The matrix text still says it waits for a CI run. |
| Pinned Typst CLI recompile (FR-TPL-17, TPL-T02) | **Probably stale in the matrix.** `ci.yml` installs Typst CLI 0.14.2 with a pinned checksum. |

## A. Genuinely missing or failing (confirmed above)

- FR-BUILD-02: VC++ runtime, upgrade and data-retention checks.
- NFR-07, NFR-11, FR-TPL-11 / TPL-T08, FILE-T01 as above.
- Known issues from the README and STATUS.yaml: CJK text does not render in PDFs and previews; proposal execution is not one transaction with its business write; 125 `CANON GAP` markers have no owner decision.

## B. Owner-gated (M7)

These need the sanitized 5D dataset, a Windows 11 machine, or a native Italian reviewer.

| Requirement | Milestone | Status | What the matrix still lists as planned |
|---|---|---|---|
| FR-BUILD-02 | M1; M7 | FAIL | - |
| FR-MIG-04 | M7 | PLANNED | owner-assisted MDF/BAK restore to a separate instance enumerates schema before mapping |
| FR-MIG-06 | M7 | PLANNED | reconciliation matches every listed entity, total, balance, number and file hash |
| FR-TEST-04 | M7 | PLANNED | the native-CI release candidate passes the physical Windows 11 gate with checksums recorded |

## C. Post-MVP by design

| Requirement | Milestone | Status | What the matrix still lists as planned |
|---|---|---|---|
| SEC-T01 | post-MVP | PLANNED | encrypted profiles resist plain SQLite and wrong keys with no plaintext in journal, WAL or logs |
| SEC-T02 | post-MVP | PLANNED | OS-key and password unlock work and every unlock failure fails closed |
| SEC-T03 | post-MVP | PLANNED | a fresh machine recovers all data with the protected key and standard tools |
| SEC-T04 | post-MVP | PLANNED | interrupted encryption enable, disable or rotate keeps one verified recoverable database |
| SEC-T05 | post-MVP | PLANNED | all nine modes enforce both access and unlock, including lock during requests |
| SEC-T06 | post-MVP | PLANNED | CLI, MCP, imports and restored settings cannot change encryption or policy |
| SVC-T01 | post-MVP | PLANNED | an untrusted OS identity cannot read or replace DB, policy, keys, files or service binaries |
| SVC-T02 | post-MVP | PLANNED | spoofed roles, PIDs, endpoints and messages are denied by OS identity checks |
| SVC-T03 | post-MVP | PLANNED | isolated caller identities enforce nine combinations with no direct backend fallback |
| SVC-T04 | post-MVP | PLANNED | service restart, revocation and retry cause no duplicate or unauthorized commit |
| SVC-T05 | post-MVP | PLANNED | Windows service and Flatpak host companion install, upgrade and remove with least privilege |
| SVC-T06 | post-MVP | PLANNED | SQLCipher upgrade, recovery and rotation expose no raw key to clients |
| SVC-T07 | post-MVP | PLANNED | interrupted or wrong-key migration keeps a recovery path without plaintext downgrade |
| SVC-T08 | post-MVP | PLANNED | malformed IPC, replay, traversal and symlinks are bounded and denied |
| SVC-T09 | post-MVP | PLANNED | local and IPC backends return identical results, revisions and errors |

## D. MVP rows with no recorded evidence at all

| Requirement | Milestone | Status | What the matrix still lists as planned |
|---|---|---|---|
| ACCESS-T08 | M6 | PLANNED | restore, migration and dataset replacement never activate imported policy |
| FIN-T09B | n/a | PLANNED | a deleted or voided number is never reallocated, rejecting the recorded TO3000 reuse |
| PROP-T06 | M6 | PLANNED | local and IPC backends give identical proposal results and reject spoofed approval |

## E. PARTIAL rows that still list a `planned:` item

Probably most of this list is a mix of missing tests and stale evidence. Each row needs a decision: write the test, or record the CI job that now covers it.

| Requirement | Milestone | Status | What the matrix still lists as planned |
|---|---|---|---|
| ACCESS-T01 | M6 | PARTIAL | all nine modes enforce independently on the full catalogue while the GUI stays usable |
| ACCESS-T02 | M6 | PARTIAL | disabled startup, direct calls and stale sessions reach no business data |
| ACCESS-T03 | M6 | PARTIAL | read-only permits only allowlisted reads and CLI exports or backup and denies restore and writes |
| ACCESS-T04 | M6 | PARTIAL | Read and write still enforces domain checks and confirmations on invalid financial actions |
| ACCESS-T05 | M6 | PARTIAL | flags, environment variables, API and imported settings cannot change a mode |
| ACCESS-T06 | M6 | PARTIAL | both modes persist across GUI restart and invalid policy fails closed |
| ACCESS-T07 | M6 | PARTIAL | downgrade during a session or mutation allows no later commit or partial write |
| ACCESS-T09 | M6 | PARTIAL | Windows and Flatpak CLI and MCP entry points enforce the same policy with structured errors (packaged-gates job run) |
| ACCESS-T10 | M6 | PARTIAL | installed executables share one profile and fail closed on incompatible or missing policy |
| AUTH-T02 | M3; M6 | PARTIAL | managed-file publication also respects a restrictive acknowledgement across processes |
| AUTH-T04 | M3; M6 | PARTIAL | responsive GUI under revocation stress and repetition on Windows and Flatpak |
| AUTH-T05 | M3; M6 | PARTIAL | WAL and SHM recovery and backup and export classification are verified |
| AUTH-T06 | M3; M6 | PARTIAL | downgrade during export, backup, batch and file operations publishes nothing afterwards |
| AUTH-T07 | M3; M6 | PARTIAL | conformance of every operation family against the mock |
| AUTH-T08 | M6 | PARTIAL | portable restore excludes policy from the restored dataset |
| BAK-T01 | M2 | PARTIAL | scheduled and manual backups reach local, OneDrive and Dropbox folders with matching checksums |
| BAK-T02 | M2 | PARTIAL | offline, denied, partial, disk-full and killed runs accept no corrupt archive and keep the last copy |
| BAK-T03 | M2 | PARTIAL | age or rage decrypts and verifies archives, wrong identity fails and no plaintext is published |
| BAK-T04 | M2; M5 | PARTIAL | a backup taken while an issue commits and a working copy is written, reconciled exactly |
| BAK-T05 | M2; M5 | PARTIAL | cross-OS restore of documents and payloads, and the encrypted archive |
| BAK-T06 | M2 | PARTIAL | retention with failures protects the last verified copy and never claims upload |
| BAK-T07 | M2; M3 | PARTIAL | external scheduled backup with CLI disabled cannot bypass policy and the miss is reported |
| BAK-T08 | M2 | PARTIAL | archive plus keys and standard tools recover data and tampered archives are rejected |
| BAK-T09 | M2 | PARTIAL | onboarding defaults to 24 hours and encryption and warns until a verified backup |
| BAK-T10 | M2 | PARTIAL | overdue run, 48-hour warning and 14/8/12 retention behave under a test clock |
| BAK-T11 | M2 | PARTIAL | failed pre-operation backup blocks destructive activation and preserves prior data |
| CAP-T01 | M6 | PARTIAL | registry coverage across nine modes leaves no unclassified field or alias |
| CAP-T02 | M6 | PARTIAL | nested forbidden MCP fields are rejected with no partial change |
| CAP-T03 | M6 | PARTIAL | MCP finalization, posting, VOID and maintenance attempts are denied directly and indirectly |
| CAP-T04 | M6 | PARTIAL | read-only allows only pure simulation and external CLI output |
| CLI-T01 | M6 | PARTIAL | CLI in PowerShell, cmd and Flatpak behaves synchronously with redirected streams |
| CLI-T02 | M6 | PARTIAL | hierarchical commands keep JSON and CSV identifiers stable across locales with every exit code |
| CLI-T03 | M6 | PARTIAL | confirmed plan executes once, a stale plan and a mismatched key are rejected with no number gap on every finance operation |
| DIST-T01 | M7 | PARTIAL | the CI installer installs and upgrades without elevation and uninstall keeps data on physical Windows |
| DIST-T02 | M6 | PARTIAL | Flatpak install and update work offline with the same policy, no telemetry and redacted diagnostics (flatpak and offline jobs) |
| FILE-T01 | M5 | PARTIAL | drag and drop of a file onto a record (the GUI takes typed paths) |
| FR-ARCH-01 | M3 | PARTIAL | MCP exposes the business operations through the same contract and no adapter holds financial formulas, filesystem mutation or policy logic |
| FR-ARCH-02 | M3 | PARTIAL | a test that an unclassified operation is denied |
| FR-ARCH-03 | M1 | PARTIAL | CI rejects injected transport, UI, database and platform dependencies in domain and application crates |
| FR-ARCH-04 | M2 | PARTIAL | application services own transaction lifetime and authorization checkpoints and no adapter keeps a connection across a user action |
| FR-ARCH-05 | M6 | PARTIAL | strace -f -e trace=network session of the packaged app in the offline job |
| FR-BAK-01 | M2 | PARTIAL | a failing destination leaves other copies and their protection status intact |
| FR-BAK-02 | M2 | PARTIAL | a test clock shows the 24-hour schedule, missed-run notice and startup retry under interface policy |
| FR-BAK-03 | M2 | PARTIAL | local and cloud-folder archives are age-encrypted by default and disabling needs a warned GUI choice |
| FR-BAK-04 | M2 | PARTIAL | interrupted publication leaves no accepted partial archive and never overwrites |
| FR-BAK-05 | M2 | PARTIAL | each destination reports pending, verified, failed or remote-unknown and never claims upload |
| FR-BAK-06 | M2 | PARTIAL | 14 daily, 8 weekly and 12 monthly retention never removes the last verified copy |
| FR-BAK-07 | M2 | PARTIAL | onboarding allows deferral and the warning persists until one backup verifies |
| FR-BAK-08 | M2; M7 | PARTIAL | recovery succeeds with age or rage, ZIP and SQLite tools only, in both languages and both systems |
| FR-BAK-09 | M2 | PARTIAL | recursive destinations are refused and 48 hours without a verified backup raises a warning |
| FR-CLI-02 | M3 | PARTIAL | idempotency of financial records once invoices and payments exist |
| FR-DATA-01 | M2 | PARTIAL | migrations apply forward from each older schema, verify checksums and refuse writes on a newer schema |
| FR-DATA-02 | M2 | PARTIAL | migration or restore over active data is blocked when the pre-operation backup cannot be verified |
| FR-DATA-03 | M2 | PARTIAL | a second interface gets an actionable failure while migration, restore, backup publication or activation holds the lock |
| FR-DATA-04 | M2 | PARTIAL | snapshots taken through the SQLite Backup API stay consistent under concurrent writes |
| FR-DATA-05 | M2 | PARTIAL | a portable ZIP contains every listed artefact with matching SHA-256 manifest and no secret or interface policy |
| FR-DATA-06 | M2 | PARTIAL | restore activates only after hash, schema, count and relationship checks in staging and keeps the prior profile |
| FR-DATA-07 | M2 | PARTIAL | no acknowledged write is lost across process kill, disk full, permission denial, corruption and interrupted backup |
| FR-DATA-08 | M2; M4 | PARTIAL | a test named for FR-DATA-08 proves financial corrections are audited without payloads |
| FR-DOM-01 | M2 | PARTIAL | property tests show money keeps its currency scale with checked conversion and rounding and no float path |
| FR-DOM-02 | M2 | PARTIAL | a fixed injected Clock drives business dates and no production path reads a hard-coded date |
| FR-DOM-03 | M2 | PARTIAL | unknown legacy enum, currency, fee kind and status survive load and ordinary save unchanged, flagged and read-only |
| FR-DOM-04 | M2; M4 | PARTIAL | a test named for FR-DOM-04 proves an issued document number is never reallocated |
| FR-FILE-03 | M5 | PARTIAL | the same refusals under native Windows (junctions, reparse points, reserved names) in CI |
| FR-FIN-02 | M4 | PARTIAL | a voided invoice retains its rendered original (documents are M5) |
| FR-FIN-10 | M4 | PARTIAL | cross-currency payment and refund tests named for FR-FIN-10 covering stored rate snapshots, cross rate and confirmation |
| FR-I18N-04 | M5; M6 | PARTIAL | native Italian review of the new strings (OQ-17, OQ-02) |
| FR-SEC-01 | M2 | PARTIAL | the database is plain SQLite in a per-user non-synced directory, documented, with no fake encryption control |
| FR-TEST-01 | M2 | PARTIAL | a fixed seed reproduces the documented dataset sizes and a manifest of counts and known values |
| FR-TEST-02 | M2 | PARTIAL | diagnostics CLI asserts every oracle and exposes six commands with stable JSON and exit codes |
| FR-TPL-11 | M5 | PARTIAL | veraPDF 2u run on a real issued invoice and credit note with tool, version, profile and report hash recorded |
| FR-TPL-14 | M5 | PARTIAL | the memory and time limits and the hostile corpus on native Windows (Job Object backstop) |
| FR-TPL-17 | M5 | PARTIAL | the exported bundle recompiled with the stock Typst CLI 0.14.2 on Linux and Windows (CI step added, not run) |
| FR-WF-02 | M3 | PARTIAL | old records stay billable in every mode once invoicing exists |
| FR-WF-03 | M3 | PARTIAL | posted-document constraints and no folder relocation once documents and folders exist |
| FR-WF-05 | M3 | PARTIAL | assigning a special status leaves structural state unchanged and completion stays independent of invoicing and payment |
| MCP-T01 | M6 | PARTIAL | stdio MCP on both platforms starts without GPU or window, keeps stdout clean and closes cleanly |
| MCP-T02 | M6 | PARTIAL | with a live GUI process, disabling MCP stops commits without ending the GUI |
| MCP-T03 | M6 | PARTIAL | pagination, bounds and structured errors hold across the full tool catalogue |
| MCP-T04 | M6 | PARTIAL | no tool, preview or resource returns attached-file content or arbitrary paths |
| NFR-01 | M2; M3; M4; M5; M6 | PARTIAL | frame rate, sort, filter, UI-thread blocking and idle CPU thresholds on a real display (native-perf job) |
| NFR-02 | M2; M4; M7 | PARTIAL | kill, disk-full, permission and corruption suites leave a verified recoverable copy and a diagnostic |
| NFR-03 | M2; M5; M6 | PARTIAL | secret-free logs, arguments and archives across every operation |
| NFR-04 | M6 | PARTIAL | an observed offline session of every MVP workflow makes zero outbound connections (offline job) |
| NFR-05 | M1; M3; M6 | PARTIAL | names, roles, values, non-colour status, contrast and 200 percent scaling pass with Narrator/NVDA and Orca (native-a11y job) |
| NFR-06 | M3; M6; M7 | PARTIAL | a native Italian reviewer signs off every surface |
| NFR-07 | M1; M3; M4 | PARTIAL | a check forbids unwrap on user input |
| NFR-08 | M2; M5 | PARTIAL | two machines produce a byte-identical fixture manifest, rendering is identical on Linux and Windows and Flatpak sources are vendored |
| NFR-10 | M2; M7 | PARTIAL | a restore drill into a separate dataset and independent decryption succeed for each profile |
| NFR-11 | M1; M5; M7 | PARTIAL | SBOM and native runtime coverage in the release inventory |
| OTHER-T01 | M6 | PARTIAL | dashboard, filters and search work without indexing attachments or altering financial state |
| OTHER-T02 | M6 | PARTIAL | time tracking recovers from crash, audits corrections and totals reconcile |
| OTHER-T03 | M6 | PARTIAL | knowledgebase reconciliation and calendar views with reminders work |
| OTHER-T04 | M6 | PARTIAL | CSV/XLSX import and export handle errors and permissions and statements reconcile |
| PROP-T01 | M6 | PARTIAL | simulating or saving a EUR 1,200 proposal has no financial effect and Read-only cannot create |
| PROP-T02 | M6 | PARTIAL | only explicit GUI approval executes the exact unmodified proposal |
| PROP-T03 | M6 | PARTIAL | expiry, revision, profile and revocation changes permanently block execution |
| PROP-T04 | M6 | PARTIAL | concurrent approval and crash yield at most one business action |
| PROP-T05 | M6 | PARTIAL | backup and restore keep proposal history without restoring execution authority |
| SEC-T00 | M2 | PARTIAL | the database opens with standard SQLite tools, has per-user permissions and no encryption controls |
| TPL-T02 | M5 | PARTIAL | an imported then exported template compiled with the stock Typst CLI 0.14.2 (CI step added, not run) |
| TPL-T08 | M5 | PARTIAL | veraPDF 2u validation of real issued PDFs recorded with tool, version and report hash |
| TPL-T12 | M5 | PARTIAL | recreation of the owner active legacy templates from private data (M7, owner-gated) |
| TPL-T13 | M5 | PARTIAL | Windows to Linux and Linux to Windows restore of an archive holding documents, with the age-encrypted variant |
| TPL-T16 | M5 | PARTIAL | Disabled and Read-only refuse every M5 issue, document and template mutation through the mode matrix |
| WF-T01 | M3 | PARTIAL | invoice eligible jobs across projects |
| WF-T02 | M3 | PARTIAL | creation rules through MCP server tools and billing of old records |
| WF-T03 | M3 | PARTIAL | financial locks and immutable historical documents |

## F. PARTIAL rows with nothing planned listed

These have recorded evidence that is incomplete or older than the current run. They need a refresh of the evidence column.

- FIN-FX-T01 (M4)
- FIN-FX-T02 (M4)
- FIN-FX-T03 (M4)
- FIN-FX-T04 (M4)
- FIN-FX-T05 (M4)
- FIN-FX-T06 (M6)
- FIN-FX-T07 (M4)
- FIN-FX-T08 (M4)
- FIN-FX-T09 (M4)
- FIN-FX-T10 (M4)
- FIN-FX-T11 (M4)
- FIN-FX-T12 (M4)
- FIN-FX-T13 (M4)
- FIN-FX-T14 (M4)
- FIN-FX-T15 (M4)
- FIN-FX-T16 (M4)
- FIN-FX-T17 (M4)
- FIN-FX-T18 (M4)
- FIN-FX-T19 (M4)
- FIN-FX-T20 (M4)
- FIN-T01 (M4)
- FIN-T02 (M4)
- FIN-T03 (M4)
- FIN-T04 (M4)
- FIN-T04B (M4)
- FIN-T05 (M4)
- FIN-T05B (M4)
- FIN-T06 (M4)
- FIN-T07 (M4)
- FIN-T08 (M4)
- FIN-T09A (M4)
- FR-ARCH-06 (M6)
- FR-BUILD-03 (M1; M7)
- FR-CAP-01 (M6)
- FR-FILE-06 (M5)
- FR-FIN-01 (M4)
- FR-FIN-03 (M4)
- FR-FIN-04 (M4)
- FR-FIN-05 (M4)
- FR-FIN-06 (M4)
- FR-FIN-07 (M4)
- FR-FIN-08 (M4)
- FR-FIN-09 (M4)
- FR-FIN-11 (M4)
- FR-FIN-12 (M4)
- FR-FIN-13 (M4)
- FR-FIN-14 (M4)
- FR-FIN-15 (M4)
- FR-FIN-16 (M4)
- FR-I18N-01 (M6)
- FR-I18N-02 (M6)
- FR-I18N-03 (M6)
- FR-I18N-05 (M6; M7)
- FR-MCP-01 (M6)
- FR-MCP-02 (M6)
- FR-MIG-01 (M6)
- FR-MIG-02 (M6)
- FR-MIG-03 (M6)
- FR-MIG-05 (M6)
- FR-OTHER-01 (M6)
- FR-OTHER-02 (M6)
- FR-OTHER-03 (M6)
- FR-OTHER-04 (M6)
- FR-OTHER-05 (M6)
- FR-OTHER-06 (M6)
- FR-PROP-01 (M6)
- FR-PROP-02 (M6)
- FR-TEST-03 (M1)
- FR-TPL-13 (M5)
- FR-TPL-18 (M5)
- FR-UX-01 (M6)
- FR-UX-02 (M6)
- FR-UX-03 (M6)
- FR-UX-04 (M6)
- FR-UX-05 (M6)
- I18N-05 (M6)
- NFR-09 (M6; M7)
- TPL-T01 (M5)
- TPL-T04 (M5)
- TPL-T09 (M5)
- TPL-T10 (M5)
- TPL-T11 (M5)
- TPL-T15 (M5)

## Suggested next steps

1. Export the sanitized `TO30005D` dataset, give the quote statuses a meaning in the mapping sheet and reconcile the result (FR-MIG-06).
2. Refresh the matrix: record the CI jobs that now pass (offline, native a11y and performance, packaged gates, cross-OS restore) so that group E and F shrink to real gaps.
3. Close the small confirmed gaps: unwrap guard, SBOM, veraPDF job, VC++ runtime, file drag and drop.
4. Hand the owner-gated list (B) to the owner with the dates the dataset and the Windows machine are needed.
