> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-SPEC] WordLedger M5: folders, documents and templates

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_spec: docs/specs/lp-20261207-wordledger-mvp-spec.md
milestone: 5
```

**Date**: 2026-12-14
**Authors**: sp-pm · sp-architect · sp-qa
**Approved by**: pending
**Status**: archived
**Archived-date**: 2026-12-16
**Plan ref**: `docs/plans/sp-20261214-wordledger-m5-files-documents-plan.md`

---

## 1. Context & Problem

<!-- OWNER: sp-pm. No other agent modifies this section.
     Why does this work exist? What user or system problem does it solve?
     Be specific: who is affected, how often, what breaks or is missing.
     If parent_spec is set, ground this section in the parent's §1 and the
     relevant milestone's FRs — do not reinvent context. -->

WordLedger's single user, a translation business owner, handles files for every client and job and issues documents for every quote, invoice and credit note. After M4 the app records authoritative financial values but cannot organize a job folder, attach a file or produce a single document: an issued invoice exists only as data. This milestone delivers parent Phase 5: folder automation, managed/linked files and the Typst pipeline through immutable, validated issuance.

**Current gaps** (code assessment, 2026-12-14):

- The render worker is a label-only smoke stub that no app calls, with no preview, PDF/A, cancellation or memory limit.
- The default Typst library exposes a WebAssembly `plugin` function that file denial does not cover.
- No issuer identity is stored, and issued invoices freeze neither issuer nor document language.
- Backup assumes empty document and template sections and has file-consistency defects that real files would expose (restore failing after a successful backup).
- There is no managed-path safety layer, linked/missing file state, file chooser, OS open/print or trash facility, and no PDF/A validator.

**Success criteria** (parent plan): MC-01 an issued invoice renders from its frozen snapshot in Italian and English with identical amounts, is independently validated as PDF/A-2u and reproduces from the stored bundle; MC-02 sandbox escape, traversal, network, plugin and timeout attempts are denied, with evidence; MC-03 regeneration produces a distinct rendition and never replaces the original.

**In scope**: parent FR-FILE-01..06, FR-TPL-01..18 and FR-I18N-04, with their GUI surfaces; the issuer identity and frozen print facts those require; and the backup corrections needed to carry real files. Risks AR-06 (worker bounds and validation) and AR-17 (validator packaging).

**Out of scope**: full CLI/MCP catalogue and Action Proposals, knowledgebase, import/export features, grid completion, packaging and TO3000 import (M6/M7); FatturaPA/SDI and legal preservation; ODT/DOCX output, WYSIWYG design, integrated PDF viewer or print engine; attachment content indexing; bundling or downloading a validator.

**Binding constraints**: parent §5.3, notably: adapters hold no SQL, formulas or filesystem mutation; posted history is immutable; long render and validation work does not hold the dataset lock or authorization guard; preview never allocates a number; synthetic fixtures only; closing M5 leaves no M5 requirement merely planned in the traceability matrix.

---

## 2. Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Each requirement: one sentence, uniquely identified, testable (pass/fail).
     Priority column is the single authority — do not use RFC 2119 verbs
     (SHALL/SHOULD/MAY) in the requirement text. -->

| ID | Requirement | Priority | Traces |
|----|-------------|----------|--------|
| FR-01 | The user configures one Business root under which client/prospect, project and independent-job folders are created idempotently, on demand or at record creation, with the default layout (client: Prices, Quotes, Invoices, Credit notes, Payments, Refunds, Projects, Jobs; project and job: Incoming, Work, Outgoing; root: Expenses, Knowledgebase). | Must | FR-FILE-01 |
| FR-02 | The user customizes folder templates and folder names without changing record identifiers or moving folders that already exist. | Must | FR-FILE-01 |
| FR-03 | A file or folder is associated with a record as managed (copy by default, or explicit move) or linked (explicit), and an existing folder is adopted without relocating its content. | Must | FR-FILE-02 |
| FR-04 | The backup inventory contains every managed file and the content of a linked file only when the user has explicitly selected it. | Must | FR-FILE-02 |
| FR-05 | Managed paths are stored relative to the Business root, and an operation whose path is Windows-unsafe, case-fold colliding, traversing or escaping through a symlink or reparse point is refused before any change. | Must | FR-FILE-03 |
| FR-06 | A file operation that meets an existing target leaves it unchanged until the user chooses an explicit resolution. | Must | FR-FILE-03 |
| FR-07 | Business-root relocation and bulk rename offer a dry run and a journaled execution that resumes or rolls back after interruption and keeps every original until its copy is verified. | Must | FR-FILE-04 |
| FR-08 | A rescan reports new, modified, missing and possibly moved files, keeps the association of a missing file with a relink action, and applies no uncertain rename without user confirmation. | Must | FR-FILE-05 |
| FR-09 | Removing a link leaves the external original in place, while deleting a file requires confirmation, uses the OS trash and warns before any permanent deletion. | Must | FR-FILE-06 |
| FR-10 | No file operation overwrites or deletes a finalized PDF or snapshot, and an altered or missing one is reported as an integrity incident with the expected hash and a recovery route. | Must | FR-FILE-06 |
| FR-11 | A backup of a profile holding managed files, templates and issued documents restores and verifies completely, including with identical files attached twice, stray partial files or a file being added during the backup. | Must | FR-FILE-06, FR-TPL-12, FR-TPL-13 |
| FR-12 | Every document is rendered from a versioned JSON snapshot by the separate internal Typst worker, with no compiler in the GUI process and no bundled general-purpose compiler. | Must | FR-TPL-01 |
| FR-13 | The private worker protocol is versioned and size-bounded, carries only approved source, snapshot, assets and options (no fonts: the worker uses the compiler's own), supports cancellation, and rejects malformed, oversize or version-mismatched messages. | Must | FR-TPL-02 |
| FR-14 | Compilation reads only the allowlisted immutable resource bundle and denies traversal, absolute paths, symlinks, filesystem discovery, database, environment, network, shell, package imports and WebAssembly plugins, including the built-in plugin function. | Must | FR-TPL-14 |
| FR-15 | A compilation exceeding its time, memory, page or output limit is terminated and reaped, its staging is cleaned and previously stored output is unchanged. | Must | FR-TPL-14 |
| FR-16 | A template is a portable directory with a template.json manifest, typed parameters, localized metadata and relative paths, exported as a ZIP and imported only after full validation. | Must | FR-TPL-03 |
| FR-17 | Each document type has a versioned JSON schema generated from typed DTOs, carrying canonical decimal strings and Rust-generated display strings, never JSON floats, with a variable reference that matches the schema. | Must | FR-TPL-04 |
| FR-18 | The core computes money, taxes, discounts, FX, rounding, numbers and totals before rendering, and no template action changes a stored accounting value. | Must | FR-TPL-05 |
| FR-19 | The user records the business issuer identity, and issuing a financial document freezes issuer, client, document language and every other printed fact, refusing issue when a required one is absent. | Must | FR-TPL-04, FR-TPL-12 |
| FR-20 | Each document type offers multiple templates resolved as explicit choice, then client default, then global default, and an incompatible or missing default is reported instead of silently replaced. | Must | FR-TPL-06 |
| FR-21 | Italian and English built-in templates with synthetic sample snapshots generate every required type (price list, quotation, project and job confirmation, invoice, credit note, payment and refund summary, client account statement), in a language independent of the interface language. | Must | FR-TPL-07 |
| FR-22 | Basic customization edits only declared parameters, validates their ranges, previews, resets to defaults and saves a new version without rewriting Typst source. | Must | FR-TPL-08 |
| FR-23 | The advanced editor provides Typst highlighting, template-local file navigation, the variable reference and validation diagnostics with file and line. | Must | FR-TPL-09 |
| FR-24 | An external edit of a draft is reloaded only on explicit action with conflict detection, and only a successfully validated draft is promoted to an immutable version. | Must | FR-TPL-09 |
| FR-25 | Preview renders CPU raster pages with multipage navigation, zoom, debounce, cancellation, bounded caches and stale-result suppression, using the same compiler and snapshot as export. | Must | FR-TPL-10 |
| FR-26 | Preview allocates no number, issues nothing and changes no business record. | Must | FR-TPL-10, FR-TPL-15 |
| FR-27 | Finalized invoices and credit notes default to PDF/A-2u whose independent validation result is recorded, and a failed or unavailable validation blocks issue as verified PDF/A. | Must | FR-TPL-11 |
| FR-28 | The user can explicitly choose ordinary PDF for one specific document, and the choice and actual format are recorded without any PDF/A claim. | Must | FR-TPL-11 |
| FR-29 | Every issued document stores its original PDF bytes and an immutable snapshot of JSON, parameters, template sources, assets, packages, hashes, the identity of the compiler's font set (version and hash), compiler version, locale and validation result. | Must | FR-TPL-12 |
| FR-30 | Regeneration produces a distinct rendition with its own provenance and never replaces the original. | Must | FR-TPL-12 |
| FR-31 | A used template version is immutable, rollback selects a prior version, built-in originals cannot be overwritten and historical sources and assets are never garbage-collected. | Must | FR-TPL-13 |
| FR-32 | Preview, draft save, issue, regeneration and print are separate actions, and every issue path (GUI, CLI, batch) coordinates numbering, business commit and publication through one idempotent journal that recovers after interruption without a duplicate issue or an issued record lacking its PDF. | Must | FR-TPL-15 |
| FR-33 | Publication revalidates business revision and authorization and commits only if the allocated document number equals the number printed in the stored PDF. | Must | FR-TPL-15 |
| FR-34 | A legacy RTF template or generated document is preserved byte for byte and catalogued, and assisted recreation maps supported constructs, lists unmapped ones and retains the raw source. | Must | FR-TPL-16 |
| FR-35 | The user exports a standalone source/data bundle with the issued PDF where one exists, manifest, checksums and compilation instructions, which compiles offline with an independent Typst CLI of the pinned version on Linux and Windows, with system fonts ignored, using the compiler's built-in fonts. | Must | FR-TPL-17 |
| FR-36 | A completed PDF is opened and printed through OS facilities (portals on Flatpak), an unavailable handler is reported with export offered, and the stored bytes stay unchanged. | Must | FR-TPL-18 |
| FR-37 | The same frozen invoice rendered in Italian and English yields identical authoritative amounts, taxes, discounts, FX and totals. | Must | FR-I18N-04 |
| FR-38 | The GUI provides file browsing, association, reconciliation, removal, relocation and folder-settings surfaces as specified by the UI canon. | Must | FR-FILE-01..06 |
| FR-39 | The GUI provides template catalogue, defaults, customization, source editing, version history, bundle import/export and legacy mapping surfaces as specified by the UI canon. | Must | FR-TPL-03, FR-TPL-06..09, FR-TPL-13, FR-TPL-16 |
| FR-40 | The GUI provides generate, preview, issuance review, validation result, ordinary-PDF confirmation and issued-archive surfaces as specified by the UI canon. | Must | FR-TPL-10..12, FR-TPL-15, FR-TPL-18 |

Priority key: **Must** blocks acceptance. All are Must because every traced parent FR is Must.

---

## 3. Non-Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Omit rows that do not apply — do not fill placeholder rows. -->

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-M5-01 | Performance (NFR-01) | UI thread stays responsive during render, validation, rescan and relocation | No UI-thread block over 150 ms; cancel acknowledged within 1 s; preview debounce 300 ms [ASSUMED] |
| NFR-M5-02 | Performance (NFR-01) | Representative documents render promptly on the reference machine | 10-page invoice: preview first page <= 3 s p95, final PDF <= 5 s p95 [ASSUMED] |
| NFR-M5-03 | Security (NFR-03) | Compilation is resource-bounded | Wall clock 30 s, memory 1 GiB, 500 pages, PDF 50 MiB, request 64 MiB, diagnostics 64 KiB [ASSUMED] |
| NFR-M5-04 | Security (NFR-03) | Template and asset imports are bounded | ZIP <= 50 MiB expanded, <= 500 entries, <= 20 MiB per file [ASSUMED] |
| NFR-M5-05 | Security (NFR-03) | Sandbox and path protections hold with evidence | 100 % of hostile fixtures denied; 0 outbound connections; 0 host paths or payloads in logs |
| NFR-M5-06 | Security (NFR-03) | Every new backend operation is classified in the capability registry | 0 unclassified operations; MCP can perform 0 issue, override, delete, template-edit or default-change operations |
| NFR-M5-07 | Security (NFR-03) | Rendering does not delay policy revocation | Restrictive policy change acknowledged <= 3 s during a render; 0 publications after it [ASSUMED] |
| NFR-M5-08 | Reproducibility (NFR-08) | Rendering inputs are pinned and deterministic | Same snapshot, template and compiler give identical page count, extracted text and amounts on Linux and Windows; 0 network or host-font resolutions |
| NFR-M5-09 | Reproducibility (NFR-08) | Fixture and dependency determinism is preserved | Byte-identical fixture manifest on two machines; locked dependency graph; evidence records git SHA and toolchain |
| NFR-M5-10 | Licensing (NFR-11) | Compiler crates, the compiler's fonts and assets are inventoried and redistributable | 100 % of new dependencies, fonts and assets listed with licence; 0 fonts outside the compiler's set |
| NFR-M5-11 | Compatibility | Profiles and archives from M4 upgrade without loss | 100 % of pre-existing record counts and financial values unchanged (audit events may add the upgrade entry) |
| NFR-M5-12 | Localization | M5 strings and built-in templates are equivalent in Italian and English | 100 % catalogue key and placeholder parity in CI |

---

## 4. Architecture Overview

<!-- OWNER: sp-architect. Do not modify sections 1, 2, 3, 7, 8. -->

**Binding architecture decisions.** Every implementation task follows these. Assessment items B1–B6 are resolved as marked; assumptions are in §8 OQ-19 to OQ-30.

| ID | Decision | Resolves |
|----|----------|----------|
| AD-01 | **One content store, many references.** Every stored byte sequence (managed-file version, issued PDF, rendition, render snapshot, source bundle, template file, logo, legacy RTF, validator report) is a blob `files/<aa>/<sha256>` in the dataset directory, registered once in the new uncounted table `blob(sha256, byte_len)`. The Business root holds user-visible working copies only. Managed content is therefore backed up from the store, consistently with the database snapshot, never by walking the Business root. Issue never needs a Business root. | OQ-08, FR-04, FR-10, FR-11 |
| AD-02 | **Blob write discipline.** `BlobStore::put` writes to `<dataset>/blob-tmp/<random>` (outside `files/`), `sync_all`, re-hashes, then `hard_link`s into place (fails if the target exists, on both platforms), syncs the shard directory and removes the temporary file. An existing target is re-hashed: equal is deduplication, different is an `fs_incident` and `BLOB_INTEGRITY`. The `blob` row is inserted in the same transaction as its first referencing row; a file without a row is an orphan that backup ignores and `files.sweep_orphans` removes after 24 h. `ProfileArtifacts::write_content` uses `BlobStore`; `ProfileArtifacts::clear` is refused unless the dataset is synthetic. | B6 |
| AD-03 | **Backup and restore stage referenced blobs only.** `BackupWorkspace::stage_files` takes the distinct `(sha256, byte_len)` set from the *snapshot* database (`blob` at schema 6; distinct rows of `file` at 3–5), copies each blob from the store while hashing it, and fails the run with `BLOB_INTEGRITY` naming the hash on a missing or altered blob; it writes no business row, records the failure in the backup trail and keeps failing, fail-closed, until the blob is repaired. The recovery route is the existing staged restore of the latest verified archive that holds the blob (`document.verify` and V123 name it); no in-place blob repair exists in M5. Orphan and temporary files are not incidents. `BackupRunReport` gains `linked_content_missing: Vec<FileEntryId>` (`#[serde(default)]`): selected linked entries whose source is `missing` in the snapshot, with their last captured version included when one exists (OQ-33). Restore verification becomes set-based: the archive's `files/` entries equal the snapshot's referenced set and every entry hashes to its name. The `FileSummary` digest of `file` rows keeps its schema-3 definition, so archives of schema 3–5 still compare. Archive sections `documents`, `templates`, `assets`, `legacy` stay declared and empty: all content travels in `files/`. | B6, FR-11 |
| AD-04 | **Business root and folders.** The absolute Business-root path is a profile setting (`profile.sqlite`, GUI-only, not archived); business rows store paths relative to it, NFC, `/`-separated. Linked entries are the only absolute paths in business rows and never leave the backend through MCP. Folder templates (`fs_folder_template`) are created lazily with the defaults of FR-01 in the interface language at first use (OQ-09); `fs_record_folder` maps a record to its folder by stable record id, so renaming a template or a folder never changes an identifier. Creation is idempotent: an existing directory is accepted, nothing is moved. | FR-01–03 |
| AD-05 | **Path safety in two layers, before any change.** `wl_domain::files::RelPath` checks syntax (NFC, no empty, `.` or `..` component, no `\ : * ? " < > \|` or control character, no trailing dot or space, no Windows reserved name with or without extension, ≤ 255 UTF-16 units per component) and gives the fold key (NFC then full lower case). `wl_platform::managed_fs` resolves component by component without following links: a symlink, junction or other reparse point is `PATH_LINK_ESCAPE`; a sibling with the same fold key is `PATH_CASE_COLLISION`; Windows uses extended-length paths and reports paths over 32 000 units as `PATH_TOO_LONG`. Every publication is `create_new` on a temporary name plus no-replace `hard_link` or `rename` of a directory checked absent under the same journal step. | FR-05, FR-06 |
| AD-06 | **Journaled filesystem operations.** Relocation and bulk rename are `fs_operation` rows with one `fs_operation_step` per file or folder. The step state is committed *before* each filesystem action (intent) and after it (result). Relocation copies, verifies by hash, then switches the profile setting; originals are removed only by a later, explicit `files.cleanup_relocation` that moves them to the OS trash. Recovery runs at startup and before any files operation: all steps verified → finish forward; otherwise roll back by removing only files the journal created whose hash matches. | FR-07 |
| AD-07 | **Rescan never decides for the user.** `files.rescan` (Write) persists observed states: missing keeps the association with state `missing`; a modified non-protected managed file, or a modified linked file with `include_content = 1`, is captured as a new `file` version (old blob kept); `file.set_backup_inclusion(true)` captures immediately and is refused with `FILE_MISSING` when the source is missing; a modified or missing protected copy is an `fs_incident`; an untracked file in a record folder is reported `new`; a `new` file whose hash equals a missing entry's is a *move suggestion* only. `files.reconcile` applies explicit resolutions. Content is never indexed. | FR-08, FR-10 |
| AD-08 | **Worker protocol v2** (§5.3): one-shot child per request, binary framing over pipes, `deny_unknown_fields` headers, every size bounded on both sides, request id echoed, `CancelToken` polled every 5 ms by the client, kill then wait (reap) on cancel or deadline. The parent passes only resolved bytes (sources, assets, template fonts, `data.json`, `params.json`); the worker never receives a path, database location or environment variable. | B1, FR-12, FR-13 |
| AD-09 | **Restricted compiler world.** The worker builds `Library::builder().build()` and then redefines `plugin` in the global scope and in the `std` module scope to a native function that fails with `denied: plugin`. `World::file`/`source` answer only paths in the request map; a `FileId` with a package is `denied: package`; a missing path is `AccessDenied`; `today` returns the snapshot date; fonts are exactly `typst-assets 0.14.2`, never host fonts and never template files: import and promotion refuse any font file (by extension or by font magic) with the unsafe-entry error, and the worker refuses a request that carries one. Import and promotion also reject `.wasm` entries and any file starting with the WebAssembly magic `\0asm`. | B2, FR-14 |
| AD-10 | **Limits enforced twice.** In the worker: a counting global allocator refuses allocations beyond `memory_bytes` (1 GiB), writes the fixed marker `WL-LIMIT memory` to stderr without allocating and aborts; an OS backstop at 2× (Linux `setrlimit(RLIMIT_AS)` via `libc`, Windows Job Object `ProcessMemoryLimit` via `windows-sys`) is set before the request is read; pages and output size are checked after layout and export. In the client: wall clock (30 s, injectable), request (64 MiB), response and diagnostics bounds, cancellation. Every exceed is `RENDER_LIMIT{which}`; nothing is published from a failed render. | AR-06, FR-15, NFR-M5-03 |
| AD-11 | **Issuer and frozen facts.** `doc_issuer` (singleton, created lazily on first save) holds the issuer identity of OQ-07. At issue, the backend builds the **facts**: canonical, language-neutral JSON of every printed fact (issuer, client, number, dates, lines, components, totals, FX snapshot, payment terms, document language), stored as a blob and frozen in `doc_facts` (insert-only). A **render snapshot** is facts plus a `display` block generated in Rust for one language by `wl_application::documents::display`; regeneration in another language rebuilds only `display` from the frozen facts, so authoritative amounts are identical by construction. Records issued under M4 get facts only through `document.capture_facts` with explicit issuer and language, flagged `captured_after_issue` (OQ-06). | B3, FR-17–19, FR-37 |
| AD-12 | **Staged issuance outside the guard.** `invoice.issue` and `credit_note.issue` keep their M4 dry run; Confirm becomes `UseCase::issued` with four short admitted steps and the slow work between them (§4.2): (1) token check + `doc_issue_journal` row `prepared` holding the facts with the provisional number P; (2) unguarded: render, validate, put PDF and bundle blobs; (3) admitted `BEGIN IMMEDIATE`: gate re-checked, plan recomputed against the token, number N allocated by the M4 code, **N = P asserted**, issue + `doc_facts` + `doc_rendition(original)` + journal `committed` + idempotency in one commit; N ≠ P rolls back and re-renders with N (at most 3 attempts, then `NUMBER_RACE`); (4) best-effort working copy to the client's Invoices folder (credit notes: its credit-notes subfolder), journal `published`. This step creates the client's folder in the Business root when it is missing, whatever the interface that issued (the CLI included); it skips the copy, reporting the reason, when there is no usable root, the client folder is linked outside the root or the write fails. The PDF blob is durable before (3), so no issued record ever lacks its PDF. A retry with the same key resumes a live journal row from its stage; after `failed` or `abandoned` it inserts a new row (`attempt` + 1) under the same key. The row stores `request_sha256` (the runner's existing payload fingerprint); a different hash under the same key is `IDEMPOTENCY_MISMATCH`. | B4, B5, FR-32, FR-33, NFR-M5-07 |
| AD-13 | **External validator only.** `ValidatorPort` is implemented by `VeraPdfValidator` in backend-local, invoking a user-configured veraPDF executable (GUI-only profile setting) as `<exe> --flavour 2u --format json <owner-only temp file>`, cleared environment except `PATH`, `JAVA_HOME`, `HOME`/`USERPROFILE`, `SystemRoot`, `TEMP`/`TMP`; 120 s timeout; report ≤ 8 MiB stored as a blob. *Passed* only for exactly one job whose `validationResult` has `compliant: true` and a PDF/A-2U profile name; anything else is `failed`. No executable, no Java, a Flatpak sandbox that cannot run it, or a timeout is `unavailable` or `timed_out`; nothing is downloaded or bundled. | OQ-01, OQ-02, AR-17, FR-27, FR-28 |
| AD-14 | **Templates are versioned blobs.** `tpl_template` → `tpl_version` (`draft` → `published` only) → `tpl_version_file` (path, blob, role). Published versions and their files are immutable by trigger; a version referenced by a rendition cannot be deleted (FK); built-in templates (one bilingual template per document type, `templates/builtin/<type>/`, compiled into the binary) are registered lazily as origin `builtin`, published, and only derived from. Customization writes `params.json` into a new version, never Typst source. Defaults (`tpl_default`) pin a template and optionally a version (rollback). Resolution is explicit → client → global → `TEMPLATE_DEFAULT_MISSING`; an incompatible candidate is reported, never skipped silently. | FR-16, FR-20–24, FR-31 |
| AD-15 | **Schemas from DTOs, without a schema crate.** Snapshot DTOs live in `wl_backend_api::snapshot` and are declared with a `snapshot_struct!` macro that emits the struct and its JSON Schema description from the same tokens; `templates/schema/<type>.v<major>.json` and the variable reference are generated from it and a test fails if the committed files differ. Money is `{amount: "<canonical decimal>", currency, display}`, never a JSON number. | FR-17, FR-18 |
| AD-16 | **Preview is a Read.** `document.preview` builds the snapshot in one short read transaction, then renders raster pages outside any lock with the same worker binary, template version and snapshot builder as issue; a draft shows no number and a draft marker, never the provisional number. The GUI runs previews on its own preview thread (latest request wins, generation tag, 300 ms debounce, LRU texture cache of 32 pages / 256 MiB). | FR-25, FR-26 |
| AD-17 | **Desktop facilities behind `DesktopPort`** (wl-platform): open, print, trash, reveal folder, choose file/folder. Linux uses XDG portals (`OpenURI.OpenFile`, `Print`, `Trash.TrashFile`, `FileChooser`) through `zbus`, which work inside and outside Flatpak; Windows uses `ShellExecuteW` (`open`/`print`), `SHFileOperationW` with `FOF_ALLOWUNDO` and the common dialogs through `windows-sys`. The viewer gets an owner-only read-only copy in `<dataset>/outbox/`, never the stored blob. Unavailable is a typed result, not an error string. | FR-09, FR-36, FR-38 |
| AD-18 | **Exposure.** MCP gains no tool and every new registry row is MCP `Hidden`. The CLI gains only issue options, document reads, regeneration and binary export; a CLI issue may create the client's folder and place the working copy in it (AD-12 step 4), and no other folder or file change is reachable from the CLI; binary output (PDF, ZIP) is written by the CLI to stdout only, refused on a terminal, never to a path. Template, file, folder, issuer, validator and default changes are GUI-only. | OQ-14, NFR-M5-06 |
| AD-19 | **Dependencies.** New: `typst-render =0.14.2` (Apache-2.0) in the worker, bringing `pixglyph 0.6.1` (Apache-2.0), the only crate new to `Cargo.lock`. Newly direct, already locked: `typst-syntax =0.14.2` (Apache-2.0) and `zip =9.9.0` (MIT), `sha2 =0.11.3` (MIT/Apache-2.0) in wl-documents; `libc =0.2.191` (MIT/Apache-2.0, Linux) and `windows-sys =0.61.2` (MIT/Apache-2.0, Windows) in the worker and wl-platform; `zbus =5.19.0` (MIT, Linux, adding only the `blocking-api` feature) in wl-platform; `unicode-normalization =0.1.26` (MIT/Apache-2.0) in wl-domain. Raster pages travel as RGBA8, so no PNG codec is added. A dependency that adds any other crate to the lock is a plan change needing review. | NFR-M5-09, NFR-M5-10 |
| AD-20 | **Schema 6, additive.** `0006_documents.sql` only creates the 16 tables of §5.2, their indexes and triggers, and backfills the uncounted `blob` from distinct `file` rows (two rows with one hash and different lengths abort the migration as `DATASET_DAMAGED`). It seeds no counted row, so archives of schema 3–5 restore with their summary plus the one `schema.migrate` audit row. Built-in templates, folder templates, the issuer and defaults are created lazily by the first operation that needs them. | NFR-M5-11 |

<!-- CANON GAP: no canon view or group holds the PDF/A validator setting or the Business-root and folder-creation preferences beyond V35. The validator path goes in a "Documents" C55 group of V32 Business settings; see OQ-28. -->

### 4.1 Components involved

| Component | New / Existing | Role in this feature |
|-----------|---------------|----------------------|
| `crates/domain` | Existing | New `files/`: `RelPath`, fold key, Windows-name rules, folder-name pattern expansion (`{code}`, `{name}`, sanitized). `summary.rs`: new `RecordCounts` fields, each `#[serde(default)]`. |
| `crates/backend-api` | Existing | New `documents.rs` (`DocumentBackend`, `DocumentSettingsAdmin`), `templates.rs` (`TemplateBackend`, `TemplateAdmin`), `files.rs` (`FileBackend`, `FileAdmin`), `snapshot.rs` (snapshot DTOs, `snapshot_struct!`); `registry.rs` rows and `FieldId`s; `error.rs` new codes; `finance.rs` `IssueInvoice`/`IssueCreditNote` gain `document: IssueDocumentOptions`; `plan.rs` `FinancialPreview` issue variants gain the bound document options, new `RecordKind`s; `mock.rs`; `CONTRACT_VERSION = 3`. |
| `crates/application` | Existing | New `documents/` (`facts.rs`, `display.rs`, `issuance.rs`, `renditions.rs`, `preview.rs`, `bundle.rs`, `journal.rs`), `templates/` (`catalogue.rs`, `versions.rs`, `defaults.rs`, `import.rs`, `legacy.rs`), `files/` (`folders.rs`, `entries.rs`, `rescan.rs`, `operations.rs`, `integrity.rs`), each with `ports.rs`. `runner.rs`: `UseCase::issued` (AD-12) and `UseCase::staged` (render-then-commit for generate and regenerate). `finance/invoices.rs`, `finance/credits.rs`: confirm path delegates to `documents::issuance`. |
| `crates/persistence` | Existing | `migrations/0006_documents.sql`, `migrations.rs` (`SUPPORTED_SCHEMA = 6`, fingerprints), `dictionary/documents.rs`, `records.rs` counts, `repo/{documents,templates,files}/`, `bulk_load.rs`, profile settings keys `business_root`, `validator_path`, `create_folders_on_record_creation`. |
| `crates/documents` | Existing | Protocol v2 (`protocol.rs`, `framing.rs`, `client.rs` with `RenderLimits` and cancel), `vpath.rs`, `manifest.rs` (`template.json`), `package.rs` (template ZIP import/export, source bundle), `rtf.rs` (tokenizer and mapper), `highlight.rs` (typst-syntax spans). No compiler. |
| `apps/render-worker` | Existing | v2 world (AD-09), limits (AD-10), PDF and PDF/A-2u via `typst-pdf`, raster via `typst-render`, missing-glyph warnings, `Check` operation. Smoke request removed. |
| `crates/platform` | Existing | `managed_fs.rs` (AD-05 resolution and publication), `desktop.rs` (AD-17), `blob_fs.rs` (AD-02 primitives). |
| `crates/backend-local` | Existing | `business/{documents,templates,files}.rs` composition; `blobs.rs` (`BlobStore`), `renderer.rs` (`RenderPort`; worker located next to the executable), `validator.rs` (AD-13), `backups.rs`/`restores.rs` (AD-03), `artifacts.rs` (AD-02), `startup.rs` (journal recovery). |
| `crates/backup` | Existing | Set-based content verification in `unpack.rs` (AD-03); layout unchanged. |
| `crates/fixtures` | Existing | `GENERATOR_VERSION = 4`: a `blob` row for every `file` row and a synthetic issuer; synthetic RTF samples in `tests/fixtures/rtf/`. |
| `apps/cli` | Existing | `invoice issue` / `credit-note issue` options; `commands/documents.rs` (§5.1.6). |
| `apps/gui` | Existing | Features `files`, `templates`, `documents`; `settings/{folders,issuer,documents}.rs`; `preview_thread.rs`; issuance on the existing long-job thread. |
| `apps/mcp` | Existing | No change; registry rows are MCP `Hidden`. |
| `templates/` | Existing | `builtin/<type>/{template.json,main.typ,strings.json,sample.json}` for the nine types; `schema/` generated files; `smoke/` removed. |
| `tests/`, `scripts/`, `packaging/` | Existing | `check_architecture.py` (edges and allowlists of AD-19; GUI, CLI and MCP closures contain no `typst*` or `wasmi*` crate other than the allowlist `typst-syntax`, `typst-timing` and `typst-utils`, which wl-documents pulls in, and nothing else); `traceability_contract.py` `NAMED_REF_MILESTONE` becomes a set; hostile fixtures `tests/fixtures/templates/hostile/`; licence inventory for fonts and crates; `package.sh` ships the worker. |

**GUI scope (canon; text authoritative over stale V28/V35/V120 images, OQ-16/18).**

| Feature folder | Views | Canon components |
|---|---|---|
| `files` | V27 files, V106 managed and linked files, V128 associate or adopt, V127 reconcile, V129 remove reference, V76 relocate | C35, C34, C79, C89, C38, C47, C48, C51 |
| `templates` | V28 catalogue, V118 version history, V117 basic customization, V30 source editor, V119 import, V120 choose template, V91 legacy migration | C63, C85, C37, C38, C47, C48, V43 dirty guard |
| `documents` | V29 preview, V104 issuance review, V121 archival validation, V122 confirm ordinary PDF, V105 generation result, V123 issued archive | C36, C78, C86, C87, C47, C48 |
| `settings` (existing) | V35 workflow and folders (root, templates, auto-create), V32 business settings (issuer group, documents group) | C55, C34, C51 |

**Parallel implementation: file ownership.** Each workstream owns its paths exclusively; others may read them. "Stubs" are empty modules the owner creates so later workstreams fill files without editing `mod.rs`.

| WS | Owns (exclusive) | Depends on |
|----|------------------|-----------|
| WS-1 Contract | `crates/backend-api/src/{documents,templates,files,snapshot,registry,error,plan,finance,values,lib,mock}.rs`, `crates/backend-api/tests/**`; `crates/application/src/{documents,templates,files}/{mod,ports}.rs` + stubs of every listed module; `crates/application/src/{lib,ports}.rs` | — |
| WS-2 Domain paths | `crates/domain/src/files/**`, `crates/domain/src/lib.rs`, `crates/domain/Cargo.toml` | — |
| WS-3 Schema | `crates/persistence/migrations/0006_documents.sql`, `crates/persistence/src/{migrations,migration_tests,records}.rs`, `crates/persistence/src/dictionary/{mod,documents}.rs`, `crates/domain/src/summary.rs`, `crates/application/src/reconcile.rs`, `crates/backend-local/src/{diagnostics,diagnostics_tests}.rs`, `tests/fixtures/archives/v5-plain.zip`, `crates/backend-local/tests/v5_compat.rs`, `docs/recovery/*`, `apps/gui/recovery/*` | — |
| WS-4 Repositories | `crates/persistence/src/repo/{documents,templates,files}/**`, `crates/persistence/src/{repo/mod,store,lib}.rs`, `crates/persistence/src/profile/settings.rs`, `crates/persistence/tests/m5_*.rs` | WS-1, WS-3 |
| WS-5 Worker protocol | `crates/documents/**` | — (the protocol types are §5.3) |
| WS-6 Render worker | `apps/render-worker/**`, `templates/hostile` fixtures under `tests/fixtures/templates/hostile/**` | WS-5 |
| WS-7 Platform | `crates/platform/src/{managed_fs,desktop,blob_fs,lib}.rs` and their tests, `crates/platform/Cargo.toml` | WS-1, WS-2 |
| WS-8a Documents service | `crates/application/src/documents/{facts,display,issuance,renditions,preview,bundle,journal}.rs`, `crates/application/src/runner.rs`, `crates/application/src/finance/{invoices,credits}.rs` | WS-1 |
| WS-8b Templates service | `crates/application/src/templates/*.rs` (not `mod`/`ports`), `templates/builtin/**`, `templates/schema/**` | WS-1 |
| WS-8c Files service | `crates/application/src/files/*.rs` (not `mod`/`ports`) | WS-1, WS-2 |
| WS-9 Composition | `crates/backend-local/src/{business/documents,business/templates,business/files,business/mod,blobs,renderer,validator,backups,restores,artifacts,startup,lib}.rs`, `crates/backup/src/unpack.rs`, `crates/backend-local/tests/{m5_*,support/*}.rs`, `crates/backend-local/Cargo.toml`, `tests/check_architecture.py`, `tests/test_check_architecture.py` | WS-4, WS-5, WS-7, WS-8a/b/c |
| WS-10 Fixtures | `crates/fixtures/src/**`, `crates/persistence/src/bulk_load.rs`, `tests/fixtures/expected-manifests.json`, `tests/fixtures/rtf/**` | WS-3 |
| WS-11 CLI | `apps/cli/src/{args.rs,commands/mod.rs,commands/documents.rs,commands/invoices.rs,commands/credit_notes.rs}`, `apps/cli/tests/documents*.rs` | WS-1 (`MockBackend`), WS-9 for process tests |
| WS-12 GUI shell | `apps/gui/src/{shell/routes.rs,shell/navigation.rs,features/mod.rs,worker.rs,messages.rs,preview_thread.rs,i18n/mod.rs}`, feature stubs, `locales/fragments/` stubs | WS-1 |
| WS-13 GUI features | one task per folder: `apps/gui/src/features/{files,templates,documents}/**` and `features/settings/{folders,issuer,documents}.rs`, each with its locale fragments | WS-12 |
| WS-14 Evidence | `docs/traceability/**`, `tests/{check_traceability.py,traceability_contract.py,test_check_traceability.py}`, `scripts/package.sh`, `packaging/**`, `.github/workflows/ci.yml` (pinned upstream Typst CLI for FR-35, OQ-12), licence inventory | WS-9 |

### 4.2 Component interactions

Crate dependencies (new edges dashed):

```mermaid
flowchart LR
    GUI[apps/gui] --> API[backend-api]
    CLI[apps/cli] --> API
    GUI --> LB[backend-local]
    CLI --> LB
    LB --> APP[application]
    LB --> PER[persistence]
    LB --> PLAT[platform]
    LB -.-> DOC[documents: protocol, zip, rtf, typst-syntax]
    APP --> API
    APP --> DOM[domain]
    PLAT --> APP
    PER --> APP
    W[render-worker: typst, typst-pdf, typst-render] --> DOC
    LB -. spawns, pipes only .-> W
    LB -. spawns, configured path .-> V[external veraPDF]
```

Staged issuance (AD-12; FR-27, FR-32, FR-33). Locks and guard are held only inside the four `admitted` boxes.

```mermaid
sequenceDiagram
    participant A as GUI or CLI
    participant U as UseCase::issued
    participant T as SqliteBusinessTx
    participant R as RenderPort (worker)
    participant V as ValidatorPort (veraPDF)
    participant B as BlobStore
    A->>U: invoice.issue(id, rev, IssueInvoice{document}, key, Confirm(token))
    rect rgb(235,235,235)
    U->>T: admitted 1: idempotency lookup, journal by key
    alt key committed before
        T-->>U: stored result
        U-->>A: Applied(InvoiceDetail) (replay)
    else new or resumable
        U->>T: plan again = token? issuer and language complete? template resolved?
        U->>T: insert doc_issue_journal(prepared, facts with provisional P)
    end
    end
    U->>R: Compile PDF/A-2u (facts + display, template files)
    R-->>U: PDF bytes or Failed/LimitExceeded
    U->>V: validate(PDF)
    V-->>U: passed | failed | unavailable | timed_out
    alt not passed and not OrdinaryPdfConfirmed
        U->>T: admitted: journal failed(code), nothing numbered
        U-->>A: VALIDATION_FAILED or VALIDATION_UNAVAILABLE
    end
    U->>B: put(PDF), put(bundle ZIP), put(report)
    U->>T: admitted 2: journal rendered(blob hashes)
    rect rgb(235,235,235)
    U->>T: admitted 3, BEGIN IMMEDIATE: gate, plan = token, allocate N (M4)
    alt N = P
        U->>T: issue, doc_facts, doc_rendition(original), blob rows, journal committed, audit, idempotency, COMMIT
    else N differs
        U->>T: ROLLBACK, journal prepared(P := N), re-render (max 3)
    end
    end
    U->>B: copy PDF to Business root Invoices folder (if configured)
    U->>T: admitted 4: fs_entry(protected), journal published
    U-->>A: Applied(InvoiceDetail + IssuedDocument)
```

Backup of blobs (AD-03):

```mermaid
flowchart TD
    S[Snapshot business.sqlite] --> Q[referenced set: blob rows at 6, distinct file rows at 3-5]
    Q --> C[for each sha: copy from files/ to staging while hashing]
    C --> H{hash and length match?}
    H -->|yes| N[next blob]
    H -->|no or missing| F[run fails BLOB_INTEGRITY sha, no archive published]
    N --> Z[seal and publish archive]
    O[orphan or concurrently added blob without a row in the snapshot] -.ignored.-> C
```

### 4.3 Data flow

**MC-01 (invoice, Italian and English).** `invoice.issue` dry run returns the M4 plan plus `IssueDocumentOptions` (template resolved, language, format PDF/A-2u), bound into the token, and the provisional number outside it. Confirm runs AD-12: facts JSON (canonical) → render snapshot = facts + Italian `display` → worker PDF/A-2u → veraPDF passed → blobs → commit with N = P. `document.regenerate(language: en)` rebuilds only `display` from the frozen facts blob and stores a `regeneration` rendition; both renditions print the same canonical amounts. `document.export_bundle` returns a ZIP with `data.json` (the stored render snapshot, byte-identical), template files, fonts with licences, `original.pdf`, `manifest.json`, `SHA256SUMS` and `README.txt` (`typst compile --root . --ignore-system-fonts --font-path fonts --pdf-standard a-2u --creation-timestamp <t> main.typ out.pdf`), compiled in CI by a pinned upstream Typst CLI 0.14.2.

**Where each item lives.** Absolute Business root: profile settings. Folder layout and associations: `fs_*` rows, relative paths. Bytes: blobs. Frozen print facts: `doc_facts` → blob. What was rendered and how: `doc_rendition` (snapshot, template version, compiler, fonts, format, validation). Issue progress: `doc_issue_journal`. Template sources: `tpl_version_file` → blobs. Nothing in a template can reach a `fin_*` row: the worker has no database and its output is only bytes.

---

## 5. API / Contracts / Data Model

<!-- OWNER: sp-architect. -->

### 5.1 New or changed API endpoints

There is no HTTP. Endpoints are methods of the typed contract in `crates/backend-api`, `CONTRACT_VERSION` ~ 3 (was 2). M3/M4 rules hold: requests `#[serde(deny_unknown_fields)]` implementing `Fields`, `expected_revision` on every update, decimals as canonical text, keyset pages (default 100, maximum 500). New for M5:
- `UserChosenPath` is a path the owner picked in the GUI (chooser, drop or typed in C34). It exists only in GUI-only traits; no CLI or MCP request carries a host path.
- Every long call takes `&CancelToken`; cancellation is `BackendError::Cancelled` with nothing committed after the last completed journal stage.
- Binary results are `ExportedFile { file_name: String /* ASCII, safe */, media_type: String, sha256: String, bytes: Vec<u8>, complete: bool, omitted: Vec<String> }`; `complete` is false only for a source bundle that omits a non-redistributable resource, listed in `omitted`.

#### 5.1.1 Registry (`registry.rs`)

Notation as in M4: "R/—" = CLI `Read`, MCP `Hidden`; "W/—" = `Write Hidden`; "C/—" = `Confirm Hidden`; "—/—" = GUI only.

| Operation codes | Class | CLI/MCP | Revision | Keyed |
|---|---|---|---|---|
| `document.list`, `document.get`, `document.verify`, `template.list`, `template.variables` | Read | R/— | None | no |
| `document.preview`, `issuer.get`, `template.get`, `template.resolve` | Read | —/— (owner decision 2026-12-15: no CLI command) | None | no |
| `document.export_pdf`, `document.export_bundle` | Export | R/— | None | no |
| `document.regenerate` | Write | W/— | None | yes |
| `invoice.issue`, `credit_note.issue` (~ fields only) | Financial | C/— | Expected | yes |
| `document.generate` | Write | —/— | None | yes |
| `document.capture_facts` | Financial | —/— (Confirm) | Expected | yes |
| `document.open`, `document.print`, `file.open`, `validator.status`, `template.highlight`, `template.check`, `template.draft_file_get`, `files.list`, `file.get`, `folders.get`, `folder_template.list`, `file_incident.list` | Read | —/— | None | no |
| `document.save_as`, `template.export` | Export | —/— | None | no |
| `template.derive`, `template.customize`, `template.draft_file_put`, `template.checkout`, `template.reload`, `template.promote`, `template.discard_draft`, `template.import`, `legacy.catalogue`, `legacy.map` | Write | —/— | Expected for existing drafts | no |
| `template.set_default`, `issuer.save`, `validator.set`, `business_root.set`, `folder_template.save` | Admin | —/— | Expected (None on lazy create) | no |
| `folders.ensure`, `folder.adopt`, `files.associate`, `files.rescan`, `files.reconcile`, `file.remove_reference`, `file.set_backup_inclusion`, `file.restore_working_copy` | Write | —/— | Expected for existing rows | no |
| `file.delete`, `relocation.cleanup` | Destructive | —/— (Confirm) | Expected | no |
| `relocation.run`, `folders.bulk_rename`, `files.recover`, `files.sweep_orphans` | Maintenance | —/— (Confirm for the first two) | None | yes for the first two |

New `FieldId`s: `document.template`, `document.language`, `document.format` (added to `INVOICE_ISSUE` and `CREDIT_ISSUE`); `regenerate.template`, `regenerate.language`, `regenerate.format` (`REGENERATE`). GUI-only operations use `NONE`. `ConsequenceCode` += `DocumentRendered`, `FilesCopied`, `FilesMoved`, `FilesLinked`, `FoldersRenamed`, `FilesTrashed`, `FilesDeletedPermanently`. `RecordKind` += `Rendition`, `Template`, `TemplateVersion`, `FileEntry`, `Issuer`, `FsOperation`, `LegacySource`.

#### 5.1.2 Errors (`error.rs`, additive)

| Code | Raised when |
|---|---|
| `ISSUER_INCOMPLETE` (field list) | issue or capture without issuer legal name or address (FR-19) |
| `DOCUMENT_LANGUAGE_REQUIRED` | no language in the request and the client has no locale |
| `TEMPLATE_DEFAULT_MISSING`, `TEMPLATE_INCOMPATIBLE` (reason: type, schema major, language) | resolution (FR-20); the resolution DTO names the rejected candidate |
| `TEMPLATE_IMMUTABLE`, `TEMPLATE_BUILTIN` | write to a published or built-in version (FR-31); no operation deletes a version, and the FK plus triggers refuse it by direct SQL |
| `TEMPLATE_INVALID` (diagnostics) | promotion, import or customization that fails manifest, parameter or compile checks (FR-16, FR-22, FR-24) |
| `DRAFT_CONFLICT` | reload finds a file changed both in the app and on disk without a resolution (FR-24) |
| `IMPORT_TOO_LARGE`, `IMPORT_UNSAFE_ENTRY` | ZIP over NFR-M5-04, or a link, absolute, traversing, duplicate (fold), `.wasm` or WebAssembly-magic entry |
| `RENDER_FAILED` (diagnostics), `RENDER_DENIED` (plugin, package, path), `RENDER_LIMIT` (pages, output, memory, time) | worker outcomes (FR-14, FR-15) |
| `VALIDATION_FAILED`, `VALIDATION_UNAVAILABLE` (not configured, not runnable, timed out) | PDF/A-2u issue without a passed validation and without `OrdinaryPdfConfirmed` (FR-27); PDF/A-2u `document.generate` or `document.regenerate` without a passed validation (choose `Pdf` instead) |
| `FACTS_MISSING` | preview of issued state, regeneration or bundle export of an issued record without `doc_facts` (M4 records before `document.capture_facts`) |
| `NUMBER_RACE` | N ≠ P three times in a row (AD-12) |
| `ORIGINAL_EXISTS` | a second original for one record (FR-30) |
| `PATH_UNSAFE` (reason: reserved, character, trailing, length, traversal), `PATH_LINK_ESCAPE`, `PATH_CASE_COLLISION`, `PATH_TOO_LONG`, `PATH_OUTSIDE_ROOT` | FR-05, before any change |
| `BUSINESS_ROOT_NOT_SET`, `BUSINESS_ROOT_UNAVAILABLE` | managed operation without a usable root |
| `FILE_PROTECTED` | delete, move, rename or overwrite of a protected entry or blob (FR-10) |
| `FILE_MISSING` | open, move or restore of a missing source |
| `PERMANENT_DELETE_NOT_CONFIRMED` | trash unavailable and no `UserConfirmed` for permanent deletion (FR-09) |
| `FS_OPERATION_PENDING` | a file operation while a journal awaits recovery (FR-07) |
| `BLOB_INTEGRITY` (sha256) | stored bytes differ from their name or are missing (FR-10, AD-02/03) |
| `STDOUT_IS_TERMINAL` | CLI binary export to a terminal |

An unavailable OS handler is not an error: it is `DesktopOutcome::Unavailable` (FR-36).

#### 5.1.3 Documents (`documents.rs`, `finance.rs` ~)

```rust
pub enum DocumentType { PriceList, Quotation, ProjectConfirmation, JobConfirmation, Invoice,
    CreditNote, PaymentSummary, RefundSummary, AccountStatement }
pub enum ArchiveChoice { PdfA2u /* default */, OrdinaryPdfConfirmed /* V122 or --ordinary-pdf */ }
#[serde(deny_unknown_fields)]
pub struct IssueDocumentOptions {               // ~ IssueInvoice.document, IssueCreditNote.document,
    pub template: Option<TemplateVersionId>,    //   #[serde(default)]; bound into the plan token
    pub language: Option<Language>,             // None: client locale, else DOCUMENT_LANGUAGE_REQUIRED
    pub format: ArchiveChoice,
}
// ~ FinanceBackend::{invoice_issue, credit_note_issue} gain a last parameter cancel: &CancelToken.
// ~ InvoiceDetail and CreditNoteDetail gain original: Option<IssuedDocument> (None before issue or for M4 records).
pub struct IssuedDocument { pub rendition: RenditionRow, pub working_copy: WorkingCopy }
pub enum WorkingCopy { Published(FileEntryId), Pending, Skipped(SkipReason /* NoBusinessRoot | RootUnavailable | PathRefused | WriteFailed */) }

pub trait DocumentBackend {
    fn document_list(&self, q: &DocumentQuery) -> Result<Page<RenditionRow>>;     // by record, type, role
    fn document_get(&self, id: RenditionId) -> Result<RenditionView>;
    fn document_preview(&self, r: &PreviewRequest, cancel: &CancelToken) -> Result<PreviewPages>;
    fn document_regenerate(&self, id: RenditionId, r: &Regenerate, key: &IdempotencyKey,
        cancel: &CancelToken) -> Result<RenditionView>;
    fn document_export_pdf(&self, id: RenditionId) -> Result<ExportedFile>;
    fn document_export_bundle(&self, id: RenditionId) -> Result<ExportedFile>;
    fn document_verify(&self, id: RenditionId) -> Result<IntegrityReport>;
    fn issuer_get(&self) -> Result<IssuerView>;   // state NotYetCreated until first save
}
pub trait DocumentSettingsAdmin {               // GUI composition only
    fn document_generate(&self, r: &GenerateDocument, key: &IdempotencyKey, cancel: &CancelToken) -> Result<RenditionView>;
    fn document_capture_facts(&self, record: RecordRef, rev: i64, r: &CaptureFacts, exec: Execution) -> Result<Outcome<FactsView>>;
    fn document_open(&self, id: RenditionId, action: DesktopAction /* Open | Print */) -> Result<DesktopOutcome>;
    fn document_save_as(&self, id: RenditionId, what: SaveWhat /* Pdf | Bundle */, target: &UserChosenPath) -> Result<()>;
    fn issuer_save(&self, rev: Option<i64>, r: &IssuerInput) -> Result<IssuerView>;
    fn validator_set(&self, executable: Option<UserChosenPath>) -> Result<ValidatorStatus>;
    fn validator_status(&self) -> Result<ValidatorStatus>;
}
pub struct PreviewRequest { pub source: PreviewSource, pub template: Option<TemplateVersionId>,
    pub params: Option<ParamValues> /* unsaved customization */, pub language: Language,
    pub first_page: u32, pub last_page: u32 /* at most 8 pages */, pub pixels_per_pt: String /* 0.25..=4 */ }
pub enum PreviewSource { Record(RecordRef), Rendition(RenditionId), Sample(DocumentType) }
pub struct PreviewPages { pub page_count: u32, pub draft: bool, pub pages: Vec<RasterPage>,
    pub warnings: Vec<RenderDiagnostic> }
pub struct RasterPage { pub index: u32, pub width: u32, pub height: u32, pub rgba: Vec<u8> }
pub struct RenditionView { pub id: RenditionId, pub record: RecordRef, pub doc_type: DocumentType,
    pub role: RenditionRole /* Original | Regeneration | Generated */, pub template: TemplateVersionRef,
    pub language: Language, pub format: PdfFormat /* PdfA2u | Pdf */, pub choice: ArchiveChoice,
    pub validation: ValidationView, pub pdf_sha256: String, pub pdf_bytes: u64, pub page_count: u32,
    pub compiler: String, pub fonts_sha256: String, pub captured_after_issue: bool,
    pub integrity: IntegrityState /* Intact | Altered | Missing */, pub warnings: Vec<RenderDiagnostic>,
    pub created_at: UtcTimestamp }
pub enum ValidationView { Passed(ValidatorRun), Failed(ValidatorRun), TimedOut,
    Unavailable(UnavailableValidator /* NotConfigured | NotRunnable | VersionUnreadable */), NotRequested }
pub struct ValidatorRun { pub tool: String, pub version: String, pub profile: String, pub report_sha256: String }
pub struct IssuerInput { pub legal_name: String, pub address: String, pub country: Option<String>,
    pub vat_id: Option<String>, pub tax_code: Option<String>, pub email: Option<String>,
    pub phone: Option<String>, pub payment_details: Option<String>, pub logo: Patch<UserChosenPath> }
pub struct GenerateDocument { pub record: RecordRef, pub doc_type: DocumentType,
    pub period: Option<(CivilDate, CivilDate)> /* statement only */, pub template: Option<TemplateVersionId>,
    pub language: Language, pub format: PdfFormat /* default Pdf for the seven non-financial types */ }
pub struct Regenerate { pub template: Option<TemplateVersionId>, pub language: Option<Language>,
    pub format: Option<PdfFormat> /* None: the original's format; PdfA2u needs a passed validation */ }
pub struct CaptureFacts { pub issuer: IssuerInput, pub language: Language }  // M4 records, OQ-06
```

#### 5.1.4 Templates (`templates.rs`)

```rust
pub trait TemplateBackend {
    fn template_list(&self, q: &TemplateQuery) -> Result<Page<TemplateRow>>;     // includes not-yet-registered built-ins
    fn template_get(&self, id: TemplateId) -> Result<TemplateView>;              // versions, parameters, used flags
    fn template_resolve(&self, doc_type: DocumentType, client: Option<ClientId>, language: Language) -> Result<Resolution>;
    fn template_variables(&self, doc_type: DocumentType) -> Result<VariableReference>;
}
pub trait TemplateAdmin {                       // GUI composition only
    fn template_derive(&self, from: TemplateVersionId, name: LocalizedText) -> Result<TemplateVersionView>;   // new template, draft 1
    fn template_customize(&self, from: TemplateVersionId, params: &ParamValues) -> Result<TemplateVersionView>; // new draft, params.json only
    fn template_draft_file_get(&self, draft: TemplateVersionId, path: &VirtualPath) -> Result<DraftFile>;
    fn template_draft_file_put(&self, draft: TemplateVersionId, rev: i64, path: &VirtualPath, text: &str) -> Result<TemplateVersionView>;
    fn template_highlight(&self, text: &str) -> Result<Vec<HighlightSpan>>;      // typst-syntax, ≤ 1 MiB text
    fn template_check(&self, version: TemplateVersionId, cancel: &CancelToken) -> Result<CheckReport>;
    fn template_checkout(&self, draft: TemplateVersionId, rev: i64) -> Result<Checkout>;   // owner-only workspace
    fn template_reload(&self, draft: TemplateVersionId, rev: i64, choices: &[FileChoice]) -> Result<ReloadReport>;
    fn template_promote(&self, draft: TemplateVersionId, rev: i64, cancel: &CancelToken) -> Result<TemplateVersionView>;
    fn template_discard_draft(&self, draft: TemplateVersionId, rev: i64) -> Result<()>;
    fn template_set_default(&self, scope: DefaultScope /* Global | Client(ClientId) */, doc_type: DocumentType,
        choice: Option<DefaultChoice /* template, version: Option */>, rev: Option<i64>) -> Result<DefaultView>;
    fn template_import(&self, zip: &UserChosenPath, cancel: &CancelToken) -> Result<ImportReport>;
    fn template_export(&self, version: TemplateVersionId, target: &UserChosenPath) -> Result<()>;
    fn legacy_catalogue(&self, rtf: &UserChosenPath, kind: LegacyKind /* Template | Document */) -> Result<LegacySourceView>;
    fn legacy_map(&self, source: LegacySourceId) -> Result<LegacyMappingReport>;  // mapped, unmapped (offset, construct), draft id
}
pub struct Resolution { pub resolved: Option<TemplateVersionRef>, pub source: Option<ResolutionStep>,
    pub rejected: Vec<(ResolutionStep, TemplateVersionRef, Incompatibility)> }  // Explicit | Client | Global
pub struct CheckReport { pub ok: bool, pub page_count: Option<u32>, pub diagnostics: Vec<RenderDiagnostic> }
pub struct RenderDiagnostic { pub severity: Severity, pub path: Option<String> /* virtual path only */,
    pub line: Option<u32>, pub column: Option<u32>, pub message: String /* ≤ 512 chars */ }
pub struct ReloadReport { pub applied: Vec<String>, pub conflicts: Vec<DraftFileConflict /* base, app, disk sha */> }
```

#### 5.1.5 Files (`files.rs`)

```rust
pub trait FileBackend {                          // reads; GUI only in M5 (registry —/—)
    fn files_list(&self, q: &FileQuery) -> Result<Page<FileEntryRow>>;           // by record, mode, state
    fn file_get(&self, id: FileEntryId) -> Result<FileEntryView>;                // versions, protected, include_content
    fn folders_get(&self, record: RecordRef) -> Result<RecordFolderView>;
    fn folder_templates(&self) -> Result<Vec<FolderTemplateView>>;              // NotYetCreated defaults included
    fn file_incidents(&self, q: &IncidentQuery) -> Result<Page<IncidentView>>;   // expected sha, recovery route
}
pub trait FileAdmin {                            // GUI composition only
    fn business_root_set(&self, path: &UserChosenPath) -> Result<RootView>;     // first set; later changes = relocation
    fn folder_template_save(&self, kind: FolderKind, rev: Option<i64>, t: &FolderTemplateInput) -> Result<FolderTemplateView>;
    fn folders_ensure(&self, record: RecordRef) -> Result<RecordFolderView>;
    fn folder_adopt(&self, record: RecordRef, folder: &UserChosenPath) -> Result<RecordFolderView>;
    fn files_associate(&self, r: &Associate) -> Result<AssociateResult>;         // all or nothing
    fn files_rescan(&self, scope: RescanScope, cancel: &CancelToken) -> Result<RescanReport>;
    fn files_reconcile(&self, resolutions: &[Resolution]) -> Result<ReconcileReport>;
    fn file_remove_reference(&self, id: FileEntryId, rev: i64) -> Result<()>;    // never touches the original
    fn file_delete(&self, id: FileEntryId, rev: i64, permanent: Option<UserConfirmed>, exec: Execution) -> Result<Outcome<DeleteReport>>;
    fn file_set_backup_inclusion(&self, id: FileEntryId, rev: i64, include: bool) -> Result<FileEntryView>;
    fn file_restore_working_copy(&self, id: FileEntryId, rev: i64) -> Result<FileEntryView>;
    fn file_open(&self, id: FileEntryId, action: DesktopAction) -> Result<DesktopOutcome>;
    fn relocation_run(&self, target: &UserChosenPath, exec: Execution, key: &IdempotencyKey, cancel: &CancelToken) -> Result<Outcome<FsOperationReport>>;
    fn folders_bulk_rename(&self, r: &BulkRename, exec: Execution, key: &IdempotencyKey, cancel: &CancelToken) -> Result<Outcome<FsOperationReport>>;
    fn relocation_cleanup(&self, op: FsOperationId, exec: Execution) -> Result<Outcome<CleanupReport>>;
    fn files_recover(&self) -> Result<Vec<FsOperationReport>>;
    fn files_sweep_orphans(&self) -> Result<SweepReport>;
}
pub struct Associate { pub record: RecordRef, pub sources: Vec<UserChosenPath> /* 1..=100 */,
    pub mode: AssociateMode /* Copy (default) | Move | Link */, pub include_content: bool /* Link only */,
    pub subfolder: Option<String> /* RelPath text under the record folder */, pub on_conflict: Option<ConflictResolution> }
pub enum ConflictResolution { KeepBoth /* " (2)" suffix */, Skip, ReplaceMovingExistingToTrash }
pub struct AssociateResult { pub applied: Vec<FileEntryView>, pub conflicts: Vec<FileConflictView> }  // conflicts ⇒ applied empty
pub enum Resolution { AcceptMove { missing: FileEntryId, found: String }, Relink { entry: FileEntryId, path: UserChosenPath },
    Adopt { found: String, record: RecordRef }, KeepMissing(FileEntryId), RestoreFromStore(FileEntryId) }
pub enum DesktopOutcome { Done, Unavailable(DesktopUnavailable /* NoHandler | PortalMissing | Cancelled */) }
```

`FileEntryView` never reaches CLI or MCP in M5, so a linked absolute path never leaves the GUI. States: `present | modified | missing | incident | removed`; C79 ownership: managed, linked, linked with content, protected.

#### 5.1.6 CLI (`apps/cli`)

- `invoice issue` / `credit-note issue` ~ gain `--template <id>`, `--language it|en`, `--ordinary-pdf`; all three are inside the plan token, so a confirm with different options is `PLAN_STALE`.
- `document list [--record <kind>:<id>]`, `document get <id>`, `document verify <id>`, `document regenerate <id> [--language] [--template] [--format pdf|pdfa] --key <k>`, `document export-pdf <id>`, `document export-bundle <id>` (bytes to stdout; exit 2 `STDOUT_IS_TERMINAL` on a terminal; a bundle with `complete = false` is still written to stdout, then the command exits 5 with a `BUNDLE_INCOMPLETE` error line on stderr that lists `omitted`), `template list`, `template variables <type>`. JSON output for everything else, existing exit-code mapping.

#### 5.1.7 Application ports (`application/src/{documents,templates,files}/ports.rs`)

- `RenderPort::render(&self, job: &RenderJob, cancel) -> Result<RenderOutput>`; `RenderJob` = operation, main, files as `(VirtualPath, kind, Arc<[u8]>)`, today, limits. Test double `ScriptedRenderer` (pages, failure, delay) for every application test.
- `ValidatorPort::validate(&self, pdf: &[u8], cancel) -> ValidationOutcome`; doubles `PassingValidator`, `FailingValidator`, `NoValidator`.
- `BlobStore::{put(&[u8]) -> BlobRef, get(sha) -> Result<Vec<u8>> /* verified */, state(sha) -> BlobState}`.
- `ManagedFs` (root-relative only): `resolve`, `ensure_dir`, `place(blob, rel, on_conflict)`, `move_in(src, rel)`, `stat`, `hash`, `list`, `rename_no_replace`, `trash`, `remove_created(rel, sha)`.
- `DesktopPort::{open, print, trash, reveal, choose_file, choose_folder}`.
- `TemplatePackager::{unpack(zip, ImportLimits), pack(files), bundle(BundleInput)}` (wl-documents through backend-local).
- Transaction ports, one per aggregate, no default bodies: `IssuerTx`, `FactsTx`, `RenditionTx`, `IssueJournalTx`, `TemplateTx`, `FolderTx`, `FileEntryTx`, `FsOperationTx`, `IncidentTx`, `BlobTx`.

### 5.2 Data model changes

Migration `0006_documents.sql`, schema 5 → 6 (AD-20). All tables `STRICT`; ids `TEXT CHECK(length(id) = 32)`; every `*_sha256` column `REFERENCES blob(sha256)`; every table except `blob` is counted (new `RecordCounts` fields, `#[serde(default)]`). No `*_minor` column is added (amounts live in the facts blob), so `TOTALS` is unchanged.

```
+ blob(sha256 PK CHECK(length = 64), byte_len INTEGER NOT NULL CHECK(>= 0), created_at)   uncounted; UPDATE/DELETE refused by trigger
+ doc_issuer(id INTEGER PK CHECK(id = 1), legal_name, address NOT NULL; country, vat_id, tax_code, email, phone,
      payment_details, logo_sha256 NULL, revision)                                     created by the first issuer.save
+ fs_folder_template(kind PK client|project|job|root, name_pattern, subfolders JSON array of RelPath, created_at, revision)
+ fs_record_folder(owner_kind, owner_id, PK(owner_kind, owner_id), mode managed|linked, rel_path NULL, fold_key NULL,
      external_path NULL, origin created|adopted, created_at, revision)    UNIQUE(fold_key) WHERE mode = 'managed'
+ fs_entry(id, owner_kind, owner_id, mode managed|linked, rel_path NULL, fold_key NULL, external_path NULL,
      file_id NULL REFERENCES file(id) /* current captured version */, state present|modified|missing|incident|removed,
      include_content 0|1 (CHECK: 1 only when linked), protected 0|1, rendition_id NULL REFERENCES doc_rendition(id),
      observed_len NULL, observed_mtime_ns NULL, created_at, revision)
      UNIQUE(fold_key) WHERE mode = 'managed' AND state <> 'removed'
      triggers: protected = 1 ⇒ DELETE refused; rel_path, file_id, protected, rendition_id frozen; state 'removed' refused
+ fs_operation(id, kind relocate|bulk_rename|cleanup, state planned|running|done|rolled_back|failed,
      params JSON /* absolute roots for relocation; set to NULL on a terminal state */, idempotency_key, created_at, updated_at)
+ fs_operation_step(operation_id, seq, PK(operation_id, seq), action copy|rename|trash, from_rel, to_rel, sha256 NULL,
      state pending|intent|done|verified|reverted, updated_at)
+ fs_incident(id, subject_kind blob|fs_entry, subject_id, expected_sha256, observed_sha256 NULL /* missing */,
      detected_at, resolved_at NULL, resolution NULL restored|acknowledged)
+ tpl_template(id, code UNIQUE, doc_type, origin builtin|imported|derived|legacy, name_it, name_en,
      derived_from_version_id NULL, created_at, revision)
+ tpl_version(id, template_id, version_no, state draft|published, schema_major, languages ('it,en'),
      parent_version_id NULL, published_at NULL, created_at, revision)   UNIQUE(template_id, version_no)
      triggers: state only draft → published; no UPDATE of a published row; built-in rows inserted published
+ tpl_version_file(version_id, path, PK(version_id, path), role manifest|source|asset|font (reserved, refused in M5)|params|sample, sha256, byte_len)
      triggers: INSERT/UPDATE/DELETE refused when the parent version is published
+ tpl_default(id, scope_key UNIQUE ('global:<type>' | 'client:<id>:<type>'), doc_type, client_id NULL, template_id,
      version_id NULL /* NULL = latest published */, created_at, revision)
+ tpl_legacy_source(id, kind template|document, original_name, sha256, mapped_template_id NULL, created_at)
+ doc_facts(id, record_kind, record_id, schema_type, schema_major, language, facts_sha256, issuer_revision,
      captured_after_issue 0|1, created_at)    UNIQUE(record_kind, record_id); insert-only
+ doc_rendition(id, record_kind, record_id, doc_type, role original|regeneration|generated, facts_id NULL,
      snapshot_sha256, template_version_id REFERENCES tpl_version (published only, checked by trigger), language,
      format pdfa_2u|pdf, choice default|ordinary_confirmed, pdf_sha256, bundle_sha256, page_count, compiler,
      fonts_sha256, validation passed|failed|timed_out|unavailable|not_requested, validator_tool NULL,
      validator_version NULL, validation_profile NULL, report_sha256 NULL, warnings JSON, journal_id NULL, created_at)
      UNIQUE(record_kind, record_id) WHERE role = 'original'; insert-only;
      CHECK(record_kind NOT IN ('invoice','credit_note') OR role <> 'original'
            OR (format = 'pdfa_2u' AND validation = 'passed') OR choice = 'ordinary_confirmed');
      CHECK(format <> 'pdfa_2u' OR validation = 'passed')
+ doc_issue_journal(id, idempotency_key, request_sha256, operation, record_kind, record_id,
      stage prepared|rendered|committed|published|failed|abandoned, attempt, provisional_number, facts_json /* ≤ 4 MiB */,
      pdf_sha256 NULL, bundle_sha256 NULL, report_sha256 NULL, validation NULL, error_code NULL, created_at, updated_at)
      trigger: stage moves forward only (prepared → rendered → committed → published; any non-terminal → failed|abandoned;
      rendered → prepared allowed only with attempt + 1, for N ≠ P)
      UNIQUE(idempotency_key) WHERE stage NOT IN ('failed','abandoned')   one live row per key; a terminal row is never reused
~ file: owner_kind gains the raw codes client, project, quote, credit_note, template (no DDL change)

Migration: irreversible (forward-only, as every migration); reversible in practice by restoring the pre-migration archive
Backfill: blob ← SELECT sha256, byte_len, min(created_at) FROM file GROUP BY sha256 (uncounted; length conflict aborts)
Downtime: none beyond the existing exclusive upgrade with pre-upgrade backup
```

Fixtures (generator 4) write a `blob` row for every `file` row and a synthetic issuer; their existing synthetic PDFs stay ordinary attachments (`file` rows), not renditions. Issued documents in tests come only from the issuance path.

### 5.3 Worker protocol v2 (private; `wl_documents::protocol`)

Framing on both pipes: magic (`WLR2` request, `WLS2` response) · `u32 LE` header length (≤ 1 MiB) · header JSON · for each blob in header order `u64 LE` length + bytes. A header count, length or hash that disagrees with the blobs is a protocol error on either side.

```rust
pub const PROTOCOL_VERSION: u32 = 2;
#[serde(deny_unknown_fields)] pub struct RenderRequest {
    pub protocol: u32, pub request_id: String,          // 1–64 of [A-Za-z0-9_-], echoed
    pub operation: Operation, pub main: VirtualPath,
    pub files: Vec<FileEntry>,                          // ≤ 500; blob i belongs to files[i]
    pub today: String,                                  // YYYY-MM-DD from the snapshot
    pub limits: WorkerLimits }
pub enum Operation {
    Pdf { standard: PdfStandard /* A2u | Plain */, ident: String /* 64 hex = snapshot sha */, timestamp_unix: i64 },
    Raster { first_page: u32, last_page: u32 /* ≤ first + 7 */, pixels_per_pt: String /* 0.25..=4 */ },
    Check }                                             // compile and lay out, no output
#[serde(deny_unknown_fields)] pub struct FileEntry { pub path: VirtualPath,
    pub kind: FileKind /* Source | Data | Asset | Font (reserved: refused in M5) */, pub len: u64 /* ≤ 20 MiB */, pub sha256: String }
pub struct WorkerLimits { pub memory_bytes: u64 /* 1 GiB */, pub max_pages: u32 /* 500 */,
    pub max_output_bytes: u64 /* 50 MiB */, pub max_diagnostics: u16 /* 50 */ }
pub struct RenderResponse { pub protocol: u32, pub request_id: String, pub compiler: String /* "typst 0.14.2" */,
    pub fonts_sha256: String, pub outcome: ResponseOutcome, pub warnings: Vec<Diagnostic> }
pub enum ResponseOutcome {
    Pdf { page_count: u32, sha256: String },                       // blob 0 = PDF
    Raster { page_count: u32, pages: Vec<PageHeader /* index, width, height */> },  // one RGBA8 blob per page
    Checked { page_count: u32 },
    Failed { class: FailureClass, diagnostics: Vec<Diagnostic> } }
pub enum FailureClass { Compile, Denied(Denial /* Plugin | Package | Path | Wasm */),
    Limit(LimitKind /* Pages | Output | Memory */), InvalidRequest }
pub struct Diagnostic { pub severity: Severity, pub path: Option<VirtualPath>, pub line: Option<u32>,
    pub column: Option<u32>, pub message: String /* ≤ 512 chars, no host path */, pub missing_glyph: Option<char> }
```

- `VirtualPath`: 1–255 bytes, components of `[A-Za-z0-9._-]` joined by `/`, no leading `/`, no `.`/`..`, depth ≤ 8, unique case-insensitively, extension in `typ json csv txt png jpg jpeg gif svg otf ttf ttc`. `data.json` is reserved for the backend.
- Client (`RenderClient`, behind backend-local `RenderPort`): spawns `wordledger-render-worker` from the executable's directory with a cleared environment (`SystemRoot` kept on Windows); `RenderLimits { deadline: 30 s, request: 64 MiB, pdf: 50 MiB, raster: 64 MiB, diagnostics: 64 KiB }`, injectable for tests. Outcomes: response, `Timeout` (→ `RENDER_LIMIT time`), `Cancelled`, `MemoryLimit` (stderr marker), `Crashed{code}`, `Protocol(reason)`, `TooLarge`. The child is always reaped.
- Exit codes: 0 a response was written (including `Failed`); 2 the request could not be framed; abort after the memory marker.

### 5.4 Template package and snapshot formats

`template.json` (strict, unknown keys refused):

```json
{ "format": 1, "code": "invoice-standard", "doc_type": "invoice", "schema": { "type": "invoice", "major": 1 },
  "languages": ["it", "en"], "name": { "it": "Fattura standard", "en": "Standard invoice" },
  "description": { "it": "…", "en": "…" }, "main": "main.typ", "paper": "a4",
  "parameters": [
    { "key": "accent", "type": "colour", "default": "#1F4E79", "label": { "it": "Colore", "en": "Colour" } },
    { "key": "margin_mm", "type": "decimal", "min": "10", "max": "40", "default": "20", "label": { "it": "…", "en": "…" } },
    { "key": "show_logo", "type": "boolean", "default": true, "label": { "it": "…", "en": "…" } },
    { "key": "layout", "type": "choice", "choices": ["compact", "standard"], "default": "standard", "label": { "it": "…", "en": "…" } },
    { "key": "footer", "type": "text", "max_chars": 200, "default": "", "label": { "it": "…", "en": "…" } } ],
  "licence": "CC0-1.0" }
```

Parameter types: `colour` (`#RRGGBB`), `decimal` (canonical, inclusive bounds), `integer`, `boolean`, `choice`, `text` (≤ 500 chars); ≤ 50 parameters. Values reach Typst only as `params.json`. A package ZIP holds `template.json`, the sources, assets and an optional `sample.json`; font files and `data.json` are refused.

Render snapshot (`data.json`) for an invoice, schema `invoice.v1`; money is always an object:

```json
{ "schema": { "type": "invoice", "major": 1 }, "formatter": 1,
  "document": { "language": "it", "draft": false, "number": "2026/0001", "issue_on": "2026-12-14",
                "due_on": "2027-01-13", "display": { "issue_on": "14 dicembre 2026", "due_on": "13 gennaio 2027" } },
  "issuer": { "legal_name": "…", "address": "…", "vat_id": "…", "payment_details": "…", "logo": "logo.png" },
  "client": { "name": "…", "company": "…", "address": "…", "country": "IT", "vat_id": "…" },
  "lines": [ { "position": 1, "description": "…", "quantity": "1250", "unit": "parole", "rate": "0.08",
               "amount": { "amount": "100.00", "currency": "EUR", "display": "100,00 €" } } ],
  "components": [ { "kind": "discount", "label": "…", "percent": "10",
                    "amount": { "amount": "-10.00", "currency": "EUR", "display": "-10,00 €" } } ],
  "totals": { "net": { "amount": "90.00", "currency": "EUR", "display": "90,00 €" }, "tax_total": { … },
              "total": { … }, "base_total": null },
  "fx": null, "payment_terms_days": 30 }
```

Facts are the same document without any `display` member; `display` is produced by `wl_application::documents::display` (formatter 1: Italian `1.234,56 €` / `1.234,56 USD`, English `€1,234.56` / `USD 1,234.56`; long dates in the document language). Previews of drafts set `draft = true` and `number = null`.

---

## 6. Edge Cases, Spec Impact & Help Impact

<!-- OWNER: sp-architect for all three subsections (§6.1, §6.2, §6.3).
     sp-qa MUST cover §6.1 with tests in §7.1/§7.2 but MUST NOT modify §6.2 or §6.3.
     §6.2 is conditional — see spec-impact-trigger.md for inclusion rules.
     §6.3 is conditional — see help-impact-trigger.md for inclusion rules. -->

### 6.1 Edge Cases

UI states use canon component names (C47 Empty state, C48 Loading/progress, C36, C79, C86, C87, C89).

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-01 | **Empty:** no Business root configured | V27/V106 show C47 with one "choose Business root" action (V35); managed operations return `BUSINESS_ROOT_NOT_SET`; issue still works (AD-01) and only the working copy is skipped: `IssuedDocument.working_copy = Skipped(NoBusinessRoot)`, shown in V105. |
| EC-02 | **Empty:** fresh dataset, no template, default, issuer or folder template rows | `template.list` shows the nine built-ins as not yet registered; `folder_templates` returns the four defaults as `NotYetCreated`; `issuer.get` returns `NotYetCreated`; reads write nothing; V28 shows built-ins, never C47 for "no templates". |
| EC-03 | **Empty:** record with no folder, no file, no rendition | C47 per surface with the single relevant action (create folder, associate, generate); `document.list` returns an empty page. |
| EC-04 | **Empty:** imported template without parameters | V117 offers no customization and points to V30 advanced editing (FR-22). |
| EC-05 | Issue with issuer missing legal name, or no document language | Dry run and confirm fail `ISSUER_INCOMPLETE` / `DOCUMENT_LANGUAGE_REQUIRED`; no journal row, no number. |
| EC-06 | Client default incompatible (type, schema major or language) | `Resolution.resolved = None`, the candidate is in `rejected`; V120 offers the global default explicitly; issue fails `TEMPLATE_INCOMPATIBLE` until a choice is made. |
| EC-07 | Validator not configured, not runnable (Flatpak), failing, or timed out; format PdfA2u | Journal `failed` with the code, nothing numbered; V121 shows the distinct state in C86; V122 offers ordinary PDF; the next document defaults to PDF/A-2u again. |
| EC-08 | Validator prints a report for another profile, several jobs, or unparseable JSON | `failed` (never `passed`); report kept as a blob when ≤ 8 MiB. |
| EC-09 | Compile error, denial or limit during issue | `RENDER_*` with diagnostics (virtual paths only); journal `failed`; nothing numbered; earlier renditions untouched (FR-15). |
| EC-10 | **Concurrency:** two issues from one sequence while both render | Each renders with its provisional number; the second commit sees N ≠ P, rolls back and re-renders with N; after 3 races `NUMBER_RACE`; no mismatched PDF is ever committed (FR-33). |
| EC-11 | **Concurrency:** the draft changes (another process edits lines) during render | Step 3 recomputes the plan; token differs → `PLAN_STALE`, journal `abandoned`, blobs stay orphan files (no rows), nothing numbered. |
| EC-12 | **Concurrency:** policy turned to Read-only or Disabled during a CLI render | The render finishes or is cancelled; step 3's gate refuses; 0 publications after the restrictive acknowledgment (NFR-M5-07), which does not wait for the render. |
| EC-13 | Kill after step 1, 2 or 3 | Restart: `prepared`/`rendered` journals whose record is still a draft become `abandoned` (retry with the same key re-runs); `committed` without `published` retries the working copy; never an issued record without its PDF (blob durable before 3) (FR-32). |
| EC-14 | Retry with the same key after success, `failed` or `abandoned` | Success: stored result, no second render or number. Failed or abandoned: a new journal row, `attempt` + 1, under the same key. Different payload (other `request_sha256`) with the same key: `IDEMPOTENCY_MISMATCH` (existing code). |
| EC-15 | Disk full while putting a blob | `DISK_FULL`; temp removed; journal `failed`; nothing numbered. |
| EC-16 | Template calls `plugin` or `std.plugin` with inline bytes, imports `@preview/…`, reads `/etc/passwd`, `../x` or an absolute Windows path | `RENDER_DENIED` (plugin, package, path); evidence in hostile fixtures; no host path in diagnostics or logs (FR-14, MC-02). |
| EC-17 | Infinite loop, 1 GiB allocation, 501 pages, 60 MiB PDF | Time: killed at 30 s, reaped; memory: marker then abort, or OS backstop; pages/output: `Failed{Limit}`; all `RENDER_LIMIT` with `which` (FR-15). |
| EC-18 | Worker binary missing, crashed or returns a malformed or oversized frame | `RENDER_FAILED` with a non-host message; preview shows the last valid page marked stale in C36, never a blank success. |
| EC-19 | **Concurrency:** rapid edits while a preview renders | Older generations are cancelled or discarded by tag; only the latest result is shown; cache bound holds (FR-25). |
| EC-20 | Glyph not in bundled fonts (e.g. CJK client name) | Rendered with a missing-glyph warning listed in V104/V105 and stored in the rendition; no host font is consulted (FR-21). |
| EC-21 | Regenerate in another language, with another template, or failing | New `regeneration` rendition from frozen facts; canonical amounts identical; original row and blob untouched; failure leaves all renditions as they were (FR-30, FR-37). |
| EC-22 | Record issued under M4 (no facts) | `document.regenerate`, preview of issued state and bundle export refused with `FACTS_MISSING` until `document.capture_facts` (GUI, confirmed) stores facts flagged `captured_after_issue`; financial values unchanged (OQ-06). |
| EC-23 | Path with `CON.txt`, `a:b`, trailing dot, NFD vs NFC duplicate, `Fattura` vs `fattura`, a symlink or junction in the chain, > 32 000 units | Refused with the specific `PATH_*` before any change (FR-05). |
| EC-24 | Associate onto an existing name | `AssociateResult.conflicts`, nothing applied; the user picks KeepBoth, Skip or ReplaceMovingExistingToTrash (FR-06). |
| EC-25 | **Concurrency:** the same file associated twice, or identical files under two records | Blob deduplicated; two `fs_entry`/`file` rows; backup stages one entry and restores (FR-11, B6). |
| EC-26 | A blob file truncated or replaced in `files/`, or a stray partial file in `blob-tmp/` | Altered or missing referenced blob: every backup fails `BLOB_INTEGRITY` naming the hash, recorded in the backup trail, until the dataset is restored from the latest verified archive holding it (AD-03). Orphan and temp files: no incident, no failure; swept after 24 h. |
| EC-27 | **Concurrency:** a file added while a backup runs | Its blob has no row in the snapshot, so it is not staged; the archive restores; the next backup includes it (FR-11). |
| EC-28 | Old archive (schema 3–5) restored | Migrates to 6; `blob` backfilled from `file`; counts equal the manifest plus one audit row; set-based blob check passes (NFR-M5-11). |
| EC-29 | Managed working copy edited, deleted or moved outside the app | Rescan: modified → new captured version; deleted → `missing` with relink and restore-from-store; same hash elsewhere → move suggestion, applied only by `AcceptMove` (FR-08). |
| EC-30 | Protected copy (issued PDF in the Invoices folder) altered or deleted | `fs_incident` with expected hash, V127 C89 "integrity incident" row, recovery = restore working copy from the store; the stored original is untouched (FR-10). |
| EC-31 | Delete with trash unavailable (no portal, network share) | Dry run states permanent deletion; apply requires `UserConfirmed` for permanent deletion, else `PERMANENT_DELETE_NOT_CONFIRMED`; protected entries `FILE_PROTECTED` (FR-09). |
| EC-32 | Remove reference of a linked file | Row set `removed`; the external original is not opened, moved or deleted (FR-09). |
| EC-33 | Relocation interrupted (kill, disk full, target removed) | Recovery before any next file operation: all verified → switch and finish; else remove only journal-created files with matching hash and keep the old root; originals never removed before verification and explicit cleanup (FR-07). |
| EC-34 | Relocation target inside the old root, inside the dataset or a backup destination | Refused by the existing path policy before any copy. |
| EC-35 | Template ZIP with 501 entries, a 21 MiB file, 51 MiB expanded, a zip bomb ratio, a symlink entry, `data.json` or `.wasm` | `IMPORT_TOO_LARGE` / `IMPORT_UNSAFE_ENTRY` before anything is stored (NFR-M5-04). |
| EC-36 | **Concurrency:** draft edited in the app and externally | Reload reports per-file conflicts (base, app, disk hashes); `DRAFT_CONFLICT` until each is chosen; no content lost; an invalid draft is never promoted (FR-24). |
| EC-37 | Edit a published, used or built-in version; delete a version | `TEMPLATE_IMMUTABLE` / `TEMPLATE_BUILTIN`; no delete operation exists; FK and triggers refuse direct SQL (FR-31). |
| EC-38 | RTF with pictures, fields, headers, unknown control words or a non-1252 code page | Listed as unmapped with byte offsets in V91; raw source retained; mapping never claims lossless (FR-34). |
| EC-39 | No OS handler, portal cancelled, or printing unavailable | `DesktopOutcome::Unavailable(reason)`; V123 offers export via `document.save_as`; stored hash unchanged (FR-36). |
| EC-40 | CLI `document export-bundle` to a terminal, or MCP asking for a document | `STDOUT_IS_TERMINAL` exit 2; MCP has no such tool (NFR-M5-06). |
| EC-41 | Template package contains a font file | Refused at import and promotion with the unsafe-entry error; nothing is stored (AD-09). A resource other than a font whose licence forbids redistribution still marks a bundle `complete = false` (FR-35). |
| EC-42 | GUI leaves V117/V30/V35 with unsaved changes | V43 dirty guard per canon. |

### 6.3 Help Impact (conditional)

`AGENTS.md` declares no `help-root` and `docs/help/` does not exist, so the M3/M4 convention applies: the user-facing recovery guide in `docs/recovery/` and its identical GUI copy in `apps/gui/recovery/`. Schema 6 adds 15 counted tables the "Check the database" step does not count, and issued PDFs are now located through `doc_rendition.pdf_sha256`, which the archive-content table does not explain. Paths are relative to the repository root.

```yaml
help-impact:
  - page: docs/recovery/recovery.en.md
    section: 4-check-the-database
    change-type: update
    summary: "Both '4. Check the database' sections (Windows and Linux) gain a fourth command set, for schema-6 archives only, that counts the 15 new doc_*, fs_* and tpl_* tables (no new money columns); the schema list adds 6. Same edit in apps/gui/recovery/recovery.en.md."
    related-deltas: []
  - page: docs/recovery/recovery.en.md
    section: recovering-wordledger-data-without-wordledger
    change-type: update
    summary: "The files/ row of the archive-content table explains that issued PDFs, renditions, template files and bundles are also blobs, and how to find an issued invoice's original PDF from export/csv/doc_rendition.csv (pdf_sha256). Same edit in apps/gui/recovery/recovery.en.md."
    related-deltas: []
  - page: docs/recovery/recovery.it.md
    section: 4-controllare-il-database
    change-type: update
    summary: "Come per la guida inglese: un quarto gruppo di comandi, solo per gli archivi di schema 6, conta le 15 nuove tabelle doc_*, fs_* e tpl_*; l'elenco degli schemi include il 6. Stessa modifica in apps/gui/recovery/recovery.it.md."
    related-deltas: []
  - page: docs/recovery/recovery.it.md
    section: recuperare-i-dati-di-wordledger-senza-wordledger
    change-type: update
    summary: "La riga files/ della tabella dei contenuti spiega che anche PDF emessi, rendition, file dei modelli e bundle sono blob, e come trovare il PDF originale di una fattura da export/csv/doc_rendition.csv (pdf_sha256). Stessa modifica in apps/gui/recovery/recovery.it.md."
    related-deltas: []
```

---

## 7. Test Strategy

<!-- Section 7.3 is initially written by sp-pm.
     Sections 7.1 and 7.2 are written by sp-qa.
     sp-qa enriches 7.3 but does not remove existing tests. -->

### 7.1 Unit tests

<!-- OWNER: sp-qa. Which units need new tests? What behaviour must be covered? -->

Coverage tags: FR = §2, EC = §6.1, B1-B6 = assessment regressions, NFR = §3. Existing baseline (GUI, CLI, MCP, age recovery, v3/v4 compat) is not restated; the 8 label-only tests in `apps/render-worker/tests/boundary.rs` and 4 in `crates/documents` are replaced by protocol v2 equivalents, not deleted without one. Synthetic fixtures only.

**Domain, platform and packaging**

- [ ] `wl_domain::files::RelPath` — accepts NFC Unicode names at 255 UTF-16 units; rejects with the specific reason: empty, `.`, `..`, leading `/`, drive or UNC form, each of `\ : * ? " < > |`, control character, trailing dot or space, `CON`/`nul.txt`/`COM1`, 256 units; fold key equal for NFD/NFC and `Fattura`/`fattura` (property test) (FR-05, EC-23)
- [ ] folder-name pattern expansion — `{code}`/`{name}` sanitised to a valid component; a pattern containing a separator or reserved name is rejected and the stored template unchanged (FR-01, FR-02)
- [ ] `platform::managed_fs` — symlink and junction at first, middle and last component give `PATH_LINK_ESCAPE`; fold-equal sibling gives `PATH_CASE_COLLISION`; over 32 000 units `PATH_TOO_LONG`; place/rename onto an existing target, including one created after `resolve`, leaves its bytes unchanged; `remove_created` refuses a file whose hash differs; listing does not follow links (FR-05, FR-06)
- [ ] `platform::blob_fs` + `BlobStore` [B6] — temp file lives in `blob-tmp/`, never `files/`; same bytes twice deduplicate; existing target with other bytes gives `BLOB_INTEGRITY` plus incident and is not overwritten; injected disk-full and failed sync leave no blob and no temp file; `get` of a truncated blob fails; `ProfileArtifacts::clear` refused on a non-synthetic dataset (FR-10, FR-11, EC-15, EC-26)
- [ ] `platform::desktop` (fake portal/shell seam) — open/print pass an owner-only read-only `outbox/` copy, never the blob; NoHandler, PortalMissing, Cancelled are typed results; trash unavailable is reported, never replaced by a delete (FR-09, FR-36, EC-31, EC-39)
- [ ] `documents::framing`/`protocol` [B1] — round trip; wrong magic, header over 1 MiB, unknown field, protocol 1 or 3, truncated blob, length/hash/count disagreement, 501 files, 20 MiB + 1 entry, invalid `request_id`, pixels_per_pt 0.24 and 4.01, 9 raster pages each give a protocol error before any large allocation (FR-13)
- [ ] `documents::vpath` — accepts listed extensions; rejects absolute, `..`, depth 9, 256 bytes, case-fold duplicate, `.wasm`, backslash (FR-14)
- [ ] `documents::client::RenderClient` — injected deadline kills and reaps (`Timeout`); cancel acknowledged within 1 s; oversize request never spawns; oversize response or diagnostics gives `TooLarge`; stderr marker maps to `MemoryLimit`; malformed frame and non-zero exit map to `Protocol`/`Crashed` with no host path (FR-13, FR-15, EC-17, EC-18)
- [ ] `documents::manifest` — the §5.4 example parses; unknown key, bad colour, decimal outside bounds, choice not listed, text over 500, 51 parameters, unsupported schema major rejected naming the field; no-parameter manifest is valid (FR-16, FR-22, EC-04)
- [ ] `documents::package` — export/unpack round trip is byte-identical; 501 entries, 20 MiB + 1 file, expanded over 50 MiB, high-ratio bomb (stops while streaming), symlink, absolute, `../`, fold duplicate, `data.json`, `.wasm`, `\0asm` under `.png` each give `IMPORT_TOO_LARGE`/`IMPORT_UNSAFE_ENTRY` with nothing written (FR-16, NFR-M5-04, EC-35)
- [ ] source bundle builder — contains `data.json` byte-identical to the stored snapshot, sources, assets, `original.pdf`, `manifest.json`, `SHA256SUMS` matching every entry, `README.txt` whose command compiles with `--ignore-system-fonts` and the pinned compiler's built-in fonts (no `fonts/` directory); a non-redistributable asset is listed as omitted with `complete = false` (FR-29, FR-35, EC-41)
- [ ] `documents::rtf` — supported constructs map; pictures, fields, headers, unknown control words, non-1252 code page listed with byte offsets; truncated, deeply nested and binary input fail bounded without panic; raw bytes untouched (FR-34, EC-38)
- [ ] `documents::highlight` — spans lie on char boundaries for multibyte and broken source; over 1 MiB rejected (FR-23)

**Render worker (`apps/render-worker`)**

- [ ] restricted world [B2] — hostile fixtures: `plugin(bytes)`, `std.plugin(bytes)`, aliased `let p = std.plugin`, `import std: plugin`, `dictionary(std).plugin`, `eval("plugin")`, `@preview` import, `/etc/passwd`, `../x`, `C:\\x` each give `Denied` (or a compile failure that never runs WebAssembly), with no host path in diagnostics; valid built-in still compiles (FR-14, NFR-M5-05, EC-16)
- [ ] limits — infinite loop (parent deadline), allocation over an injected small `memory_bytes` (marker, abort), OS backstop with the allocator limit raised above it, `max_pages`+1, `max_output_bytes`+1; no partial PDF; next request succeeds (FR-15, NFR-M5-03, EC-17)
- [ ] outputs — PDF (A2u and Plain), raster (RGBA length = width x height x 4) and Check agree on page count; same request twice gives byte-identical PDF (fixed ident/timestamp); `today` equals the snapshot date; host fonts and `fc-list` are never consulted; CJK text yields `missing_glyph` warning, not an error (FR-12, FR-21, FR-25, NFR-M5-08, EC-20)

**Application (`ScriptedRenderer`, `PassingValidator`, `FailingValidator`, `NoValidator`)**

- [ ] `documents::facts` [B3] — every printed field present and language-neutral, no `display` member; missing legal name or address gives `ISSUER_INCOMPLETE` with fields; no language and no client locale gives `DOCUMENT_LANGUAGE_REQUIRED`; no journal or number either way (FR-19, EC-05)
- [ ] `documents::display` — formatter 1 golden values for EUR/USD, negatives, zero, grouping, long dates, it and en; independent of interface locale; IT and EN snapshots have identical non-display members for discount + tax + FX fixtures (FR-18, FR-37)
- [ ] `snapshot_struct!` schemas — committed `templates/schema/*` and variable reference equal the generated output; nine types' samples validate; JSON number as amount, missing required field, unknown major rejected naming the field (FR-17)
- [ ] `documents::issuance` [B4][B5] — guard/lock probe shows nothing held during render and validate; N = P commits; N != P rolls back and re-renders with N; third race gives `NUMBER_RACE`; failed, timed-out and unavailable validation commit nothing for PdfA2u; `OrdinaryPdfConfirmed` commits format `pdf`, choice recorded, no PDF/A field or label, and the next plan defaults to PdfA2u; options changed after the plan give `PLAN_STALE` (FR-27, FR-28, FR-33, EC-07, EC-10)
- [ ] `documents::journal`/recovery — every allowed stage transition and each refused one; kill after step 1, 2, 3 abandons or finishes per EC-13; retry after `failed` and after `abandoned` with the same key succeeds (see OQ-31) (FR-32, EC-13, EC-14)
- [ ] `documents::renditions` — regeneration reads frozen facts only (edited client, rate, issuer have no effect); failure adds no row; second original gives `ORIGINAL_EXISTS`; M4 record without facts is refused until capture (FR-30, FR-37, EC-21, EC-22)
- [ ] `documents::preview` — draft has `number = null`, `draft = true`; writes nothing and never calls the sequence; same template version and snapshot builder as issue (FR-25, FR-26)
- [ ] `templates::defaults` — explicit > client > global > `TEMPLATE_DEFAULT_MISSING`; incompatible by type, major or language lands in `rejected` with `resolved = None`; rollback pins an older version (FR-20, FR-31, EC-06)
- [ ] `templates::versions`/`catalogue` — built-ins listed before registration with no write; customize adds only `params.json` (sources byte-identical); invalid or failing draft is not promoted; published/built-in writes give `TEMPLATE_IMMUTABLE`/`TEMPLATE_BUILTIN`; reload reports base/app/disk hashes and `DRAFT_CONFLICT` until each file is chosen (FR-21, FR-22, FR-24, FR-31, EC-02, EC-36, EC-37)
- [ ] `templates::legacy` — catalogue stores exact bytes; map creates a draft only, keeps raw source, returns unmapped list (FR-34)
- [ ] `files::folders`/`entries` — default layouts per owner kind; ensure twice changes nothing; adopt moves nothing; renamed template leaves ids and existing paths; conflicts give empty `applied`; KeepBoth picks a free ` (2)` name; Replace trashes first; failed move keeps source and creates no row (FR-01, FR-02, FR-03, FR-06, EC-24)
- [ ] backup inventory selection — every managed capture has a blob row; `include_content` allowed only for linked entries and captures a blob when set, none when unset; toggling it changes the next backup's referenced set only (re-captured by `files.rescan` after an external change; setting it on a missing source gives `FILE_MISSING`) (FR-04)
- [ ] `files::rescan`/`integrity` — new, modified (new version, old blob kept), missing, move suggestion; two candidates never auto-assigned; protected altered/deleted copy raises incident, not a version; remove_reference never touches the external file; protected entries give `FILE_PROTECTED` (FR-08, FR-09, FR-10, EC-29, EC-30, EC-32)
- [ ] `files::operations` — dry run writes nothing; intent committed before each action; recovery finishes forward only when all verified, else removes only matching journal-created files (FR-07, EC-33)
- [ ] `registry.rs` + errors — every new operation classified with §5.1.1 class, exposure, revision and key; every new one MCP `Hidden`; each §5.1.2 code serialises without host path; new request DTOs refuse unknown fields (NFR-M5-06)

**Persistence, adapters and architecture**

- [ ] migration `0006` — schema 5 to 6 keeps all M4 counts and values (+1 audit), seeds no counted row, backfills `blob` from distinct `file` rows; two lengths for one hash abort as `DATASET_DAMAGED` leaving schema 5 (NFR-M5-11, EC-28)
- [ ] `0006` triggers and constraints by direct SQL — update/delete of `blob`, `doc_facts`, `doc_rendition`, published versions and their files, protected `fs_entry`, backward journal stage, rendition on a draft version, delete of a used version (FK), second original, unconfirmed non-passed invoice original are all refused (FR-10, FR-31, EC-37)
- [ ] `records.rs` digest [B6] — two identical `file` rows over one blob give one stable digest; schema-3 definition unchanged; new `RecordCounts` fields default for old manifests (FR-11, EC-25)
- [ ] GUI feature reducers — preview latest-generation wins, 300 ms debounce, LRU bounded at 32 pages / 256 MiB, last valid page marked stale on failure; C78 stages only from backend evidence; V43 dirty guard; C47 per empty surface; it/en key and placeholder parity (FR-25, FR-38, FR-39, FR-40, NFR-M5-12, EC-01, EC-03, EC-18, EC-19, EC-42)
- [ ] CLI argument parsing — `--template`, `--language it|en`, `--ordinary-pdf`, `--format pdf|pdfa`; invalid value rejected; no option accepts an output or host path (EC-40)
- [ ] `tests/check_architecture.py` — GUI, CLI and MCP closures contain no `typst*` or `wasmi*` crate except the allowlist `typst-syntax`, `typst-timing` and `typst-utils` (pulled in through wl-documents), and nothing else; worker has no persistence/network edge; only AD-19 dependencies; each new rule has a failing sample in `test_check_architecture.py`; `traceability_contract.py` accepts a set of milestones and no M5 row stays PLANNED; licence inventory lists every new crate, font and asset (FR-12, NFR-M5-09, NFR-M5-10)

### 7.2 Integration tests

<!-- OWNER: sp-qa. -->

**Missing external tools are reported, never skipped by an early return.** This container has no veraPDF, Java or age.

- `[AGE]` follows the existing `age_tool` rule in `recovery.rs`: missing fails; `WL_ALLOW_MISSING_AGE=1` reports not verified locally and is refused in CI.
- `[VERAPDF]` (veraPDF + Java): `#[ignore = "needs WL_VERAPDF (veraPDF, Java); MC-01 evidence"]`, so every run counts it as ignored; run with `--ignored` and no usable `WL_VERAPDF` it fails. Until a recorded pass, MC-01 independent validation is "not evidenced" (OQ-01, OQ-24). All other validator tests use a test-built fake executable.
- `[TYPSTCLI]` (pinned 0.14.2) and `[POPPLER]` (`pdftotext`, `pdffonts`; present here, to be installed by CI on both OSes): same rule as `[AGE]`, with `WL_ALLOW_MISSING_TYPST=1` / `WL_ALLOW_MISSING_POPPLER=1`.

**Operation coverage** (each through backend-local on a real temporary dataset; response shape per §5.1; success then error)

- [ ] `document.list`, `document.get`, `document.verify` — filter/paging and Intact; unknown id not found; altered blob reports Altered with expected hash and incident (FR-10)
- [ ] `document.preview` — record, rendition and sample pages; cancel, deadline and compile error give typed errors and leave database and blobs unchanged (FR-25, FR-26, EC-09)
- [ ] `document.generate`, `document.regenerate` — all nine types in it and en; keyed replay returns the first result; renderer timeout adds no row (FR-21, FR-30, EC-21)
- [ ] `invoice.issue`, `credit_note.issue` — dry run then confirm stores facts, original, bundle, committed journal in one commit, then working copy; renderer timeout, validator timeout and disk full leave the draft unnumbered; replay renders once; same key with another payload is `IDEMPOTENCY_MISMATCH`; M4 batch path included; without a Business root issue succeeds (FR-32, EC-01, EC-09, EC-14, EC-15)
- [ ] `document.capture_facts` — M4 record gets facts flagged `captured_after_issue`, financial rows unchanged; incomplete issuer or stale revision refused (EC-22)
- [ ] `document.export_pdf`, `document.export_bundle`, `document.save_as`, `document.open`, `document.print` — bytes hash to `pdf_sha256`; missing blob gives `BLOB_INTEGRITY`; unwritable or existing target leaves it unchanged; Unavailable handler keeps the hash (FR-35, FR-36, EC-39)
- [ ] `issuer.get`, `issuer.save`, `validator.status`, `validator.set` — NotYetCreated read writes nothing; lazy create then revision update; stale revision refused; unset, non-executable, hanging (timeout), and report over 8 MiB give the distinct states (FR-19, FR-27, EC-02, EC-07)
- [ ] `template.list`, `template.get`, `template.resolve`, `template.variables`, `template.highlight` — built-ins without rows, used flags, rejected candidates; unknown id or type and oversize text refused (FR-20, FR-23, EC-02, EC-06)
- [ ] `template.derive`, `template.customize`, `template.draft_file_get`, `template.draft_file_put`, `template.promote`, `template.discard_draft`, `template.check` — draft-to-published cycle; stale revision, published target, out-of-range value, unsafe path, syntax error (file and line) and check timeout refused (FR-22, FR-23, FR-24, FR-31)
- [ ] `template.checkout`, `template.reload` — owner-only workspace, external edit reloaded; conflict, added link and oversize file refused with draft intact (FR-24, EC-36)
- [ ] `template.import`, `template.export`, `template.set_default` — export then import into another dataset renders samples; every EC-35 archive leaves row and blob counts unchanged; existing export target untouched; default on a draft or incompatible version refused (FR-16, FR-20, EC-35)
- [ ] `legacy.catalogue`, `legacy.map` — synthetic RTF preserved byte for byte, draft and report produced; oversize or non-RTF input refused (FR-34, EC-38)
- [ ] `business_root.set`, `folder_template.save`, `folder_template.list`, `folders.ensure`, `folders.get`, `folder.adopt` — first set and idempotent creation; read-only root, root inside dataset, linked root component, reserved name refused with nothing created; second root set points to relocation (FR-01, FR-02, FR-03, EC-01, EC-02)
- [ ] `files.associate`, `files.list`, `file.get`, `file.set_backup_inclusion`, `file.open` — copy/move/link with Unicode names; conflict and target-appears-late apply nothing; more than 100 sources, missing source, no root give typed errors (FR-03, FR-05, FR-06, EC-23, EC-24)
- [ ] `files.rescan`, `files.reconcile`, `file.restore_working_copy`, `file_incident.list` — each state and resolution; cancel mid-scan leaves consistent rows; unavailable root gives `BUSINESS_ROOT_UNAVAILABLE` without marking all missing; restore never overwrites silently (FR-08, FR-10, EC-29, EC-30)
- [ ] `file.remove_reference`, `file.delete`, `relocation.cleanup` — trash after confirmation; trash unavailable without `UserConfirmed` gives `PERMANENT_DELETE_NOT_CONFIRMED`; protected gives `FILE_PROTECTED`; stale revision or plan token refused; cleanup before verification refused (FR-09, EC-31, EC-32)
- [ ] `relocation.run`, `folders.bulk_rename`, `files.recover`, `files.sweep_orphans` — verified copy then switch; kill (child process) before and after every intent/done write, disk full and removed target recover per AD-06; pending journal gives `FS_OPERATION_PENDING`; target inside old root, dataset or backup destination refused; sweep keeps referenced blobs and files younger than 24 h (FR-07, EC-26, EC-33, EC-34)

**Cross-component regressions and evidence**

- [ ] `m5_backup` [B6] `[AGE]` for the encrypted case — duplicate attachments, two records sharing bytes, stray `blob-tmp/` partial, orphan and file added between snapshot and staging: backup, restore and verify pass with exact counts and set equality; truncated, replaced and missing referenced blob fail `BLOB_INTEGRITY` naming the hash with no archive published; selected linked content restores, unselected does not (FR-04, FR-11, EC-25, EC-26, EC-27)
- [ ] `v5_compat` — committed v5 archive (and v3, v4) restores and migrates to 6; counts = manifest + one audit row (NFR-M5-11, EC-28)
- [ ] issuance concurrency — two processes on one sequence with a gated renderer: distinct numbers, each stored PDF text prints its own [POPPLER]; draft edited mid-render gives `PLAN_STALE`; policy set Read-only or Disabled mid-render is acknowledged within 3 s with 0 publications afterwards, also for generate and regenerate [B5] (FR-33, NFR-M5-07, EC-10, EC-11, EC-12)
- [ ] issuance crash matrix — child killed after steps 1, 2, 3 and before `published`; restart and same-key retry give one number, one original, and every issued record has a readable PDF (FR-32, EC-13)
- [ ] real worker end to end — backend-local locates the built worker; missing, stub-version and crashing binaries give `RENDER_FAILED` and no record change (FR-12, EC-18)
- [ ] sandbox evidence (MC-02) — each hostile fixture run through preview, import, promote and issue with a network listener: 100 % denied, 0 connections, logs and diagnostics contain no host path or payload marker, no child left alive (FR-14, FR-15, NFR-M5-05, EC-16, EC-17)
- [ ] MC-01 `[VERAPDF]` — real issued invoice and credit note pass veraPDF 2u with tool, version, profile, report hash recorded; a deliberately non-conforming PDF is recorded `failed` (FR-27). Without the tool: fake-executable tests for passed, non-compliant, other profile, two jobs, junk JSON, timeout, no Java (EC-07, EC-08)
- [ ] MC-01 amounts `[POPPLER]` — IT and EN renditions of a discount/tax/FX invoice print identical canonical amounts; `pdffonts` shows only embedded fonts from the compiler's set (FR-18, FR-21, FR-37)
- [ ] bundle reproduction `[TYPSTCLI]` `[POPPLER]` — unzip, verify `SHA256SUMS`, compile with the README command offline on Linux and Windows: same page count, text and amounts (FR-29, FR-35, NFR-M5-08)
- [ ] MC-03 — regenerate twice, once failing: original row, blob and working copy hash unchanged (FR-30)
- [ ] CLI processes — issue with issuer and `--ordinary-pdf`; confirm with different options is `PLAN_STALE`; without a validator exit maps to `VALIDATION_UNAVAILABLE`; export to a pipe gives exact bytes, to a terminal exit 2 `STDOUT_IS_TERMINAL`; MCP tool list unchanged (FR-28, NFR-M5-06, EC-05, EC-40)
- [ ] NFR measurements (release, reference machine, record git SHA, hardware, toolchain) — 10-page invoice preview first page <= 3 s p95 and final PDF <= 5 s p95; no UI block over 150 ms and cancel within 1 s during render, validation, rescan and relocation (NFR-M5-01, NFR-M5-02)
- [ ] determinism — fixture manifest (generator 4) byte-identical on Linux and Windows, `--locked` builds, rendering with network disabled (NFR-M5-08, NFR-M5-09)
- [ ] manual, recorded as manual and pending until done — Flatpak portals (open, print, trash, chooser), Windows open/print/trash and junctions; automated CI uses the test adapter (FR-36, OQ-13)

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
| FR-01 | A configured empty Business root | Client, project and job folders are requested twice | The default layout exists once; the second request changes nothing |  |
| FR-01 | A Business root that is read-only or inside the application data directory | The user selects it | It is refused with the reason and nothing is created |  |
| FR-02 | Existing client folders | The folder template and names are edited | New records use the new pattern; existing folders and associations are untouched |  |
| FR-02 | A folder name containing a reserved name or separator | The template is saved | Validation rejects it and keeps the previous template |  |
| FR-03 | A file and an existing folder outside the root | The user drops the file, then adopts the folder | The file is copied and marked managed; the folder stays in place, marked linked |  |
| FR-03 | A move whose destination write fails | Move is confirmed | The source remains intact and no managed association is created |  |
| FR-04 | One managed and two linked files, one selected for backup | A backup is created and restored | The managed file and the selected content restore; the other keeps only its reference | Backup tests expecting an empty documents section |
| FR-04 | A selected linked file that is missing | A backup runs | `BackupRunReport.linked_content_missing` lists it; only an earlier captured version, if any, is in the archive |  |
| FR-05 | Unicode file names | Files are associated, backed up and restored on the other OS | Names and relative paths are preserved |  |
| FR-05 | Paths with .., an absolute path, CON, a case-only duplicate and a symlink leaving the root | Each operation is attempted | Each is refused and the filesystem is unchanged |  |
| FR-06 | A target that already exists | The user chooses keep both | The new file gets a distinct name and the existing bytes are unchanged |  |
| FR-06 | A target that appears between plan and execution | The operation runs | It fails closed without overwriting |  |
| FR-07 | A dry run of a root relocation | Relocation is confirmed | All copies are verified before originals are released and associations resolve |  |
| FR-07 | A process kill at each journal stage | The application restarts | Relocation resumes or rolls back with no lost or half-associated file |  |
| FR-08 | Files added, edited, removed and renamed externally | A rescan runs | Each is classified, missing files offer relink, and rows use C89 in V127 per canon |  |
| FR-08 | Two candidates with the same content for one missing file | A rescan runs | They are shown as suggestions and nothing is reassigned |  |
| FR-09 | A linked file and a managed file | Unlink, then delete with confirmation | The external original remains; the managed file goes to the OS trash |  |
| FR-09 | No trash facility is available | Delete is requested | A C51 dialog per canon warns of permanent deletion; cancel changes nothing |  |
| FR-10 | An issued PDF and snapshot | Delete, move, rename and overwrite are attempted | All are refused |  |
| FR-10 | A stored original altered outside the application | Verification runs or it is opened | An integrity incident shows the expected hash; the altered bytes are never accepted as a version |  |
| FR-11 | Two associations with identical content and issued documents | Backup then restore into a new dataset | Restore verifies with exact counts and hashes | Backup, records and artifact-store tests |
| FR-11 | A truncated temporary file, an orphan file and a concurrent add | Backup then restore | The archive restores; the temporary and orphan files are ignored without an incident and later backups pass |  |
| FR-12 | A versioned invoice snapshot | Preview and export run | The worker process returns the output and the GUI process links no Typst compiler | documents and render-worker tests (label-only request) |
| FR-12 | The worker binary is missing or a different version | Generation is requested | An actionable error is returned and no record changes |  |
| FR-13 | A valid request | Cancel is sent during compilation | The request ends, no output is published and the next request succeeds | render-worker protocol tests |
| FR-13 | Malformed, oversize and wrong-version messages | Each is sent to the worker | Each is rejected with a bounded diagnostic and no PDF |  |
| FR-13 | A template package, or a worker request, that contains a font file | Import, promotion or render is requested | Each is refused with the unsafe-entry error; nothing is stored or rendered |  |
| FR-14 | A built-in template | It is compiled offline | It succeeds using only bundled resources |  |
| FR-14 | Fixtures using traversal, absolute path, symlink, package import, .wasm, plugin() and std.plugin() | Each is compiled | Each is denied with recorded evidence and no host data in the diagnostics |  |
| FR-15 | A representative multipage invoice | It is compiled | It finishes within all limits |  |
| FR-15 | Infinite-loop, memory-bomb and page-bomb templates | Each is compiled | Each is killed within the NFR limits, reaped and cleaned; the application stays usable |  |
| FR-16 | An exported template ZIP | It is imported into another dataset | Manifest, parameters and metadata match and it renders its samples |  |
| FR-16 | ZIPs with traversal, links, duplicate names, bad schema or excess size | Import is attempted | Each is rejected and the library is unchanged |  |
| FR-17 | Fixtures for every document type | Snapshots are serialized | They validate against their schema and every amount is a string |  |
| FR-17 | A float amount, unknown schema version or missing required field | Validation runs | The request is rejected naming the field |  |
| FR-18 | FIN fixtures with taxes, discounts and FX | A document is rendered | Printed values equal the core display strings |  |
| FR-18 | A template that recomputes a total differently | It renders | Stored accounting values are unchanged |  |
| FR-19 | A complete issuer and an eligible invoice | It is issued, then issuer and client are edited | Stored snapshot and PDF keep the values at issue |  |
| FR-19 | No issuer identity or no document language | Issue is attempted | It is refused naming the missing field, with no number allocated |  |
| FR-20 | Explicit, client and global defaults | A document is prepared under each combination | The documented precedence applies and V120 shows the resolved template per canon C63 |  |
| FR-20 | A client default incompatible with the locale | The document is prepared | V120 reports it, leaves resolution empty and offers the global default explicitly |  |
| FR-21 | Nine document types with synthetic records | Each is generated in Italian and English | Every one renders with accented text and A4 default, under either interface language |  |
| FR-21 | A glyph absent from the compiler's fonts | Generation runs | It is reported and no silent host-font fallback occurs |  |
| FR-22 | A template with declared parameters | Colour and margins are changed, previewed and saved | A new version exists, sources are byte-identical and V117 uses C85 per canon |  |
| FR-22 | An out-of-range value or a template without parameters | Customization is used | The value is rejected, or only advanced editing is offered |  |
| FR-23 | A draft template | It is edited and validated | V30 uses C37 per canon with highlighting, file list and variable reference |  |
| FR-23 | A syntax error | Validate runs | File and line are shown with no unrelated host path |  |
| FR-24 | A valid draft edited externally | Reload then promote | The reloaded content becomes a new immutable version |  |
| FR-24 | Conflicting internal and external edits, or an invalid draft | Reload or promote | The conflict is shown without data loss; an invalid draft is not promoted |  |
| FR-25 | A multipage draft | Preview, navigate and zoom | V29 shows C36 per canon and its page layout matches the exported PDF |  |
| FR-25 | Rapid successive edits or a failing compile | Preview updates | Stale results are discarded and the last valid preview is marked stale, never blank success |  |
| FR-26 | A draft invoice | It is previewed repeatedly | The next number, status and records are unchanged |  |
| FR-26 | A preview of a draft invoice | The output is inspected | It is marked as a draft and is absent from the issued archive |  |
| FR-27 | A configured validator that passes | An invoice is issued with defaults | PDF/A-2u is stored as independently validated with tool, version, profile and report |  |
| FR-27 | No validator, a failing validator or a validator timeout | Default issue is attempted | Issue is blocked, nothing is numbered and V121 shows the distinct state per canon C86 |  |
| FR-28 | Validation unavailable | The user confirms ordinary PDF for this invoice via V122 (or CLI confirmation) | It issues with format, choice and provenance recorded and no PDF/A label |  |
| FR-28 | An earlier ordinary-PDF choice | The next invoice is prepared | The default is PDF/A-2u again; MCP cannot make the choice |  |
| FR-29 | An issued invoice | The stored bundle is compiled independently | All snapshot items are present, hashes match and text and amounts reproduce |  |
| FR-29 | A later change of template, client, rate and locale | The issued document is opened | PDF hash and snapshot are unchanged |  |
| FR-30 | An issued invoice | It is regenerated | A separate rendition appears in C87 per canon; the original hash is unchanged |  |
| FR-30 | A failing regeneration | It runs | The original and prior renditions remain and the failure is reported |  |
| FR-31 | A version used by an issued document | A new version is published, then rolled back | New documents use the selected version; the used version is unchanged |  |
| FR-31 | A used or built-in version | Overwrite or delete is attempted | It is refused and its sources remain in backups |  |
| FR-32 | An eligible invoice | Issue runs, and the same idempotent request is retried | One number, one original and one issued record exist |  |
| FR-32 | A kill, full disk or compile failure at each stage | The application restarts or reports | The draft or tracked reservation is recoverable; no issued record lacks its PDF | M4 financial issue and batch tests |
| FR-33 | A render prepared with a provisional number | Publication commits normally | Stored, printed and allocated numbers are identical |  |
| FR-33 | Another issue takes the number, or revision or permission changes, during render | Publication runs | It re-renders or fails closed; no mismatched or unauthorized artifact is published |  |
| FR-34 | A synthetic RTF template and document | They are catalogued and mapped | Original hashes match and supported constructs map to a draft template |  |
| FR-34 | An RTF with unsupported constructs | Mapping runs | V91 lists them per canon, retains raw source and does not claim lossless conversion |  |
| FR-35 | An issued invoice | Its bundle is exported and compiled offline by an independent Typst CLI on Linux and Windows | It compiles with matching text and amounts and contains the original PDF |  |
| FR-35 | A resource whose licence forbids redistribution | A bundle is exported | The gap is disclosed and the bundle is not described as complete |  |
| FR-36 | A stored PDF | Open and Print are used | The OS facility receives it and its hash is unchanged |  |
| FR-36 | No handler or a cancelled portal | Open or Print is used | V123 reports it per canon and offers export; stored bytes are unchanged |  |
| FR-37 | A frozen invoice with discounts, taxes and FX | Italian and English renditions are made | Canonical amounts in both are identical; only language and formatting differ |  |
| FR-37 | Interface language and regional format differ from document language | Renditions are made | Amounts are still identical and the frozen original is unchanged |  |
| FR-38 | Each file surface in Italian and English | It is used by keyboard | V27, V35, V76, V106 and V127-V129 use C34, C35, C79 and C89 per canon with visible focus |  |
| FR-38 | A missing file or a refused path | The surface renders | Status shows text plus token danger or warning per canon, never colour alone |  |
| FR-39 | Each template surface | It is used by keyboard | V28, V30, V91 and V117-V120 use C37, C63 and C85 per canon |  |
| FR-39 | Unsaved template defaults or drafts | The user leaves | The V43 dirty guard appears per canon; an empty catalogue uses C47 |  |
| FR-40 | A draft invoice | It goes through generate, preview, review and issue | V29, V104, V105 and V123 use C36, C78 and C87 per canon; only backend evidence completes a stage |  |
| FR-40 | A long render | The user navigates and cancels | C48 shows progress, the UI stays responsive and no stage is marked successful |  |
| FR-01 | The folder settings surface with no root, then a root | The owner sets the root and creation preference | V35 uses C34 (read-only path + Browse), C27 patterns and C15 "Create automatically" per canon; V27 without a root shows C47 with one action |  |
| FR-02 | Edited folder patterns | Preview folder changes is used | V35 shows the dry run with no filesystem change; an invalid pattern stays as raw draft with first-invalid focus per canon V35 |  |
| FR-03 | A dropped file and an existing folder | The association surface opens | V128 offers copy by default, explicit move, link and adopt, and the backup opt-in; ownership shows as C79 Managed/Linked text |  |
| FR-04 | Managed, linked and linked-with-content entries | The files surface renders | V106 C79 shows ownership and availability separately and backup inclusion only as reported by the backend |  |
| FR-05 | A source whose name is refused | Association is confirmed | V128 shows the specific reason as text and keeps the selection; nothing is shown as associated |  |
| FR-06 | An existing target name | Association is confirmed | V128 lists the conflict with Keep both, Skip and Replace (to trash) per canon "verify conflicts; no overwrite"; cancel changes nothing |  |
| FR-07 | A relocation plan with a collision | V76 is opened | V76 shows current path, proposed path, collision/validation and rollback status as C43 text; blocked rows prevent apply |  |
| FR-10 | An altered protected working copy | Reconciliation is opened | V127 shows a C89 "integrity incident" row with expected hash and restore action, never an accept-as-version action |  |
| FR-11 | A referenced blob is missing | A backup runs | It fails naming the hash, the previous archive is untouched and no success is shown |  |
| FR-16 | A valid and a hostile template ZIP | Each is imported in the GUI | V119 shows validation results before storing; rejection leaves the V28 catalogue unchanged |  |
| FR-19 | An empty issuer in V32 business settings | Name and address are saved, or omitted at issue | The issuer fields are a C55 group per canon V32; the refusal names each missing field |  |
| FR-21 | Interface language English, document language Italian | A document is generated | V29 and V104 show template (C63) and document language separately from the interface language |  |
| FR-24 | A reload conflict | V30 is open | V30 shows the conflict state, keeps the raw draft and disables promote per canon V30 |  |
| FR-26 | A draft invoice | It is previewed in the GUI | V29 shows the draft marker and no number; no issue or archive state is claimed |  |
| FR-29 | An issued invoice | Its archive entry is opened | V123 and C87 show format, validation, compiler, fonts, snapshot, template version and original hash read-only |  |
| FR-31 | A template with published and used versions | History is opened | V118 lists versions, offers select/rollback and no edit of published or built-in versions |  |
| FR-32 | An interrupted issue | The application restarts and V105 is shown | V105 reports issuance, PDF, validation and archive status separately per C78, with no duplicate-issue action |  |
| FR-33 | Another issue takes the provisional number | Publication runs | V105 shows only the committed number, matching the PDF text, or the NUMBER_RACE failure with retry |  |
| FR-35 | An issued invoice with a licence gap | The bundle is exported from the archive | V123 offers export and discloses the gap in text; it never presents the bundle as complete |  |
| FR-37 | Italian and English renditions | The archive is viewed | V123 lists each rendition with its language and role; only the original is marked original per C87 |  |
| FR-12 | A draft invoice and a worker that is missing | Preview is requested | V29 shows an error state with a reason; C36 never shows a blank success |  |
| FR-15 | A template exceeding a limit | Preview is requested in V30 | Diagnostics name the limit, the editor stays responsive and keeps the draft per canon V30 |  |
| FR-14 | A template calling plugin() | It is validated in V30 | The denial appears with file and line per C37 and no host path |  |

---

## 8. Open Questions

<!-- All agents may append to this section. No agent removes another's entries.
     Mark resolved items with [RESOLVED] and the resolution, do not delete them. -->

- [ ] **OQ-01** — **Blocking for MC-01 (owner)**: no veraPDF or Java exists in the dev container or CI, and packaging a validator needs owner approval (LP plan §4, AR-17); MC-01 cannot be recorded as passed until an independent validator run exists. [ASSUMED] the app invokes an external, user-configured veraPDF; nothing is downloaded, bundled or added to the image; without it verified PDF/A-2u issue is blocked and only explicit ordinary PDF proceeds.
- [ ] **OQ-02** — [ASSUMED] A Flatpak build may be unable to run a host validator; validation then reports unavailable there. The Architect confirms; owner accepts or approves packaging.
- [ ] **OQ-03** — Vision gap: `docs/canon/product-vision.md` does not exist. Alignment was checked against parent LP §2 (goals 1, 3, 6; non-goal 6) and v0.18 §1.1; no conflict found.
- [ ] **OQ-04** — [ASSUMED] Only invoices and credit notes are "finalized financial documents" (immutable issue, PDF/A-2u default); the other seven types default to ordinary PDF with PDF/A selectable, and each saved rendition keeps its snapshot.
- [ ] **OQ-05** — [ASSUMED] Every path that issues an invoice or credit note, including existing CLI and batch paths, produces the document in the same operation; a render failure means no issue.
- [ ] **OQ-06** — [ASSUMED] Records issued under M4 have no frozen issuer or language: nothing is backfilled silently; a first rendition needs explicit user-supplied values, labelled as captured after issue, with financial values untouched.
- [ ] **OQ-07** — [ASSUMED] Issuer identity is legal name, postal address, tax identifiers, contact and payment details, and optional logo; issue requires name, address and document language.
- [ ] **OQ-08** — [ASSUMED] Managed files stay user-visible under the Business root with readable names; issued originals are also held in a protected application store, so issue does not require a Business root. The assessment proposes content-addressed `files/<aa>/<sha256>`; the Architect reconciles this with the parent definition of "managed file".
- [ ] **OQ-09** — [ASSUMED] Folders are created on demand by default; default folder names follow the interface language at root setup, stay editable and are never renamed by a language switch.
- [ ] **OQ-10** — [ASSUMED] Limits and latency figures in §3 (parent and v0.18 set none) are starting values to be confirmed by measurement; memory limits need an OS mechanism on both platforms, to be verified.
- [ ] **OQ-11** — [ASSUMED] FR-34 is evidenced with synthetic RTF only; recreating real active templates (TPL-T12) is owner-gated on private data and belongs to M7.
- [ ] **OQ-12** — [ASSUMED] Independent compilation (FR-35) uses a pinned upstream Typst CLI in CI as a test tool, never shipped; if the toolchain cannot be provided without a container change, the owner decides. Windows evidence is from native CI.
- [ ] **OQ-13** — [ASSUMED] Open/print (FR-36) is verified in CI with a test platform adapter; real Flatpak portal and Windows behaviour is manual evidence, with physical Windows 11 at M7.
- [ ] **OQ-14** — [ASSUMED] M5 adds no MCP tool and only the CLI surface needed to keep issue working (confirmation and ordinary-PDF choice) and to evidence MC-01..03; CLI output of PDF/ZIP is an explicit export per v0.18 §10.10.
- [ ] **OQ-15** — [OUT-OF-SCOPE-FOR-THIS-MILESTONE] Full CLI/MCP document and file catalogue, Action Proposals, attachments UI of the knowledgebase (FR-OTHER-03), the full account-statement and export feature (FR-OTHER-04), grid completion (FR-UX-02) and legacy import engine (FR-MIG-*) belong to M6/M7. M5 still ships the statement template.
- [ ] **OQ-16** — CANON GAP: no action exports a template bundle; no shared generate action on records, including payment and refund summaries; V35 lacks client and root default subfolders; V29/V123 lack the unavailable-handler state. [ASSUMED] these are added with existing components and recorded in the canon coverage matrix; V28/V120 mockups are stale and the bible text prevails.
- [ ] **OQ-17** — [ASSUMED] Native Italian review of new strings and templates stays pending until M6; catalogues and Italian templates are provisional.
- [ ] **OQ-18** — [ASSUMED] Canon "published version" and OD-6/8/9/10 default-template behaviours in V28/V120 are followed as written.
- [ ] **OQ-19** — [ASSUMED] (Architect) Managed content is held twice: the blob in the dataset store, which backups use, and the working copy under the Business root (AD-01). A managed file edited outside the app is backed up at its last captured version until a rescan captures it; the GUI runs `files.rescan` at startup. Disk use roughly doubles for managed files.
- [ ] **OQ-20** — [ASSUMED] (Architect) The Business-root path is a profile setting and is not archived; after a restore on another machine the user selects the root again in V35 and a rescan reconciles. Linked absolute paths are business rows, travel in archives and are shown only in the GUI.
- [ ] **OQ-21** — [ASSUMED] (Architect) Folder creation "at record creation" is done by the GUI calling `folders.ensure` after a successful create when the preference is on; records created through the CLI get folders on demand.
- [ ] **OQ-22** — [ASSUMED] (Architect) Making the document part of issue (OQ-05) changes existing M4 tests: application tests use `ScriptedRenderer` and a validator double; CLI process tests set an issuer and pass `--ordinary-pdf`, because CI has no validator.
- [ ] **OQ-23** — [ASSUMED] (Architect) Typst 0.14.2 lets the worker redefine `plugin` in the global and `std` scopes (AD-09). If it does not, the fallback is a typst-syntax check refusing every `plugin` identifier and field access at import, promotion and render, plus the WebAssembly checks; FR-14 is not claimed until the hostile fixtures pass.
- [ ] **OQ-24** — [ASSUMED] (Architect) The veraPDF command line (`--flavour 2u --format json`) and report fields (AD-13) are confirmed against the version the owner installs; until a real run is recorded, MC-01's independent validation stays unevidenced (OQ-01).
- [ ] **OQ-25** — [ASSUMED] (Architect) Enabling `zbus` `blocking-api` and the `windows-sys` features adds no crate to `Cargo.lock`; if it does, the plan records the addition with licence for owner review (AD-19).
- [ ] **OQ-26** — [ASSUMED] (Architect) Memory limits are a 1 GiB counting allocator in the worker plus a 2 GiB OS backstop (Linux `RLIMIT_AS`, Windows nested Job Object, Windows 8 or later); exact behaviour on Windows is native-CI evidence.
- [ ] **OQ-27** — [ASSUMED] (Architect) "Italian and English built-in templates" are one bilingual built-in per document type (nine), with labels in `strings.json` and the language taken from the snapshot.
- [ ] **OQ-28** — CANON GAP (Architect): the PDF/A validator setting and the issuer identity have no dedicated canon view; both go in V32 Business settings as C55 groups ("Documents", "Issuer"). To be recorded in the canon coverage matrix.
- [ ] **OQ-29** — Spec-canon gap (Architect): `docs/canon/spec/` does not exist, so §6.2 Spec Impact has no slice to receive deltas and is omitted; M5's user-visible changes (issued-document archive, PDF/A-2u default, ordinary-PDF alternative, templates, managed and linked files) are not recorded in a spec canon. Bootstrapping it is an owner decision.
- [ ] **OQ-30** — [ASSUMED] (Architect) A provisional-number race re-renders at most three times before `NUMBER_RACE` (AD-12); orphan blobs from abandoned attempts are swept after 24 h.
- [x] **OQ-31** — (QA) **Testability-blocking for FR-32**: `doc_issue_journal.idempotency_key` is UNIQUE and stages only move forward, yet EC-13/EC-14 require a fresh attempt under the same key after `abandoned` (and a retry after `failed`). The journal also has no request hash, so a different payload before commit cannot be detected. [ASSUMED] tests require the same-key retry to succeed; the Architect states whether step 1 replaces the terminal row and where the payload hash lives. **[RESOLVED]** (Architect): one live journal row per key (partial UNIQUE index); after `failed`/`abandoned` a new row with `attempt` + 1; `request_sha256` on the row, mismatch is `IDEMPOTENCY_MISMATCH` (AD-12, §5.2, EC-14).
- [x] **OQ-32** — (QA) FR-11 acceptance row 2 says the anomaly is reported as an incident and does not fail every later backup; EC-26/AD-03 ignore orphan and partial files silently, and an altered referenced blob fails every backup until repaired, with no port that repairs a blob. [ASSUMED] tests follow §4/§6.1: orphans and partials give no incident; the recovery route for a damaged blob is restore from an earlier archive. **[RESOLVED]** (Architect): orphan and temp files are never incidents and never fail a backup; an altered or missing referenced blob fails every backup fail-closed, recovery is staged restore of the latest verified archive holding it (AD-03, EC-26; FR-11 row 2 corrected).
- [x] **OQ-33** — (QA) FR-04: nothing states when a linked file with `include_content` is re-captured after it changes (AD-07 captures managed files only), and no backup response can report a selected linked file that is missing. The second FR-04 acceptance row on omission cannot be implemented as written; Architect to add the capture point and report field. **[RESOLVED]** (Architect): `files.rescan` re-captures modified linked files with `include_content`, setting it captures at once; `BackupRunReport.linked_content_missing` reports missing selected sources (AD-03, AD-07; FR-04 row 2 corrected).
- [x] **OQ-34** — (QA) Contract gaps: no error code for preview/regenerate of an M4 record without facts (EC-22); no operation deletes a template version, so `TEMPLATE_IN_USE` is only reachable by trigger (EC-37); PDF/A-2u generate/regenerate with no passing validator is undefined ([ASSUMED] refused with `VALIDATION_*`, as issue); the skipped working copy that EC-01 reports in V105 has no response field (`IssuedDocument` is undefined); EC-41 `complete = false` exists only inside the bundle, not in `ExportedFile`, so V123 cannot disclose it without a field. **[RESOLVED]** (Architect): `FACTS_MISSING` added; `TEMPLATE_IN_USE` removed (no delete operation); PDF/A generate/regenerate without passed validation is `VALIDATION_*` and enforced by CHECK; `IssuedDocument.working_copy` defined; `ExportedFile.complete`/`omitted` added (§5.1, §5.2, EC-01/22/37/41).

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
