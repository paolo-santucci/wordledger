# Item (2): document and template previews fail

Date: 2026-12-20. Code: main @ 97633ff. Static analysis only: nothing was built or run here, and no source file was changed. Runtime evidence quoted below comes from audit-egui.md (same folder). Paths are relative to /home/wordlegger-dev/wordlegger/.

## Executive summary
Needs attention, do not treat a page+1 patch as the fix. There are two independent root causes: the GUI counts pages from 0 while the contract counts from 1, and a sample preview of a not-yet-stored built-in template returns TemplateInvalid. Fixing the first exposes the second, plus latent preview bugs, one of which can crash the app (BUG-001). Findings below: 0 critical, 2 high, 3 medium, 1 low. No security scanners were run (not relevant to page indexing; secret/SAST/SCA scans are outside this focus).

## Root cause A (confirmed): GUI page index is 0-based, contract is 1-based
Contract, 1-based everywhere below the GUI:
- crates/application/src/documents/preview.rs:40 refuses `first_page == 0` with BackendError::InvalidValue ("Invalid value").
- crates/application/src/documents/ports.rs:40 ("numbered from 1; at most 8 per job"); crates/documents/src/protocol.rs PageHeader.index "from 1", and Raster validation `first_page >= 1`.
- apps/render-worker/src/operation.rs rasterise numbers pages `(1..)`; crates/documents/src/client.rs check_answers requires returned indexes inside first..=last.
- apps/cli/src/commands/documents.rs is already correct (`--page` range 1.., loop starts at 1).
- Weak spot that let this happen: crates/backend-api/src/documents.rs PreviewRequest.first_page and RasterPage.index do not say "from 1".

Every GUI page-index use that must change:
| Path:line (approx.) | Current | Needed |
|---|---|---|
| features/documents/preview.rs new(), set_language, set_template | page = 0 | 1 |
| features/documents/preview.rs request() | first/last = page | unchanged once page is 1-based |
| features/documents/preview.rs go_to | clamp 0..count-1 | clamp 1..count.max(1) |
| features/documents/preview.rs fit_page; view_preview.rs page() | `index == page` | correct once 1-based |
| features/documents/view_preview.rs toolbar | label page+1; prev page>0; next page+1<count | label page; prev >1; next page<count |
| features/documents/view_preview.rs page() alt text | raster.index+1 | raster.index |
| features/documents/mod.rs:153 | page.saturating_sub(1) | fine with go_to clamp |
| features/templates/preview.rs Preview (derive Default) | page = 0, first = 0 | explicit Default with 1 |
| templates/preview.rs show_pages | clamp(0, count-1) | clamp(1, count.max(1)) |
| templates/preview.rs navigation | page>0; label page+1; page+1<count; window page/WINDOW*WINDOW | page>1; label page; page<count; (page-1)/WINDOW*WINDOW+1 |
| templates/preview.rs draw_page | slot = page-first; label and alt page+1 | checked_sub; label page |
| templates/customize.rs:172, editor.rs:544 | preview_request(0) | window that holds the current page (BUG-003) |
(customize.rs:193 and editor.rs:296 use `last = first + WINDOW - 1`, which is correct.) All paths under apps/gui/src/.

## Root cause B (confirmed by code, not run): second failure on a fresh store (TemplateInvalid)
- crates/application/src/documents/preview.rs sample_source (about lines 243-266) calls `ports.templates.resolve`, which succeeds for an unstored built-in: templates/defaults.rs issue_version handles it and catalogue.rs load() serves the bundled files.
- It then reads the sample with `tx.version_files(template.version)`, which reads only database rows (crates/persistence/src/repo/templates/mod.rs:70). An unstored built-in has none, so `.find(Sample)` fails with TemplateInvalid. resolve() cannot supply it, because it strips sample.json from ResolvedTemplate.files (defaults.rs:149).
- Reach: template customization preview (customize.rs, `source: Sample`, `template: Some(base.version)`) of any built-in never issued, chosen as default, or cloned. Issuing an invoice stores only the invoice built-in; the other document types keep failing.
- Project's own evidence: crates/backend-local/tests/support/samples/documents.rs:56-59 calls `world.rendition()` first as a workaround ("a preview of a sample needs it"); .agents-experiences/test-writer-fixer/consolidated.md:70 records the same TemplateInvalid.
- Today the GUI request is refused by root cause A first, so B is masked until A is fixed.
- `template.check` itself is not affected: templates/versions.rs:185 check() goes through load().
- Fix direction: get the sample bytes through the template library (load(), which covers stored and bundled), for example a `sample(tx, version)` method on IssueTemplates. Stay a read; do not register the built-in during a preview (preview.rs promises it writes nothing). Two test doubles implement IssueTemplates (crates/application/tests/documents_reads.rs:93, documents_issuance.rs:143).

## Related latent bugs (all masked today by root cause A)

[HIGH] BUG-001: template preview can underflow and abort while changing page window
File: apps/gui/src/features/templates/preview.rs request() (sets self.first), draw_page (`self.page - self.first`)
Category: integer-overflow. CWE-191.
Analysis: request() sets `first` to the new window before the reply, while `shown` still holds the old window (also after a failed reply). A page from the old window is then found, and `page - first` is negative.
Trigger: template with more than 8 pages; on page 8 press Next (window 9 requested), then press Previous while it renders or after it failed.
Impact: debug build panics. Release has no overflow-checks (Cargo.toml), so slot wraps to about 4 billion and `textures.resize_with` aborts for lack of memory; unsaved editor text is lost.
Fix direction: update `first` only together with `shown`; index with checked_sub.

[HIGH] BUG-002: editor Preview after saving a file shows the old render as current
File: apps/gui/src/features/templates/preview.rs request() cache hit; editor.rs:288-300, 543-544
Category: logic-error (stale cache).Analysis: the cache key is PreviewRequest. Saving a draft file keeps the same version id, so the next request is identical and the cached pages are shown, with stale=false. preview.clear() runs only on screen changes (mod.rs:175, 394, 403).
Trigger: open editor, Preview, edit a file, Save, Preview: the output does not change. Same after reload from a checkout.
Impact: the user validates and promotes a template from a preview that is not what was saved.
Fix direction: clear the cache on any successful write to the draft, or include the draft revision in the key.

[MEDIUM] BUG-003: parameter change or Preview button on a later window leaves the pane blank
File: templates/customize.rs:172, editor.rs:544, preview.rs draw_page
Analysis/trigger: on page 10, change a parameter; window 1-8 is requested, page stays 10, draw_page finds nothing, and no re-request happens because navigation asks only when the page changes. Only Previous eventually recovers.

[MEDIUM] BUG-004: draft preview blanks when the document gets shorter
File: documents/preview.rs apply()
Analysis/trigger: viewing page 2, the dataset or template changes so there is 1 page. invalidate() re-asks page 2; the worker returns Ok with no pages; page is not clamped; the view shows "2 / 1" and nothing. Clamp in apply() and ask again. Zero-page or out-of-range answers must not be shown as success.

[MEDIUM] BUG-005: "the last valid page stays" is not true across page changes
File: documents/view_preview.rs page(); templates/preview.rs draw_page
Analysis/trigger: press Next and the render fails (or is still running): `shown` holds only the previous index, the lookup by the new page finds nothing, so the pane is blank under a "stale" warning. Bind the displayed page number to what is shown, or revert it on failure. The existing test covers zoom only.

[LOW] BUG-006: "Fit the page" measures the whole window
File: documents/view_preview.rs toolbar (`ui.ctx().content_rect().width()`)
Analysis/trigger: includes sidebar and margins, so the chosen zoom is too wide and the page is clipped. Use ui.available_width() minus the canvas margin. Belongs to the layout plan if preferred.

## Tests that pin 0 and coverage gaps
Must change:
- apps/gui/src/features/documents/documents_tests.rs:400 asserts `(first_page, last_page) == (0, 0)`. Make it (1, 1).
- documents_tests.rs:96 fixture `RasterPage { index: 0 }`: make it 1 (and let it take the index, so page 2 can be tested).
- apps/gui/src/features/templates/templates_tests.rs:1300 fixture `index: 0`: make it 1.
- Cosmetic only, never reaches a backend: apps/gui/src/app.rs:968-969 (`first_page: 0`). apps/gui/src/preview_thread.rs tests use the number as a label.
- `frame.shows("1 / 2")` assertions stay valid.
- crates/backend-local/tests/support/samples/documents.rs:56-59: removing the `world.rendition()` workaround is a ready regression test for B.

Gaps:
- The mock (crates/backend-api/src/mock/documents.rs) accepts any page range, so GUI tests cannot see A. Make the GUI test double (or the mock) refuse 0 and more than 8 pages.
- No test joins the GUI request to the real application validation.
- No application or backend test previews a Sample on a fresh profile; add one per built-in document type.
- No GUI test draws page 2, changes window (9+ pages), shrinks page count, fails a page change, or previews twice around a save.
- Template preview is only tested on model state; nothing asserts that the image is actually drawn.

## Constraints
- AGENTS.md: GUI adapter has no SQL or financial formulas; typed backend requests; fail-closed; IT and EN strings equivalent; record real commands and results; synthetic fixtures only.
- tests/check_architecture.py: GUI must not link the Typst compiler; application crate is float-free (pixels_per_pt stays text); no system clock outside crates/platform; wl-application stays free of UI and persistence crates.
- Preview writes nothing and allocates no number (preview.rs header); built-in registration belongs to writes.
- Canon C36: last valid page stays, marked stale; raster light on neutral canvas; text alternative names page and count.
- Keep the backend contract 1-based; fix the GUI, not the protocol (CLI and MC-02 tests already rely on it).

## Verification
1. `cargo test -p wordledger -p wl-application -p wordledger-cli --locked` and `cargo test -p wl-backend-local --locked` (mode_matrix is slow, about 11 minutes); `python3 tests/check_architecture.py`.
2. On a fresh store: draft invoice preview, then customization preview of each built-in type, then a 9+ page custom template paging across the window both ways.
Defense in depth: validate the page range in one shared function used by application and mock; document "from 1" on PreviewRequest and RasterPage.

## Spec Inputs
Root cause:
- A (confirmed; draft path also proven at runtime by audit-egui.md): GUI 0-based pages against a 1-based contract.
- B (confirmed by code and the project's test workaround, not run here): sample_source reads sample.json from database rows only, so unstored built-ins give TemplateInvalid.
Affected files:
- apps/gui/src/features/documents/{preview.rs, view_preview.rs, documents_tests.rs}
- apps/gui/src/features/templates/{preview.rs, customize.rs, editor.rs, mod.rs, templates_tests.rs}
- crates/application/src/documents/{preview.rs, issuance.rs}, crates/application/src/templates/defaults.rs, two test doubles in crates/application/tests/
- crates/backend-local/tests/support/samples/documents.rs; optionally crates/backend-api/src/{documents.rs, mock/documents.rs}
Related latent bugs: BUG-001 window underflow/abort; BUG-002 stale cache after save; BUG-003 blank pane on later window; BUG-004 page count shrink; BUG-005 last valid page lost; BUG-006 fit width. BUG-001 to BUG-005 should ship with the fix for A, since A's fix makes them reachable.
Constraints: keep protocol 1-based; preview stays read-only; small backend change limited to sample retrieval; architecture check; canon C36; IT/EN parity.
