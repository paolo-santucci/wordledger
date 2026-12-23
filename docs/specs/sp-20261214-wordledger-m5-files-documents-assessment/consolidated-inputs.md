# M5 assessment — consolidated inputs (2026-12-14)

Four read-only code-reviewer passes (documents/worker, persistence/backup, finance/application, GUI/CLI/i18n). Paths are repo-relative. No builds were run.

## Blocking / Critical
- B1 Render worker is a smoke stub: `crates/documents/src/lib.rs` (16 KiB label-only request), `apps/render-worker/src/main.rs`; no PDF/A, preview, cancellation, memory limit; no app calls it. Needs a versioned, bounded v2 protocol with injectable deadline and OS memory limits.
- B2 Typst `Library::default()` exposes `plugin(bytes)` / `std.plugin` with no wasmi fuel or memory limit — virtual-file denial does not cover it. Remove/override the binding in the Library scope; reject `.wasm` and package imports.
- B3 No issuer (seller) identity is stored anywhere (`business_setting` has none) and `fin_invoice` (`crates/persistence/migrations/0005_finance.sql`) freezes only client identity and payment terms: no issuer, no document language. Every printed field must be stored and frozen at issue.
- B4 The plan token hashes consequences and financial preview, not the provisional number. If a document is rendered before the number is committed, the allocated number must be asserted equal to the rendered one inside the write transaction (or re-render).
- B5 Long work (render, validate) must stay outside `UseCase::admitted` (holds dataset lock + authorization SHARED guard; would delay policy revocation).
- B6 Blob consistency: `persistence/src/records.rs:444-467` digests one line per `file` row but `backend-local/src/artifacts.rs:41-56` one per blob (two identical rows back up but fail restore); `application/src/backup_run.rs` + `backend-local/src/backups.rs:77-95` copy the whole `files/` tree after the DB snapshot (orphan/concurrent blob passes backup, fails restore); `artifacts.rs:27-38,76-87` writes blobs in place (a truncated/stray file fails every backup). Fix before real managed files exist: digest distinct blobs, stage only referenced blobs, temp-outside-files + sync + no-overwrite publish, mismatches reported as integrity incidents.

## Important
- Store managed bytes content-addressed `files/<aa>/<sha256>` with a `file` table row (archive names are ASCII only, `crates/backup/src/layout.rs:16-20`; Unicode names live in the DB). Backup requires the documents, templates, assets and legacy archive sections to be empty today.
- Issuance journal belongs in `business.sqlite` (`profile.sqlite` is not backed up, no upgrade runner). `ProfileArtifacts::clear` deletes all of `files/`: keep it out of the production blob store. New tables go into `bulk_load.rs`.
- Schema 6 touches: `persistence/src/migrations.rs` pins, `dictionary/`, `tests/export.rs`, `domain/src/summary.rs` (`#[serde(default)]`), `records.rs`, `application/src/reconcile.rs`, `backend-local/src/diagnostics.rs`, fixtures manifest. Upgrade constraint: older archives must match their summary except `audit_event` +1, so the migration seeds no counted rows.
- `file` table (`0003_core_audit.sql`) has no linked / missing / folder state.
- No managed-path safety layer (traversal, Windows reserved names, reparse points, collisions, no-overwrite).
- No file chooser, OS open, print or trash facility; Flatpak manifest grants no filesystem access (portals needed).
- One GUI worker thread (`apps/gui/src/worker.rs`): render on a separate thread with cancellation and tagged replies.
- `tests/check_architecture.py` allowlists reject new crate edges (`wl-backend-local` has no `wl-documents` edge), `typst-render`, GUI file/highlight crates: change allowlists and tests together.
- `tests/traceability_contract.py:113-117`: closing M5 forbids PLANNED rows; make `NAMED_REF_MILESTONE` a set.
- GUI i18n parity test reads lower-case dotted literals ("template.json", "main.typ") as message keys: keep file names out of `apps/gui/src`.
- CLI output is a String; external adapters may not call `save_export`; define PDF/ZIP output explicitly with exposure per product spec §10.10. MCP cannot issue.
- veraPDF is not packaged, not in CI, and no Java/veraPDF exists in the dev container. Packaging a validator needs owner approval (LP plan §4).
- UI canon gaps: `docs/traceability/canon-coverage-matrix.md:71,78,80,93`; V28/V120 mockups stale.

## Spec Inputs
- Components: `crates/{documents,persistence,domain,application,backend-api,backend-local,backup,platform,fixtures,authorization,design-system}`, `apps/{render-worker,gui,cli,mcp,diagnostics}`, `templates/`, `scripts/package.sh`, `packaging/`, `.github/workflows/ci.yml`, `tests/`.
- Patterns: typed requests with tagged replies; DryRun then Confirm with plan token; capability registry row per operation + backend trait + mock; new GUI view = feature folder implementing `Feature`, route, Command/Event arms, three catalogue files, acceptance entries; content addressing with `create_new` + sync; immutability triggers as in `0005_finance.sql`; fail closed; money display strings supplied by the Rust snapshot builder.
- Anti-patterns: in-place writes, tree copies, absolute paths in business rows, following links, SQL/formulas in adapters, Typst inside the GUI process.
- Constraints: preview never allocates a number; regeneration never replaces the original.
- Test baseline: GUI 383, CLI 87, diagnostics 16, MCP 14, render worker 12, documents 5. Untested: PDF/A, bundle reproduction, preview==export, most sandbox denials, folder escapes, issuance recovery, v5 upgrade compatibility, duplicate/orphan/missing blobs, crash during blob write.

## Owner-gated items (no operator answer available; assume conservatively)
- PDF/A validator: external veraPDF invoked when configured; otherwise "validation unavailable" blocks verified PDF/A-2u issuance (FR-TPL-11), explicit ordinary-PDF choice allowed. Do not download or bundle a validator, do not add Java to the image.
- Native Italian review is pending (M6).
