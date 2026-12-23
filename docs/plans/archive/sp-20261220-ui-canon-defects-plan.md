> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-PLAN] Plan A: UI canon defect fixes

```yaml
# metadata
project: wordledger
version: 1.0.0
context-priority: high
parent_plan: null
parent_milestone: null
```

**Date**: 2026-12-20
**Author**: sp-planner
**Status**: archived
**Archived-date**: 2026-12-21
**Spec ref**: `docs/specs/sp-20261220-ui-canon-defects-spec.md`

---

## 1. Context

Fix the nine UI defects (and their directly related faults) found by the canon re-audit of main 97633ff, on branch `fix/ui-canon-defects`: search index never built, preview page base and built-in samples, CJK glyphs, fixed commit bar, blocking records, stale settings/files views, duplicate "Overview", radio names, destructive styling, and Ctrl+S behind dialogs (FR-30). Contracts C-1 to C-12 (spec section 5) are the source of truth and are defined before their consumers. Plan B (layout and compliance, the full "Incarico" rename, CJK in PDFs/previews) is out of scope; new strings that mention a job use "incarico". Spec section 6.3 is absent, so there is no help-update wave.

> Spec gaps (non-blocking, assumed as follows): OQ-21, a settlement blocker without a `SettlementView` gets a generic "settlement" label (TASK-18). OQ-22, a non-rebuilding search error during a build is shown with Retry and the build stays in flight (TASK-04). OQ-02 to OQ-07, OQ-09 to OQ-14, OQ-19 stand as written in the spec.

---

## 2. Dependency Graph

```mermaid
graph TD
    T01["TASK-01"]
    T02["TASK-02"]
    T03["TASK-03"]
    T04["TASK-04"]
    T05["TASK-05"]
    T06["TASK-06"]
    T07["TASK-07"]
    T08["TASK-08"]
    T09["TASK-09"]
    T10["TASK-10"]
    T11["TASK-11"]
    T12["TASK-12"]
    T13["TASK-13"]
    T14["TASK-14"]
    T15["TASK-15"]
    T16["TASK-16"]
    T17["TASK-17"]
    T18["TASK-18"]
    T19["TASK-19"]
    T20["TASK-20"]
    T21["TASK-21"]
    T22["TASK-22"]
    T01 --> T06
    T01 --> T07
    T03 --> T08
    T11 --> T12
    T11 --> T13
    T11 --> T14
    T11 --> T15
    T10 --> T16
    T11 --> T16
    T10 --> T17
    T11 --> T17
    T09 --> T19
    T14 --> T19
    T15 --> T19
    T18 --> T19
    T09 --> T20
    T12 --> T20
    T13 --> T20
    T16 --> T20
    T09 --> T21
    T16 --> T21
    T17 --> T21
    T19 --> T22
    T20 --> T22
    T21 --> T22
```

The wave gate (conformance rule 1) also orders tasks that have no data edge; waves separate tasks that would otherwise share files.

---

## 3. Execution Waves

### Wave 1 — Backend contracts and font asset

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-01 | Preview page range and sample retrieval (C-1, C-2) | ✓ | — |
| TASK-02 | Article body indexing and index format 2 (C-3) | ✓ | — |
| TASK-03 | CJK font download, licence inventory, packaging and known issue | ✓ | — |

### Wave 2 — Independent GUI defects

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-04 | Search index build state machine (C-4, C-5) | ✓ | — |
| TASK-05 | Search hit opens the record or article (C-6) | ✓ | — |
| TASK-06 | Document preview 1-based pages, shrink and last valid page | ✓ | TASK-01 |
| TASK-07 | Template preview window, cache and paging | ✓ | TASK-01 |
| TASK-08 | CJK fallback face in the GUI font families | ✓ | TASK-03 |
| TASK-09 | Button role stability and unsaved-changes dialog (V43) | ✓ | — |

### Wave 3 — Refresh and editor frame

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-10 | Narrow refresh after issue and business folder changes (C-10) | ✓ | — |
| TASK-11 | Fixed commit bar frame, Ctrl+S modal guard, radio helper, page names | ✓ | — |

### Wave 4 — Editor migration and blocking records

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-12 | Fixed bar: job, project and quote editors | ✓ | TASK-11 |
| TASK-13 | Fixed bar and radio names: client, contact, history, catalog, price, rate | ✓ | TASK-11 |
| TASK-14 | Fixed bar: invoice and credit note draft and issue review | ✓ | TASK-11 |
| TASK-15 | Fixed bar: payment, refund and reversal forms | ✓ | TASK-11 |
| TASK-16 | Fixed bar: settings editors | ✓ | TASK-10, TASK-11 |
| TASK-17 | Fixed bar: template defaults and file association | ✓ | TASK-10, TASK-11 |
| TASK-18 | Label every record that blocks voiding | ✓ | — |

### Wave 5 — Destructive action styling

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-19 | Destructive roles: invoices, credit notes, payments, refunds | ✓ | TASK-09, TASK-14, TASK-15, TASK-18 |
| TASK-20 | Destructive roles: jobs, projects, clients, catalog, prices, status | ✓ | TASK-09, TASK-12, TASK-13, TASK-16 |
| TASK-21 | Destructive roles: numbering, documents, files, knowledge, templates, backup | ✓ | TASK-09, TASK-16, TASK-17 |

### Wave 6 — Verification

| Task | Description | Parallel | Depends on |
|------|-------------|----------|------------|
| TASK-22 | Cross-module acceptance, gates and NFR measurements | — | TASK-19, TASK-20, TASK-21 |

---

## 4. Tasks

### TASK-01 — Preview page range and sample retrieval (C-1, C-2)

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-07, FR-08, NFR-11
**Files in scope**: `crates/backend-api/src/documents.rs`, `crates/backend-api/src/mock/documents.rs`, `crates/application/src/documents/preview.rs`, `crates/application/src/documents/issuance.rs`, `crates/application/src/templates/defaults.rs`, `crates/application/tests/documents_reads.rs`, `crates/application/tests/documents_issuance.rs`, `crates/backend-local/tests/support/samples/documents.rs`, `crates/backend-local/tests/m5_templates.rs`
**Agent**: rust-engineer
**Tech context**: Rust trait and contract change in wl-backend-api and wl-application

**Description**:
Add `MAX_PREVIEW_PAGES` and `check_page_range`; document pages as numbered from 1; application and mock use the shared check. Add required method `IssueTemplates::sample` (no default body), implement it through `TemplateLibrary::load`, and make `sample_source` use it. Contract first (spec 5.1 C-1, C-2). Preview writes nothing. Remove the `world.rendition()` workaround.

**Test to write first** (TDD):
```
1. `check_page_range`: (1,1), (1,8), (9,16), (u32::MAX-7, u32::MAX) are Ok; (0,0), (0,1), (2,1), (1,9) return InvalidValue without overflow; the mock refuses the same ranges before any scripted answer.
2. Fresh store, sample preview of every built-in document type renders and record, template, version and numbering counts are unchanged; unknown version gives NotFound; stored version without sample.json gives TemplateInvalid.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wl-backend-api --features mock -p wl-application --locked` and `cargo test -p wl-backend-local --test m5_templates --locked` pass

---

### TASK-02 — Article body indexing and index format 2 (C-3)

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-04, NFR-02, NFR-11
**Files in scope**: `crates/application/src/knowledge/markdown.rs`, `crates/application/src/search/service.rs`, `crates/backend-local/src/search_index.rs`, `crates/backend-local/tests/m6_search.rs`, `crates/backend-api/src/error.rs` (doc comment of SearchIndexRebuilding only)
**Agent**: rust-engineer
**Tech context**: search index source, content store blobs, Markdown flattening

**Description**:
Add `plain_text(&[ArticleBlock])`, `DatasetArticleText` (blob by content_sha256, no filesystem path from the index), pass it to `SqliteSearchSource::new`, bump `INDEX_FORMAT_VERSION` to 2, correct the error doc. Add an `#[ignore]` timing test (reason: dataset size) for 1,000 jobs, 1,000 invoices, 500 articles.

**Test to write first** (TDD):
```
1. An article whose body alone holds `zephyrquill` is a hit after rebuild; an article with a missing or non-UTF-8 blob is found by title and the build succeeds; a corrupted blob gives BlobIntegrity; `content_sha256 = "../../x"` reads nothing outside the content store.
2. An index with format_version 1 answers SEARCH_INDEX_REBUILDING, and after one rebuild has version 2 and answers; a word only in a non-knowledge file is not a hit.
3. `plain_text` keeps words of headings, lists, tables, code and links in order joined by newlines, without link targets or markup; empty input gives "".
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wl-application --locked` and `cargo test -p wl-backend-local --test m6_search --locked` pass
- [ ] Timing result recorded with command and figure (limit 30 s)

---

### TASK-03 — CJK font download, licence inventory, packaging and known issue

**Wave**: 1
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-15, FR-16, NFR-07
**Files in scope**: `apps/gui/assets/fonts/NotoSansCJKsc-Regular.otf`, `apps/gui/assets/fonts/NotoSansCJK-OFL.txt`, `docs/traceability/licence-inventory.md`, `packaging/flatpak/io.github.paolosantucci.WordLedger.json`, `packaging/windows/wordledger.iss`, `README.md`, `tests/check_architecture.py`, `tests/test_check_architecture.py`, `tests/test_packaging_flatpak.py`, `tests/test_packaging_windows.py`, `tests/test_package_sources.py`
**Agent**: infra-ops
**Tech context**: OFL asset intake, Flatpak manifest, Inno Setup, Python repository tests

**Description**:
Download ONLY from a release of the official repository https://github.com/notofonts/noto-cjk (GitHub release assets; expected release Sans2.004, Sans SC package: verify on the release page, do not guess a URL). Download and extract into a new empty directory in the scratchpad, never into the checkout; copy only the static `NotoSansCJKsc-Regular.otf` and the licence file of the same release. Record in the inventory desktop-app section: release tag, asset URL, SHA-256 of the archive and of the font file, OFL-1.1. No Git LFS, no subsetting, no edit of the render-worker "Fonts" section. `git add` the two new asset files (no commit) so packaging tests see them. Install the licence at the C-12 destinations; state in README that CJK text is missing from PDFs and document previews. If the release cannot be reached or does not contain these files, stop and report: no mirror or other source.

**Test to write first** (TDD):
```
1. A fixture inventory without the font row, or without the licence file, makes the architecture test fail; a Flatpak or Windows manifest without the licence destination fails its packaging test.
2. The README documentation test finds a known-issue statement naming CJK, PDF and preview; `sha256sum` of the committed font equals the inventory value.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `python3 tests/check_architecture.py` and `python3 -m unittest tests/test_check_architecture.py tests/test_packaging_flatpak.py tests/test_packaging_windows.py tests/test_package_sources.py` pass
- [ ] Release tag, URL and both SHA-256 values are reported

---

### TASK-04 — Search index build state machine (C-4, C-5)

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-01, FR-02, FR-03, NFR-01, NFR-03, NFR-04
**Files in scope**: `apps/gui/src/features/search/worker.rs`, `apps/gui/src/features/search/mod.rs`, `apps/gui/src/features/search/view.rs`, `apps/gui/src/features/search/search_tests.rs`, `apps/gui/src/executor/business.rs`, `apps/gui/src/executor/business_tests.rs`, `locales/fragments/search.pot`, `locales/en/LC_MESSAGES/fragments/search.po`, `locales/it/LC_MESSAGES/fragments/search.po`
**Agent**: egui-engineer
**Tech context**: executor lanes, cancel token, immediate-mode state, C48

**Description**:
`Request::Rebuild` on the write lane with the job cancel token, `Reply::Rebuilt`, single-flight model with loop guard per the C-5 table, `State::Building`, Retry, IT/EN strings `search.building` and `search.build_failed`. OQ-22: another error during a build is shown with Retry and the build stays in flight.

**Test to write first** (TDD):
```
1. A SEARCH_INDEX_REBUILDING answer sends exactly one Rebuild and enters Building; three edits during the build send no second one; `Rebuilt` Ok re-sends only the latest text under a new tag; blank text sends nothing.
2. Second Rebuilding answer, or Rebuilt Err (STORAGE, DISK_FULL, PERMISSION_DENIED, BUSY), gives Failed with Retry and no further command; one Retry allows exactly one build; invalidate() drops the late reply; the message holds no path or SQLite text.
3. Real GuiBackend on a fresh dataset: create a client, search its name, the hit arrives with no further input; a save issued during a held build completes afterwards; drop during a build exits within 2 s and the next launch builds; with `derived/search.sqlite` replaced by a directory one build fails with Retry, and Retry succeeds after removal; with the index held open by another connection the result is success or STORAGE, never a loop.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the search and executor tests
- [ ] `search.rebuild` stays Hidden; no new GUI dependency
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-05 — Search hit opens the record or article (C-6)

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-05, FR-06
**Files in scope**: `apps/gui/src/features/search/open.rs`, `apps/gui/src/features/invoices/model.rs`, `apps/gui/src/features/invoices/invoices_tests.rs`
**Agent**: egui-engineer
**Tech context**: navigation intents, V43 guard flow

**Description**:
Add `invoices::Intent::OpenRecord(Target)`; invoice and legacy hits open by id, article hits send `knowledge::Intent::Open`. `Ask::Grid` unchanged. Keep tests in invoices_tests.rs or inline in open.rs (search_tests.rs belongs to TASK-04).

**Test to write first** (TDD):
```
1. An invoice hit sends `Request::Record(Target::Invoice(id))` and no grid search; a legacy hit uses Target::Legacy; an article hit sends Intent::Open(ArticleId(id)).
2. NOT_FOUND shows the module not-found state, never an empty grid; with a dirty article draft V43 asks first and Keep editing leaves draft and hit unopened.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for invoices and search-open tests
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-06 — Document preview 1-based pages, shrink and last valid page

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-07, FR-12, FR-13, NFR-05
**Files in scope**: `apps/gui/src/features/documents/preview.rs`, `apps/gui/src/features/documents/view_preview.rs`, `apps/gui/src/features/documents/mod.rs`, `apps/gui/src/features/documents/documents_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui preview model and view, C36

**Description**:
1-based page model, clamp on shrink with re-request, reject zero-page or out-of-range replies, keep the last valid raster with its own label while pending or failed (preview BUG-004, BUG-005). Fit-the-page (BUG-006) is Plan B.

**Test to write first** (TDD):
```
1. First request is (1,1); Next on a 2-page reply requests (2,2) and labels "2 / 2"; Previous disabled on page 1.
2. On page 2 a 1-page answer clamps to 1, requests page 1, never labels "2 / 1"; page_count 0 is a failure; with page 2 pending or failed page 1 stays labelled 1, stale with error on failure.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes; same preview tests pass with `cargo test -p wordledger --release --locked documents`
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-07 — Template preview window, cache and paging

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-01
**Spec refs**: FR-09, FR-10, FR-11, FR-12, FR-13, NFR-05
**Files in scope**: `apps/gui/src/features/templates/preview.rs`, `apps/gui/src/features/templates/customize.rs`, `apps/gui/src/features/templates/editor.rs`, `apps/gui/src/features/templates/mod.rs`, `apps/gui/src/features/templates/templates_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui preview window state, draft cache, C36

**Description**:
Replace `first` by `Window { first, pages }` assigned with `shown` only on a latest-tag reply, `checked_sub` everywhere, clear cache after a successful draft write or checkout reload, request the window holding the current page, clamp on shrink (preview BUG-001, 002, 003, 005).

**Test to write first** (TDD):
```
1. 10-page template pages 1 to 10 and back; pages 1, 8, 9, 16, 17 map to windows 1, 1, 9, 9, 17; Previous while 9..16 is pending or failed does not panic in debug or release.
2. Save then identical Preview sends a new request (failed write does not); on page 10 a parameter change requests 9..16; a 3-page answer clamps to 3 and requests 1..8 once; failed render keeps the earlier page under its number, stale.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` and `cargo test -p wordledger --release --locked templates` pass
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-08 — CJK fallback face in the GUI font families

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-03
**Spec refs**: FR-14, NFR-06
**Files in scope**: `apps/gui/src/widgets/palette.rs`
**Agent**: egui-engineer
**Tech context**: egui FontDefinitions, glyph coverage test

**Description**:
`include_bytes!` the font of TASK-03, insert with `FontData::from_static`, push last in Proportional, medium, semibold and Monospace; fix the stale fallback comment. Render worker untouched.

**Test to write first** (TDD):
```
1. Inter is first and NotoSansCJKsc-Regular last in the four families; after one frame `has_glyph` is true in all four for synthetic Han, Hiragana, Katakana, Hangul and full-width punctuation; icon family unchanged.
2. Drawing Arabic, Hebrew, Thai, Devanagari and an unassigned code point does not panic (no glyph assertion).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked palette` passes
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-09 — Button role stability and unsaved-changes dialog (V43)

**Wave**: 2
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-27, FR-29
**Files in scope**: `apps/gui/src/widgets/button.rs`, `apps/gui/src/widgets/dialog.rs`, `apps/gui/src/shell/guard.rs`, `apps/gui/src/shell/shell_tests.rs`, `apps/gui/src/widgets/widgets_tests.rs`
**Agent**: egui-engineer
**Tech context**: egui widget Id, right-to-left dialog layout, C12/C51

**Description**:
Make `button::add` keep the widget Id independent of role and let wrapped rows wrap. Rebuild V43 on the C51 pattern: Save primary, Discard destructive, Keep editing rightmost, added first and focused. Fix the existing Keep focus tests only if they live in these files; report any needed change elsewhere.

**Test to write first** (TDD):
```
1. Destructive and neutral give the same Id, focus survives frames, a horizontal_wrapped row still wraps at 900x640.
2. V43: left to right Save, Discard, Keep editing; Tab/AccessKit order Keep editing, Discard, Save; Enter does nothing with any button focused; Space or click activates; Escape keeps.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for shell and widgets tests; acceptance_tests.rs and acceptance_m6_tests.rs still pass
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-10 — Narrow refresh after issue and business folder changes (C-10)

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-20, FR-21, FR-22, FR-23, FR-24
**Files in scope**: `apps/gui/src/executor/stale.rs`, `apps/gui/src/executor/invalidation.rs`, `apps/gui/src/executor/invalidation_tests.rs`, `apps/gui/src/features/settings/numbering.rs`, `apps/gui/src/features/settings/folders.rs`, `apps/gui/src/features/settings/settings_tests.rs`, `apps/gui/src/features/files/mod.rs`, `apps/gui/src/features/files/files_tests.rs`, `apps/gui/src/features/knowledge/model.rs`, `apps/gui/src/features/knowledge/knowledge_tests.rs`
**Agent**: egui-engineer
**Tech context**: executor invalidation table, stale marking

**Description**:
Add the `written` arms, table entries (`BUSINESS_ROOT`, `FILES_ROOT_MOVE`, Settings in invoice and credit issue) and narrow methods `numbering.refresh`, `folders.refresh_view`, `files.refresh_root`, `knowledge.refresh_tree`. No wildcard arm, no invalidate_all, no Feature::invalidate.

**Test to write first** (TDD):
```
1. `written` maps RootSet, Relocated, Recovered, invoice Issued, credit-note Saved/Issued/Discarded to the C-10 pairs and every Err to None; the table test pins the five sets; other SETTINGS users unchanged.
2. Apply Issued with a numbering editor holding unsaved values: the list is requested again, values and selection kept. Apply RootSet with a pending Files write and an open article draft: root, browse page and tree re-read, neither is failed or lost.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-11 — Fixed commit bar frame, Ctrl+S modal guard, radio helper, page names

**Wave**: 3
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-17, FR-18, FR-25, FR-26, FR-30, NFR-08, NFR-10
**Files in scope**: `apps/gui/src/widgets/form.rs`, `apps/gui/src/widgets/scroll.rs`, `apps/gui/src/widgets/widgets_tests.rs`, `apps/gui/src/features/mod.rs`, `apps/gui/src/app.rs`, `apps/gui/src/features/catalog/editing.rs`, `apps/gui/src/shell/routes.rs`, `apps/gui/src/shell/shell_tests.rs`, `locales/fragments/shell.pot`, `locales/en/LC_MESSAGES/fragments/shell.po`, `locales/it/LC_MESSAGES/fragments/shell.po`, `locales/wordledger.pot`, `locales/en/LC_MESSAGES/wordledger.po`, `locales/it/LC_MESSAGES/wordledger.po`, `locales/fragments/dashboard.pot`, `locales/en/LC_MESSAGES/fragments/dashboard.po`, `locales/it/LC_MESSAGES/fragments/dashboard.po`
**Agent**: egui-engineer
**Tech context**: egui rect split, frame flag for modals, AccessKit names, gettext catalogs

**Description**:
Add `form::editor` (C-7), `PageLayout` with default ShellScroll, shell skips its ScrollArea for OwnScroll, `modal_open` computed before the page is drawn and honoured by `commit_bar` and exposed for group B bindings. Split `Editing::footer` into `messages` and `bar`, keeping `footer` as their composition. Add the radio helper with `shell.radio.name` = "{option}, {group}" (C-8). Rename to Home / Dashboard (EN) and Home / Cruscotto (IT) (C-11). Unused new items may carry `#[allow(dead_code)]` until wave 4 (TASK-22 removes leftovers).

**Test to write first** (TDD):
```
1. `form::editor`: 56pt bar inside the page at 900x640 and 1440x900 at any scroll; body drawn before bar; window shorter than bar plus 36pt keeps a 36pt body and the bar inside.
2. Ctrl+S with no modal saves once; with V43 or C51 open, also opened this frame, sends no write and the draft stays dirty; after close saves once; save pending sends nothing.
3. All route titles are pairwise different in en and it, also with the two Italian entries removed; the radio helper yields distinct "{option}, {group}" names.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` and `python3 tests/check_catalogs.py` pass
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-12 — Fixed bar: job, project and quote editors

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-11
**Spec refs**: FR-17, FR-18, NFR-08
**Files in scope**: `apps/gui/src/features/jobs/view_form.rs`, `apps/gui/src/features/jobs/view.rs`, `apps/gui/src/features/jobs/tests.rs`, `apps/gui/src/features/projects/view_form.rs`, `apps/gui/src/features/projects/view.rs`, `apps/gui/src/features/projects/projects_tests.rs`, `apps/gui/src/features/quotes/view_form.rs`, `apps/gui/src/features/quotes/view.rs`, `apps/gui/src/features/quotes/quotes_tests.rs`
**Agent**: egui-engineer
**Tech context**: C31 editor frame

**Description**:
Draw each editor through `widgets::form::editor` (failure text and C53 comparison in the body, commit actions in the bar), report `PageLayout::OwnScroll` from the Feature impl only while such an editor is open, order actions per AM-13 (action, then Cancel rightmost, never Cancel above the fields), remove nested scroll areas, and keep Ctrl+S bindings behind the modal check of TASK-11. Use `Editing::messages` / `Editing::bar` (not `footer`) where `catalog::editing` is used. Existing tests that press shell.commit.save/cancel keep passing. Remove the nested "job-form" area.

**Test to write first** (TDD):
```
1. Headless frames for job, project, quote header and quote item with content taller than the window at 900x640 and 1440x900: at scroll top, middle and bottom the commit actions lie inside the viewport; Tab order is fields, action, Cancel; a focused low field and its outline sit above the bar; page_layout is OwnScroll while open and ShellScroll after closing. A failed job save shows its text in the body with the bar visible.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-13 — Fixed bar and radio names: client, contact, history, catalog, price, rate

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-11
**Spec refs**: FR-17, FR-18, FR-26, NFR-08, NFR-09
**Files in scope**: `apps/gui/src/features/clients/view_form.rs`, `apps/gui/src/features/clients/view.rs`, `apps/gui/src/features/clients/tests.rs`, `apps/gui/src/features/catalog/view.rs`, `apps/gui/src/features/catalog/catalog_tests.rs`, `apps/gui/src/features/catalog/harness_tests.rs`, `apps/gui/src/features/prices/view.rs`, `apps/gui/src/features/prices/prices_tests.rs`, `apps/gui/src/features/rates/view.rs`, `apps/gui/src/features/rates/rates_tests.rs`
**Agent**: egui-engineer
**Tech context**: C31 editor frame, C16 AccessKit names

**Description**:
Draw each editor through `widgets::form::editor` (failure text and C53 comparison in the body, commit actions in the bar), report `PageLayout::OwnScroll` from the Feature impl only while such an editor is open, order actions per AM-13 (action, then Cancel rightmost, never Cancel above the fields), remove nested scroll areas, and keep Ctrl+S bindings behind the modal check of TASK-11. Use `Editing::messages` / `Editing::bar` (not `footer`) where `catalog::editing` is used. Existing tests that press shell.commit.save/cancel keep passing. Use the TASK-11 radio helper for the four client radio groups (language, kind, invoicing period, minimum-fee scope) and remove the C31 canon-gap comment.

**Test to write first** (TDD):
```
1. Headless frames for client, contact, client history, catalog entry, price and rate editors with content taller than the window at 900x640 and 1440x900: at scroll top, middle and bottom the commit actions lie inside the viewport; Tab order is fields, action, Cancel; a focused low field and its outline sit above the bar; page_layout is OwnScroll while open and ShellScroll after closing.
2. Tab through the client form in en and it: all radio names are distinct "{option}, {group}", visible text unchanged, blank or unknown stored code keeps its selection.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-14 — Fixed bar: invoice and credit note draft and issue review

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-11
**Spec refs**: FR-17, FR-18, FR-30, NFR-08
**Files in scope**: `apps/gui/src/features/invoices/view_draft.rs`, `apps/gui/src/features/invoices/view_review.rs`, `apps/gui/src/features/invoices/view.rs`, `apps/gui/src/features/invoices/invoices_tests.rs`, `apps/gui/src/features/credit_notes/view_form.rs`, `apps/gui/src/features/credit_notes/view_review.rs`, `apps/gui/src/features/credit_notes/view_record.rs`, `apps/gui/src/features/credit_notes/view.rs`, `apps/gui/src/features/credit_notes/credit_notes_tests.rs`
**Agent**: egui-engineer
**Tech context**: C31 editor frame, issue review

**Description**:
Draw each editor through `widgets::form::editor` (failure text and C53 comparison in the body, commit actions in the bar), report `PageLayout::OwnScroll` from the Feature impl only while such an editor is open, order actions per AM-13 (action, then Cancel rightmost, never Cancel above the fields), remove nested scroll areas, and keep Ctrl+S bindings behind the modal check of TASK-11. Use `Editing::messages` / `Editing::bar` (not `footer`) where `catalog::editing` is used. Existing tests that press shell.commit.save/cancel keep passing. Button roles belong to TASK-19.

**Test to write first** (TDD):
```
1. Headless frames for invoice draft, invoice issue review, credit note draft and its issue review with content taller than the window at 900x640 and 1440x900: at scroll top, middle and bottom the commit actions lie inside the viewport; Tab order is fields, action, Cancel; a focused low field and its outline sit above the bar; page_layout is OwnScroll while open and ShellScroll after closing. Enter still never accepts in a review.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-15 — Fixed bar: payment, refund and reversal forms

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-11
**Spec refs**: FR-17, FR-18, FR-30, NFR-08
**Files in scope**: `apps/gui/src/features/payments/view_form.rs`, `apps/gui/src/features/payments/view_record.rs`, `apps/gui/src/features/payments/view.rs`, `apps/gui/src/features/payments/payments_tests.rs`, `apps/gui/src/features/payments/allocation_tests.rs`, `apps/gui/src/features/refunds/view_form.rs`, `apps/gui/src/features/refunds/view_record.rs`, `apps/gui/src/features/refunds/view.rs`, `apps/gui/src/features/refunds/refunds_tests.rs`, `apps/gui/src/forms/flow.rs`
**Agent**: egui-engineer
**Tech context**: C31 editor frame, forms::flow

**Description**:
Draw each editor through `widgets::form::editor` (failure text and C53 comparison in the body, commit actions in the bar), report `PageLayout::OwnScroll` from the Feature impl only while such an editor is open, order actions per AM-13 (action, then Cancel rightmost, never Cancel above the fields), remove nested scroll areas, and keep Ctrl+S bindings behind the modal check of TASK-11. Use `Editing::messages` / `Editing::bar` (not `footer`) where `catalog::editing` is used. Existing tests that press shell.commit.save/cancel keep passing. Do not change the signature of `forms::flow::commit_buttons` (rates and batch use it); move Cancel from the top into the bar.

**Test to write first** (TDD):
```
1. Headless frames for payment record and allocate, refund record and allocate, payment, allocation and refund reversals with content taller than the window at 900x640 and 1440x900: at scroll top, middle and bottom the commit actions lie inside the viewport; Tab order is fields, action, Cancel; a focused low field and its outline sit above the bar; page_layout is OwnScroll while open and ShellScroll after closing. With a C51 confirmation open, Ctrl+S on payment record sends nothing.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-16 — Fixed bar: settings editors

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-10, TASK-11
**Spec refs**: FR-17, FR-18, FR-30, NFR-08
**Files in scope**: `apps/gui/src/features/settings/view.rs`, `apps/gui/src/features/settings/issuer.rs`, `apps/gui/src/features/settings/documents.rs`, `apps/gui/src/features/settings/numbering.rs`, `apps/gui/src/features/settings/folders.rs`, `apps/gui/src/features/settings/settings_tests.rs`, `apps/gui/src/features/settings/groups_tests.rs`
**Agent**: egui-engineer
**Tech context**: C31 editor frame inside the settings page

**Description**:
Draw each editor through `widgets::form::editor` (failure text and C53 comparison in the body, commit actions in the bar), report `PageLayout::OwnScroll` from the Feature impl only while such an editor is open, order actions per AM-13 (action, then Cancel rightmost, never Cancel above the fields), remove nested scroll areas, and keep Ctrl+S bindings behind the modal check of TASK-11. Use `Editing::messages` / `Editing::bar` (not `footer`) where `catalog::editing` is used. Existing tests that press shell.commit.save/cancel keep passing. Keep the TASK-10 refresh methods behaviour. Two bars in one frame must not both consume Ctrl+S.

**Test to write first** (TDD):
```
1. Headless frames for issuer, document settings, numbering, settings mode bar and folders with content taller than the window at 900x640 and 1440x900: at scroll top, middle and bottom the commit actions lie inside the viewport; Tab order is fields, action, Cancel; a focused low field and its outline sit above the bar; page_layout is OwnScroll while open and ShellScroll after closing. A numbering editor keeps its values after an issue event.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-17 — Fixed bar: template defaults and file association

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-10, TASK-11
**Spec refs**: FR-17, FR-18, NFR-08
**Files in scope**: `apps/gui/src/features/templates/defaults.rs`, `apps/gui/src/features/templates/mod.rs`, `apps/gui/src/features/templates/templates_tests.rs`, `apps/gui/src/features/files/associate.rs`, `apps/gui/src/features/files/mod.rs`, `apps/gui/src/features/files/files_tests.rs`
**Agent**: egui-engineer
**Tech context**: C31 editor frame

**Description**:
Draw each editor through `widgets::form::editor` (failure text and C53 comparison in the body, commit actions in the bar), report `PageLayout::OwnScroll` from the Feature impl only while such an editor is open, order actions per AM-13 (action, then Cancel rightmost, never Cancel above the fields), remove nested scroll areas, and keep Ctrl+S bindings behind the modal check of TASK-11. Use `Editing::messages` / `Editing::bar` (not `footer`) where `catalog::editing` is used. Existing tests that press shell.commit.save/cancel keep passing. The calendar reminder card is excluded (OQ-04).

**Test to write first** (TDD):
```
1. Headless frames for template defaults and file association with content taller than the window at 900x640 and 1440x900: at scroll top, middle and bottom the commit actions lie inside the viewport; Tab order is fields, action, Cancel; a focused low field and its outline sit above the bar; page_layout is OwnScroll while open and ShellScroll after closing. Pending Files writes are not failed by closing or reopening the form.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-18 — Label every record that blocks voiding

**Wave**: 4
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: —
**Spec refs**: FR-19, NFR-10
**Files in scope**: `apps/gui/src/features/invoices/view_record.rs`, `apps/gui/src/features/invoices/write_tests.rs`, `locales/fragments/invoices.pot`, `locales/en/LC_MESSAGES/fragments/invoices.po`, `locales/it/LC_MESSAGES/fragments/invoices.po`
**Agent**: egui-engineer
**Tech context**: SettlementView formatting, C29

**Description**:
Replace `named` for blockers by `blocker_labels`: number or code; settlements by kind word, date and the other leg code; missing SettlementView gives a new localized generic "settlement" label (OQ-21). No contract change, no arithmetic.

**Test to write first** (TDD):
```
1. Payment and refund blockers show kind, date, code; write-off, rounding and legacy phantom show kind and date; mixed list keeps every entry; no view still gives one non-empty label; no blockers hides the field.
2. End to end with a real backend: issue, record and allocate a payment, add a write-off and a credit note, open the invoice: Void disabled and all blockers listed.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` and `python3 tests/check_catalogs.py` pass
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-19 — Destructive roles: invoices, credit notes, payments, refunds

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-09, TASK-14, TASK-15, TASK-18
**Spec refs**: FR-27, FR-28
**Files in scope**: `apps/gui/src/features/invoices/view_record.rs`, `apps/gui/src/features/invoices/view_review.rs`, `apps/gui/src/features/invoices/write_tests.rs`, `apps/gui/src/features/credit_notes/view_record.rs`, `apps/gui/src/features/credit_notes/view_form.rs`, `apps/gui/src/features/credit_notes/view_review.rs`, `apps/gui/src/features/credit_notes/credit_notes_tests.rs`, `apps/gui/src/features/payments/view_record.rs`, `apps/gui/src/features/payments/payments_tests.rs`, `apps/gui/src/features/refunds/view_record.rs`, `apps/gui/src/features/refunds/refunds_tests.rs`, `apps/gui/src/features/rates/view.rs`, `apps/gui/src/features/batch/view.rs`, `apps/gui/src/forms/flow.rs`
**Agent**: egui-engineer
**Tech context**: C12 ActionRole, C51 accept role

**Description**:
BUG-009 finance rows: void, discard draft, reverse, and their confirm accepts use `ActionRole::Destructive`. rates and batch are in scope only if a shared commit helper gains a role parameter.

**Test to write first** (TDD):
```
1. Table-driven in light and dark: void, discard, reverse buttons and accepts use the destructive fill; open, export, save, issue accept, rate and batch accept do not; accessible names unchanged; Cancel focused, Enter accepts nothing.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-20 — Destructive roles: jobs, projects, clients, catalog, prices, status

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-09, TASK-12, TASK-13, TASK-16
**Spec refs**: FR-27, FR-28
**Files in scope**: `apps/gui/src/features/jobs/view_record.rs`, `apps/gui/src/features/jobs/tests.rs`, `apps/gui/src/features/projects/view_record.rs`, `apps/gui/src/features/projects/projects_tests.rs`, `apps/gui/src/features/clients/view_record.rs`, `apps/gui/src/features/clients/tests.rs`, `apps/gui/src/features/catalog/view.rs`, `apps/gui/src/features/catalog/editing.rs`, `apps/gui/src/features/catalog/catalog_tests.rs`, `apps/gui/src/features/prices/view.rs`, `apps/gui/src/features/prices/prices_tests.rs`, `apps/gui/src/features/quotes/view_form.rs`, `apps/gui/src/features/quotes/view.rs`, `apps/gui/src/features/quotes/view_record.rs`, `apps/gui/src/features/settings/view.rs`, `apps/gui/src/features/settings/groups_tests.rs`
**Agent**: egui-engineer
**Tech context**: C12 ActionRole, per-write confirmation role

**Description**:
BUG-009 record rows: cancel job and project, archive client, contact, catalog, price, status. `Editing::confirmation` takes the role per write (archive Destructive, save and unarchive Primary); update every caller found with `rg "\.confirmation\("`; a caller outside scope means stop and report.

**Test to write first** (TDD):
```
1. Save, unarchive, archive in one catalog session give Primary, Primary, Destructive; same for price.
2. Table-driven in both themes: listed actions destructive, neighbours (unarchive, open, save) not.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-21 — Destructive roles: numbering, documents, files, knowledge, templates, backup

**Wave**: 5
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: yes
**Depends on**: TASK-09, TASK-16, TASK-17
**Spec refs**: FR-27, FR-28
**Files in scope**: `apps/gui/src/features/settings/numbering.rs`, `apps/gui/src/features/settings/documents.rs`, `apps/gui/src/features/settings/settings_tests.rs`, `apps/gui/src/features/files/browse.rs`, `apps/gui/src/features/files/associate.rs`, `apps/gui/src/features/files/files_tests.rs`, `apps/gui/src/features/knowledge/view.rs`, `apps/gui/src/features/knowledge/knowledge_tests.rs`, `apps/gui/src/features/templates/editor.rs`, `apps/gui/src/features/templates/templates_tests.rs`, `apps/gui/src/backup_view.rs`, `apps/gui/src/widgets/grid/view_bar.rs`
**Agent**: egui-engineer
**Tech context**: C12 ActionRole, C51

**Description**:
BUG-009 remaining rows including numbering archive dialog, remove backup destination and validator, delete and remove reference, replace on conflict, template discard and checkout-again, app-copy overwrite (OQ-03). Moving a file and unarchive stay non-destructive.

**Test to write first** (TDD):
```
1. Table-driven in both themes over each listed button and confirm accept: destructive fill; move, export, unarchive not; each ending or overwriting dialog has focused Cancel and Enter/Escape send no write.
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo test -p wordledger --locked` passes for the touched modules
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

### TASK-22 — Cross-module acceptance, gates and NFR measurements

**Wave**: 6
**Status**: archived
**Archived-date**: 2026-12-21
**Parallel**: no
**Depends on**: TASK-19, TASK-20, TASK-21
**Spec refs**: FR-17, FR-27, FR-30, NFR-02, NFR-05, NFR-07, NFR-09, NFR-10, NFR-11
**Files in scope**: `apps/gui/src/acceptance_tests.rs`, `apps/gui/src/acceptance_m6_tests.rs`, `apps/gui/src/features/catalog/editing.rs` (remove the unused footer), `apps/gui/src/widgets/form.rs` and apps/gui/src/features/mod.rs (remove leftover allow(dead_code) only)
**Agent**: test-writer-fixer
**Tech context**: headless egui acceptance, repository gates

**Description**:
Add cross-module tests from spec 7.2 not covered per module (V43 open plus Ctrl+S on a job form; C51 archive open plus Ctrl+S), remove temporary scaffolding, run all gates, record figures. Defects found in other files are reported back, not fixed here.

**Test to write first** (TDD):
```
1. Dirty job form, navigate away, Ctrl+S: no save command; Keep editing returns to the dirty form. Same under a C51 archive confirmation; after Cancel, Ctrl+S saves once.
2. Every editor of spec 7.3 has a viewport test (list any missing as a failure).
```

**Acceptance criteria**:
- [ ] Test written and failing before implementation starts
- [ ] Implementation makes the test pass
- [ ] No regressions in existing tests
- [ ] `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `python3 tests/check_catalogs.py`, `python3 tests/check_architecture.py`, `python3 -m unittest discover -s tests -p "test_*.py"` pass, with commands and results recorded
- [ ] NFR-02 timing and NFR-07 release binary size before and after (growth at most 20 MB) recorded
- [ ] Manual checks (CJK look, installed packages contain the licence, destructive buttons in both themes) listed as done or explicitly not done
- [ ] UI compliance — tokens, component anatomy, interactive states, motion, and accessibility for changes in scope all trace to `docs/canon/ui-design-bible.md`; any uncovered case is flagged with a `<!-- CANON GAP: ... -->` comment in the implementation or report. (If the canon file is absent, this criterion is advisory — the canon-absent notice carries forward.)

---

## 5. Conformance Rules

1. No task in wave N+1 may start before all tasks in wave N are `[x]`.
2. Any work not in this plan must be added to section 6 before it starts.
3. A task is complete only when all its acceptance criteria are checked.
4. Deviations are logged in section 6 before the deviating work begins.
5. Implementers must not act on assessment findings, tech debt, or code quality issues that are not listed in their task's spec refs and acceptance criteria.
6. Implementers must not modify files outside their task's "Files in scope" list. A needed change elsewhere is reported, not made. A new test or source file is allowed only if its `mod` line lives in a file already in scope.
7. All tasks share one working tree and one cargo target dir: no `git stash`, `checkout`, `reset`, `clean` or commit; no `cargo fmt --all` or `cargo clean` during a wave (run `rustfmt` on own files only); no separate `CARGO_TARGET_DIR`. Waiting on the cargo build lock is normal.
8. A compile error or test failure in a file outside the task's scope is another task in progress: wait and retry, never edit it. If it persists after the other tasks finish, report it. A red run seen only mid-wave is not evidence either way; record the last run.
9. Wave gate (orchestrator, after all tasks of a wave): `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --locked -- -D warnings`, `cargo test --workspace --locked`, `python3 tests/check_catalogs.py`, `python3 tests/check_architecture.py`. The workspace test includes the slow mode matrix (about 11 minutes); it is required after waves 1 and 6, and `-p wordledger` is enough after waves 2 to 5.
10. Only one task per wave edits locale catalogs (wave 2: TASK-04; wave 3: TASK-11; wave 4: TASK-18). Another task needing a string reports it.
11. No new crate or GUI dependency, no contract change beyond spec section 5, synthetic fixtures only, IT and EN parity, record only commands actually run.
12. Downloads: only TASK-03, only from the official notofonts/noto-cjk GitHub release, into an empty scratchpad directory.

---

## 6. Plan Changes

<!-- - YYYY-MM-DD | TASK-XX | added/removed/changed | reason | [LP-IMPACT] if applicable -->

- 2026-12-20 - TASK-05 observation: a search hit on the same module with a dirty draft is dropped without the V43 dialog (shell may_go, search_box.rs). The spec edge case is met only for cross-module hits. Deferred: not in TASK-05 scope; decide at final verification whether to add a task.
- 2026-12-20 - TASK-07 observation: full GUI suite was red mid-wave from parallel edits; green after wave 2 (802 passed, 0 failed, 2 ignored).
- 2026-12-20 - Deviation (accepted): TASK-11 added `Shell::modal_open` in apps/gui/src/shell/mod.rs (outside the listed scope; 6-line accessor the Ctrl+S guard needs). TASK-02 re-exported `plain_text` in crates/application/src/knowledge/mod.rs (one line, outside the listed scope).
- 2026-12-21 - Wave 4 deviations (accepted): payments/form.rs lost an unused `Typed` re-export (one-line, outside the listed scope); `Editing::footer` was removed after the last editor migrated (Fix TASK-13, clippy dead code).
- 2026-12-21 - Wave 5: TASK-19 first reported its build unverified; 3 tests failed (modal fade clock, focus expectation on a reason form). Fix TASK-19 corrected the harness clock and the test expectation (FR-28 puts focused Cancel on confirmation dialogs, not on the inline reason form). Suite green: 909 passed, 0 failed, 2 ignored.
- 2026-12-21 - Final verification (commands run): cargo fmt --all --check clean; cargo clippy --workspace --all-targets --locked -D warnings clean; cargo test --workspace --locked --features wl-backend-api/mock: 3312 passed, 0 failed, 17 ignored; python3 tests/check_architecture.py OK (18 packages); tests/check_catalogs.py PASS; python3 -m unittest discover tests: 317 OK. TASK-22 reported viewport/Ctrl+S acceptance tests and an archive-dialog deviation (the catalog archive button is not reachable while an editor is open; the reachable variants are tested).
