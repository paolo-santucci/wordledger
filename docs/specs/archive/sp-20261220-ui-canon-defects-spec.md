> **⚠ ARCHIVED — NOT current truth.** This document captured state at planning time. Current behavior may have diverged. Consult the current codebase or active spec docs.

# [SP-SPEC] Plan A: UI canon defect fixes

```yaml
# metadata
project: wordlegger
version: 1.0.0
context-priority: high
parent_spec: null  # path to LP-spec if this SP derives from a long-plan phase
milestone: null    # milestone number from LP-plan, if applicable
```

**Date**: 2026-12-20
**Authors**: sp-pm · sp-architect · sp-qa
**Approved by**: <name, YYYY-MM-DD> · <name, YYYY-MM-DD>
**Status**: archived
**Archived-date**: 2026-12-21
**Plan ref**: `${docs-root}/plans/sp-20261220-ui-canon-defects-plan.md`

---

## 1. Context & Problem

<!-- OWNER: sp-pm. No other agent modifies this section.
     Why does this work exist? What user or system problem does it solve?
     Be specific: who is affected, how often, what breaks or is missing.
     If parent_spec is set, ground this section in the parent's §1 and the
     relevant milestone's FRs — do not reinvent context. -->

**Who is affected.** The WordLegger desktop user (a freelance translator working in the GUI), including users of assistive technology and users whose client, contact, job or note data contains Chinese, Japanese or Korean (CJK) text. A re-audit of main 97633ff against the UI canon found nine defects in everyday paths. They occur on every use of the affected path, not intermittently.

**What breaks.**

1. Global search never returns results: nothing in the application builds the search index. Once it is built, knowledge article text is still not indexed, an invoice hit can open an empty list and an article hit does not open the article.
2. Document and template previews fail with "Invalid value" because the GUI counts pages from 0 and the contract from 1. A sample preview of a built-in template that was never stored also fails. Fixing the page base exposes further preview faults, one of which can terminate the application and lose editor text.
3. CJK user data is drawn as empty boxes.
4. Save and Cancel scroll away with the form instead of staying visible.
5. "Blocking records" is empty, or partial, when a payment or other settlement blocks voiding an invoice.
6. Settings numbering shows the old next number after a document is issued; Files and Knowledgebase keep their old state after the business folder is set or moved.
7. Two navigation entries are both called "Overview" / "Panoramica".
8. Client-form radio buttons are all announced by their group name, so a screen-reader user cannot tell the options apart.
9. Many actions that end, remove or overwrite something are drawn as neutral or primary.

**In scope.** The nine items above, their directly related defects (preview faults reachable once previews work, knowledge article indexing and search-hit opening, staleness after business folder relocation), and small backend changes where an item cannot be fixed in the GUI alone. The UI design bible, including the proposed 0.8 amendments (AM-12 to AM-16 among them), is binding.

**Out of scope.**

- Layout and canon compliance work (Plan B), including "Fit the page" sizing and the merge of Home and Dashboard.
- The full Italian rename of Job to "Incarico" (Plan B). Strings added by this work that mention a job use "incarico".
- CJK in generated PDFs and document previews (render worker): recorded as a known issue.
- Right-to-left and complex-script support.
- Search of contacts and attachments; CLI/MCP ability to build the index.
- Refresh of other modules after writes not named in item 6, including executed proposals.
- New features, new navigation entries, new confirmation dialogs.

---

## 2. Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Each requirement: one sentence, uniquely identified, testable (pass/fail).
     Priority column is the single authority — do not use RFC 2119 verbs
     (SHALL/SHOULD/MAY) in the requirement text. -->

| ID | Requirement | Priority |
|----|-------------|----------|
| FR-01 | [Search] When a global search finds no usable index, the GUI builds the index and then shows the results of the latest query text without further user action. | Must |
| FR-02 | [Search] While the index is being built, the search surface shows an indeterminate building state instead of an error or an empty result. | Must |
| FR-03 | [Search] A failed index build shows a sanitized error with a Retry action, and the GUI starts no further build until the user acts. | Must |
| FR-04 | [Search] Global search returns knowledgebase articles that match words found only in the article body. | Must |
| FR-05 | [Search] Activating an invoice search hit shows the matched invoice, whichever indexed field matched. | Must |
| FR-06 | [Search] Activating a knowledge article search hit opens that article. | Must |
| FR-07 | [Preview] A document draft preview renders its first page, with pages numbered from 1 in the toolbar and in the page text alternative. | Must |
| FR-08 | [Preview] A sample preview of any built-in document type renders on a profile where that built-in was never stored, without writing data. | Must |
| FR-09 | [Preview] Template preview page navigation reaches every page of a document longer than 8 pages in both directions without terminating the application, including while a render is pending or after it failed. | Must |
| FR-10 | [Preview] After a template draft file is saved or reloaded, the next Preview shows the output of the saved content. | Must |
| FR-11 | [Preview] Changing a template parameter or pressing Preview while on page 9 or later shows the current page. | Must |
| FR-12 | [Preview] When a new render has fewer pages than the page being viewed, the preview shows the new last page with a consistent page count. | Must |
| FR-13 | [Preview] While a requested page is pending or has failed, the preview keeps the last valid page, marked stale and labelled with its own page number. | Must |
| FR-14 | [Fonts] Chinese, Japanese and Korean characters in user data are drawn with real glyphs in every GUI text style, in place of empty boxes. | Must |
| FR-15 | [Fonts] The added CJK font is listed in the licence inventory and its OFL-1.1 licence text is distributed with the repository and with both desktop packages. | Must |
| FR-16 | [Fonts] The missing CJK support in PDFs and document previews is recorded as a known issue in user-facing project documentation. | Should |
| FR-17 | [Forms] In every listed editor (section 7.3), the commit actions stay visible in a fixed commit bar while the fields scroll. | Must |
| FR-18 | [Forms] With a fixed commit bar, keyboard focus moves through the fields before the commit actions and a focused field is scrolled fully clear of the bar. | Must |
| FR-19 | [Records] The invoice "Blocking records" field lists every record that blocks voiding, each with an identification the user can act on (kind, date and payment or refund code where one exists). | Must |
| FR-20 | [Refresh] After an invoice is issued, Settings numbering shows the new next number without restarting the application. | Must |
| FR-21 | [Refresh] After a credit note is issued, Settings numbering shows the new next number without restarting the application. | Must |
| FR-22 | [Refresh] After the business folder is set, Files and Knowledgebase show the content and state of that folder on their next display. | Must |
| FR-23 | [Refresh] After the business folder is relocated, Settings folders and Knowledgebase show the new location and its content on their next display. | Must |
| FR-24 | [Refresh] A refresh caused by the events of FR-20 to FR-23 keeps open drafts, their unsaved values and pending writes intact. | Must |
| FR-25 | [Navigation] The Home and Dashboard entries carry different names, in both navigation and page heading, in Italian and English. | Must |
| FR-26 | [Accessibility] Each radio button in the client form has a distinct accessible name that contains its visible option label and its group name. | Must |
| FR-27 | [Actions] Every record, toolbar and row button that voids, cancels, discards, reverses, archives, deletes or removes is drawn with the destructive role. | Must |
| FR-28 | [Actions] In every confirmation dialog whose accept action ends, removes or overwrites something, the accept button is drawn with the destructive role, while accept buttons for other writes are not. | Must |
| FR-29 | [Actions] The unsaved-changes dialog shows Save as primary and Discard as destructive, right-aligned in AM-13 order, with Keep editing rightmost and focused first and Enter never discarding. | Must |
| FR-30 | [Forms] While a modal dialog (C51 confirmation or the V43 unsaved-changes dialog) is open, Ctrl+S saves nothing behind it. | Must |

Priority key — **Must**: blocks acceptance. **Should**: included if it does not jeopardise the deadline. **Could**: deferred unless trivial.

---

## 3. Non-Functional Requirements

<!-- OWNER: sp-pm. No other agent modifies this section.
     Omit rows that do not apply — do not fill placeholder rows. -->

| ID | Category | Requirement | Metric |
|----|----------|-------------|--------|
| NFR-01 | Performance | Index build does not block the interface. | 0 index-build work on the UI thread; frames are drawn and input accepted while a build is held pending in test [ASSUMED] |
| NFR-02 | Performance | Index build time on a synthetic dataset stays usable. | <= 30 s for 1,000 jobs, 1,000 invoices and 500 articles on the development container [ASSUMED] |
| NFR-03 | Responsiveness | Closing the application during an index build is not delayed by the whole scan. | Process exits <= 2 s after close; the next launch can still build the index [ASSUMED] |
| NFR-04 | Reliability | Index builds are bounded. | <= 1 build running at any time; <= 1 automatic build per user-initiated query |
| NFR-05 | Reliability | Preview never terminates the application. | 0 panics or aborts across the page-navigation, save and shrink test sequences, in debug and release profiles |
| NFR-06 | Compatibility | CJK coverage of the added font. | 100% of a synthetic sample (Han, Hiragana, Katakana, Hangul, full-width punctuation) has glyphs in all 4 text families; Latin text still uses Inter |
| NFR-07 | Size | Binary growth from the added font is bounded. | GUI release binary grows by <= 20 MB; exactly 1 added font face (static NotoSansCJKsc-Regular) [ASSUMED] |
| NFR-08 | Layout | Commit bar is inside the window. | Commit actions fully within the viewport at 900x640 and 1440x900 logical points, at every scroll position, for 100% of listed editors |
| NFR-09 | Accessibility | Accessible names are unambiguous. | 0 duplicate navigation entry names; 0 duplicate radio names within the client form, in both languages |
| NFR-10 | Localization | New or changed strings have Italian and English parity. | 0 missing or placeholder-mismatched entries reported by tests/check_catalogs.py |
| NFR-11 | Architecture | Adapter boundaries are preserved. | 0 violations from tests/check_architecture.py; 0 SQL or financial formulas in GUI code; 0 new GUI dependencies |

---

## 4. Architecture Overview

<!-- OWNER: sp-architect. Do not modify sections 1, 2, 3, 7, 8. -->

Canon: `docs/canon/ui-design-bible.md` (revision header 0.6, amendments AM-12 to AM-16 binding per §1). Component names below are canon IDs (C04, C12, C16, C29, C31, C36, C47, C48, C51, C53, V39, V43). No new crate, dependency, schema step or backend operation is introduced; every backend change is additive and internal to existing traits.

### 4.1 Components involved

| Component | New / Existing | Role in this feature |
|-----------|---------------|----------------------|
| `apps/gui/src/features/search/worker.rs` | Existing | Gains `Request::Rebuild` (write lane) and `Reply::Rebuilt`; `handle` receives the job cancel token and calls `SearchAdmin::rebuild_search_index` (FR-01, NFR-03) |
| `apps/gui/src/features/search/mod.rs`, `view.rs` | Existing | Single-flight build state machine, loop guard, `State::Building` drawn as C48 indeterminate, failure with Retry (FR-01 to FR-03) |
| `apps/gui/src/features/search/open.rs` | Existing | Invoice hit opens the record by id; article hit opens the article (FR-05, FR-06) |
| `apps/gui/src/executor/business.rs` | Existing | `Shared::run` passes `JobContext::cancel()` to the search handler only |
| `crates/application/src/knowledge/markdown.rs` | Existing | New pure `plain_text(&[ArticleBlock]) -> String` (FR-04) |
| `crates/backend-local/src/search_index.rs` | Existing | New `DatasetArticleText` (implements `ArticleText` over `DatasetBlobs` and `CmarkParser`), passed to `SqliteSearchSource::new` (FR-04) |
| `crates/application/src/search/service.rs` | Existing | `INDEX_FORMAT_VERSION` 1 → 2, so an index built without article bodies is rebuilt (FR-04) |
| `crates/backend-api/src/documents.rs` | Existing | Documents "from 1" on `first_page`, `last_page`, `RasterPage.index`; new shared `check_page_range` and `MAX_PREVIEW_PAGES` (FR-07) |
| `crates/backend-api/src/mock/documents.rs` | Existing | Mock preview refuses ranges that `check_page_range` refuses, so GUI tests see a 0-based request fail |
| `crates/application/src/documents/{preview.rs, issuance.rs}`, `templates/defaults.rs` | Existing | `IssueTemplates::sample` reads `sample.json` through the template library (stored or bundled); `sample_source` uses it; preview stays a read (FR-08) |
| `apps/gui/src/features/documents/{preview.rs, view_preview.rs}` | Existing | 1-based page model, clamp on shrink, last valid page kept with its own label (C36; FR-07, FR-12, FR-13) |
| `apps/gui/src/features/templates/{preview.rs, customize.rs, editor.rs}` | Existing | 1-based paging over 8-page windows, `Window` updated with `shown`, cache cleared on draft write, current-page window on re-render (C36; FR-09 to FR-13) |
| `apps/gui/src/widgets/palette.rs` + `apps/gui/assets/fonts/` | Existing | NotoSansCJKsc-Regular appended last to Proportional, medium, semibold and Monospace (canon 2.3; FR-14) |
| `docs/traceability/licence-inventory.md`, `packaging/flatpak/*.json`, `packaging/windows/wordlegger.iss`, `README.md` | Existing | Inventory row, licence installed by both packages, known issue for PDF/preview CJK (FR-15, FR-16) |
| `apps/gui/src/widgets/form.rs` (+ `widgets/scroll.rs`) | Existing | New `form::editor`: scrolling body above a fixed C31 bar, body drawn first (FR-17, FR-18) |
| `apps/gui/src/features/mod.rs` (`Feature`), `apps/gui/src/app.rs` | Existing | New `Feature::page_layout`; the shell skips its own ScrollArea for a page that scrolls itself |
| Listed editors (§7.3, group A and group B of shell-forms-bugs.md) | Existing | Draw through `form::editor`; group B rows reordered to AM-13 |
| `apps/gui/src/features/invoices/view_record.rs` | Existing | `named` replaced by `blocker_labels`: every blocker labelled, settlements by kind, date and leg code (C29; FR-19) |
| `apps/gui/src/executor/{stale.rs, invalidation.rs}` | Existing | New `written` arms (root set, relocation, recovery), table entries, narrow `drop_cache` arms (FR-20 to FR-24) |
| `features/settings/{numbering.rs, folders.rs}`, `features/files/mod.rs`, `features/knowledge/model.rs` | Existing | Narrow refresh methods that keep drafts and pending writes (FR-24) |
| `locales/wordlegger.pot`, `locales/{en,it}/LC_MESSAGES/wordlegger.po`, `fragments/dashboard.*`, `fragments/search.*`, `fragments/shell.*` | Existing | Distinct Home / Dashboard names (C04, AM-12), new search build strings, radio name pattern (FR-02, FR-03, FR-25, FR-26) |
| `apps/gui/src/features/clients/view_form.rs` (radios) | Existing | C16 radios named "option, group" through one helper (FR-26) |
| `apps/gui/src/widgets/button.rs`, `widgets/dialog.rs`, `shell/guard.rs` + call sites of BUG-009 | Existing | C12 role at every listed site; role per write in catalog editing; V43 dialog rebuilt on the C51 pattern (FR-27 to FR-29) |

**Key decisions**

- **AD-A1 Reactive, single-flight index build in the GUI.** The search model starts a build only when a query answers `SEARCH_INDEX_REBUILDING` (OQ-05). `search.rebuild` stays Maintenance and Hidden for CLI and MCP; no query rebuilds inline. The build runs on the write lane (one thread, serialised), so at most one build runs (NFR-04); user saves queue behind it for its duration (accepted; NFR-02 bounds it).
- **AD-A2 The search model owns its completion.** `stale::mark` skips the writer, so the build reply is not routed through the invalidation table; `Model::apply` recognises the build tag and re-sends the latest text itself.
- **AD-A3 Article body text comes from the dataset content store, not the Business root.** Article content is a blob (`files/<aa>/<sha256>`) registered with the article; `DatasetArticleText` reads it by `content_sha256`, parses it with the existing `CmarkParser` and flattens it. No filesystem path from the index reaches the user folder, so no arbitrary-path read is added.
- **AD-A4 The preview contract stays 1-based.** Only the GUI changes its numbering; the backend gains a shared range check used by the application and the mock (defence in depth).
- **AD-A5 Sample retrieval goes through the template library.** `IssueTemplates::sample` uses `TemplateLibrary::load`, which already serves stored and bundled versions. Preview never registers a built-in (writes nothing, allocates no number).
- **AD-A6 Template preview window state is one value.** `first` is replaced by a `Window { first, pages }` assigned only when a reply is applied, together with `shown`; every slot index uses `checked_sub`. This removes BUG-001 by construction.
- **AD-A7 Fixed commit bar by rect split, not by panel.** `form::editor` splits the page rect, draws the body first in `widgets::scroll::show` and the C31 bar second, so Tab and AccessKit order stay reading order (AM-13). `TopBottomPanel` is not used. The shell's page ScrollArea is skipped only for features that report `PageLayout::OwnScroll` (opt-in per feature; other pages are unchanged, Plan B owns layout).
- **AD-A8 Refresh is narrow and table-driven.** Every new refresh goes through the three links (`written` arm, table entry, `drop_cache` arm); no wildcard arm, no `invalidate_all`, no `Feature::invalidate` for these events (that fails pending writes).
- **AD-A9 One GUI CJK face, never in the render worker** (owner decision; AD-09 unchanged). Static NotoSansCJKsc-Regular, git-tracked (no LFS), appended last so Latin, symbol and emoji rendering is unchanged.
- **AD-A10 Destructive styling is decided at the call site by action, through `ActionRole::Destructive` only.** No new widget; archive counts as destructive (OQ-02), unarchive and move do not (OQ-03).
- **AD-A11 Ctrl+S never reaches a view behind a modal** (owner decision, OQ-08/OQ-18). `commit_bar` consumes Ctrl+S only when no modal is open: neither an egui modal layer on top (`Modal`, C51) nor a shell modal pending this frame (V43 guard, confirmation). The shell computes that state before drawing the page, since the bar is drawn before `show_guard` / `show_confirmation`. The key stays unconsumed, so the modal itself ignores it (C51 focus trap; FR-30).

### 4.2 Component interactions

Search with a missing index (FR-01 to FR-03):

```mermaid
sequenceDiagram
    autonumber
    actor U as User
    participant M as search::Model
    participant X as Executor
    participant RL as Read lane
    participant WL as Write lane
    participant B as GuiBackend
    U->>M: types text (debounced)
    M->>X: Command::Search(tag q1, Search)
    X->>RL: run on read lane
    RL->>B: search(query)
    B-->>M: Err(SEARCH_INDEX_REBUILDING)
    alt no build in flight and auto build unused for this query
        M->>M: state = Building, build = InFlight(tag b1)
        M->>X: Command::Search(tag b1, Rebuild)
        X->>WL: run on write lane with job cancel token
        WL->>B: rebuild_search_index(cancel, progress)
        U->>M: edits text while building
        M->>M: no new build, state stays Building
        B-->>M: Ok(Rebuilt(report)) for tag b1
        M->>X: Command::Search(tag q2, Search(latest text))
        X->>RL: run on read lane
        RL->>B: search(latest query)
        B-->>M: Ok(Results)
        M->>M: state = Found, drawn in V39 / C38 grid
    else build already used for this query, or build failed
        M->>M: state = Failed(error) with Retry
    end
```

Business folder set or relocated (FR-22 to FR-24):

```mermaid
flowchart LR
    E1["Event::Folders Ok RootSet"] --> W["stale::written"]
    E2["Event::Files Ok Relocated or Recovered"] --> W
    W --> T["invalidates(op) table"]
    T --> MK["stale::mark skips writer"]
    MK --> S["Settings: base currency, numbering list, folder view"]
    MK --> F["Files: root and browse page"]
    MK --> K["Knowledge: tree levels"]
    S --> R["next display reads again; drafts and pending writes kept"]
    F --> R
    K --> R
```

### 4.3 Data flow

1. **Search.** Text → `SearchQuery` → read lane → `SearchService::search`. On `SearchIndexRebuilding` the model sends one `Rebuild` on the write lane. `SearchService::rebuild` pages every document from `SqliteSearchSource`; article documents now get their body from `DatasetArticleText` (blob → UTF-8 → `CmarkParser` → `plain_text`). The reply re-sends the latest text; a hit is opened by its `RecordRef` id (invoice `Target::Invoice` / `Target::Legacy`, article `Intent::Open(ArticleId)`), after the V43 guard.
2. **Preview.** GUI page (from 1) → `PreviewRequest { first_page, last_page }` → `check_page_range` → `sample_source` → `IssueTemplates::sample` → render worker → `PreviewPages`. The GUI applies a reply only if its tag is the latest; it clamps the page to `1..=page_count` and keeps the last valid raster, with its own page number, while a new page is pending or failed.
3. **Fonts.** `palette::fonts()` builds each family as Inter → egui defaults → NotoSansCJKsc; epaint picks the first face with the glyph.
4. **Commit bar.** Page rect → `form::editor` → body rect (scrolls) + bar rect (fixed, 56pt). Focus scroll targets the body clip rect, so a focused field is never under the bar.
5. **Blocking records.** `InvoiceDetail.void_blockers` (unchanged contract) + `Invoice.settlements` (already loaded) → `blocker_labels` → C29 text. Data is formatted, not computed (no financial formula).
6. **Refresh.** Successful write reply → `stale::written` → `invalidates(op)` → `drop_cache(module)` narrow method → the module reads again when next drawn.

## 5. API / Contracts / Data Model

<!-- OWNER: sp-architect. -->

### 5.1 New or changed API endpoints

No external endpoint, CLI command, MCP tool or `OperationId` is added, removed or renamed. `search.rebuild` stays Hidden for CLI and MCP (registry and conformance tests unchanged). The contracts below are Rust trait and type changes, defined before implementation. Error names are the `BackendError` variants of `crates/backend-api/src/error.rs` (codes in capitals).

**C-1 Preview page range (`crates/backend-api/src/documents.rs`)**, additive:

```rust
/// At most this many pages per preview request.
pub const MAX_PREVIEW_PAGES: u32 = 8;

pub struct PreviewRequest {
    // ...unchanged fields...
    /// The first page to render, numbered from 1.
    pub first_page: u32,
    /// The last page to render, numbered from 1; at most MAX_PREVIEW_PAGES - 1 after first_page.
    pub last_page: u32,
    pub pixels_per_pt: String,
}
pub struct RasterPage {
    /// The page number, from 1.
    pub index: u32,
    // ...unchanged...
}

/// Ok when 1 <= first_page <= last_page and last_page - first_page < MAX_PREVIEW_PAGES.
/// Errors: InvalidValue (INVALID_VALUE) otherwise.
pub fn check_page_range(first_page: u32, last_page: u32) -> Result<()>;
```

- `wl_application::documents::preview` calls `check_page_range` in place of its private check (same outcome, same error); its private `MAX_PAGES` is removed in favour of `MAX_PREVIEW_PAGES`.
- `MockBackend::document_preview` returns `Err(InvalidValue)` for a range `check_page_range` refuses, before any scripted answer.
- `PreviewPages` is unchanged. A reply is valid for the GUI only if every `RasterPage.index` lies in the requested range and `page_count >= 1`; otherwise the GUI treats it as a failure (C36: never blank success).

**C-2 Sample snapshot (`crates/application/src/documents/issuance.rs`)**, additive required method:

```rust
pub trait IssueTemplates: Send + Sync {
    // resolve and register unchanged
    /// The bytes of sample.json of a stored or bundled version. A read: never registers.
    /// Errors: NotFound (version unknown, neither stored nor bundled);
    ///         TemplateInvalid (the version has no sample.json);
    ///         Storage / BlobIntegrity from the content store.
    fn sample<Tx: TemplateTx + BlobTx>(&self, tx: &mut Tx, version: TemplateVersionId) -> Result<Vec<u8>>;
}
```

- `TemplateLibrary` implements it with `self.load(tx, version)?.file(SAMPLE_PATH)`.
- `sample_source` becomes `resolve` then `ports.templates.sample(tx, template.version)` then `Sheet::decode`. It no longer reads `tx.version_files`.
- The two test doubles (`crates/application/tests/documents_reads.rs`, `documents_issuance.rs`) implement the method. No default body: a missing implementation must not compile into a silent TemplateInvalid.
- Errors reaching the GUI: TEMPLATE_INVALID, NOT_FOUND, TEMPLATE_DEFAULT_MISSING, TEMPLATE_INCOMPATIBLE, RENDER_FAILED, RENDER_LIMIT, INVALID_VALUE, CANCELLED, each shown sanitized through the existing failure text.

**C-3 Article body text (search)**, additive:

```rust
// crates/application/src/knowledge/markdown.rs
/// The text of the blocks in reading order: block texts joined by "\n", inline
/// text concatenated, link targets and markup dropped. Pure; never fails.
pub fn plain_text(blocks: &[ArticleBlock]) -> String;

// crates/backend-local/src/search_index.rs
pub(crate) struct DatasetArticleText { blobs: DatasetBlobs, parser: CmarkParser }
impl ArticleText for DatasetArticleText {
    /// Ok(None): blob missing, or bytes not UTF-8 (the article is then found by title).
    /// Err(Storage | BlobIntegrity): the read failed; the rebuild fails and is retried later.
    fn plain_text(&self, content_sha256: &str) -> Result<Option<String>>;
}
// DatasetSearch::open passes Some(Box::new(DatasetArticleText::new(&active.location)))
```

- `INDEX_FORMAT_VERSION` becomes 2: an index of format 1 answers SEARCH_INDEX_REBUILDING and is rebuilt once by AD-A1.
- No new dependency: `pulldown-cmark` is already used by `wl-application`.

**C-4 GUI search worker (`apps/gui/src/features/search/worker.rs`)**, internal:

```rust
pub enum Request { Search(SearchQuery), Rebuild }
pub enum Reply   { Results(SearchResults), Rebuilt(RebuildReport) }

/// Search -> read lane; Rebuild -> write lane.
pub fn is_read(request: &Request) -> bool;

/// Rebuild calls admin.rebuild_search_index(cancel, &NoProgress); the
/// GuiBackend ignores progress and the source has no total (C48: no percentage).
pub fn handle(backend: &impl SearchBackend, admin: &impl SearchAdmin,
              request: Request, cancel: &CancelToken) -> Result<Reply, Failure>;
```

- `Shared::run` (`executor/business.rs`) passes `job.cancel()` to the Search arm; other arms are unchanged.
- Rebuild errors: CANCELLED (window closed; no state shown, the next launch builds again), STORAGE, DISK_FULL, PERMISSION_DENIED, BUSY, DATASET_NOT_INITIALIZED, ACCESS_DENIED, each mapped through `Failure` to a sanitized message (no path, no SQLite text).

**C-5 GUI search model (`features/search/mod.rs`)**, internal state:

```rust
pub enum State { Idle, Searching, Building, Found(SearchResults), Failed(Failure) }

enum Build {
    /// No build running.
    Idle,
    /// A build reply is awaited under this tag. edit(), reset() and a newer query keep it.
    InFlight(RequestTag),
}
// Model gains: build: Build, auto_build_used: bool (reset by each user-initiated query and by Retry).
```

| Input | Precondition | Effect |
|---|---|---|
| query answers SEARCH_INDEX_REBUILDING | `build == Idle` and `!auto_build_used` | send `Rebuild`; `build = InFlight(tag)`; `auto_build_used = true`; `state = Building` |
| query answers SEARCH_INDEX_REBUILDING | `build == InFlight` | `state = Building`, nothing sent |
| query answers SEARCH_INDEX_REBUILDING | `build == Idle` and `auto_build_used` | `state = Failed(SearchIndexRebuilding)` with Retry |
| `Rebuilt` Ok for the in-flight tag | — | `build = Idle`; if text not empty send the latest text, else `state = Idle` |
| `Rebuilt` Err for the in-flight tag | — | `build = Idle`; `state = Failed(error)` with Retry; nothing else sent (FR-03) |
| reply under any other tag | — | dropped (C23, C48 generation tags) |
| Retry pressed | — | `auto_build_used = false`; send the query (one more build allowed) |
| `Feature::invalidate` (dataset change, worker lost) | — | `build = Idle`; a later reply of the old tag is dropped |

- "User-initiated query" means a send caused by typing (after debounce) or Retry; the automatic re-send after `Rebuilt` does not reset `auto_build_used` (NFR-04: at most one automatic build per user query).
- Strings (IT and EN): `search.building` (C48 stage label, e.g. "Preparing the search index…" / "Preparazione dell'indice di ricerca…") and `search.build_failed`; the Retry label reuses the existing context. The doc of `BackendError::SearchIndexRebuilding` is corrected to "the index is missing or behind; the owner must rebuild it" (doc only).

**C-6 Search hit opening (`features/search/open.rs`, `features/invoices/model.rs`)**, internal:

```rust
// invoices::model
pub enum Intent { /* ... */ OpenRecord(Target) }   // sends worker::Request::Record(target)
// open::follow
RecordKind::Invoice       => invoices.act(Intent::OpenRecord(Target::Invoice(InvoiceId(id))), cx),
RecordKind::LegacyInvoice => invoices.act(Intent::OpenRecord(Target::Legacy(LegacyInvoiceId(id))), cx),
RecordKind::Article       => knowledge.act(knowledge::model::Intent::Open(ArticleId(id)), cx),
```

- A record that is gone answers NOT_FOUND and the module shows its existing not-found state, never an empty grid.
- `Ask::Grid` (truncated result → grid with text) is unchanged.

**C-7 Fixed commit bar (`widgets/form.rs`, `features/mod.rs`, `app.rs`)**, internal:

```rust
pub enum PageLayout { ShellScroll, OwnScroll }
pub trait Feature {
    // ...
    /// OwnScroll while an editor drawn with form::editor is open. Default ShellScroll.
    fn page_layout(&self) -> PageLayout { PageLayout::ShellScroll }
}

/// C31 editor frame: the body in a vertical scroll area filling the page rect
/// minus BAR_HEIGHT (56pt, canon C31), then the bar in the fixed bottom rect.
/// Draw order body, then bar (Tab and AccessKit reading order, AM-13).
/// Focus scrolling and focus outlines are clipped to the body rect.
pub fn editor<B, C>(ui: &mut egui::Ui, id: egui::Id,
                    body: impl FnOnce(&mut egui::Ui) -> B,
                    bar: impl FnOnce(&mut egui::Ui) -> C) -> (B, C);
```

- `commit_bar` keeps its signature and behaviour (dirty text, Ctrl+S, Save disabled while saving) and is called inside `bar`. Group B editors pass their own action row, reordered to AM-13: action first, Cancel rightmost, Cancel never above the fields.
- Modal guard (AD-A11, FR-30): `commit_bar` reads a frame flag `modal_open` (true when `ctx` has a modal layer on top or the shell has a V43 or C51 dialog pending) and then does not consume or act on Ctrl+S. Group B rows that bind Ctrl+S use the same check. No other behaviour of the bar changes.
- Failure text and the C53 conflict comparison are drawn in `body`, never in `bar`.
- Nested editor scroll areas (`jobs/view_form.rs` "job-form") are removed; `body` is the only scroll.
- `app.rs show_feature` wraps the page in its ScrollArea only for `ShellScroll`. The strip above the feature stays outside the editor rect.

**C-8 Radio names (one helper in `widgets/form.rs`)**, internal: each C16 radio keeps its visible label and sets its accessible name from the catalog pattern `shell.radio.name` = "{option}, {group}" (same pattern in IT), replacing `labelled_by(group)`. The helper serves the four client-form groups (language, kind, invoicing period, minimum-fee scope).

**C-9 Actions and dialogs**, internal: call sites listed under BUG-009 use `button::add(ui, ActionRole::Destructive, enabled, label)`; `Confirmation.role` is chosen per write (catalog editing: archive → Destructive, save and unarchive → Primary). `button::add` must keep the button's `Id` independent of the role and must not stop `horizontal_wrapped` rows from wrapping. V43 (`shell/guard.rs`): right-to-left layout adding Keep editing first (focused, first in Tab, rightmost), then Discard (Destructive), then Save (Primary), so left to right reads Save, Discard, Keep editing; Enter accepts nothing; Escape keeps editing.

**C-10 Refresh (`executor/stale.rs`, `invalidation.rs`)**, internal:

| Event (Ok only) | `written` returns | Table entry change | `drop_cache` arms |
|---|---|---|---|
| `Event::Invoices(Issued)` | (InvoiceIssue, Invoices), unchanged | `INVOICE_ISSUE` + Settings | Settings: `base_currency.reload()`, `numbering.refresh()`, `folders.refresh_view()` |
| `Event::CreditNotes(Saved \| Issued \| Discarded)` | (CreditNoteIssue, CreditNotes), unchanged | `CREDIT_ISSUE` + Settings | as above |
| `Event::Folders(RootSet)` | new: (BusinessRootSet, Settings) | `BusinessRootSet` → new `BUSINESS_ROOT = [Settings, Files, Knowledge]` (`SETTINGS` unchanged for IssuerSave, ValidatorSet, FolderTemplateSave) | Files: `files.refresh_root()`; Knowledge: `knowledge.refresh_tree()` |
| `Event::Files(Relocated \| Recovered)` | new: (RelocationRun, Files) | `RelocationRun`, `FilesRecover` → new `FILES_ROOT_MOVE = [Files, Documents, Settings, Knowledge]` | as above |

Narrow methods, each documented "drops what was read; keeps what was typed and every pending write":
- `numbering.refresh()`: `list.invalidate()`; keeps `selected` when the row still exists after the read; the open editor and its values stay (`editor.follow` rebases).
- `folders.refresh_view()`: `settings.invalidate()`, `shown = None`; keeps `root_entry`, `editor` and `pending`.
- `files.refresh_root()`: `root.invalidate()` and browse page reload; keeps the association form, relocation flow and pending writes.
- `knowledge.refresh_tree()`: `levels.clear()` only; keeps `open` (draft, busy, failure).
- `invalidation_tests.rs` pins the new `InvoiceIssue`, `CreditNoteIssue`, `BusinessRootSet`, `RelocationRun` and `FilesRecover` sets; no module twice; exhaustive match kept, no wildcard arm.

**C-11 Navigation names (catalogs)**: `app.page.home` msgid "Home" (IT "Home"); `dashboard.title` msgid "Dashboard" (IT "Cruscotto"), per OQ-01. Contexts and routes are unchanged; .pot, en and it change together (`tests/check_catalogs.py`).

**C-12 Fonts and licences**: `apps/gui/assets/fonts/NotoSansCJKsc-Regular.otf` and `apps/gui/assets/fonts/NotoSansCJK-OFL.txt` (the licence file of the same release); `palette::fonts()` inserts `"NotoSansCJKsc-Regular"` with `FontData::from_static` and pushes it last in the four families. Flatpak installs the licence to `/app/share/licenses/io.github.paolosantucci.WordLegger/NotoSansCJK-OFL.txt`; the Windows installer adds it under `{app}\licenses\`. The render worker font set and `fonts_sha256` are untouched.

### 5.2 Data model changes

```
Table / Collection: none in the dataset (SUPPORTED_SCHEMA unchanged; no migration, no archive fingerprint change)

Derived file <dataset>/derived/search.sqlite (not part of the dataset records, rebuilt on demand):
~ meta.format_version: 1 -> 2   (an index of format 1 is treated as unusable and rebuilt)
~ article documents: body text now indexed (previously title only)

Migration: reversible (derived file; deleting it restores the "missing" state)
Backfill:  yes (strategy: the first GUI search after upgrade rebuilds the index, AD-A1)
Downtime:  none (search shows C48 Building during the rebuild; other modules work, writes queue behind it)
```

Breaking changes: none for external consumers. Internal: `~ IssueTemplates` gains a required method (two in-repo test doubles updated); `~ search::worker::handle` signature (GUI-internal); `~ msgid` of `app.page.home` and `dashboard.title` (translations updated in the same commit).

### 5.3 Events / Messages (if applicable)

```
Event: Event::Search(tag, Ok(Reply::Rebuilt(RebuildReport)) | Err(Failure))
Payload: { tag: RequestTag, report: RebuildReport }
Producer: executor write lane (search::worker::handle, Request::Rebuild)
Consumers: search::Model::apply only (not the invalidation table)

Ordering: none guaranteed against read-lane replies. The model matches by tag:
          a Results reply of an older query arriving after Rebuilt is dropped;
          the query re-sent after Rebuilt carries a fresh tag.
Idempotency: not required. A duplicate or late Rebuilt (old tag) is dropped;
             a second build of the same index is safe (rebuild resets and rewrites a derived file).
```

```
Event: Event::Folders(tag, Ok(Reply::RootSet)) / Event::Files(tag, Ok(Reply::Relocated(_) | Reply::Recovered(_)))
Payload: unchanged
Producer: settings folders / files workers
Consumers: stale::written -> mark -> drop_cache (Settings, Files, Knowledge, Documents)

Ordering: per reply, on the UI thread, in arrival order.
Idempotency: required and given: each drop only marks data to be read again.
```

## 6. Edge Cases, Spec Impact & Help Impact

<!-- OWNER: sp-architect for all three subsections (§6.1, §6.2, §6.3).
     sp-qa MUST cover §6.1 with tests in §7.1/§7.2 but MUST NOT modify §6.2 or §6.3.
     §6.2 is conditional — see spec-impact-trigger.md for inclusion rules.
     §6.3 is conditional — see help-impact-trigger.md for inclusion rules. -->

### 6.1 Edge Cases

<!-- OWNER: sp-architect.
     States that require special handling.
     Must include at minimum: empty-state, error-state, and concurrency cases. -->

| ID | Scenario | Expected behaviour |
|----|----------|-------------------|
| EC-01 | **Empty.** Search text empty or only spaces | `State::Idle`; no query and no build is sent; C23 entry shows no list |
| EC-02 | **Empty.** Index built, query has no hits | C47 `EmptyState` of V39, not `Building` or an error |
| EC-03 | **Empty.** Fresh profile with no records at all | the build completes with zero documents; the query answers no hits (EC-02) |
| EC-04 | **Concurrency.** User types while a build is in flight | no second build; state stays C48 `Building`; after `Rebuilt` only the latest text is sent (C-5) |
| EC-05 | **Concurrency.** User clears the text or closes the results before the build ends | `Rebuilt` Ok sends nothing; `state = Idle` |
| EC-06 | **Concurrency.** A query of an older tag answers after `Rebuilt` | dropped by tag; only the re-sent query's answer is shown |
| EC-07 | **Concurrency.** Dataset replaced (restore, migration activation) or worker lost during a build | `Feature::invalidate` resets `build`; the late reply is dropped; the next search builds the new dataset's index |
| EC-08 | **Concurrency.** A user save is issued during a build | it queues behind the build on the write lane and completes with its real result; NFR-02 bounds the wait |
| EC-09 | **Concurrency.** Window closed during a build | the executor cancels the job token; the build stops with CANCELLED, leaves `ready=0`, no state is drawn; next launch rebuilds (NFR-03) |
| EC-10 | **Concurrency.** CLI, MCP or a read thread holds the index files while the build resets them (BUG-006, OQ-07) | the reset failure maps to STORAGE: C47/C50 error with Retry, no loop; records are never touched (derived file). sp-qa probes this on Linux; Windows is a known risk |
| EC-11 | **Error.** Retry after a successful build answers SEARCH_INDEX_REBUILDING again | error with Retry, no automatic build (loop guard); Retry allows exactly one more build |
| EC-12 | **Error.** Build fails with STORAGE, DISK_FULL, PERMISSION_DENIED or BUSY | sanitized message without path, Retry offered, no further build until pressed (FR-03) |
| EC-13 | **Error.** Article blob missing or not UTF-8 during a build | the article is indexed by title only; the build continues (C-3 `Ok(None)`) |
| EC-14 | **Error.** Hit names a record deleted, voided or archived since indexing | the module opens its not-found or archived record state; never an empty grid (FR-05) |
| EC-15 | Hit is a legacy invoice | opened through `Target::Legacy` |
| EC-16 | Article hit while the Knowledgebase has an unsaved article draft | the V43 guard asks first (existing destination flow); Keep editing leaves the draft and the hit unopened |
| EC-17 | **Empty.** Preview answer with `page_count = 0` or no raster in the requested range | C36 failure state (or stale previous page with error), never a blank success page |
| EC-18 | Document shrinks below the page being viewed (2 of 2 → 1 page) | page clamped to the new last page, re-requested; toolbar never shows "2 / 1" (FR-12) |
| EC-19 | **Concurrency.** Next pressed repeatedly faster than renders answer | only the reply of the latest tag is applied; `Window` and `shown` change together; no index underflow (AD-A6) |
| EC-20 | **Concurrency.** Window 9-16 pending or failed, user presses Previous to page 8 or 7 | the old window's page is shown if cached, else requested; no panic in debug, no abort in release (FR-09, NFR-05) |
| EC-21 | **Error.** Next page fails to render | the last valid page stays, marked stale (C36), labelled with its own number, error text shown (FR-13) |
| EC-22 | Draft file saved, then Preview pressed with the same request | the preview cache was cleared by the successful write; a new render is requested (FR-10) |
| EC-23 | **Error.** Saved template content fails to render | old page marked stale with the error; not presented as current (FR-10) |
| EC-24 | Sample preview of a built-in that is neither stored nor bundled (unknown version) | NOT_FOUND shown sanitized; nothing written (C-2) |
| EC-25 | Sample preview of a stored custom version without `sample.json` | TEMPLATE_INVALID shown sanitized |
| EC-26 | Text mixes Latin, CJK, emoji and Lucide icons | Latin from Inter, symbols and emoji from egui defaults, CJK from Noto; icons unchanged (canon 2.3, 2.5) |
| EC-27 | Japanese text | drawn with SC glyph shapes (accepted, OQ-11); medium and semibold CJK drawn at Regular weight |
| EC-28 | Arabic, Hebrew, Thai or Devanagari in user data | unchanged (boxes or unshaped text): known limit F-2, out of scope |
| EC-29 | CJK in the monospace template editor | glyphs drawn; column alignment of wide glyphs is not guaranteed (accepted) |
| EC-30 | **Error.** Save fails in a long editor at 900x640 | failure text appears in the scrolling body and is scrolled into view; the C31 bar stays visible (FR-17) |
| EC-31 | Window shorter than bar plus one field row | body keeps a minimum height of one field row (36pt) and scrolls; the bar is never pushed out of the window |
| EC-32 | **Concurrency.** Save pending, user navigates away | existing C31 rule: Save disabled, V43 or pending guard applies; no data loss |
| EC-33 | Ctrl+S with a C51 or V43 modal open (OQ-08) | nothing is saved and the draft stays dirty; the modal keeps focus; after the modal closes, Ctrl+S saves again (AD-A11, FR-30) |
| EC-34 | **Empty.** Invoice with no blockers | C29 "Blocking records" field is not shown (unchanged) |
| EC-35 | Settlement blocker whose `SettlementView` is not in `Invoice.settlements` | labelled with the localized settlement kind word only; never dropped (FR-19) |
| EC-36 | Write-off, rounding or legacy phantom settlement (no other leg) | labelled by kind and date (FR-19) |
| EC-37 | **Error.** Invoice or credit-note issue refused | `written` returns `None` for `Err`; numbering is not refreshed and shows N (FR-20) |
| EC-38 | **Concurrency.** Numbering row editor open with unsaved values when an issue completes | list re-read; editor values and dirty text kept (FR-24, R4) |
| EC-39 | Credit-note draft saved (not issued) | numbering also re-read (over-listing from the shared `CreditNoteIssue` mapping); one extra read, no visible change |
| EC-40 | **Concurrency.** A Files write is pending when the business folder is set or relocated | the write completes with its real result; the narrow refresh never marks it failed (FR-24) |
| EC-41 | **Concurrency.** Article draft open in Knowledgebase during a folder change | tree re-read, draft kept; a later save that hits BUSINESS_ROOT_UNAVAILABLE shows that error |
| EC-42 | **Error.** Folder set or relocation refused | no refresh; previous state shown; no success claimed (canon 4.5) |
| EC-43 | Relocation recovery (`Recovered`) after a crash | treated as a root move: Settings, Files and Knowledge refresh |
| EC-44 | Italian catalog entry missing at run time | falls back to the msgid ("Home" / "Dashboard"), which still differ (FR-25) |
| EC-45 | **Empty.** Stored client code unknown or blank for a radio group | selection behaviour unchanged (OQ-10); names stay distinct |
| EC-46 | Catalog dialog confirms save, unarchive, then archive in one session | role recomputed per write: only archive is C12 (FR-28) |
| EC-47 | Enter pressed while Discard has keyboard focus in V43 | nothing happens; Space or click is required (FR-29) |
| EC-48 | Destructive button inside a `horizontal_wrapped` row at 900x640 | row still wraps; focus kept across frames (C-9) |

---

## 7. Test Strategy

<!-- Section 7.3 is initially written by sp-pm.
     Sections 7.1 and 7.2 are written by sp-qa.
     sp-qa enriches 7.3 but does not remove existing tests. -->

### 7.1 Unit tests

<!-- OWNER: sp-qa. Which units need new tests? What behaviour must be covered? -->

Test names state the FR; every bullet lists the edge cases (§6.1) it covers. All data is synthetic. Backend behaviour in GUI tests comes from `MockBackend` or a recording runner. A check that needs a missing tool fails unless opted out locally; it never returns early.

**Search (FR-01 to FR-06)**

- [ ] `search::worker::is_read` and `handle` — `Search` is a read, `Rebuild` is not; `Rebuild` calls `rebuild_search_index` once with the job's cancel token (assert the same token cancels it); a `Storage` error holding a synthetic path and SQLite text becomes a `Failure` whose message contains neither (FR-01, FR-03; EC-12)
- [ ] `search::Model::apply` — a `SEARCH_INDEX_REBUILDING` answer sends exactly one `Rebuild` and enters `Building`; `Rebuilt` Ok re-sends the latest text once under a new tag; blank or space-only text sends neither query nor build (FR-01, FR-02; EC-01, EC-03)
- [ ] `search::Model` single flight — three edits during a build, each answered Rebuilding, send no second `Rebuild`; clearing the text then `Rebuilt` Ok sends nothing and gives `Idle`; a `Results` reply of an older tag arriving after `Rebuilt` changes nothing (NFR-04; EC-04, EC-05, EC-06)
- [ ] `search::Model` loop guard and failure — the re-sent query answering Rebuilding again gives `Failed` with Retry and no build; one Retry allows exactly one build; for each of STORAGE, DISK_FULL, PERMISSION_DENIED and BUSY, `Rebuilt` Err gives `Failed` with Retry and no further command until Retry (FR-03; EC-11, EC-12)
- [ ] `search::Model` error while building — a read-lane error other than Rebuilding during `InFlight` shows it with Retry, keeps `InFlight`, starts no second build, and a later `Rebuilt` Ok re-sends the latest text (OQ-22; EC-10)
- [ ] `search::Model` invalidation — `Feature::invalidate` during a build resets to `Idle`; the late `Rebuilt` is dropped; the next search sends a new `Rebuild` (EC-07)
- [ ] `application::knowledge::markdown::plain_text` — headings, paragraphs, lists, tables, code blocks and links keep their words in reading order joined by newlines; link targets and markup are absent; an empty block list gives an empty string (FR-04)
- [ ] `backend-local::DatasetArticleText` — a stored blob gives its text; a missing blob and non-UTF-8 bytes give `Ok(None)`; a corrupted blob gives `BlobIntegrity`; a `content_sha256` that is not 64 hex characters (for example `../../x`) reads nothing outside the content store (FR-04; EC-13)
- [ ] `search::SearchService` format check — an index with `format_version` 1 answers `SEARCH_INDEX_REBUILDING`; after one rebuild it has version 2 and answers (FR-04)
- [ ] `search::open::follow` and `invoices::Model` `OpenRecord` — invoice and legacy invoice hits send `Request::Record` with `Target::Invoice` or `Target::Legacy` and no grid search; an article hit sends `Intent::Open(ArticleId)`; `NOT_FOUND` shows the module's not-found state; `Ask::Grid` still narrows the grid (FR-05, FR-06; EC-14, EC-15)

**Preview (FR-07 to FR-13)**

- [ ] `backend_api::documents::check_page_range` — accepts (1,1), (1,8), (9,16) and (u32::MAX-7, u32::MAX); returns `InvalidValue` without overflow for (0,0), (0,1), (2,1) and (1,9) (FR-07)
- [ ] `MockBackend::document_preview` — refuses the same invalid ranges before any scripted answer (FR-07)
- [ ] `TemplateLibrary::sample` / `sample_source` — returns the bytes for a bundled unstored and a stored version; unknown version gives `NotFound`; a stored version without `sample.json` gives `TemplateInvalid`; a failed content read is `Storage` or `BlobIntegrity`; the write count is zero in every case (FR-08; EC-24, EC-25)
- [ ] `documents::preview` model (GUI) — starts at page 1, also after language or template change; `go_to` clamps to `1..=max(count,1)`; `page_count` 0, no rasters, or an index outside the request is a failure, or stale if a page was shown (FR-07; EC-17)
- [ ] `documents::preview` shrink, pending and failure — on page 2 a 1-page answer clamps to 1, requests page 1 and never labels "2 / 1"; with page 2 pending or failed, page 1 stays labelled 1, stale on failure, with error text (FR-12, FR-13; EC-18, EC-21)
- [ ] `templates::preview` window arithmetic — pages 1, 8, 9, 16, 17 map to windows starting 1, 1, 9, 9, 17; `Window` and `shown` change only together on a latest-tag reply; a page outside the shown window draws nothing through `checked_sub` (FR-09; EC-19, EC-20)
- [ ] `templates::preview` re-render and shrink — on page 10, `preview_request` from `customize.rs` and `editor.rs` asks for 9..16; a 3-page answer clamps to page 3 and requests 1..8 once; a failed render keeps the earlier page under its own number (FR-11, FR-12, FR-13; EC-18, EC-21)
- [ ] `templates` draft cache — a successful file save or checkout reload clears the cache so an identical request is sent again; a failed write does not; a following render failure marks the old page stale (FR-10; EC-22, EC-23)

**Fonts and licences (FR-14 to FR-16)**

- [ ] `widgets::palette::fonts` — `NotoSansCJKsc-Regular` is last and Inter first in Proportional, medium, semibold and Monospace; after one frame `has_glyph` is true in all four for Han, Hiragana, Katakana, Hangul and full-width punctuation samples; the icon family is unchanged (FR-14, NFR-06; EC-26, EC-27, EC-29)
- [ ] `widgets::palette` out-of-scope scripts — drawing Arabic, Hebrew, Thai, Devanagari and an unassigned code point in the four families does not panic; no glyph assertion (FR-14; EC-28)
- [ ] `tests/check_architecture.py` / Python tests — the desktop-app inventory section has a row for the font with OFL-1.1 and a release URL; the font and `NotoSansCJK-OFL.txt` are git-tracked and staged by `scripts/package.sh`; a fixture without the row or licence file fails; the render-worker "Fonts" section is unchanged (FR-15)
- [ ] `tests/test_packaging_flatpak.py`, `tests/test_packaging_windows.py` — each manifest installs the licence at the C-12 destination; a manifest without it fails (FR-15)
- [ ] `README.md` known issue — a Python documentation test finds the known-issue statement naming CJK, PDF and preview (FR-16)

**Forms, records, navigation, accessibility, actions (FR-17 to FR-19, FR-25 to FR-29)**

- [ ] `widgets::form::editor` — bar rect is 56pt and inside the page rect at 900x640 and 1440x900 at top, middle and bottom; body is drawn before the bar; on a window shorter than bar plus 36pt the body keeps 36pt and the bar stays inside (FR-17, FR-18; EC-31)
- [ ] `widgets::form::commit_bar` — Ctrl+S with no modal is consumed once and saves once; with a save pending Save is disabled and Ctrl+S sends nothing. with a V43 or C51 modal open (also when it opened in the same frame) Ctrl+S sends no write and the draft stays dirty; after the modal closes Ctrl+S saves once (FR-17, FR-30; EC-32, EC-33)
- [ ] `Feature::page_layout` — `OwnScroll` only while a listed editor is open, `ShellScroll` after closing it and for every other page (FR-17)
- [ ] `invoices::view_record::blocker_labels` — empty input hides the field; payment and refund show kind, date and leg code; write-off, rounding and legacy phantom show kind and date; a mixed list keeps every entry; a settlement with no `SettlementView` still yields one non-empty localized entry (FR-19; EC-34, EC-35, EC-36; OQ-21)
- [ ] route titles — over every route, `en` and `it` titles are pairwise different; with the two entries removed from the Italian catalog the msgids still differ (FR-25, NFR-09; EC-44)
- [ ] radio-name helper and client form — the four groups expose "{option}, {group}" with all names distinct in both languages, including a blank and an unknown stored code, whose selection is unchanged (FR-26; EC-45)
- [ ] `widgets::button::add` — `Destructive` and neutral give the same widget `Id`; focus survives frames; a `horizontal_wrapped` row still wraps at 900x640 (FR-27; EC-48)
- [ ] action roles — table-driven over every BUG-009 call site in light and dark: listed actions use the destructive fill, their neighbours (open, export, unarchive, move, save) do not (FR-27)
- [ ] catalog and price confirmation — save, unarchive, archive in one session give Primary, Primary, Destructive (FR-28; EC-46)
- [ ] `shell::guard` — Tab and AccessKit order is Keep editing, Discard, Save; left to right is Save, Discard, Keep editing; Keep editing is focused first; Enter does nothing with any button focused, including Discard; Space or click activates; Escape keeps (FR-29; EC-47)
- [ ] FR-30 behind modals — dirty job form, navigate away so V43 opens, press Ctrl+S: no save command is sent and Keep editing returns to the dirty form; the same with a C51 archive confirmation open over a record editor and with Group B rows (payment record) (FR-30; EC-33)

**Refresh (FR-20 to FR-24)**

- [ ] `executor::stale::written` — `RootSet`, `Relocated`, `Recovered`, invoice `Issued` and credit-note `Saved`, `Issued`, `Discarded` map to the C-10 operation and writer; every `Err` maps to `None` (FR-20 to FR-23; EC-37, EC-39, EC-42, EC-43)
- [ ] `executor::invalidation` table (`invalidation_tests.rs`) — pins the C-10 sets for `InvoiceIssue`, `CreditNoteIssue`, `BusinessRootSet`, `RelocationRun`, `FilesRecover`; `IssuerSave`, `ValidatorSet`, `FolderTemplateSave` unchanged; no duplicate module (FR-20 to FR-23)
- [ ] `numbering.refresh`, `folders.refresh_view` — data is read again on next draw; selected row, open editor values, dirty text, `root_entry` and pending writes are kept (FR-24; EC-38)
- [ ] `files.refresh_root`, `knowledge.refresh_tree` — root, browse page and tree levels are read again; association form, relocation flow, article draft and pending writes are kept and none is marked failed (FR-24; EC-40, EC-41)

### 7.2 Integration tests

<!-- OWNER: sp-qa. -->

GUI integration tests run `Features` through the executor with a real `GuiBackend` on a fresh temporary dataset unless a mock is named. Each contract of §5 has a success and a failure scenario.

- [ ] C-4/C-5 search over a missing index — create a client, search its name: one `Rebuild` runs on the write lane and the hit arrives without further input (FR-01; EC-03); a query with no hit on the built index shows the empty state (EC-02)
- [ ] C-4 build failure — make `derived/search.sqlite` unwritable (a directory in its place): sanitized error with Retry, one build only; after removing the obstacle, Retry finds the hit (FR-03; EC-12)
- [ ] C-4 index held open — hold a second reader and writer connection on the index during a rebuild on Linux: the build either succeeds or reports STORAGE with Retry, never loops, and record tables are unchanged; record the result, Windows stays unverified (EC-10)
- [ ] C-4 save during a build — hold the build, issue a client save: it completes after the build with its real result (NFR-04; EC-08)
- [ ] C-4 cancel on close and dataset change — drop the executor during a build of the NFR-02 dataset: exit within 2 s, `ready=0`, next launch builds and finds the hit; replacing the dataset during a build drops the late reply and the next search indexes the new data (NFR-03; EC-07, EC-09)
- [ ] C-3 article body — save an article with a unique body word and one with a missing blob: the word is found, the second article is found by title, the build succeeds; an index of format 1 is rebuilt once and then finds the word; a word only in a non-knowledge file is not found (FR-04; EC-13)
- [ ] C-6 hit opening — a word only in invoice notes opens that invoice; a legacy invoice hit opens it; a record removed after indexing gives not-found; with a dirty article or invoice draft V43 asks first and Keep editing leaves the draft (FR-05, FR-06; EC-14, EC-15, EC-16)
- [ ] C-1 GUI request against real application validation — draft preview of a 2-page document pages 1 and 2; a 10-page template pages 1 to 10 and back with real replies; an invalid range returns `INVALID_VALUE` (FR-07, FR-09)
- [ ] C-1 paging races — controlled runner: repeated Next, Previous while 9..16 is pending or failed, stale-tag replies, shrink and zero-page replies; run with `cargo test` and `cargo test --release`, no panic or abort (FR-09, FR-12, FR-13, NFR-05; EC-17 to EC-21)
- [ ] C-2 sample preview on a fresh profile — every built-in document type renders and record, template, version and numbering counts are unchanged; remove the `world.rendition()` workaround in `support/samples/documents.rs`; unknown version gives `NOT_FOUND`, a custom version without sample gives `TEMPLATE_INVALID` (FR-08; EC-24, EC-25)
- [ ] C-2 draft save then preview — save valid then invalid template content through the real backend: first the new output, then the old page stale with the error (FR-10; EC-22, EC-23)
- [ ] C-7 listed editors — headless frames for every editor in §7.3 at 900x640 and 1440x900: commit actions inside the viewport, Tab order fields, action, Cancel; a focused low field and its outline lie above the bar; a failed save or conflict is drawn in the body with the bar visible (FR-17, FR-18, NFR-08; EC-30, EC-32)
- [ ] C-8 AccessKit — Tab through the four client-form radio groups in `en` and `it` and collect distinct names (FR-26; EC-45)
- [ ] C-9 dialogs — every ending or overwriting confirmation has a destructive accept and a focused Cancel; Escape and Enter send no write; dirty form then navigate shows V43 and no action other than Save or Discard changes data (FR-28, FR-29; EC-46, EC-47)
- [ ] FR-19 end to end — issue, record and allocate a payment, add a write-off and a credit note, open the invoice: all blockers listed with the codes and dates the backend returned; an invoice without blockers has no field (FR-19; EC-34, EC-36)
- [ ] C-10 issue refresh — visit numbering, issue an invoice then a credit note: the new numbers show; a refused issue leaves N; an open numbering editor keeps its values (FR-20, FR-21, FR-24; EC-37, EC-38, EC-39)
- [ ] C-10 folder refresh — visit Files and Knowledge with no folder, set it, return: content shows; relocate: Settings folders and Knowledge show the new path; `Recovered` does the same; a refused set or failed relocation keeps the old state; a pending Files write and an article draft survive (FR-22, FR-23, FR-24; EC-40 to EC-43)
- [ ] C-11/C-12 and gates — `python3 tests/check_catalogs.py`, `python3 tests/check_architecture.py`, `python3 -m unittest` over `tests/test_*.py`, `cargo test --workspace --locked` pass; `search.rebuild` stays Hidden in the conformance tests (NFR-10, NFR-11)
- [ ] NFR measurements, recorded with command and figure — NFR-01: held build, frames still draw and accept text; NFR-02: `#[ignore]` timing test (reason: dataset size) on 1,000 jobs, 1,000 invoices, 500 articles, at most 30 s; NFR-07: release binary size before and after, growth at most 20 MB, one added face
- [ ] Manual, recorded in the pull request — on a built app: CJK names in grid, form and editor look correct (EC-27, EC-29); installed Flatpak and Windows package contain the licence; light and dark destructive buttons are distinguishable (FR-14, FR-15, FR-27)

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

**Listed editors** for FR-17 and FR-18: job, client, contact, client history, project, quote (header and item), invoice draft and issue review, credit note and issue review, payment record and allocate, refund record and allocate, payment and refund reversal, catalog entry, price, rate, template defaults, issuer, document settings, numbering, settings mode, folders, and file association.

| FR | Given | When | Then | Existing tests affected |
|----|-------|------|------|------------------------|
| FR-01 | A fresh profile with a saved client and no search index | the user searches the client name | the index is built once and the client hit appears without further action, in the V39 grid (C38 to C42) per canon | apps/gui/src/features/search/search_tests.rs (rebuilding notice test calls invalidate by hand) |
| FR-01 | An index build is in progress | the user changes the query text | no second build starts and the results shown are those of the latest text |  |
| FR-02 | A search has started an index build | the surface is drawn before the build ends | it shows a C48 indeterminate progress state with a localized stage label, no percentage, and no C47 empty state or error | apps/gui/src/features/search/search_tests.rs (rebuilding notice test calls invalidate by hand) |
| FR-02 | An index build is in progress | the user leaves the search surface and returns | the C48 building state is still shown, and no error is shown |  |
| FR-03 | The index build fails | the failure is received | a sanitized error with Retry is shown per canon 4.5 and no automatic second build starts |  |
| FR-03 | A failed build is shown with Retry | the user activates Retry once | exactly one new build starts and, on success, the results show in the V39 grid |  |
| FR-04 | A saved article whose body contains a unique synthetic word | the user searches that word | the article appears as a hit in the V39 grid |  |
| FR-04 | An attachment or file outside the knowledgebase contains a unique word | the user searches that word | no hit is returned and the C47 no-matches state is shown |  |
| FR-05 | An invoice whose notes alone contain a unique word | the user activates its search hit | that invoice is shown, not an empty list, in the standard invoice view per canon |  |
| FR-05 | An invoice hit whose record is no longer available | the user activates it | a localized not-available message is shown per canon 4.5 and drafts are kept, never a blank success |  |
| FR-06 | An article search hit | the user activates it | Knowledgebase opens with that article displayed per canon |  |
| FR-06 | An unsaved article draft is open | the user activates another article hit | the unsaved-changes guard (V43, C51) applies and the draft is not lost |  |
| FR-07 | A saved draft document with 2 pages | the user opens its preview and presses Next | pages 1 and 2 render, labelled "1 / 2" then "2 / 2", in the C36 preview with a text alternative naming page and count; no "Invalid value" | apps/gui/src/features/documents/documents_tests.rs (page 0 assertion and fixture) |
| FR-07 | The preview shows page 1 | the toolbar is drawn | Previous is disabled and page 0 is never requested or displayed, per C36 | apps/gui/src/features/documents/documents_tests.rs (page 0 assertion and fixture) |
| FR-08 | A fresh profile with no stored templates | a sample preview is requested for each built-in document type | each renders in the C36 preview | crates/backend-local/tests/support/samples/documents.rs (remove the rendition workaround) |
| FR-08 | A fresh profile with no stored templates | a sample preview has been rendered in the C36 preview | no template, number or record was written |  |
| FR-09 | A template preview with 10 pages | the user pages 1 to 10 and back | every page renders with its correct label in the C36 preview | apps/gui/src/features/templates/templates_tests.rs (index 0 fixture) |
| FR-09 | The user is on page 8 and the window starting at page 9 is pending or failed | the user presses Previous | the application keeps running and page 7 is shown per C36 |  |
| FR-10 | A rendered preview of a template draft | the user edits a file, saves and presses Preview | the new output is shown per C36 |  |
| FR-10 | A rendered preview, then a save whose content fails to render | the user presses Preview | the old page is marked stale with the error and is not presented as current (C36) |  |
| FR-11 | The preview is on page 10 | the user changes a parameter | page 10 of the new render is shown, not a blank pane (C36) |  |
| FR-11 | The preview is on page 10 and the next render has fewer pages | the user presses Preview | the new last page is shown per C36, never a blank pane |  |
| FR-12 | Page 2 of 2 is displayed | a new render has 1 page | page 1 of 1 is shown in the C36 preview, never "2 / 1" |  |
| FR-12 | A render answers with no pages | the answer is received | a failure or stale state is shown per C36, not a blank success |  |
| FR-13 | Page 1 is displayed | Next is pressed and the render fails | page 1 stays, marked stale and labelled 1, with an error (C36) |  |
| FR-13 | Page 1 is displayed | Next is pressed and the render is pending | page 1 stays with a C48 progress state and is not labelled as page 2 |  |
| FR-14 | Synthetic records with Japanese, Chinese and Korean names | grid, form, navigation strip and monospace editor are drawn | all characters have glyphs, with Inter still primary per canon 2.3 | apps/gui/src/widgets/palette.rs (font fallback test is too weak) |
| FR-14 | Text mixing Latin, CJK, symbols and Lucide icons | it is drawn in regular, medium and semibold styles | no replacement box appears and Latin, symbol and icon rendering is unchanged per canon 2.3 and 2.5 |  |
| FR-15 | The repository with the added font | the licence inventory and font assets are inspected | the desktop-app section names the face, release URL and OFL-1.1, and the licence file sits next to the font |  |
| FR-15 | A built Flatpak and Windows installer | their installed files are inspected | the OFL-1.1 licence text of the CJK font is present and the render worker font set is unchanged |  |
| FR-16 | The user-facing project documentation | a user reads its known issues | it states that CJK text is missing from PDFs and document previews |  |
| FR-17 | Each listed editor with content taller than the window at 900x640 and 1440x900 | the user scrolls to top, middle and bottom | the C31 commit bar stays fully visible, with AM-13 action order and roles | Tests pressing shell.commit.save/cancel must keep passing; client form canon-gap comment |
| FR-17 | A save fails or a C53 conflict comparison is shown | the form is drawn at 900x640 | failure text and comparison scroll in the body, and the C31 bar and at least one field remain visible |  |
| FR-18 | A long editor with a fixed bar | the user Tabs from the first field to the end | focus visits fields in reading order, then Save, then Cancel, per C31 and AM-13 |  |
| FR-18 | A field below the visible area | it receives keyboard focus | it scrolls fully into view and neither it nor its focus outline is drawn over the C31 bar |  |
| FR-19 | An issued invoice with a recorded, allocated payment | the invoice is opened | Void is disabled and the C29 field lists the settlement with kind, date and payment code | apps/gui/src/features/invoices/write_tests.rs (covers only a credit-note blocker) |
| FR-19 | An invoice blocked by a credit note, a payment and a write-off | the invoice is opened | all three are listed in the C29 field, the write-off by kind and date; none is dropped |  |
| FR-20 | Settings numbering was visited and shows next number N | an invoice is issued and the user returns | the number following N is shown in the numbering grid per canon | apps/gui/src/executor/invalidation_tests.rs (pins the InvoiceIssue set) |
| FR-20 | Settings numbering was visited | invoice issue is refused by the backend | the number stays N and no false success is shown (canon 4.5) |  |
| FR-21 | Settings numbering was visited | a credit note is issued and the user returns | the new next credit-note number is shown in the numbering grid per canon | apps/gui/src/executor/invalidation_tests.rs |
| FR-21 | A numbering row editor is open with unsaved values | a credit note issue completes | the editor keeps its values and the list shows the new number (C31) |  |
| FR-22 | Files and Knowledgebase were visited with no business folder | the folder is set in Settings and the user returns | both show the folder content, not the old empty or failed state (C35, C47) | apps/gui/src/executor/invalidation_tests.rs |
| FR-22 | Files and Knowledgebase were visited | setting the folder is refused | the previous state remains and the error is shown per canon 4.5 |  |
| FR-23 | Settings folders and Knowledgebase were visited | the business folder is relocated from Files | both show the new path and tree (C29, C34) per canon |  |
| FR-23 | Files and Knowledgebase were visited | a relocation fails | the old location stays shown and nothing claims success (canon 4.5) |  |
| FR-24 | An article draft, a file association form or a numbering editor with unsaved values | a refresh event of FR-20 to FR-23 arrives | all values stay and the C31 dirty text remains |  |
| FR-24 | A write is pending in Files | a business folder refresh arrives | the write completes with its real result and is not reported as failed, per canon 4.5 |  |
| FR-25 | The ready window in Italian and then in English | navigation is shown and each of the two pages is opened | the names differ and each heading matches its entry, using AM-12 names (C04) |  |
| FR-25 | Every navigation route in both languages | their titles are compared | no two are equal (C04, AM-12) |  |
| FR-26 | The client form with AccessKit enabled | Tab reaches the invoicing period radios | each C16 radio is named with group and option, and visible text is unchanged |  |
| FR-26 | Client kind, client language and minimum-fee scope groups | their accessible names are collected | all C16 radio names are distinct within the form |  |
| FR-27 | Record views offering void, cancel, discard, reverse, archive, delete or remove | they are drawn in light and dark themes | each such button uses the C12 destructive style (AM-13) and keeps its accessible name |  |
| FR-27 | The same views | non-destructive actions such as open, export, unarchive or save are drawn | none uses the destructive style (C10, C11, C12) |  |
| FR-28 | A confirmation for void, reversal, archive, delete, discard draft or overwrite | it is shown | accept is C12 destructive, Cancel is rightmost, focused and first in Tab order, Escape cancels and Enter does not accept (C51, AM-13) |  |
| FR-28 | The catalog or price editing dialog | it confirms a save or an unarchive, then an archive | only the archive accept button is destructive (C51, C12) |  |
| FR-29 | A dirty form | the user navigates away | the V43 dialog shows Save (primary), Discard (destructive) and Keep editing rightmost, with Keep editing focused (C51, AM-13) | apps/gui/src/acceptance_tests.rs and acceptance_m6_tests.rs (Keep focus) |
| FR-29 | The unsaved-changes dialog is open | the user presses Enter or Escape | nothing is discarded and the draft is preserved (C51) |  |
| FR-30 | A dirty form with the V43 dialog open | the user presses Ctrl+S | no save is sent, the dialog stays with Keep editing focused and the C31 dirty text remains (C51, C31) |  |
| FR-30 | A record editor with a C51 confirmation open | the user presses Ctrl+S, then cancels and presses Ctrl+S | nothing is saved while the dialog is open; after Cancel the draft is saved once (C51, C31) |  |
| FR-03 | The build fails with an error whose text holds a dataset path | the error is drawn | no path or database text appears, per canon 4.5 |  |
| FR-08 | A sample preview is asked for a template version that is neither stored nor bundled | the reply arrives | a localized error is shown in the C36 preview and nothing is written |  |
| FR-11 | The preview is on page 10 | a parameter change makes the render fail | the last valid page stays, stale and labelled 10, in the C36 preview |  |
| FR-14 | User data contains Arabic or Thai text next to CJK | the grid and form are drawn | CJK has glyphs per canon 2.3 and the application keeps running; the other scripts are a stated limit |  |
| FR-15 | A package manifest omits the CJK licence file | the packaging tests run | they fail |  |
| FR-18 | A long editor with focus on Save | the user presses Shift+Tab, also in a window of minimum size | focus returns to the last field, which scrolls fully clear of the C31 bar |  |
| FR-21 | Settings numbering was visited | credit note issue is refused | the number is unchanged and no success is shown (canon 4.5) |  |
| FR-22 | No business folder is set | Files and Knowledgebase are drawn after an unrelated write | they keep their C47 empty state and do not read in a loop |  |
| FR-25 | An Italian catalog with the two navigation entries missing | the C04 navigation is drawn | the two names still differ |  |
| FR-26 | A stored client code is blank or unknown | the form is drawn | C16 names stay distinct and selection is unchanged |  |

---

## 8. Open Questions

<!-- All agents may append to this section. No agent removes another's entries.
     Mark resolved items with [RESOLVED] and the resolution, do not delete them. -->

- [x] **OQ-01** — [ASSUMED] Navigation names are "Home" and "Dashboard" in English (AM-12) and "Home" and "Cruscotto" in Italian; this departs from the glossary proposal "Overview = Panoramica" (bible section 13) and the V44 mockup title. [RESOLVED 2026-12-20, owner: Home / Dashboard in English and Home / Cruscotto in Italian confirmed.]
- [ ] **OQ-02** — [ASSUMED] Archive actions (client, contact, catalog, price, numbering, status) are destructive in style (AM-13 "end or remove"), including client and contact archive despite AM-15 undo; no confirmation is added or removed. Unarchive is not destructive.
- [ ] **OQ-03** — [ASSUMED] Replace on file conflict, overwrite of a knowledge file by the application copy, template checkout-again and removal of a backup destination or validator are destructive; moving a file is not.
- [ ] **OQ-04** — [ASSUMED] The commit bar scope includes editors with their own button rows (quotes, payments, refunds, rates, numbering, settings, folders, file association, reversals, issue reviews); the inline calendar reminder card is excluded.
- [ ] **OQ-05** — [ASSUMED] The index is built only when a search finds it unusable, not at startup. CLI and MCP search therefore keep failing until the GUI has searched once, also after a restore or migration (known limitation).
- [ ] **OQ-06** — [ASSUMED] The index build shows indeterminate progress with no Cancel button.
- [ ] **OQ-07** — [ASSUMED] Out of scope: contacts as search hits, open search results going stale after record writes, and a concurrency hazard when index files are reset while another process or thread holds them (notably on Windows). The last may surface now that builds happen; sp-qa should probe it.
- [x] **OQ-08** — [ASSUMED] Ctrl+S acting behind an open modal (it can save a draft while the unsaved-changes dialog is shown; hypothesized from draw order, not tested) is a related defect not named by the owner and is left out. Owner to confirm, as item 4 touches the same code. [RESOLVED 2026-12-20, owner: the Ctrl+S-behind-modal guard joins Plan A as FR-30 / AD-A11.]
- [ ] **OQ-09** — [ASSUMED] Stale lists after other writes (imports, direct record writes) and after executed proposals, including a possible stale numbering if a proposal can issue documents, are separate work.
- [ ] **OQ-10** — [ASSUMED] Radio accessible names combine group name and option label; keyboard focus landing on the first option instead of the selected one is not changed.
- [ ] **OQ-11** — [ASSUMED] One static SC Regular face serves all CJK: Japanese is drawn with Chinese glyph shapes and medium and semibold CJK text uses Regular weight. The face is committed to git without LFS and adds about 16 MB to the binary and repository history (approximate, unverified).
- [ ] **OQ-12** — [ASSUMED] The OFL text of the CJK font is installed by both packages. Missing licence files for Inter and Lucide and the uninventoried egui fonts are not addressed here.
- [ ] **OQ-13** — [ASSUMED] The CJK PDF/preview known issue is recorded in the README; no render worker change is made (AD-09).
- [ ] **OQ-14** — [ASSUMED] NFR thresholds for index build time, exit delay and binary growth (NFR-02, NFR-03, NFR-07) have no existing budget and are proposed values.
- [ ] **OQ-15** — Vision gap: docs/canon/product-vision.md does not exist, so alignment with strategic bets and non-goals could not be checked. Not blocking for defect fixes.
- [x] **OQ-16** — [RESOLVED] CJK font download: the owner authorised the static NotoSansCJKsc-Regular and its licence from the official Noto CJK GitHub release; the implementer records the exact release URL and version.
- [ ] **OQ-17** — [sp-architect] Spec canon gap: `docs/canon/spec/` is absent, so §6.2 Spec Impact is omitted although the plan changes user-visible behaviour (search results, previews, Home / Dashboard names, destructive styling). Owner to decide whether to establish the spec canon before closing Plan A.
- [x] **OQ-18** — [sp-architect] The fixed commit bar keeps Ctrl+S active behind modals (OQ-08). A one-line guard in `commit_bar` (do not consume Ctrl+S while a modal layer is on top) would close it and C51 asks that keyboard input cannot reach the underlying view. Owner to confirm whether it joins Plan A. [RESOLVED 2026-12-20, owner: guard joins Plan A (FR-30, AD-A11, EC-33).]
- [ ] **OQ-19** — [sp-architect] [ASSUMED] Bumping `INDEX_FORMAT_VERSION` to 2 makes every existing index (built by tests or the CLI owner path) rebuild once on the first GUI search after the upgrade. Accepted cost; the alternative leaves article bodies unindexed until the next format change.
- [x] **OQ-20** — [sp-architect] [ASSUMED] Index builds run on the write lane, so user saves wait for the whole build (bounded by NFR-02). If NFR-02 cannot be met on real-size data, the build moves to a dedicated lane in later work. [RESOLVED 2026-12-20, owner: saves waiting during an index build accepted.]
- [ ] **OQ-21** — [sp-qa] EC-35 asks for "the settlement kind word only" when no `SettlementView` matches, but the kind is known only from that view (the blocker reference carries id and record kind). Assumed: a generic localized "settlement" label (new IT/EN string). Owner or architect to confirm. Not blocking.
- [ ] **OQ-22** — [sp-qa] [ASSUMED] C-5 does not state what happens when a query returns a different error (for example STORAGE, EC-10) while a build is in flight. Tests assume: show it with Retry, keep the build in flight, re-send the latest text on `Rebuilt` Ok. Not blocking.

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
